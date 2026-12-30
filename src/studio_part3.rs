/// The same, with the syllable starts heard in the voice (`onsets`): words
/// not heard are put on the starts sung where they should be, by their
/// syllables, instead of being spread by their length.
pub fn fit_lyrics_on(heard: &[Word], lyrics: &str, onsets: &[(f32, f32)]) -> Vec<Word> {
    // the lyric words, with where lines and stanzas start
    let mut lw: Vec<Word> = Vec::new();
    let mut next_brk = 2u8;
    let mut named: Vec<(usize, Part)> = Vec::new();
    for line in lyrics.lines() {
        let t = line.trim();
        if t.is_empty() {
            next_brk = 2;
            continue;
        }
        if let Some(p) = heading_part(t) {
            next_brk = 2;
            named.push((lw.len(), p));
            continue;
        }
        for (k, tok) in t.split_whitespace().enumerate() {
            lw.push(Word { text: tok.to_string(), start: -1.0, end: -1.0, brk: if k == 0 { next_brk.max(1) } else { 0 } });
        }
        next_brk = 1;
    }
    if lw.is_empty() {
        return heard.to_vec();
    }
    lw[0].brk = 2;
    // remember named parts in the words themselves: a stanza start marked 2
    // keeps its name through `given_stanzas` (encoded as 10 + part index)
    for (i, p) in named {
        if let Some(w) = lw.get_mut(i) {
            w.brk = 10 + Part::ALL.iter().position(|x| *x == p).unwrap_or(0) as u8;
        }
    }
    // lyrics in one block (a video's description often has no blank lines):
    // no parts from them, the parts come from what repeats
    let stanzas = lw.iter().filter(|w| w.brk >= 2).count() >= 2;
    if !stanzas {
        for w in lw.iter_mut() {
            w.brk = w.brk.min(1);
        }
    }
    let n = lw.len();
    let m = heard.len();
    let lp: Vec<String> = lw.iter().map(|w| plain(&w.text)).collect();
    let hp: Vec<String> = heard.iter().map(|w| plain(&w.text)).collect();
    let pair = |i: usize, j: usize| -> f32 {
        if lp[i] == hp[j] {
            2.0
        } else {
            let l = word_likeness(&lp[i], &hp[j]);
            if l >= 0.6 { 1.0 } else { -0.6 }
        }
    };
    // alignment where the lyrics may be sung again from any line (lyrics
    // often give a chorus once though it is sung three times): a lyric word
    // unheard or a heard word extra inside a line costs 1, a heard word
    // between lines less (heard words before the lyrics are free), going back
    // (or ahead) to another line costs `JUMP`
    const JUMP: f32 = 5.0;
    const BETWEEN: f32 = 0.5;
    let bound: Vec<bool> = (0..=n).map(|i| i == 0 || i == n || lw[i].brk >= 1).collect();
    let neg = f32::MIN / 4.0;
    let mut dp = vec![vec![neg; m + 1]; n + 1];
    // 1 diagonal, 2 lyric word unheard, 3 heard word extra, 4 jump, 5 start, 6 line misheard
    let mut from = vec![vec![0u8; m + 1]; n + 1];
    let mut jump_from = vec![0usize; m + 1];
    // a whole line sung as heard words that are not its words but sound
    // a little alike and are as long (misheard), costs a little per word
    const SUB: f32 = 0.1;
    let syl = |t: &str| syllable_starts(t.trim()).len().max(1);
    let mut lsyl = vec![0usize; n + 1];
    for i in 0..n {
        lsyl[i + 1] = lsyl[i] + syl(&lw[i].text);
    }
    let mut hsyl = vec![0usize; m + 1];
    for j in 0..m {
        hsyl[j + 1] = hsyl[j] + syl(&heard[j].text);
    }
    let mut line_from = vec![0usize; n + 1];
    let mut last = 0;
    for i in 1..=n {
        line_from[i] = last;
        if bound[i] {
            last = i;
        }
    }
    let mut sub_from = vec![vec![0u32; m + 1]; n + 1];
    for j in 0..=m {
        for i in 0..=n {
            let mut best = if i == 0 { (0.0, 5u8) } else { (neg, 0u8) };
            if i > 0 && j > 0 {
                let d = dp[i - 1][j - 1] + pair(i - 1, j - 1);
                if d > best.0 {
                    best = (d, 1);
                }
            }
            if i > 0 {
                let u = dp[i - 1][j] - 1.0;
                if u > best.0 {
                    best = (u, 2);
                }
            }
            if j > 0 {
                let l = dp[i][j - 1] - if bound[i] { BETWEEN } else { 1.0 };
                if l > best.0 {
                    best = (l, 3);
                }
            }
            // (a whole text pasted as one line is not a misheard line)
            if i > 0 && bound[i] && j >= 2 && i - line_from[i] <= 60 {
                let st = line_from[i];
                let ls = (lsyl[i] - lsyl[st]) as f32;
                for j0 in j.saturating_sub(2 * (i - st) + 2)..=j - 2 {
                    let hs = (hsyl[j] - hsyl[j0]) as f32;
                    if hs < 0.6 * ls || hs > 1.6 * ls {
                        continue;
                    }
                    // (the more its letters sound alike, the less)
                    let lt: String = lp[st..i].concat();
                    let ht: String = hp[j0..j].concat();
                    let like = letters_likeness(&lt, &ht);
                    if like < 0.4 {
                        continue;
                    }
                    let v = dp[st][j0] - SUB * (j - j0) as f32 - 1.5 * (1.0 - like);
                    if v > best.0 {
                        best = (v, 6);
                        sub_from[i][j] = j0 as u32;
                    }
                }
            }
            dp[i][j] = best.0;
            from[i][j] = best.1;
        }
        // from the end of the best line to the start of another
        let Some(e) = (1..=n).filter(|i| bound[*i]).max_by(|a, b| dp[*a][j].total_cmp(&dp[*b][j])) else { continue };
        jump_from[j] = e;
        let v = dp[e][j] - JUMP;
        for s in (0..n).filter(|s| bound[*s] && *s != e) {
            if v > dp[s][j] {
                dp[s][j] = v;
                from[s][j] = 4;
            }
        }
        for i in 1..=n {
            let u = dp[i - 1][j] - 1.0;
            if u > dp[i][j] {
                dp[i][j] = u;
                from[i][j] = 2;
            }
        }
    }
    // the singing ends at the end of a line (before the lyrics' end costs a little)
    const EARLY_END: f32 = 2.0;
    let end = (1..=n).filter(|i| bound[*i]).max_by(|a, b| {
        let s = |i: usize| dp[i][m] - if i < n { EARLY_END } else { 0.0 };
        s(*a).total_cmp(&s(*b))
    });
    enum Step {
        Lyric(usize, Option<usize>),
        Heard(usize, bool),
        Jump,
        Sub(usize, usize, usize),
    }
    let mut steps = Vec::new();
    let (mut i, mut j) = (end.unwrap_or(n), m);
    loop {
        match from[i][j] {
            1 => {
                steps.push(Step::Lyric(i - 1, Some(j - 1)));
                i -= 1;
                j -= 1;
            }
            2 => {
                steps.push(Step::Lyric(i - 1, None));
                i -= 1;
            }
            3 => {
                steps.push(Step::Heard(j - 1, bound[i] && i > 0));
                j -= 1;
            }
            4 => {
                steps.push(Step::Jump);
                i = jump_from[j];
            }
            6 => {
                let (st, j0) = (line_from[i], sub_from[i][j] as usize);
                steps.push(Step::Sub(st, i, j0));
                i = st;
                j = j0;
            }
            _ => break,
        }
    }
    steps.reverse();
    // lyrics sung once through but their last lines not heard: still theirs
    let end_at = end.unwrap_or(n);
    if end_at < n && !steps.iter().any(|s| matches!(s, Step::Jump)) {
        steps.extend((end_at..n).map(|i| Step::Lyric(i, None)));
    }
    // the words sung: lyric words with the time of the heard word they match
    // (or misheard in the same place), and heard lines the lyrics don't have
    let stanza_brk = if stanzas { 2 } else { 1 };
    let mut out: Vec<Word> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    let mut fresh = false;
    let flush = |run: &mut Vec<usize>, out: &mut Vec<Word>, fresh: &mut bool| {
        if run.len() >= 4 {
            for (k, &h) in run.iter().enumerate() {
                let mut w = heard[h].clone();
                w.brk = if k == 0 { stanza_brk } else { w.brk.min(1) };
                out.push(w);
            }
            *fresh = true;
        }
        run.clear();
    };
    for st in steps {
        match st {
            Step::Lyric(i, h) => {
                flush(&mut run, &mut out, &mut fresh);
                let mut w = lw[i].clone();
                if let Some(h) = h {
                    w.start = heard[h].start;
                    w.end = heard[h].end;
                }
                if fresh && bound[i] && !out.is_empty() {
                    w.brk = w.brk.max(stanza_brk);
                }
                fresh = false;
                out.push(w);
            }
            Step::Heard(h, between) => {
                if between {
                    run.push(h);
                }
            }
            Step::Jump => {
                flush(&mut run, &mut out, &mut fresh);
                fresh = true;
            }
            Step::Sub(a, b, h) => {
                // the line starts where those words start; its words go on the voice
                flush(&mut run, &mut out, &mut fresh);
                for i in a..b {
                    let mut w = lw[i].clone();
                    if i == a {
                        w.start = heard[h].start;
                        w.end = heard[h].end;
                        if fresh && !out.is_empty() {
                            w.brk = w.brk.max(stanza_brk);
                        }
                    }
                    out.push(w);
                }
                fresh = false;
            }
        }
    }
    flush(&mut run, &mut out, &mut fresh);
    if out.is_empty() {
        return heard.to_vec();
    }
    if stanzas {
        out[0].brk = out[0].brk.max(2);
    }
    let mut lw = out;
    let n = lw.len();
    // words with no time: spread between their neighbours by their length
    let mut k = 0;
    while k < n {
        if lw[k].start >= 0.0 {
            k += 1;
            continue;
        }
        let a = k;
        while k < n && lw[k].start < 0.0 {
            k += 1;
        }
        let len = |w: &Word| w.text.chars().count() as f32 + 1.0;
        let total: f32 = lw[a..k].iter().map(len).sum();
        // (a missed word right after a heard one starts after that one's sound)
        let t0 = if a > 0 { if onsets.is_empty() { lw[a - 1].end.max(lw[a - 1].start + 0.1) } else { lw[a - 1].start + 0.1 } } else { (lw.get(k).map(|w| w.start).unwrap_or(0.0) - 0.3 * (k - a) as f32).max(0.0) };
        let t1 = lw.get(k).map(|w| w.start).unwrap_or(t0 + 0.3 * (k - a) as f32).max(t0 + 0.05 * (k - a) as f32);
        // (sung on from the word before, not spread over a solo up to the next)
        let syl_run: usize = lw[a..k].iter().map(|w| syllable_starts(w.text.trim()).len().max(1)).sum();
        let t1 = if a > 0 { t1.min(t0 + 0.6 * syl_run as f32 + 1.0) } else { t1 };
        let mut t = t0;
        for w in lw[a..k].iter_mut() {
            let d = (t1 - t0) * len(w) / total;
            w.start = t;
            w.end = t + d;
            t += d;
        }
        if !onsets.is_empty() {
            // the heard word before keeps a start for each of its syllables
            let lo = if a > 0 {
                let prev = &lw[a - 1];
                let n = syllable_starts(prev.text.trim()).len();
                onsets.iter().filter(|o| o.0 >= prev.start - 0.03).nth(n).map(|o| o.0 - 0.01).unwrap_or(t1)
            } else {
                t0 - 0.3
            };
            place_on_voice(&mut lw[a..k], lo, t1, onsets);
        }
    }
    // in order, each lasting until the next
    for i in 1..n {
        if lw[i].start < lw[i - 1].start + 0.01 {
            lw[i].start = lw[i - 1].start + 0.01;
        }
    }
    for i in 0..n {
        let next = lw.get(i + 1).map(|w| w.start);
        let w = &mut lw[i];
        if let Some(nx) = next {
            w.end = if w.end > w.start && w.end < nx { w.end } else { nx };
        }
        w.end = w.end.max(w.start + 0.05);
    }
    lw
}

