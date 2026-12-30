use super::*;

fn tone(hz: f32, n: usize) -> Vec<f32> {
    (0..n).map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / 48_000.0).sin() * 0.5).collect()
}

#[test]
fn tuner_finds_a440_and_low_e() {
    for hz in [440.0f32, 82.41, 196.0, 1000.0] {
        let p = analyze(&tone(hz, TUNER_WINDOW), 48_000.0);
        assert!((p.hz - hz).abs() / hz < 0.005, "{hz} -> {}", p.hz);
        assert!(p.clarity > 0.9);
    }
}

const PLAIN: MetroParams = MetroParams { running: true, bpm: 100.0, beats_per_bar: 4, gain: 1.0, pan: 0.0, epoch: 1, sound: 0, muted: false };

/// The left side of what the metronome plays, asked for in buffers of 441 frames.
/// `change` may touch the settings before each.
fn play(rate: u32, secs: f32, mut p: MetroParams, mut change: impl FnMut(f32, &mut MetroParams)) -> Vec<f32> {
    let mut c = Click::new(rate, 2);
    let mut buf = vec![0.0; 2 * 441];
    let mut out = Vec::new();
    while out.len() < (secs * rate as f32) as usize {
        change(out.len() as f32 / rate as f32, &mut p);
        c.fill(&mut buf, &p);
        out.extend(buf.chunks(2).map(|f| f[0]));
    }
    out
}

/// Where each click starts, in seconds, and how loud its pitch says it is the first beat.
fn clicks(x: &[f32], rate: u32) -> Vec<f64> {
    let mut last = usize::MAX;
    let mut at = Vec::new();
    for (i, v) in x.iter().enumerate() {
        if v.abs() > 0.02 {
            if last == usize::MAX || i - last > rate as usize / 100 {
                at.push(i as f64 / rate as f64);
            }
            last = i;
        }
    }
    at
}

#[test]
fn clicks_keep_time_for_ten_minutes() {
    for rate in [44_100u32, 48_000] {
        for bpm in [40.0f32, 97.0, 133.0, 199.0] {
            let t = clicks(&play(rate, 600.0, MetroParams { bpm, ..PLAIN }, |_, _| {}), rate);
            let n = t.len() - 1;
            let late = t[n] - t[0] - n as f64 * 60.0 / bpm as f64;
            assert!(late.abs() < 0.0005, "{rate} Hz, {bpm} BPM: {:.1} ms off", late * 1000.0);
        }
    }
}

#[test]
fn the_first_beat_is_accented_in_every_time() {
    for beats in [2u32, 3, 4, 5, 6, 7, 9, 12] {
        let x = play(48_000, 60.0 / 200.0 * beats as f32 * 3.0, MetroParams { bpm: 200.0, beats_per_bar: beats, ..PLAIN }, |_, _| {});
        for (i, t) in clicks(&x, 48_000).into_iter().enumerate() {
            let at = (t * 48_000.0) as usize;
            if at + 960 > x.len() {
                break; // only its beginning was played
            }
            let ups = x[at..(at + 960).min(x.len())].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
            // 20 ms: 35 waves of the accent, 23 of the others
            assert_eq!(ups > 29, i % beats as usize == 0, "{beats} beats, click {i}: {ups}");
        }
    }
}

#[test]
fn the_sound_switched_back_on_comes_in_on_the_beat() {
    // 100 BPM: a beat each 0.6 s; off from 1 s to 4.3 s
    let x = play(48_000, 7.0, PLAIN, |t, p| p.muted = (1.0..4.3).contains(&t));
    let t = clicks(&x, 48_000);
    for t in &t {
        let off = (t / 0.6 - (t / 0.6).round()) * 600.0;
        assert!(off.abs() < 2.0, "a click at {t:.3} s: {t:?}");
    }
}

#[test]
fn a_new_tempo_goes_on_from_the_beat_it_is_in() {
    // half way between two beats at 60 BPM, then 120: the next one comes 0.25 s later
    let t = clicks(&play(44_100, 5.0, MetroParams { bpm: 60.0, ..PLAIN }, |t, p| p.bpm = if t < 2.5 { 60.0 } else { 120.0 }), 44_100);
    for (got, want) in t.iter().zip([0.0, 1.0, 2.0, 2.75, 3.25, 3.75]) {
        assert!((got - want).abs() < 0.01, "{t:?}");
    }
}

