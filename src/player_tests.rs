    use super::*;

    fn wav(path: &Path, rate: u32, secs: f32, hz: f32) {
        let n = (rate as f32 * secs) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 4).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 4).to_le_bytes());
        for i in 0..n {
            let v = ((i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * 12000.0) as i16;
            b.extend_from_slice(&v.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn decodes_and_resamples_a_wav() {
        let dir = std::env::temp_dir().join(format!("palco-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        wav(&p, 44_100, 1.0, 440.0);
        let (mut s, total) = open_source(&p, 48_000).unwrap();
        assert!((total - 1.0).abs() < 0.01, "{total}");
        let mut out = Vec::new();
        while s.next(&mut out).is_some() {}
        // 1 s at 48 kHz, give or take a packet edge
        assert!((out.len() as i64 - 48_000).abs() < 200, "{}", out.len());
        let peak = out.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!(peak > 0.3 && peak < 0.4, "{peak}");
        // seek to the middle
        let at = s.seek(0.5).unwrap();
        assert!((at - 0.5).abs() < 0.05, "{at}");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn media(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media").join(name)
    }

    #[test]
    fn alac_in_an_m4a_decodes() {
        let (mut s, total) = open_source(&media("lossless.m4a"), 48_000).unwrap();
        assert!((total - 0.1).abs() < 0.02, "{total}");
        let mut out = Vec::new();
        while s.next(&mut out).is_some() {}
        assert!((out.len() as i64 - 4800).abs() < 300, "{}", out.len());
    }

    /// 3 seconds of stereo 48 kHz: 500 Hz, then 800 Hz, then 1100 Hz, as Ogg Opus.
    fn opus_file(dir: &Path) -> PathBuf {
        use opus_pure::{Application, OpusEncoder};
        let rate = 48_000usize;
        let mut pcm = vec![0.0f32; rate * 3 * 2];
        for (seg, hz) in [500.0f32, 800.0, 1100.0].into_iter().enumerate() {
            for i in 0..rate {
                let t = i as f32 / rate as f32;
                let v = 0.3 * (std::f32::consts::TAU * hz * t).sin();
                let at = (seg * rate + i) * 2;
                pcm[at] = v;
                pcm[at + 1] = v;
            }
        }
        let mut enc = OpusEncoder::new(rate as i32, 2, Application::Audio).unwrap();
        enc.bitrate_bps = 96_000;
        let path = dir.join("tone.opus");
        std::fs::write(&path, enc.encode_ogg(&pcm, Vec::new()).unwrap()).unwrap();
        path
    }

    #[test]
    fn opus_plays_at_its_pitch_and_can_be_searched() {
        let dir = std::env::temp_dir().join(format!("palco-opus-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = opus_file(&dir);
        let (mut s, total) = open_source(&p, 48_000).unwrap();
        assert!((total - 3.0).abs() < 0.05, "{total}");
        let mut out = Vec::new();
        while s.next(&mut out).is_some() {}
        assert!((out.len() as i64 - 144_000).abs() < 600, "{}", out.len());
        let left: Vec<f32> = out.iter().map(|f| f[0]).collect();
        assert!((hz(&left[..4096]) - 500.0).abs() < 15.0, "{}", hz(&left[..4096]));
        // seek to the middle
        let at = s.seek(1.5).unwrap();
        assert!((at - 1.5).abs() < 0.03, "{at}");
        let mut buf = Vec::new();
        while buf.len() < 4096 && s.next(&mut buf).is_some() {}
        let left: Vec<f32> = buf.iter().map(|f| f[0]).collect();
        assert!((hz(&left[..4096]) - 800.0).abs() < 15.0, "{}", hz(&left[..4096]));
        // and through the player's worker thread
        let (mut player, _m) = Player::silent(48_000);
        player.load(&p);
        ready(&player);
        assert!(!player.failed(), "{:?}", player.error.lock().unwrap());
        assert!((player.position().1 - 3.0).abs() < 0.05, "{:?}", player.position());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn hz(v: &[f32]) -> f32 {
        crate::audio::analyze(&v[..4096.min(v.len())], 48_000.0).hz
    }

    /// What the speakers would get in `secs` (left side), as the sound card asks for it.
    fn listen(m: &mut Mixer, secs: f32) -> Vec<f32> {
        let mut out = Vec::new();
        let mut buf = vec![0.0; 2 * 480];
        while out.len() < (secs * 48_000.0) as usize {
            m.fill(&mut buf);
            out.extend(buf.chunks(2).map(|f| f[0]));
            std::thread::sleep(std::time::Duration::from_micros(700));
        }
        out
    }

    fn ready(p: &Player) {
        for _ in 0..500 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            let full = p.sh.queue.lock().unwrap().len() > 24_000;
            if full || p.sh.ended.load(Ordering::Relaxed) || p.error.lock().unwrap().is_some() {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }

    #[test]
    fn every_format_plays_at_its_pitch_and_can_be_sought() {
        for name in ["tone.mp3", "tone.ogg", "tone.flac", "tone.m4a"] {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&media(name));
            p.set_gain(1.0);
            ready(&p);
            assert!((p.position().1 - 3.0).abs() < 0.1, "{name}: {:?}", p.position());
            for (t, want) in [(0.2, 500.0), (1.3, 800.0), (2.4, 1100.0), (0.0, 500.0)] {
                p.seek(t);
                ready(&p);
                assert!((p.position().0 - t).abs() < 0.15, "{name}: {t} -> {:?}", p.position());
                p.set_playing(true);
                let heard = listen(&mut m, 0.4);
                p.set_playing(false);
                listen(&mut m, 0.05);
                assert!((hz(&heard[12_000..]) - want).abs() < 3.0, "{name} at {t}: {} Hz", hz(&heard[12_000..]));
                let quiet = heard.iter().position(|v| v.abs() > 0.1).unwrap();
                assert!(t > 0.0 || quiet < 1500, "{name}: the start is cut, {quiet} silent samples");
            }
        }
    }

    #[test]
    fn a_seek_to_the_very_end_ends_the_track() {
        for name in ["tone.mp3", "tone.ogg", "tone.flac", "tone.m4a"] {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&media(name));
            ready(&p);
            p.set_playing(true);
            p.seek(p.position().1);
            ready(&p);
            assert!(p.position().0 > 2.5, "{name}: {:?}", p.position());
            listen(&mut m, 0.5);
            assert!(!p.playing(), "{name}");
            // and play starts it again
            p.set_playing(true);
            ready(&p);
            let heard = listen(&mut m, 0.5);
            assert!((hz(&heard[12_000..]) - 500.0).abs() < 3.0, "{name}");
        }
    }

    #[test]
    fn the_end_stops_and_a_pause_near_it_does_not_start_over() {
        let (mut p, mut m) = Player::silent(48_000);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        listen(&mut m, 2.3);
        p.set_playing(false);
        listen(&mut m, 0.1);
        std::thread::sleep(std::time::Duration::from_millis(50));
        p.set_playing(true);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let heard = listen(&mut m, 0.2);
        assert!((hz(&heard) - 1100.0).abs() < 5.0, "goes on where it was, {} Hz", hz(&heard));
        listen(&mut m, 1.0);
        assert!(!p.playing(), "the button goes back to play");
        assert!((p.position().0 - 3.0).abs() < 0.05);
    }

    #[test]
    fn another_song_never_starts_with_the_last_one() {
        let dir = std::env::temp_dir().join(format!("palco-next-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let next = dir.join("next.wav");
        wav(&next, 48_000, 2.0, 300.0);
        let (mut p, mut m) = Player::silent(48_000);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        listen(&mut m, 0.2);
        p.load(&next);
        p.set_playing(true);
        assert!(p.position().0 < 0.05, "{:?}", p.position());
        let heard = listen(&mut m, 0.6);
        // (the last one may fade out for a few milliseconds)
        let from = 480 + heard[480..].iter().position(|v| v.abs() > 0.05).unwrap();
        assert!((hz(&heard[from..]) - 300.0).abs() < 3.0, "{} Hz", hz(&heard[from..]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pause_play_and_seek_make_no_click() {
        let (mut p, mut m) = Player::silent(48_000);
        p.set_gain(1.0);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        let mut heard = listen(&mut m, 0.111);
        for _ in 0..4 {
            p.set_playing(false);
            heard.extend(listen(&mut m, 0.053));
            p.set_playing(true);
            heard.extend(listen(&mut m, 0.057));
        }
        p.seek(0.5);
        heard.extend(listen(&mut m, 0.3));
        // the tone itself moves 0.4·2π·500/48000 = 0.026 a sample
        let jump = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.035, "{jump}");
    }

    #[test]
    fn the_decoder_at_work_does_not_make_a_hole() {
        let (mut p, mut m) = Player::silent(48_000);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        listen(&mut m, 0.1);
        let sh = p.sh.clone();
        let (tx, rx) = channel();
        let busy = std::thread::spawn(move || {
            let _q = sh.queue.lock().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        });
        rx.recv().unwrap();
        let mut buf = vec![0.0; 960];
        m.fill(&mut buf);
        busy.join().unwrap();
        assert!(buf.iter().any(|v| v.abs() > 0.1), "10 ms of silence");
    }

    #[test]
    fn the_screen_never_waits_for_the_queue_and_it_never_grows() {
        let dir = std::env::temp_dir().join(format!("palco-room-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        // from 8 kHz each packet becomes six times longer
        let slow = dir.join("slow.wav");
        wav(&slow, 8_000, 6.0, 300.0);
        let (mut p, mut m) = Player::silent(48_000);
        let room = p.sh.queue.lock().unwrap().capacity();
        for path in [slow, media("tone.flac"), media("tone.mp3")] {
            p.load(&path);
            ready(&p);
            p.set_playing(true);
            for _ in 0..50 {
                listen(&mut m, 0.03);
                let q = p.sh.queue.lock().unwrap();
                assert!(q.capacity() == room && q.len() <= p.sh.ahead, "{path:?}: {} of {room}", q.len());
            }
        }
        listen(&mut m, 3.0);
        let sh = p.sh.clone();
        let (tx, rx) = channel();
        let busy = std::thread::spawn(move || {
            let _q = sh.queue.lock().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
        });
        rx.recv().unwrap();
        let t = std::time::Instant::now();
        assert!(p.ended() && t.elapsed().as_millis() < 250, "it waited {:?}", t.elapsed());
        busy.join().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_late_failure_does_not_stop_the_next_track() {
        let dir = std::env::temp_dir().join(format!("palco-late-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.mp3");
        std::fs::write(&junk, vec![7u8; 400_000]).unwrap();
        for _ in 0..10 {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&junk);
            p.load(&media("tone.flac"));
            p.set_playing(true);
            ready(&p);
            listen(&mut m, 0.1);
            assert!(p.playing() && !p.failed() && p.error.lock().unwrap().is_none());
            // but its own failure, with the place changed since, is said
            p.load(&junk);
            p.seek(1.0);
            p.set_playing(true);
            for _ in 0..500 {
                if p.failed() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(!p.playing() && p.error.lock().unwrap().is_some());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_damaged_or_unknown_file_says_so_and_does_not_look_like_playing() {
        let dir = std::env::temp_dir().join(format!("palco-bad-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("junk.mp3"), vec![7u8; 40_000]).unwrap();
        std::fs::write(dir.join("empty.wav"), b"").unwrap();
        std::fs::write(dir.join("nothing.wav"), crate::audio::wav_header(44_100, 0)).unwrap();
        for path in [dir.join("gone.mp3"), dir.join("junk.mp3"), dir.join("empty.wav"), dir.join("nothing.wav"), dir.join("nothing.m4a")] {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&path);
            p.set_playing(true);
            ready(&p);
            listen(&mut m, 0.1);
            assert!(p.error.lock().unwrap().is_some(), "{path:?}");
            assert!(!p.playing(), "{path:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pad_and_drums_sound_right_and_never_clip() {
        for rate in [44_100u32, 48_000] {
            let (p, mut m) = Player::silent(rate);
            let (root, minor) = pad_root("Am").unwrap();
            p.pad(true, root, minor, 1.0);
            let mut buf = vec![0.0; 2 * rate as usize * 4];
            m.fill(&mut buf);
            let left: Vec<f32> = buf.chunks(2).map(|f| f[0]).collect();
            let peak = left.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!(peak > 0.3 && peak < 0.99, "pad {peak}");
            assert!(left[..200].iter().all(|v| v.abs() < 0.01), "it comes in slowly");
            p.pad(false, root, minor, 1.0);
            for (style, s) in crate::drums::STYLES.iter().enumerate() {
                p.drums(true, 120.0, style, 1.0);
                m.fill(&mut buf);
                let clipped = buf.iter().filter(|v| v.abs() >= 1.0).count();
                assert_eq!(clipped, 0, "{} clips", s.name);
            }
        }
    }

    #[test]
    fn pad_roots() {
        let (g, minor) = pad_root("G").unwrap();
        assert!((g - 196.0).abs() < 0.5 && !minor);
        let (a, minor) = pad_root("Am").unwrap();
        assert!((a - 220.0).abs() < 0.5 && minor);
        let (fs, _) = pad_root("F#").unwrap();
        assert!((fs - 369.99).abs() < 0.5);
    }
