//! Song files from other apps and the "set package" (a set with its songs in
//! one file). OpenSong keeps each song as a small XML file (title, author,
//! key, lyrics with "." chord lines, " " lyric lines, "[V1]" sections and ";"
//! comments); OpenSong also shares sets "with their songs" (set bundles).

use crate::library::{Library, SongSet};
use crate::song::{self, Block, Song};
use serde::{Deserialize, Serialize};

/// Does this text look like an OpenSong song file?
pub fn is_opensong(t: &str) -> bool {
    let head: String = t.chars().take(400).collect();
    head.contains("<song") && t.contains("<lyrics")
}

pub(crate) fn unescape(s: &str) -> String {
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
    for line in verses_apart(&lyrics).lines() {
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
        } else if l.starts_with("---") || l.starts_with("-!!") {
            // a new page or column in print
        } else if l.trim().is_empty() {
            body.push('\n');
        } else {
            // " lyric" (or a line without the space)
            body += l.strip_prefix(' ').unwrap_or(l);
            body.push('\n');
        }
    }
    // "_" (room for a chord) and "|" (a new line on the slide) are OpenSong marks: they go
    // once each chord is over its letter
    let placed = crate::overlyrics::convert_chords_over_lyrics(&body);
    let (mut in_chord, mut last) = (false, ' ');
    out.extend(placed.chars().filter(|&c| {
        in_chord = c == '[' || in_chord && last != ']';
        last = c;
        in_chord || !matches!(c, '_' | '|')
    }));
    Some(out.trim_end().to_string() + "\n")
}

/// OpenSong may write the verses of a tune together, each line with the number of its
/// verse ("1Amazing grace", "2'Twas grace"): one part for each, with the chords of both.
/// Only when there is a 1 and a 2, or when every line of a verse has a number stuck to its
/// first word, and not in "10,000 reasons", "2x" or "3rd day".
fn verses_apart(lyrics: &str) -> String {
    let number = |l: &str| {
        let more = |r: &str| r.starts_with(|c: char| c.is_ascii_digit() || c == ',') || r.strip_prefix('.').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
        l.chars().next().filter(char::is_ascii_digit).filter(|_| !more(&l[1..]))
    };
    let mut out = String::new();
    let mut part: Vec<&str> = Vec::new();
    let mut end = |part: &mut Vec<&str>| {
        let numbers: std::collections::BTreeSet<char> = part.iter().filter_map(|l| number(l)).collect();
        let head = part.first().and_then(|l| l.trim().strip_prefix('[')).and_then(|l| l.strip_suffix(']'));
        let mut words = part.iter().skip(1).filter(|l| !l.trim().is_empty() && !l.starts_with(['.', ';'])).peekable();
        let stuck = |l: &str| {
            let word: String = l[1..].chars().take_while(|c| c.is_alphabetic() || *c == '\'').collect();
            !["", "x", "X", "st", "nd", "rd", "th", "º", "ª", "o", "a"].contains(&word.as_str())
        };
        let all = words.peek().is_some() && words.all(|l| number(l).is_some() && stuck(l));
        match head.filter(|h| (all && h.starts_with(['V', 'v']) || numbers.contains(&'1') && numbers.contains(&'2')) && !h.ends_with(|c: char| c.is_ascii_digit())) {
            Some(h) => {
                for n in numbers {
                    out += &format!("[{h}{n}]\n");
                    for l in part[1..].iter().filter(|l| number(l).is_none_or(|x| x == n)) {
                        out += &if number(l).is_some() { format!(" {}\n", &l[1..]) } else { format!("{l}\n") };
                    }
                }
            }
            None => part.iter().for_each(|l| out += &format!("{l}\n")),
        }
        part.clear();
    };
    for l in lyrics.lines() {
        if l.trim_start().starts_with('[') {
            end(&mut part);
        }
        part.push(l);
    }
    end(&mut part);
    out
}

/// Text from any song file: OpenSong XML, ChordPro/OnSong (kept), or chords
/// written above the lyrics (turned into inline chords).
pub fn import_text(t: &str) -> String {
    if is_opensong(t) {
        if let Some(s) = opensong_to_text(t) {
            return s;
        }
    }
    let mut t = named_key(&t.replace("\r\n", "\n").replace('\r', "\n"));
    let inline = t.split('[').skip(1).filter_map(|r| r.split(']').next()).any(|c| song::parse_chord(c).is_some());
    // ("[Intro] Am F" and "[Verse 1]" are common above chords written over the words. A lone
    // "A" or "E" is a word in Portuguese, unless other lines are surely chords)
    if !inline && t.lines().any(|l| !matches!(l.trim(), "A" | "E") && crate::overlyrics::is_noted_chord_line(l)) {
        t = crate::overlyrics::convert_chords_over_lyrics(&crate::overlyrics::headings_apart(&t));
    }
    t.trim().to_string() + "\n"
}

