//! Chord diagrams: which notes a chord has, and a fingering for guitar, ukulele and piano.
//!
//! Guitar uses known open shapes first, then the movable "E-shape" (root on the 6th string)
//! or "A-shape" (root on the 5th string), whichever sits lower on the neck.
//! Ukulele fingerings are searched: the lowest 4-fret position that plays every chord tone.

use crate::song::{self, Chord};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Major,
    Minor,
    Seven,
    Minor7,
    Major7,
    Sus4,
    Sus2,
    Add9,
    Six,
    Minor6,
    Nine,
    Seven7Sus4,
    Dim,
    Dim7,
    Aug,
    HalfDim,
    MinorMajor7,
    Power,
}

impl Quality {
    /// Semitones above the root.
    pub fn intervals(self) -> &'static [i32] {
        use Quality::*;
        match self {
            Major => &[0, 4, 7],
            Minor => &[0, 3, 7],
            Seven => &[0, 4, 7, 10],
            Minor7 => &[0, 3, 7, 10],
            Major7 => &[0, 4, 7, 11],
            Sus4 => &[0, 5, 7],
            Sus2 => &[0, 2, 7],
            Add9 => &[0, 4, 7, 2],
            Six => &[0, 4, 7, 9],
            Minor6 => &[0, 3, 7, 9],
            Nine => &[0, 4, 7, 10, 2],
            Seven7Sus4 => &[0, 5, 7, 10],
            Dim => &[0, 3, 6],
            Dim7 => &[0, 3, 6, 9],
            Aug => &[0, 4, 8],
            HalfDim => &[0, 3, 6, 10],
            MinorMajor7 => &[0, 3, 7, 11],
            Power => &[0, 7],
        }
    }

    /// Shape relative to the barre fret, strings 6→1 (-1 = not played).
    fn e_shape(self) -> [i32; 6] {
        use Quality::*;
        match self {
            Major => [0, 2, 2, 1, 0, 0],
            Minor => [0, 2, 2, 0, 0, 0],
            Seven => [0, 2, 0, 1, 0, 0],
            Minor7 => [0, 2, 0, 0, 0, 0],
            Major7 => [0, -1, 1, 1, 0, 0],
            Sus4 => [0, 2, 2, 2, 0, 0],
            Sus2 => [0, 2, 4, 4, 0, 0],
            Add9 => [0, 2, 4, 1, 0, 0],
            Six => [0, 2, 2, 1, 2, 0],
            Minor6 => [0, 2, 2, 0, 2, 0],
            Nine => [0, 2, 0, 1, 0, 2],
            Seven7Sus4 => [0, 2, 0, 2, 0, 0],
            Dim => [0, 1, 2, 0, -1, -1],
            Dim7 => [0, 1, 2, 0, 2, 0],
            Aug => [0, 3, 2, 1, 1, 0],
            HalfDim => [0, 1, 0, 0, -1, -1],
            MinorMajor7 => [0, 2, 1, 0, 0, 0],
            Power => [0, 2, 2, -1, -1, -1],
        }
    }

    fn a_shape(self) -> [i32; 6] {
        use Quality::*;
        match self {
            Major => [-1, 0, 2, 2, 2, 0],
            Minor => [-1, 0, 2, 2, 1, 0],
            Seven => [-1, 0, 2, 0, 2, 0],
            Minor7 => [-1, 0, 2, 0, 1, 0],
            Major7 => [-1, 0, 2, 1, 2, 0],
            Sus4 => [-1, 0, 2, 2, 3, 0],
            Sus2 => [-1, 0, 2, 2, 0, 0],
            Add9 => [-1, 0, 2, 4, 2, 0],
            Six => [-1, 0, 2, 2, 2, 2],
            Minor6 => [-1, 0, 2, 2, 1, 2],
            Nine => [-1, 0, 2, 4, 2, 3],
            Seven7Sus4 => [-1, 0, 2, 0, 3, 0],
            Dim => [-1, 0, 1, 2, 1, -1],
            Dim7 => [-1, 0, 1, 2, 1, 2],
            Aug => [-1, 0, 3, 2, 2, 1],
            HalfDim => [-1, 0, 1, 0, 1, -1],
            MinorMajor7 => [-1, 0, 2, 1, 1, 0],
            Power => [-1, 0, 2, 2, -1, -1],
        }
    }
}

