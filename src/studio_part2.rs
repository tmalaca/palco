/// The model's 170 answers per frame folded into ours: each root's major-like
/// chords (major, 7, maj7, 6, sus, aug) and minor-like ones (minor, m7, dim…);
/// "no chord" and "other" go to the last state.
pub fn chordmini_states(p: &[f32]) -> [f32; N_STATES] {
    // per root, in the model's order: min maj dim aug min6 maj6 min7 minmaj7 maj7 7 dim7 hdim7 sus2 sus4
    const MINOR: [bool; 14] = [true, false, true, false, true, false, true, true, false, false, true, true, false, false];
    let mut s = [0f32; N_STATES];
    for (i, v) in p.iter().enumerate().take(170) {
        if i >= 168 {
            s[24] += v;
        } else {
            let (root, q) = (i / 14, i % 14);
            s[if MINOR[q] { 12 + root } else { root }] += v;
        }
    }
    s
}

/// The model's chord chances, one row per `dt` seconds.
pub struct FrameChords {
    pub dt: f32,
    pub probs: Vec<[f32; N_STATES]>,
}

/// Per beat, the model's average chances (scaled like `beat_scores`).
fn model_scores(fc: &FrameChords, bounds: &[f32]) -> Vec<[f32; N_STATES]> {
    let n = fc.probs.len();
    bounds
        .windows(2)
        .map(|w| {
            let a = ((w[0] / fc.dt).round() as usize).min(n.saturating_sub(1));
            let b = ((w[1] / fc.dt).round() as usize).clamp(a + 1, n.max(a + 1));
            let mut s = [0f32; N_STATES];
            for p in fc.probs.iter().take(b).skip(a) {
                for k in 0..N_STATES {
                    s[k] += p[k];
                }
            }
            let c = (b - a).min(n.saturating_sub(a)).max(1) as f32;
            s.map(|v| 2.0 * v / c)
        })
        .collect()
}

/// Tempo (BPM) and beat times of a recording.
pub fn detect_beats(x: &[f32], rate: u32) -> (f32, Vec<f32>) {
    let mono = resample_mono(x, rate, ONSET_RATE);
    let env = onset_envelope(&mono);
    let fps = ONSET_RATE as f32 / ONSET_HOP as f32;
    let bpm = estimate_tempo(&env, fps);
    let beats: Vec<f32> = track_beats(&env, fps, bpm).iter().map(|t| t + 1024.0 / ONSET_RATE as f32).collect();
    // the tempo the beats actually keep
    let gaps: Vec<f32> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    // (beat times come in steps of 23 ms: the middle gap alone would make 126 BPM
    // 123; the mean of the gaps about as long, leaving out beats skipped, does not)
    let med = percentile(&gaps, 0.5);
    let near: Vec<f32> = gaps.into_iter().filter(|g| (g - med).abs() <= 0.15 * med).collect();
    let med = mean(&near);
    (if med > 0.0 { (60.0 / med * 2.0).round() / 2.0 } else { bpm }, beats)
}

// ------------------------------------------------------------ lyrics lines and parts

fn clean(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric() || *c == '\'').flat_map(|c| c.to_lowercase()).collect()
}

/// Words into lines (index ranges): a long pause, or a capital letter once the
/// line is long enough, starts a new one.
pub fn lines(words: &[Word], bar: f32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    // the person's own lines, when the lyrics came from them
    if words.iter().any(|w| w.brk > 0) {
        for i in 1..words.len() {
            if words[i].brk > 0 {
                out.push((start, i));
                start = i;
            }
        }
        if start < words.len() {
            out.push((start, words.len()));
        }
        return out;
    }
    for i in 1..words.len() {
        let gap = words[i].start - words[i - 1].end;
        let n = i - start;
        let dur = words[i].start - words[start].start;
        let first = words[i].text.trim_start().chars().next();
        let cap = first.is_some_and(|c| c.is_uppercase()) && clean(&words[i].text) != "i";
        // (word times often touch, so a capital needs no pause)
        let brk = gap > (0.6 * bar).max(1.2) || (cap && (n >= 6 || (n >= 4 && dur >= 3.5 * bar))) || n >= 12 || dur >= 6.0 * bar;
        if brk {
            out.push((start, i));
            start = i;
        }
    }
    if start < words.len() {
        out.push((start, words.len()));
    }
    out
}

