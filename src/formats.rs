//! Song files from other apps and the "set package" (a set with its songs in
//! one file). OpenSong keeps each song as a small XML file (title, author,
//! key, lyrics with "." chord lines, " " lyric lines, "[V1]" sections and ";"
//! comments); OpenSong also shares sets "with their songs" (set bundles).

use crate::library::{Library, SongSet};
use crate::song::{self, Song};
use serde::{Deserialize, Serialize};

/// Does this text look like an OpenSong song file?
pub fn is_opensong(t: &str) -> bool {
    let head: String = t.chars().take(400).collect();
    head.contains("<song") && t.contains("<lyrics")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Text inside `<tag ...>...</tag>` (first one), unescaped.
fn tag(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(i) = xml[from..].find(&open) {
        let start = from + i;
        let after = &xml[start + open.len()..];
        // must be the whole tag name
        if !after.starts_with(['>', ' ', '/', '\t', '\n', '\r']) {
            from = start + open.len();
            continue;
        }
        let gt = after.find('>')?;
        if after[..gt].ends_with('/') {
            return Some(String::new());
        }
        let body = &after[gt + 1..];
        let close = format!("</{name}>");
        let end = body.find(&close)?;
        let raw = body[..end].trim_matches(['\n', '\r']);
        let raw = raw.strip_prefix("<![CDATA[").and_then(|r| r.strip_suffix("]]>")).unwrap_or(raw);
        return Some(unescape(raw));
    }
    None
}

/// OpenSong section code -> section name ("V1" -> "Verse 1", "C" -> "Chorus").
fn section_name(code: &str) -> String {
    let code = code.trim();
    let (letters, num): (String, String) = (code.chars().filter(|c| !c.is_ascii_digit()).collect(), code.chars().filter(|c| c.is_ascii_digit()).collect());
    let base = match letters.to_uppercase().as_str() {
        "V" => "Verse",
        "C" => "Chorus",
        "B" => "Bridge",
        "P" | "PC" => "Pre-Chorus",
        "T" => "Tag",
        "I" => "Intro",
        "O" | "E" => "Outro",
        _ => return code.to_string(),
    };
    if num.is_empty() {
        base.to_string()
    } else {
        format!("{base} {num}")
    }
}

/// An OpenSong song file as this app's text (title, artist, metadata lines, sections,
/// chords placed inside the lyrics).
pub fn opensong_to_text(xml: &str) -> Option<String> {
    let lyrics = tag(xml, "lyrics")?;
    let title = tag(xml, "title").unwrap_or_default();
    let mut out = format!("{}\n{}\n", title.trim(), tag(xml, "author").unwrap_or_default().trim());
    for (t, label) in [("key", "Key"), ("tempo", "Tempo"), ("time_sig", "Time"), ("capo", "Capo"), ("ccli", "CCLI"), ("copyright", "Copyright"), ("hymn_number", "Number")] {
        if let Some(v) = tag(xml, t).map(|v| v.trim().to_string()).filter(|v| !v.is_empty() && v != "0") {
            out += &format!("{label}: {v}\n");
        }
    }
    let theme = tag(xml, "theme").unwrap_or_default();
    let tags: Vec<&str> = theme.split([';', ',']).map(str::trim).filter(|s| !s.is_empty()).collect();
    if !tags.is_empty() {
        out += &format!("Keywords: {}\n", tags.join(", "));
    }
    if let Some(p) = tag(xml, "presentation").map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) {
        // "P" is the pre-chorus in OpenSong; "PC" keeps it apart from the bridge
        let flow: Vec<String> = p.split_whitespace().map(|c| if c.eq_ignore_ascii_case("p") { "PC".to_string() } else { c.to_string() }).collect();
        out += &format!("Flow: {}\n", flow.join(" "));
    }
    out.push('\n');
    let mut body = String::new();
    for line in lyrics.lines() {
        let l = line.trim_end();
        if let Some(code) = l.trim_start().strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            if !body.is_empty() && !body.ends_with("\n\n") {
                body.push('\n');
            }
            body += &format!("{}:\n", section_name(code));
        } else if let Some(c) = l.strip_prefix(';') {
            body += &format!("({})\n", c.trim());
        } else if let Some(ch) = l.strip_prefix('.') {
            body += ch;
            body.push('\n');
        } else if l.trim().is_empty() {
            body.push('\n');
        } else {
            // " lyric" (or a line without the space); "_" and "|" are OpenSong marks
            let t = l.strip_prefix(' ').unwrap_or(l).replace(['_', '|'], "");
            body += t.trim_end();
            body.push('\n');
        }
    }
    out += &crate::overlyrics::convert_chords_over_lyrics(&body);
    Some(out.trim_end().to_string() + "\n")
}

/// Text from any song file: OpenSong XML, ChordPro/OnSong (kept), or chords
/// written above the lyrics (turned into inline chords).
pub fn import_text(t: &str) -> String {
    if is_opensong(t) {
        if let Some(s) = opensong_to_text(t) {
            return s;
        }
    }
    let t = if t.contains('[') || t.contains('{') { t.to_string() } else { crate::overlyrics::convert_chords_over_lyrics(t) };
    t.trim().to_string() + "\n"
}