/// Read the chord quality from its suffix. The bool is false when the suffix was not
/// recognised and a near quality is shown instead.
pub fn quality(suffix: &str) -> (Quality, bool) {
    use Quality::*;
    let s = suffix.replace(['(', ')'], "");
    let q = match s.as_str() {
        "" | "maj" | "M" => Major,
        "m" | "min" | "-" | "mi" => Minor,
        "7" | "dom7" => Seven,
        "m7" | "min7" | "-7" | "mi7" => Minor7,
        "maj7" | "M7" | "Δ" | "Δ7" | "^" | "^7" | "ma7" | "7M" => Major7,
        "sus4" | "sus" | "4" => Sus4,
        "sus2" | "2" => Sus2,
        "add9" | "add2" | "/9" => Add9,
        "6" | "maj6" => Six,
        "m6" | "min6" | "-6" => Minor6,
        "9" => Nine,
        "7sus4" | "7sus" | "74" | "7/4" => Seven7Sus4,
        "dim" | "°" | "o" => Dim,
        "dim7" | "°7" | "o7" => Dim7,
        "aug" | "+" | "+5" | "#5" | "5+" => Aug,
        "m7b5" | "ø" | "ø7" | "-7b5" | "min7b5" | "m75-" | "m7/5-" | "m7/b5" => HalfDim,
        "mmaj7" | "mM7" | "m^7" | "mΔ" | "mΔ7" | "-maj7" | "minmaj7" | "m7M" => MinorMajor7,
        "5" => Power,
        _ => {
            let minor = song::is_minor_suffix(&s);
            let q = if ["maj", "Maj", "ma7", "ma9", "ma1", "M7", "7M", "M9", "M1", "Δ", "^"].iter().any(|m| s.contains(m)) {
                if minor {
                    MinorMajor7
                } else {
                    Major7
                }
            } else if s.contains("add") && !s.contains(['6', '7']) {
                // the note added is left out, not turned into a seventh
                if minor {
                    Minor
                } else {
                    Major
                }
            } else if s.contains("sus") {
                if s.contains(['7', '9', '1']) {
                    Seven7Sus4
                } else {
                    Sus4
                }
            } else if s.starts_with('6') {
                Six
            } else if s.starts_with("m6") {
                Minor6
            } else if s.contains('7') || s.contains("9") || s.contains("11") || s.contains("13") {
                if minor {
                    Minor7
                } else {
                    Seven
                }
            } else if minor {
                Minor
            } else {
                Major
            };
            return (q, false);
        }
    };
    (q, true)
}

pub struct ChordInfo {
    pub name: String,
    pub root: i32,
    pub bass: Option<i32>,
    pub quality: Quality,
    pub exact: bool,
}

impl ChordInfo {
    pub fn from_name(name: &str) -> Option<ChordInfo> {
        let c: Chord = song::parse_chord(name)?;
        let (q, exact) = quality(&c.suffix);
        Some(ChordInfo { name: name.to_string(), root: c.root.rem_euclid(12), bass: c.bass.map(|b| b.0.rem_euclid(12)), quality: q, exact })
    }

    pub fn tones(&self) -> Vec<i32> {
        self.quality.intervals().iter().map(|i| (self.root + i).rem_euclid(12)).collect()
    }
}

/// Open-string pitch classes, low to high.
pub const GUITAR_TUNING: [i32; 6] = [4, 9, 2, 7, 11, 4];
pub const UKULELE_TUNING: [i32; 4] = [7, 0, 4, 9];
/// Cavaquinho (Brazilian/Portuguese standard D G B D, low to high).
pub const CAVAQUINHO_TUNING: [i32; 4] = [2, 7, 11, 2];
/// Mandolin / bandolim (G D A E, pairs of strings counted once).
pub const MANDOLIN_TUNING: [i32; 4] = [7, 2, 9, 4];