#[test]
fn two_clocks_that_do_not_agree_do_not_hold_the_lamps() {
    let at = |callback: (i64, u32), playback: (i64, u32)| cpal::OutputStreamTimestamp {
        callback: cpal::StreamInstant::new(callback.0, callback.1),
        playback: cpal::StreamInstant::new(playback.0, playback.1),
    };
    let buffer = Duration::from_millis(10);
    // the same clock
    assert_eq!(until_heard(&at((50, 0), (50, 30_000_000)), buffer), Duration::from_millis(30));
    assert_eq!(until_heard(&at((50, 0), (50, 0)), buffer), Duration::ZERO);
    // Android: 2 s since the stream was opened, 3 days since the tablet was
    assert_eq!(until_heard(&at((2, 0), (259_200, 5)), buffer), buffer);
    // no time given, or already past
    assert_eq!(until_heard(&at((2, 0), (0, 0)), buffer), buffer);
}

#[test]
fn the_sound_card_does_not_wait_for_the_screen() {
    let out = MetronomeOut::silent(1, 2.0, false);
    let reading = out.shared.heard.lock().unwrap();
    let sh = out.shared.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        sh.note(1, 3.0, std::time::Instant::now());
        let _ = tx.send(());
    });
    assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok(), "the callback waits");
    drop(reading);
}

/// A disk with room for so many bytes.
struct SmallDisk(std::io::Cursor<Vec<u8>>, usize);

impl std::io::Write for SmallDisk {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.0.position() as usize + b.len() > self.1 {
            return Err(std::io::Error::other("disk full"));
        }
        self.0.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl std::io::Seek for SmallDisk {
    fn seek(&mut self, p: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(p)
    }
}

#[test]
fn a_full_disk_keeps_what_was_recorded() {
    use std::io::Write;
    let mut disk = SmallDisk(Default::default(), 10_044);
    disk.write_all(&wav_header(48_000, 0)).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    for _ in 0..20 {
        tx.send(vec![1000i16; 500]).unwrap();
    }
    drop(tx);
    let (n, r) = write_wav(rx, &mut disk, 48_000);
    assert_eq!(n, 5000);
    assert!(r.is_err());
    assert_eq!(disk.0.get_ref()[..44], wav_header(48_000, 5000));
    assert_eq!(disk.0.get_ref().len(), 10_044);
}

#[test]
fn no_metronome_sound_clips_or_ends_in_a_click() {
    for rate in [44_100u32, 48_000] {
        for (sound, name) in METRO_SOUNDS.iter().enumerate() {
            let x = play(rate, 3.0, MetroParams { sound, ..PLAIN }, |_, _| {});
            assert!(x.iter().all(|v| v.abs() < 1.0), "{sound}");
            // (the digital one is a square wave: it is all steps)
            for accent in [true, false].into_iter().filter(|_| sound != 4) {
                let end = metro_sound_pcm(sound, accent).last().unwrap().unsigned_abs();
                assert!(end < 700, "{} ends at {end}", name);
            }
        }
    }
}

#[test]
fn the_tone_has_its_pitch_and_no_click() {
    for rate in [44_100.0f32, 48_000.0] {
        for midi in [28, 45, 69, 88] {
            let hz = note_hz(midi, 440.0);
            let mut t = Tone::new(rate, 1);
            let mut x = vec![0.0; rate as usize];
            t.fill(&mut x, true, hz, 1.0);
            let mut end = vec![0.0; 2048];
            t.fill(&mut end, false, hz, 1.0);
            let p = analyze(&x[4800..4800 + TUNER_WINDOW], rate);
            let cents = 1200.0 * (p.hz / hz).log2();
            assert!(cents.abs() < 1.0, "{hz}: {cents}");
            x.extend(&end);
            let jump = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(jump < 1.2 * std::f32::consts::TAU * hz / rate * 0.6 && x.iter().all(|v| v.abs() < 1.0), "{hz}: {jump}");
            assert_eq!(end[2047], 0.0);
        }
    }
}

/// A string: harmonics, stronger than the note itself, and some noise.
fn string(hz: f32, rate: f32, n: usize, noise: f32) -> Vec<f32> {
    let mut seed = 1u32;
    (0..n)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let t = i as f64 / rate as f64;
            let v: f64 = [0.15, 1.0, 0.7, 0.5, 0.2].iter().enumerate().map(|(k, a)| a * (std::f64::consts::TAU * hz as f64 * (k + 1) as f64 * t + k as f64).sin()).sum();
            v as f32 * 0.2 + (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * noise
        })
        .collect()
}

