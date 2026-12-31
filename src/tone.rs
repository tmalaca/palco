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

// What counts besides the chords belonging to the key. The original's author set these by
// trying many values on a library of 351 songs that state their key.
const FIRST: f32 = 0.35;
const LAST: f32 = 0.1;
/// V going to I
const HOME: f32 = 0.3;
/// the tonic is never played
const ABSENT: f32 = 0.35;

/// The most likely key ("G", "F#m") of a chart; None when it has no chords.
pub fn find(blocks: &[Block]) -> Option<String> {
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
            score += HOME * home / n;
            if is_tonic(first) {
                score += FIRST;
            }
            if is_tonic(last) {
                score += LAST;
            }
            if !run.iter().any(|c| is_tonic(*c)) {
                score -= ABSENT;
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
    use crate::song::parse;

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
}