// ------------------------------------------------------------ set package

#[derive(Serialize, Deserialize)]
pub struct Bundle {
    /// format marker and version
    pub palco_pacote: u32,
    pub set: SongSet,
    pub songs: Vec<Song>,
}

pub const BUNDLE_EXT: &str = "palco";

/// A set and its songs as one file to send to another device (attachments not included).
pub fn make_bundle(lib: &Library, si: usize) -> Option<String> {
    let mut set = lib.sets.get(si)?.clone();
    set.uid.clear();
    set.synced = None;
    let songs: Vec<Song> = set
        .songs
        .iter()
        .filter_map(|id| lib.song(*id))
        .map(|s| {
            let mut c = s.clone();
            c.uid.clear();
            c.synced = None;
            c.files.clear();
            c.sheet = false;
            c
        })
        .collect();
    serde_json::to_string_pretty(&Bundle { palco_pacote: 1, set, songs }).ok()
}

/// Read a set package into a small library (to merge into the person's own).
pub fn read_bundle(t: &str) -> Option<Library> {
    if !t.contains("\"palco_pacote\"") {
        return None;
    }
    let b: Bundle = serde_json::from_str(t).ok()?;
    Some(Library { songs: b.songs, sets: vec![b.set], ..Default::default() })
}

// ------------------------------------------------------------ find and replace

/// Replace `find` by `with` in `text`; `case` = letters must match exactly.
/// Returns the new text and how many were replaced.
pub fn replace_text(text: &str, find: &str, with: &str, case: bool) -> (String, usize) {
    if find.is_empty() {
        return (text.to_string(), 0);
    }
    if case {
        let n = text.matches(find).count();
        return (text.replace(find, with), n);
    }
    let want = find.to_lowercase();
    let n_chars = find.chars().count();
    let mut out = String::with_capacity(text.len());
    let mut n = 0;
    let mut i = 0;
    let idx: Vec<usize> = text.char_indices().map(|(i, _)| i).chain(std::iter::once(text.len())).collect();
    while i < idx.len() - 1 {
        let end = idx[(i + n_chars).min(idx.len() - 1)];
        if i + n_chars < idx.len() && text[idx[i]..end].to_lowercase() == want {
            out.push_str(with);
            n += 1;
            i += n_chars;
        } else {
            out.push_str(&text[idx[i]..idx[i + 1]]);
            i += 1;
        }
    }
    (out, n)
}

/// The number of the line where the title block (title, artist, "Key: G"…) ends, by the
/// same rules as `song::parse`.
pub fn body_start(text: &str) -> usize {
    let mut names = 0;
    let mut n = 0;
    for l in text.lines() {
        let t = l.trim_start_matches('\u{feff}').trim();
        if ["{title:", "{t:"].iter().any(|d| t.to_lowercase().starts_with(d)) {
            names = 2; // the artist comes in braces too
        }
        let directive = t.starts_with('{') && t.ends_with('}');
        let inside = if t.is_empty() {
            n == 0
        } else if directive {
            !["{c", "{so", "{start_of"].iter().any(|d| t.starts_with(d)) || t.starts_with("{capo")
        } else if t.contains('[') || t.ends_with(':') {
            false
        } else if song::meta_line(t).is_some() {
            true
        } else {
            names += 1;
            names <= 2 && (names == 1 || song::section_heading(t, true).is_none())
        };
        if !inside {
            break;
        }
        n += 1;
    }
    n
}

/// Only how many times a line of chords is played ("x4", "2x", "(×3)"), or no words at all.
pub(crate) fn only_counts(words: &str) -> bool {
    let x = ['x', 'X', '×'];
    words.split_whitespace().all(|w| {
        let w = w.strip_prefix('(').and_then(|w| w.strip_suffix(')')).unwrap_or(w);
        w.strip_prefix(x).or(w.strip_suffix(x)).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    })
}

/// A line of chords with how often it is played ("Am F x4"), with the chords in brackets.
pub(crate) fn counted_chords(line: &str) -> Option<String> {
    let (counts, chords): (Vec<&str>, Vec<&str>) = line.split_whitespace().partition(|w| only_counts(w));
    let first = line.split_whitespace().next()?;
    if counts.is_empty() || only_counts(first) || !song::is_chord_line(&chords.join(" ")) {
        return None;
    }
    Some(line.split_whitespace().map(|w| if only_counts(w) { w.to_string() } else { format!("[{w}]") }).collect::<Vec<_>>().join(" "))
}

