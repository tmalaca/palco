//! Song text model: parsing the OnSong / ChordPro text format, chords,
//! transposition, capo and chord display styles.

use crate::i18n::tr;
use serde::{Deserialize, Serialize};

pub const SHARPS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const FLATS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

/// A stored song: the text is the source of truth, everything else is derived.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Song {
    pub id: u64,
    pub text: String,
    #[serde(default)]
    pub favorite: bool,
    /// Sticky note shown on top of the chart.
    #[serde(default)]
    pub notes: String,
    /// Temporary transposition in semitones (not yet written into the text).
    #[serde(default)]
    pub transpose: i32,
    /// Freehand pen strokes drawn on the chart.
    #[serde(default)]
    pub drawings: Vec<PenStroke>,
    /// 0–5 stars (MobileSheets "Rating").
    #[serde(default)]
    pub rating: u8,
    /// PDFs, images and audio attached to the song (copied into the app's folder).
    #[serde(default)]
    pub files: Vec<Attachment>,
    /// Show the attached sheet music instead of the chord chart.
    #[serde(default)]
    pub sheet: bool,
    /// Named pages of the sheet music (MobileSheets "Bookmarks").
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    /// Pairs of spots that jump to each other, for repeats (MobileSheets "Link Points").
    #[serde(default)]
    pub links: Vec<LinkPoint>,
    /// Web addresses for the song: a YouTube video, a recording, a site (OpenSong "Links").
    #[serde(default)]
    pub urls: Vec<String>,
    /// This song's own text size (magnifier or pinch); none = the general size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f32>,
    /// Permanent code that stays the same on every device (for syncing).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uid: String,
}

/// A file attached to a song.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Attachment {
    /// Name shown to the person (the original file name).
    pub name: String,
    /// Where the copy lives.
    pub path: String,
    pub kind: crate::sheet::FileKind,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Bookmark {
    pub name: String,
    /// Page of the sheet music, from 0.
    pub page: usize,
}

/// Two spots on the sheet music; tapping one shows the other's page.
/// Positions are fractions of the page (0..1).
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct LinkPoint {
    pub a_page: usize,
    pub a: [f32; 2],
    pub b_page: usize,
    pub b: [f32; 2],
}

/// One pen stroke, in chart coordinates (points from the chart's top-left corner).
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct PenStroke {
    pub color: [u8; 4],
    pub width: f32,
    pub points: Vec<[f32; 2]>,
}

#[derive(Clone, Default, Debug)]
pub struct Meta {
    pub title: String,
    pub artist: String,
    pub key: Option<String>,
    pub tempo: Option<f32>,
    pub time: Option<(u32, u32)>,
    pub capo: Option<i32>,
    pub duration: Option<u32>,
    /// Labels from a "Keywords:" / "Tags:" line (SongbookPro tags, MobileSheets genres).
    pub tags: Vec<String>,
    pub extra: Vec<(String, String)>,
}

#[derive(Clone, Default, Debug)]
pub struct LineFmt {
    pub bold: bool,
    pub italic: bool,
    pub color: Option<String>,
    pub highlight: Option<String>,
    pub instruction: bool,
}

#[derive(Clone, Debug)]
pub struct Line {
    /// (chord, lyric that follows it)
    pub segs: Vec<(Option<String>, String)>,
    pub fmt: LineFmt,
}

#[derive(Clone, Debug)]
pub enum Block {
    Section(String),
    Line(Line),
    Comment(String),
    Blank,
}

#[derive(Clone, Default, Debug)]
pub struct Parsed {
    pub meta: Meta,
    pub blocks: Vec<Block>,
}

impl Parsed {
    pub fn sections(&self) -> Vec<String> {
        self.blocks
            .iter()
            .filter_map(|b| if let Block::Section(s) = b { Some(s.clone()) } else { None })
            .collect()
    }
}

const META_KEYS: &[&str] = &[
    "key", "tempo", "time", "capo", "duration", "artist", "author", "title", "copyright", "ccli",
    "flow", "book", "keywords", "topic", "number", "order", "album", "year", "subtitle", "at",
    "midi", "midi-index", "transpose", "pitch", "length", "tags", "etiquetas",
];

fn parse_time_sig(v: &str) -> Option<(u32, u32)> {
    let mut it = v.split('/');
    let a = it.next()?.trim().parse().ok()?;
    let b = it.next()?.trim().parse().ok()?;
    if a == 0 || b == 0 {
        return None;
    }
    Some((a, b))
}

/// "4:30" or "270" -> seconds
pub fn parse_duration(v: &str) -> Option<u32> {
    let v = v.trim();
    if let Some((m, s)) = v.split_once(':') {
        let m: u32 = m.trim().parse().ok()?;
        let s: u32 = s.trim().parse().ok()?;
        Some(m * 60 + s)
    } else {
        v.parse::<f32>().ok().map(|x| x.max(0.0) as u32)
    }
}

