//! Song text model: parsing the OnSong / ChordPro text format, chords,
//! transposition, capo and chord display styles.

pub use crate::chordpro::to_chordpro;
use crate::chordpro::{directive, part_label};
use crate::i18n::tr;
use crate::tab::{is_tab_line, only_chords, Tab};
use serde::{Deserialize, Serialize};

pub const SHARPS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const FLATS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

/// A stored song: the text is the source of truth, everything else is derived.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Song {
    /// Number on this device.
    pub id: u64,
    /// The same on every device (see `crate::sync`).
    #[serde(default)]
    pub uid: String,
    /// Fingerprint of the version last seen in the cloud.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced: Option<u64>,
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

impl Line {
    /// Chords with only playing marks between them ("Am F x2", "| C | G |"):
    /// the marks belong beside the chords, they are not words to sing.
    pub fn only_marks(&self) -> bool {
        let mut words = self.segs.iter().flat_map(|(_, t)| t.split_whitespace()).peekable();
        self.segs.iter().any(|(c, _)| c.is_some()) && words.peek().is_some() && words.all(is_play_mark)
    }
}

/// A repeat count, bar line or beat mark written among chords.
fn is_play_mark(w: &str) -> bool {
    crate::formats::only_counts(w) || w.chars().all(|c| matches!(c, '|' | ':' | '/' | '-' | '%'))
}