/// Parts from the lyrics the person gave: each stanza is a part; a part name
/// written above it wins; otherwise the stanza that comes back most is the
/// chorus and other stanzas that come back right before it, the pre-chorus.
fn given_stanzas(ws: &[Word]) -> (Vec<(f32, Part)>, bool) {
    let mut st: Vec<(usize, usize, Option<Part>)> = Vec::new();
    for i in 0..ws.len() {
        if ws[i].brk >= 2 || i == 0 {
            let named = (ws[i].brk >= 10).then(|| Part::ALL.get((ws[i].brk - 10) as usize).copied()).flatten();
            st.push((i, ws.len(), named));
            let k = st.len();
            if k >= 2 {
                st[k - 2].1 = i;
            }
        }
    }
    let texts: Vec<Vec<String>> = st.iter().map(|(a, b, _)| ws[*a..*b].iter().map(|w| plain(&w.text)).filter(|w| !w.is_empty()).collect()).collect();
    // groups of alike stanzas
    let n = st.len();
    let mut group = vec![usize::MAX; n];
    let mut g = 0;
    for i in 0..n {
        if group[i] != usize::MAX {
            continue;
        }
        group[i] = g;
        for j in i + 1..n {
            if group[j] == usize::MAX && line_likeness(&texts[i], &texts[j]) >= 0.7 {
                group[j] = g;
            }
        }
        g += 1;
    }
    let count = |gg: usize| group.iter().filter(|x| **x == gg).count();
    let chorus = (0..g).filter(|gg| count(*gg) >= 2).max_by_key(|gg| count(*gg) * group.iter().zip(&texts).filter(|(x, _)| *x == gg).map(|(_, t)| t.len()).max().unwrap_or(0));
    let mut out = Vec::new();
    for k in 0..n {
        let part = match st[k].2 {
            Some(p) => p,
            None if Some(group[k]) == chorus => Part::Chorus,
            None if count(group[k]) >= 2 && k + 1 < n && Some(group[k + 1]) == chorus && (0..n).filter(|x| group[*x] == group[k]).all(|x| x + 1 < n && Some(group[x + 1]) == chorus) => Part::PreChorus,
            // a stanza that comes back right after each chorus ("traz, traz…")
            None if count(group[k]) >= 2 && (0..n).filter(|x| group[*x] == group[k]).all(|x| x > 0 && Some(group[x - 1]) == chorus) => Part::Bridge,
            // a last short stanza on its own ("Traz, traz") is the ending
            None if k + 1 == n && n > 1 && count(group[k]) == 1 && texts[k].len() <= 4 => Part::Outro,
            None => Part::Verse,
        };
        out.push((ws[st[k].0].start, part));
    }
    let named_chorus = st.iter().any(|s| s.2 == Some(Part::Chorus));
    (out, chorus.is_some() || named_chorus)
}