pub fn format_duration(s: u32) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

fn apply_meta(meta: &mut Meta, k: &str, v: &str) -> bool {
    let v = v.trim();
    match k {
        "key" => meta.key = if v.is_empty() { None } else { Some(v.to_string()) },
        "tempo" => meta.tempo = v.split_whitespace().next().and_then(|x| x.parse().ok()),
        "time" => meta.time = parse_time_sig(v),
        "capo" => meta.capo = v.parse().ok(),
        "duration" | "length" => meta.duration = parse_duration(v),
        "artist" | "author" | "subtitle" | "st" => {
            if meta.artist.is_empty() {
                meta.artist = v.to_string()
            }
        }
        "title" | "t" => meta.title = v.to_string(),
        "keywords" | "tags" | "etiquetas" => {
            for t in v.split([',', ';']).map(str::trim).filter(|t| !t.is_empty()) {
                if !meta.tags.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                    meta.tags.push(t.to_string());
                }
            }
        }
        "at" | "midi" | "midi-index" | "transpose" | "pitch" => {}
        other => meta.extra.push((capitalize(other), v.to_string())),
    }
    true
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn meta_line(line: &str) -> Option<(String, String)> {
    let (k, v) = line.split_once(':')?;
    let kl = k.trim().to_lowercase();
    if META_KEYS.contains(&kl.as_str()) && !line.contains('[') {
        Some((kl, v.to_string()))
    } else {
        None
    }
}

fn is_section_label(line: &str) -> bool {
    let t = line.trim();
    t.ends_with(':') && t.len() <= 40 && t.len() > 1 && !t.contains('[') && !t.starts_with('{')
}

/// A section heading written without a colon: "Refrão", "Verse 1",
/// "[Chorus]", "PONTE", "Primeira Parte" (or the text of `{c: Chorus}`).
/// `strict` (in the title/artist lines) only takes one word plus a number.
fn section_heading(t: &str, strict: bool) -> Option<String> {
    let t = t.trim();
    if t.starts_with('(') || t.contains('{') {
        return None;
    }
    if t.contains('[') {
        // only a whole bracketed name that is not a chord: "[Verse 1]"
        let inner = t.strip_prefix('[')?.strip_suffix(']')?;
        if inner.contains('[') || inner.contains(']') || parse_chord(inner.trim()).is_some() {
            return None;
        }
    }
    if is_chord_line(t) {
        return None;
    }
    let name = crate::pdftext::section_name(t)?;
    let words: Vec<&str> = name.split_whitespace().collect();
    if strict && !(words.len() == 1 || (words.len() == 2 && words[1].chars().all(|c| c.is_ascii_digit()))) {
        return None;
    }
    Some(name)
}

pub fn parse(text: &str) -> Parsed {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut meta = Meta::default();
    let mut blocks: Vec<Block> = Vec::new();
    let mut header_lines = 0usize; // title + artist slots
    let mut in_header = true;

    for raw in text.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim();

        // ChordPro directive
        if trimmed.starts_with('{') && trimmed.ends_with('}') {
            let inner = &trimmed[1..trimmed.len() - 1];
            let (k, v) = inner.split_once(':').unwrap_or((inner, ""));
            let k = k.trim().to_lowercase();
            match k.as_str() {
                "c" | "comment" | "ci" | "comment_italic" | "cb" | "comment_box" => match section_heading(v, false) {
                    // {c: Chorus} is how many ChordPro files mark a section
                    Some(name) => {
                        in_header = false;
                        blocks.push(Block::Section(name));
                        continue;
                    }
                    None => blocks.push(Block::Comment(v.trim().to_string())),
                },
                "soc" | "start_of_chorus" => {
                    blocks.push(Block::Section(if v.trim().is_empty() { "Chorus".into() } else { v.trim().into() }))
                }
                "sov" | "start_of_verse" => {
                    blocks.push(Block::Section(if v.trim().is_empty() { "Verse".into() } else { v.trim().into() }))
                }
                "sob" | "start_of_bridge" => {
                    blocks.push(Block::Section(if v.trim().is_empty() { "Bridge".into() } else { v.trim().into() }))
                }
                "eoc" | "end_of_chorus" | "eov" | "end_of_verse" | "eob" | "end_of_bridge" => {}
                _ => {
                    apply_meta(&mut meta, &k, v);
                }
            }
            in_header = in_header && !matches!(k.as_str(), "soc" | "sov" | "sob" | "start_of_chorus");
            continue;
        }

        if trimmed.is_empty() {
            if header_lines > 0 {
                in_header = false;
            }
            if !matches!(blocks.last(), Some(Block::Blank) | None) {
                blocks.push(Block::Blank);
            }
            continue;
        }

        if let Some((k, v)) = meta_line(trimmed) {
            apply_meta(&mut meta, &k, &v);
            continue;
        }

        if is_section_label(trimmed) {
            in_header = false;
            let name = trimmed.trim_end_matches(':').trim().to_string();
            blocks.push(Block::Section(name));
            continue;
        }
        // a heading without a colon ("Refrão", "[Verse 1]"); never the title line
        let title_line = in_header && header_lines == 0 && meta.title.is_empty();
        if !title_line {
            if let Some(name) = section_heading(trimmed, in_header && header_lines < 2) {
                in_header = false;
                blocks.push(Block::Section(name));
                continue;
            }
        }

        if in_header && header_lines < 2 && !trimmed.contains('[') {
            if header_lines == 0 && meta.title.is_empty() {
                meta.title = trimmed.to_string();
            } else if meta.artist.is_empty() {
                meta.artist = trimmed.to_string();
            }
            header_lines += 1;
            continue;
        }
        in_header = false;
        blocks.push(Block::Line(parse_line(line)));
    }
    while matches!(blocks.last(), Some(Block::Blank)) {
        blocks.pop();
    }
    while matches!(blocks.first(), Some(Block::Blank)) {
        blocks.remove(0);
    }
    if meta.title.is_empty() {
        meta.title = tr("Sem título").into();
    }
    Parsed { meta, blocks }
}

