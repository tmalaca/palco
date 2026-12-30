/// Where the syllables of a sung word start (byte offsets, the first is 0):
/// each vowel group is a syllable, starting at the consonant before it
/// (two for "ch", "lh", "nh", "pr", "bl"… ).
pub fn syllable_starts(w: &str) -> Vec<usize> {
    const CLUSTERS: [&str; 22] = ["ch", "lh", "nh", "pr", "br", "tr", "cr", "dr", "fr", "gr", "vr", "pl", "bl", "cl", "fl", "gl", "tl", "th", "sh", "ph", "wh", "qu"];
    let ch: Vec<(usize, char)> = w.char_indices().collect();
    let is_v = |c: char| "aeiouyáéíóúâêôãõàèìòùüAEIOUYÁÉÍÓÚÂÊÔÃÕÀ".contains(c);
    let n = ch.len();
    let mut starts = vec![0];
    let mut k = 0;
    while k < n && !is_v(ch[k].1) {
        k += 1;
    }
    while k < n && is_v(ch[k].1) {
        k += 1;
    }
    loop {
        let c0 = k;
        while k < n && !is_v(ch[k].1) {
            k += 1;
        }
        if k >= n || k == c0 {
            break;
        }
        let mut st = k - 1;
        if k - c0 >= 2 {
            let pair: String = ch[k - 2..k].iter().map(|x| x.1).flat_map(char::to_lowercase).collect();
            if CLUSTERS.contains(&pair.as_str()) {
                st = k - 2;
            }
        }
        if ch[st].1.is_alphabetic() {
            starts.push(ch[st].0);
        } else if st + 1 < k {
            starts.push(ch[st + 1].0);
        }
        while k < n && is_v(ch[k].1) {
            k += 1;
        }
    }
    starts.dedup();
    starts
}

/// When each syllable of `w` is sung: (byte offset, time). The syllable
/// starts heard in the voice (`onsets`) are matched to the syllables in
/// order, near where an even spread would put them; a syllable with no
/// start heard goes between its neighbours. `until` is when the next word
/// starts, `after` when the last syllable before it was sung.
pub fn syllable_times(w: &Word, after: f32, until: Option<f32>, onsets: &[(f32, f32)]) -> Vec<(usize, f32)> {
    let syl = syllable_starts(w.text.trim());
    let n = syl.len();
    let end = until.map(|u| u.min(w.end.max(w.start + 0.05))).unwrap_or(w.end).max(w.start + 0.05);
    // the first syllable: the voice start nearest the word's start
    let t0 = onsets
        .iter()
        .filter(|o| o.0 >= (w.start - 0.1).max(after + 0.06) && o.0 <= (w.start + 0.15).min(end - 0.02))
        .min_by(|a, b| (a.0 - w.start).abs().total_cmp(&(b.0 - w.start).abs()))
        .map(|o| o.0)
        .unwrap_or(w.start);
    if n <= 1 {
        return vec![(0, t0)];
    }
    let dur = (end - t0).max(0.05);
    // short syllables first, a held word holds its last one
    let step = if dur > 0.3 * n as f32 + 0.3 { 0.22 } else { dur / n as f32 };
    let expect = |k: usize| t0 + k as f32 * step;
    let heard: Vec<(f32, f32)> = onsets.iter().copied().filter(|o| o.0 > t0 + 0.06 && o.0 < end - 0.03).collect();
    let cand: Vec<f32> = heard.iter().map(|o| o.0).collect();
    // best ordered matching of syllables 1..n to the starts heard: the even
    // spread is only a weak guess, a clear start left over costs more than a faint one
    const MISS: f32 = 0.3;
    let leave = |j: usize| 0.08 * (heard[j].1 / 5.0).clamp(0.3, 1.5);
    let (s, m) = (n - 1, cand.len());
    let mut cost = vec![vec![f32::MAX; m + 1]; s + 1];
    let mut from = vec![vec![0u8; m + 1]; s + 1];
    for j in 0..=m {
        cost[0][j] = if j == 0 { 0.0 } else { cost[0][j - 1] + leave(j - 1) };
    }
    for k in 1..=s {
        cost[k][0] = k as f32 * MISS;
        from[k][0] = 1;
        for j in 1..=m {
            let skip_start = cost[k][j - 1] + leave(j - 1);
            let skip_syl = cost[k - 1][j] + MISS;
            let take = cost[k - 1][j - 1] + 0.3 * (cand[j - 1] - expect(k)).abs();
            let (best, f) = if take <= skip_start && take <= skip_syl { (take, 2) } else if skip_syl <= skip_start { (skip_syl, 1) } else { (skip_start, 0) };
            cost[k][j] = best;
            from[k][j] = f;
        }
    }
    let mut times: Vec<Option<f32>> = vec![None; n];
    times[0] = Some(t0);
    let (mut k, mut j) = (s, m);
    while k > 0 {
        match from[k][j] {
            2 => {
                times[k] = Some(cand[j - 1]);
                k -= 1;
                j -= 1;
            }
            1 => k -= 1,
            _ => j -= 1,
        }
    }
    // syllables with no start heard: spread between the known ones
    let known: Vec<(usize, f32)> = times.iter().enumerate().filter_map(|(k, t)| t.map(|t| (k, t))).collect();
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let t = match times[k] {
            Some(t) => t,
            None => {
                let (pk, pt) = known.iter().rev().find(|x| x.0 < k).copied().unwrap_or((0, t0));
                match known.iter().find(|x| x.0 > k) {
                    Some(&(nk, nt)) => pt + (nt - pt) * (k - pk) as f32 / (nk - pk) as f32,
                    None => pt + (k - pk) as f32 * step.min((end - pt) / (n - pk) as f32),
                }
            }
        };
        out.push((syl[k], t));
    }
    out
}