/// The song's parts: instrumental stretches (intro, solo, end), the chorus
/// where the words come back, verses for the rest; strophic songs (same
/// tune, new words) are split where the tune repeats.
pub fn find_sections(a: &Analysis) -> (Vec<Section>, bool) {
    let dur = a.duration.max(0.1);
    let beat = if a.tempo > 0.0 { 60.0 / a.tempo } else { 0.5 };
    let bar = beat * a.meter.max(1) as f32;
    let words: Vec<&Word> = a.words.iter().collect();
    let ws: Vec<Word> = words.iter().map(|w| (*w).clone()).collect();
    let lns = lines(&ws, bar);
    let texts: Vec<Vec<String>> = lns.iter().map(|(s, e)| ws[*s..*e].iter().map(|w| clean(&w.text)).filter(|w| !w.is_empty()).collect()).collect();
    let line_time = |i: usize| (ws[lns[i].0].start, ws[lns[i].1 - 1].end);

    // vocal stretches: from the voice level, or from the words when there is no level
    let mut runs = voiced_runs(&a.voice, (2.2 * bar).max(3.0));
    if runs.is_empty() && !lns.is_empty() {
        runs.push((line_time(0).0, line_time(lns.len() - 1).1));
    }
    // each line's chords, to tell lines apart that were heard a little
    // differently each time (only when the song has more than one chord pattern)
    let line_chords: Vec<Vec<(usize, bool)>> = (0..lns.len())
        .map(|i| {
            let (s, e) = line_time(i);
            let mut seq: Vec<(usize, bool)> = Vec::new();
            for c in a.chords.iter().filter(|c| c.end > s + 0.1 && c.start < e - 0.1) {
                if seq.last() != Some(&(c.root, c.minor)) {
                    seq.push((c.root, c.minor));
                }
            }
            seq
        })
        .collect();
    let pairs = (lns.len() * lns.len().saturating_sub(1) / 2).max(1);
    let same_pairs = (0..lns.len()).flat_map(|i| (i + 1..lns.len()).map(move |j| (i, j))).filter(|(i, j)| line_chords[*i] == line_chords[*j]).count();
    let chords_tell = same_pairs * 2 < pairs;
    let chords_of = if chords_tell { Some(&line_chords[..]) } else { None };
    // chorus lines: the block of lines that comes back most
    let mut line_part: Vec<Option<Part>> = vec![None; lns.len()];
    let block = repeated_block_with(&texts, chords_of);
    if let Some((len, starts)) = &block {
        for s in starts {
            for k in 0..*len {
                line_part[s + k] = Some(Part::Chorus);
            }
        }
    }
    let found = block.is_some();
    // how often the music comes back decides too: the first lines of the block
    // that never come back on their own are a pre-chorus, and lines alike to
    // the chorus later on (a last chorus sung differently) are chorus too
    let alike = |i: usize, j: usize| {
        let l = line_likeness(&texts[i], &texts[j]);
        l >= 0.6 || (l >= 0.4 && chords_of.is_some_and(|c| c[i].len() >= 2 && c[i] == c[j]))
    };
    if let Some((len, starts)) = &block {
        let (len, first) = (*len, starts[0]);
        let in_block = |j: usize| starts.iter().any(|s| j >= *s && j < s + len);
        let elsewhere = |k: usize| (0..lns.len()).filter(|j| !in_block(*j) && alike(first + k, *j)).count();
        // (and the last ones that never come back alone are what follows the chorus)
        let lead = (0..len).take_while(|k| elsewhere(*k) == 0).count();
        let trail = if lead < len { (lead..len).rev().take_while(|k| elsewhere(*k) == 0).count() } else { 0 };
        let mut core: Vec<usize> = (0..len).collect();
        if lead + trail < len && len - lead - trail >= 2 {
            core = (lead..len - trail).collect();
            for s in starts {
                for k in 0..lead {
                    line_part[s + k] = Some(Part::PreChorus);
                }
                for k in len - trail..len {
                    line_part[s + k] = Some(Part::Bridge);
                }
            }
        }
        // more chorus: free lines alike to two different chorus lines in their
        // order, within three lines, with what lies between them (one line
        // alike again and again, "la, la", is not enough)
        let chorus_like: Vec<Option<usize>> = (0..lns.len()).map(|j| if line_part[j].is_none() { core.iter().copied().find(|k| alike(first + k, j)) } else { None }).collect();
        let mut j = 0;
        while j < lns.len() {
            if let Some(kj) = chorus_like[j] {
                // the next line within three alike to a later chorus line
                if let Some(nx) = (j + 1..(j + 3).min(lns.len() - 1) + 1).find(|x| chorus_like[*x].is_some_and(|kx| kx > kj)) {
                    if (j..=nx).all(|x| line_part[x].is_none() || chorus_like[x].is_some()) {
                        for x in j..=nx {
                            line_part[x] = Some(Part::Chorus);
                        }
                    }
                    j = nx;
                    continue;
                }
            }
            j += 1;
        }
        // and a free line right after a chorus line that goes on with the
        // chorus in its order (the chorus's last line, sung once more at the end)
        let ks = |j: usize| -> Vec<usize> { core.iter().copied().filter(|k| alike(first + k, j)).collect() };
        for j in 1..lns.len() {
            if line_part[j].is_none() && line_part[j - 1] == Some(Part::Chorus) {
                let (before, now) = (ks(j - 1), ks(j));
                if before.iter().any(|kp| now.contains(&(kp + 1))) {
                    line_part[j] = Some(Part::Chorus);
                }
            }
        }
    }
    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
        for (i, t) in texts.iter().enumerate() {
            eprintln!("line {i:>2} {:>6.1} {:?} {}", line_time(i).0, line_part[i], t.join(" "));
        }
        eprintln!("chorus block {block:?}, chords tell lines apart: {chords_tell}");
    }
    // then, word by word (heard lines are often cut in odd places): the words
    // that end the stretches before a chorus and are alike in two or more of
    // them are the pre-chorus; those that begin the stretches after a chorus
    // ("la, la…") are the bridge
    let word_part: Vec<Option<Part>> = {
        let mut m = vec![None; ws.len()];
        for (i, (s, e)) in lns.iter().enumerate() {
            m[*s..*e].iter_mut().for_each(|x| *x = line_part[i]);
        }
        m
    };
    let in_chorus: Vec<bool> = word_part.iter().map(|p| p.is_some()).collect();
    let mut extra_parts: Vec<(f32, Part)> = Vec::new();
    if found {
        // stretches of words outside the chorus: (first, end, after a chorus, before one)
        let mut stretches: Vec<(usize, usize, bool, bool)> = Vec::new();
        let mut i = 0;
        while i < ws.len() {
            if in_chorus[i] {
                i += 1;
                continue;
            }
            let st = i;
            while i < ws.len() && !in_chorus[i] {
                i += 1;
            }
            // (right after / right before the chorus itself, not its pre-chorus)
            stretches.push((st, i, st > 0 && word_part[st - 1] == Some(Part::Chorus), i < ws.len() && word_part[i] == Some(Part::Chorus)));
        }
        let lyric_lines = ws.iter().any(|w| w.brk > 0);
        let words_of = |a: usize, b: usize| -> Vec<String> { ws[a..b].iter().map(|w| clean(&w.text)).collect() };
        const ALIKE: f32 = 0.7;
        // how many words two stretches share from their ends (or starts)
        let from_end = |x: (usize, usize), y: (usize, usize), tail: bool| -> (usize, usize) {
            let (mut p, mut q) = (words_of(x.0, x.1), words_of(y.0, y.1));
            if tail {
                p.reverse();
                q.reverse();
            }
            let (n, m) = (p.len().min(60), q.len().min(60));
            let mut dp = vec![vec![0usize; m + 1]; n + 1];
            for i in 1..=n {
                for j in 1..=m {
                    dp[i][j] = if p[i - 1] == q[j - 1] { dp[i - 1][j - 1] + 1 } else { dp[i - 1][j].max(dp[i][j - 1]) };
                }
            }
            let mut best = (0, 0);
            for i in 6..=n {
                for j in 6..=m {
                    let c = dp[i][j];
                    // (the last word of each counts: the stretch must end alike)
                    // (and its last words too: two verses that end alike
                    // before the same pre-chorus are not part of it)
                    // (words from the lyrics are the same each time: stricter)
                    let need = if lyric_lines { 5 } else { 4 };
                    let close = c - dp[i - 6][j] >= need && c - dp[i][j - 6] >= need;
                    if c >= 6 && close && c as f32 >= ALIKE * i.max(j) as f32 && p[i - 1] == q[j - 1] && i + j > best.0 + best.1 {
                        best = (i, j);
                    }
                }
            }
            best
        };
        for tail in [true, false] {
            let part = if tail { Part::PreChorus } else { Part::Bridge };
            let idx: Vec<usize> = (0..stretches.len()).filter(|k| if tail { stretches[*k].3 } else { stretches[*k].2 }).collect();
            let mut take = vec![0usize; stretches.len()];
            for (x, &ka) in idx.iter().enumerate() {
                for &kb in &idx[x + 1..] {
                    let (sa, sb) = (stretches[ka], stretches[kb]);
                    let (la, lb) = from_end((sa.0, sa.1), (sb.0, sb.1), tail);
                    take[ka] = take[ka].max(la);
                    take[kb] = take[kb].max(lb);
                }
            }
            for (k, n) in take.iter().enumerate() {
                let (st, en, _, _) = stretches[k];
                if *n == 0 || *n > en - st {
                    continue;
                }
                if tail {
                    // lyric lines given: the pre-chorus starts at a line
                    let mut c = en - n;
                    if lyric_lines {
                        if let Some(&(a, b)) = lns.iter().find(|(a, b)| *a < c && c < *b) {
                            c = if c - a < b - c { a } else { b.min(en - 1) };
                        }
                    }
                    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                        eprintln!("pre-chorus from word {} ({}) snapped to {} ({})", en - n, ws[en - n].text, c, ws[c].text);
                    }
                    extra_parts.push((ws[c].start, part));
                } else {
                    extra_parts.push((ws[st].start, part));
                    // the bridge goes on while the singing does (its last
                    // "la, la" was heard differently); after a pause, a verse
                    let mut n = *n;
                    while st + n < en && ws[st + n].start - ws[st + n - 1].end < bar {
                        n += 1;
                    }
                    if st + n + 6 <= en {
                        extra_parts.push((ws[st + n].start, Part::Verse));
                    }
                }
            }
        }
        if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
            eprintln!("pre-chorus and bridge cuts {extra_parts:?}");
        }
    }
    let blocks: Vec<(usize, Vec<usize>)> = block.iter().cloned().collect();

    // the singing cut into stanzas: chorus blocks, long pauses, and new
    // stanzas where the tune comes back (strophic songs)
    let mut cuts: Vec<(f32, Part)> = Vec::new(); // start of each sung stanza and its part
    // (a stanza under a heading, "Refrão:", is marked by its part instead of 2)
    let given = ws.iter().any(|w| w.brk >= 2);
    let mut found = found;
    if given {
        let (c, f) = given_stanzas(&ws);
        cuts = c;
        found = f;
    }
    for (i, _) in lns.iter().enumerate().filter(|_| !given) {
        let (s, _) = line_time(i);
        let prev_gap = if i == 0 { f32::MAX } else { s - line_time(i - 1).1 };
        let part = line_part[i].unwrap_or(Part::Verse);
        let starts_block = blocks.iter().any(|(_, st)| st.contains(&i));
        let changes = i == 0 || line_part[i] != line_part[i - 1] || starts_block;
        if changes || prev_gap > (2.2 * bar).max(3.0) {
            cuts.push((s, part));
        }
    }
    if !given && !extra_parts.is_empty() {
        // a bridge then a pre-chorus in one stretch: the bridge's verse cut
        // goes when the pre-chorus starts first
        cuts.retain(|c| !extra_parts.iter().any(|e| (e.0 - c.0).abs() < 0.5));
        cuts.extend(extra_parts.iter().copied());
        cuts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        // a verse cut inside a pre-chorus or a bridge goes
        let mut kept: Vec<(f32, Part)> = Vec::new();
        for c in cuts {
            if c.1 == Part::Verse && kept.last().is_some_and(|l| matches!(l.1, Part::PreChorus) && extra_parts.iter().all(|e| (e.0 - c.0).abs() > 0.01)) {
                continue;
            }
            kept.push(c);
        }
        cuts = kept;
    }
    // a verse stretch whose tune comes back (strophic songs, or two verses in
    // a row): new stanza at each repeat, on the word nearest to it
    if !given && !a.chroma.is_empty() && !cuts.is_empty() {
        let mut extra = Vec::new();
        let min_l = (4 * a.meter.max(1)).max(8);
        for k in 0..cuts.len() {
            if cuts[k].1 != Part::Verse {
                continue;
            }
            let s = cuts[k].0;
            let last_word = ws.iter().filter(|w| w.start < cuts.get(k + 1).map(|c| c.0).unwrap_or(f32::MAX)).map(|w| w.end).fold(s, f32::max);
            let (ba, bb) = (beat_at(a, s), beat_at(a, last_word) + 1);
            let rp = repeat_period(&a.chroma, ba, bb, min_l, a.meter.max(1));
            if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                eprintln!("stanza {s:.1}..{last_word:.1} beats {ba}..{bb} period {rp:?} beat {:.2}", a.chroma_t.get(ba + 1).unwrap_or(&0.0) - a.chroma_t.get(ba).unwrap_or(&0.0));
            }
            if let Some(l) = rp {
                let mut j = ba + l;
                while j + l / 2 < bb {
                    // the singer may speed up or slow down: line the repeat up with the
                    // first stanza's music within two bars
                    let m = a.meter.max(1);
                    let fit = |jj: usize| -> f32 {
                        let n = l.min(bb.saturating_sub(jj)).min(a.chroma.len().saturating_sub(jj)).max(1);
                        (0..n).map(|q| dot(&a.chroma[ba + q], &a.chroma[(jj + q).min(a.chroma.len() - 1)])).sum::<f32>() / n as f32
                    };
                    j = (j.saturating_sub(2 * m)..=(j + 2 * m).min(bb.saturating_sub(1))).max_by(|x, y| fit(*x).partial_cmp(&fit(*y)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(j);
                    let t = a.chroma_t[j.min(a.chroma_t.len() - 1)];
                    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                        eprintln!("  repeat at beat {j} = {t:.1}s");
                    }
                    // the word starting nearest the repeat (within a bar)
                    // (a capital, or a held note before it, makes a word a likely start)
                    let looks = |i: usize| -> f32 {
                        let w = &ws[i];
                        let cap = w.text.trim_start().chars().next().is_some_and(|c| c.is_uppercase()) && clean(&w.text) != "i";
                        let held = if i > 0 { ((ws[i - 1].end - ws[i - 1].start) / beat).min(4.0) / 4.0 } else { 0.0 };
                        (if cap { 1.0 } else { 0.0 }) + 0.6 * held - 0.25 * (w.start - t).abs() / bar
                    };
                    if let Some(i) = (0..ws.len()).filter(|i| ws[*i].start > s + bar && (ws[*i].start - t).abs() < 2.0 * bar).max_by(|x, y| looks(*x).partial_cmp(&looks(*y)).unwrap_or(std::cmp::Ordering::Equal)) {
                        extra.push((ws[i].start, Part::Verse));
                    }
                    j += l;
                }
            }
        }
        cuts.extend(extra);
        cuts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        cuts.dedup_by(|b, a| (b.0 - a.0).abs() < 0.5);
    }

    // build the timeline: instrumental before, between and after the singing
    let mut secs: Vec<Section> = Vec::new();
    let sung_end = |t: f32| runs.iter().find(|r| r.0 <= t + 0.5 && r.1 >= t).map(|r| r.1);
    // the music after the singing starts with a bar (the last chord sung is
    // still the last line's), and never before the last word
    let after_singing = |stop: f32, end: f32| -> f32 {
        let last = ws.iter().map(|w| w.start).filter(|t| *t < end).fold(0.0, f32::max);
        let bar_line = a.beats.iter().skip(a.downbeat).step_by(a.meter.max(1)).copied().find(|b| *b >= stop - 0.5 * beat && *b > last + 0.3);
        bar_line.filter(|b| *b < end - bar).unwrap_or(stop.max(last + 0.06))
    };
    let first_sung = cuts.first().map(|c| c.0).or(runs.first().map(|r| r.0)).unwrap_or(dur);
    let sung = !cuts.is_empty() || !runs.is_empty();
    if sung && first_sung > 2.0 * beat {
        secs.push(Section { start: 0.0, end: first_sung, part: Part::Intro });
    }
    for (k, (s, part)) in cuts.iter().enumerate() {
        let next = cuts.get(k + 1).map(|c| c.0);
        let mut end = next.unwrap_or(dur);
        // a long quiet stretch before the next stanza is its own instrumental part
        let sing_end = sung_end(*s).unwrap_or(end).min(end);
        let last_word = ws.iter().filter(|w| w.start >= *s && w.start < end).map(|w| w.end).fold(*s, f32::max);
        let stop = sing_end.max(last_word);
        let from = after_singing(stop, end);
        if end - stop > 4.0 * bar.max(1.0) {
            secs.push(Section { start: *s, end: from, part: *part });
            let kind = if next.is_none() { Part::Outro } else if end - stop > 6.0 * bar { Part::Solo } else { Part::Instrumental };
            secs.push(Section { start: from, end, part: kind });
            continue;
        }
        if next.is_none() && dur - stop > 2.0 * bar.max(1.0) {
            end = from;
            secs.push(Section { start: *s, end, part: *part });
            secs.push(Section { start: end, end: dur, part: Part::Outro });
            continue;
        }
        secs.push(Section { start: *s, end, part: *part });
    }
    if secs.is_empty() {
        secs.push(Section { start: 0.0, end: dur, part: if a.words.is_empty() { Part::Instrumental } else { Part::Verse } });
    }
    // snap to beats, keep it contiguous from 0 to the end
    // (never past a word that starts the part: then the beat before it)
    for s in secs.iter_mut() {
        let orig = s.start;
        let mut st = snap(orig, &a.beats);
        if st > orig && ws.iter().any(|w| w.start >= orig - 0.05 && w.start < st) {
            st = a.beats.iter().copied().filter(|b| *b <= orig).last().unwrap_or(orig);
        }
        // nor before a word that belongs to the part before
        if st < orig && ws.iter().any(|w| w.start >= st - 0.05 && w.start < orig - 0.05) {
            st = orig - 0.05;
        }
        // words given but never heard may be placed past the end of the recording
        s.start = st.min(dur);
        s.end = snap(s.end, &a.beats);
    }
    secs[0].start = 0.0;
    let n = secs.len();
    secs[n - 1].end = dur;
    for i in 1..secs.len() {
        secs[i - 1].end = secs[i].start;
    }
    secs.retain(|s| s.end - s.start > 0.3);
    // what a dropped part held goes to the one before it (the first: to the one after)
    for i in 1..secs.len() {
        secs[i - 1].end = secs[i].start;
    }
    if let Some(first) = secs.first_mut() {
        first.start = 0.0;
    }
    if let Some(last) = secs.last_mut() {
        last.end = dur;
    }
    (merge_touching(secs), found)
}