/// Well-known open voicings (root pitch class, quality, frets 6→1).
const OPEN: &[(i32, Quality, [i32; 6])] = &[
    (0, Quality::Major, [-1, 3, 2, 0, 1, 0]),
    (0, Quality::Seven, [-1, 3, 2, 3, 1, 0]),
    (0, Quality::Major7, [-1, 3, 2, 0, 0, 0]),
    (0, Quality::Add9, [-1, 3, 2, 0, 3, 0]),
    (2, Quality::Major, [-1, -1, 0, 2, 3, 2]),
    (2, Quality::Minor, [-1, -1, 0, 2, 3, 1]),
    (2, Quality::Seven, [-1, -1, 0, 2, 1, 2]),
    (2, Quality::Minor7, [-1, -1, 0, 2, 1, 1]),
    (2, Quality::Major7, [-1, -1, 0, 2, 2, 2]),
    (2, Quality::Sus4, [-1, -1, 0, 2, 3, 3]),
    (2, Quality::Sus2, [-1, -1, 0, 2, 3, 0]),
    (7, Quality::Major, [3, 2, 0, 0, 0, 3]),
    (7, Quality::Seven, [3, 2, 0, 0, 0, 1]),
    (7, Quality::Major7, [3, 2, 0, 0, 0, 2]),
    (5, Quality::Major7, [-1, -1, 3, 2, 1, 0]),
    (11, Quality::Seven, [-1, 2, 1, 2, 0, 2]),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Fingering {
    /// Absolute fret per string, low to high; -1 = not played, 0 = open.
    pub frets: Vec<i32>,
}

impl Fingering {
    pub fn lowest_fretted(&self) -> i32 {
        self.frets.iter().copied().filter(|f| *f > 0).min().unwrap_or(1)
    }
    pub fn highest(&self) -> i32 {
        self.frets.iter().copied().max().unwrap_or(0)
    }
}

pub fn guitar(c: &ChordInfo) -> Fingering {
    if let Some((_, _, f)) = OPEN.iter().find(|(r, q, _)| *r == c.root && *q == c.quality) {
        return Fingering { frets: f.to_vec() };
    }
    let e_base = (c.root - GUITAR_TUNING[0]).rem_euclid(12);
    let a_base = (c.root - GUITAR_TUNING[1]).rem_euclid(12);
    let (base, shape) = if e_base <= a_base { (e_base, c.quality.e_shape()) } else { (a_base, c.quality.a_shape()) };
    Fingering { frets: shape.iter().map(|o| if *o < 0 { -1 } else { base + o }).collect() }
}

/// Lowest position (4-fret window) where all four strings play chord tones, the root is
/// present and every tone is covered (the fifth may be left out of 5-note chords).
pub fn ukulele(c: &ChordInfo) -> Fingering {
    four_string(c, UKULELE_TUNING)
}

pub fn cavaquinho(c: &ChordInfo) -> Fingering {
    four_string(c, CAVAQUINHO_TUNING)
}

pub fn mandolin(c: &ChordInfo) -> Fingering {
    four_string(c, MANDOLIN_TUNING)
}

/// Same search for any 4-string instrument with the given tuning.
pub fn four_string(c: &ChordInfo, tuning: [i32; 4]) -> Fingering {
    let tones = c.tones();
    let fifth = (c.root + 7).rem_euclid(12);
    let mut best: Option<(i32, Vec<i32>)> = None;
    for base in 0..12 {
        let choices: Vec<i32> = if base == 0 { (0..=3).collect() } else { std::iter::once(0).chain(base..base + 4).collect() };
        for a in &choices {
            for b in &choices {
                for cc in &choices {
                    for d in &choices {
                        let fr = [*a, *b, *cc, *d];
                        let pcs: Vec<i32> = fr.iter().zip(tuning).map(|(f, t)| (t + f).rem_euclid(12)).collect();
                        if pcs.iter().any(|p| !tones.contains(p)) || !pcs.contains(&c.root) {
                            continue;
                        }
                        let missing = tones.iter().filter(|t| !pcs.contains(t)).count();
                        let ok = missing == 0 || (tones.len() > 4 && missing == 1 && !pcs.contains(&fifth));
                        if !ok {
                            continue;
                        }
                        let fretted: Vec<i32> = fr.iter().copied().filter(|f| *f > 0).collect();
                        let span = fretted.iter().max().unwrap_or(&0) - fretted.iter().min().unwrap_or(&0);
                        let score = fretted.iter().max().unwrap_or(&0) * 10 + span * 3 + fretted.len() as i32;
                        if best.as_ref().map(|b| score < b.0).unwrap_or(true) {
                            best = Some((score, fr.to_vec()));
                        }
                    }
                }
            }
        }
        if best.is_some() && base > 0 {
            break;
        }
    }
    Fingering { frets: best.map(|b| b.1).unwrap_or_else(|| vec![-1; 4]) }
}

/// Draw a fretboard diagram for `strings` strings inside `rect`.
pub fn draw_fretboard(p: &Painter, rect: Rect, f: &Fingering, fg: Color32, accent: Color32) {
    let n = f.frets.len();
    let frets_shown = 5;
    let top_fret = if f.highest() <= 4 { 1 } else { f.lowest_fretted() };
    let label_w = 18.0;
    let grid = Rect::from_min_max(pos2(rect.left() + label_w, rect.top() + 16.0), pos2(rect.right() - 6.0, rect.bottom() - 4.0));
    let sx = grid.width() / (n as f32 - 1.0);
    let sy = grid.height() / frets_shown as f32;
    for i in 0..n {
        let x = grid.left() + sx * i as f32;
        p.line_segment([pos2(x, grid.top()), pos2(x, grid.bottom())], Stroke::new(1.0_f32, fg));
    }
    for j in 0..=frets_shown {
        let y = grid.top() + sy * j as f32;
        let w = if j == 0 && top_fret == 1 { 4.0_f32 } else { 1.0_f32 };
        p.line_segment([pos2(grid.left(), y), pos2(grid.right(), y)], Stroke::new(w, fg));
    }
    if top_fret > 1 {
        p.text(pos2(rect.left() + 2.0, grid.top() + sy * 0.5), Align2::LEFT_CENTER, format!("{top_fret}"), FontId::proportional(12.0), fg);
    }
    for (i, fr) in f.frets.iter().enumerate() {
        let x = grid.left() + sx * i as f32;
        match *fr {
            -1 => {
                let c = pos2(x, grid.top() - 8.0);
                let d = 3.5;
                p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], Stroke::new(1.5_f32, fg));
                p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], Stroke::new(1.5_f32, fg));
            }
            0 => {
                p.circle_stroke(pos2(x, grid.top() - 8.0), 4.0, Stroke::new(1.5_f32, fg));
            }
            fr => {
                let row = fr - top_fret;
                if (0..frets_shown).contains(&row) {
                    p.circle_filled(pos2(x, grid.top() + sy * (row as f32 + 0.5)), (sx * 0.36).min(sy * 0.36), accent);
                }
            }
        }
    }
}