/// Word-level likeness of two lines (0..1).
fn line_likeness(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            dp[i][j] = if a[i - 1] == b[j - 1] { dp[i - 1][j - 1] + 1 } else { dp[i - 1][j].max(dp[i][j - 1]) };
        }
    }
    2.0 * dp[a.len()][b.len()] as f32 / (a.len() + b.len()) as f32
}

/// The block of lines that comes back most (the chorus): (length, starts).
pub fn repeated_block(texts: &[Vec<String>]) -> Option<(usize, Vec<usize>)> {
    repeated_block_with::<()>(texts, None)
}

/// The same, where lines with the same chords (`chords`, per line) count as
/// alike with fewer words in common (words misheard one of the times).
pub fn repeated_block_with<C: PartialEq>(texts: &[Vec<String>], chords: Option<&[Vec<C>]>) -> Option<(usize, Vec<usize>)> {
    let n = texts.len();
    let same = |i: usize, j: usize| {
        let l = line_likeness(&texts[i], &texts[j]);
        l >= 0.6 || (l >= 0.4 && chords.is_some_and(|c| c[i].len() >= 2 && c[i] == c[j]))
    };
    // how often each line comes back anywhere (a chorus line, "oh, oh…",
    // is sung many times, more than the block itself comes back)
    let back: Vec<usize> = (0..n).map(|i| (0..n).filter(|j| *j != i && same(i, *j)).count()).collect();
    let mut best: Option<(f32, usize, Vec<usize>)> = None;
    for len in 1..=8.min(n / 2) {
        for i in 0..n.saturating_sub(len) {
            let mut starts = vec![i];
            let mut j = i + len;
            while j + len <= n {
                if (0..len).all(|k| same(i + k, j + k)) {
                    starts.push(j);
                    j += len;
                } else {
                    j += 1;
                }
            }
            if starts.len() >= 2 {
                let words: usize = (0..len).map(|k| texts[i + k].len()).sum();
                if words < 4 {
                    continue;
                }
                let more = (i..i + len).map(|k| back[k] as f32).sum::<f32>() / len as f32 - (starts.len() - 1) as f32;
                let v = (len as f32).powf(1.2) * (starts.len() - 1) as f32 * (1.0 + 0.1 * more.max(0.0));
                if best.as_ref().is_none_or(|b| v > b.0) {
                    best = Some((v, len, starts));
                }
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// Where the voice is: runs of at least `min_gap` seconds of quiet split it.
pub fn voiced_runs(voice: &[f32], min_gap: f32) -> Vec<(f32, f32)> {
    let on: Vec<bool> = voice.iter().map(|v| *v > 0.22).collect();
    let mut runs: Vec<(f32, f32)> = Vec::new();
    let mut i = 0;
    while i < on.len() {
        if on[i] {
            let a = i;
            while i < on.len() && on[i] {
                i += 1;
            }
            let (s, e) = (a as f32 * PEAK_DT, i as f32 * PEAK_DT);
            match runs.last_mut() {
                Some(l) if s - l.1 < min_gap => l.1 = e,
                _ => runs.push((s, e)),
            }
        } else {
            i += 1;
        }
    }
    runs.retain(|r| r.1 - r.0 >= 0.8);
    runs
}

fn snap(t: f32, beats: &[f32]) -> f32 {
    beats.iter().copied().min_by(|a, b| (a - t).abs().partial_cmp(&(b - t).abs()).unwrap_or(std::cmp::Ordering::Equal)).filter(|b| (b - t).abs() < 1.0).unwrap_or(t)
}

/// Index of the beat (in `chroma_t`) that holds time `t`.
fn beat_at(a: &Analysis, t: f32) -> usize {
    a.chroma_t.partition_point(|x| *x <= t).saturating_sub(1)
}

fn dot(x: &[f32; 12], y: &[f32; 12]) -> f32 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

/// After how many beats the music of beats `a..b` repeats, if it clearly
/// does. Among near-equal repeats the one closest to 12 bars wins (a whole
/// verse rather than half of it).
fn repeat_period(ch: &[[f32; 12]], a: usize, b: usize, min_l: usize, meter: usize) -> Option<usize> {
    let b = b.min(ch.len());
    if b <= a || b - a < 2 * min_l {
        return None;
    }
    let max_l = (b - a) * 2 / 3;
    let vals: Vec<(usize, f32)> = (min_l..=max_l)
        .map(|l| {
            let n = b - a - l;
            (l, (0..n).map(|i| dot(&ch[a + i], &ch[a + i + l])).sum::<f32>() / n.max(1) as f32)
        })
        .collect();
    let base = vals.iter().map(|v| v.1).sum::<f32>() / vals.len().max(1) as f32;
    let best = vals.iter().cloned().fold((0, f32::MIN), |m, v| if v.1 > m.1 { v } else { m });
    if best.1 < base + 0.04 {
        return None;
    }
    // local peaks near the best
    let peaks: Vec<(usize, f32)> = (0..vals.len())
        .filter(|&i| vals[i].1 >= best.1 - 0.03 && (i == 0 || vals[i].1 >= vals[i - 1].1) && (i + 1 == vals.len() || vals[i].1 >= vals[i + 1].1))
        .map(|i| vals[i])
        .collect();
    let bars = |l: usize| l as f32 / meter as f32;
    peaks.into_iter().min_by(|x, y| (bars(x.0) / 12.0).log2().abs().partial_cmp(&(bars(y.0) / 12.0).log2().abs()).unwrap_or(std::cmp::Ordering::Equal)).map(|p| p.0)
}

/// The words of one part (indices, in order) cut into sung lines. Lines
/// follow the music: the part is split into 1–16 equal phrases and the
/// number that best lands on line-like words wins (a capital letter, after
/// a held note, after a comma).
pub fn phrase_lines(words: &[Word], idx: &[usize], bar: f32) -> Vec<Vec<usize>> {
    if idx.iter().any(|i| words[*i].brk > 0) {
        let mut out: Vec<Vec<usize>> = Vec::new();
        for i in idx {
            if words[*i].brk > 0 || out.is_empty() {
                out.push(Vec::new());
            }
            out.last_mut().unwrap().push(*i);
        }
        return out;
    }
    if idx.len() < 3 {
        return vec![idx.to_vec()];
    }
    let start = words[idx[0]].start;
    let end = words[*idx.last().unwrap()].end;
    let span = (end - start).max(0.1);
    let mut durs: Vec<f32> = idx.iter().map(|i| words[*i].end - words[*i].start).collect();
    durs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = durs[durs.len() / 2].max(0.1);
    let score = |k: usize| -> f32 {
        let w = &words[idx[k]];
        let prev = &words[idx[k - 1]];
        let first = w.text.trim_start().chars().next();
        let cap = if first.is_some_and(|c| c.is_uppercase()) { if clean(&w.text) == "i" { 0.4 } else { 1.0 } } else { 0.0 };
        let held = ((prev.end - prev.start) / med).min(3.0) / 3.0 * 0.8;
        let punct = if prev.text.trim_end().ends_with([',', '.', '!', '?', ';']) { 0.3 } else { 0.0 };
        cap + held + punct
    };
    let mut best: (f32, Vec<usize>) = (f32::MIN, Vec::new());
    let chars = |a: usize, b: usize| idx[a..b].iter().map(|i| words[*i].text.trim().chars().count() + 1).sum::<usize>() as f32;
    for n in [1usize, 2, 3, 4, 5, 6, 8, 10, 12, 16] {
        let d = span / n as f32;
        if n > 1 && (d < 1.0 * bar || n > idx.len() / 2) {
            continue;
        }
        let mut cuts = Vec::new();
        let mut total = 0.0;
        let mut last = 0usize;
        for j in 1..n {
            let t = start + j as f32 * d;
            let pick = (last + 1..idx.len())
                .filter(|k| (words[idx[*k]].start - t).abs() < 0.45 * d)
                .map(|k| (k, score(k) - 0.6 * (words[idx[k]].start - t).abs() / d))
                .fold(None, |m: Option<(usize, f32)>, v| if m.is_none_or(|m| v.1 > m.1) { Some(v) } else { m });
            match pick {
                Some((k, v)) => {
                    total += v;
                    cuts.push(k);
                    last = k;
                }
                None => total -= 0.3,
            }
        }
        let avg = if n == 1 { 0.35 } else { total / (n - 1) as f32 };
        // lines that read well: about 32 letters (a sung line in a chart),
        // and not much shorter than a bar or longer than four
        let mut bounds = vec![0];
        bounds.extend(&cuts);
        bounds.push(idx.len());
        let lens: Vec<f32> = bounds.windows(2).map(|w| chars(w[0], w[1])).collect();
        let text = lens.iter().map(|l| -0.3 * (l.max(4.0) / 32.0).log2().abs()).sum::<f32>() / lens.len() as f32;
        let shape = text - 0.08 * (d / (2.5 * bar)).log2().abs();
        if avg + shape > best.0 {
            best = (avg + shape, cuts);
        }
    }
    let mut out = Vec::new();
    let mut from = 0;
    for c in best.1 {
        out.push(idx[from..c].to_vec());
        from = c;
    }
    out.push(idx[from..].to_vec());
    out
}

/// Letters only, lower case, without accents (for comparing words).
fn plain(w: &str) -> String {
    clean(w)
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .filter(|c| *c != '\'')
        .collect()
}

/// How alike two texts are by their letters in order, 0..1 (longest common
/// run of letters, not necessarily together).
fn letters_likeness(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut row = vec![0u16; b.len() + 1];
    for x in &a {
        let mut diag = 0;
        for (k, y) in b.iter().enumerate() {
            let up = row[k + 1];
            row[k + 1] = if x == y { diag + 1 } else { up.max(row[k]) };
            diag = up;
        }
    }
    2.0 * row[b.len()] as f32 / (a.len() + b.len()) as f32
}

/// How alike two words are, 0..1 (edit distance).
fn word_likeness(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cur = row[j];
            row[j] = (prev + usize::from(a[i - 1] != b[j - 1])).min(row[j] + 1).min(row[j - 1] + 1);
            prev = cur;
        }
    }
    1.0 - row[b.len()] as f32 / a.len().max(b.len()) as f32
}

/// A short line that only names a part ("Refrão:", "[Verse 2]", "Ponte").
pub fn heading_part(line: &str) -> Option<Part> {
    let raw = line.trim();
    let marked = raw.starts_with(['[', '{', '(']) || raw.ends_with(':');
    let t = raw.trim_start_matches(['[', '{', '(']).trim_end_matches([']', '}', ')', ':']).trim();
    let t = t.strip_prefix("c:").unwrap_or(t).trim();
    let words: Vec<String> = t.split_whitespace().map(plain).collect();
    // "Refrão 2", "Verso 1", "Refrão final", "Chorus x2"; other short lines
    // only when written as a name ("Ponte:", "[Solo]")
    let tag = |w: &String| w.chars().all(|c| c.is_ascii_digit()) || ["final", "x2", "x3", "x4", "2x", "3x", "i", "ii", "iii", "iv"].contains(&w.as_str()) || w.ends_with('a') && w.len() <= 3;
    if words.is_empty() || words.len() > 3 || !(marked || words[1..].iter().all(tag)) {
        return None;
    }
    let w0 = words[0].as_str();
    let has = |k: &[&str]| k.iter().any(|x| w0 == *x);
    Some(if has(&["refrao", "chorus", "coro", "estribillo", "refrain"]) {
        Part::Chorus
    } else if w0.starts_with("pre") && ["refr", "chorus", "coro"].iter().any(|k| words.join("").contains(k)) {
        Part::PreChorus
    } else if has(&["ponte", "bridge", "puente", "pont"]) {
        Part::Bridge
    } else if has(&["solo"]) {
        Part::Solo
    } else if has(&["intro", "introducao", "introduccion", "introduction"]) {
        Part::Intro
    } else if has(&["final", "outro", "ending", "fim", "fin", "coda"]) {
        Part::Outro
    } else if has(&["instrumental", "interludio", "interlude"]) {
        Part::Instrumental
    } else if has(&["verso", "verse", "estrofe", "estrofa", "couplet"]) {
        Part::Verse
    } else {
        return None;
    })
}

/// The lyrics in a video's description, if it has them: the lines after a
/// "Letra:" / "Lyrics:" / "Paroles:" heading, else the longest block of
/// short lines with no links, tags or "Name: value" credits.
pub fn lyrics_from_description(desc: &str) -> Option<String> {
    let lines: Vec<&str> = desc.lines().map(|l| l.trim_end()).collect();
    let marker = |l: &str| {
        let t = plain(l.trim().trim_end_matches(':'));
        let raw = l.trim();
        (raw.ends_with(':') || raw.chars().all(|c| !c.is_lowercase()) || t.len() <= 7)
            && ["letra", "letras", "lyrics", "lyric", "paroles", "letradamusica", "songlyrics"].contains(&t.as_str())
    };
    // where a block of credits or links starts
    let other = |l: &str| {
        let t = l.trim();
        let low = t.to_lowercase();
        low.contains("http") || low.contains("www.") || t.starts_with('#') || t.starts_with('@') || t.contains('©') || t.contains('℗')
            // "FICHA TÉCNICA:", "Siga-nos nas redes:"
            || (t.ends_with(':') && t.len() > 3)
    };
    let credit = |l: &str| {
        // "Produção: Fulano", "Bass | Name", "Bateria - Fulano"
        let t = l.trim();
        let split = t.split_once([':', '|']).or_else(|| t.split_once(" - ")).or_else(|| t.split_once(" – "));
        match split {
            Some((k, v)) => !k.trim().is_empty() && k.split_whitespace().count() <= 4 && !v.trim().is_empty() && !k.contains(','),
            None => false,
        }
    };
    let lyric_like = |l: &str| {
        let t = l.trim();
        t.is_empty() || (t.chars().count() <= 90 && !other(t) && !credit(t) && t.chars().any(|c| c.is_alphabetic()))
    };
    let tidy = |block: &[&str]| -> Option<String> {
        let mut out: Vec<String> = Vec::new();
        for l in block {
            let t = l.trim();
            if t.is_empty() {
                if out.last().is_some_and(|x| !x.is_empty()) {
                    out.push(String::new());
                }
            } else {
                out.push(t.to_string());
            }
        }
        while out.last().is_some_and(|x| x.is_empty()) {
            out.pop();
        }
        (out.iter().filter(|x| !x.is_empty()).count() >= 4).then(|| out.join("\n"))
    };
    // 1. after a heading
    if let Some(m) = lines.iter().position(|l| marker(l)) {
        let mut end = lines.len();
        let mut blanks = 0;
        for (k, l) in lines.iter().enumerate().skip(m + 1) {
            blanks = if l.trim().is_empty() { blanks + 1 } else { 0 };
            // credits after the lyrics: two such lines in a row
            let credits = credit(l) && lines.get(k + 1).is_some_and(|n| credit(n));
            if other(l) || blanks >= 3 || credits {
                end = k;
                break;
            }
        }
        if let Some(t) = tidy(&lines[m + 1..end]) {
            return Some(t);
        }
    }
    // 2. the longest block of lyric-like lines (blank lines allowed inside)
    let mut best: Option<(usize, usize, usize)> = None; // (lines with text, start, end)
    let mut i = 0;
    while i < lines.len() {
        if !lyric_like(lines[i]) || lines[i].trim().is_empty() {
            i += 1;
            continue;
        }
        let a = i;
        while i < lines.len() && lyric_like(lines[i]) {
            i += 1;
        }
        let n = lines[a..i].iter().filter(|l| !l.trim().is_empty()).count();
        if best.is_none_or(|b| n > b.0) {
            best = Some((n, a, i));
        }
    }
    let (n, a, b) = best?;
    // a real song: enough lines, and some of them come back (a chorus)
    let texts: Vec<String> = lines[a..b].iter().map(|l| plain(l)).filter(|l| !l.is_empty()).collect();
    let repeats = texts.iter().enumerate().any(|(k, t)| texts[k + 1..].contains(t));
    if n >= 8 && repeats {
        tidy(&lines[a..b])
    } else {
        None
    }
}

/// Words that were not heard, sung before `t1` (starts from `lo` on are
/// theirs): each goes on a syllable start heard in the voice there, in order,
/// near where spreading them by their syllables would put them. Without a
/// start near, a word keeps the time it had.
fn place_on_voice(ws: &mut [Word], lo: f32, t1: f32, onsets: &[(f32, f32)]) {
    // (they are sung from the first start that is theirs)
    let t0 = ws.first().map(|w| w.start).unwrap_or(lo).max(lo).min(t1 - 0.05);
    let syl: Vec<usize> = ws.iter().map(|w| syllable_starts(w.text.trim()).len().max(1)).collect();
    let total: usize = syl.iter().sum();
    let span = (t1 - t0).max(0.05);
    // where each word would start, by syllables
    let mut acc = 0;
    let expect: Vec<f32> = syl
        .iter()
        .map(|n| {
            let e = t0 + span * acc as f32 / total as f32;
            acc += n;
            e
        })
        .collect();
    let cand: Vec<(f32, f32)> = onsets.iter().copied().filter(|o| o.0 > lo && o.0 < t1 - 0.06).collect();
    if cand.is_empty() {
        return;
    }
    // ordered matching: a word on a start costs how far it is from where
    // expected; a word left without one, or a clear start left over, costs too
    let (n, m) = (ws.len(), cand.len());
    const MISS: f32 = 0.35;
    let leave = |j: usize| 0.06 * (cand[j].1 / 5.0).clamp(0.3, 1.5);
    let mut cost = vec![vec![f32::MAX; m + 1]; n + 1];
    let mut from = vec![vec![0u8; m + 1]; n + 1];
    cost[0][0] = 0.0;
    for j in 1..=m {
        cost[0][j] = cost[0][j - 1] + leave(j - 1);
    }
    for k in 1..=n {
        cost[k][0] = k as f32 * MISS;
        from[k][0] = 1;
        for j in 1..=m {
            let skip_start = cost[k][j - 1] + leave(j - 1);
            let skip_word = cost[k - 1][j] + MISS;
            let take = cost[k - 1][j - 1] + (cand[j - 1].0 - expect[k - 1]).abs() / span.max(0.5);
            let (b, f) = if take <= skip_start && take <= skip_word { (take, 2) } else if skip_word <= skip_start { (skip_word, 1) } else { (skip_start, 0) };
            cost[k][j] = b;
            from[k][j] = f;
        }
    }
    let (mut k, mut j) = (n, m);
    let mut at: Vec<Option<f32>> = vec![None; n];
    while k > 0 {
        match from[k][j] {
            2 => {
                at[k - 1] = Some(cand[j - 1].0);
                k -= 1;
                j -= 1;
            }
            1 => k -= 1,
            _ => j -= 1,
        }
    }
    for (w, t) in ws.iter_mut().zip(&at) {
        if let Some(t) = t {
            w.start = *t;
        }
    }
    // in order, each until the next
    for i in 1..ws.len() {
        if ws[i].start < ws[i - 1].start + 0.05 {
            ws[i].start = ws[i - 1].start + 0.05;
        }
    }
    for i in 0..ws.len() {
        let next = ws.get(i + 1).map(|w| w.start).unwrap_or(t1);
        ws[i].end = next.max(ws[i].start + 0.05);
    }
}

/// Whisper writes every word of a recording late by about the same time (0.24 s
/// measured), more than `settle_on_voice` may move one. Find that time, the one
/// that puts most words on a start heard in the voice, and take it back.
pub fn undo_lateness(words: &mut [Word], onsets: &[(f32, f32)]) {
    // with a few words any time would do
    if words.len() < 8 || onsets.is_empty() {
        return;
    }
    let near = |t: f32| {
        let k = onsets.partition_point(|o| o.0 < t);
        onsets[k.saturating_sub(1)..(k + 1).min(onsets.len())].iter().map(|o| (o.0 - t).abs()).fold(f32::MAX, f32::min)
    };
    let fit = |by: f32| words.iter().map(|w| (-(near(w.start - by) / 0.04).powi(2)).exp()).sum::<f32>() / words.len() as f32;
    let (by, best) = (0..=45).map(|c| c as f32 * 0.01).map(|by| (by, fit(by))).fold((0.0, 0.0), |b, x| if x.1 > b.1 { x } else { b });
    if best < 0.4 || best < 1.25 * fit(0.0) {
        return;
    }
    // (the ends stay: each is cut where the next word starts)
    for w in words.iter_mut() {
        w.start = (w.start - by).max(0.0);
    }
}

/// The words where somebody sings: elsewhere they are the model imagining things.
pub fn sung_words(mut words: Vec<Word>, voice_lv: &[f32]) -> Vec<Word> {
    words.retain(|w| {
        // (words come late: the last one of a line may start after the voice stopped)
        let (a, b) = (((w.start - 0.5).max(0.0) / PEAK_DT) as usize, ((w.end / PEAK_DT) as usize + 1).min(voice_lv.len()));
        w.text.chars().any(char::is_alphanumeric) && a < b && voice_lv[a..b].iter().cloned().fold(0.0, f32::max) > 0.12
    });
    words
}

/// Words on the syllable starts heard in the voice: each word's start moves
/// to the nearest start heard from 0.25 s before it to 0.12 s after it (the
/// words heard come a little late or early), never back over the word before;
/// further back when it would otherwise start on its own second syllable.
pub fn settle_on_voice(words: &mut [Word], onsets: &[(f32, f32)]) {
    if onsets.is_empty() {
        return;
    }
    for i in 0..words.len() {
        let w = words[i].start;
        let floor = if i > 0 { words[i - 1].start + 0.08 } else { f32::MIN };
        // well before it only while the word before keeps a start for each of its syllables
        let keeps = |t: f32| i == 0 || t >= w - 0.08 || onsets.iter().filter(|o| o.0 >= words[i - 1].start - 0.03 && o.0 < t - 0.03).count() >= syllable_starts(words[i - 1].text.trim()).len();
        let best = onsets.iter().filter(|o| o.0 >= (w - 0.25).max(floor) && o.0 <= w + 0.12 && keeps(o.0)).min_by(|a, b| (a.0 - w).abs().total_cmp(&(b.0 - w).abs()));
        if let Some(o) = best {
            let mut at = o.0;
            // fewer starts from there to the next word than it has syllables: it
            // sits on a later one of its own, and began on one before
            let mine = syllable_starts(words[i].text.trim()).len();
            // (the next word may still be late: a start just before it is its own)
            let until = words.get(i + 1).map_or(f32::MAX, |n| n.start - 0.15).min(w + 1.5);
            let left = |t: f32| onsets.iter().filter(|o| o.0 > t - 0.03 && o.0 < until).count();
            let before = |t: f32| onsets.iter().rev().map(|o| o.0).find(|o| *o < t - 0.03 && *o >= floor);
            while left(at) < mine {
                match before(at).filter(|t| *t >= w - 0.4 && keeps(*t)) {
                    Some(t) => at = t,
                    None => break,
                }
            }
            // two starts this close are one syllable: a consonant and its vowel
            if let Some(t) = before(at).filter(|t| at - *t < 0.13 && keeps(*t)) {
                at = t;
            }
            words[i].start = at;
        }
        if i > 0 && words[i - 1].end > words[i].start {
            words[i - 1].end = words[i].start;
        }
        if words[i].end < words[i].start + 0.05 {
            words[i].end = words[i].start + 0.05;
        }
        if i > 0 && words[i - 1].end < words[i - 1].start + 0.05 {
            words[i - 1].end = words[i - 1].start + 0.05;
        }
    }
}

/// The lyrics the person gave (one line per sung line, a blank line between
/// parts, part names allowed) laid over what was heard: every lyric word
/// gets the time of the heard word it matches (an alignment that allows
/// words misheard, missing or extra); the rest are spread between them.
pub fn fit_lyrics(heard: &[Word], lyrics: &str) -> Vec<Word> {
    fit_lyrics_on(heard, lyrics, &[])
}