/// Parts that join up into one: a chorus right after a chorus is one longer
/// chorus (the same for the pre-chorus and the parts without singing).
fn joins_up(p: Part) -> bool {
    matches!(p, Part::Chorus | Part::PreChorus | Part::Intro | Part::Outro | Part::Solo | Part::Instrumental)
}

fn merge_touching(secs: Vec<Section>) -> Vec<Section> {
    let mut merged: Vec<Section> = Vec::new();
    for s in secs {
        match merged.last_mut() {
            Some(l) if l.part == s.part && (l.end - s.start).abs() < 0.05 && joins_up(s.part) => l.end = s.end,
            _ => merged.push(s),
        }
    }
    merged
}

/// Mark `start..end` as `part`: sections inside it are replaced, the ones
/// it cuts are shortened.
pub fn set_part(secs: &mut Vec<Section>, start: f32, end: f32, part: Part) {
    let (start, end) = (start.min(end), start.max(end));
    if end - start < 0.2 {
        return;
    }
    let mut out = Vec::new();
    for s in secs.iter() {
        if s.end <= start || s.start >= end {
            out.push(s.clone());
            continue;
        }
        if s.start < start {
            out.push(Section { start: s.start, end: start, part: s.part });
        }
        if s.end > end {
            out.push(Section { start: end, end: s.end, part: s.part });
        }
    }
    out.push(Section { start, end, part });
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    // neighbours of the same part that touch become one (not verses)
    *secs = merge_touching(out);
}

