use super::*;

#[test]
fn correcting_the_key_transposes_the_chords_and_keeps_their_spelling() {
    let mut a = Analysis {
        key: (7, false),
        chords: vec![
            ChordSpan { start: 0.0, end: 1.0, root: 7, minor: false },
            ChordSpan { start: 1.0, end: 2.0, root: 4, minor: true },
        ],
        ..Default::default()
    };
    transpose(&mut a, 2);
    assert_eq!(a.key, (9, false));
    assert_eq!(a.chords.iter().map(|c| chord_name(c, a.key)).collect::<Vec<_>>(), ["A", "F#m"]);
    transpose(&mut a, -2);
    assert_eq!(a.key, (7, false));
    assert_eq!(a.chords.iter().map(|c| chord_name(c, a.key)).collect::<Vec<_>>(), ["G", "Em"]);
    transpose(&mut a, -1);
    assert_eq!(a.key, (6, false));
    assert_eq!(a.chords[0].root, 6);
}

#[test]
fn the_relative_key_changes_the_key_and_not_the_chords() {
    let mut a = Analysis {
        key: (9, true),
        chords: vec![ChordSpan { start: 0.0, end: 1.0, root: 9, minor: true }],
        ..Default::default()
    };
    relative_key(&mut a);
    assert_eq!(a.key, (0, false));
    assert_eq!(a.chords[0].root, 9);
    relative_key(&mut a);
    assert_eq!(a.key, (9, true));
}

#[test]
fn doubling_the_tempo_adds_the_beats_between_and_keeps_the_downbeat() {
    let mut a = Analysis { tempo: 100.0, duration: 4.0, beats: vec![0.0, 0.6, 1.2, 1.8], downbeat: 1, ..Default::default() };
    double_tempo(&mut a);
    assert_eq!(a.tempo, 200.0);
    assert_eq!(a.downbeat, 2);
    assert_eq!(a.beats.len(), 8);
    assert!((a.beats[1] - 0.3).abs() < 1e-4);
    assert!((a.beats[7] - 2.1).abs() < 1e-4);
    let mut one = Analysis { tempo: 90.0, duration: 1.0, beats: vec![0.2], ..Default::default() };
    double_tempo(&mut one);
    assert_eq!(one.beats.len(), 2);
}

#[test]
fn halving_the_tempo_keeps_every_other_beat() {
    let mut a = Analysis { tempo: 168.0, duration: 3.0, beats: vec![0.0, 0.357, 0.714, 1.071, 1.429], downbeat: 0, ..Default::default() };
    halve_tempo(&mut a);
    assert_eq!(a.tempo, 84.0);
    assert_eq!(a.beats, vec![0.0, 0.714, 1.429]);
}

#[test]
fn nudging_and_meter_stay_in_range() {
    let mut a = Analysis { tempo: 99.6, meter: 4, ..Default::default() };
    nudge_tempo(&mut a, 1.0);
    assert_eq!(a.tempo, 101.0);
    nudge_tempo(&mut a, -1.0);
    assert_eq!(a.tempo, 100.0);
    let mut low = Analysis { tempo: 20.0, ..Default::default() };
    nudge_tempo(&mut low, -5.0);
    assert_eq!(low.tempo, 20.0);
    set_meter(&mut a, 3);
    assert_eq!(a.meter, 3);
    set_meter(&mut a, 0);
    assert_eq!(a.meter, 3);
}