/// The chart as chord sites show it (Cifra Club and the like): "Tom: X",
/// then each part as "[Name]" and the chords on their own line above the
/// words, each over its letter. The title and artist are left out (those
/// sites ask for them in their own boxes).
pub fn to_chords_over_lyrics(text: &str) -> String {
    let key = song::parse(text).meta.key;
    let mut out: Vec<String> = Vec::new();
    if let Some(k) = key.filter(|k| !k.trim().is_empty()) {
        out.push(format!("Tom: {}", k.trim()));
        out.push(String::new());
    }
    for l in text.lines().skip(body_start(text)).skip_while(|l| l.trim().is_empty()) {
        let t = l.trim();
        // ChordPro's own marks mean nothing there
        if t.starts_with('{') && t.ends_with('}') {
            continue;
        }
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
        if only_counts(&words) && !words.trim().is_empty() {
            // "x4" stays right after the chords it repeats
            out.push(l.replace(['[', ']'], "").trim().to_string());
            continue;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_without_an_empty_line_keeps_its_verses() {
        let site = to_chords_over_lyrics("{title: Song}\n{artist: X}\n{key: G}\n[G]Hello\n[D]World\n\n[C]Second");
        assert_eq!(site, "Tom: G\n\nG\nHello\nD\nWorld\n\nC\nSecond");
        assert_eq!(to_chords_over_lyrics("Song\r\nVerse:\r\n[G]Hello"), "[Verse]\nG\nHello");
        assert_eq!(to_chords_over_lyrics("Song\nArtist\n \n[G]Hello"), "G\nHello");
    }

    #[test]
    fn a_chart_as_chord_sites_show_it() {
        let site = to_chords_over_lyrics("Song\nArtist\nKey: G\n\nVerse 1:\n[G]Amazing [C]grace\nHow [D]sw[G]eet\n\nSolo:\n[G] [D]");
        assert_eq!(site, "Tom: G\n\n[Verse 1]\nG       C\nAmazing grace\n    D G\nHow sweet\n\n[Solo]\nG D");
    }

    const OS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<song>
  <title>Graça &amp; Paz</title>
  <author>Banda</author>
  <key>G</key>
  <tempo>72</tempo>
  <time_sig>3/4</time_sig>
  <capo print="false">0</capo>
  <presentation>V1 C V2 P</presentation>
  <theme>Louvor; Natal</theme>
  <lyrics>[V1]
.G        C       G
 Amazing grace how sweet
;Só voz
[C]
.D
 Lá lá lá
</lyrics>
</song>"#;

    #[test]
    fn opensong_song_becomes_our_text() {
        assert!(is_opensong(OS));
        let t = import_text(OS);
        let p = song::parse(&t);
        assert_eq!(p.meta.title, "Graça & Paz");
        assert_eq!(p.meta.artist, "Banda");
        assert_eq!(p.meta.key.as_deref(), Some("G"));
        assert_eq!(p.meta.tempo, Some(72.0));
        assert_eq!(p.meta.time, Some((3, 4)));
        assert_eq!(p.meta.capo, None, "capo 0 left out");
        assert!(t.contains("Flow: V1 C V2 PC"), "{t}");
        assert!(t.contains("Verse 1:") && t.contains("Chorus:"), "{t}");
        assert!(t.contains("[G]Amazing"), "{t}");
        assert!(t.contains("(Só voz)"));
        assert!(p.meta.tags.contains(&"Natal".to_string()), "{:?}", p.meta.tags);
    }

    #[test]
    fn bundle_round_trip() {
        let mut lib = Library::default();
        let a = lib.add_song("Um\n[G]Olá\n".into());
        let b = lib.add_song("Dois\n".into());
        let mut set = SongSet::new("Domingo");
        set.songs = vec![b, a];
        lib.sets.push(set);
        let t = make_bundle(&lib, 0).unwrap();
        let other = read_bundle(&t).unwrap();
        assert_eq!(other.sets[0].name, "Domingo");
        assert_eq!(other.songs.len(), 2);
        assert_eq!(other.songs[0].text, "Dois\n");
        assert!(read_bundle("{\"x\":1}").is_none());
    }

    #[test]
    fn replace_with_and_without_case() {
        assert_eq!(replace_text("Senhor, SENHOR", "senhor", "Deus", false), ("Deus, Deus".to_string(), 2));
        assert_eq!(replace_text("Senhor, SENHOR", "Senhor", "Deus", true), ("Deus, SENHOR".to_string(), 1));
        assert_eq!(replace_text("ação Ação", "AÇÃO", "x", false), ("x x".to_string(), 2));
        assert_eq!(replace_text("abc", "", "x", false).1, 0);
    }

    #[test]
    fn a_repeat_count_stays_beside_its_chords() {
        let t = to_chords_over_lyrics("Song\nArtist\n\nIntro:\n[Am] [F] x4 [G]\n[C]Hello");
        assert_eq!(t.trim_end(), "[Intro]\nAm F x4 G\nC\nHello");
        // and pasted back they are chords again
        assert_eq!(crate::overlyrics::convert_chords_over_lyrics("Am F x4 G\nC\nHello"), "[Am] [F] x4 [G]\n[C]Hello");
        assert_eq!(crate::overlyrics::convert_chords_over_lyrics("C\nx4 times"), "[C]x4 times");
    }
}
