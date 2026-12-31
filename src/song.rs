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
    /// The key the chart states.
    pub key: Option<String>,
    /// The key its chords point to, when it states none.
    pub guess: Option<String>,
    pub tempo: Option<f32>,
    pub time: Option<(u32, u32)>,
    pub capo: Option<i32>,
    pub duration: Option<u32>,
    /// Labels from a "Keywords:" / "Tags:" line (SongbookPro tags, MobileSheets genres).
    pub tags: Vec<String>,
    pub extra: Vec<(String, String)>,
}

impl Meta {
    /// The key to play in: the one the chart states, else the one found from
    /// its chords.
    pub fn tone(&self) -> Option<&str> {
        self.guess.as_deref().or(self.key.as_deref())
    }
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
    is_repeat_word(w) || w.chars().all(|c| matches!(c, '|' | ':' | '/' | '-' | '%'))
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

/// One staff of tablature. Its letters only line up in a fixed-width font.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Tab {
    /// Chords written above the staff: (column, chord).
    pub chords: Vec<(usize, String)>,
    pub lines: Vec<String>,
}

/// A line of tablature: the string's name, a bar, then dashes ("e|--3--|").
pub fn is_tab_line(l: &str) -> bool {
    let mut c = l.trim().chars();
    if !c.next().is_some_and(|n| "eBGDAEbgda".contains(n)) {
        return false;
    }
    let mut rest = c.as_str();
    rest = rest.strip_prefix(['#', 'b', '♯', '♭']).unwrap_or(rest);
    rest.starts_with('|') && rest.matches('-').count() >= 3
}

/// The chords of a line that has nothing else, each with its column (brackets
/// do not count, as in the "chords above" view).
fn only_chords(l: &str) -> Option<Vec<(usize, String)>> {
    let (mut out, mut col, mut rest) = (Vec::new(), 0, l);
    while let Some(a) = rest.find('[') {
        let b = a + rest[a..].find(']')?;
        if !rest[..a].trim().is_empty() {
            return None;
        }
        col += rest[..a].chars().count();
        let chord = &rest[a + 1..b];
        out.push((col, chord.to_string()));
        col += chord.chars().count();
        rest = &rest[b + 1..];
    }
    (!out.is_empty() && rest.trim().is_empty()).then_some(out)
}

impl Tab {
    /// Letters in the longest line.
    pub fn columns(&self) -> usize {
        let chords = self.chords.iter().map(|(c, n)| c + n.chars().count());
        self.lines.iter().map(|l| l.chars().count()).chain(chords).max().unwrap_or(0)
    }

    /// Where the music starts: after the string's name and its bar.
    fn names(&self) -> usize {
        self.lines.iter().filter_map(|l| l.chars().position(|c| c == '|')).max().map_or(0, |p| p + 1)
    }