/// Line formatting prefixes: `*` bold, `/` italic, `!` bold+italic,
/// `&color:` text colour, `>color:` highlight; `(…)` instruction.
pub fn parse_line(line: &str) -> Line {
    let mut fmt = LineFmt::default();
    let mut s = line.trim_start();
    loop {
        if let Some(r) = s.strip_prefix('*') {
            fmt.bold = true;
            s = r;
        } else if let Some(r) = s.strip_prefix('!') {
            fmt.bold = true;
            fmt.italic = true;
            s = r;
        } else if s.starts_with('/') && !s.starts_with("//") {
            fmt.italic = true;
            s = &s[1..];
        } else if s.starts_with('&') || s.starts_with('>') {
            let is_hl = s.starts_with('>');
            if let Some((c, r)) = s[1..].split_once(':') {
                if !c.is_empty() && c.len() <= 12 && !c.contains(' ') && !c.contains('[') {
                    if is_hl {
                        fmt.highlight = Some(c.to_lowercase());
                    } else {
                        fmt.color = Some(c.to_lowercase());
                    }
                    s = r;
                    continue;
                }
            }
            break;
        } else {
            break;
        }
    }
    let t = s.trim();
    if t.starts_with('(') && t.ends_with(')') && !t.contains('[') {
        fmt.instruction = true;
    }
    let mut segs: Vec<(Option<String>, String)> = Vec::new();
    let mut cur_chord: Option<String> = None;
    let mut cur_text = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '[' {
            let mut chord = String::new();
            let mut closed = false;
            for c2 in chars.by_ref() {
                if c2 == ']' {
                    closed = true;
                    break;
                }
                chord.push(c2);
            }
            if !closed {
                cur_text.push('[');
                cur_text.push_str(&chord);
                continue;
            }
            if cur_chord.is_some() || !cur_text.is_empty() {
                segs.push((cur_chord.take(), std::mem::take(&mut cur_text)));
            }
            cur_chord = Some(chord.trim().to_string());
        } else {
            cur_text.push(c);
        }
    }
    if cur_chord.is_some() || !cur_text.is_empty() {
        segs.push((cur_chord, cur_text));
    }
    Line { segs, fmt }
}

// ---------------------------------------------------------------- chords

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acc {
    Natural,
    Sharp,
    Flat,
}

/// Note name at the start of `s`: (pitch class, bytes used, accidental)
pub fn parse_note(s: &str) -> Option<(i32, usize, Acc)> {
    let mut it = s.char_indices();
    let (_, c) = it.next()?;
    let base: i32 = match c.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let mut used = c.len_utf8();
    let mut acc = Acc::Natural;
    let mut pc = base;
    if let Some((_, n)) = it.next() {
        match n {
            '#' | '♯' => {
                pc += 1;
                used += n.len_utf8();
                acc = Acc::Sharp;
            }
            'b' | '♭' => {
                pc -= 1;
                used += n.len_utf8();
                acc = Acc::Flat;
            }
            _ => {}
        }
    }
    Some((pc.rem_euclid(12), used, acc))
}

#[derive(Clone, Debug)]
pub struct Chord {
    pub root: i32,
    pub acc: Acc,
    pub suffix: String,
    pub bass: Option<(i32, Acc)>,
}