/// A synthetic song: plucked triads with harmonics and a click on each beat.
fn synth(chords: &[(usize, bool)], beats_per_chord: usize, bpm: f32, rate: u32) -> Vec<f32> {
    let beat = 60.0 / bpm;
    let n = (chords.len() * beats_per_chord) as f32 * beat;
    let len = (n * rate as f32) as usize;
    let mut x = vec![0f32; len];
    for (ci, (root, minor)) in chords.iter().enumerate() {
        let notes = [*root as f32, *root as f32 + if *minor { 3.0 } else { 4.0 }, *root as f32 + 7.0];
        for b in 0..beats_per_chord {
            let t0 = ((ci * beats_per_chord + b) as f32 * beat * rate as f32) as usize;
            let dur = (beat * rate as f32) as usize;
            for (k, nn) in notes.iter().enumerate() {
                let f = 130.81 * 2f32.powf(nn / 12.0);
                for i in 0..dur.min(len - t0) {
                    let t = i as f32 / rate as f32;
                    let env = (-t * 3.0).exp();
                    let mut v = 0.0;
                    for h in 1..5 {
                        v += (2.0 * std::f32::consts::PI * f * h as f32 * t).sin() / h as f32;
                    }
                    x[t0 + i] += 0.12 * env * v * if k == 0 { 1.2 } else { 1.0 };
                }
            }
            // bass note on the root
            let fb = 65.41 * 2f32.powf(*root as f32 / 12.0);
            for i in 0..dur.min(len - t0) {
                let t = i as f32 / rate as f32;
                x[t0 + i] += 0.15 * (-t * 2.0).exp() * (2.0 * std::f32::consts::PI * fb * t).sin();
            }
            // click
            for i in 0..200.min(len - t0) {
                x[t0 + i] += 0.3 * (1.0 - i as f32 / 200.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
    }
    x
}

#[test]
fn finds_tempo_and_chords_of_a_synthetic_song() {
    let rate = 22_050;
    // C G Am F, twice, one bar of 4 each, 100 BPM
    let seq = [(0, false), (7, false), (9, true), (5, false), (0, false), (7, false), (9, true), (5, false)];
    let x = synth(&seq, 4, 100.0, rate);
    let (tempo, beats) = detect_beats(&x, rate);
    assert!((tempo - 100.0).abs() < 4.0, "tempo {tempo}");
    let dur = x.len() as f32 / rate as f32;
    let cr = detect_chords(&x, rate, &beats, dur);
    let (chords, key, meter) = (cr.spans, cr.key, cr.meter);
    let names: Vec<String> = chords.iter().map(|c| chord_name(c, key)).collect();
    let mut seen = names.clone();
    seen.dedup();
    assert_eq!(&seen[..4], &["C", "G", "Am", "F"], "{names:?}");
    assert_eq!(key, (0, false));
    assert_eq!(meter, 4);
}

fn w(text: &str, start: f32) -> Word {
    Word { text: text.into(), start, end: start + 0.4, brk: 0 }
}

fn sung(lines: &[&str], start: f32, line_gap: f32) -> (Vec<Word>, f32) {
    let mut out = Vec::new();
    let mut t = start;
    for l in lines {
        for (i, word) in l.split_whitespace().enumerate() {
            let txt = if i == 0 { word.to_string() } else { word.to_lowercase() };
            out.push(w(&txt, t));
            t += 0.5;
        }
        t += line_gap;
    }
    (out, t)
}

#[test]
fn the_lines_that_come_back_are_the_chorus() {
    let verse1 = ["Walking down the road today", "Thinking of the things I say", "Every step another way", "Nothing ever wants to stay"];
    let chorus = ["Sing it loud and sing it high", "Underneath the open sky"];
    let verse2 = ["Morning comes and light is new", "All the colours coming through", "Something old and something blue", "Every road comes back to you"];
    let mut words = Vec::new();
    let mut t = 8.0;
    for block in [&verse1[..], &chorus[..], &verse2[..], &chorus[..]] {
        let (ws, end) = sung(block, t, 1.4);
        words.extend(ws);
        t = end + 3.0;
    }
    let dur = t + 6.0;
    let beats: Vec<f32> = (0..(dur * 2.0) as usize).map(|i| i as f32 * 0.5).collect();
    let a = Analysis { duration: dur, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
    let (secs, found) = find_sections(&a);
    assert!(found);
    let parts: Vec<Part> = secs.iter().map(|s| s.part).collect();
    assert_eq!(parts.first(), Some(&Part::Intro), "{secs:?}");
    assert_eq!(parts.iter().filter(|p| **p == Part::Chorus).count(), 2, "{secs:?}");
    assert!(parts.iter().filter(|p| **p == Part::Verse).count() >= 2, "{secs:?}");
    // the chorus is found where its words are
    let ch = secs.iter().find(|s| s.part == Part::Chorus).unwrap();
    let first_chorus_word = a.words.iter().find(|w| w.text == "Sing").unwrap();
    assert!((ch.start - first_chorus_word.start).abs() < 1.0, "{ch:?}");
}

#[test]
fn stanzas_nobody_heard_do_not_run_past_the_end() {
    let (heard, end) = sung(&["Walking down the road today", "Thinking of the things I say"], 2.0, 1.0);
    let unheard = ["Morning comes and light is new\nAll the colours coming through", "Nobody knows where rivers go\nUnder bridges made of snow", "Seven birds upon a wire\nWaiting for the winter fire"];
    let lyrics = format!("Walking down the road today\nThinking of the things I say\n\n{}", unheard.join("\n\n"));
    let beats: Vec<f32> = (0..(end * 2.0) as usize).map(|i| i as f32 * 0.5).collect();
    let a = Analysis { duration: end, tempo: 120.0, beats, meter: 4, words: fit_lyrics(&heard, &lyrics), ..Default::default() };
    let (secs, _) = find_sections(&a);
    assert!(secs.iter().all(|s| s.start < s.end && s.end <= end), "{end}: {secs:?}");
    assert_eq!(secs.last().unwrap().end, end);
    let song = chart(&Analysis { sections: secs, ..a }, "T", "A", |p| format!("{p:?}"));
    assert!(song.contains("Waiting for the winter"), "{song}");
}

#[test]
fn what_comes_back_before_and_after_the_chorus() {
    // verse, pre-chorus, chorus, a short tag after it; twice; then the
    // chorus once more at the end
    let verse1 = ["Walking down the road today", "Thinking of the things I say"];
    let verse2 = ["Morning comes and light is new", "All the colours coming through"];
    let pre = ["Hold on hold on we are almost there", "Hold on the night is cold out there"];
    let chorus = ["Sing it loud and sing it high", "Underneath the open sky", "Every heart will learn to fly", "Never ever say goodbye"];
    let tag = ["Oh oh oh yeah oh oh oh", "Oh oh oh yeah oh oh oh"];
    let end = chorus;
    let mut words = Vec::new();
    let mut t = 8.0;
    let mut at: Vec<(Part, f32)> = Vec::new();
    for (part, block) in [(Part::Verse, &verse1[..]), (Part::PreChorus, &pre[..]), (Part::Chorus, &chorus[..]), (Part::Bridge, &tag[..]), (Part::Verse, &verse2[..]), (Part::PreChorus, &pre[..]), (Part::Chorus, &chorus[..]), (Part::Bridge, &tag[..]), (Part::Chorus, &end[..])] {
        at.push((part, t));
        let (ws, e) = sung(block, t, 1.4);
        words.extend(ws);
        t = e + 1.0;
        if part == Part::Bridge {
            t += 10.0;
        }
    }
    let dur = t + 6.0;
    let beats: Vec<f32> = (0..(dur * 2.0) as usize).map(|i| i as f32 * 0.5).collect();
    let a = Analysis { duration: dur, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
    let (secs, found) = find_sections(&a);
    assert!(found);
    // each part is found where it was sung
    for (part, t) in &at {
        let s = secs.iter().find(|s| s.start <= t + 0.6 && s.end > t + 0.6).unwrap();
        assert_eq!(s.part, *part, "at {t}: {secs:?}");
    }
}

#[test]
fn a_fast_or_slow_beat_is_not_heard_at_another_speed() {
    for bpm in [66.0, 84.0, 168.0] {
        let x = synth(&[(9, true), (5, false), (0, false), (7, false)].repeat(4), 4, bpm, 22_050);
        let (tempo, _) = detect_beats(&x, 22_050);
        assert!((tempo - bpm).abs() <= 0.5, "{bpm} heard as {tempo}");
    }
}

#[test]
fn the_tempo_is_not_rounded_to_the_step_of_the_search() {
    for bpm in [84.0, 97.0, 110.0, 126.0, 133.0, 140.0] {
        let x = synth(&[(9, true), (5, false), (0, false), (7, false)].repeat(4), 4, bpm, 22_050);
        let (tempo, _) = detect_beats(&x, 22_050);
        assert!((tempo - bpm).abs() <= 0.5, "{bpm} heard as {tempo}");
    }
}

#[test]
fn words_written_late_go_back_to_where_they_are_sung() {
    // sung at uneven moments, with a second syllable in some words
    let sung: Vec<f32> = (0..24).map(|i| 5.0 + i as f32 * 0.6 + [0.0, 0.07, -0.05, 0.11][i % 4]).collect();
    let mut on: Vec<(f32, f32)> = sung.iter().map(|t| (*t, 5.0)).collect();
    on.extend(sung.iter().step_by(3).map(|t| (t + 0.19, 3.0)));
    on.sort_by(|a, b| a.0.total_cmp(&b.0));
    let late = |by: f32, n: usize| -> Vec<Word> { sung[..n].iter().enumerate().map(|(i, t)| w("la", t + by + [0.02, -0.02, 0.01][i % 3])).collect() };
    let off = |ws: &[Word]| ws.iter().zip(&sung).map(|(w, t)| (w.start - t).abs()).fold(0.0, f32::max);
    let mut ws = late(0.26, 24);
    undo_lateness(&mut ws, &on);
    assert!(off(&ws) < 0.05, "{}", off(&ws));
    // right already, or too few to tell: left alone
    for mut ws in [late(0.0, 24), late(0.26, 4)] {
        let before = ws.clone();
        undo_lateness(&mut ws, &on);
        assert!(ws.iter().zip(&before).all(|(a, b)| a.start == b.start));
    }
}

#[test]
fn a_word_written_just_after_the_voice_is_not_thrown_away() {
    // the voice is heard from 1 s to 2 s
    let lv: Vec<f32> = (0..200).map(|i| if (20..40).contains(&i) { 0.8 } else { 0.0 }).collect();
    let word = |t: &str, a: f32, b: f32| Word { text: t.into(), start: a, end: b, brk: 0 };
    let kept = sung_words(vec![word("my", 1.2, 1.6), word(".", 1.6, 1.7), word("darling.", 2.3, 2.35), word("Thanks", 6.0, 6.5)], &lv);
    assert_eq!(kept.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["my", "darling."]);
}

#[test]
fn the_last_word_sung_stays_in_its_part_and_the_solo_starts_on_a_bar() {
    // 120 BPM: bars of 2 s; sung from 4 s to 13 s, then nobody
    let mut words: Vec<Word> = (0..18).map(|i| w("la", 4.0 + i as f32 * 0.5)).collect();
    words.push(Word { text: "fim".into(), start: 12.96, end: 13.01, brk: 0 });
    let a = Analysis {
        duration: 40.0,
        tempo: 120.0,
        meter: 4,
        beats: (0..80).map(|i| i as f32 * 0.5).collect(),
        chords: vec![ChordSpan { start: 0.0, end: 14.0, root: 0, minor: false }, ChordSpan { start: 14.0, end: 40.0, root: 9, minor: true }],
        words,
        ..Default::default()
    };
    let (secs, _) = find_sections(&a);
    assert_eq!(secs.last().map(|s| (s.part, s.start)), Some((Part::Outro, 14.0)), "{secs:?}");
    let t = chart(&Analysis { sections: secs, ..a }, "x", "", |p| p.name().to_string());
    assert!(t.contains("fim\n") && t.trim_end().ends_with(":\n[Am]"), "{t}");
}

#[test]
fn a_recording_nobody_sings_in_is_one_instrumental_part() {
    let mix = synth(&[(9, true), (5, false), (0, false), (7, false)].repeat(3), 4, 100.0, 22_050);
    // what the separation leaves of the band is not a voice
    let left: Vec<f32> = mix.iter().enumerate().map(|(i, v)| if (i / 40_000) % 2 == 0 { v * 0.003 } else { 0.0 }).collect();
    assert!(!somebody_sings(&mix, &left));
    let a = analyse_with(&mix, Some(&left), 22_050, Vec::new(), None);
    assert_eq!(a.sections.iter().map(|s| s.part).collect::<Vec<_>>(), [Part::Instrumental]);
    // a quiet singer is one
    let sung: Vec<f32> = mix.iter().map(|v| v * 0.1).collect();
    assert!(somebody_sings(&mix, &sung));
}

#[test]
fn a_word_goes_to_the_start_beside_it_even_when_the_one_before_lost_a_syllable() {
    // "to-night my": only one start was heard for "tonight"
    let mut ws = vec![w("tonight,", 30.59), w("my", 31.27)];
    settle_on_voice(&mut ws, &[(30.59, 5.0), (31.21, 5.0), (31.8, 5.0)]);
    assert_eq!(ws[1].start, 31.21);
}

#[test]
fn a_word_does_not_start_on_its_own_second_syllable() {
    // measured: "esta noite" sung at 27.14 and 27.86, "muda de" at 48.57 and
    // 49.29, "dorme na" at 14.29 and 15.00 (a consonant, then its vowel)
    let settled = |words: &[(&str, f32)], on: &[f32]| {
        let mut ws: Vec<Word> = words.iter().map(|(t, s)| w(t, *s)).collect();
        settle_on_voice(&mut ws, &on.iter().map(|t| (*t, 5.0)).collect::<Vec<_>>());
        ws.iter().map(|w| w.start).collect::<Vec<_>>()
    };
    assert_eq!(settled(&[("esta", 27.29), ("noite.", 28.07)], &[27.14, 27.26, 27.37, 27.84, 28.17])[1], 27.84);
    assert_eq!(settled(&[("muda", 48.73), ("de", 49.35)], &[48.56, 48.82, 49.26, 50.0]), [48.56, 49.26]);
    assert_eq!(settled(&[("dorme", 14.43), ("na", 15.07)], &[14.28, 14.37, 14.99, 15.1])[1], 14.99);
    // a word whose other syllables are heard after it stays
    assert_eq!(settled(&[("a", 10.0), ("noite", 10.6)], &[10.0, 10.3, 10.6, 10.9])[1], 10.6);
}

#[test]
fn words_sit_on_the_syllables_sung() {
    let w = |t: &str, s: f32, e: f32| Word { text: t.into(), start: s, end: e, brk: 0 };
    // heard a little late and a little early; the voice starts each syllable
    let mut ws = vec![w("Se", 1.2, 1.4), w("fores", 1.45, 2.0), w("tu", 2.05, 2.3)];
    let on = [(1.0, 5.0), (1.5, 5.0), (1.75, 4.0), (2.15, 5.0)];
    settle_on_voice(&mut ws, &on);
    assert_eq!(ws.iter().map(|w| w.start).collect::<Vec<_>>(), vec![1.0, 1.5, 2.15]);
    assert!(ws[0].end <= ws[1].start && ws[1].end <= ws[2].start);
    // never onto the last syllable of the word before ("fo-res": 1.5 and 1.75)
    let mut ws = vec![w("fores", 1.5, 1.9), w("tu", 1.95, 2.3)];
    settle_on_voice(&mut ws, &[(1.5, 5.0), (1.75, 5.0)]);
    assert_eq!(ws[1].start, 1.95);
}

#[test]
fn lyric_words_not_heard_go_where_the_voice_sings_them() {
    // heard: "canta" and "Marília"; the lyrics have "canta ao Marília"
    let w = |t: &str, s: f32, e: f32| Word { text: t.into(), start: s, end: e, brk: 0 };
    let heard = vec![w("canta", 10.0, 10.5), w("Marília", 11.0, 12.0)];
    let on = [(10.0, 5.0), (10.3, 4.0), (10.7, 5.0), (11.0, 5.0)];
    let got = fit_lyrics_on(&heard, "canta ao Marília", &on);
    assert_eq!(got.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["canta", "ao", "Marília"]);
    // "ao" on the voice's start at 10.7, not halfway by its letters
    assert!((got[1].start - 10.7).abs() < 0.01, "{got:?}");
    // without the voice, as before: spread between its neighbours
    let old = fit_lyrics(&heard, "canta ao Marília");
    assert!(old[1].start > 10.4 && old[1].start < 11.0, "{old:?}");
}

#[test]
fn a_chorus_given_once_is_sung_each_time() {
    // the lyrics give the chorus once; it is sung twice, misheard the
    // second time ("cantar" for "contar"), with a line the lyrics lack
    let w = |t: &str, s: f32| Word { text: t.into(), start: s, end: s + 0.4, brk: 0 };
    let mut heard = Vec::new();
    let mut t = 1.0;
    let say = |line: &str, heard: &mut Vec<Word>, t: &mut f32| {
        for x in line.split_whitespace() {
            heard.push(w(x, *t));
            *t += 0.5;
        }
        *t += 1.0;
    };
    say("o barco desce o rio devagar", &mut heard, &mut t);
    say("a lua acende a serra inteira", &mut heard, &mut t);
    say("vem comigo ver o mar", &mut heard, &mut t);
    say("sempre a contar estrelas", &mut heard, &mut t);
    say("o vento leva a voz do norte", &mut heard, &mut t);
    say("vem comigo ver o mar", &mut heard, &mut t);
    say("sempre a cantar estrelas", &mut heard, &mut t);
    say("dança dança roda roda gira", &mut heard, &mut t);
    let lyrics = "O barco desce o rio devagar\nA lua acende a serra inteira\nVem comigo ver o mar\nSempre a contar estrelas\nO vento leva a voz do norte";
    let got = fit_lyrics(&heard, lyrics);
    let text: Vec<&str> = got.iter().map(|w| w.text.as_str()).collect();
    let s = text.join(" ");
    // the chorus comes back with the lyrics' words, the line not in them as heard
    assert_eq!(s.matches("Vem comigo ver o mar Sempre a contar estrelas").count(), 2, "{s}");
    assert!(s.ends_with("dança dança roda roda gira"), "{s}");
    // in time order
    assert!(got.windows(2).all(|p| p[0].start < p[1].start), "{got:?}");
    // one block of lyrics: no stanzas from it, the parts come from what repeats
    assert!(got.iter().all(|w| w.brk <= 1));
}

#[test]
fn a_part_the_person_named() {
    let w = |t: &str, s: f32| Word { text: t.into(), start: s, end: s + 0.8, brk: 0 };
    let words = vec![w("Sol", 1.0), w("nasceu", 2.0), w("Ah", 9.0), w("ah", 10.0)];
    let beats: Vec<f32> = (0..40).map(|i| i as f32 * 0.5).collect();
    let mut a = Analysis { duration: 16.0, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
    a.sections = vec![Section { start: 0.0, end: 8.0, part: Part::Verse }, Section { start: 8.0, end: 16.0, part: Part::Verse }];
    a.part_names = vec!["Interlúdio".into()];
    set_part(&mut a.sections, 8.0, 16.0, Part::Custom(0));
    let t = chart(&a, "x", "", |p| p.title(&a.part_names, |n| n.to_string()));
    assert!(t.contains("Interlúdio:\nAh ah"), "{t}");
    assert!(t.contains("Verso:\nSol nasceu"), "{t}");
}

#[test]
fn lyrics_with_part_names_keep_them() {
    // every stanza under a heading: the headings give the parts
    let heard: Vec<Word> = "um dois três quatro cinco seis sete oito nove dez onze doze".split(' ').enumerate().map(|(i, t)| Word { text: t.into(), start: 2.0 + i as f32 * 2.0, end: 3.5 + i as f32 * 2.0, brk: 0 }).collect();
    let lyrics = "Verso 1:\num dois três\n\nPré-Refrão:\nquatro cinco seis\n\nRefrão:\nsete oito nove\n\nPonte:\ndez onze doze\n";
    let words = fit_lyrics(&heard, lyrics);
    let beats: Vec<f32> = (0..60).map(|i| i as f32 * 0.5).collect();
    let a = Analysis { duration: 28.0, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
    let (secs, _) = find_sections(&a);
    let parts: Vec<Part> = secs.iter().map(|s| s.part).filter(|p| *p != Part::Intro && *p != Part::Outro).collect();
    assert_eq!(parts, vec![Part::Verse, Part::PreChorus, Part::Chorus, Part::Bridge], "{secs:?}");
}

#[test]
fn marking_a_range_replaces_and_cuts_parts() {
    let mut secs = vec![Section { start: 0.0, end: 10.0, part: Part::Intro }, Section { start: 10.0, end: 30.0, part: Part::Verse }, Section { start: 30.0, end: 40.0, part: Part::Outro }];
    set_part(&mut secs, 20.0, 35.0, Part::Chorus);
    let got: Vec<(f32, f32, Part)> = secs.iter().map(|s| (s.start, s.end, s.part)).collect();
    assert_eq!(got, vec![(0.0, 10.0, Part::Intro), (10.0, 20.0, Part::Verse), (20.0, 35.0, Part::Chorus), (35.0, 40.0, Part::Outro)]);
}

#[test]
fn chart_puts_chords_before_their_words() {
    let words = vec![w("Amazing", 1.0), w("grace", 2.0), w("how", 3.0), w("sweet", 4.0)];
    let a = Analysis {
        duration: 6.0,
        tempo: 60.0,
        meter: 3,
        key: (7, false),
        chords: vec![ChordSpan { start: 0.0, end: 2.9, root: 7, minor: false }, ChordSpan { start: 2.9, end: 6.0, root: 0, minor: false }],
        words,
        sections: vec![Section { start: 0.0, end: 6.0, part: Part::Verse }],
        ..Default::default()
    };
    let t = chart(&a, "Graça", "Alguém", |p| p.name().to_string());
    assert!(t.starts_with("Graça\nAlguém\nKey: G\nTempo: 60\nTime: 3/4\n"), "{t}");
    assert!(t.contains("Verso:\n[G]Amazing grace [C]how sweet\n"), "{t}");
    let parsed = crate::song::parse(&t);
    assert_eq!(parsed.meta.title, "Graça");
    assert_eq!(parsed.sections(), vec!["Verso"]);
}

#[test]
fn verses_are_numbered_only_when_there_are_several() {
    let secs = vec![Section { start: 0.0, end: 1.0, part: Part::Verse }, Section { start: 1.0, end: 2.0, part: Part::Chorus }, Section { start: 2.0, end: 3.0, part: Part::Verse }];
    assert_eq!(section_titles(&secs, |p| p.name().to_string()), vec!["Verso 1", "Refrão", "Verso 2"]);
}

/// A real recording dumped by the engine (PALCO_STUDIO_DUMP): prints the parts and the chart.
#[test]
fn the_right_lyrics_take_the_times_of_what_was_heard() {
    // heard: one word misheard ("sal" for "sol"), one missing ("bem"), one extra ("oh")
    let heard: Vec<Word> = "o sal nasceu cedo oh canta comigo agora canta comigo agora"
        .split(' ')
        .enumerate()
        .map(|(i, t)| w(t, 1.0 + i as f32 * 0.5))
        .collect();
    let lyrics = "O sol nasceu bem cedo\n\nRefrão:\nCanta comigo agora\n\nCanta comigo agora\n";
    let got = fit_lyrics(&heard, lyrics);
    let texts: Vec<&str> = got.iter().map(|x| x.text.as_str()).collect();
    assert_eq!(texts, ["O", "sol", "nasceu", "bem", "cedo", "Canta", "comigo", "agora", "Canta", "comigo", "agora"]);
    assert!((got[1].start - 1.5).abs() < 0.01, "misheard word keeps its time");
    assert!(got[3].start > got[2].start && got[3].start < got[4].start, "missing word between its neighbours");
    assert!((got[5].start - 3.5).abs() < 0.01, "extra heard word skipped");
    assert_eq!((got[0].brk, got[1].brk, got[8].brk), (2, 0, 2));
    // parts: the named chorus, and the stanza that repeats it
    let (cuts, found) = given_stanzas(&got);
    let parts: Vec<Part> = cuts.iter().map(|c| c.1).collect();
    assert_eq!(parts, [Part::Verse, Part::Chorus, Part::Chorus]);
    assert!(found);
    // the chart keeps the given lines
    let idx: Vec<usize> = (0..got.len()).collect();
    assert_eq!(phrase_lines(&got, &idx, 2.0).len(), 3);
}

#[test]
fn lyrics_are_found_in_a_video_description() {
    // a heading, then the lyrics, then links
    let d = "Artist - Song (2025)\nOut now at https://example.com\n\nCREDITS:\nMusic: Someone\nBass: Other\n\nLYRICS:\nLine one of the song\nLine two of the song   \n\n\nChorus line here\nChorus line again\n\nFollow us | https://example.com/f\n#tag";
    assert_eq!(lyrics_from_description(d).as_deref(), Some("Line one of the song\nLine two of the song\n\nChorus line here\nChorus line again"));
    // no heading: the block of short lines that has a chorus
    let d2 = "New video!\nProduced by: Someone\n\nWalking down the road\nSun is in my eyes\nSing it with me now\nSing it loud tonight\n\nEvery single day\nI hear the river call\nSing it with me now\nSing it loud tonight\n\nhttps://example.com";
    let got = lyrics_from_description(d2).unwrap();
    assert!(got.starts_with("Walking down the road") && got.ends_with("Sing it loud tonight"));
    // credits with dashes after the lyrics are not lyrics
    let d3 = format!("{d2}\n\nMúsica - Someone\nBateria - Other\nOur page:").replace("\nhttps://example.com", "");
    assert!(lyrics_from_description(&d3).unwrap().ends_with("Sing it loud tonight"));
    // a plain description has none
    assert_eq!(lyrics_from_description("Official video.\nSubscribe!\nhttps://example.com\nDirector: Someone"), None);
}

#[test]
fn words_split_into_syllables() {
    let pieces = |w: &str| {
        let st = syllable_starts(w);
        st.iter().enumerate().map(|(k, a)| w[*a..*st.get(k + 1).unwrap_or(&w.len())].to_string()).collect::<Vec<_>>()
    };
    assert_eq!(pieces("chocolatinho"), ["cho", "co", "la", "ti", "nho"]);
    assert_eq!(pieces("lembrávamos"), ["lem", "brá", "va", "mos"]);
    assert_eq!(pieces("traz,"), ["traz,"]);
    assert_eq!(pieces("Fala-me"), ["Fa", "la-", "me"]);
    assert_eq!(pieces("amazing"), ["a", "ma", "zing"]);
    // with no voice heard: short syllables first, the last one held
    let w = Word { text: "lembrávamos".into(), start: 10.0, end: 12.0, brk: 0 };
    let st = syllable_times(&w, f32::MIN, None, &[]);
    assert_eq!(st.iter().map(|x| x.0).collect::<Vec<_>>(), [0, "lem".len(), "lembrá".len(), "lembráva".len()]);
    assert!(st.windows(2).all(|p| p[1].1 > p[0].1) && st[3].1 < 11.0, "{st:?}");
}

#[test]
fn syllables_take_the_starts_heard_in_the_voice() {
    // "chocolatinho" sung unevenly: a long "co", then quick syllables
    let w = Word { text: "chocolatinho".into(), start: 1.0, end: 3.0, brk: 0 };
    let heard = [(1.05, 5.0), (1.2, 4.0), (2.0, 6.0), (2.25, 5.0), (2.5, 4.0), (2.9, 1.0)];
    let st = syllable_times(&w, f32::MIN, Some(3.0), &heard);
    let times: Vec<f32> = st.iter().map(|x| x.1).collect();
    assert_eq!(times, [1.05, 1.2, 2.0, 2.25, 2.5], "{st:?}");
    // a start the last word already used is not taken again
    let w2 = Word { text: "uma".into(), start: 1.1, end: 1.6, brk: 0 };
    assert_eq!(syllable_times(&w2, 1.05, None, &[(1.05, 5.0), (1.4, 5.0)]).iter().map(|x| x.1).collect::<Vec<_>>(), [1.1, 1.4]);
}

#[test]
fn a_chord_change_in_the_middle_of_a_word_lands_on_its_syllable() {
    let words = vec![
        Word { text: "o".into(), start: 0.5, end: 1.0, brk: 0 },
        Word { text: "chocolatinho".into(), start: 1.0, end: 3.0, brk: 0 },
        Word { text: "doce".into(), start: 3.0, end: 3.8, brk: 0 },
    ];
    // an even spread would put 2.0 s on "co"; the voice says "la" starts there
    let a = Analysis {
        duration: 4.0,
        tempo: 120.0,
        meter: 4,
        key: (0, false),
        chords: vec![ChordSpan { start: 0.0, end: 2.0, root: 0, minor: false }, ChordSpan { start: 2.0, end: 4.0, root: 7, minor: false }],
        words,
        sections: vec![Section { start: 0.0, end: 4.0, part: Part::Verse }],
        onsets: vec![(0.52, 5.0), (1.05, 5.0), (1.2, 4.0), (2.0, 6.0), (2.25, 5.0), (2.5, 4.0), (3.02, 5.0), (3.4, 4.0)],
        ..Default::default()
    };
    let t = chart(&a, "x", "", |p| p.name().to_string());
    assert!(t.contains("[C]o choco[G]latinho doce"), "{t}");
}

#[test]
fn a_chord_is_written_only_where_it_changes() {
    let mut words = Vec::new();
    for (k, t) in ["Um", "dia", "eu", "vou", "Outro", "dia", "eu", "fico"].iter().enumerate() {
        words.push(Word { text: t.to_string(), start: 1.0 + k as f32 * 0.5, end: 1.5 + k as f32 * 0.5, brk: if k % 4 == 0 { 1 } else { 0 } });
    }
    // G for both lines (written once), D changes on the second syllable of "fico"
    let a = Analysis {
        duration: 6.0,
        tempo: 120.0,
        meter: 4,
        key: (7, false),
        chords: vec![ChordSpan { start: 0.0, end: 4.85, root: 7, minor: false }, ChordSpan { start: 4.85, end: 6.0, root: 2, minor: false }],
        words,
        sections: vec![Section { start: 0.0, end: 6.0, part: Part::Verse }],
        ..Default::default()
    };
    let t = chart(&a, "x", "", |p| p.name().to_string());
    assert!(t.contains("Verso:\n[G]Um dia eu vou\nOutro dia eu fi[D]co\n"), "{t}");
}

#[test]
fn a_sung_word_is_not_taken_for_the_name_of_a_part() {
    let w = |t: &str, a: f32| Word { text: t.into(), start: a, end: a + 0.5, brk: 1 };
    let a = Analysis {
        duration: 6.0,
        tempo: 120.0,
        meter: 4,
        chords: vec![ChordSpan { start: 0.0, end: 6.0, root: 0, minor: false }],
        words: vec![w("Canto", 1.0), w("Final", 3.0), w("Digo:", 5.0)],
        sections: vec![Section { start: 0.0, end: 6.0, part: Part::Verse }],
        ..Default::default()
    };
    let t = chart(&a, "x", "", |p| p.name().to_string());
    assert_eq!(crate::song::parse(&t).sections(), ["Verso"], "{t}");
}

#[test]
fn chords_are_written_as_the_key_writes_them() {
    let name = |root, minor, key| chord_name(&ChordSpan { start: 0.0, end: 1.0, root, minor }, key);
    // B major: B C#m D#m E F# G#m
    assert_eq!(name(3, true, (11, false)), "D#m");
    assert_eq!(name(3, true, (8, true)), "D#m");
    // the major chord on V of G#m, and VII of E
    assert_eq!(name(3, false, (8, true)), "D#");
    // borrowed chords of C, G, D and A stay as musicians write them
    assert_eq!((name(10, false, (0, false)), name(3, false, (0, false))), ("Bb".into(), "Eb".into()));
    assert_eq!(name(10, false, (5, false)), "Bb");
}

#[test]
fn chords_played_between_sung_lines_get_a_line_of_their_own() {
    // "um dia" (1–2 s), nobody sings 2–10 s, "outro dia" (10–11 s); a chord every 2 s
    let w = |t: &str, a: f32, b: f32, brk: u8| Word { text: t.into(), start: a, end: b, brk };
    let words = vec![w("Um", 1.0, 1.5, 1), w("dia", 1.5, 2.0, 0), w("Outro", 10.0, 10.5, 1), w("dia", 10.5, 11.0, 0)];
    let names = [(9usize, true), (5, false), (2, true), (7, false), (9, true), (5, false)];
    let chords = names.iter().enumerate().map(|(k, (r, m))| ChordSpan { start: k as f32 * 2.0, end: k as f32 * 2.0 + 2.0, root: *r, minor: *m }).collect();
    let a = Analysis { duration: 12.0, tempo: 120.0, meter: 4, key: (9, true), chords, words, sections: vec![Section { start: 0.0, end: 12.0, part: Part::Verse }], ..Default::default() };
    let t = chart(&a, "x", "", |p| p.name().to_string());
    assert!(t.contains("[Am]Um dia\n[F] [Dm] [G] [Am]\n[F]Outro dia\n"), "{t}");
}

#[test]
fn a_word_stretched_over_silence_ends_where_the_voice_stops() {
    // voice for 1 s, then quiet for 20 s
    let lv: Vec<f32> = (0..(21.0 / PEAK_DT) as usize).map(|i| if (i as f32 * PEAK_DT) < 1.0 { 0.8 } else { 0.0 }).collect();
    let w = trim_to_voice(vec![Word { text: "longe".into(), start: 0.2, end: 21.0, brk: 0 }], &lv);
    assert!((w[0].end - 1.0).abs() < 0.06, "{}", w[0].end);
}

#[test]
fn a_chord_sequence_that_comes_round_is_written_once_with_a_count() {
    let run = |s: &str| chord_run(&s.split(' ').map(String::from).collect::<Vec<_>>());
    // the last round ends differently: every chord of it is written
    assert_eq!(run("[Am] [F] [Dm] [G] [Am] [F] [Dm] [G] [Am] [F] [Dm] [G] [Am] [F] [Am] [G]"), "[Am] [F] [Dm] [G] x3 [Am] [F] [Am] [G]");
    assert_eq!(run("[C] [G] [C] [G] [C] [F]"), "[C] [G] x2 [C] [F]");
    assert_eq!(run("[C] [G] [Am] [C] [G] [Am] [C] [G] [F]"), "[C] [G] [Am] x2 [C] [G] [F]");
    assert_eq!(run("[C] [G] [C] [G] [C] [G]"), "[C] [G] x3");
    // a part of the round left at the end follows the count
    assert_eq!(run("[Am] [F] [C] [G] [Am] [F] [C] [G] [Am]"), "[Am] [F] [C] [G] x2 [Am]");
    // nothing that comes round: as it is
    assert_eq!(run("[Am] [F] [C] [G] [E]"), "[Am] [F] [C] [G] [E]");
    assert_eq!(run("[Am] [F] [C] [G] [Am] [Dm] [E] [G]"), "[Am] [F] [C] [G] [Am] [Dm] [E] [G]");
}

#[test]
fn a_chorus_right_after_a_chorus_is_one_chorus() {
    let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
    let m = merge_touching(vec![sec(0.0, 10.0, Part::Verse), sec(10.0, 20.0, Part::Chorus), sec(20.0, 30.0, Part::Chorus), sec(30.0, 40.0, Part::Verse), sec(40.0, 50.0, Part::Verse)]);
    let parts: Vec<(f32, f32, Part)> = m.iter().map(|s| (s.start, s.end, s.part)).collect();
    // the two verses at the end stay two verses
    assert_eq!(parts, vec![(0.0, 10.0, Part::Verse), (10.0, 30.0, Part::Chorus), (30.0, 40.0, Part::Verse), (40.0, 50.0, Part::Verse)]);
    // marking a chorus next to a chorus by hand joins them too
    let mut s = vec![sec(0.0, 10.0, Part::Chorus), sec(10.0, 20.0, Part::Verse)];
    set_part(&mut s, 10.0, 20.0, Part::Chorus);
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].start, s[0].end), (0.0, 20.0));
}

#[test]
fn part_names_in_lyrics() {
    assert_eq!(heading_part("Refrão:"), Some(Part::Chorus));
    assert_eq!(heading_part("[Verse 2]"), Some(Part::Verse));
    assert_eq!(heading_part("Pré-Refrão"), Some(Part::PreChorus));
    assert_eq!(heading_part("Ponte:"), Some(Part::Bridge));
    assert_eq!(heading_part("Final de tarde"), None);
    assert_eq!(heading_part("Solo de mim"), None);
}

#[test]
fn dragging_a_parts_edge_resizes_the_part_next_to_it() {
    let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
    let orig = vec![sec(0.0, 10.0, Part::Intro), sec(10.0, 30.0, Part::Verse), sec(30.0, 50.0, Part::Chorus), sec(55.0, 70.0, Part::Verse)];
    let same = |t: f32| t;
    // verse 1 longer: the chorus after it starts later and is shorter
    let s = drag_part(&orig, PartGrab::End(1), 4.0, 80.0, same);
    assert_eq!((s[1].end, s[2].start, s[2].end), (34.0, 34.0, 50.0));
    // never past the next part's own end (it keeps 1 s)
    let s = drag_part(&orig, PartGrab::End(1), 100.0, 80.0, same);
    assert_eq!((s[1].end, s[2].start), (49.0, 49.0));
    // the verse's start pulls the intro's end along
    let s = drag_part(&orig, PartGrab::Start(1), -3.0, 80.0, same);
    assert_eq!((s[0].end, s[1].start), (7.0, 7.0));
    // with a gap the neighbour is left alone and the edge stops at it
    let s = drag_part(&orig, PartGrab::End(2), 10.0, 80.0, same);
    assert_eq!((s[2].end, s[3].start), (55.0, 55.0));
    // moving a whole part: the one before grows, the one after shrinks
    let s = drag_part(&orig, PartGrab::Move(1), 2.0, 80.0, same);
    assert_eq!((s[0].end, s[1].start, s[1].end, s[2].start), (12.0, 12.0, 32.0, 32.0));
    // edges land on the beat given by `snap`
    let s = drag_part(&orig, PartGrab::End(1), 4.3, 80.0, |t: f32| t.round());
    assert_eq!(s[1].end, 34.0);
}

#[test]
fn no_drag_or_removal_leaves_the_song_uncovered() {
    let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
    let orig = vec![sec(0.0, 20.0, Part::Verse), sec(20.0, 20.5, Part::Solo), sec(20.5, 21.0, Part::Bridge), sec(21.0, 40.0, Part::Chorus)];
    for i in 0..orig.len() {
        for grab in [PartGrab::Start(i), PartGrab::End(i), PartGrab::Move(i)] {
            for dt in [-50.0, -10.0, -0.3, -0.01, 0.0, 0.01, 0.3, 10.0, 50.0] {
                // free, and on beats that start late and stop early
                for on_beat in [false, true] {
                    let s = drag_part(&orig, grab, dt, 40.0, |t| if on_beat { t.round().clamp(0.5, 39.5) } else { t });
                    assert_eq!((s[0].start, s[3].end), (0.0, 40.0), "{grab:?} {dt} {on_beat}");
                    assert!(s.windows(2).all(|w| (w[0].end - w[1].start).abs() < 0.01), "{grab:?} {dt} {on_beat}: {s:?}");
                    assert!(s.iter().all(|p| p.end > p.start), "{grab:?} {dt} {on_beat}: {s:?}");
                }
            }
        }
    }
    // the first part moved right gets longer
    assert_eq!(drag_part(&[sec(0.0, 10.0, Part::Verse), sec(10.0, 40.0, Part::Chorus)], PartGrab::Move(0), 5.0, 40.0, |t| t)[0].end, 15.0);
    let mut one = vec![sec(0.0, 40.0, Part::Verse)];
    remove_part(&mut one, 0);
    assert_eq!(one.len(), 1);
}

#[test]
fn a_removed_part_leaves_its_place_to_the_one_before() {
    let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
    let mut s = vec![sec(0.0, 10.0, Part::Intro), sec(10.0, 30.0, Part::Verse), sec(30.0, 50.0, Part::Chorus)];
    remove_part(&mut s, 1);
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].part, s[0].end, s[1].start), (Part::Intro, 30.0, 30.0));
    // the first part goes: the next one takes its place
    remove_part(&mut s, 0);
    assert_eq!((s[0].part, s[0].start, s[0].end), (Part::Chorus, 0.0, 50.0));
}

/// The model's input for a dumped recording, written to PALCO_CQT_OUT (frames × 144, f32).
#[test]
#[ignore]
fn dumped_cqt() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let mix: Vec<f32> = std::fs::read(dir.join("mix.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let t = std::time::Instant::now();
    let f = cqt_features(&mix, 44_100);
    eprintln!("{} frames in {:.2} s", f.len(), t.elapsed().as_secs_f32());
    let bytes: Vec<u8> = f.iter().flat_map(|r| r.iter().flat_map(|v| v.to_le_bytes())).collect();
    std::fs::write(std::env::var("PALCO_CQT_OUT").unwrap(), bytes).unwrap();
}

#[test]
fn a_pure_tone_lights_its_own_cqt_bin() {
    // A4 = 440 Hz is bin 24 * log2(440 / C1) = 24 * 3.75 = 90
    let x: Vec<f32> = (0..44_100 * 3).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 44_100.0).sin() * 0.5).collect();
    let f = cqt_features(&x, 44_100);
    let row = &f[f.len() / 2];
    let best = (0..CQT_BINS).max_by(|a, b| row[*a].total_cmp(&row[*b])).unwrap();
    assert_eq!(best, 90);
}