fn section_of_exact(secs: &[Section], t: f32) -> Option<usize> {
    secs.iter().position(|s| t >= s.start && t < s.end).or_else(|| if secs.last().is_some_and(|s| t >= s.end) { Some(secs.len() - 1) } else { None })
}

/// A line of chords only, with rounds that are exactly the same written once and
/// counted: "[Am] [F] [Dm] [G] x3 [Am] [E]". Every chord stays: what differs follows.
pub fn chord_run(chords: &[String]) -> String {
    for p in 2..=chords.len() / 2 {
        let rounds = chords.chunks(p).take_while(|r| *r == &chords[..p]).count();
        if rounds >= 2 {
            let rest: String = chords[rounds * p..].iter().map(|c| format!(" {c}")).collect();
            return format!("{} x{rounds}{rest}", chords[..p].join(" "));
        }
    }
    chords.join(" ")
}

/// The chord chart: title, artist, key, tempo and time, then each part with
/// its lines and the chords placed before the word they fall on.
pub fn chart(a: &Analysis, title: &str, artist: &str, name: impl Fn(Part) -> String) -> String {
    let mut out = String::new();
    // (a title such as "Tema [Ao vivo]" is written so that it is read as one)
    out += crate::lyrics::song_text(if title.trim().is_empty() { "?" } else { title }, artist, "").trim_end();
    out.push('\n');
    if !a.chords.is_empty() {
        out += &format!("Key: {}\n", key_name(a.key));
    }
    if a.tempo > 0.0 {
        out += &format!("Tempo: {}\n", a.tempo.round() as i32);
    }
    out += &format!("Time: {}/4\n", a.meter.max(1));
    let beat = if a.tempo > 0.0 { 60.0 / a.tempo } else { 0.5 };
    let bar = beat * a.meter.max(1) as f32;
    let titles = section_titles(&a.sections, &name);
    // the person's lines stay whole: a line goes where its first word is
    let mut line_head: Vec<usize> = (0..a.words.len()).collect();
    if a.words.iter().any(|w| w.brk > 0) {
        for i in 1..a.words.len() {
            if a.words[i].brk == 0 {
                line_head[i] = line_head[i - 1];
            }
        }
    }
    // a word just before a part's edge belongs to it only if it starts a
    // phrase (a pause or a capital before it), not as the tail of the last line
    let word_section: Vec<Option<usize>> = (0..a.words.len())
        .map(|i| {
            let w = &a.words[i];
            let strict = section_of_exact(&a.sections, w.start);
            let near = section_of(&a.sections, w.start);
            let starts_phrase = i == 0 || w.start - a.words[i - 1].end > 0.2 || w.text.trim_start().chars().next().is_some_and(|c| c.is_uppercase()) || w.brk > 0;
            if near != strict && !starts_phrase { strict } else { near }
        })
        .collect();
    // a chord is written where it changes only: one still sounding from the
    // last line (or the last part) is not written again
    let mut last_chord: Option<String> = None;
    for (si, sec) in a.sections.iter().enumerate() {
        // a name with brackets would read as a chord
        out += &format!("\n{}:\n", titles[si].replace(['[', '{'], "(").replace([']', '}'], ")").trim_end_matches(':'));
        // chords sounding in this part (the one already sounding at its start too)
        let mut chords: Vec<(f32, String)> = a
            .chords
            .iter()
            .filter(|c| c.end > sec.start + 0.05 && c.start < sec.end - 0.05)
            .map(|c| (c.start.max(sec.start), chord_name(c, a.key)))
            .collect();
        chords.dedup_by(|b, a| a.1 == b.1);
        let in_sec: Vec<usize> = (0..a.words.len()).filter(|i| word_section[line_head[*i]] == Some(si)).collect();
        if in_sec.is_empty() {
            let line: Vec<String> = chords.iter().map(|c| format!("[{}]", c.1)).collect();
            if !line.is_empty() {
                out += &format!("{}\n", chord_run(&line));
                last_chord = chords.last().map(|c| c.1.clone());
            }
            continue;
        }
        // where each chord change falls: on the syllable being sung then
        // (a chord a little early belongs to the next word), every line
        // starting with the chord that sounds there
        let lines_idx = phrase_lines(&a.words, &in_sec, bar);
        let last_in_line: std::collections::HashSet<usize> = lines_idx.iter().filter_map(|l| l.last().copied()).collect();
        let lead = (0.3 * beat).clamp(0.12, 0.3);
        // (word, byte offset in it) -> (time, chord)
        let mut at: std::collections::BTreeMap<(usize, usize), (f32, String)> = std::collections::BTreeMap::new();
        let mut trailing: Vec<String> = Vec::new();
        // chords played while nobody sings (a gap of more than a bar between
        // words): written on a line of their own before the word that follows
        let mut gaps: std::collections::BTreeMap<usize, Vec<String>> = std::collections::BTreeMap::new();
        // every syllable of the part and when it is sung
        let mut syls: Vec<((usize, usize), f32)> = Vec::new();
        for (p, &i) in in_sec.iter().enumerate() {
            let until = in_sec.get(p + 1).map(|n| a.words[*n].start);
            let after = syls.last().map(|x| x.1).unwrap_or(f32::MIN);
            syls.extend(syllable_times(&a.words[i], after, until, &a.onsets).into_iter().map(|(off, t)| ((i, off), t)));
        }
        let syl_time: std::collections::HashMap<(usize, usize), f32> = syls.iter().copied().collect();
        // a syllable sung on the change (or pushed a little before it) takes it,
        // even in the middle of a word
        let early_win = (0.5 * beat).clamp(0.2, 0.35);
        for (t, c) in &chords {
            let tt = t + lead;
            let first_word = in_sec[0];
            let on_it = syls
                .iter()
                .filter(|(_, s)| *s >= t - early_win && *s <= t + 0.22)
                // a little early is likelier than late: singers push
                .min_by(|x, y| {
                    let d = |s: f32| if s < *t { (t - s) * 0.8 } else { s - t };
                    d(x.1).total_cmp(&d(y.1))
                })
                .map(|x| x.0);
            // nobody singing: before the first word, or after a word that has
            // ended, well before the next one, across a gap of more than a bar
            let in_gap = |prev_end: Option<f32>, next: usize| {
                let ns = a.words[next].start;
                ns - t > 2.0 * beat && prev_end.is_none_or(|e| tt >= e - 0.05 && ns - e > bar)
            };
            let slot = if let Some(k) = on_it {
                Some(k)
            } else {
                match in_sec.iter().rposition(|i| a.words[*i].start <= tt) {
                    None if in_gap(None, first_word) => {
                        gaps.entry(first_word).or_default().push(c.clone());
                        continue;
                    }
                    Some(p) if in_sec.get(p + 1).is_some_and(|n| in_gap(Some(a.words[in_sec[p]].end), *n)) => {
                        gaps.entry(in_sec[p + 1]).or_default().push(c.clone());
                        continue;
                    }
                    None => Some((first_word, 0)),
                    Some(p) => {
                        let i = in_sec[p];
                        let w = &a.words[i];
                        let next = in_sec.get(p + 1).copied();
                        let finished = tt >= w.end - 0.05;
                        // a change at the end of a line that leads into the next one
                        let into_next = last_in_line.contains(&i) && next.is_some_and(|n| a.words[n].start - tt < beat);
                        match next {
                            Some(n) if finished || into_next => Some((n, 0)),
                            None if finished && tt > w.end + beat => None,
                            // a held word: the syllable being held when the chord changes
                            _ => Some((i, syls.iter().filter(|x| x.0 .0 == i && x.1 <= tt).last().map(|x| x.0 .1).unwrap_or(0))),
                        }
                    }
                }
            };
            match slot {
                Some(mut k) => {
                    // two changes on one syllable: the later one goes to the next free one
                    if at.contains_key(&k) {
                        match syls.iter().position(|x| x.0 == k).and_then(|p| syls[p + 1..].iter().find(|x| !at.contains_key(&x.0))) {
                            Some(n) => k = n.0,
                            None => {
                                trailing.push(c.clone());
                                continue;
                            }
                        }
                    }
                    at.insert(k, (*t, c.clone()));
                }
                None => trailing.push(c.clone()),
            }
        }
        let sounding = |t: f32| a.chords.iter().find(|c| c.start <= t + 0.05 && t < c.end).map(|c| chord_name(c, a.key));
        for line in &lines_idx {
            let Some(&f) = line.first() else { continue };
            if at.contains_key(&(f, 0)) {
                continue;
            }
            let t0 = syl_time.get(&(f, 0)).copied().unwrap_or(a.words[f].start);
            // a change a hair after the line starts moves to its start (one on
            // a later syllable of the first word stays there)
            let early = at.range((f, 0)..(f, usize::MAX)).next().map(|(k, v)| (*k, v.clone())).filter(|(_, v)| v.0 - t0 < 0.12);
            match early {
                Some((k, v)) => {
                    at.remove(&k);
                    at.insert((f, 0), v);
                }
                None => {
                    if let Some(c) = sounding(t0) {
                        at.insert((f, 0), (t0, c));
                    }
                }
            }
        }
        for idx in lines_idx {
            if idx.is_empty() {
                continue;
            }
            let mut line = String::new();
            for (n, i) in idx.into_iter().enumerate() {
                if let Some(g) = gaps.get(&i) {
                    let g: Vec<String> = g.iter().filter(|c| last_chord.replace((*c).clone()).as_deref() != Some(c.as_str())).map(|c| format!("[{c}]")).collect();
                    if !g.is_empty() {
                        if n == 0 {
                            out += &format!("{}\n", chord_run(&g));
                        } else {
                            line += &format!("{} ", chord_run(&g));
                        }
                    }
                }
                let text = a.words[i].text.trim();
                let mut from = 0;
                for ((_, off), (_, c)) in at.range((i, 0)..(i, usize::MAX)) {
                    let off = (*off).min(text.len());
                    line += &text[from..off];
                    if last_chord.as_deref() != Some(c.as_str()) {
                        line += &format!("[{c}]");
                    }
                    last_chord = Some(c.clone());
                    from = off;
                }
                line += &text[from..];
                line.push(' ');
            }
            // words that alone on a line would read as the name of a part ("Coro",
            // "Final") show their chord again, or lose the colon that makes them one
            let mut line = line.trim_end().to_string();
            if crate::song::section_heading(&line, false).is_some() || crate::song::is_section_label(&line) {
                match &last_chord {
                    Some(c) => line = format!("[{c}]{line}"),
                    None => line = line.trim_end_matches(':').to_string(),
                }
            }
            out += &line;
            out.push('\n');
        }
        if !trailing.is_empty() {
            let line: Vec<String> = trailing.iter().map(|c| format!("[{c}]")).collect();
            out += &format!("{}\n", chord_run(&line));
            last_chord = trailing.last().cloned();
        }
    }
    out
}