pub fn parse_chord(raw: &str) -> Option<Chord> {
    let s = raw.trim();
    if s.is_empty() || s.contains(' ') {
        return None;
    }
    let (root, used, acc) = parse_note(s)?;
    let rest = &s[used..];
    let (suffix, bass) = match rest.rfind('/') {
        Some(i) => {
            let b = &rest[i + 1..];
            match parse_note(b) {
                Some((bp, bu, bacc)) if bu == b.len() => (rest[..i].to_string(), Some((bp, bacc))),
                _ => (rest.to_string(), None),
            }
        }
        None => (rest.to_string(), None),
    };
    if !s.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    // A chord suffix only uses chord-quality letters, digits and signs.
    if let Some(f) = suffix.chars().next() {
        if f.is_alphabetic() && !"mMadsu".contains(f) {
            return None;
        }
    }
    if !suffix.chars().all(|c| "mMajdinsugaoh+-#b°ø()0123456789^Δ".contains(c)) {
        return None;
    }
    Some(Chord { root, acc, suffix, bass })
}

pub fn is_minor_suffix(suffix: &str) -> bool {
    (suffix.starts_with('m') && !suffix.starts_with("maj")) || suffix.starts_with("min") || suffix.starts_with('-')
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ChordStyle {
    Alpha,
    Numeric,
    Roman,
    /// Dó Ré Mi Fá Sol Lá Si (fixed do, as written in Portugal and Brazil)
    Solfege,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Enharmonic {
    Auto,
    Flat,
    Sharp,
}

/// Major keys spelled with flats: F Bb Eb Ab Db ; minor: Dm Gm Cm Fm Bbm Ebm
pub fn key_uses_flats(root: i32, minor: bool) -> bool {
    let r = root.rem_euclid(12);
    if minor {
        [2, 7, 0, 5, 10, 3].contains(&r)
    } else {
        [5, 10, 3, 8, 1].contains(&r)
    }
}

pub struct ChordOpts {
    pub shift: i32,
    /// Spell with flats? None = keep the chord's own spelling.
    pub flats: Option<bool>,
    pub style: ChordStyle,
    /// Root of the original key (for numbers/roman numerals)
    pub key_root: Option<i32>,
    pub lowercase_minor: u8,
    pub decoration: usize,
}

pub const DECORATIONS: [(&str, &str); 5] = [("", ""), ("[", "]"), ("(", ")"), ("<", ">"), ("{", "}")];

fn note_name(pc: i32, flats: bool) -> &'static str {
    let i = pc.rem_euclid(12) as usize;
    if flats {
        FLATS[i]
    } else {
        SHARPS[i]
    }
}

/// "C#" -> "Dó#", "Bb" -> "Sib"
pub fn solfege(name: &str) -> String {
    let mut it = name.chars();
    let Some(l) = it.next() else { return String::new() };
    let s = match l {
        'C' => "Dó",
        'D' => "Ré",
        'E' => "Mi",
        'F' => "Fá",
        'G' => "Sol",
        'A' => "Lá",
        'B' => "Si",
        _ => return name.to_string(),
    };
    format!("{s}{}", it.as_str())
}

const NUMBERS: [&str; 12] = ["1", "b2", "2", "b3", "3", "4", "#4", "5", "b6", "6", "b7", "7"];
const ROMAN: [&str; 12] = ["I", "bII", "II", "bIII", "III", "IV", "#IV", "V", "bVI", "VI", "bVII", "VII"];

pub fn render_chord(raw: &str, o: &ChordOpts) -> String {
    let body = match parse_chord(raw) {
        None => raw.to_string(),
        Some(ch) => match (o.style, o.key_root) {
            (ChordStyle::Numeric, Some(k)) | (ChordStyle::Roman, Some(k)) => {
                let deg = (ch.root - k).rem_euclid(12) as usize;
                let minor = is_minor_suffix(&ch.suffix);
                let mut s = if o.style == ChordStyle::Numeric {
                    NUMBERS[deg].to_string() + &ch.suffix
                } else {
                    let r = ROMAN[deg];
                    if minor {
                        r.to_lowercase() + ch.suffix.trim_start_matches('m')
                    } else {
                        r.to_string() + &ch.suffix
                    }
                };
                if let Some((b, _)) = ch.bass {
                    let bd = (b - k).rem_euclid(12) as usize;
                    s.push('/');
                    s.push_str(NUMBERS[bd]);
                }
                s
            }
            _ => {
                let sol = o.style == ChordStyle::Solfege;
                let note_name = |pc: i32, flats: bool| if sol { solfege(note_name(pc, flats)) } else { note_name(pc, flats).to_string() };
                let same = o.shift.rem_euclid(12) == 0 && !sol;
                let flats_for = |acc: Acc| match o.flats {
                    Some(f) => f,
                    None => acc == Acc::Flat,
                };
                let mut s = if same && o.flats.is_none() {
                    raw.trim().to_string()
                } else {
                    let mut s = note_name(ch.root + o.shift, flats_for(ch.acc)) + &ch.suffix;
                    if let Some((b, bacc)) = ch.bass {
                        s.push('/');
                        s.push_str(&note_name(b + o.shift, flats_for(bacc)));
                    }
                    s
                };
                if o.lowercase_minor > 0 && is_minor_suffix(&ch.suffix) {
                    if o.lowercase_minor == 1 {
                        // note only: lowercase the root letter, drop the "m"
                        let root_len = note_name(ch.root + o.shift, flats_for(ch.acc)).len().min(s.len());
                        let (r, rest) = s.split_at(root_len);
                        let rest = rest.strip_prefix('m').unwrap_or(rest);
                        s = r.to_lowercase() + rest;
                    } else {
                        s = s.to_lowercase();
                    }
                }
                s
            }
        },
    };
    let (a, b) = DECORATIONS[o.decoration.min(4)];
    format!("{a}{body}{b}")
}

/// Key string transposed, e.g. ("G", 2) -> "A"
pub fn transpose_key(key: &str, shift: i32, pref: Enharmonic) -> String {
    match parse_chord(key) {
        Some(ch) => {
            let minor = is_minor_suffix(&ch.suffix);
            let target = ch.root + shift;
            let flats = match pref {
                Enharmonic::Flat => true,
                Enharmonic::Sharp => false,
                Enharmonic::Auto => {
                    if shift.rem_euclid(12) == 0 {
                        ch.acc == Acc::Flat
                    } else {
                        key_uses_flats(target, minor)
                    }
                }
            };
            note_name(target, flats).to_string() + &ch.suffix
        }
        None => key.to_string(),
    }
}

pub fn key_root(key: &str) -> Option<(i32, bool)> {
    parse_chord(key).map(|c| (c.root, is_minor_suffix(&c.suffix)))
}

/// Rewrite every chord of the text (and the Key: line) by `shift` semitones.
pub fn transpose_text(text: &str, shift: i32, pref: Enharmonic) -> String {
    let parsed = parse(text);
    let flats = parsed.meta.key.as_deref().and_then(key_root).map(|(r, m)| match pref {
        Enharmonic::Flat => true,
        Enharmonic::Sharp => false,
        Enharmonic::Auto => key_uses_flats(r + shift, m),
    });
    let opts = ChordOpts { shift, flats, style: ChordStyle::Alpha, key_root: None, lowercase_minor: 0, decoration: 0 };
    let mut out = String::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("key") && !line.contains('[') {
                out.push_str(&format!("{}: {}\n", k.trim(), transpose_key(v.trim(), shift, pref)));
                continue;
            }
        }
        if t.starts_with("{key:") || t.starts_with("{k:") {
            let v = t.trim_start_matches('{').trim_end_matches('}');
            let (_, v) = v.split_once(':').unwrap_or(("", ""));
            out.push_str(&format!("{{key: {}}}\n", transpose_key(v.trim(), shift, pref)));
            continue;
        }
        let mut res = String::new();
        let mut rest = line;
        while let Some(i) = rest.find('[') {
            res.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            if let Some(j) = after.find(']') {
                res.push('[');
                res.push_str(&render_chord(&after[..j], &opts));
                res.push(']');
                rest = &after[j + 1..];
            } else {
                res.push_str(&rest[i..]);
                rest = "";
            }
        }
        res.push_str(rest);
        out.push_str(&res);
        out.push('\n');
    }
    out
}