#[test]
fn the_models_answers_fold_into_major_and_minor() {
    let mut p = vec![0f32; 170];
    p[9 * 14] = 0.5; // A:min
    p[7 * 14 + 9] = 0.3; // G:7
    p[169] = 0.2; // N
    let s = chordmini_states(&p);
    assert_eq!((s[12 + 9], s[7], s[24]), (0.5, 0.3, 0.2));
}

/// Repeats of one part should get the same chords: PALCO_REPEATS="t1,t2,…" and PALCO_REPEAT_LEN.
#[cfg(feature = "studio")]
#[test]
#[ignore]
fn dumped_consistency() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
    let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
    let starts: Vec<f32> = std::env::var("PALCO_REPEATS").unwrap().split(',').map(|x| x.parse().unwrap()).collect();
    let len: f32 = std::env::var("PALCO_REPEAT_LEN").unwrap().parse().unwrap();
    let duration = mix.len() as f32 / 44_100.0;
    let (_, beats) = detect_beats(&mix, 44_100);
    let band: Vec<f32> = mix.iter().zip(&voice).map(|(m, v)| m - v).collect();
    let frames = std::env::var_os("PALCO_CHORD_MODEL").filter(|m| !m.is_empty()).map(|m| crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap());
    let cr = detect_chords_with(&band, 44_100, &beats, duration, frames.as_ref());
    let at = |t: f32| cr.spans.iter().find(|c| c.start <= t && t < c.end).map(|c| chord_name(c, cr.key)).unwrap_or("-".into());
    let (mut same, mut all) = (0, 0);
    for k in 0..(len / 0.1) as usize {
        let names: Vec<String> = starts.iter().map(|s| at(s + k as f32 * 0.1)).collect();
        for i in 0..names.len() {
            for j in i + 1..names.len() {
                all += 1;
                same += (names[i] == names[j]) as usize;
            }
        }
    }
    for s in &starts {
        let seq: Vec<String> = cr.spans.iter().filter(|c| c.end > *s && c.start < s + len).map(|c| format!("{}@{:.1}", chord_name(c, cr.key), (c.start - s).max(0.0))).collect();
        eprintln!("{s:>7.2}: {}", seq.join(" "));
    }
    eprintln!("AGREE {:.3}", same as f32 / all.max(1) as f32);
}