    /// The staff cut into pieces at most `max` letters wide, all its strings
    /// together and at a bar line when there is one. Each piece starts with
    /// the names of the strings.
    pub fn pieces(&self, max: usize) -> Vec<Tab> {
        let total = self.columns();
        let names = self.names();
        if total <= max || max < names + 8 {
            return vec![self.clone()];
        }
        let lines: Vec<Vec<char>> = self.lines.iter().map(|l| l.chars().collect()).collect();
        let bar = |c: usize| lines.iter().all(|l| l.get(c).is_none_or(|x| *x == '|')) && lines.iter().any(|l| l.len() > c);
        // only bar lines and blanks from here on: nothing left to show (nor
        // when one string was written longer and only its dashes are left)
        let over = |c: usize| {
            let short = lines.iter().any(|l| l.len() <= c);
            let empty = |x: &char| *x == '|' || x.is_whitespace() || (short && *x == '-');
            lines.iter().all(|l| l.iter().skip(c).all(empty)) && self.chords.iter().all(|(at, _)| *at < c)
        };
        // the two digits of one fret stay together
        let inside = |c: usize| lines.iter().any(|l| c > 0 && l.len() > c && l[c].is_ascii_digit() && l[c - 1].is_ascii_digit());
        let mut out = Vec::new();
        let mut from = 0;
        while from < total && (from == 0 || !over(from)) {
            let head = if from == 0 { 0 } else { names };
            let room = max - head;
            let mut to = if total - from <= room {
                total
            } else {
                // (just after the last bar line that fits)
                let first = from + names.max(room / 3);
                (first..from + room).rev().find(|&c| bar(c)).map_or(from + room, |c| c + 1)
            };
            if to < total && inside(to) {
                to -= 1;
            }
            let cut = |l: &Vec<char>| -> String {
                let name = l.iter().take(head);
                name.chain(l.iter().take(to).skip(from)).collect()
            };
            let chords = self.chords.iter().filter(|(c, _)| (from..to).contains(c)).map(|(c, n)| (c - from + head, n.clone())).collect();
            out.push(Tab { chords, lines: lines.iter().map(cut).collect() });
            from = to;
        }
        out
    }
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

/// The song's text with one of its data ("Tempo: 120") replaced, added or, with an
/// empty value, taken out. It may be written in either way a song has: a plain
/// "Tempo: 120" line or the ChordPro {tempo: 120}.
pub fn with_meta(text: &str, name: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let lname = name.to_lowercase();
    let is_it = |l: &str| !l.contains('[') && l.split_once(':').is_some_and(|(k, _)| k.trim().to_lowercase() == lname);
    let inside = |l: &str| l.trim().strip_prefix('{').and_then(|l| l.strip_suffix('}')).map(str::to_string);
    let head = |l: &str| inside(l).is_some_and(|l| matches!(l.split(':').next().unwrap_or("").trim().to_lowercase().as_str(), "title" | "t" | "artist" | "subtitle" | "st" | "author" | "key" | "tempo" | "time" | "capo" | "duration" | "meta" | "keywords" | "tags"));
    let at = lines.iter().position(|l| is_it(l) || inside(l).is_some_and(|l| is_it(&l)));
    match at {
        Some(i) if value.is_empty() => {
            lines.remove(i);
        }
        Some(i) => lines[i] = if inside(&lines[i]).is_some() { format!("{{{lname}: {value}}}") } else { format!("{name}: {value}") },
        None if value.is_empty() => {}
        // a ChordPro song: with its other data, in the same writing
        None if lines.iter().take(12).any(|l| head(l)) => {
            let last = lines.iter().take(12).rposition(|l| head(l)).unwrap_or(0);
            lines.insert(last + 1, format!("{{{lname}: {value}}}"));
        }
        None => {
            // after the title, the artist and what is already there; never among the verses
            let at = lines.iter().take(12).position(|l| l.trim().is_empty() || l.contains('[')).unwrap_or(lines.len().min(12));
            lines.insert(at, format!("{name}: {value}"));
        }
    }
    lines.join("\n") + "\n"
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
    if META_KEYS.contains(&kl.as_str()) && !line.contains('[') {
        Some((kl, v.to_string()))
    } else {
        None
    }
}

/// What names a song in its text, however it is written: folded, without
/// chords, spaces or punctuation.
fn name_key(s: &str) -> String {
    let mut depth = 0;
    let bare: String = s
        .chars()
        .filter(|c| match c {
            '[' => {
                depth += 1;
                false
            }
            ']' => {
                depth = (depth - 1).max(0);
                false
            }
            _ => depth == 0,
        })
        .collect();
    crate::pdftext::fold(&bare).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// "Título: X" or "Artista: X" written as a line of the song: whether it is
/// the title, and the name.
fn name_label(line: &str) -> Option<(bool, &str)> {
    let (k, v) = line.split_once(':')?;
    let v = v.trim();
    if v.is_empty() || line.contains('[') {
        return None;
    }
    match crate::pdftext::fold(k.trim()).as_str() {
        "titulo" | "musica" | "nome" | "nome da musica" | "cancao" | "song" | "titre" | "cancion" => Some((true, v)),
        "artista" | "autor" | "autora" | "autores" | "banda" | "grupo" | "cantor" | "cantora" | "interprete" | "by" | "artiste" | "auteur" => Some((false, v)),
        _ => None,
    }
}

/// A line drawn across the page ("-------").
fn is_rule(t: &str) -> bool {
    t.len() >= 5 && t.chars().all(|c| "-=_*~".contains(c))
}

/// Whether a line above the lyrics only says again who the song is by, or its
/// title and who it is by. The title by itself doesn't count here.
fn repeats_name(line: &str, meta: &Meta) -> bool {
    let (l, t, a) = (name_key(line), name_key(&meta.title), name_key(&meta.artist));
    if l.is_empty() || a.is_empty() {
        return false;
    }
    (l == a && a.len() > 1) || (!t.is_empty() && (l == format!("{t}{a}") || l == format!("{a}{t}") || ["by", "por", "de"].iter().any(|w| l == format!("{t}{w}{a}"))))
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

    let mut lines = text.lines().peekable();
    // chords read from the line right above a staff
    let mut above: Vec<(usize, String)> = Vec::new();
    while let Some(raw) = lines.next() {
        let line = raw.trim_end();
        let trimmed = line.trim();

        if is_tab_line(line) {
            in_header = false;
            // the first string again: another staff begins
            let again = |t: &Tab| {
                let first = |l: &str| l.trim_start().chars().next();
                t.lines.len() >= if line.trim_start().starts_with('E') { 6 } else { 4 } && first(&t.lines[0]) == first(line)
            };
            match blocks.last_mut() {
                Some(Block::Tab(t)) if above.is_empty() && !again(t) => t.lines.push(line.to_string()),
                _ => blocks.push(Block::Tab(Tab { chords: std::mem::take(&mut above), lines: vec![line.to_string()] })),
            }
            continue;
        }
        if lines.peek().is_some_and(|n| is_tab_line(n)) {
            if let Some(c) = only_chords(line) {
                above = c;
                continue;
            }
        }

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
                "sot" | "start_of_tab" | "eot" | "end_of_tab" => {}
                _ => {
                    apply_meta(&mut meta, &k, v);
                }
            }
            in_header = in_header && !matches!(k.as_str(), "soc" | "sov" | "sob" | "start_of_chorus");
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
            apply_meta(&mut meta, &k, &v);
            continue;
        }

        // the name and the artist written as lines above the song are shown
        // in the bar, not on the page
        let above_song = !blocks.iter().any(|b| matches!(b, Block::Line(_) | Block::Tab(_)));
        if above_song {
            // the lines ruled around the name go with it (two together are a
            // staff without its strings named)
            if is_rule(trimmed) && !lines.peek().is_some_and(|n| is_rule(n.trim())) {
                continue;
            }
            if let Some((is_title, name)) = name_label(trimmed) {
                let slot = if is_title { &mut meta.title } else { &mut meta.artist };
                if slot.is_empty() {
                    *slot = name.to_string();
                    continue;
                }
                if name_key(slot) == name_key(name) {
                    continue;
                }
            }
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

        // (with both already named, a plain line is the first of the lyrics)
        if in_header && header_lines < 2 && !trimmed.contains('[') && (meta.title.is_empty() || meta.artist.is_empty()) {
            if header_lines == 0 && meta.title.is_empty() {
                meta.title = trimmed.to_string();
            } else if meta.artist.is_empty() {
                meta.artist = trimmed.to_string();
            }
            header_lines += 1;
            continue;
        }
        in_header = false;
        if above_song && !trimmed.contains('[') {
            // the title alone: only as a heading, not when it is a line of the lyrics
            let title = name_key(&meta.title);
            let heading = !title.is_empty() && name_key(trimmed) == title && lines.peek().is_some_and(|n| n.trim().is_empty()) && !lines.clone().any(|l| name_key(l) == title);
            if heading || repeats_name(trimmed, &meta) {
                continue;
            }
        }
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
    if meta.key.as_deref().and_then(key_root).is_none() {
        meta.guess = crate::tone::find(&blocks);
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
    let suffix = suffix.replace('º', "°").replace(['–', '−'], "-");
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
    // short forms that only make sense before a number ("ma7", "s4", "j7")
    const BEFORE_NUMBER: [&str; 5] = ["ma", "Ma", "a", "s", "j"];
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
    let flats = parsed.meta.tone().and_then(key_root).map(|(r, m)| match pref {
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

/// "(Em" -> "(" and "Em": round brackets and bar lines stuck to a chord go on
/// their own, or the chord would not be read (nor change key). "A7(4)" is whole.
fn marks_apart(start: usize, w: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut at = start;
    let mut mid = w;
    while mid.len() > 1 && mid.starts_with(['(', '|']) {
        out.push((at, mid[..1].to_string()));
        mid = &mid[1..];
        at += 1;
    }
    let mut end = mid.len();
    while end > 1 && (mid[..end].ends_with('|') || (mid[..end].ends_with(')') && mid[..end].matches(')').count() > mid[..end].matches('(').count())) {
        end -= 1;
    }
    if parse_chord(&mid[..end]).is_none() {
        return vec![(start, w.to_string())];
    }
    out.push((at, mid[..end].to_string()));
    at += mid[..end].chars().count();
    out.extend(mid[end..].chars().enumerate().map(|(i, c)| (at + i, c.to_string())));
    out
}


/// "Bm Em  (passagem)" or "C  G  2x": the chord line with its remarks blanked
/// (every chord keeps its column) and the remarks with theirs. None when the
/// line is not chords, or has no chord besides the remarks.
fn chords_and_notes(line: &str) -> Option<(String, Vec<(usize, String)>)> {
    if is_chord_line(line) {
        return Some((line.to_string(), Vec::new()));
    }
    let mut chars: Vec<char> = line.chars().collect();
    let mut notes = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let word_end = (i..chars.len()).find(|&j| chars[j].is_whitespace()).unwrap_or(chars.len());
        let mut end = word_end;
        let mut note = is_repeat_word(&chars[i..word_end].iter().collect::<String>());
        if chars[i] == '(' {
            if let Some(close) = (i..chars.len()).find(|&j| chars[j] == ')') {
                let inner: String = chars[i + 1..close].iter().collect();
                if !inner.trim().is_empty() && !is_chord_line(&inner) {
                    (note, end) = (true, close + 1);
                }
            }
        }
        if note {
            notes.push((i, chars[i..end].iter().collect()));
            chars[i..end].fill(' ');
        }
        i = end;
    }
    let bare: String = chars.into_iter().collect();
    let has_chord = bare.split_whitespace().any(|w| parse_chord(w.trim_matches(|c| c == '|' || c == '(' || c == ')')).is_some());
    (has_chord && is_chord_line(&bare)).then_some((bare, notes))
}

/// A line of chords, maybe with remarks like "(2x)" or "(passagem)".
pub fn is_noted_chord_line(line: &str) -> bool {
    chords_and_notes(line).is_some()
}

/// Convert "chords on the line above the lyrics" into inline [chords].
pub fn convert_chords_over_lyrics(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if let Some((bare, notes)) = chords_and_notes(l).filter(|_| !l.contains('[')) {
            let next = lines.get(i + 1).copied().unwrap_or("");
            let lyric_next = !next.trim().is_empty() && !is_noted_chord_line(next) && !is_section_label(next) && !next.contains('[') && !is_tab_line(next);
            // chord positions in chars
            let mut chords: Vec<(usize, String)> = Vec::new();
            let chars: Vec<char> = bare.chars().collect();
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
                chords.extend(marks_apart(start, &w));
            }
            // chords and remarks in the order written, for a line of its own
            let mut all: Vec<(usize, usize, String)> = chords.iter().map(|(at, c)| (*at, c.chars().count(), format!("[{c}]"))).collect();
            all.extend(notes.iter().map(|(at, n)| (*at, n.chars().count(), n.clone())));
            all.sort_by_key(|x| x.0);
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
                // a remark goes after the words, where it covers no chord
                let mut res = res.trim_end().to_string();
                for (_, n) in &notes {
                    res += &format!("  {n}");
                }
                out.push(res);
                i += 2;
            } else if is_tab_line(next) {
                // over tablature each chord keeps its column
                let (mut res, mut col) = (String::new(), 0);
                for (at, wide, c) in &all {
                    res += &" ".repeat(at.saturating_sub(col));
                    res += c;
                    col = at.max(&col) + wide;
                }
                out.push(res);
                i += 1;
            } else {
                out.push(all.iter().map(|(_, _, c)| format!("{c} ")).collect::<String>().trim_end().to_string());
                i += 1;
            }
        } else {
            out.push(l.to_string());
            i += 1;
        }
    }
    out.join("\n")
}

/// A repeat count after a chord run ("x4", "×2", "2x", "(3x)").
fn is_repeat_word(w: &str) -> bool {
    let w = w.strip_prefix('(').and_then(|w| w.strip_suffix(')')).unwrap_or(w);
    let x = ['x', 'X', '×'];
    w.strip_prefix(x).or(w.strip_suffix(x)).is_some_and(|n| !n.is_empty() && n.chars().all(|d| d.is_ascii_digit()))
}

/// A line of chords for the editor's "chords above" view: chords, plus bar
/// marks and a repeat count.
pub fn is_editor_chord_line(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.iter().any(|w| parse_chord(w.trim_matches(|c| c == '(' || c == ')')).is_some())
        && words.iter().all(|w| {
            let w = w.trim_matches(|c| c == '|' || c == '(' || c == ')');
            w.is_empty() || w == "/" || w == "-" || w.eq_ignore_ascii_case("n.c.") || is_repeat_word(w) || parse_chord(w).is_some()
        })
}

/// One line of the song and how the "chords above" view shows it (one line,
/// or a chord line and its words).
#[derive(Clone, Debug, PartialEq)]
pub struct AboveUnit {
    pub above: Vec<String>,
    pub inline: String,
}

/// Would the "chords above" view read this line as words under a chord line?
fn takes_chords(l: &str) -> bool {
    !l.trim().is_empty() && !is_editor_chord_line(l) && !is_section_label(l) && !l.contains('[') && !is_tab_line(l)
}

/// The song text with each line's [chords] moved to a line of their own
/// above the words, each over its letter (for editing like a usual chart).
/// The title block, parts and other lines stay as they are.
pub fn above_units(text: &str) -> Vec<AboveUnit> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        let one = |s: String| AboveUnit { above: vec![s], inline: l.to_string() };
        if !l.contains('[') || is_section_label(l) {
            out.push(one(l.to_string()));
            continue;
        }
        let mut words = String::new();
        let mut at: Vec<(usize, String)> = Vec::new();
        let mut rest = *l;
        while let Some(a) = rest.find('[') {
            let Some(b) = rest[a..].find(']') else { break };
            words += &rest[..a];
            at.push((words.chars().count(), rest[a + 1..a + b].to_string()));
            rest = &rest[a + b + 1..];
        }
        words += rest;
        if at.is_empty() {
            out.push(one(l.to_string()));
            continue;
        }
        if words.split_whitespace().all(is_repeat_word) {
            // "[Am] [F] x4": the chords and the count on one line; but right
            // over words without chords it keeps its brackets, or it would
            // read as the chords of those words
            let next = lines.get(k + 1).copied().unwrap_or("");
            let bare = l.replace(['[', ']'], "").trim_end().to_string();
            out.push(one(if takes_chords(next) || !is_editor_chord_line(&bare) { l.to_string() } else { bare }));
            continue;
        }
        let mut chords = String::new();
        for (i, c) in at {
            let n = chords.chars().count();
            let col = if n == 0 { i } else { i.max(n + 1) };
            chords += &" ".repeat(col - n);
            chords += &c;
        }
        let (chords, words) = (chords.trim_end().to_string(), words.trim_end().to_string());
        if !is_editor_chord_line(&chords) || !takes_chords(&words) {
            // chords the view would not read back as chords, or words that
            // look like chords: the line stays as it is
            out.push(one(l.to_string()));
            continue;
        }
        out.push(AboveUnit { above: vec![chords, words], inline: l.to_string() });
    }
    out
}