/// Is this line made only of chords (chords-over-lyrics format)?
pub fn is_chord_line(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    !words.is_empty()
        && words.iter().all(|w| {
            let w = w.trim_matches(|c| c == '|' || c == '(' || c == ')');
            w.is_empty() || w == "/" || w == "-" || w.eq_ignore_ascii_case("n.c.") || parse_chord(w).is_some()
        })
}

/// Convert "chords on the line above the lyrics" into inline [chords].
pub fn convert_chords_over_lyrics(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if is_chord_line(l) && !l.contains('[') {
            let next = lines.get(i + 1).copied().unwrap_or("");
            let lyric_next = !next.trim().is_empty() && !is_chord_line(next) && !is_section_label(next) && !next.contains('[');
            // chord positions in chars
            let mut chords: Vec<(usize, String)> = Vec::new();
            let chars: Vec<char> = l.chars().collect();
            let mut j = 0;
            while j < chars.len() {
                if chars[j].is_whitespace() {
                    j += 1;
                    continue;
                }
                let start = j;
                let mut w = String::new();
                while j < chars.len() && !chars[j].is_whitespace() {
                    w.push(chars[j]);
                    j += 1;
                }
                chords.push((start, w));
            }
            if lyric_next {
                let mut lyric: Vec<char> = next.chars().collect();
                let max_pos = chords.last().map(|c| c.0).unwrap_or(0);
                while lyric.len() < max_pos {
                    lyric.push(' ');
                }
                let mut res = String::new();
                let mut ci = 0;
                for (p, ch) in lyric.iter().enumerate() {
                    while ci < chords.len() && chords[ci].0 == p {
                        res.push_str(&format!("[{}]", chords[ci].1));
                        ci += 1;
                    }
                    res.push(*ch);
                }
                while ci < chords.len() {
                    res.push_str(&format!("[{}]", chords[ci].1));
                    ci += 1;
                }
                out.push(res.trim_end().to_string());
                i += 2;
            } else {
                out.push(chords.iter().map(|(_, c)| format!("[{c}] ")).collect::<String>().trim_end().to_string());
                i += 1;
            }
        } else {
            out.push(l.to_string());
            i += 1;
        }
    }
    out.join("\n")
}