/// Draw two octaves of piano keys with the chord tones lit (and the bass note, if any).
pub fn draw_piano(p: &Painter, rect: Rect, c: &ChordInfo, fg: Color32, accent: Color32) {
    // ascending voicing starting at the root in the first octave
    let mut lit: Vec<i32> = Vec::new();
    let mut last = c.root;
    for (i, iv) in c.quality.intervals().iter().enumerate() {
        let mut n = c.root + iv;
        while i > 0 && n <= last {
            n += 12;
        }
        lit.push(n);
        last = n;
    }
    let bass = c.bass.map(|b| b - 12);
    let lowest = bass.unwrap_or(c.root).min(c.root);
    let start = (lowest.div_euclid(12)) * 12;
    let white = [0, 2, 4, 5, 7, 9, 11];
    let octaves = if lit.iter().any(|n| *n >= start + 24) { 3 } else { 2 };
    let n_white = 7 * octaves;
    let kw = rect.width() / n_white as f32;
    let is_lit = |n: i32| lit.contains(&n) || Some(n) == bass;
    for k in 0..n_white {
        let note = start + (k / 7) as i32 * 12 + white[k % 7];
        let r = Rect::from_min_size(pos2(rect.left() + kw * k as f32, rect.top()), vec2(kw, rect.height()));
        let fill = if is_lit(note) { accent } else { Color32::WHITE };
        p.rect_filled(r.shrink(0.5), CornerRadius::same(2), fill);
        p.rect_stroke(r.shrink(0.5), CornerRadius::same(2), Stroke::new(1.0_f32, fg), egui::StrokeKind::Inside);
    }
    for k in 0..n_white {
        let pc = white[k % 7];
        if pc == 4 || pc == 11 {
            continue;
        }
        let note = start + (k / 7) as i32 * 12 + pc + 1;
        let x = rect.left() + kw * (k as f32 + 1.0) - kw * 0.3;
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(kw * 0.6, rect.height() * 0.6));
        let fill = if is_lit(note) { accent } else { Color32::from_gray(20) };
        p.rect_filled(r, CornerRadius::same(2), fill);
    }
}