pub fn above_text(units: &[AboveUnit]) -> String {
    units.iter().flat_map(|u| u.above.iter().map(|s| s.as_str())).collect::<Vec<_>>().join("\n")
}

pub fn inline_text(units: &[AboveUnit]) -> String {
    units.iter().map(|u| u.inline.as_str()).collect::<Vec<_>>().join("\n")
}

pub fn inline_to_chords_above(text: &str) -> String {
    above_text(&above_units(text))
}

/// Back from the "chords above" view: a chord line over a line of words
/// puts each chord into the words at its letter; a chord line alone gets
/// its chords in brackets (a count like "x4" stays as it is).
fn back_units(lines: &[&str]) -> Vec<AboveUnit> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if !is_editor_chord_line(l) || l.contains('[') {
            out.push(AboveUnit { above: vec![l.to_string()], inline: l.to_string() });
            i += 1;
            continue;
        }
        // each chord and where it starts (in letters)
        let mut toks: Vec<(usize, String)> = Vec::new();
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
            toks.push((start, w));
        }
        let next = lines.get(i + 1).copied().unwrap_or("");
        if takes_chords(next) {
            let mut lyric: Vec<char> = next.chars().collect();
            let last = toks.last().map(|c| c.0).unwrap_or(0);
            while lyric.len() < last {
                lyric.push(' ');
            }
            let mut res = String::new();
            let mut ti = 0;
            for (p, ch) in lyric.iter().enumerate() {
                while ti < toks.len() && toks[ti].0 <= p {
                    res.push_str(&format!("[{}]", toks[ti].1));
                    ti += 1;
                }
                res.push(*ch);
            }
            while ti < toks.len() {
                res.push_str(&format!("[{}]", toks[ti].1));
                ti += 1;
            }
            out.push(AboveUnit { above: vec![l.to_string(), next.to_string()], inline: res.trim_end().to_string() });
            i += 2;
        } else {
            // the line as typed, each chord in brackets
            let mut res = String::new();
            let mut j = 0;
            for (start, w) in &toks {
                res.extend(&chars[j..*start]);
                let bare = w.trim_matches(|c| c == '|' || c == '(' || c == ')');
                if parse_chord(bare).is_some() || bare.eq_ignore_ascii_case("n.c.") {
                    res += &w.replacen(bare, &format!("[{bare}]"), 1);
                } else {
                    res += w;
                }
                j = start + w.chars().count();
            }
            out.push(AboveUnit { above: vec![l.to_string()], inline: res.trim_end().to_string() });
            i += 1;
        }
    }
    out
}