/// Export as ChordPro.
pub fn to_chordpro(text: &str) -> String {
    let p = parse(text);
    let mut out = format!("{{title: {}}}\n", p.meta.title);
    if !p.meta.artist.is_empty() {
        out += &format!("{{artist: {}}}\n", p.meta.artist);
    }
    if let Some(k) = &p.meta.key {
        out += &format!("{{key: {k}}}\n");
    }
    if let Some(t) = p.meta.tempo {
        out += &format!("{{tempo: {t}}}\n");
    }
    if let Some((a, b)) = p.meta.time {
        out += &format!("{{time: {a}/{b}}}\n");
    }
    if let Some(c) = p.meta.capo {
        out += &format!("{{capo: {c}}}\n");
    }
    out.push('\n');
    for b in &p.blocks {
        match b {
            Block::Section(s) => out += &format!("{{comment: {s}}}\n"),
            Block::Comment(s) => out += &format!("{{comment: {s}}}\n"),
            Block::Blank => out.push('\n'),
            Block::Line(l) => {
                for (c, t) in &l.segs {
                    if let Some(c) = c {
                        out += &format!("[{c}]");
                    }
                    out += t;
                }
                out.push('\n');
            }
        }
    }
    out
}

/// Lyrics only.
/// The chart as chord sites show it (Cifra Club and the like): "Tom: X",
/// then each part as "[Name]" and the chords on their own line above the
/// words, each over its letter. The title and artist are left out (those
/// sites ask for them in their own boxes).
pub fn to_chords_over_lyrics(text: &str) -> String {
    let key = parse(text).meta.key;
    let mut out: Vec<String> = Vec::new();
    if let Some(k) = key.filter(|k| !k.trim().is_empty()) {
        out.push(format!("Tom: {}", k.trim()));
        out.push(String::new());
    }
    // the title block ends at the first empty line
    let body = match text.split_once("\n\n") {
        Some((_, b)) => b,
        None => "",
    };
    for l in body.lines() {
        let t = l.trim();
        if t.ends_with(':') && !t.contains('[') && t.len() <= 40 {
            out.push(format!("[{}]", t.trim_end_matches(':').trim()));
            continue;
        }
        if !t.contains('[') {
            out.push(l.trim_end().to_string());
            continue;
        }
        // words without the chords, and each chord at its letter
        let mut words = String::new();
        let mut at: Vec<(usize, String)> = Vec::new();
        let mut rest = l;
        while let Some(a) = rest.find('[') {
            let Some(b) = rest[a..].find(']') else { break };
            words += &rest[..a];
            at.push((words.chars().count(), rest[a + 1..a + b].to_string()));
            rest = &rest[a + b + 1..];
        }
        words += rest;
        let mut chords = String::new();
        for (i, c) in at {
            let n = chords.chars().count();
            // a chord too close to the last one moves right, one space after it
            let col = if n == 0 { i } else { i.max(n + 1) };
            chords += &" ".repeat(col - n);
            chords += &c;
        }
        out.push(chords.trim_end().to_string());
        if !words.trim().is_empty() {
            out.push(words.trim_end().to_string());
        }
    }
    let mut s = out.join("\n");
    while s.ends_with("\n\n") {
        s.pop();
    }
    s
}

pub fn to_plain_lyrics(text: &str) -> String {
    let p = parse(text);
    let mut out = format!("{}\n{}\n\n", p.meta.title, p.meta.artist);
    for b in &p.blocks {
        match b {
            Block::Section(s) => out += &format!("{s}:\n"),
            Block::Comment(s) => out += &format!("({s})\n"),
            Block::Blank => out.push('\n'),
            Block::Line(l) => {
                let t: String = l.segs.iter().map(|(_, t)| t.as_str()).collect();
                if !t.trim().is_empty() {
                    out += t.trim_end();
                    out.push('\n');
                }
            }
        }
    }
    out
}

