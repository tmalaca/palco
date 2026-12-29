//! ChordPro: how its directives are read (`song::parse` acts on them) and a song written as
//! a ChordPro file that reads back the same.

use crate::song::{format_duration, parse, section_heading, Block, META_KEYS};

/// The name of a ChordPro directive and what it says: "title: X", "title X".
pub(crate) fn directive(inner: &str) -> (String, &str) {
    let inner = inner.trim();
    let (k, v) = inner.split_at(inner.find(|c: char| c == ':' || c.is_whitespace()).unwrap_or(inner.len()));
    let v = v.trim_start();
    (k.to_lowercase(), v.strip_prefix(':').unwrap_or(v).trim())
}

/// A line in braces: `{title: X}`, `{title X}` or `{meta: title X}`.
pub(crate) fn braces(line: &str) -> Option<(String, String)> {
    let (k, v) = directive(line.trim().strip_prefix('{')?.strip_suffix('}')?);
    let (k, v) = if k == "meta" { directive(v) } else { (k, v) };
    Some((k, v.to_string()))
}

/// Does this line give the song's title in braces?
pub(crate) fn names_title(line: &str) -> bool {
    braces(line).is_some_and(|(k, _)| k == "title" || k == "t")
}

/// The name given to a part ("Verso 2", `label="Verso 2"`), or `usual`.
pub(crate) fn part_label(v: &str, usual: &str) -> String {
    let quoted = v.split_once("label=").map(|(_, l)| match l.chars().next() {
        Some(q @ ('"' | '\'')) => l[1..].split(q).next().unwrap_or(""),
        _ => l.split_whitespace().next().unwrap_or(""),
    });
    let name = quoted.unwrap_or(if v.contains("=\"") { "" } else { v }).trim();
    if name.is_empty() { usual.into() } else { name.into() }
}

/// Facts of `Meta::extra` that are about the song (the rest of a ChordPro
/// file's directives there are fonts, page breaks and the like).
const SONG_FACTS: [&str; 5] = ["composer", "lyricist", "arranger", "sorttitle", "define"];

/// Export as ChordPro.
pub fn to_chordpro(text: &str) -> String {
    let p = parse(text);
    let mut out = format!("{{title: {}}}\n", p.meta.title);
    let mut fact = |k: &str, v: String| {
        if !v.is_empty() {
            out += &format!("{{{k}: {v}}}\n");
        }
    };
    let m = &p.meta;
    fact("artist", m.artist.clone());
    fact("key", m.key.clone().unwrap_or_default());
    fact("tempo", m.tempo.map(|t| t.to_string()).unwrap_or_default());
    fact("time", m.time.map(|(a, b)| format!("{a}/{b}")).unwrap_or_default());
    fact("capo", m.capo.map(|c| c.to_string()).unwrap_or_default());
    fact("duration", m.duration.map(format_duration).unwrap_or_default());
    fact("keywords", m.tags.join(", "));
    for (k, v) in &m.extra {
        let k = k.to_lowercase();
        if META_KEYS.contains(&k.as_str()) || SONG_FACTS.contains(&k.as_str()) {
            fact(&k, v.clone());
        }
    }
    out.push('\n');
    // a part whose name says nothing by itself needs its own marks
    let mut open = false;
    for b in &p.blocks {
        match b {
            Block::Section(s) => {
                if std::mem::take(&mut open) {
                    out += "{end_of_verse}\n";
                }
                open = section_heading(s, false).is_none();
                out += &if open { format!("{{start_of_verse: {s}}}\n") } else { format!("{{comment: {s}}}\n") };
            }
            Block::Comment(s) => out += &format!("{{comment: {s}}}\n"),
            Block::Blank => out.push('\n'),
            Block::Tab(t) => out += &t.to_chordpro(),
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
    if open {
        out += "{end_of_verse}\n";
    }
    out
}