pub fn chords_above_to_inline(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    inline_text(&back_units(&lines))
}

/// Typing a chord into a chord line of the view takes the spaces after it,
/// so the chords further along stay over their letters (one space is always
/// left before the next chord). Spaces typed still push the chords along.
pub fn keep_chords_in_place(old: &str, new: &mut String) {
    let ol: Vec<&str> = old.split('\n').collect();
    let nl: Vec<&str> = new.split('\n').collect();
    if ol.len() != nl.len() {
        return;
    }
    let mut diff = ol.iter().zip(&nl).enumerate().filter(|(_, (a, b))| a != b);
    let Some((k, (a, b))) = diff.next() else { return };
    if diff.next().is_some() || !is_editor_chord_line(a) || !is_editor_chord_line(b) {
        return;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if b.len() <= a.len() {
        return;
    }
    let cp = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let cs = a.iter().rev().zip(b.iter().rev()).take(a.len() - cp).take_while(|(x, y)| x == y).count();
    if cp + cs != a.len() {
        return;
    }
    let added = b.len() - a.len();
    let typed = &b[cp..cp + added];
    if typed.iter().any(|c| c.is_whitespace()) {
        return;
    }
    let after = cp + added;
    let run = b[after..].iter().take_while(|c| **c == ' ').count();
    let to_end = after + run == b.len();
    let take = if to_end { added.min(run) } else { added.min(run.saturating_sub(1)) };
    if take == 0 {
        return;
    }
    let mut line = b.clone();
    line.drain(after..after + take);
    let mut lines: Vec<String> = nl.iter().map(|s| s.to_string()).collect();
    lines[k] = line.into_iter().collect();
    *new = lines.join("\n");
}

/// The view was edited into `new_text`: only the lines around the change are
/// read again; every other line of the song stays exactly as it was.
pub fn edit_above_units(units: &mut Vec<AboveUnit>, new_text: &str) {
    let new: Vec<&str> = new_text.split('\n').collect();
    let mut old: Vec<&str> = Vec::new();
    let mut unit_of: Vec<usize> = Vec::new();
    let mut first_line: Vec<usize> = Vec::new();
    for (u, unit) in units.iter().enumerate() {
        first_line.push(old.len());
        for l in &unit.above {
            old.push(l);
            unit_of.push(u);
        }
    }
    if old.is_empty() {
        *units = back_units(&new);
        return;
    }
    let p = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    if p == old.len() && p == new.len() {
        return;
    }
    let room = old.len().min(new.len()) - p;
    let s = old.iter().rev().zip(new.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
    // the line before the change (a chord line pairs with the line under it)
    // and the line after it
    let ua = unit_of[p.saturating_sub(1).min(old.len() - 1)];
    let ub = unit_of[(old.len() - s).min(old.len() - 1)];
    let a = first_line[ua];
    let b = first_line[ub] + units[ub].above.len();
    let end = b + new.len() - old.len();
    let mut made = back_units(&new[a..end]);
    // lines read again but not changed keep their text exactly
    let was = &units[ua..=ub];
    let mut i = 0;
    while i < made.len() && i < was.len() && made[i].above == was[i].above {
        made[i].inline = was[i].inline.clone();
        i += 1;
    }
    let mut k = 0;
    while k < made.len() - i && k < was.len() - i.min(was.len()) && made[made.len() - 1 - k].above == was[was.len() - 1 - k].above {
        let n = made.len() - 1 - k;
        made[n].inline = was[was.len() - 1 - k].inline.clone();
        k += 1;
    }
    units.splice(ua..=ub, made);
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
            Block::Tab(t) => {
                let (mut above, mut col) = (String::new(), 0);
                for (at, c) in &t.chords {
                    above += &" ".repeat(at.saturating_sub(col));
                    above += &format!("[{c}]");
                    col = at.max(&col) + c.chars().count();
                }
                if !above.is_empty() {
                    out += &above;
                    out.push('\n');
                }
                out += "{start_of_tab}\n";
                for l in &t.lines {
                    out += l;
                    out.push('\n');
                }
                out += "{end_of_tab}\n";
            }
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
            Block::Tab(_) => {}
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
    fn data_is_written_the_way_the_song_has_it() {
        // plain lines: replaced, added in the header, removed
        assert_eq!(with_meta("Uma\nEu\nTempo: 90\n\n[C]La\n", "Tempo", "120"), "Uma\nEu\nTempo: 120\n\n[C]La\n");
        assert_eq!(with_meta("Uma\nEu\n\n[C]La\n", "Time", "6/8"), "Uma\nEu\nTime: 6/8\n\n[C]La\n");
        assert_eq!(with_meta("Uma\nTempo: 90\n", "Tempo", ""), "Uma\n");
        // no blank line after the title: still before the verses
        assert_eq!(with_meta("Uma\n[C]La\n", "Tempo", "80"), "Uma\nTempo: 80\n[C]La\n");
        // ChordPro: in its own writing, once
        let t = with_meta("{title: Uma}\n{artist: Eu}\n[C]La\n", "Tempo", "120");
        assert_eq!(t, "{title: Uma}\n{artist: Eu}\n{tempo: 120}\n[C]La\n");
        assert_eq!(with_meta(&t, "Tempo", "99"), "{title: Uma}\n{artist: Eu}\n{tempo: 99}\n[C]La\n");
        for text in [t.as_str(), "Uma\nEu\n\n[C]La\n"] {
            let m = parse(&with_meta(&with_meta(text, "Tempo", "77"), "Time", "7/8")).meta;
            assert_eq!((m.title.as_str(), m.time), ("Uma", Some((7, 8))));
            assert!(m.tempo.is_some_and(|b| b as u32 == 77));
        }
    }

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
    fn tablature_is_kept() {
        let staff = "e|-----0-----|-----1-----|\nB|---1---1---|---1---1---|\nG|-0-------0-|-2-------2-|\nD|-----------|-----------|\nA|-3---------|-----------|\nE|-----------|-1---------|";
        let text = format!("Som\nAutor\n\n{}", convert_chords_over_lyrics(&format!("  C           F\n{staff}\n{staff}\n\nC   G\nlá lá")));
        let p = parse(&text);
        assert_eq!((p.meta.title.as_str(), p.meta.artist.as_str()), ("Som", "Autor"));
        let tabs: Vec<&Tab> = p.blocks.iter().filter_map(|b| if let Block::Tab(t) = b { Some(t) } else { None }).collect();
        assert_eq!(tabs.len(), 2, "{text}");
        assert_eq!(tabs[0].lines.join("\n"), staff);
        assert_eq!(tabs[0].chords, vec![(2, "C".to_string()), (14, "F".to_string())]);
        assert!(tabs[1].chords.is_empty());
        assert!(text.contains("[C]lá l[G]á"), "{text}");
        assert_eq!(chords_in(&p), ["C", "F", "G"]);
        // the editor view and back, and ChordPro, keep the staff and the columns
        assert_eq!(chords_above_to_inline(&inline_to_chords_above(&text)).trim_end(), text.trim_end());
        assert_eq!(chords_in(&parse(&to_chordpro(&text))), ["C", "F", "G"]);
        assert_eq!(to_chordpro(&text).matches("e|--").count(), 2);
        assert!(!to_plain_lyrics(&text).contains("--"));
        // narrow: cut at the bar line, every piece with the names of the strings
        let cut = tabs[0].pieces(20);
        assert_eq!(cut.len(), 2);
        assert_eq!(cut[0].lines[0], "e|-----0-----|");
        assert_eq!(cut[1].lines[0], "e|-----1-----|");
        assert_eq!(cut[1].lines[5], "E|-1---------|");
        assert_eq!(cut[1].chords, vec![(2, "F".to_string())]);
        assert_eq!(tabs[0].pieces(80), vec![tabs[0].clone()]);
        // a closing bar that does not fit is not a piece of its own, and a
        // fret of two digits is not cut in the middle
        let tab = |l: &str| Tab { chords: Vec::new(), lines: vec![l.to_string(); 6] };
        assert_eq!(tab("E|--0--1--2--3-||  ").pieces(15).len(), 1);
        let mut uneven = tab("B|--0--1--2-|");
        uneven.lines[0] = "E|--0-[C7M]-1--|".into();
        assert_eq!(uneven.pieces(13).len(), 1);
        uneven.lines[0] = "E|--0-[C7M]----1--|".into();
        assert_eq!(uneven.pieces(13).len(), 2);
        let cut = tab("E|--0--1--2--10--3--4--|").pieces(14);
        assert_eq!((cut[0].lines[0].as_str(), cut[1].lines[0].as_str()), ("E|--0--1--2--", "E|10--3--4--|"));
        // words and chords are not staffs
        assert!(!is_tab_line("E | A | D - G - A - B") && !is_tab_line("Amor - - - -") && is_tab_line("F|---") == false);
        assert!(is_tab_line("Eb|--3--|") && is_tab_line("  D|-0-0-0-|"));
    }

    #[test]
    fn brackets_stuck_to_chords() {
        let marks = |w: &str| marks_apart(3, w).into_iter().map(|(i, c)| format!("{i}{c}")).collect::<Vec<_>>().join(" ");
        assert_eq!(marks("(Em"), "3( 4Em");
        assert_eq!(marks("G)"), "3G 4)");
        assert_eq!(marks("|A7(4)|"), "3| 4A7(4) 9|");
        assert_eq!(marks("A7(4)"), "3A7(4)");
        assert_eq!(marks("("), "3(");
        assert_eq!(marks("-"), "3-");
        assert_eq!(convert_chords_over_lyrics("(Em  G)\nla la la"), "[(]l[Em]a la[G] [)]la");
    }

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
        // remarks on a chord line are no chords, but the chords stay chords
        assert_eq!(convert_chords_over_lyrics("Bm   (passagem)\nE selvagem"), "[Bm]E selvagem  (passagem)");
        assert_eq!(convert_chords_over_lyrics("Bm  Em (2 vezes)\n\nC  G 2x\nAm F (x2)"), "[Bm] [Em] (2 vezes)\n\n[C] [G] 2x\n[Am] [F] (x2)");
        assert_eq!(convert_chords_over_lyrics("A casa (vazia)"), "A casa (vazia)");
        let noted = "[Bm]E selvagem  (passagem)\n[C] [G] 2x\n[Am]lá";
        assert_eq!(chords_above_to_inline(&inline_to_chords_above(noted)), noted);
        let t = convert_chords_over_lyrics("G       C\nAmazing grace");
        // and back, as chord sites show it
        let site = to_chords_over_lyrics("Song\nArtist\nKey: G\n\nVerse 1:\n[G]Amazing [C]grace\nHow [D]sw[G]eet\n\nSolo:\n[G] [D]");
        assert_eq!(site, "Tom: G\n\n[Verse 1]\nG       C\nAmazing grace\n    D G\nHow sweet\n\n[Solo]\nG D");
        assert_eq!(t, "[G]Amazing [C]grace");
    }

    #[test]
    fn editor_chords_above() {
        let inline = "Song\nArtist\nKey: G\n\nIntro:\n[G] [C] [D] [G] x4\n\nVerse 1:\n[G]Amazing [C]grace, how [D]sweet\nthe sound\nHow sw[G]eet[D]\n";
        let above = inline_to_chords_above(inline);
        assert_eq!(
            above,
            "Song\nArtist\nKey: G\n\nIntro:\nG C D G x4\n\nVerse 1:\nG       C          D\nAmazing grace, how sweet\nthe sound\n      G  D\nHow sweet\n"
        );
        // and back unchanged
        assert_eq!(chords_above_to_inline(&above), inline);
        // a chord typed over a word, and a new chord line alone
        assert_eq!(chords_above_to_inline("   Am\nEu estou\nF | G x2"), "Eu [Am]estou\n[F] | [G] x2");
        // lyric lines that start with a letter like a chord are words
        assert_eq!(chords_above_to_inline("E a vida"), "E a vida");
    }

    /// Type into the view one change at a time, as the editor does.
    fn typed(inline: &str, edits: &[(&str, &str)]) -> String {
        let mut units = above_units(inline);
        for (from, to) in edits {
            let now = above_text(&units);
            assert!(now.contains(from), "{from:?} not in {now:?}");
            edit_above_units(&mut units, &now.replacen(from, to, 1));
        }
        inline_text(&units)
    }

    #[test]
    fn editor_chords_above_typing() {
        let song = "T\nA\n\nVerse:\n[G][D]Two chords on one letter\nplain words\n[Am] [F]\nno chords here\nVerse 2:\n[C]la la\n";
        // two chords on one letter, and a chord line alone over plain words,
        // stay as they were while other lines are typed
        let above = inline_to_chords_above(song);
        assert!(above.contains("[Am] [F]\nno chords here"), "{above}");
        assert_eq!(typed(song, &[("plain words", "plain words!")]), song.replace("plain words", "plain words!"));
        assert_eq!(typed(song, &[("no chords here", "no chords there")]), song.replace("here", "there"));
        assert_eq!(typed(song, &[("la la", "la la la")]), song.replace("la la", "la la la"));
        // a chord typed over plain words goes into them
        assert_eq!(typed(song, &[("plain words", "   Em\nplain words")]), song.replace("plain words", "pla[Em]in words"));
        // a chord moved to another letter
        assert_eq!(typed("[C]la la\n", &[("C\n", "   C\n")]), "la [C]la\n");
        // a chord deleted, a chord changed
        assert_eq!(typed("[C]la [G]la\n", &[("C  G", "   G")]), "la [G]la\n");
        assert_eq!(typed("[C]la [G]la\n", &[("C  G", "C  D")]), "[C]la [D]la\n");
        // a new part and a chord line typed letter by letter
        assert_eq!(typed("[C]la\n", &[("la\n", "la\n\nChorus:\n"), ("Chorus:\n", "Chorus:\nA"), ("Chorus:\nA", "Chorus:\nAm"), ("Chorus:\nAm", "Chorus:\nAm\nyes")]), "[C]la\n\nChorus:\n[Am]yes");
        // a chord typed at the start of a chord line (the chords after it move one letter)
        let hymn = "Verse 1:\nA[G]mazing grace, how [G7]sweet the [C]sound\nthat [G]saved a wretch like [D]me\nI [G]once\n";
        let mut units = above_units(hymn);
        let view = above_text(&units);
        let mut ls: Vec<String> = view.split('\n').map(String::from).collect();
        ls[3].insert(0, 'C');
        edit_above_units(&mut units, &ls.join("\n"));
        assert_eq!(inline_text(&units), "Verse 1:\nA[G]mazing grace, how [G7]sweet the [C]sound\n[C]that s[G]aved a wretch like m[D]e\nI [G]once\n");
        // typing a chord before others leaves them where they are
        let mut t = String::from("x\n     G      D\nthat saved me\n");
        let old = t.clone();
        t = t.replacen("     G", "C    G", 1);
        keep_chords_in_place(&old, &mut t);
        assert_eq!(t, "x\nC    G      D\nthat saved me\n");
        let mut t = old.replacen("     G", "Am     G", 1);
        keep_chords_in_place(&old, &mut t);
        assert_eq!(t, "x\nAm   G      D\nthat saved me\n");
        // a 7 added right after a chord: one space stays before the next one
        let mut t = old.replacen("G      D", "G7      D", 1);
        keep_chords_in_place(&old, &mut t);
        assert_eq!(t, "x\n     G7     D\nthat saved me\n");
        let tight = "G D\nla la";
        let mut t = String::from("G7 D\nla la");
        keep_chords_in_place(tight, &mut t);
        assert_eq!(t, "G7 D\nla la");
        // a space typed still pushes the chords along; words lines are left alone
        let mut t = old.replacen("     G", "      G", 1);
        keep_chords_in_place(&old, &mut t);
        assert_eq!(t, "x\n      G      D\nthat saved me\n");
        let mut t = old.replacen("that", "thatt", 1);
        keep_chords_in_place(&old, &mut t);
        assert_eq!(t, old.replacen("that", "thatt", 1));
        // undoing every edit gives the song back
        let mut units = above_units(song);
        let start = above_text(&units);
        edit_above_units(&mut units, &start.replace("plain", "plane"));
        edit_above_units(&mut units, &start);
        assert_eq!(inline_text(&units), song);
    }

    /// Every song of a library: the view and back gives the same text.
    /// PALCO_LIBRARY=library.json
    #[test]
    #[ignore]
    fn editor_chords_above_library() {
        let path = std::env::var("PALCO_LIBRARY").expect("PALCO_LIBRARY");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut n, mut bad, mut lines) = (0, 0, 0);
        for s in v["songs"].as_array().unwrap() {
            let t = s["text"].as_str().unwrap_or("");
            n += 1;
            lines += t.lines().count();
            let units = above_units(t);
            // unchanged view keeps the text; read whole again it should too
            assert_eq!(inline_text(&units), t);
            let back = chords_above_to_inline(&above_text(&units));
            if back != t {
                bad += 1;
                let d = back.split('\n').zip(t.split('\n')).position(|(a, b)| a != b);
                println!("song {n}: differs at line {d:?}");
            }
            // a letter typed on every line and taken out again leaves the song as it was
            let mut u = units.clone();
            let base = above_text(&u);
            let ls: Vec<&str> = base.split('\n').collect();
            for k in 0..ls.len() {
                let mut e: Vec<String> = ls.iter().map(|s| s.to_string()).collect();
                e[k].push('z');
                edit_above_units(&mut u, &e.join("\n"));
                edit_above_units(&mut u, &base);
            }
            assert_eq!(inline_text(&u), t, "song {n}");
        }
        println!("{n} songs, {lines} lines, {bad} read back differently when read whole");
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

    fn body(text: &str) -> (String, String, Vec<String>) {
        let p = parse(text);
        let lines = p.blocks.iter().filter_map(|b| if let Block::Line(l) = b { Some(l.segs.iter().map(|s| s.1.as_str()).collect::<String>()) } else { None }).collect();
        (p.meta.title, p.meta.artist, lines)
    }

    #[test]
    fn the_name_written_in_the_song_is_not_a_line_of_it() {
        let want = |t: &str, a: &str, l: &[&str]| (t.to_string(), a.to_string(), l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        // labels, with the lyrics right after them or not
        assert_eq!(body("Título: Mar Alto\nArtista: Ana Luz\n\nOlha o mar"), want("Mar Alto", "Ana Luz", &["Olha o mar"]));
        assert_eq!(body("Artista: Ana Luz\nMúsica: Mar Alto\nOlha o mar\nOutra linha"), want("Mar Alto", "Ana Luz", &["Olha o mar", "Outra linha"]));
        // said again above the lyrics
        assert_eq!(body("Mar Alto\nAna Luz\n\nMar Alto\n\nOlha o mar"), want("Mar Alto", "Ana Luz", &["Olha o mar"]));
        assert_eq!(body("Mar Alto\nAna Luz\n\nMAR ALTO - ANA LUZ\nOlha o mar"), want("Mar Alto", "Ana Luz", &["Olha o mar"]));
        assert_eq!(body("Mar Alto\nAna Luz\n\nAna Luz\nMar alto (Ana Luz)\nAutor: ana luz\nOlha o mar"), want("Mar Alto", "Ana Luz", &["Olha o mar"]));
        // ruled off from the song
        assert_eq!(body("Mar Alto\nAna Luz\nKey: E\n\n{sot}\n-------\n{eot}\n   MAR ALTO - Ana Luz\n{sot}\n-------\n{eot}\n\nOlha o mar"), want("Mar Alto", "Ana Luz", &["Olha o mar"]));
        assert_eq!(body("Mar Alto\nAna Luz\n\n-----3--\n--------\n--------\nOlha o mar").2.len(), 4);
        // the artist only named in the text
        assert_eq!(body("Mar Alto\n\nAutor: Ana Luz\n\nOlha o mar"), want("Mar Alto", "Ana Luz", &["Olha o mar"]));
    }

    #[test]
    fn lyrics_that_say_the_name_stay() {
        // the title is the first line of the lyrics, or comes back later
        assert_eq!(body("Mar Alto\nAna Luz\n\nMar alto\nLeva-me contigo").2, vec!["Mar alto", "Leva-me contigo"]);
        assert_eq!(body("Mar Alto\nAna Luz\n\nMar alto\n\nLeva-me\nMar alto").2, vec!["Mar alto", "Leva-me", "Mar alto"]);
        assert_eq!(body("Mar Alto\nAna Luz\n\n[C]Mar alto\n\nLeva-me").2, vec!["Mar alto", "Leva-me"]);
        // after the first line, nothing is taken for a name
        assert_eq!(body("Mar Alto\nAna Luz\n\nLeva-me\nAna Luz\nNome: Maria").2, vec!["Leva-me", "Ana Luz", "Nome: Maria"]);
        // someone else is credited: that stays on the page
        assert_eq!(body("Mar Alto\nAna Luz\n\nAutor: Rui Sol\nLeva-me").2, vec!["Autor: Rui Sol", "Leva-me"]);
    }

    /// `PALCO_CHECK_LIBRARY=<a copy of library.json>`: which lines of real
    /// songs are taken for their name.
    #[test]
    #[ignore]
    fn names_in_a_real_library() {
        let path = std::env::var("PALCO_CHECK_LIBRARY").expect("PALCO_CHECK_LIBRARY");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut n, mut taken, mut no_artist) = (0, 0, 0);
        for s in v["songs"].as_array().unwrap() {
            let text = s["text"].as_str().unwrap();
            let p = parse(text);
            n += 1;
            let first: Vec<&str> = text.lines().skip(2).filter(|l| !l.trim().is_empty()).take(6).collect();
            if p.meta.artist.is_empty() {
                no_artist += 1;
                println!("no artist: {} | {:?}", p.meta.title, &first[..first.len().min(2)]);
            }
            let kept: Vec<String> = body(text).2;
            for l in first.iter().filter(|l| name_label(l).is_some() || repeats_name(l, &p.meta) || name_key(l) == name_key(&p.meta.title)) {
                taken += 1;
                println!("{}: {:?} kept={}", p.meta.title, l, kept.iter().any(|k| name_key(k) == name_key(l)));
            }
        }
        println!("{n} songs, {taken} lines that say a name, {no_artist} without artist");
    }
}