/// Short names a section answers to in a `Flow:` line: its own name, "V1", "C", "B",
/// "PC", "I", "E", "T" (English OnSong style) and the Portuguese chips ("R", "P", "In", "F").
pub fn flow_aliases(name: &str) -> Vec<String> {
    let lower = name.trim().to_lowercase();
    let num: String = lower.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut v = vec![lower.clone(), lower.replace(' ', "")];
    let mut add = |bases: &[&str]| {
        for b in bases {
            v.push(format!("{b}{num}"));
        }
    };
    if lower.starts_with("verse") || lower.starts_with("verso") || lower.starts_with("couplet") || lower.starts_with("estrofa") {
        add(&["v"]);
    } else if lower.starts_with("pre") || lower.starts_with("pré") {
        add(&["pc", "pr", "pre"]);
    } else if lower.starts_with("chorus") || lower.starts_with("refr") || lower.starts_with("coro") || lower.starts_with("estribillo") {
        add(&["c", "r", "ch"]);
    } else if lower.starts_with("bridge") || lower.starts_with("pont") || lower.starts_with("puente") {
        add(&["b", "p", "br"]);
    } else if lower.starts_with("intro") {
        add(&["i", "in"]);
    } else if lower.starts_with("outro") || lower.starts_with("fin") || lower.starts_with("ending") {
        add(&["e", "o", "f"]);
    } else if lower.starts_with("tag") {
        add(&["t"]);
    } else if lower.starts_with("interl") {
        add(&["il"]);
    }
    v
}