#[test]
fn the_tuner_is_right_from_e1_to_e6_at_every_microphone_rate() {
    for rate in [44_100u32, 48_000, 88_200, 96_000, 192_000] {
        for midi in 28..=88 {
            // 7 cents sharp
            let hz = note_hz(midi, 440.0) * 2f32.powf(7.0 / 1200.0);
            let sh = TunerIn::shared();
            let mut ear = Ear::new(sh.clone(), rate, 1);
            ear.hear(&string(hz, rate as f32, rate as usize / 5, 0.01));
            let p = analyze(&TunerIn::window(&sh), ear.rate());
            let cents = 1200.0 * (p.hz.max(1.0) / hz).log2();
            assert!(cents.abs() < 2.0, "{rate} Hz, note {midi}: {cents} cents");
        }
    }
}

#[test]
fn tuner_silence_and_noise_gate() {
    let p = analyze(&vec![0.001; TUNER_WINDOW], 48_000.0);
    assert_eq!(p.hz, -1.0);
    assert_eq!(p.clarity, 0.0);
}

#[test]
fn notes_and_cents() {
    assert_eq!(note_info(440.0, 440.0, false), NoteInfo { name: "A", octave: 4, cents: 0 });
    assert_eq!(note_info(261.63, 440.0, false).name, "C");
    assert_eq!(note_info(261.63, 440.0, false).octave, 4);
    assert_eq!(note_info(466.16, 440.0, true).name, "Bb");
    assert_eq!(note_info(446.0, 440.0, false).cents, 23);
    assert_eq!(note_info(452.0, 440.0, false).cents, 47);
}

#[test]
fn smoother_median_and_hold() {
    let mut s = TunerSmoother::default();
    for hz in [100.0, 300.0, 110.0] {
        s.push(Pitch { hz, clarity: 0.9, rms: 0.1 });
    }
    assert_eq!(s.shown.unwrap().0, 110.0);
    for _ in 0..5 {
        s.push(Pitch::NONE);
    }
    assert!(s.shown.is_some());
    s.push(Pitch::NONE);
    assert!(s.shown.is_none());
}

#[test]
fn note_frequencies() {
    assert!((note_hz(69, 440.0) - 440.0).abs() < 1e-3);
    assert!((note_hz(60, 440.0) - 261.626).abs() < 1e-2);
    assert_eq!(note_info(note_hz(64, 442.0), 442.0, false), NoteInfo { name: "E", octave: 4, cents: 0 });
}

#[test]
fn mixer_pan_law() {
    assert_eq!(pan_gains(1.0, 0.0), (1.0, 1.0));
    assert_eq!(pan_gains(2.0, -1.0), (2.0, 0.0));
    assert_eq!(pan_gains(9.0, 0.5), (2.0, 4.0));
    assert_eq!(pan_gains(-1.0, 0.0), (0.0, 0.0));
}

#[test]
fn wav_header_reads_back() {
    let dir = std::env::temp_dir().join(format!("palco-wavhdr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("t.wav");
    let mut bytes = wav_header(44_100, 4410).to_vec();
    bytes.extend((0..4410).flat_map(|i| (((i as f32 * 0.06).sin() * 9000.0) as i16).to_le_bytes()));
    std::fs::write(&p, bytes).unwrap();
    let (_src, total) = crate::player::open_source(&p, 48_000).unwrap();
    assert!((total - 0.1).abs() < 0.01, "{total}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn metronome_sounds_are_short_and_loud() {
    for k in 0..METRO_SOUNDS.len() {
        for acc in [true, false] {
            let s = metro_sound_pcm(k, acc);
            assert!(!s.is_empty() && s.len() <= 44_100 / 3, "{k}");
            assert!(s.iter().map(|v| v.unsigned_abs()).max().unwrap() > 5000, "{k} audible");
        }
    }
}

#[test]
fn tuner_picks_the_nearest_string() {
    let g = TUNINGS[1].1;
    // a slightly flat low E string
    let (i, c) = nearest_string(81.5, 440.0, g).unwrap();
    assert_eq!(i, 0);
    assert!(c < -5.0 && c > -20.0, "{c}");
    // drop D: 73.4 Hz is the 6th string tuned to D
    assert_eq!(nearest_string(73.42, 440.0, TUNINGS[2].1).unwrap().0, 0);
    // cavaquinho top string D5
    assert_eq!(nearest_string(587.3, 440.0, TUNINGS[7].1).unwrap().0, 3);
    assert!(nearest_string(100.0, 440.0, TUNINGS[0].1).is_none());
}

#[test]
fn resampler_doubles_rate() {
    let mut out = Vec::new();
    Resampler::new(24_000, 48_000).push(&[16384, 16384], &mut out);
    assert_eq!(out.len(), 4);
    assert!((out[1] - 0.25).abs() < 1e-6);
    assert!((out[3] - 0.5).abs() < 1e-6);
}
