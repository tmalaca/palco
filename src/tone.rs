//! The key of a song, worked out from its chords, for the many charts that do
//! not say it.

use crate::song::{is_minor_suffix, key_uses_flats, parse_chord, Acc, Block, FLATS, SHARPS};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Major,
    /// a major chord with a minor seventh: nearly always a dominant
    Seventh,
    /// a major chord with a major seventh: never a dominant
    MajorSeventh,
    Minor,
    Diminished,
    /// neither major nor minor (5, sus)
    Open,
}

fn kind(suffix: &str) -> Kind {
    let s = suffix.trim_start_matches('(');
    let low = s.to_lowercase();
    if low.contains("dim") || s.starts_with('°') || s.starts_with('º') || low.contains("m7b5") || low.contains("m7(b5") || low.contains("m7(5-") || s.starts_with('ø') {
        Kind::Diminished
    } else if is_minor_suffix(s) {
        Kind::Minor
    } else if low.contains("maj") || s.contains("7M") || s.starts_with("M7") || s.contains("7+") || s.starts_with('Δ') {
        Kind::MajorSeventh
    } else if low.starts_with("sus") || low == "5" || low == "4" || low == "2" {
        Kind::Open
    } else if s.starts_with('7') || s.starts_with("9") || s.starts_with("13") || s.starts_with("11") {
        Kind::Seventh
    } else {
        Kind::Major
    }
}

/// How well a chord `step` semitones above the tonic belongs to the key.
fn fit(step: i32, k: Kind, minor: bool) -> f32 {
    use Kind::*;
    const STRANGE: f32 = -0.8;
    if minor {
        match (step, k) {
            (0, Minor) => 1.5,
            (0, Open) => 1.0,
            (0, _) => -0.4,
            (2, Diminished) => 0.7,
            (2, Minor) => 0.1,
            (3, Major | MajorSeventh | Open) => 0.9,
            (3, Seventh) => 0.3,
            (5, Minor) => 1.0,
            (5, Open) => 0.7,
            (5, Major | Seventh) => 0.3,
            (7, Seventh) => 1.3,
            (7, Major) => 1.0,
            (7, Open) => 0.8,
            (7, Minor) => 0.6,
            (8, Major | MajorSeventh | Open) => 0.9,
            (8, Seventh) => 0.5,
            (10, Major | Seventh | Open) => 0.8,
            (0..=11, Diminished) => 0.0,
            (1, Major | MajorSeventh) => 0.1,
            (2, Seventh | Major) => 0.0,
            (0..=11, Seventh) => -0.4,
            _ => STRANGE,
        }
    } else {
        match (step, k) {
            (0, Major | MajorSeventh | Open) => 1.5,
            (0, Seventh) => 1.1,
            (0, _) => -0.4,
            (2, Minor) => 0.9,
            (2, Open) => 0.6,
            (2, Seventh | Major) => 0.1,
            (4, Minor) => 0.8,
            (4, Seventh | Major) => 0.1,
            (5, Major | MajorSeventh | Open) => 1.0,
            (5, Seventh) => 0.5,
            (5, Minor) => 0.2,
            (7, Seventh) => 1.3,
            (7, Major | Open) => 1.0,
            (7, MajorSeventh) => -0.4,
            (7, Minor) => 0.0,
            (9, Minor) => 0.9,
            (9, Open) => 0.4,
            (9, Seventh) => 0.1,
            (10, Major | MajorSeventh | Open) => 0.3,
            (11, Diminished) => 0.6,
            (0..=11, Diminished) => 0.0,
            (0..=11, Seventh) => -0.4,
            _ => STRANGE,
        }
    }
}

/// What counts besides the chords belonging to the key, set by trying many
/// values on a library of 351 songs that state their key
/// (keys_in_a_real_library).
struct Weights {
    first: f32,
    last: f32,
    /// V going to I
    home: f32,
    /// the tonic is never played
    absent: f32,
    minor: f32,
}

const WEIGHTS: Weights = Weights { first: 0.35, last: 0.1, home: 0.3, absent: 0.35, minor: 0.0 };