/// Note names of a chord, e.g. "G B D".
pub fn tone_names(c: &ChordInfo, flats: bool) -> String {
    let names = if flats { song::FLATS } else { song::SHARPS };
    let mut v: Vec<&str> = c.tones().iter().map(|t| names[*t as usize]).collect();
    if let Some(b) = c.bass {
        if !c.tones().contains(&b) {
            v.insert(0, names[b as usize]);
        }
    }
    v.join(" ")
}

pub fn chord_center(rect: Rect) -> Pos2 {
    rect.center()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sounding(f: &Fingering, tuning: &[i32]) -> Vec<i32> {
        f.frets.iter().zip(tuning).filter(|(f, _)| **f >= 0).map(|(f, t)| (t + f).rem_euclid(12)).collect()
    }

    #[test]
    fn brazilian_spellings() {
        use Quality::*;
        for (c, q) in [("C7M", Major7), ("F7M(9)", Major7), ("Am7M", MinorMajor7), ("A7(4)", Seven7Sus4), ("A7/4", Seven7Sus4), ("D4", Sus4), ("G6/9", Six), ("C/9", Add9), ("Bm7(5-)", HalfDim), ("Bm7(b5)", HalfDim), ("E7(9/13)", Seven), ("C5+", Aug)] {
            assert_eq!(ChordInfo::from_name(c).unwrap().quality, q, "{c}");
        }
    }

    #[test]
    fn every_guitar_shape_plays_only_chord_tones() {
        use Quality::*;
        for q in [Major, Minor, Seven, Minor7, Major7, Sus4, Sus2, Add9, Six, Minor6, Nine, Seven7Sus4, Dim, Dim7, Aug, HalfDim, MinorMajor7, Power] {
            for root in 0..12 {
                let c = ChordInfo { name: String::new(), root, bass: None, quality: q, exact: true };
                let f = guitar(&c);
                let s = sounding(&f, &GUITAR_TUNING);
                let tones = c.tones();
                assert!(s.iter().all(|p| tones.contains(p)), "{q:?} root {root}: {:?} -> {s:?}", f.frets);
                assert!(s.contains(&root), "{q:?} root {root} misses root");
            }
        }
    }

    #[test]
    fn every_shape_can_be_drawn_and_has_every_note() {
        use Quality::*;
        for quality in [Major, Minor, Seven, Minor7, Major7, Sus4, Sus2, Add9, Six, Minor6, Nine, Seven7Sus4, Dim, Dim7, Aug, HalfDim, MinorMajor7, Power] {
            for root in 0..12 {
                let c = ChordInfo { name: String::new(), root, bass: None, quality, exact: true };
                for (f, t) in [(guitar(&c), &GUITAR_TUNING[..]), (ukulele(&c), &UKULELE_TUNING), (cavaquinho(&c), &CAVAQUINHO_TUNING), (mandolin(&c), &MANDOLIN_TUNING)] {
                    let heard = sounding(&f, t);
                    let fifth = (root + 7) % 12;
                    let missing: Vec<i32> = c.tones().into_iter().filter(|n| !heard.contains(n) && !(c.tones().len() > 3 && *n == fifth)).collect();
                    assert!(missing.is_empty() && !heard.is_empty(), "{quality:?} on {root}: {:?} misses {missing:?}", f.frets);
                    let first = if f.highest() <= 4 { 1 } else { f.lowest_fretted() };
                    assert!(f.highest() < first + 5, "{quality:?} on {root}: {:?} goes off the diagram", f.frets);
                }
            }
        }
    }

    #[test]
    fn known_guitar_chords() {
        let g = |n: &str| guitar(&ChordInfo::from_name(n).unwrap()).frets;
        assert_eq!(g("C"), vec![-1, 3, 2, 0, 1, 0]);
        assert_eq!(g("Am"), vec![-1, 0, 2, 2, 1, 0]);
        assert_eq!(g("E"), vec![0, 2, 2, 1, 0, 0]);
        assert_eq!(g("F"), vec![1, 3, 3, 2, 1, 1]);
        assert_eq!(g("Bm"), vec![-1, 2, 4, 4, 3, 2]);
    }

    #[test]
    fn cavaquinho_and_mandolin_play_every_tone() {
        for name in ["C", "D", "G", "Am", "E7", "Bm", "F", "Dm7", "A", "Cmaj7"] {
            let c = ChordInfo::from_name(name).unwrap();
            for (f, t) in [(cavaquinho(&c), CAVAQUINHO_TUNING), (mandolin(&c), MANDOLIN_TUNING)] {
                let s = sounding(&f, &t);
                assert!(s.contains(&c.root), "{name} {:?}", f.frets);
                assert!(s.iter().all(|p| c.tones().contains(p)), "{name} {:?}", f.frets);
            }
        }
        // well-known cavaquinho G: open strings D G B D
        assert_eq!(cavaquinho(&ChordInfo::from_name("G").unwrap()).frets, vec![0, 0, 0, 0]);
    }

    #[test]
    fn ukulele_shapes() {
        let u = |n: &str| ukulele(&ChordInfo::from_name(n).unwrap()).frets;
        assert_eq!(u("C"), vec![0, 0, 0, 3]);
        assert_eq!(u("Am"), vec![2, 0, 0, 0]);
        assert_eq!(u("F"), vec![2, 0, 1, 0]);
        assert_eq!(u("G"), vec![0, 2, 3, 2]);
        for name in ["Bb", "E", "F#m", "C#7", "Ebmaj7", "G9", "Bdim"] {
            let c = ChordInfo::from_name(name).unwrap();
            let f = ukulele(&c);
            assert!(f.frets.iter().all(|x| *x >= 0), "{name}");
            assert!(sounding(&f, &UKULELE_TUNING).contains(&c.root), "{name}");
        }
    }

    #[test]
    fn suffixes() {
        assert_eq!(quality("m7").0, Quality::Minor7);
        assert_eq!(quality("maj7").0, Quality::Major7);
        assert_eq!(quality("sus").0, Quality::Sus4);
        assert_eq!(quality("m7b5").0, Quality::HalfDim);
        assert_eq!(quality("m11"), (Quality::Minor7, false));
        // the nearest one never has a note that clashes with the chord
        use Quality::*;
        for (s, q) in [("maj9", Major7), ("M9", Major7), ("ma9", Major7), ("maj13", Major7), ("Δ9", Major7), ("mmaj9", MinorMajor7), ("madd9", Minor), ("add11", Major), ("9sus4", Seven7Sus4), ("13", Seven), ("7#5", Seven), ("m9", Minor7)] {
            assert_eq!(quality(s), (q, false), "{s}");
        }
    }
}