/// Tempo candidates of a dumped recording (PALCO_STUDIO_DUMP).
#[test]
#[ignore]
fn dumped_tempo() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let mix: Vec<f32> = std::fs::read(dir.join("mix.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let mono = resample_mono(&mix, 44_100, ONSET_RATE);
    let env = onset_envelope(&mono);
    let fps = ONSET_RATE as f32 / ONSET_HOP as f32;
    for bpm in [60.0, 67.5, 80.0, 89.0, 90.0, 101.0, 110.0, 120.0, 128.0, 135.0, 140.0, 178.0] {
        let lag = fps * 60.0 / bpm;
        let r: Vec<String> = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 8.0].iter().map(|m| format!("x{m}={:.3}", autocorr(&env, lag * m))).collect();
        eprintln!("{bpm:>6} {}", r.join(" "));
    }
    eprintln!("estimate {}", estimate_tempo(&env, fps));
    let (t, b) = detect_beats(&mix, 44_100);
    eprintln!("tempo {t}, {} beats", b.len());
}

/// How well the syllable search lines up with the heard words of a dumped recording.
#[test]
#[ignore]
fn dumped_onsets() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let voice: Vec<f32> = std::fs::read(dir.join("voice.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let words: Vec<Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap()).unwrap();
    let t = std::time::Instant::now();
    let on = voice_onsets(&voice, 44_100);
    eprintln!("{} onsets in {:.2} s", on.len(), t.elapsed().as_secs_f32());
    let mut d: Vec<f32> = words.iter().map(|w| on.iter().map(|o| o.0 - w.start).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(9.0)).collect();
    let near = d.iter().filter(|x| x.abs() < 0.08).count();
    let syl: usize = words.iter().map(|w| syllable_starts(w.text.trim()).len()).sum();
    d.sort_by(|a, b| a.total_cmp(b));
    eprintln!("words {} syllables {} ; onset within 80 ms of a word start: {} ; median offset {:.3}", words.len(), syl, near, d[d.len() / 2]);
    let (mut exact, mut err) = (0, 0usize);
    for (i, w) in words.iter().enumerate() {
        let end = words.get(i + 1).map(|x| x.start).unwrap_or(w.end).min(w.end + 0.3);
        let c = on.iter().filter(|o| o.0 >= w.start - 0.05 && o.0 < end - 0.05).count();
        let n = syllable_starts(w.text.trim()).len();
        exact += (c == n) as usize;
        err += c.abs_diff(n);
    }
    eprintln!("SCORE exact {exact} / {} ; count error {err}", words.len());
    // where the nearest voice start lies around each word start (−0.5..+0.3 s, 50 ms bins)
    let mut hist = [0usize; 16];
    for w in &words {
        if let Some(o) = on.iter().filter(|o| o.0 > w.start - 0.5 && o.0 < w.start + 0.3).min_by(|a, b| (a.0 - w.start).abs().total_cmp(&(b.0 - w.start).abs())) {
            hist[(((o.0 - w.start) + 0.5) / 0.05).floor().clamp(0.0, 15.0) as usize] += 1;
        }
    }
    for (k, c) in hist.iter().enumerate() {
        eprintln!("offset {:+.2} {:>4} {}", -0.5 + k as f32 * 0.05, c, "#".repeat(*c / 2));
    }
    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
        for w in &words {
            let inside: Vec<String> = on.iter().filter(|o| o.0 >= w.start - 0.1 && o.0 < w.end).map(|o| format!("{:.2}({:.1})", o.0, o.1)).collect();
            eprintln!("{:>6.2} {:>6.2} {:<14} {} | {}", w.start, w.end, w.text, syllable_starts(w.text.trim()).len(), inside.join(" "));
        }
    }
}