/// The most likely key ("G", "F#m") of a chart; None when it has no chords.
pub fn find(blocks: &[Block]) -> Option<String> {
    find_with(blocks, &WEIGHTS)
}

fn find_with(blocks: &[Block], weights: &Weights) -> Option<String> {
    let mut run: Vec<(i32, Kind)> = Vec::new();
    let (mut flats, mut sharps) = (0, 0);
    let mut add = |raw: &str| {
        let Some(c) = parse_chord(raw.trim()) else { return };
        match c.acc {
            Acc::Flat => flats += 1,
            Acc::Sharp => sharps += 1,
            _ => {}
        }
        let one = (c.root.rem_euclid(12), kind(&c.suffix));
        // C C7M C6: the harmony has not moved
        if run.last().map(|l| l.0 == one.0 && (l.1 == Kind::Minor) == (one.1 == Kind::Minor)) != Some(true) {
            run.push(one);
        }
    };
    for b in blocks {
        match b {
            Block::Line(l) => l.segs.iter().filter_map(|(c, _)| c.as_deref()).for_each(&mut add),
            Block::Tab(t) => t.chords.iter().for_each(|(_, c)| add(c)),
            _ => {}
        }
    }
    let (first, last) = (*run.first()?, *run.last()?);
    let n = run.len() as f32;
    let mut best = (f32::MIN, 0, false);
    for minor in [false, true] {
        for tonic in 0..12 {
            let is_tonic = |c: (i32, Kind)| c.0 == tonic && (c.1 == Kind::Open || (c.1 == Kind::Minor) == minor) && c.1 != Kind::Diminished;
            let mut score = run.iter().map(|c| fit((c.0 - tonic).rem_euclid(12), c.1, minor)).sum::<f32>() / n;
            let home = run.windows(2).filter(|w| is_tonic(w[1]) && (w[0].0 - tonic).rem_euclid(12) == 7 && !matches!(w[0].1, Kind::Minor | Kind::Diminished)).count() as f32;
            score += weights.home * home / n;
            if is_tonic(first) {
                score += weights.first;
            }
            if is_tonic(last) {
                score += weights.last;
            }
            if !run.iter().any(|c| is_tonic(*c)) {
                score -= weights.absent;
            }
            if minor {
                score += weights.minor;
            }
            if score > best.0 {
                best = (score, tonic, minor);
            }
        }
    }
    let (_, tonic, minor) = best;
    let flat = match (flats, sharps) {
        (0, 0) => key_uses_flats(tonic, minor),
        _ if flats == sharps => key_uses_flats(tonic, minor),
        _ => flats > sharps,
    };
    let name = if flat { FLATS[tonic as usize] } else { SHARPS[tonic as usize] };
    Some(format!("{name}{}", if minor { "m" } else { "" }))
}

#[cfg(test)]
mod tests {
    use crate::song::{key_root, parse};

    fn key(chords: &str) -> String {
        let text: String = chords.split_whitespace().map(|c| format!("[{c}]la ")).collect();
        parse(&format!("Title\nArtist\n\n{text}")).meta.guess.unwrap_or_default()
    }

    #[test]
    fn the_key_comes_from_the_chords() {
        assert_eq!(key("G D Em C G D C G"), "G");
        assert_eq!(key("Am F C G Am F C G"), "Am");
        assert_eq!(key("C G Am F C G F C"), "C");
        assert_eq!(key("Am Dm E7 Am Dm Am E7 Am"), "Am");
        assert_eq!(key("Dm7 G7 C7M A7 Dm7 G7 C7M"), "C");
        assert_eq!(key("Bb F Gm Eb Bb F Eb Bb"), "Bb");
        assert_eq!(key("F#m D A E F#m D A E F#m"), "F#m");
        // a blues: every chord with its seventh
        assert_eq!(key("A7 D7 A7 E7 D7 A7"), "A");
        assert_eq!(key("E"), "E");
        assert_eq!(key(""), "");
    }