#[derive(Clone, Debug)]
pub enum Block {
    Section(String),
    Line(Line),
    /// Tablature: the lines of a staff, kept as they are.
    Tab(Tab),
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

pub(crate) const META_KEYS: &[&str] = &[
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

/// "120", "120 bpm", "120bpm" -> the number
fn first_number(v: &str) -> Option<f32> {
    let v = &v[v.find(|c: char| c.is_ascii_digit())?..];
    v[..v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len())].trim_end_matches('.').parse().ok()
}

/// `tags`: the ones already there, in small letters.
fn apply_meta(meta: &mut Meta, tags: &mut std::collections::HashSet<String>, k: &str, v: &str) -> bool {
    let v = v.trim();
    match k {
        "key" => meta.key = if v.is_empty() { None } else { Some(v.to_string()) },
        "tempo" => meta.tempo = first_number(v).filter(|t| *t > 0.0),
        "time" => meta.time = parse_time_sig(v),
        // "2", "3rd fret", "2ª casa"
        "capo" => meta.capo = v.split(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse().ok()),
        "duration" | "length" => meta.duration = parse_duration(v),
        "artist" | "author" | "subtitle" | "st" => {
            if meta.artist.is_empty() {
                meta.artist = v.to_string()
            }
        }
        "title" | "t" => meta.title = v.to_string(),
        "keywords" | "tags" | "etiquetas" => {
            for t in v.split([',', ';']).map(str::trim).filter(|t| !t.is_empty()) {
                if meta.tags.len() < 300 && tags.insert(t.to_lowercase()) {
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

pub(crate) fn meta_line(line: &str) -> Option<(String, String)> {
    let (k, v) = line.split_once(':')?;
    let kl = k.trim().to_lowercase();
    // OnSong also writes "Key: [G]"
    let v = if kl == "key" { v.trim().trim_matches(['[', ']']) } else { v };
    if META_KEYS.contains(&kl.as_str()) && !k.contains('[') && !v.contains('[') {
        Some((kl, v.to_string()))
    } else {
        None
    }
}

/// The song's text with another title: only the line that gives the title changes.
pub(crate) fn retitle(text: &str, title: &str, new: &str) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let named = |l: &&str| {
        let l = l.trim();
        crate::chordpro::braces(l).or_else(|| meta_line(l)).is_some_and(|(k, v)| matches!(k.as_str(), "title" | "t") && v.trim() == title)
    };
    // the last one wins, as in `parse`; without any, the title is a line of its own
    let i = lines.iter().rposition(named).or_else(|| lines.iter().position(|l| l.trim_start_matches('\u{feff}').trim() == title));
    let Some(i) = i else { return text.to_string() };
    let l = lines[i];
    // the name of the line comes before: "{title: Title}"
    let at = l.rfind(title).unwrap_or(0);
    let line = format!("{}{}", &l[..at], l[at..].replacen(title, new, 1));
    lines[i] = &line;
    lines.join("\n")
}

pub(crate) fn is_section_label(line: &str) -> bool {
    let t = line.trim();
    t.ends_with(':') && t.len() <= 40 && t.len() > 1 && !t.contains('[') && !t.starts_with('{')
}

/// A section heading written without a colon: "Refrão", "Verse 1",
/// "[Chorus]", "PONTE", "Primeira Parte" (or the text of `{c: Chorus}`).
/// `strict` (in the title/artist lines) only takes one word plus a number.
pub(crate) fn section_heading(t: &str, strict: bool) -> Option<String> {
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
    let mut tags = std::collections::HashSet::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut header_lines = 0usize; // title + artist slots
    let mut in_header = true;
    // {title: …}: the artist comes in braces too, and is not the first line of the song
    let title_in_braces = text.lines().any(crate::chordpro::names_title);
    // ChordPro: "#" lines are notes to whoever edits the file
    let chordpro = text.lines().any(|l| l.trim_start().starts_with('{'));
    // the artist when there is no {artist}
    let mut subtitle = String::new();
    // inside {start_of_tab}: Some(true) once the staff has begun
    let mut staff: Option<bool> = None;
    // whether that part has its {end_of_tab}: without it, it goes as far as the next part
    let mut closed = true;

    let mut lines = text.lines().peekable();
    // chords read from the line right above a staff
    let mut above: Vec<(usize, String)> = Vec::new();
    // that line as written: with no staff right under it, it is a line of the song
    let mut row = "";
    let alone = |blocks: &mut Vec<Block>, above: &mut Vec<_>, row: &str| {
        if !std::mem::take(above).is_empty() {
            blocks.push(Block::Line(parse_line(row)));
        }
    };
    while let Some(raw) = lines.next() {
        let line = raw.trim_end();
        let trimmed = line.trim();
        if chordpro && line.starts_with('#') {
            continue;
        }

        if is_tab_line(line) {
            staff = staff.map(|_| true);
            in_header = false;
            match blocks.last_mut() {
                Some(Block::Tab(t)) if above.is_empty() && !t.ends_before(line) => t.lines.push(line.to_string()),
                _ => blocks.push(Block::Tab(Tab { chords: std::mem::take(&mut above), lines: vec![line.to_string()] })),
            }
            continue;
        }
        if lines.peek().is_some_and(|n| is_tab_line(n) || ["{sot", "{start_of_tab"].iter().any(|d| n.trim_start().starts_with(d))) {
            // ("[Solo]" over a staff is its heading)
            if let Some(c) = only_chords(line).filter(|_| section_heading(trimmed, false).is_none()) {
                alone(&mut blocks, &mut above, row);
                (above, row) = (c, line);
                continue;
            }
        }

        if staff.is_some() && !closed && (is_section_label(trimmed) || section_heading(trimmed, false).is_some()) {
            staff = None;
            alone(&mut blocks, &mut above, row);
        }
        // a staff written in another way ("|--3--|", a drum part): as it is too
        if let Some(begun) = staff.filter(|_| !trimmed.is_empty() && !trimmed.starts_with('{')) {
            let more = lines.peek().is_some_and(|n| !n.trim().is_empty() && !n.trim().starts_with('{'));
            if let Some(c) = only_chords(line).filter(|_| more) {
                alone(&mut blocks, &mut above, row);
                (above, row) = (c, line);
                staff = Some(false);
                continue;
            }
            match blocks.last_mut() {
                Some(Block::Tab(t)) if begun && above.is_empty() => t.lines.push(line.to_string()),
                _ => blocks.push(Block::Tab(Tab { chords: std::mem::take(&mut above), lines: vec![line.to_string()] })),
            }
            staff = Some(true);
            continue;
        }

        // ChordPro directive
        if trimmed.starts_with('{') && trimmed.ends_with('}') {
            let (k, v) = directive(&trimmed[1..trimmed.len() - 1]);
            let part = match k.as_str() {
                // {c: Chorus} is how many ChordPro files mark a section
                "c" | "comment" | "ci" | "comment_italic" | "cb" | "comment_box" | "highlight" => {
                    let name = section_heading(v, false);
                    if name.is_none() {
                        blocks.push(Block::Comment(v.to_string()));
                        in_header &= meta.title.is_empty();
                    }
                    name
                }
                // {chorus}: the chorus is sung again here
                "soc" | "start_of_chorus" | "chorus" => Some(part_label(v, "Chorus")),
                "sov" | "start_of_verse" => Some(part_label(v, "Verse")),
                "sob" | "start_of_bridge" => Some(part_label(v, "Bridge")),
                "sot" | "start_of_tab" | "sog" | "start_of_grid" => {
                    staff = matches!(k.as_str(), "sot" | "start_of_tab").then_some(false);
                    let mut marks = lines.clone().filter_map(|l| Some(directive(l.trim().strip_prefix('{')?.strip_suffix('}')?).0));
                    // (not for a grid: a text full of them would be read once for each)
                    closed = staff.is_none() || marks.find(|k| ["sot", "start_of_tab", "eot", "end_of_tab"].contains(&k.as_str())).is_some_and(|k| k.starts_with('e'));
                    Some(part_label(v, "")).filter(|n| !n.is_empty())
                }
                "eot" | "end_of_tab" => {
                    staff = None;
                    alone(&mut blocks, &mut above, row);
                    None
                }
                "meta" => {
                    let (k, v) = directive(v);
                    apply_meta(&mut meta, &mut tags, &k, v);
                    None
                }
                "subtitle" | "st" => {
                    if subtitle.is_empty() {
                        subtitle = v.to_string();
                    }
                    None
                }
                "start_of_textblock" | "start_of_abc" | "start_of_ly" | "start_of_svg" | "start_of_highlight" => None,
                _ => match k.strip_prefix("start_of_") {
                    Some(own) => Some(part_label(v, &capitalize(&own.replace('_', " ")))),
                    None => {
                        if !k.starts_with("end_of_") && !["eoc", "eov", "eob", "eog"].contains(&k.as_str()) {
                            apply_meta(&mut meta, &mut tags, &k, v);
                        }
                        None
                    }
                },
            };
            if let Some(name) = part {
                in_header = false;
                if !closed && !matches!(k.as_str(), "sot" | "start_of_tab") {
                    staff = None;
                    alone(&mut blocks, &mut above, row);
                }
                blocks.push(Block::Section(name));
            }
            continue;
        }

        if trimmed.is_empty() {
            // after {title: …} too: the first lines are not the artist
            if header_lines > 0 || !meta.title.is_empty() {
                in_header = false;
            }
            if !matches!(blocks.last(), Some(Block::Blank) | None) {
                blocks.push(Block::Blank);
            }
            continue;
        }

        if let Some((k, v)) = meta_line(trimmed) {
            apply_meta(&mut meta, &mut tags, &k, &v);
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
            let name = if header_lines == 0 && meta.title.is_empty() {
                Some(&mut meta.title)
            } else if meta.artist.is_empty() && subtitle.is_empty() && !title_in_braces {
                Some(&mut meta.artist)
            } else {
                None
            };
            if let Some(name) = name {
                *name = trimmed.to_string();
                header_lines += 1;
                continue;
            }
        }
        in_header = false;
        blocks.push(Block::Line(parse_line(line)));
    }
    alone(&mut blocks, &mut above, row);
    while matches!(blocks.last(), Some(Block::Blank)) {
        blocks.pop();
    }
    while matches!(blocks.first(), Some(Block::Blank)) {
        blocks.remove(0);
    }
    if meta.artist.is_empty() {
        meta.artist = subtitle;
    } else if !subtitle.is_empty() && subtitle != meta.artist {
        meta.extra.push(("Subtitle".into(), subtitle));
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
    // Cifra Club writes "Bº" (the ordinal sign) and "E7(13–)" as well
    let suffix = plain_signs(&suffix).replace('º', "°").replace(['–', '−'], "-");
    // A chord suffix only uses chord-quality letters, digits and signs.
    if let Some(f) = suffix.chars().next() {
        if f.is_ascii_alphabetic() && !"mMadsu".contains(f) {
            return None;
        }
    }
    if !suffix.chars().all(|c| "mMajdinsugaoh+-#b°ø()0123456789^Δ/".contains(c)) || !is_quality(&suffix) {
        return None;
    }
    // "G6/9", "A7/4", "C7(9/#11)": a slash inside the suffix leads to another number
    if suffix.split('/').skip(1).any(|p| !p.starts_with(|c: char| c.is_ascii_digit() || "#b+-(".contains(c)) || !p.contains(|c: char| c.is_ascii_digit())) {
        return None;
    }
    Some(Chord { root, acc, suffix, bass })
}

/// Are the letters of a chord suffix whole chord words ("m", "maj", "sus"…)?
/// "Assim", "Duas" or "Cama" alone on a line are lyrics, not chords.
fn is_quality(suffix: &str) -> bool {
    const WORDS: [&str; 16] = ["maj", "Maj", "min", "Min", "dim", "aug", "aum", "sus", "add", "no", "mi", "Mi", "m", "M", "b", "h"];
    // short forms that only make sense before a number ("ma7", "dom7", "s4", "j7")
    const BEFORE_NUMBER: [&str; 6] = ["ma", "Ma", "dom", "a", "s", "j"];
    let mut s = suffix;
    while let Some(c) = s.chars().next() {
        if !c.is_ascii_alphabetic() {
            s = &s[c.len_utf8()..];
            continue;
        }
        let number = |w: &&&str| s.strip_prefix(**w).is_some_and(|r| r.starts_with(|d: char| d.is_ascii_digit() || d == '('));
        let Some(w) = BEFORE_NUMBER.iter().find(number).or_else(|| WORDS.iter().find(|w| s.starts_with(**w))) else { return false };
        s = &s[w.len()..];
    }
    true
}

pub fn is_minor_suffix(suffix: &str) -> bool {
    // "Cma7" is major and "Cmadd9" is minor
    let major = suffix.strip_prefix("ma").is_some_and(|r| !r.starts_with('d'));
    (suffix.starts_with('m') && !major) || suffix.starts_with('-')
}

/// The suffix of a minor chord without what says it is minor: "m7", "min7", "-7" -> "7".
fn without_minor(suffix: &str) -> &str {
    ["min", "mi", "m", "-"].iter().find_map(|m| suffix.strip_prefix(m)).unwrap_or(suffix)
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ChordStyle {
    Alpha,
    Numeric,
    Roman,
    /// Do Re Mi Fa Sol La Si (fixed do), spelled as the chosen language does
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

/// "C#" -> "Do#" ("Dó#" in Portuguese), "Bb" -> "Sib"
pub fn solfege(name: &str) -> String {
    let mut it = name.chars();
    let Some(l) = it.next() else { return String::new() };
    let s = match l {
        'C' => tr("Dó"),
        'D' => tr("Ré"),
        'E' => "Mi",
        'F' => tr("Fá"),
        'G' => "Sol",
        'A' => tr("Lá"),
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
                        r.to_lowercase() + without_minor(&ch.suffix)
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
                    plain_signs(raw.trim())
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
                        let as_written = parse_note(&s).filter(|_| same && o.flats.is_none()).map(|n| n.1);
                        let root_len = as_written.unwrap_or_else(|| note_name(ch.root + o.shift, flats_for(ch.acc)).len());
                        let (r, rest) = s.split_at(root_len);
                        s = r.to_lowercase() + without_minor(rest);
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

/// "F♯m" as the fonts of the app can draw it: they have no ♯.
fn plain_signs(chord: &str) -> String {
    chord.replace('♯', "#").replace('♭', "b")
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
        if let Some((k, v)) = t.strip_prefix('{').and_then(|t| t.strip_suffix('}')).map(directive) {
            let v = if k == "meta" { Some(directive(v)).filter(|(k, _)| k == "key").map(|(_, v)| v) } else { (k == "key").then_some(v) };
            if let Some(v) = v {
                out.push_str(&format!("{{key: {}}}\n", transpose_key(v, shift, pref)));
                continue;
            }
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

/// Lyrics only.
pub fn to_plain_lyrics(text: &str) -> String {
    let p = parse(text);
    let mut out = format!("{}\n{}\n\n", p.meta.title, p.meta.artist);
    for b in &p.blocks {
        match b {
            Block::Section(s) => out += &format!("{s}:\n"),
            Block::Comment(s) => out += &format!("({s})\n"),
            Block::Blank => out.push('\n'),
            Block::Tab(_) => {}
            // "x4" beside chords is about the chords
            Block::Line(l) if l.only_marks() => {}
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

/// Every distinct chord in the song, in order of first appearance.
pub fn chords_in(p: &Parsed) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in &p.blocks {
        let found: Vec<&String> = match b {
            Block::Line(l) => l.segs.iter().filter_map(|(c, _)| c.as_ref()).collect(),
            Block::Tab(t) => t.chords.iter().map(|(_, c)| c).collect(),
            _ => continue,
        };
        for c in found {
            let c = c.trim().to_string();
            if parse_chord(&c).is_some() && !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_not_chords() {
        for w in ["Assim", "Duas", "Cama", "Ama", "Dama", "Fama", "Audion", "Cansada", "Adiado", "Gama", "Bossa", "G/", "C//"] {
            assert!(parse_chord(w).is_none(), "{w}");
        }
        for c in [
            "C", "Em", "F#m7", "Bbmaj7", "CM7", "Cma7", "Cmin7", "Cmi", "C7M", "C7M(9)", "A7(4)", "A7(13-)", "Bm7(b5)", "Bm7(5-)", "Dsus4", "Dsus", "D7sus4", "Gadd9", "G(add9)", "Cdim7",
            "C°", "Cø", "Caug", "C5+", "Cm(maj7)", "Cmmaj7", "C5(no3)", "D/F#", "Em7/B", "G6/9", "CΔ", "Eb7(#9)", "C7(9/13)", "Am7M", "A7/4", "D/9", "Em7/9", "A7(b9/13)", "C7(9/#11)", "G6/9/D", "Bº", "A#º7", "E7(13–)",
        ] {
            assert!(parse_chord(c).is_some(), "{c}");
        }
    }

    #[test]
    fn transpose_basic() {
        let o = ChordOpts { shift: 2, flats: Some(false), style: ChordStyle::Alpha, key_root: None, lowercase_minor: 0, decoration: 0 };
        assert_eq!(render_chord("G", &o), "A");
        assert_eq!(render_chord("D/F#", &o), "E/G#");
        assert_eq!(render_chord("Em7", &o), "F#m7");
        assert_eq!(render_chord("Cdom7", &o), "Ddom7");
        assert!(parse_chord("Adom").is_none());
    }

    #[test]
    fn numbers() {
        let sol = ChordOpts { shift: 0, flats: None, style: ChordStyle::Solfege, key_root: Some(7), lowercase_minor: 0, decoration: 0 };
        let scale = |language: usize| {
            crate::i18n::set_language(language);
            ["C", "D", "E", "F", "G", "A", "B"].map(|c| render_chord(c, &sol)).join(" ")
        };
        assert_eq!([0, 1, 2, 3].map(scale), ["Do Re Mi Fa Sol La Si", "Dó Ré Mi Fá Sol Lá Si", "Do Ré Mi Fa Sol La Si", "Do Re Mi Fa Sol La Si"]);
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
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
    fn flat_keys() {
        assert_eq!(transpose_key("C", 5, Enharmonic::Auto), "F");
        assert_eq!(transpose_key("C", 10, Enharmonic::Auto), "Bb");
        assert_eq!(transpose_key("G", 2, Enharmonic::Auto), "A");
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

    #[test]
    fn a_heading_over_a_staff_is_no_chord() {
        let p = parse("T\nA\n\n[Solo]\ne|--3--|\nB|--0--|\n\n[G] [Am]\ne|--3--|\n");
        assert!(p.blocks.iter().any(|b| matches!(b, Block::Section(n) if n == "Solo")));
        let over: Vec<usize> = p.blocks.iter().filter_map(|b| if let Block::Tab(t) = b { Some(t.chords.len()) } else { None }).collect();
        assert_eq!(over, [0, 2]);
    }
}