/// The section order written in the song's `Flow:` line, if any.
pub fn flow_of(p: &Parsed) -> Option<String> {
    p.meta.extra.iter().find(|(k, _)| k.eq_ignore_ascii_case("flow")).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Rebuild the song in the order given by its `Flow:` line (sections can repeat;
/// sections not named are left out; lines before the first section stay first).
/// Returns None when there is no flow or nothing in it matches.
pub fn apply_flow(p: &Parsed) -> Option<Parsed> {
    let flow = flow_of(p)?;
    let mut pre: Vec<Block> = Vec::new();
    let mut secs: Vec<(String, Vec<Block>)> = Vec::new();
    for b in &p.blocks {
        match b {
            Block::Section(n) => secs.push((n.clone(), vec![b.clone()])),
            _ => match secs.last_mut() {
                Some(s) => s.1.push(b.clone()),
                None => pre.push(b.clone()),
            },
        }
    }
    let mut blocks = pre;
    let mut matched = 0;
    for tok in flow.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()) {
        let t = tok.to_lowercase();
        if let Some((_, body)) = secs.iter().find(|(n, _)| flow_aliases(n).contains(&t)) {
            matched += 1;
            if !matches!(blocks.last(), Some(Block::Blank) | None) {
                blocks.push(Block::Blank);
            }
            let mut body = body.clone();
            while matches!(body.last(), Some(Block::Blank)) {
                body.pop();
            }
            blocks.extend(body);
        }
    }
    if matched == 0 {
        return None;
    }
    Some(Parsed { meta: p.meta.clone(), blocks })
}

/// Every distinct chord in the song, in order of first appearance.
pub fn chords_in(p: &Parsed) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in &p.blocks {
        if let Block::Line(l) = b {
            for (c, _) in &l.segs {
                if let Some(c) = c {
                    let c = c.trim().to_string();
                    if parse_chord(&c).is_some() && !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transpose_basic() {
        let o = ChordOpts { shift: 2, flats: Some(false), style: ChordStyle::Alpha, key_root: None, lowercase_minor: 0, decoration: 0 };
        assert_eq!(render_chord("G", &o), "A");
        assert_eq!(render_chord("D/F#", &o), "E/G#");
        assert_eq!(render_chord("Em7", &o), "F#m7");
    }

    #[test]
    fn numbers() {
        let sol = ChordOpts { shift: 0, flats: None, style: ChordStyle::Solfege, key_root: Some(7), lowercase_minor: 0, decoration: 0 };
        assert_eq!(render_chord("G7", &sol), "Sol7");
        assert_eq!(render_chord("Bb/F", &sol), "Sib/Fá");
        assert_eq!(render_chord("C#m", &sol), "Dó#m");
        let sol2 = ChordOpts { shift: 2, flats: Some(false), ..sol };
        assert_eq!(render_chord("G", &sol2), "Lá");
        let o = ChordOpts { shift: 0, flats: None, style: ChordStyle::Numeric, key_root: Some(7), lowercase_minor: 0, decoration: 0 };
        assert_eq!(render_chord("C", &o), "4");
        assert_eq!(render_chord("Em", &o), "6m");
        assert_eq!(render_chord("D/F#", &o), "5/7");
    }

    #[test]
    fn header() {
        let p = parse("Amazing Grace\nJohn Newton\nKey: G\nTempo: 68\nTime: 3/4\n\nVerse 1:\nA[G]mazing grace");
        assert_eq!(p.meta.title, "Amazing Grace");
        assert_eq!(p.meta.artist, "John Newton");
        assert_eq!(p.meta.key.as_deref(), Some("G"));
        assert_eq!(p.meta.time, Some((3, 4)));
        assert_eq!(p.sections(), vec!["Verse 1".to_string()]);
    }

    #[test]
    fn convert() {
        let t = convert_chords_over_lyrics("G       C\nAmazing grace");
        // and back, as chord sites show it
        let site = to_chords_over_lyrics("Song\nArtist\nKey: G\n\nVerse 1:\n[G]Amazing [C]grace\nHow [D]sw[G]eet\n\nSolo:\n[G] [D]");
        assert_eq!(site, "Tom: G\n\n[Verse 1]\nG       C\nAmazing grace\n    D G\nHow sweet\n\n[Solo]\nG D");
        assert_eq!(t, "[G]Amazing [C]grace");
    }

    #[test]
    fn only_sharps_or_only_flats() {
        let flat = ChordOpts { shift: 0, flats: Some(true), style: ChordStyle::Alpha, key_root: None, lowercase_minor: 0, decoration: 0 };
        let sharp = ChordOpts { flats: Some(false), ..flat };
        let keep = ChordOpts { flats: None, ..flat };
        // major and minor, sevenths, bass notes
        assert_eq!(render_chord("D#", &flat), "Eb");
        assert_eq!(render_chord("D#m", &flat), "Ebm");
        assert_eq!(render_chord("C#m7", &flat), "Dbm7");
        assert_eq!(render_chord("F#/A#", &flat), "Gb/Bb");
        assert_eq!(render_chord("G", &flat), "G");
        assert_eq!(render_chord("Eb", &sharp), "D#");
        assert_eq!(render_chord("Bbm", &sharp), "A#m");
        assert_eq!(render_chord("Abmaj7/C", &sharp), "G#maj7/C");
        assert_eq!(render_chord("Gb/Bb", &sharp), "F#/A#");
        // notes without a black key of their own
        assert_eq!(render_chord("E#", &flat), "F");
        assert_eq!(render_chord("Cb", &sharp), "B");
        // as written
        assert_eq!(render_chord("D#m", &keep), "D#m");
        assert_eq!(render_chord("Ebm", &keep), "Ebm");
        // in Dó Ré Mi
        let sol = ChordOpts { style: ChordStyle::Solfege, ..flat };
        assert_eq!(render_chord("D#m", &sol), "Mibm");
        // the key too
        assert_eq!(transpose_key("D#m", 0, Enharmonic::Flat), "Ebm");
        assert_eq!(transpose_key("Eb", 0, Enharmonic::Sharp), "D#");
        assert_eq!(transpose_key("Eb", 0, Enharmonic::Auto), "Eb");
    }

    #[test]
    fn flat_keys() {
        assert_eq!(transpose_key("C", 5, Enharmonic::Auto), "F");
        assert_eq!(transpose_key("C", 10, Enharmonic::Auto), "Bb");
        assert_eq!(transpose_key("G", 2, Enharmonic::Auto), "A");
    }

    #[test]
    fn flow_order() {
        let p = parse("T\nA\nFlow: V1 C V2 C\n\nVerse 1:\n[G]one\n\nChorus:\n[C]la\n\nVerse 2:\n[D]two\n\nBridge:\n[E]skip");
        let f = apply_flow(&p).unwrap();
        assert_eq!(f.sections(), vec!["Verse 1", "Chorus", "Verse 2", "Chorus"]);
        assert_eq!(chords_in(&p), vec!["G", "C", "D", "E"]);
    }

    #[test]
    fn headings_without_a_colon_are_sections() {
        let p = parse("Canção\nAlguém\n\nRefrão\n[G]Linha um\n\n[Verse 2]\nLinha dois\n{c: Ponte}\nLinha três\n{c: Mais devagar aqui}\n(Refrão)\n[G] [C]");
        assert_eq!(p.meta.title, "Canção");
        assert_eq!(p.meta.artist, "Alguém");
        assert_eq!(p.sections(), vec!["Refrão", "Verse 2", "Ponte"]);
        assert!(p.blocks.iter().any(|b| matches!(b, Block::Comment(c) if c == "Mais devagar aqui")));
        // the title line is never taken as a section
        assert_eq!(parse("Intro\nletra").meta.title, "Intro");
        let q = parse("Título\n\nVerso 1\n[G]a\n\nrefrão 1\nb\n\nVerso 2\nc\n\nRefrão 2\nd\n\nPré-Refrão\ne");
        assert_eq!(q.sections(), vec!["Verso 1", "refrão 1", "Verso 2", "Refrão 2", "Pré-Refrão"]);
    }

    #[test]
    fn each_song_keeps_its_own_zoom() {
        let old: Song = serde_json::from_str(r#"{"id":1,"text":"T"}"#).unwrap();
        assert_eq!(old.zoom, None);
        let mut s = old.clone();
        s.zoom = Some(1.4);
        let back: Song = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.zoom, Some(1.4));
    }
}