// ------------------------------------------------------------ putting it together

/// Whisper sometimes stretches a word over a long stretch with no singing
/// (a solo after the line): a word ends where the voice goes quiet for a while.
pub fn trim_to_voice(mut words: Vec<Word>, voice_lv: &[f32]) -> Vec<Word> {
    let quiet_for = (0.8 / PEAK_DT) as usize;
    for w in words.iter_mut() {
        if w.end - w.start < 1.5 {
            continue;
        }
        let from = ((w.start + 0.3) / PEAK_DT) as usize;
        let to = ((w.end / PEAK_DT) as usize).min(voice_lv.len());
        let mut run = 0;
        for i in from..to {
            if voice_lv[i] < 0.1 {
                run += 1;
                if run >= quiet_for {
                    let end = (i + 1 - run) as f32 * PEAK_DT;
                    w.end = end.max(w.start + 0.3);
                    break;
                }
            } else {
                run = 0;
            }
        }
    }
    words
}

/// Is there a voice, or only what the separation leaves of the band? (0.2 % of
/// the recording's level measured without a singer, 37 % and more with one.)
/// Whisper writes "Thank you." over such a rest.
pub fn somebody_sings(mix: &[f32], voice: &[f32]) -> bool {
    // the loud moments of each: a song may be sung for a few lines only
    let loud = |x: &[f32]| {
        let pieces: Vec<f32> = x.chunks(4096).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
        percentile(&pieces, 0.98)
    };
    loud(voice) > 0.02 * loud(mix)
}