/// Chord sites in Portuguese and Spanish write the key as "Tom: G" above the chart.
fn named_key(t: &str) -> String {
    if t.lines().any(|l| song::meta_line(l.trim()).is_some_and(|(k, _)| k == "key")) {
        return t.to_string();
    }
    let mut found = false;
    let line = |l: &str| {
        let key = l.trim().split_once(':').filter(|(k, _)| ["tom", "tono", "tonalidade", "tonalidad"].contains(&k.trim().to_lowercase().as_str())).map(|(_, v)| v.trim());
        match key.filter(|k| !found && k.len() <= 5 && song::parse_chord(k).is_some()) {
            Some(k) => {
                found = true;
                format!("Key: {k}")
            }
            None => l.to_string(),
        }
    };
    t.split('\n').map(line).collect::<Vec<_>>().join("\n")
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

/// Do two sets have the same songs, in the same order and keys?
pub fn same_set(la: &Library, a: &SongSet, lb: &Library, b: &SongSet) -> bool {
    let played = |l: &Library, s: &SongSet| s.songs.iter().filter_map(|id| Some((l.song(*id)?.text.clone(), s.keys.get(id).copied()))).collect::<Vec<_>>();
    played(la, a) == played(lb, b)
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
        if crate::chordpro::names_title(t) {
            names = 2; // the artist comes in braces too
        }
        let directive = t.starts_with('{') && t.ends_with('}');
        let inside = if t.is_empty() {
            n == 0
        } else if directive {
            !["{c", "{so", "{start_of"].iter().any(|d| t.starts_with(d)) || t.starts_with("{capo")
        } else if song::meta_line(t).is_some() {
            true
        } else if t.contains('[') || t.ends_with(':') {
            false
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
    Some(line.split_whitespace().map(|w| if only_counts(w) { w.to_string() } else { crate::overlyrics::marks_apart(0, w).iter().map(|(_, c)| format!("[{c}]")).collect::<Vec<_>>().join(" ") }).collect::<Vec<_>>().join(" "))
}

/// The chart as chord sites show it (Cifra Club and the like): "Tom: X",
/// then each part as "[Name]" and the chords on their own line above the
/// words, each over its letter. The title and artist are left out (those
/// sites ask for them in their own boxes).
pub fn to_chords_over_lyrics(text: &str) -> String {
    let song = song::parse(text);
    let mut out: Vec<String> = Vec::new();
    if let Some(k) = song.meta.key.filter(|k| !k.trim().is_empty()) {
        out.push(format!("Tom: {}", k.trim()));
        out.push(String::new());
    }
    // each chord at its column; one too close to the last moves right, one space after it
    let row = |at: &[(usize, String)]| {
        let mut row = String::new();
        for (i, c) in at {
            let n = row.chars().count();
            row += &" ".repeat(if n == 0 { *i } else { (*i).max(n + 1) } - n);
            row += c;
        }
        row
    };
    for b in &song.blocks {
        match b {
            Block::Section(name) => out.push(format!("[{name}]")),
            Block::Comment(c) => out.push(format!("({c})")),
            Block::Blank => out.push(String::new()),
            Block::Tab(t) => {
                if !t.chords.is_empty() {
                    out.push(row(&t.chords));
                }
                out.extend(t.lines.iter().cloned());
            }
            // "x4" stays right after the chords it repeats
            Block::Line(l) if l.only_marks() => {
                let words = l.segs.iter().flat_map(|(c, t)| c.as_deref().into_iter().chain(t.split_whitespace()));
                out.push(words.collect::<Vec<_>>().join(" "));
            }
            Block::Line(l) => {
                let (mut words, mut at) = (String::new(), Vec::new());
                for (c, t) in &l.segs {
                    at.extend(c.as_ref().map(|c| (words.chars().count(), c.clone())));
                    words += t;
                }
                if !at.is_empty() {
                    out.push(row(&at));
                }
                if !words.trim().is_empty() {
                    out.push(words.trim_end().to_string());
                }
            }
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
