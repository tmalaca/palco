//! Songs from other apps' files:
//! - SongbookPro `.sbp` / `.sbpbackup` (a ZIP with `dataFile.txt`: a version line and a
//!   JSON object with `songs` — `name`, `author`, `subTitle`, `key` (0–11, semitones above
//!   A), `KeyShift`, `Capo`, `TempoInt`, `timeSig`, `Copyright`, `NotesText`, `_tags`,
//!   `_folders`, `content` (ChordPro, section names on lines of their own) — `sets`
//!   (`details` + `contents` with `SongId`, `Order`, `keyOfset`) and `folders`);
//! - ChordPro (`.cho`, `.chordpro`, `.chopro`, `.pro`, `.crd`), several songs in one file
//!   split at `{new_song}` / `{ns}`;
//! - OnSong text (`.onsong`) and OnSong backups (`.backup`: songs, sets and books from
//!   the library's `OnSong.sqlite3`, see `onsong_database`);
//! - OpenSong songs and sets, and backups of any of these packed in a ZIP (`.zip`,
//!   OpenSong `.osb`);
//! - PDF chord charts (see `pdftext`).

use std::collections::{HashMap, HashSet};
use serde_json::Value;
use std::io::Read;

/// What a file brought in.
#[derive(Default, Debug)]
pub struct Imported {
    /// song texts in the order found
    pub songs: Vec<String>,
    /// (name, is a folder, indexes into `songs`)
    pub sets: Vec<(String, bool, Vec<usize>)>,
    /// sets that name their songs by title (OpenSong): (name, titles)
    pub sets_by_title: Vec<(String, Vec<String>)>,
    /// (song index, semitones) the song is shown transposed by
    pub shifts: Vec<(usize, i32)>,
    /// (song index, the song's notes)
    pub notes: Vec<(usize, String)>,
    /// (set index, song index, semitones) a song is played transposed by in that set
    pub set_keys: Vec<(usize, usize, i32)>,
    /// (song index, the name of its file in a package), as OpenSong's sets call it
    pub files: Vec<(usize, String)>,
    /// scanned PDFs and images in a package: (file name, contents)
    pub sheets: Vec<(String, Vec<u8>)>,
    /// files of a package left unread: too large, or too much altogether
    pub left_out: usize,
    /// a database was not read to its end
    pub cut: bool,
    /// there is a Palco backup in it, which is not songs to bring in but one to restore
    pub backup: bool,
}

/// The library inside a Palco backup (see `app::backup`).
pub const BACKUP_ENTRY: &str = "palco-biblioteca.json";

impl Imported {
    fn append(&mut self, other: Imported) {
        let base = self.songs.len();
        let set_base = self.sets.len();
        self.songs.extend(other.songs);
        for (n, f, ids) in other.sets {
            self.sets.push((n, f, ids.into_iter().map(|i| i + base).collect()));
        }
        self.sets_by_title.extend(other.sets_by_title);
        self.shifts.extend(other.shifts.into_iter().map(|(i, k)| (i + base, k)));
        self.notes.extend(other.notes.into_iter().map(|(i, n)| (i + base, n)));
        self.files.extend(other.files.into_iter().map(|(i, n)| (i + base, n)));
        self.sheets.extend(other.sheets);
        self.backup |= other.backup;
        self.left_out += other.left_out;
        self.cut |= other.cut;
        self.set_keys.extend(other.set_keys.into_iter().map(|(s, i, k)| (s + set_base, i + base, k)));
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty() && self.sets.is_empty() && self.sets_by_title.is_empty() && self.sheets.is_empty()
    }
}

/// Extensions of song files read as text.
pub const TEXT_EXT: [&str; 9] = ["onsong", "chordpro", "cho", "chopro", "pro", "crd", "txt", "xml", "sbp-text"];
/// Extensions of packages (ZIP files).
pub const ZIP_EXT: [&str; 5] = ["sbp", "sbpbackup", "zip", "osb", "backup"];

pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.len() > 4 && bytes[..1024.min(bytes.len())].windows(5).any(|w| w == b"%PDF-")
}

/// What Windows-1252 has from 0x80 to 0x9F, where Latin-1 has no letters ('\0': nothing).
pub(crate) const CP1252: [char; 32] = [
    '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
];

/// Text from an older Windows program or site (Windows-1252, which holds Latin-1).
pub(crate) fn windows_text(b: &[u8]) -> String {
    b.iter()
        .map(|&c| match c {
            0x80..=0x9F if CP1252[c as usize - 0x80] != '\0' => CP1252[c as usize - 0x80],
            c => c as char,
        })
        .collect()
}

/// Text from bytes: UTF-8 or UTF-16 (with or without BOM), else Windows-1252. Lines end
/// in "\n" and accents are part of their letters, however the file was made.
pub fn decode_text(b: &[u8]) -> String {
    let utf16 = |b: &[u8], le: bool| -> String {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) }).collect();
        String::from_utf16_lossy(&units)
    };
    // UTF-16 without a mark: every other byte of common letters is 0
    let head = &b[..b.len().min(400) & !1];
    let zeros = |at: usize| head.iter().skip(at).step_by(2).filter(|c| **c == 0).count() * 10 >= head.len() * 4;
    let t = match b {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        _ if head.len() >= 4 && zeros(1) != zeros(0) => utf16(b, zeros(1)),
        _ => {
            let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
            std::str::from_utf8(b).map(str::to_string).unwrap_or_else(|_| windows_text(b))
        }
    };
    whole_letters(&t.replace("\r\n", "\n").replace('\r', "\n"))
}

