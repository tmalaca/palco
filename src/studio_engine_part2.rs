/// Fetch the sound of a web video (YouTube and many other sites) into `out_dir`.
pub fn fetch_link(url: String, out_dir: PathBuf, cancel: Arc<AtomicBool>) -> Receiver<LinkMsg> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = (|| -> Result<(PathBuf, Option<String>), String> {
            if !is_link(&url) {
                return Err(tr("isto não parece um endereço da internet").into());
            }
            let exe = which("yt-dlp").ok_or_else(|| tr("Para usar links, instale primeiro o yt-dlp neste computador, ou escolha um ficheiro de som."))?;
            let js = js_runtime();
            std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let _ = tx.send(LinkMsg::Step(tr("A buscar o áudio…").into(), 0.3));
            let mut child = crate::webimport::quiet_command(&exe)
                // on Windows it would otherwise write accents in the system's old code page
                .args(["--encoding", "utf-8"])
                .args(["--no-playlist", "--newline", "--progress", "--no-colors", "--windows-filenames", "--write-description"])
                .args(js.iter().flat_map(|j| ["--js-runtimes", j.as_str()]))
                .args(["-f", "bestaudio[ext=m4a]/bestaudio[ext=mp3]/best[ext=mp4]/bestaudio/best"])
                .arg("-o")
                .arg(out_dir.join("%(title).80B.%(ext)s"))
                .args(["--print", "after_move:filepath", "--", url.trim()])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            // progress lines ("[download]  42.0% of …") come on either stream
            let mut lines: Vec<Box<dyn Read + Send>> = Vec::new();
            if let Some(o) = child.stdout.take() {
                lines.push(Box::new(o));
            }
            if let Some(e) = child.stderr.take() {
                lines.push(Box::new(e));
            }
            let (ltx, lrx) = channel::<(bool, String)>();
            for (k, s) in lines.into_iter().enumerate() {
                let ltx = ltx.clone();
                std::thread::spawn(move || {
                    for l in lines_lossy(s) {
                        let _ = ltx.send((k == 0, l));
                    }
                });
            }
            drop(ltx);
            let mut path = None;
            let mut last_err = String::new();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    return Err(tr("Cancelado").into());
                }
                match lrx.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok((out, l)) => {
                        let t = l.trim();
                        if let Some(p) = t.strip_prefix("[download]").and_then(|r| r.trim().split('%').next()).and_then(|n| n.trim().parse::<f32>().ok()) {
                            let _ = tx.send(LinkMsg::Step(tr("A buscar o áudio…").into(), 0.3 + 0.7 * (p / 100.0).min(1.0)));
                        } else if out && !t.is_empty() && Path::new(t).is_file() {
                            path = Some(PathBuf::from(t));
                        } else if t.starts_with("ERROR") {
                            last_err = t.trim_start_matches("ERROR:").trim().to_string();
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            match path {
                Some(p) if ok => {
                    let d = p.with_extension("description");
                    let text = std::fs::read_to_string(&d).ok().filter(|t| !t.trim().is_empty());
                    let _ = std::fs::remove_file(&d);
                    Ok((p, text))
                }
                _ => Err(if last_err.is_empty() { tr("não foi possível buscar o áudio deste endereço").into() } else { last_err }),
            }
        })();
        let _ = tx.send(LinkMsg::Done(r));
    });
    rx
}

#[cfg(test)]
mod voiced_tests {
    use super::*;