/// Takes a part away: the part right before it (when they touch) grows over
/// its place, else the one right after it; with gaps on both sides it just goes.
pub fn remove_part(secs: &mut Vec<Section>, i: usize) {
    // the only part stays: words and chords outside every part are not written
    if i >= secs.len() || secs.len() == 1 {
        return;
    }
    let gone = secs.remove(i);
    if i > 0 && (gone.start - secs[i - 1].end).abs() < 0.05 {
        secs[i - 1].end = gone.end;
    } else if i < secs.len() && (secs[i].start - gone.end).abs() < 0.05 {
        secs[i].start = gone.start;
    }
}

/// What is held when a part is dragged in the Studio's timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartGrab {
    Start(usize),
    End(usize),
    Move(usize),
}

/// The shortest a part can be made by dragging (seconds).
pub const MIN_PART: f32 = 1.0;

/// The parts after dragging `grab` by `dt` seconds (from `orig`, the parts as
/// they were when the drag began). A part that touches the one dragged
/// follows it: it grows or shrinks so there is no gap and no overlap, but
/// never below `MIN_PART`. The song's two ends stay covered: moving the first part
/// right, or the last one left, only moves its inner edge. `snap` puts the edges that move on a beat.
pub fn drag_part(orig: &[Section], grab: PartGrab, dt: f32, dur: f32, snap: impl Fn(f32) -> f32) -> Vec<Section> {
    let mut s = orig.to_vec();
    let n = s.len();
    let grab = match grab {
        PartGrab::Move(0) | PartGrab::Start(0) if n == 1 => return s,
        PartGrab::Move(0) if dt > 0.0 => PartGrab::End(0),
        PartGrab::Move(i) if i + 1 == n && dt < 0.0 => PartGrab::Start(i),
        g => g,
    };
    let touch = |a: usize, b: usize| (orig[b].start - orig[a].end).abs() < 0.05;
    // how far left / right the edges may go
    let left_limit = |i: usize| -> f32 {
        if i == 0 {
            0.0
        } else if touch(i - 1, i) {
            orig[i - 1].start + MIN_PART
        } else {
            orig[i - 1].end
        }
    };
    let right_limit = |i: usize| -> f32 {
        if i + 1 >= n {
            dur
        } else if touch(i, i + 1) {
            orig[i + 1].end - MIN_PART
        } else {
            orig[i + 1].start
        }
    };
    let follow = |s: &mut Vec<Section>, i: usize| {
        if i > 0 && touch(i - 1, i) {
            s[i - 1].end = s[i].start;
        }
        if i + 1 < n && touch(i, i + 1) {
            s[i + 1].start = s[i].end;
        }
    };
    match grab {
        PartGrab::Start(i) if i < n => {
            let lo = left_limit(i);
            let hi = if i == 0 { orig[0].start } else { orig[i].end - MIN_PART }.max(lo);
            s[i].start = snap(orig[i].start + dt).clamp(lo, hi);
            follow(&mut s, i);
        }
        PartGrab::End(i) if i < n => {
            let hi = right_limit(i);
            let lo = if i + 1 == n { orig[i].end } else { orig[i].start + MIN_PART }.min(hi);
            s[i].end = snap(orig[i].end + dt).clamp(lo, hi);
            follow(&mut s, i);
        }
        PartGrab::Move(i) if i < n => {
            let len = orig[i].end - orig[i].start;
            // the snap may point the other way: the song's ends stay covered all the same
            let lo = if i + 1 == n { orig[i].start } else { left_limit(i) };
            let hi = if i == 0 { orig[0].start } else { right_limit(i) - len }.max(lo);
            let start = snap(orig[i].start + dt).clamp(lo, hi);
            s[i].start = start;
            s[i].end = start + len;
            follow(&mut s, i);
        }
        _ => {}
    }
    // no room between two very short parts: nothing moves
    let short = s.iter().zip(orig).any(|(new, old)| new.end - new.start < (old.end - old.start).min(MIN_PART) - 0.001);
    let past_the_end = s.last().zip(orig.last()).is_some_and(|(new, old)| new.end > dur.max(old.end) + 0.001);
    if short || past_the_end || s.windows(2).any(|w| w[0].end > w[1].start + 0.05) {
        return orig.to_vec();
    }
    s
}

// ------------------------------------------------------------ the chart

/// Section titles in order: "Verso 1", "Refrão", "Verso 2"…
pub fn section_titles(secs: &[Section], name: impl Fn(Part) -> String) -> Vec<String> {
    let multi = |p: Part| secs.iter().filter(|s| s.part == p).count() > 1;
    let mut count = std::collections::HashMap::new();
    secs.iter()
        .map(|s| {
            let n = count.entry(s.part).or_insert(0);
            *n += 1;
            if s.part.numbered() && multi(s.part) {
                format!("{} {}", name(s.part), n)
            } else {
                name(s.part)
            }
        })
        .collect()
}

/// The section a word belongs to: where it starts, give or take a moment
/// (section edges sit on beats, words start a little before or after them).
pub fn section_of(secs: &[Section], t: f32) -> Option<usize> {
    let t = t + 0.25;
    secs.iter().position(|s| t >= s.start && t < s.end).or_else(|| if secs.last().is_some_and(|s| t >= s.end) { Some(secs.len() - 1) } else { None })
}