/// How well the words sit on the voice's syllables: as heard, settled, and
/// with the right lyrics laid on (old and new way).
/// PALCO_STUDIO_DUMP=dir [PALCO_STUDIO_LYRICS=file]
#[test]
#[ignore]
fn dumped_syllable_sync() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let voice: Vec<f32> = std::fs::read(dir.join("voice.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let heard: Vec<Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap()).unwrap();
    let on = voice_onsets(&voice, 44_100);
    let score = |name: &str, ws: &[Word]| {
        let on_start = ws.iter().filter(|w| on.iter().any(|o| (o.0 - w.start).abs() < 0.04)).count();
        let mut exact = 0;
        for (i, w) in ws.iter().enumerate() {
            let end = ws.get(i + 1).map(|x| x.start).unwrap_or(w.end).min(w.end + 0.3);
            let c = on.iter().filter(|o| o.0 >= w.start - 0.03 && o.0 < end - 0.03).count();
            exact += (c == syllable_starts(w.text.trim()).len()) as usize;
        }
        eprintln!("{name:<22} words {:>4}: start on a syllable {:>4} ({:>3.0} %), syllables all there {:>4} ({:>3.0} %)", ws.len(), on_start, 100.0 * on_start as f32 / ws.len() as f32, exact, 100.0 * exact as f32 / ws.len() as f32);
    };
    score("heard", &heard);
    let mut settled = heard.clone();
    settle_on_voice(&mut settled, &on);
    score("heard, settled", &settled);
    if let Some(f) = std::env::var_os("PALCO_STUDIO_LYRICS") {
        let lyrics = std::fs::read_to_string(f).unwrap();
        score("lyrics (old)", &fit_lyrics(&heard, &lyrics));
        let mut new = fit_lyrics_on(&settled, &lyrics, &on);
        settle_on_voice(&mut new, &on);
        score("lyrics (new)", &new);
    }
}

/// How far the chord changes in the chart are from the model's own
/// changes, with parts of the chord finding turned off.
/// PALCO_STUDIO_DUMP=dir PALCO_CHORD_MODEL=onnx
#[cfg(feature = "studio")]
#[test]
#[ignore]
fn dumped_timing() {
    let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
    let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
    let mix = raw("mix.f32");
    let m = std::env::var_os("PALCO_CHORD_MODEL").unwrap();
    let fc = crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap();
    // the model's changes: runs of one chord at least 0.5 s long
    let arg: Vec<usize> = fc.probs.iter().map(|p| (0..25).max_by(|a, b| p[*a].partial_cmp(&p[*b]).unwrap()).unwrap()).collect();
    let mut runs: Vec<(usize, f32, f32)> = Vec::new();
    for (i, k) in arg.iter().enumerate() {
        let t = i as f32 * fc.dt;
        match runs.last_mut() {
            Some(r) if r.0 == *k => r.2 = t + fc.dt,
            _ => runs.push((*k, t, t + fc.dt)),
        }
    }
    runs.retain(|r| r.2 - r.1 >= 0.5 && r.0 < 24);
    let mut model_changes: Vec<f32> = Vec::new();
    for w in runs.windows(2) {
        if w[0].0 != w[1].0 {
            model_changes.push(w[1].1);
        }
    }
    let dur = mix.len() as f32 / 44_100.0;
    let (_, beats) = detect_beats(&mix, 44_100);
    for exp in [0u32, 2, 1] {
        EXP.store(exp, std::sync::atomic::Ordering::Relaxed);
        let r = detect_chords_with(&mix, 44_100, &beats, dur, Some(&fc));
        let ours: Vec<f32> = r.spans.windows(2).filter(|w| (w[0].root, w[0].minor) != (w[1].root, w[1].minor)).map(|w| w[1].start).collect();
        let d: Vec<f32> = ours.iter().filter_map(|t| model_changes.iter().map(|m| t - m).min_by(|a, b| a.abs().total_cmp(&b.abs()))).filter(|d| d.abs() < 1.2).collect();
        let mean = d.iter().sum::<f32>() / d.len().max(1) as f32;
        let early = d.iter().filter(|x| **x < -0.6).count();
        let late = d.iter().filter(|x| **x > 0.6).count();
        let mut sorted = d.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let med = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        // PALCO_LOOP="G,D,A,Bm": changes that do not follow the loop
        let off_loop = std::env::var("PALCO_LOOP").ok().map(|l| {
            let lp: Vec<String> = l.split(',').map(|x| x.to_string()).collect();
            let names: Vec<String> = r.spans.iter().map(|c| chord_name(c, r.key)).collect();
            let mut seq: Vec<String> = Vec::new();
            for n in names {
                if seq.last() != Some(&n) {
                    seq.push(n);
                }
            }
            let bad = seq.windows(2).filter(|w| lp.iter().position(|x| *x == w[0]).map(|i| lp[(i + 1) % lp.len()] != w[1]).unwrap_or(true)).count();
            format!(", {bad} of {} changes off the loop", seq.len().saturating_sub(1))
        }).unwrap_or_default();
        eprintln!("exp {exp}: {} changes, {} near the model's; mean {:+.2} s, median {:+.2} s, {early} more than 0.6 s early, {late} late{off_loop}", ours.len(), d.len(), mean, med);
    }
    EXP.store(0, std::sync::atomic::Ordering::Relaxed);
}

include!("studio_tests_part2.rs");