    #[test]
    fn what_the_chart_says_comes_first() {
        let m = parse("Title\nArtist\nKey: D\n\n[G]la [C]la [D]la [G]la").meta;
        assert_eq!((m.tone(), m.guess.as_deref()), (Some("D"), None));
        let m = parse("Title\nArtist\nKey: ???\n\n[G]la [C]la [D]la [G]la").meta;
        assert_eq!(m.tone(), Some("G"));
    }

    /// `PALCO_CHECK_LIBRARY=<a copy of library.json>`: how often the chords
    /// lead to the key that the chart states.
    #[test]
    #[ignore]
    fn keys_in_a_real_library() {
        let path = std::env::var("PALCO_CHECK_LIBRARY").expect("PALCO_CHECK_LIBRARY");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut all, mut stated, mut same, mut relative, mut none) = (0, 0, 0, 0, 0);
        for s in v["songs"].as_array().unwrap() {
            let p = parse(s["text"].as_str().unwrap());
            all += 1;
            let got = super::find(&p.blocks);
            let Some(k) = p.meta.key.as_deref().and_then(key_root) else {
                none += got.is_none() as i32;
                continue;
            };
            let Some(g) = got.as_deref().and_then(key_root) else { continue };
            stated += 1;
            if g == k {
                same += 1;
                continue;
            }
            let rel = k.1 != g.1 && (if k.1 { k.0 + 3 } else { k.0 + 9 }).rem_euclid(12) == g.0.rem_euclid(12);
            relative += rel as i32;
            let mut c: Vec<(usize, String)> = Vec::new();
            let mut seq: Vec<String> = Vec::new();
            for b in &p.blocks {
                if let crate::song::Block::Line(l) = b {
                    for (ch, _) in &l.segs {
                        if let Some(ch) = ch {
                            seq.push(ch.clone());
                            match c.iter_mut().find(|x| x.1 == *ch) {
                                Some(x) => x.0 += 1,
                                None => c.push((1, ch.clone())),
                            }
                        }
                    }
                }
            }
            c.sort_by(|a, b| b.0.cmp(&a.0));
            c.truncate(7);
            let c: Vec<String> = c.iter().map(|(n, c)| format!("{c}*{n}")).collect();
            println!("says {} got {} capo {:?} rel={rel} | {} | first {:?} last {:?}", p.meta.key.unwrap(), got.unwrap(), p.meta.capo, c.join(" "), seq.first().unwrap(), seq.last().unwrap());
        }
        // the best weights: right counts 1, the relative key a half
        let songs: Vec<_> = v["songs"].as_array().unwrap().iter().map(|s| parse(s["text"].as_str().unwrap())).filter_map(|p| Some((p.meta.key.as_deref().and_then(key_root)?, p.blocks))).collect();
        let mut tried: Vec<(f32, String)> = Vec::new();
        for first in [0.15, 0.25, 0.35, 0.5, 0.7] {
            for last in [0.0, 0.1, 0.2, 0.3] {
                for home in [0.3, 0.6, 1.0] {
                    for absent in [0.35, 0.7] {
                        for minor in [-0.1, 0.0, 0.1] {
                            let w = super::Weights { first, last, home, absent, minor };
                            let (mut right, mut half) = (0, 0);
                            for (k, b) in &songs {
                                let Some(g) = super::find_with(b, &w).as_deref().and_then(key_root) else { continue };
                                right += (g == *k) as i32;
                                half += (g.1 != k.1 && (if k.1 { k.0 + 3 } else { k.0 + 9 }).rem_euclid(12) == g.0.rem_euclid(12)) as i32;
                            }
                            tried.push((right as f32 + half as f32 * 0.5, format!("first {first} last {last} home {home} absent {absent} minor {minor}: {right} right, {half} relative")));
                        }
                    }
                }
            }
        }
        tried.sort_by(|a, b| b.0.total_cmp(&a.0));
        tried.iter().take(12).for_each(|t| println!("{}", t.1));
        println!("{all} songs, {stated} state a key: {same} same, {relative} relative; {none} without chords");
    }
}