//! Songs from other apps' files:
//! - SongbookPro `.sbp` / `.sbpbackup` (a ZIP with `dataFile.txt`: a version line and a
//!   JSON object with `songs` — `name`, `author`, `subTitle`, `key`, `Capo`, `tempo`,
//!   `timeSig`, `copyright`, `content` in ChordPro — plus `sets` and `folders`);
//! - ChordPro (`.cho`, `.chordpro`, `.chopro`, `.pro`, `.crd`), several songs in one file
//!   split at `{new_song}` / `{ns}`;
//! - OnSong text (`.onsong`), OpenSong songs and sets, and backups of any of these packed
//!   in a ZIP (`.zip`, OpenSong `.osb`, OnSong `.backup` when it holds song files);
//! - PDF chord charts (see `pdftext`).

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
}

impl Imported {
    fn append(&mut self, other: Imported) {
        let base = self.songs.len();
        self.songs.extend(other.songs);
        for (n, f, ids) in other.sets {
            self.sets.push((n, f, ids.into_iter().map(|i| i + base).collect()));
        }
        self.sets_by_title.extend(other.sets_by_title);
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty() && self.sets.is_empty() && self.sets_by_title.is_empty()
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

/// Text from bytes: UTF-8 (with or without BOM), UTF-16 with BOM, else Latin-1.
pub fn decode_text(b: &[u8]) -> String {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let units: Vec<u16> = b[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        return String::from_utf16_lossy(&units);
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| c as char).collect(),
    }
}

/// ChordPro files can hold several songs, separated by `{new_song}` or `{ns}`.
pub fn split_chordpro(t: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in t.lines() {
        let l = line.trim().to_lowercase();
        let l = l.replace(' ', "");
        if l == "{new_song}" || l == "{ns}" {
            out.push(String::new());
            continue;
        }
        // a second {title:} also starts a new song
        if (l.starts_with("{title:") || l.starts_with("{t:")) && out.last().map(|s| has_title(s)).unwrap_or(false) {
            out.push(String::new());
        }
        let last = out.last_mut().unwrap();
        last.push_str(line);
        last.push('\n');
    }
    out.into_iter().filter(|s| !s.trim().is_empty()).collect()
}

fn has_title(s: &str) -> bool {
    s.lines().any(|l| {
        let l = l.trim().to_lowercase().replace(' ', "");
        l.starts_with("{title:") || l.starts_with("{t:")
    })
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
    for s in split_chordpro(t) {
        imp.songs.push(crate::formats::import_text(&s));
    }
    imp
}

/// Any file picked to import (by its bytes). PDFs give their chord charts (none when
/// the PDF is a scan or music notation).
pub fn from_bytes(name: &str, bytes: &[u8]) -> Imported {
    if is_zip(bytes) {
        return from_zip(bytes);
    }
    if is_pdf(bytes) {
        let mut imp = Imported::default();
        imp.songs = crate::pdftext::songs_from_pdf(bytes);
        return imp;
    }
    let _ = name;
    from_text(&decode_text(bytes))
}

/// The songs and sets inside a ZIP package (SongbookPro, OpenSong backup, a folder of song files).
pub fn from_zip(bytes: &[u8]) -> Imported {
    let mut imp = Imported::default();
    let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { return imp };
    let mut total: u64 = 0;
    let mut sets_later = Vec::new();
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
        // no more than 40 MB per file and 300 MB in all
        if f.size() > 40 << 20 || total + f.size() > 300 << 20 {
            continue;
        }
        total += f.size();
        let mut data = Vec::new();
        if f.by_ref().take(40 << 20).read_to_end(&mut data).is_err() {
            continue;
        }
        let file = low.rsplit('/').next().unwrap_or(&low).to_string();
        let ext = file.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default();
        if file == "datafile.txt" {
            if let Some(s) = songbookpro_json(&decode_text(&data)) {
                imp.append(s);
            }
            continue;
        }
        if ext == "pdf" {
            imp.songs.extend(crate::pdftext::songs_from_pdf(&data));
            continue;
        }
        if is_zip(&data) && ZIP_EXT.contains(&ext.as_str()) {
            imp.append(from_zip(&data));
            continue;
        }
        let in_songs_folder = low.contains("songs/") || low.contains("sets/");
        if TEXT_EXT.contains(&ext.as_str()) || (ext.is_empty() && in_songs_folder) || (!file.contains('.') && in_songs_folder) {
            let t = decode_text(&data);
            if ext.is_empty() && !crate::formats::is_opensong(&t) && opensong_set(&t).is_none() {
                continue;
            }
            if ext == "xml" && !crate::formats::is_opensong(&t) && opensong_set(&t).is_none() {
                continue;
            }
            let got = from_text(&t);
            if !got.sets_by_title.is_empty() {
                sets_later.extend(got.sets_by_title);
            } else {
                imp.append(got);
            }
        }
    }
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
    // song id -> index
    let mut ids: Vec<(String, usize)> = Vec::new();
    for s in songs {
        let Some(s) = s.as_object() else { continue };
        let deleted = matches!(field(s, &["Deleted", "deleted"]), Some(Value::Bool(true))) || matches!(field(s, &["Deleted"]), Some(Value::Number(n)) if n.as_i64() == Some(1));
        if deleted {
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
        let text = if has_title(&content) {
            content
        } else {
            let mut h = format!("{}\n", if title.is_empty() { crate::i18n::tr("Sem título") } else { &title });
            if !artist.is_empty() {
                h += &artist;
                h.push('\n');
            }
            let lowc = content.to_lowercase();
            let key = text_of(field(s, &["key"]));
            // the key only when written as a note name (numbers are an internal index)
            if !key.is_empty() && key.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) && !lowc.contains("{key") {
                h += &format!("Key: {key}\n");
            }
            let capo = text_of(field(s, &["capo"]));
            if !capo.is_empty() && capo != "0" && !lowc.contains("{capo") {
                h += &format!("Capo: {capo}\n");
            }
            let tempo = text_of(field(s, &["tempo", "bpm"]));
            if !tempo.is_empty() && tempo != "0" && !lowc.contains("{tempo") {
                h += &format!("Tempo: {tempo}\n");
            }
            let time = text_of(field(s, &["timeSig", "time"]));
            if time.contains('/') && !lowc.contains("{time") {
                h += &format!("Time: {time}\n");
            }
            let copy = text_of(field(s, &["copyright"]));
            if !copy.is_empty() {
                h += &format!("Copyright: {copy}\n");
            }
            h.push('\n');
            h + &content
        };
        let id = text_of(field(s, &["Id", "id", "songId", "uuid"]));
        if !id.is_empty() {
            ids.push((id, imp.songs.len()));
        }
        imp.songs.push(crate::formats::import_text(&text));
    }
    // sets and folders: lists of song ids (or of objects holding one), or a separate
    // table of links { set or folder id, song id, order }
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
    for (key, folder) in [("sets", false), ("folders", true)] {
        let Some(list) = field(o, &[key]).and_then(|v| v.as_array()) else { continue };
        for set in list {
            let Some(set) = set.as_object() else { continue };
            let name = text_of(field(set, &["name", "title"]));
            if name.is_empty() {
                continue;
            }
            if matches!(field(set, &["Deleted", "deleted"]), Some(Value::Bool(true))) {
                continue;
            }
            let mut members = Vec::new();
            let own = text_of(field(set, &["Id", "id"]));
            for (kind, owner, song, _) in &links {
                if kind == key && !own.is_empty() && *owner == own {
                    if let Some((_, i)) = ids.iter().find(|(k, _)| k == song) {
                        members.push(*i);
                    }
                }
            }
            for (_, v) in set.iter() {
                let Some(arr) = v.as_array() else { continue };
                for item in arr {
                    let id = match item {
                        Value::Object(m) => m.iter().find(|(k, _)| k.to_lowercase().contains("id")).map(|(_, v)| text_of(Some(v))).unwrap_or_default(),
                        other => text_of(Some(other)),
                    };
                    if let Some((_, i)) = ids.iter().find(|(k, _)| *k == id) {
                        members.push(*i);
                    }
                }
            }
            imp.sets.push((name, folder, members));
        }
    }
    Some(imp)
}

// ------------------------------------------------------------ OpenSong sets

fn attr(tag: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=\"");
    let i = tag.find(&pat)? + pat.len();
    let j = tag[i..].find('"')? + i;
    Some(unescape_xml(&tag[i..j]))
}

fn unescape_xml(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// An OpenSong set file: its name and the titles of its songs, in order.
pub fn opensong_set(t: &str) -> Option<(String, Vec<String>)> {
    let i = t.find("<set")?;
    let head_end = t[i..].find('>')? + i;
    let name = attr(&t[i..=head_end], "name").unwrap_or_default();
    let mut titles = Vec::new();
    let mut rest = &t[head_end..];
    while let Some(k) = rest.find("<slide_group") {
        let end = rest[k..].find('>').map(|e| e + k).unwrap_or(rest.len() - 1);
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
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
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
        assert_eq!(b.meta.key, None, "a numeric key is not guessed");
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