/// "e" and an accent after it (as a Mac writes them, in file names too) as one "é": apart,
/// they are not drawn together nor found by the search.
pub(crate) fn whole_letters(t: &str) -> String {
    const MARKS: [(char, &str, &str); 7] = [
        ('\u{300}', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ('\u{301}', "aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
        ('\u{302}', "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        ('\u{303}', "anoANO", "ãñõÃÑÕ"),
        ('\u{308}', "aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        ('\u{327}', "cC", "çÇ"),
        ('\u{30a}', "aA", "åÅ"),
    ];
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        let whole = MARKS.iter().find(|m| m.0 == c).and_then(|(_, from, to)| to.chars().nth(from.chars().position(|b| out.ends_with(b))?));
        match whole {
            Some(w) => {
                out.pop();
                out.push(w);
            }
            None => out.push(c),
        }
    }
    out
}

/// ChordPro files can hold several songs, separated by `{new_song}` or `{ns}`.
pub fn split_chordpro(t: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in t.lines() {
        let l = line.trim().to_lowercase();
        let l = l.replace(' ', "");
        if l == "{ns}" || l.starts_with("{ns:") || l.starts_with("{new_song") {
            out.push(String::new());
            continue;
        }
        // a second {title:} also starts a new song
        if crate::chordpro::names_title(line) && out.last().map(|s| has_title(s)).unwrap_or(false) {
            out.push(String::new());
        }
        let last = out.last_mut().unwrap();
        last.push_str(line);
        last.push('\n');
    }
    out.into_iter().filter(|s| !s.trim().is_empty()).collect()
}

fn has_title(s: &str) -> bool {
    s.lines().any(crate::chordpro::names_title)
}

/// `{transpose: 2}` before the music: how many semitones the whole song is shown higher.
/// It is taken out of the text, or it would count twice once the song is sent on.
fn take_transpose(t: &mut String) -> i32 {
    let mut shift = 0;
    let mut music = false;
    let mut kept = String::with_capacity(t.len());
    for l in t.lines() {
        let line = l.trim();
        let said = line.strip_prefix('{').and_then(|x| x.strip_suffix('}')).map(crate::chordpro::directive);
        music |= said.is_none() && !line.is_empty() && !line.starts_with('#');
        if let Some((_, v)) = said.filter(|(k, _)| k == "transpose" && !music) {
            if let Ok(n) = v.trim_start_matches('+').trim_end_matches(['s', 'f']).parse::<i32>() {
                shift = n % 12;
                continue;
            }
        }
        kept += l;
        kept.push('\n');
    }
    if shift != 0 {
        *t = kept;
    }
    shift
}

/// A text file: an OpenSong set or song, or one or more ChordPro / OnSong songs.
pub fn from_text(t: &str) -> Imported {
    let mut imp = Imported::default();
    if let Some(set) = opensong_set(t) {
        imp.sets_by_title.push(set);
        return imp;
    }
    // JSON, maybe after a version line (SongbookPro)
    let json_start = t.find('{').map(|i| i < 40 && !t[..i].contains('<')).unwrap_or(false);
    if json_start && t.to_lowercase().contains("\"songs\"") {
        if let Some(s) = songbookpro_json(t) {
            return s;
        }
    }
    if crate::formats::is_opensong(t) {
        imp.songs.push(crate::formats::import_text(t));
        return imp;
    }
    for mut s in split_chordpro(t) {
        let shift = take_transpose(&mut s);
        if shift != 0 {
            imp.shifts.push((imp.songs.len(), shift));
        }
        imp.songs.push(crate::formats::import_text(&s));
    }
    imp
}

/// What was pasted: several songs may have a line of dashes between them. `convert`:
/// chords written over the words go into them.
pub fn pasted_songs(text: &str, convert: bool) -> Vec<Imported> {
    let text = whole_letters(&text.replace("\r\n", "\n").replace('\r', "\n"));
    if crate::formats::is_opensong(&text) {
        return vec![from_text(&text)];
    }
    let mut songs = vec![String::new()];
    for l in text.lines() {
        if l.trim().len() >= 3 && l.trim().chars().all(|c| c == '-') {
            songs.push(String::new());
        } else if let Some(s) = songs.last_mut() {
            *s += l;
            s.push('\n');
        }
    }
    songs.retain(|s| !s.trim().is_empty());
    let read = |t: String| match convert {
        false => Imported { songs: vec![t.trim_matches('\n').to_string() + "\n"], ..Default::default() },
        true => from_text(&crate::overlyrics::convert_chords_over_lyrics(&crate::overlyrics::headings_apart(&t))),
    };
    songs.into_iter().map(read).collect()
}

/// Any file picked to import (by its bytes). PDFs give their chord charts (none when
/// the PDF is a scan or music notation).
pub fn from_bytes(name: &str, bytes: &[u8]) -> Imported {
    if is_zip(bytes) {
        let mut imp = from_zip(bytes);
        // nobody has this many: each is compared with those of the library
        let most = 3000;
        imp.cut |= imp.sets.len().max(imp.sets_by_title.len()) > most;
        imp.sets.truncate(most);
        imp.sets_by_title.truncate(most);
        return imp;
    }
    if is_pdf(bytes) {
        return Imported { songs: crate::pdftext::songs_from_pdf(bytes), ..Default::default() };
    }
    let mut imp = from_text(&decode_text(bytes));
    name_untitled(&mut imp, name);
    imp
}

/// A file with a single song that says no title takes the name of the file.
fn name_untitled(imp: &mut Imported, file: &str) {
    let [text] = imp.songs.as_mut_slice() else { return };
    if crate::song::parse(text).meta.title != crate::i18n::tr("Sem título") {
        return;
    }
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = base.rsplit_once('.').map(|(s, _)| s).unwrap_or(base);
    let title = whole_letters(stem).replace(['_', '{', '}'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    // a name with no letters ("1000023") says nothing
    if title.chars().any(char::is_alphabetic) {
        text.insert_str(0, &format!("{{title: {title}}}\n"));
    }
}

/// The songs and sets inside a ZIP package (SongbookPro, OpenSong backup, OnSong backup,
/// a folder of song files).
pub fn from_zip(bytes: &[u8]) -> Imported {
    unzip(bytes, &mut (300 << 20), DEEPEST)
}

/// How many packages one inside another are opened.
const DEEPEST: u32 = 2;

/// All of `f`, if it has at most `most` bytes and `left` (what may still be read from the
/// whole package) allows it. What it really has counts, not what the ZIP says.
fn read_some(f: &mut impl Read, most: u64, left: &mut u64) -> Option<Vec<u8>> {
    let most = most.min(*left);
    let mut data = Vec::new();
    let read = f.take(most + 1).read_to_end(&mut data);
    *left = left.saturating_sub(data.len() as u64);
    (read.is_ok() && data.len() as u64 <= most).then_some(data)
}

/// `left`: how many bytes may still be unpacked, shared with the packages inside this one.
/// `deep`: how many packages one inside another are still opened.
fn unzip(bytes: &[u8], left: &mut u64, deep: u32) -> Imported {
    let mut imp = Imported::default();
    let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { return imp };
    if z.index_for_name(BACKUP_ENTRY).is_some() {
        imp.backup = true;
        return imp;
    }
    // an OnSong backup: its library folder, with the songs and sets in OnSong.sqlite3
    let db_name = z.file_names().find(|n| n.rsplit('/').next().map(|f| f.eq_ignore_ascii_case("onsong.sqlite3")).unwrap_or(false) && !n.to_lowercase().contains("__macosx")).map(|s| s.to_string());
    if let Some(name) = db_name {
        let root = name[..name.len() - "onsong.sqlite3".len()].to_string();
        // its songs may be hundreds of PDFs, read one at a time and not kept: there is more
        // room, but only for the package that was picked
        let room = if deep == DEEPEST { left.saturating_mul(10) } else { *left };
        let mut rest = room;
        let mut left_out = HashSet::new();
        let mut read = |path: &str| -> Option<Vec<u8>> {
            let mut f = z.by_name(&format!("{root}{path}")).ok()?;
            // a song's own text is kept; a PDF is read and let go
            let low = path.to_lowercase();
            let most = if low.ends_with(".pdf") || low.ends_with(".sqlite3") { 200 << 20 } else { 2 << 20 };
            let data = if f.size() > rest.min(most) { None } else { read_some(&mut f, most, &mut rest) };
            if data.is_none() {
                left_out.insert(path.to_string());
            }
            data
        };
        let got = read("OnSong.sqlite3").or_else(|| read(&name[root.len()..])).and_then(|db| onsong_database(db, &mut read));
        *left = left.saturating_sub(room - rest);
        if let Some(mut got) = got.filter(|g| !g.songs.is_empty()) {
            got.left_out += left_out.len();
            return got;
        }
    }
    let mut sets_later = Vec::new();
    let mut pictures = Vec::new();
    // another app's library: its pictures are backgrounds, not music
    let library = z.file_names().map(str::to_lowercase).any(|n| n.split('/').any(|f| ["sets", "backgrounds", "datafile.txt"].contains(&f)));
    for i in 0..z.len() {
        let Ok(mut f) = z.by_index(i) else { continue };
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let low = name.to_lowercase();
        if low.contains("__macosx") || low.rsplit('/').next().map(|n| n.starts_with('.')).unwrap_or(true) {
            continue;
        }
        // no more than 40 MB per file (one that says it has more is not even begun)
        if f.size() > (40 << 20).min(*left) {
            imp.left_out += 1;
            continue;
        }
        let Some(data) = read_some(&mut f, 40 << 20, left) else {
            imp.left_out += 1;
            continue;
        };
        let file = low.rsplit('/').next().unwrap_or(&low).to_string();
        let ext = file.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default();
        if file == "datafile.txt" {
            if let Some(s) = songbookpro_json(&decode_text(&data)) {
                imp.append(s);
            }
            continue;
        }
        if ext == "pdf" {
            let songs = crate::pdftext::songs_from_pdf(&data);
            if songs.is_empty() {
                imp.sheets.push((name.rsplit(['/', '\\']).next().unwrap_or(&name).to_string(), data));
            }
            imp.songs.extend(songs);
            continue;
        }
        if !library && crate::sheet::EXT_SHEETS.contains(&ext.as_str()) {
            pictures.push((name.rsplit(['/', '\\']).next().unwrap_or(&name).to_string(), data));
            continue;
        }
        if is_zip(&data) && ZIP_EXT.contains(&ext.as_str()) {
            if deep > 0 {
                imp.append(unzip(&data, left, deep - 1));
            }
            continue;
        }
        let in_songs_folder = low.contains("songs/") || low.contains("sets/");
        if TEXT_EXT.contains(&ext.as_str()) || (ext.is_empty() && in_songs_folder) || (!file.contains('.') && in_songs_folder) {
            let t = decode_text(&data);
            if t.contains('\0') || t.trim().is_empty() {
                continue;
            }
            if ext.is_empty() && !crate::formats::is_opensong(&t) && opensong_set(&t).is_none() {
                continue;
            }
            if ext == "xml" && !crate::formats::is_opensong(&t) && opensong_set(&t).is_none() {
                continue;
            }
            let mut got = from_text(&t);
            name_untitled(&mut got, &name);
            if !got.sets_by_title.is_empty() {
                sets_later.extend(got.sets_by_title);
            } else {
                if got.songs.len() == 1 {
                    got.files.push((0, name.rsplit('/').next().unwrap_or(&name).to_string()));
                }
                imp.append(got);
            }
        }
    }
    imp.sheets.extend(pictures);
    imp.sets_by_title.extend(sets_later);
    imp
}

// ------------------------------------------------------------ SongbookPro

/// A field of a JSON object by any of these names, ignoring case.
fn field<'a>(o: &'a serde_json::Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    o.iter().find(|(k, _)| names.iter().any(|n| k.eq_ignore_ascii_case(n))).map(|(_, v)| v)
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => s == "1" || s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// A list stored either as a JSON array or as a string holding one ("[1,2]", "[\"tag\"]").
fn list_of(v: Option<&Value>) -> Vec<String> {
    let parsed;
    let arr = match v {
        Some(Value::Array(a)) => a,
        Some(Value::String(s)) if s.trim_start().starts_with('[') => match serde_json::from_str::<Value>(s) {
            Ok(Value::Array(a)) => {
                parsed = a;
                &parsed
            }
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    arr.iter().map(|x| text_of(Some(x))).filter(|x| !x.is_empty()).collect()
}

/// 0–11 semitones up or down: 7–11 count as 5…1 down.
fn shift_of(v: Option<&Value>) -> i32 {
    let k = text_of(v).parse::<i32>().unwrap_or(0).rem_euclid(12);
    if k > 6 {
        k - 12
    } else {
        k
    }
}

/// SongbookPro stores the key as 0–11, semitones above A, for a major key and its
/// relative minor alike: the song's first chord tells which. A key that matches neither
/// is still given as the major one, except 0, which is also what an unset key looks like.
fn key_from_index(k: i64, content: &str) -> Option<String> {
    const MAJOR: [&str; 12] = ["A", "Bb", "B", "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab"];
    const MINOR: [&str; 12] = ["F#m", "Gm", "G#m", "Am", "Bbm", "Bm", "Cm", "C#m", "Dm", "D#m", "Em", "Fm"];
    let k = usize::try_from(k).ok().filter(|k| *k < 12)?;
    let first = content.split('[').skip(1).filter_map(|c| c.split(']').next()).map(|c| c.trim()).find(|c| c.chars().next().map(|x| ('A'..='G').contains(&x)).unwrap_or(false))?;
    let semis = |name: &str| crate::song::transpose_key(name, 0, crate::song::Enharmonic::Sharp);
    let root_len = if first.get(1..2).map(|c| c == "#" || c == "b").unwrap_or(false) { 2 } else { 1 };
    let minor = first[root_len..].starts_with('m') && !first[root_len..].starts_with("maj");
    let chord_key = semis(&format!("{}{}", &first[..root_len], if minor { "m" } else { "" }));
    if !minor && chord_key == semis(MAJOR[k]) {
        return Some(MAJOR[k].into());
    }
    if minor && chord_key == semis(MINOR[k]) {
        return Some(MINOR[k].into());
    }
    (k != 0).then(|| MAJOR[k].into())
}

/// SongbookPro writes section names on a line of their own ("Intro", "Refrão",
/// "Primeira Parte") or as a comment ("{c: Verse}"); here they become "Name:" lines.
fn mark_sections(content: &str) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let mut out = String::new();
    let mut after_name = false;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        // no empty line between a section name and its lines
        if after_name && t.is_empty() {
            continue;
        }
        after_name = false;
        if let Some(inner) = t.strip_prefix('{').and_then(|x| x.strip_suffix('}')) {
            let (k, v) = inner.split_once(':').unwrap_or((inner, ""));
            if ["c", "comment", "ci", "cb"].contains(&k.trim().to_lowercase().as_str()) {
                // SongbookPro shows these as section headings: any short label
                let name = v.trim().trim_end_matches(':').trim();
                let short = !name.is_empty() && name.chars().count() <= 30 && name.split_whitespace().count() <= 4;
                if short && !name.starts_with(|c: char| c.is_ascii_digit()) && !crate::song::is_chord_line(name) {
                    out += &format!("{name}:\n");
                    after_name = true;
                    continue;
                }
            }
        }
        let alone = i == 0 || lines[i - 1].trim().is_empty();
        if alone && !t.is_empty() && !t.contains('[') && !t.contains('{') && !t.ends_with(':') {
            if let Some(name) = crate::pdftext::section_name(t) {
                out += &format!("{name}:\n");
                after_name = true;
                continue;
            }
        }
        out += l;
        out.push('\n');
    }
    out
}

/// SongbookPro's data: a version line, then JSON with songs, sets and folders.
pub fn songbookpro_json(t: &str) -> Option<Imported> {
    let start = t.find('{')?;
    let v: Value = serde_json::from_str(t[start..].trim()).ok().or_else(|| {
        // some versions add text after the object
        let end = t.rfind('}')?;
        serde_json::from_str(&t[start..=end]).ok()
    })?;
    // the object holding the song list (at the top, or one level inside)
    fn holder(v: &Value, depth: u32) -> Option<&serde_json::Map<String, Value>> {
        let o = v.as_object()?;
        if field(o, &["songs"]).map(|s| s.is_array()).unwrap_or(false) {
            return Some(o);
        }
        if depth == 0 {
            return None;
        }
        o.values().find_map(|v| holder(v, depth - 1))
    }
    let o = holder(&v, 2)?;
    let songs = field(o, &["songs"])?.as_array()?;
    let mut imp = Imported::default();
    // song id -> index, and the folders each song is in
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut in_folders: HashMap<String, Vec<usize>> = HashMap::new();
    for s in songs {
        let Some(s) = s.as_object() else { continue };
        if truthy(field(s, &["Deleted"])) {
            continue;
        }
        let title = text_of(field(s, &["name", "title"]));
        let mut artist = text_of(field(s, &["author", "artist"]));
        if artist.is_empty() {
            artist = text_of(field(s, &["subTitle", "subtitle"]));
        }
        let content = text_of(field(s, &["content", "lyrics", "text"])).replace("\r\n", "\n");
        if title.is_empty() && content.is_empty() {
            continue;
        }
        let content = mark_sections(&content);
        let text = if has_title(&content) {
            content
        } else {
            let mut h = format!("{}\n", if title.is_empty() { crate::i18n::tr("Sem título") } else { &title });
            if !artist.is_empty() {
                h += &artist;
                h.push('\n');
            }
            let lowc = content.to_lowercase();
            let key = match field(s, &["key"]) {
                Some(Value::Number(n)) => n.as_i64().and_then(|k| key_from_index(k, &content)),
                other => Some(text_of(other)).filter(|k| k.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)),
            };
            if let Some(key) = key.filter(|_| !lowc.contains("{key")) {
                h += &format!("Key: {key}\n");
            }
            let capo = text_of(field(s, &["capo"]));
            if !capo.is_empty() && capo != "0" && !lowc.contains("{capo") {
                h += &format!("Capo: {capo}\n");
            }
            let tempo = text_of(field(s, &["TempoInt", "tempo", "bpm"]));
            if !tempo.is_empty() && tempo != "0" && !lowc.contains("{tempo") {
                h += &format!("Tempo: {tempo}\n");
            }
            let time = text_of(field(s, &["timeSig", "time"]));
            if time.contains('/') && !lowc.contains("{time") {
                h += &format!("Time: {time}\n");
            }
            let secs = text_of(field(s, &["Duration"])).parse::<u32>().unwrap_or(0);
            if secs > 0 && !lowc.contains("{duration") {
                h += &format!("Duration: {}:{:02}\n", secs / 60, secs % 60);
            }
            let tags = list_of(field(s, &["_tags", "tags"]));
            if !tags.is_empty() {
                h += &format!("Keywords: {}\n", tags.join(", "));
            }
            let copy = text_of(field(s, &["copyright"]));
            if !copy.is_empty() {
                h += &format!("Copyright: {copy}\n");
            }
            h.push('\n');
            h + &content
        };
        let i = imp.songs.len();
        let id = text_of(field(s, &["Id", "id", "songId", "uuid"]));
        if !id.is_empty() {
            ids.entry(id).or_insert(i);
        }
        let shift = shift_of(field(s, &["KeyShift"]));
        if shift != 0 {
            imp.shifts.push((i, shift));
        }
        let notes = text_of(field(s, &["NotesText", "notes"]));
        if !notes.is_empty() {
            imp.notes.push((i, notes));
        }
        let f = list_of(field(s, &["_folders", "folders"]));
        for f in f {
            in_folders.entry(f).or_default().push(i);
        }
        imp.songs.push(crate::formats::import_text(&text));
    }
    let song_index = |id: &str| ids.get(id).copied();
    // sets and folders: their song lists (items with a song id, in their order), or a
    // separate table of links { set or folder id, song id, order }
    let lower = |k: &str| k.to_lowercase().replace('_', "");
    let mut links: Vec<(String, String, String, f64)> = Vec::new(); // (kind, owner id, song id, order)
    for (k, v) in o.iter() {
        if ["songs", "sets", "folders"].contains(&lower(k).as_str()) {
            continue;
        }
        let Some(arr) = v.as_array() else { continue };
        for item in arr {
            let Some(m) = item.as_object() else { continue };
            let get = |want: &[&str]| m.iter().find(|(k, _)| want.contains(&lower(k).as_str())).map(|(_, v)| text_of(Some(v)));
            let Some(song) = get(&["songid"]) else { continue };
            let order = get(&["order", "position", "index", "sortorder"]).and_then(|o| o.parse::<f64>().ok()).unwrap_or(links.len() as f64);
            if let Some(set) = get(&["setid"]) {
                links.push(("sets".into(), set, song, order));
            } else if let Some(f) = get(&["folderid"]) {
                links.push(("folders".into(), f, song, order));
            }
        }
    }
    links.sort_by(|a, b| a.3.total_cmp(&b.3));
    // each list is given once, also when two sets say they are the same
    let mut links_of: HashMap<(String, String), Vec<(String, f64)>> = HashMap::new();
    for (kind, owner, song, order) in links {
        links_of.entry((kind, owner)).or_default().push((song, order));
    }
    for (key, folder) in [("sets", false), ("folders", true)] {
        let Some(list) = field(o, &[key]).and_then(|v| v.as_array()) else { continue };
        for set in list {
            let Some(outer) = set.as_object() else { continue };
            // the set's own fields, at the top or inside "details"
            let details = field(outer, &["details"]).and_then(|d| d.as_object()).unwrap_or(outer);
            let name = text_of(field(details, &["name", "title"]));
            if name.is_empty() || truthy(field(details, &["Deleted"])) || truthy(field(outer, &["Deleted"])) {
                continue;
            }
            let set_i = imp.sets.len();
            let own = text_of(field(details, &["Id", "id"]));
            // (order, song index, semitones)
            let mut items: Vec<(f64, usize, i32)> = Vec::new();
            for (song, order) in links_of.remove(&(key.to_string(), own.clone())).filter(|_| !own.is_empty()).unwrap_or_default() {
                if let Some(i) = song_index(&song) {
                    items.push((order, i, 0));
                }
            }
            for (k, v) in outer.iter() {
                let Some(arr) = v.as_array() else { continue };
                if k.eq_ignore_ascii_case("details") {
                    continue;
                }
                for (n, item) in arr.iter().enumerate() {
                    let (id, order, shift) = match item {
                        Value::Object(m) => {
                            if truthy(field(m, &["Deleted"])) || field(m, &["ItemType"]).map(|t| text_of(Some(t)) != "1").unwrap_or(false) {
                                continue;
                            }
                            let id = text_of(field(m, &["SongId"]).or_else(|| field(m, &["Id", "id"])));
                            let order = text_of(field(m, &["Order"])).parse::<f64>().unwrap_or(n as f64);
                            (id, order, shift_of(field(m, &["keyOfset", "keyOffset", "KeyShift"])))
                        }
                        other => (text_of(Some(other)), n as f64, 0),
                    };
                    if let Some(i) = song_index(&id) {
                        items.push((order, i, shift));
                    }
                }
            }
            // folders: songs that name this folder
            if folder && !own.is_empty() {
                let mut seen: HashSet<usize> = items.iter().map(|x| x.1).collect();
                for i in in_folders.remove(&own).unwrap_or_default() {
                    if seen.insert(i) {
                        items.push((items.len() as f64 + 1e6, i, 0));
                    }
                }
            }
            items.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, i, k) in &items {
                if *k != 0 {
                    imp.set_keys.push((set_i, *i, *k));
                }
            }
            imp.sets.push((name, folder, items.into_iter().map(|x| x.1).collect()));
        }
    }
    Some(imp)
}

// ------------------------------------------------------------ OnSong backups

/// The library database of an OnSong backup (`.backup`, a ZIP of the library folder:
/// `OnSong.sqlite3`, `Songs/`, `Media/`, `OnSong.preferences`).
/// - `Song`: `ID`, `title`, `byline`, `content` (OnSong text), `key`, `capo`, `tempo`,
///   `transpose`; `deleted` = 1 is in the bin, `loaned` ≠ 0 are templates and loaned
///   songs; `usefile` = 1 takes the song from `filepath` (a file in the folder);
/// - `SongSet` (`ID`, `title`, `orderIndex`) and `SongSetItem` (`setID`, `songID`,
///   `orderIndex`, `transpose` / `transposedKey` for that set);
/// - `OSBook` (`ID`, `name`, `deleted`) and `OSBookSong` (`bookID`, `songID`): books,
///   which come in as folders.
///
/// `read` gives a file of the library folder by its path inside it.
pub fn onsong_database(db: Vec<u8>, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<Imported> {
    onsong_within(std::time::Duration::from_secs(5), db, read)
}

/// `time`: how long the database's queries may take, all together.
fn onsong_within(time: std::time::Duration, mut db: Vec<u8>, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<Imported> {
    if db.len() < 100 || !db.starts_with(b"SQLite format 3\0") {
        return None;
    }
    // a WAL-mode file is read as a plain one (OnSong writes the WAL into the file
    // before the backup; a database in memory has no WAL)
    db[18] = 1;
    db[19] = 1;
    let mut c = rusqlite::Connection::open_in_memory().ok()?;
    let n = db.len();
    c.deserialize_read_exact("main", &db[..], n, true).ok()?;
    // only plain tables are read: a view or a table of another kind can be work without end
    c.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false).ok()?;
    // SAFETY: the connection is open and only used here; null keeps no module
    if unsafe { rusqlite::ffi::sqlite3_drop_modules(c.handle(), std::ptr::null_mut()) } != rusqlite::ffi::SQLITE_OK {
        return None;
    }
    // the file may come from anybody, and a database can hold queries that never end
    let end = std::time::Instant::now() + time;
    c.progress_handler(10_000, Some(move || std::time::Instant::now() > end)).ok()?;
    c.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_LENGTH, 50 << 20).ok()?;
    c.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_LIKE_PATTERN_LENGTH, 100).ok()?;
    let room = std::cell::Cell::new(200usize << 20);
    // a query that did not reach its end
    let cut = std::cell::Cell::new(false);
    // columns differ between versions (and iPad / Android): ask for the ones there
    let cols = |table: &str| -> Vec<String> {
        let Ok(mut st) = c.prepare(&format!("PRAGMA table_info({table})")) else { return Vec::new() };
        st.query_map([], |r| r.get::<_, String>(1)).map(|rows| rows.flatten().map(|s| s.to_lowercase()).collect()).unwrap_or_default()
    };
    let select = |table: &str, want: &[&str]| -> String {
        let have = cols(table);
        if have.is_empty() {
            return String::new();
        }
        let list: Vec<String> = want.iter().map(|w| if have.contains(&w.to_lowercase()) { format!("CAST({w} AS TEXT)") } else { "NULL".into() }).collect();
        format!("SELECT {} FROM {table}", list.join(", "))
    };
    let rows = |sql: &str, n: usize| -> Vec<Vec<String>> {
        let Ok(mut st) = c.prepare(sql) else { return Vec::new() };
        st.query_map([], |r| Ok((0..n).map(|i| r.get::<_, Option<String>>(i).ok().flatten().unwrap_or_default()).collect::<Vec<_>>()))
            .map(|it| {
                let fits = |r: &Vec<String>| {
                    let size = r.iter().map(|t| t.len() + 24).sum();
                    room.get().checked_sub(size).map(|left| room.set(left)).is_some()
                };
                it.map_while(|r| r.ok().filter(fits).or_else(|| {
                    cut.set(true);
                    None
                }))
                .collect()
            })
            .unwrap_or_default()
    };
    let flag = |s: &str| !s.is_empty() && s != "0";
    let mut imp = Imported::default();
    // song id -> (index, key)
    let mut ids: HashMap<String, (usize, String)> = HashMap::new();
    // what may still be kept of the songs' own files, and the PDFs already read
    let mut keep = 100usize << 20;
    let mut pdfs: HashMap<String, String> = HashMap::new();
    let song_rows = rows(&select("Song", &["ID", "title", "byline", "content", "key", "capo", "tempo", "transpose", "deleted", "loaned", "usefile", "filepath"]), 12);
    // the whole database before any of the songs' files, which take their own time
    let mut sets = rows(&select("SongSet", &["ID", "title", "orderIndex"]), 3);
    let items = rows(&select("SongSetItem", &["setID", "songID", "orderIndex", "transpose", "transposedKey"]), 5);
    let links = rows(&select("OSBookSong", &["bookID", "songID"]), 2);
    let books = rows(&select("OSBook", &["ID", "name", "deleted", "orderIndex"]), 4);
    imp.cut = cut.get();
    for r in &song_rows {
        let (id, title, byline, content, key, capo, tempo, transpose, deleted, loaned, usefile, filepath) =
            (&r[0], r[1].trim(), r[2].trim(), &r[3], r[4].trim(), r[5].trim(), r[6].trim(), r[7].trim(), &r[8], &r[9], &r[10], r[11].trim());
        if flag(deleted) || flag(loaned) {
            continue;
        }
        let mut text = content.replace("\r\n", "\n");
        if (flag(usefile) || text.trim().is_empty()) && !filepath.is_empty() {
            // the file, by its path in the library folder (or under Songs/, or by its name)
            let name = filepath.rsplit('/').next().unwrap_or(filepath);
            let tail = filepath.find("Songs/").map(|i| &filepath[i..]).unwrap_or(filepath);
            let mut got = None;
            for path in [filepath.trim_start_matches('/'), tail, &format!("Songs/{name}")] {
                got = pdfs.get(path).cloned();
                if got.is_some() {
                    break;
                }
                let Some(data) = read(path) else { continue };
                if is_pdf(&data) {
                    let s = crate::pdftext::songs_from_pdf(&data).into_iter().next().unwrap_or_default();
                    pdfs.insert(path.to_string(), s.clone());
                    got = Some(s);
                } else if !is_zip(&data) {
                    got = Some(decode_text(&data).replace("\r\n", "\n"));
                }
                break;
            }
            match got {
                Some(s) if s.len() > keep => imp.left_out += 1,
                Some(s) if !s.is_empty() => {
                    keep -= s.len();
                    text = s;
                }
                _ => {}
            }
        }
        if title.is_empty() && text.trim().is_empty() {
            continue;
        }
        // OnSong text starts with the title (and artist); else write them in
        let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        if !has_title(&text) && !title.is_empty() && !first.eq_ignore_ascii_case(title) {
            let low = text.to_lowercase();
            let mut h = format!("{title}\n");
            if !byline.is_empty() {
                h += &format!("{byline}\n");
            }
            if !key.is_empty() && !low.contains("key:") {
                h += &format!("Key: {key}\n");
            }
            if flag(capo) && !low.contains("capo:") {
                h += &format!("Capo: {capo}\n");
            }
            if let Ok(t) = tempo.parse::<f64>() {
                if t > 0.0 && !low.contains("tempo:") {
                    h += &format!("Tempo: {}\n", t.round());
                }
            }
            h.push('\n');
            text = h + &text;
        }
        let i = imp.songs.len();
        imp.songs.push(crate::formats::import_text(&text));
        let shift = transpose.parse::<f64>().map(|t| t.round() as i32).unwrap_or(0);
        if shift != 0 {
            imp.shifts.push((i, shift));
        }
        ids.entry(id.clone()).or_insert_with(|| (i, key.to_string()));
    }
    // what is in each set and book; each is given once, also when two say they are the same
    let mut items_of: HashMap<&str, Vec<(usize, &Vec<String>)>> = HashMap::new();
    for (n, it) in items.iter().enumerate() {
        items_of.entry(&it[0]).or_default().push((n, it));
    }
    let mut links_of: HashMap<&str, Vec<&str>> = HashMap::new();
    for l in &links {
        links_of.entry(&l[0]).or_default().push(&l[1]);
    }
    // semitones between two keys, -5…6
    let steps = |from: &str, to: &str| -> i32 {
        let root = |k: &str| crate::chords::ChordInfo::from_name(k.trim()).map(|c| c.root);
        match (root(from), root(to)) {
            (Some(a), Some(b)) => {
                let d = (b - a).rem_euclid(12);
                if d > 6 {
                    d - 12
                } else {
                    d
                }
            }
            _ => 0,
        }
    };
    let order = |s: &str| s.parse::<f64>().unwrap_or(f64::MAX);
    // sets, in the order the person gave them
    sets.sort_by(|a, b| order(&a[2]).total_cmp(&order(&b[2])));
    for s in &sets {
        let name = s[1].trim();
        if name.is_empty() {
            continue;
        }
        let set_i = imp.sets.len();
        let mut list: Vec<(f64, usize, i32)> = Vec::new();
        for (n, it) in items_of.remove(s[0].as_str()).unwrap_or_default() {
            let Some((i, key)) = ids.get(&it[1]) else { continue };
            let shift = match it[3].trim().parse::<f64>() {
                Ok(t) => t.round() as i32,
                Err(_) if !it[4].trim().is_empty() && !key.is_empty() => steps(key, &it[4]),
                Err(_) => 0,
            };
            let at = it[2].parse::<f64>().unwrap_or(1e6 + n as f64);
            list.push((at, *i, shift));
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, i, k) in &list {
            if *k != 0 {
                imp.set_keys.push((set_i, *i, *k));
            }
        }
        imp.sets.push((name.to_string(), false, list.into_iter().map(|x| x.1).collect()));
    }
    // books: folders of songs
    for b in books {
        if b[1].trim().is_empty() || flag(&b[2]) {
            continue;
        }
        let mut seen = HashSet::new();
        let members = links_of.remove(b[0].as_str()).unwrap_or_default().into_iter().filter_map(|l| Some(ids.get(l)?.0)).filter(|i| seen.insert(*i)).collect();
        imp.sets.push((b[1].trim().to_string(), true, members));
    }
    Some(imp)
}

// ------------------------------------------------------------ OpenSong sets

fn attr(tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    loop {
        let i = from + tag[from..].find(name)?;
        from = i + name.len();
        let Some(v) = tag[from..].trim_start().strip_prefix('=').map(str::trim_start) else { continue };
        let quote = v.chars().next().filter(|q| ['"', '\''].contains(q));
        if let (Some(q), true) = (quote, tag[..i].ends_with(char::is_whitespace)) {
            return Some(crate::formats::unescape(v[1..].split(q).next()?));
        }
    }
}

/// An OpenSong set file: its name and the titles of its songs, in order.
pub fn opensong_set(t: &str) -> Option<(String, Vec<String>)> {
    let i = t.find("<set")?;
    let head_end = t[i..].find('>')? + i;
    let name = attr(&t[i..=head_end], "name").unwrap_or_default();
    let mut titles = Vec::new();
    let mut rest = &t[head_end..];
    while let Some(k) = rest.find("<slide_group") {
        let Some(end) = rest[k..].find('>').map(|e| e + k) else { break };
        let tag = &rest[k..=end];
        if attr(tag, "type").as_deref() == Some("song") {
            if let Some(n) = attr(tag, "name") {
                titles.push(n);
            }
        }
        rest = &rest[end..];
    }
    (!name.is_empty() || !titles.is_empty()).then_some((name, titles))
}

#[cfg(test)]
#[path = "importer_formats_tests.rs"]
mod formats_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    pub(super) fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (n, t) in files {
                z.start_file(*n, opt).unwrap();
                z.write_all(t.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn untitled_file_takes_its_name() {
        let title = |file: &str, text: &str| crate::song::parse(&from_bytes(file, text.as_bytes()).songs[0]).meta.title;
        assert_eq!(title("As_Rosas.txt", "[C]Olá [G]mundo\n"), "As Rosas");
        assert_eq!(title("outro.cho", "{title: Certo}\n[C]Olá\n"), "Certo");
        assert_ne!(title("1000023.txt", "[C]Olá [G]mundo\n"), "1000023");
    }

    #[test]
    fn songbookpro_package_gives_songs_and_sets() {
        let data = r#"1.0
{"songs":[
 {"Id":11,"name":"Hino A","author":"Autor A","key":"G","Capo":2,"tempo":"80","timeSig":"3/4","content":"{c: Intro}\n[G]Santo, [D]santo\n"},
 {"Id":12,"name":"Hino B","author":"","subTitle":"Trad.","key":3,"content":"[C]Glória\n","Deleted":false},
 {"Id":13,"name":"Apagado","content":"x","Deleted":true}
],
"sets":[{"name":"Domingo","contents":[{"SongId":12},{"SongId":11}]}],
"folders":[{"name":"Coro","songs":[11]}]}"#;
        let imp = from_bytes("Backup.sbpbackup", &zip_of(&[("dataFile.txt", data), ("dataFile.hash", "x")]));
        assert_eq!(imp.songs.len(), 2, "{imp:#?}");
        let a = crate::song::parse(&imp.songs[0]);
        assert_eq!((a.meta.title.as_str(), a.meta.artist.as_str()), ("Hino A", "Autor A"));
        assert_eq!(a.meta.key.as_deref(), Some("G"));
        assert_eq!(a.meta.capo, Some(2));
        assert_eq!(a.meta.time, Some((3, 4)));
        assert!(imp.songs[0].contains("[G]Santo, [D]santo"));
        let b = crate::song::parse(&imp.songs[1]);
        assert_eq!(b.meta.artist, "Trad.");
        assert_eq!(b.meta.key.as_deref(), Some("C"), "key 3 = C (semitones above A)");
        assert_eq!(imp.sets, vec![("Domingo".to_string(), false, vec![1, 0]), ("Coro".to_string(), true, vec![0])]);
    }

    #[test]
    fn songbookpro_sets_as_a_link_table() {
        let data = r#"{"data":{"songs":[{"Id":"a","name":"Um","content":"[C]x"},{"Id":"b","name":"Dois","content":"[G]y"}],
            "sets":[{"Id":7,"name":"Missa"}],
            "setSongs":[{"SetId":7,"SongId":"a","Order":2},{"SetId":7,"SongId":"b","Order":1}]}}"#;
        let imp = from_text(data);
        assert_eq!(imp.songs.len(), 2);
        assert_eq!(imp.sets, vec![("Missa".to_string(), false, vec![1, 0])]);
    }

    #[test]
    fn songbookpro_real_layout() {
        // the layout of a SongbookPro 26 backup, with made-up songs
        let data = r#"1.0
{"songs":[
 {"Id":4,"author":"Banda A","Capo":0,"content":"Intro\n\n[Bm]   Ah [D]ah\n\nPrimeira Parte\n\nUma [Em7]linha\n\nRefrão\n\n[G]Canta","key":5,"KeyShift":11,"name":"Canção Um","subTitle":"","Deleted":false,"timeSig":"","TempoInt":96,"_tags":"[\"rock\"]","NotesText":"Entrar devagar","_folders":"[2]","Duration":200},
 {"Id":6,"author":"Banda B","Capo":2,"content":"{c: Verse}\n[C]Dó ré [G]mi","key":3,"KeyShift":0,"name":"Canção Dois","subTitle":"","Deleted":false,"timeSig":"","TempoInt":0,"_tags":"[]","NotesText":"","_folders":"[]","Duration":0},
 {"Id":7,"author":"","Capo":0,"content":"[D]x","key":0,"KeyShift":0,"name":"Sem Tom","subTitle":"(Medley)","Deleted":false,"timeSig":"","TempoInt":0,"_tags":"[]","NotesText":"","_folders":"[2,6]","Duration":0}
],
"sets":[{"details":{"Id":28,"name":"Concerto","Deleted":0},"contents":[
  {"Id":786,"Order":1,"SetId":28,"SongId":4,"keyOfset":2,"Deleted":0,"ItemType":1},
  {"Id":785,"Order":0,"SetId":28,"SongId":6,"keyOfset":0,"Deleted":0,"ItemType":1},
  {"Id":787,"Order":2,"SetId":28,"SongId":99,"keyOfset":0,"Deleted":0,"ItemType":1}]}],
"folders":[{"Id":2,"Name":"Banda","Order":0,"Deleted":0},{"Id":6,"Name":"Outra","Order":0,"Deleted":0}]}"#;
        let imp = songbookpro_json(data).unwrap();
        assert_eq!(imp.songs.len(), 3);
        let a = crate::song::parse(&imp.songs[0]);
        assert_eq!(a.meta.key.as_deref(), Some("Bm"), "key 5 with a Bm first chord");
        assert!(imp.songs[0].contains("Intro:") && imp.songs[0].contains("Primeira Parte:") && imp.songs[0].contains("Refrão:"), "{}", imp.songs[0]);
        assert!(imp.songs[1].contains("Verse:") && !imp.songs[1].contains("{c"), "{}", imp.songs[1]);
        assert!(imp.songs[0].contains("Tempo: 96") && imp.songs[0].contains("Keywords: rock") && imp.songs[0].contains("Duration: 3:20"));
        assert_eq!(crate::song::parse(&imp.songs[1]).meta.key.as_deref(), Some("C"));
        assert_eq!(crate::song::parse(&imp.songs[2]).meta.key, None, "0 that doesn't match: unset");
        assert_eq!(crate::song::parse(&imp.songs[2]).meta.artist, "(Medley)");
        assert_eq!(imp.shifts, vec![(0, -1)]);
        assert_eq!(imp.notes, vec![(0, "Entrar devagar".to_string())]);
        assert_eq!(imp.sets, vec![("Concerto".to_string(), false, vec![1, 0]), ("Banda".to_string(), true, vec![0, 2]), ("Outra".to_string(), true, vec![2])]);
        assert_eq!(imp.set_keys, vec![(0, 0, 2)]);
        // into a library: transpose, notes and the set's key
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        let mut lib = crate::library::Library::default();
        let (ids, sets) = lib.add_imported(imp);
        assert_eq!(sets, 3);
        assert_eq!(lib.song(ids[0]).unwrap().transpose, -1);
        assert_eq!(lib.song(ids[0]).unwrap().notes, "Entrar devagar");
        let set = lib.sets.iter().find(|s| s.name == "Concerto").unwrap();
        assert_eq!(set.keys.get(&ids[0]), Some(&2));
    }

    /// A ZIP of ZIPs cannot unpack more than one alone, nor go on for ever.
    #[test]
    fn packages_inside_packages_share_one_limit() {
        let song = |t: &str| format!("{{t: {t}}}\n{}", "la la\n".repeat(2000));
        let pack = |files: &[(&str, &[u8])]| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (n, data) in files {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        let one = |t: &str| pack(&[("a.cho", song(t).as_bytes())]);
        let all = pack(&[("1.zip", &one("Um")), ("2.zip", &one("Dois")), ("3.zip", &one("Três"))]);
        assert_eq!(from_zip(&all).songs.len(), 3);
        // room for two of them (each about 12 KB, and its own ZIP)
        let mut left = 30_000;
        assert_eq!(unzip(&all, &mut left, 2).songs.len(), 2);
        assert!(left < 6_000, "{left}");
        // a file that says it is small is still counted by what it has
        let mut lying = one("Um");
        let at = lying.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        lying[at + 24..at + 28].copy_from_slice(&10u32.to_le_bytes());
        let mut left = 5_000;
        assert_eq!((unzip(&lying, &mut left, 2).songs.len(), left), (0, 0));
        // two packages deep, and no more
        let two = pack(&[("b.zip", &pack(&[("a.zip", &one("Um"))]))]);
        assert_eq!(from_zip(&two).songs.len(), 1);
        assert_eq!(from_zip(&pack(&[("c.zip", &two)])).songs.len(), 0);
    }

    /// `PALCO_SBP=backup.sbpbackup cargo test --lib real_songbookpro -- --ignored --nocapture`
    /// An OnSong library database like the app's own (2026.4 schema, the columns used).
    pub(super) fn onsong_db() -> Vec<u8> {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE Song (ID TEXT PRIMARY KEY, title TEXT, byline TEXT, content TEXT, key TEXT, transposedKey TEXT,
                capo INTEGER, tempo REAL, transpose INTEGER, deleted INTEGER, loaned INTEGER, usefile INTEGER, filepath TEXT, notes TEXT);
             CREATE TABLE SongSet (ID TEXT PRIMARY KEY, title TEXT, archived INTEGER, orderIndex INTEGER);
             CREATE TABLE SongSetItem (setID TEXT, songID TEXT, orderIndex INTEGER, transpose TEXT, transposedKey TEXT);
             CREATE TABLE OSBook (ID TEXT PRIMARY KEY, name TEXT, deleted INTEGER);
             CREATE TABLE OSBookSong (ID TEXT PRIMARY KEY, bookID TEXT, songID TEXT);
             INSERT INTO Song VALUES ('a', 'Hino A', 'Autor A', 'Hino A\nAutor A\nKey: G\n\nVerso 1:\n[G]Santo, [D]santo\n', 'G', 'G', 0, 80, 0, 0, 0, 0, NULL, '{}');
             INSERT INTO Song VALUES ('b', 'Hino B', 'Trad.', '[C]Glória\n', 'C', 'C', 2, 96.0, 2, 0, 0, 0, NULL, '{}');
             INSERT INTO Song VALUES ('c', 'Do ficheiro', '', '', NULL, NULL, NULL, NULL, 0, 0, 0, 1, 'Songs/do_ficheiro/Do ficheiro.onsong', NULL);
             INSERT INTO Song VALUES ('d', 'No lixo', '', 'x', NULL, NULL, NULL, NULL, 0, 1, 0, 0, NULL, NULL);
             INSERT INTO Song VALUES ('t', 'Modelo', '', 'Modelo\n', NULL, NULL, NULL, NULL, 0, 0, 3, 0, NULL, NULL);
             INSERT INTO SongSet VALUES ('s2', 'Ensaio', 0, 1);
             INSERT INTO SongSet VALUES ('s1', 'Domingo', NULL, 0);
             INSERT INTO SongSetItem VALUES ('s1', 'c', 2, '', NULL);
             INSERT INTO SongSetItem VALUES ('s1', 'b', 0, '', NULL);
             INSERT INTO SongSetItem VALUES ('s1', 'a', 1, '', 'A');
             INSERT INTO SongSetItem VALUES ('s1', 'd', 3, '', NULL);
             INSERT INTO SongSetItem VALUES ('s2', 'a', 0, '-2', NULL);
             INSERT INTO OSBook VALUES ('k', 'Coro', 0);
             INSERT INTO OSBookSong VALUES ('x', 'k', 'b');",
        )
        .unwrap();
        c.serialize("main").unwrap().to_vec()
    }

    #[test]
    fn onsong_backup_gives_songs_and_sets() {
        let db = onsong_db();
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default();
            z.start_file("OnSong.sqlite3", opt).unwrap();
            z.write_all(&db).unwrap();
            z.start_file("Songs/do_ficheiro/Do ficheiro.onsong", opt).unwrap();
            z.write_all("Do ficheiro\nAutor C\n\n[E]Linha\n".as_bytes()).unwrap();
            // the copy of a song's text OnSong keeps beside the database is not a second song
            z.start_file("Songs/hino_a/Hino A.onsong", opt).unwrap();
            z.write_all("Hino A\n\n[G]Santo\n".as_bytes()).unwrap();
            z.start_file("OnSong.preferences", opt).unwrap();
            z.write_all(b"<plist/>").unwrap();
            z.finish().unwrap();
        }
        let all = buf.into_inner();
        // what does not fit is said, not passed over; room is ten times what other packages get
        let mut left = (db.len() as u64 + 10) / 10;
        let short = unzip(&all, &mut left, DEEPEST);
        assert_eq!((short.songs.len(), short.left_out, short.songs[2].contains("Linha")), (3, 1, false));
        assert_eq!(unzip(&all, &mut (db.len() as u64 / 10 + 100), DEEPEST).left_out, 0);
        // but not to packages inside another
        assert!(unzip(&all, &mut (db.len() as u64 / 10 + 100), 1).songs.len() < 3);
        let imp = from_bytes("Library.backup", &all);
        assert_eq!(imp.left_out, 0);
        assert_eq!(imp.songs.len(), 3, "{imp:#?}");
        let titles: Vec<String> = imp.songs.iter().map(|t| crate::song::parse(t).meta.title).collect();
        assert_eq!(titles, ["Hino A", "Hino B", "Do ficheiro"]);
        // a song without its title in the text gets it, with the artist, capo and tempo
        let b = crate::song::parse(&imp.songs[1]);
        assert_eq!((b.meta.artist.as_str(), b.meta.capo), ("Trad.", Some(2)));
        assert!(imp.songs[1].contains("[C]Glória"));
        assert!(imp.songs[2].contains("[E]Linha"));
        assert_eq!(imp.shifts, vec![(1, 2)]);
        // sets in their order, songs in theirs; the key of a song in a set
        assert_eq!(imp.sets, vec![("Domingo".to_string(), false, vec![1, 0, 2]), ("Ensaio".to_string(), false, vec![0]), ("Coro".to_string(), true, vec![1])]);
        assert_eq!(imp.set_keys, vec![(0, 0, 2), (1, 0, -2)]);
    }

    /// A database from anybody: a table that is a query without end is not asked.
    #[test]
    fn an_onsong_database_that_never_ends_is_refused() {
        let made = |sql: &str| {
            let mut c = rusqlite::Connection::open_in_memory().unwrap();
            c.execute_batch(sql).unwrap();
            c.serialize("main").unwrap().to_vec()
        };
        let songs = |db: Vec<u8>| onsong_database(db, &mut |_| None).map_or(0, |i| i.songs.len());
        let t = std::time::Instant::now();
        assert_eq!(songs(made("CREATE VIEW Song AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i AS ID, 'x' AS title, 'la' AS content FROM n;")), 0);
        assert!(t.elapsed().as_secs_f32() < 2.0, "{:?}", t.elapsed());
        // and one that takes too long is cut, which is said
        let many = made("CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 20000) INSERT INTO Song SELECT i, 'x' || i, 'la' FROM n;");
        let short = onsong_within(std::time::Duration::ZERO, many.clone(), &mut |_| None).unwrap();
        assert!(short.cut && short.songs.len() < 20_000);
        let whole = onsong_database(many, &mut |_| None).unwrap();
        assert!(!whole.cut && whole.songs.len() == 20_000);
        assert_eq!(songs(made("CREATE TABLE song (ID TEXT, title TEXT, content TEXT); INSERT INTO song VALUES ('a', 'Um', 'la');")), 1);
    }

    /// Small files from anybody that used to hold the app or its memory.
    #[test]
    fn hostile_onsong_databases_are_read_at_once() {
        let made = |sql: &str| {
            let mut c = rusqlite::Connection::open_in_memory().unwrap();
            c.execute_batch(sql).unwrap();
            c.serialize("main").unwrap().to_vec()
        };
        let many = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 5000)";
        let t = std::time::Instant::now();
        // hundreds of sets that say they are the same one, and items of the last song
        let db = made(&format!(
            "CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); {many} INSERT INTO Song SELECT i, 'x', 'la' FROM n;
             CREATE TABLE SongSet (ID TEXT, title TEXT); {many} INSERT INTO SongSet SELECT 's', 'x' FROM n LIMIT 300;
             CREATE TABLE SongSetItem (setID TEXT, songID TEXT); {many} INSERT INTO SongSetItem SELECT 's', '5000' FROM n;"
        ));
        let imp = onsong_database(db, &mut |_| None).unwrap();
        assert_eq!((imp.sets.len(), imp.sets.iter().map(|s| s.2.len()).sum::<usize>()), (300, 5000));
        // a table of another kind, however it is written
        let db = made("CREATE TABLE v (ID TEXT, title TEXT, content TEXT); CREATE  VIRTUAL TABLE Song USING fts5(ID, title, content, content='v', content_rowid='rowid'); INSERT INTO v VALUES ('a', 'Um', 'la');");
        assert!(onsong_database(db, &mut |_| None).unwrap().songs.is_empty());
        assert!(t.elapsed().as_secs_f32() < 4.0, "{:?}", t.elapsed());
        // the same big file for many songs
        let db = made("CREATE TABLE Song (ID TEXT, title TEXT, usefile INTEGER, filepath TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 12) INSERT INTO Song SELECT i, 'x', 1, 'Songs/a.txt' FROM n;");
        let imp = onsong_database(db, &mut |_| Some(vec![b'a'; 30 << 20])).unwrap();
        assert_eq!((imp.songs.len(), imp.left_out), (12, 9));
    }

    /// Views nobody asks for, each reading the one before twice.
    #[test]
    fn an_onsong_database_full_of_views_does_not_hold_the_app() {
        let views: String = (1..=16).map(|i| format!("CREATE VIEW v{i} AS SELECT a.x FROM v{0} a, v{0} b;", i - 1)).collect();
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(&format!("CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); INSERT INTO Song VALUES ('a', 'Um', 'la'); CREATE TABLE v0 (x); {views}")).unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let t = std::time::Instant::now();
        assert_eq!(onsong_database(db, &mut |_| None).unwrap().songs.len(), 1);
        assert!(t.elapsed().as_secs_f32() < 1.0, "{:?}", t.elapsed());
    }

    /// Another table's inner workings, made slow, and a plain name over a table of another kind.
    #[test]
    fn an_onsong_database_does_not_run_what_is_not_a_song() {
        let songs = "CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); INSERT INTO Song VALUES ('a', 'Um', 'la');";
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(&format!(
            "{songs} CREATE VIRTUAL TABLE z USING fts5(x); CREATE TABLE big (t TEXT);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 3000) INSERT INTO big SELECT hex(zeroblob(2000)) FROM n;
             PRAGMA writable_schema = ON;
             UPDATE sqlite_master SET type = 'view', rootpage = 0, sql = 'CREATE VIEW z_config AS SELECT a.t AS k, 1 AS v FROM big a, big b WHERE a.t || b.t LIKE ''%0%0%0%0%0%0%0%1''' WHERE name = 'z_config';"
        ))
        .unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let t = std::time::Instant::now();
        assert_eq!(onsong_database(db, &mut |_| None).unwrap().songs.len(), 1);
        assert!(t.elapsed().as_secs_f32() < 1.0, "{:?}", t.elapsed());
        // a plain table's row, with Song itself made by another
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE VIRTUAL TABLE Song USING fts5(ID, title, content); INSERT INTO Song VALUES ('a', 'Um', 'la'); CREATE TABLE other (x);
             PRAGMA writable_schema = ON;
             UPDATE sqlite_master SET name = 'other' WHERE name = 'Song'; UPDATE sqlite_master SET name = 'Song', tbl_name = 'Song' WHERE sql LIKE 'CREATE TABLE other%';",
        )
        .unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        assert!(onsong_database(db, &mut |_| None).is_none_or(|i| i.songs.is_empty()));
    }

    /// One slow PDF under many names is read once.
    #[test]
    fn an_onsong_file_reached_by_many_paths_is_read_once() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE Song (ID TEXT, title TEXT, usefile INTEGER, filepath TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 50) INSERT INTO Song SELECT i, 'x', 1, 'a' || i || '/Songs/a.pdf' FROM n;").unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let mut reads = 0;
        let imp = onsong_database(db, &mut |p| {
            (p == "Songs/a.pdf").then(|| {
                reads += 1;
                b"%PDF-1.4 nada".to_vec()
            })
        });
        assert_eq!((imp.unwrap().songs.len(), reads), (50, 1));
    }

    #[test]
    fn an_opensong_set_cut_in_the_middle_is_read_so_far() {
        assert_eq!(opensong_set("<set name=\"a\"><slide_group type=\"song\" name=\"Um\"/><slide_group é"), Some(("a".into(), vec!["Um".into()])));
    }

    /// Reading hundreds of PDFs takes longer than the database may: the sets come all the same.
    #[test]
    fn slow_files_do_not_cost_an_onsong_backup_its_sets() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE Song (ID TEXT, title TEXT, usefile INTEGER, filepath TEXT); INSERT INTO Song VALUES ('a', 'Um', 1, 'Songs/um.txt');
             CREATE TABLE SongSet (ID TEXT, title TEXT, orderIndex INTEGER); INSERT INTO SongSet VALUES ('s', 'Domingo', 0);
             CREATE TABLE SongSetItem (setID TEXT, songID TEXT, orderIndex INTEGER);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 4000) INSERT INTO SongSetItem SELECT 's', 'a', i FROM n;",
        )
        .unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let time = std::time::Duration::from_millis(700);
        let imp = onsong_within(time, db, &mut |_| {
            std::thread::sleep(time);
            Some(b"Um\n\n[C]la\n".to_vec())
        })
        .unwrap();
        assert_eq!((imp.sets[0].2.len(), imp.cut), (4000, false));
    }

    /// PALCO_ONSONG_BACKUP=<a .backup file>
    #[test]
    #[ignore]
    fn real_onsong_backup() {
        let p = std::env::var("PALCO_ONSONG_BACKUP").unwrap();
        let imp = from_bytes(&p, &std::fs::read(&p).unwrap());
        for t in &imp.songs {
            let s = crate::song::parse(t);
            println!("song: {} / {} / key {:?} / {} lines", s.meta.title, s.meta.artist, s.meta.key, t.lines().count());
        }
        for (n, f, ids) in &imp.sets {
            println!("{} {n}: {ids:?}", if *f { "folder" } else { "set" });
        }
        println!("keys in sets {:?}, shifts {:?}", imp.set_keys, imp.shifts);
        assert!(!imp.songs.is_empty());
    }

    #[test]
    #[ignore]
    fn real_songbookpro_backup() {
        let p = std::env::var("PALCO_SBP").expect("PALCO_SBP");
        let imp = from_bytes("x.sbpbackup", &std::fs::read(p).unwrap());
        let keyed = imp.songs.iter().filter(|t| crate::song::parse(t).meta.key.is_some()).count();
        let sectioned = imp.songs.iter().filter(|t| crate::song::parse(t).blocks.iter().any(|b| matches!(b, crate::song::Block::Section(_)))).count();
        eprintln!("songs {} with key {keyed} with sections {sectioned} shifts {} notes {} set keys {}", imp.songs.len(), imp.shifts.len(), imp.notes.len(), imp.set_keys.len());
        for (n, f, m) in &imp.sets {
            eprintln!("{} {n}: {} songs", if *f { "folder" } else { "set" }, m.len());
        }
        if let Ok(i) = std::env::var("PALCO_SBP_SHOW").map(|v| v.parse::<usize>().unwrap_or(0)) {
            eprintln!("-----\n{}", imp.songs[i]);
        }
    }

    #[test]
    fn chordpro_file_with_several_songs() {
        let t = "{title: Um}\n{artist: X}\n[C]Lá\n{new_song}\n{title: Dois}\n[G]Ré\n{t: Três}\n[D]Mi\n";
        let imp = from_text(t);
        assert_eq!(imp.songs.len(), 3);
        assert_eq!(crate::song::parse(&imp.songs[1]).meta.title, "Dois");
        assert_eq!(crate::song::parse(&imp.songs[2]).meta.title, "Três");
    }

    #[test]
    fn opensong_backup_with_songs_and_a_set() {
        let song = "<?xml version=\"1.0\"?><song><title>Luz</title><author>Ana</author><key>D</key><lyrics>[V]\n.D      A\n Vem a luz\n</lyrics></song>";
        let set = "<?xml version=\"1.0\"?><set name=\"Ensaio\"><slide_groups><slide_group name=\"Luz\" type=\"song\" path=\"\"/><slide_group name=\"Aviso\" type=\"custom\"/></slide_groups></set>";
        let imp = from_bytes("backup.osb", &zip_of(&[("OpenSong/Songs/Luz", song), ("OpenSong/Sets/Ensaio", set), ("OpenSong/Settings/x.png", "png")]));
        assert_eq!(imp.songs.len(), 1);
        assert_eq!(crate::song::parse(&imp.songs[0]).meta.title, "Luz");
        assert_eq!(imp.sets_by_title, vec![("Ensaio".to_string(), vec!["Luz".to_string()])]);
    }

    #[test]
    fn text_encodings() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFCan\xC3\xA7\xC3\xA3o"), "Canção");
        assert_eq!(decode_text(b"Can\xe7\xe3o"), "Canção");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'O', 0, b'l', 0, 0xE1, 0]), "Olá");
    }
}