/// Analyse a song from its mix, its voice (if separated) and the sung words.
/// `mix` and `voice` are mono at `rate`.
pub fn analyse(mix: &[f32], voice: Option<&[f32]>, rate: u32, words: Vec<Word>) -> Analysis {
    analyse_with(mix, voice, rate, words, None)
}

/// `model`: the ChordMini model's chord chances for the recording, when it ran.
pub fn analyse_with(mix: &[f32], voice: Option<&[f32]>, rate: u32, words: Vec<Word>, model: Option<&FrameChords>) -> Analysis {
    let duration = mix.len() as f32 / rate.max(1) as f32;
    let voice = voice.filter(|v| somebody_sings(mix, v));
    let (tempo, beats) = detect_beats(mix, rate);
    // chords from the band without the voice when we have it
    let band: Vec<f32> = match voice {
        Some(v) => mix.iter().zip(v).map(|(m, v)| m - v).collect(),
        None => mix.to_vec(),
    };
    let cr = detect_chords_with(&band, rate, &beats, duration, model);
    let peaks = levels(mix, rate);
    let voice_lv = match voice {
        Some(v) => levels(v, rate),
        None => {
            // without separation: where the words are
            let mut lv = vec![0f32; peaks.len()];
            for w in &words {
                let (a, b) = ((w.start / PEAK_DT) as usize, ((w.end / PEAK_DT) as usize).min(lv.len()));
                for x in lv.iter_mut().take(b).skip(a) {
                    *x = 1.0;
                }
            }
            lv
        }
    };
    let words = if voice.is_some() { trim_to_voice(words, &voice_lv) } else { words };
    // each word on the syllable start heard in the voice
    let onsets = voice.map(|v| voice_onsets(v, rate)).unwrap_or_default();
    let mut words = words;
    undo_lateness(&mut words, &onsets);
    settle_on_voice(&mut words, &onsets);
    let mut a = Analysis {
        duration,
        tempo,
        beats,
        meter: cr.meter,
        downbeat: cr.downbeat,
        key: cr.key,
        chords: cr.spans,
        words,
        sections: Vec::new(),
        chorus_found: false,
        peaks,
        voice: voice_lv,
        chroma: cr.chroma,
        chroma_t: cr.chroma_t,
        onsets,
        part_names: Vec::new(),
    };
    let (secs, found) = find_sections(&a);
    a.sections = secs;
    a.chorus_found = found;
    a
}

#[cfg(test)]
#[path = "studio_tests.rs"]
mod tests;