    #[test]
    fn a_recording_with_nothing_to_hear_says_so() {
        let d = std::env::temp_dir().join(format!("palco-read-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        let tone = |secs: usize, amp: f32| (0..secs * RATE as usize).map(|i| (i as f32 * 0.05).sin() * amp).collect::<Vec<f32>>();
        let file = |n: &str, x: &[f32]| {
            write_wav(&d.join(n), x, x, RATE).unwrap();
            d.join(n)
        };
        assert_eq!(read_song(&file("silent.wav", &tone(8, 0.0))).err(), Some(tr("sem som no ficheiro").to_string()));
        assert!(read_song(&file("two.wav", &tone(2, 0.5))).err().is_some_and(|e| e.contains('5')));
        let whole = file("whole.wav", &tone(20, 0.5));
        assert_eq!(read_song(&whole).unwrap().2, None);
        // a copy that stopped half way: what is there, and a word about it
        let b = std::fs::read(&whole).unwrap();
        std::fs::write(d.join("cut.wav"), &b[..b.len() / 2 + 3]).unwrap();
        let (l, _, cut) = read_song(&d.join("cut.wav")).unwrap();
        assert!((l.len() as f32 / RATE as f32 - 10.0).abs() < 0.2);
        assert!(cut.as_deref().is_some_and(|c| c.contains("0:10") && c.contains("0:20")), "{cut:?}");
        // an MP3 that says how long it is (Xing tag), cut short: the frames it has, and a word about it
        let mut mp3 = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/tone.mp3")).unwrap();
        let xing = mp3.windows(4).position(|w| w == b"Xing").unwrap();
        mp3[xing + 8..xing + 12].copy_from_slice(&400u32.to_be_bytes());
        let body = mp3[20..].to_vec();
        mp3.extend_from_slice(&body);
        std::fs::write(d.join("cut.mp3"), &mp3).unwrap();
        let (l, _, cut) = read_song(&d.join("cut.mp3")).unwrap();
        assert!(l.len() as f32 / RATE as f32 > 5.0, "{}", l.len() as f32 / RATE as f32);
        assert!(cut.as_deref().is_some_and(|c| c.contains("0:06") && c.contains("0:10")), "{cut:?}");
        // an MP3 without such a tag: the length is a guess, so nothing is said about a cut
        assert_eq!(cut_message(6.0, 10.0, false), None);
        assert_eq!(cut_message(1.5, 3.0, true), None);
        assert!(cut_message(6.0, 10.0, true).is_some_and(|c| c.contains("0:06") && c.contains("0:10")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_real_graphics_card_comes_first() {
        assert!(gpu_rank("NVIDIA GeForce RTX 5060 Laptop GPU") > gpu_rank("Intel(R) Graphics (RPL-S)"));
        assert!(gpu_rank("AMD Radeon RX 7600") > gpu_rank("AMD Radeon(TM) Graphics"));
        assert!(gpu_rank("llvmpipe (LLVM 19.1.7, 256 bits)") < 0);
    }

    #[test]
    fn only_the_singing_goes_to_whisper() {
        // 20 s quiet, 10 s "voice", 30 s quiet, 10 s voice
        let mut a = vec![0f32; 70 * 16_000];
        for t in (20 * 16_000..30 * 16_000).chain(60 * 16_000..70 * 16_000) {
            a[t] = (t as f32 * 0.05).sin() * 0.5;
        }
        let (short, map) = voiced_only(&a);
        assert_eq!(map.len(), 2);
        assert!(short.len() < 23 * 16_000, "{}", short.len() / 16_000);
        // times come back to the recording
        assert!((unmap(&map, 0.5) - 20.0).abs() < 0.06);
        let second = map[1].0;
        assert!((unmap(&map, second + 1.0) - 60.5).abs() < 0.06);
    }
}

#[cfg(test)]
mod download_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A server on this computer that answers once with `body`, saying it is `says` long.
    fn serve(body: &'static [u8], says: usize, stay: Duration) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/m", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let _ = s.read(&mut [0; 2048]);
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {says}\r\n\r\n").as_bytes());
            let _ = s.write_all(body);
            std::thread::sleep(stay);
        });
        at
    }

    fn folder() -> PathBuf {
        let d = std::env::temp_dir().join(format!("palco-models-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// SHA-256 of "modelo"
    const SUM: &str = "8cce676e2f83bf17677057a2ed35e199bb465755e22987c1cff8c9e8bcd1e480";

    #[test]
    fn a_whole_file_is_kept_and_a_damaged_one_is_not() {
        let d = folder();
        let go = AtomicBool::new(false);
        let mut heard = 0;
        fetch_file(&serve(b"modelo", 6, Duration::ZERO), &d.join("a"), SUM, &go, |n| heard += n).unwrap();
        assert_eq!((std::fs::read(d.join("a")).unwrap().as_slice(), heard), (&b"modelo"[..], 6));
        // other content, and a connection that falls half way
        assert!(fetch_file(&serve(b"modela", 6, Duration::ZERO), &d.join("b"), SUM, &go, |_| ()).is_err());
        assert!(fetch_file(&serve(b"mod", 6, Duration::ZERO), &d.join("b"), SUM, &go, |_| ()).is_err());
        assert!(fetch_file("http://127.0.0.1:1/m", &d.join("b"), SUM, &go, |_| ()).is_err(), "no network");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing left behind");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cancel_is_answered_while_the_network_is_silent() {
        let d = folder();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            s2.store(true, Ordering::Relaxed);
        });
        let t = Instant::now();
        assert!(fetch_file(&serve(b"mod", 6, Duration::from_secs(8)), &d.join("a"), SUM, &stop, |_| ()).is_err());
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_model_cut_short_is_asked_for_again() {
        let d = folder();
        assert_eq!(missing_models(&d).len(), 3);
        for (m, size) in MODELS.iter().zip(SIZES) {
            std::fs::File::create(d.join(m.0)).unwrap().set_len(size).unwrap();
        }
        assert!(missing_models(&d).is_empty());
        std::fs::write(d.join(MODELS[1].0), "half").unwrap();
        assert_eq!(missing_models(&d), [MODELS[1]]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}

#[cfg(test)]
mod ort_tests {
    /// The voice model and the chord model (and a second analysis) all get the
    /// runtime: ONNX Runtime refuses a second environment in one process.
    #[test]
    fn every_model_gets_the_one_runtime() {
        assert!(super::runtime().is_ok());
        assert!(super::runtime().is_ok());
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;

    #[test]
    fn programs_are_looked_for_in_whole_paths_only() {
        let d = std::env::temp_dir().join(format!("palco-which-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("tool{}", std::env::consts::EXE_SUFFIX)), "").unwrap();
        assert!(find_program("tool", ["/none".into(), d.clone()].into_iter()).is_some());
        assert!(find_program("Cargo.toml", [PathBuf::from(".")].into_iter()).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn links_are_recognised() {
        assert!(is_link("https://www.youtube.com/watch?v=abc123"));
        assert!(!is_link("ficheiro.mp3"));
        assert!(!is_link("https://a b"));
    }

    /// An accent in the old Windows code page must not hide the lines after it.
    #[test]
    fn a_badly_written_accent_does_not_stop_the_reading() {
        let l: Vec<String> = lines_lossy(&b"Ambr\xf3sio.m4a\r\n[download] 100%\r\n"[..]).collect();
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].trim(), "[download] 100%");
    }

    /// Needs the internet and yt-dlp: PALCO_LINK_TEST=<url>
    #[test]
    #[ignore]
    fn fetches_a_link() {
        let url = std::env::var("PALCO_LINK_TEST").unwrap();
        let out = std::env::temp_dir().join("palco-link-test");
        let rx = fetch_link(url, out, Arc::new(AtomicBool::new(false)));
        loop {
            match rx.recv().unwrap() {
                LinkMsg::Step(s, p) => eprintln!("{p:.2} {s}"),
                LinkMsg::Done(r) => {
                    let (p, desc) = r.unwrap();
                    eprintln!("got {}", p.display());
                    if let Some(l) = desc.as_deref().and_then(studio::lyrics_from_description) {
                        eprintln!("lyrics in the description:\n{l}");
                    }
                    let (_, total) = crate::player::open_source(&p, RATE).unwrap();
                    assert!(total > 10.0 || total == 0.0);
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod whisper_experiments {
    use super::*;

    /// PALCO_STUDIO_DUMP=dir PALCO_WX=cur|seg|nc PALCO_WX_END=95
    #[test]
    #[ignore]
    fn whisper_settings() {
        use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
        let dir = PathBuf::from(std::env::var("PALCO_STUDIO_DUMP").unwrap());
        let mode = std::env::var("PALCO_WX").unwrap_or_default();
        let b = std::fs::read(dir.join(if mode.contains("mix") { "mix.f32" } else { "voice.f32" })).unwrap();
        let voice: Vec<f32> = b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        let end: f32 = std::env::var("PALCO_WX_END").ok().and_then(|s| s.parse().ok()).unwrap_or(95.0);
        let start: f32 = std::env::var("PALCO_WX_START").ok().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let v16 = studio::resample_mono(&voice[(start * RATE as f32) as usize..((end * RATE as f32) as usize).min(voice.len())], RATE, 16_000);
        let models = dirs::data_dir().unwrap().join("com.tmalaca.palco/modelos");
        let ctx = WhisperContext::new_with_params(models.join(MODELS[1].0).to_str().unwrap(), WhisperContextParameters::default()).unwrap();
        let mut st = ctx.create_state().unwrap();
        let mut p = if mode.contains("greedy") { FullParams::new(SamplingStrategy::Greedy { best_of: 1 }) } else { FullParams::new(SamplingStrategy::BeamSearch { beam_size: 3, patience: -1.0 }) };
        p.set_n_threads(std::env::var("PALCO_WX_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(8));
        p.set_language(Some("pt"));
        let t0 = std::time::Instant::now();
        p.set_token_timestamps(true);
        if mode.contains("cur") || mode == "nc" {
            p.set_max_len(1);
            p.set_split_on_word(true);
        }
        if mode.contains("seg") {
            p.set_no_context(true);
        }
        if mode == "nc" {
            p.set_no_context(true);
        }
        st.full(p, &v16).unwrap();
        eprintln!("whisper took {:.1} s", t0.elapsed().as_secs_f32());
        for s in st.as_iter() {
            eprintln!("{:>6.1} {:>6.1} {}", s.start_timestamp() as f32 / 100.0, s.end_timestamp() as f32 / 100.0, s.to_str_lossy().unwrap_or_default());
        }
    }
}
