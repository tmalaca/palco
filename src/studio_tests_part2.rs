/// The bass note of each stretch of a dumped recording (the band without
/// the voice), to check where the chords really change.
/// PALCO_STUDIO_DUMP=dir PALCO_BASS="from,step,count"
#[test]
#[ignore]
fn dumped_bass() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
    let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
    let band: Vec<f32> = mix.iter().zip(&voice).map(|(a, b)| a - b).collect();
    let v: Vec<f32> = std::env::var("PALCO_BASS").unwrap().split(',').map(|x| x.parse().unwrap()).collect();
    let sr = 44_100.0;
    let names = ["A", "Bb", "B", "C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#"];
    for i in 0..v[2] as usize {
        let a = v[0] + i as f32 * v[1];
        let seg = &band[((a + 0.03) * sr) as usize..((a + v[1] - 0.03) * sr) as usize];
        let n = seg.len();
        let mut e = [0.0f32; 12];
        for (k, ek) in e.iter_mut().enumerate() {
            // the note in the two lowest octaves (A1..G#3)
            for oct in [1.0, 2.0, 4.0] {
                let f = 55.0 * 2f32.powf(k as f32 / 12.0) * oct;
                let w = 2.0 * std::f32::consts::PI * f / sr;
                let (mut s1, mut s2) = (0.0f32, 0.0f32);
                for (j, x) in seg.iter().enumerate() {
                    let h = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * j as f32 / n as f32).cos();
                    let s0 = x * h + 2.0 * w.cos() * s1 - s2;
                    s2 = s1;
                    s1 = s0;
                }
                *ek += (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).sqrt() / oct;
            }
        }
        let mut o: Vec<usize> = (0..12).collect();
        o.sort_by(|x, y| e[*y].partial_cmp(&e[*x]).unwrap());
        eprintln!("{:>7.2} {:>3} {:>3} {:.2}", a, names[o[0]], names[o[1]], e[o[0]] / e[o[1]]);
    }
    // the beats found, in the stretch
    {
        let (_, beats) = detect_beats(&mix, 44_100);
        let (t0, t1) = (v[0], v[0] + v[1] * v[2]);
        let shown: Vec<String> = beats.iter().filter(|b| **b >= t0 && **b <= t1).map(|b| format!("{b:.2}")).collect();
        eprintln!("beats {}", shown.join(" "));
    }
    // PALCO_VOICE=1: the voice level, 10 per second
    if std::env::var_os("PALCO_VOICE").is_some() {
        let lv = levels(&voice, 44_100);
        let (t0, t1) = (v[0], v[0] + v[1] * v[2]);
        let mut line = String::new();
        for (i, l) in lv.iter().enumerate() {
            let t = i as f32 * PEAK_DT;
            if t < t0 || t > t1 {
                continue;
            }
            line += &format!("{:>6.2} {:.2} {}\n", t, l, "#".repeat((l * 40.0) as usize));
        }
        eprint!("{line}");
    }
    // PALCO_CHORD_MODEL: the model's own chord, frame by frame (runs)
    #[cfg(feature = "studio")]
    if let Some(m) = std::env::var_os("PALCO_CHORD_MODEL") {
        let fc = crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap();
        let cn = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
        let name = |k: usize| if k == 24 { "N".to_string() } else if k >= 12 { format!("{}m", cn[k - 12]) } else { cn[k].to_string() };
        let (t0, t1) = (v[0], v[0] + v[1] * v[2]);
        let mut run: Option<(usize, f32)> = None;
        for (i, p) in fc.probs.iter().enumerate() {
            let t = i as f32 * fc.dt;
            if t < t0 || t > t1 {
                continue;
            }
            let k = (0..25).max_by(|a, b| p[*a].partial_cmp(&p[*b]).unwrap()).unwrap();
            if run.map(|r| r.0) != Some(k) {
                if let Some((rk, rt)) = run {
                    eprintln!("model {:>7.2} {:>7.2} {}", rt, t, name(rk));
                }
                run = Some((k, t));
            }
        }
    }
}

#[cfg(feature = "studio")]
#[test]
#[ignore]
fn dumped_recording() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
    let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
    let mut words: Vec<Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap()).unwrap();
    // PALCO_STUDIO_LYRICS=file: the right lyrics laid over what was heard
    if let Some(f) = std::env::var_os("PALCO_STUDIO_LYRICS") {
        let on = voice_onsets(&voice, 44_100);
        let mut w = words.clone();
        settle_on_voice(&mut w, &on);
        words = fit_lyrics_on(&w, &std::fs::read_to_string(f).unwrap(), &on);
        settle_on_voice(&mut words, &on);
        for w in &words {
            if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                eprintln!("{:>6.2} {:>6.2} {} {}", w.start, w.end, w.brk, w.text);
            }
        }
    }
    // PALCO_CHORD_MODEL=<onnx>: the chords from the ChordMini model
    let frames = std::env::var_os("PALCO_CHORD_MODEL").filter(|m| !m.is_empty()).map(|m| crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap());
    let a = analyse_with(&mix, Some(&voice), 44_100, words, frames.as_ref());
    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
        for c in &a.chords {
            eprintln!("{:>7.2} {:>7.2} {}", c.start, c.end, chord_name(c, a.key));
        }
    }
    eprintln!("tempo {} meter {} key {} chorus {}", a.tempo, a.meter, key_name(a.key), a.chorus_found);
    for s in &a.sections {
        eprintln!("{:>6.1}–{:>6.1} {}", s.start, s.end, s.part.name());
    }
    eprintln!("{}", chart(&a, "?", "", |p| p.name().to_string()));
}
