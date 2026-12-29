//! Writing a song's details ("Capo: 2", `{tempo: 96}`) back into its text, by the same rules
//! that `song::parse` reads them.

use crate::chordpro::directive;
use crate::song::meta_line;

/// The name a detail goes by, when it has several.
fn detail(name: &str) -> &str {
    match name {
        "length" => "duration",
        "tags" | "etiquetas" => "keywords",
        other => other,
    }
}

/// The detail a line gives: its name in small letters, and the line as it was written up to
/// the value, with its brace if it is in ChordPro's: "Capo: ", "{capo: ", "{capo ", "{meta: capo ".
fn read(line: &str) -> Option<(String, String)> {
    let t = line.trim_start_matches('\u{feff}').trim();
    if let Some(inner) = t.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
        let (name, start) = before_value(inner);
        if name != "meta" {
            return Some((name, format!("{{{start}")));
        }
        let (name, rest) = before_value(directive(inner).1);
        return Some((name, format!("{{{start}{rest}")));
    }
    meta_line(t).and_then(|(name, _)| Some((name, format!("{}: ", t.split_once(':')?.0.trim()))))
}

/// A directive's name in small letters, and as written up to its value.
fn before_value(inner: &str) -> (String, String) {
    let (inner, name) = (inner.trim(), directive(inner).0);
    let (written, rest) = inner.split_at(inner.find(|c: char| c == ':' || c.is_whitespace()).unwrap_or(inner.len()));
    (name, format!("{written}{}", if rest.trim_start().starts_with(':') { ": " } else { " " }))
}

/// `text` with the detail `name` set to `value`, or without it when `value` is empty. A line
/// that is there is changed as it was written; a new one goes at the end of the title block.
pub(crate) fn set(text: &str, name: &str, value: &str) -> String {
    let lower = name.to_lowercase();
    let wanted = detail(&lower);
    let mut lines: Vec<String> = text.replace("\r\n", "\n").replace('\r', "\n").lines().map(str::to_string).collect();
    let mut at: Vec<usize> = (0..lines.len()).filter(|&i| read(&lines[i]).is_some_and(|(k, _)| detail(&k) == wanted)).collect();
    let written = |start: &str| format!("{start}{value}{}", if start.starts_with('{') { "}" } else { "" });
    if value.is_empty() {
        at.iter().rev().for_each(|&i| drop(lines.remove(i)));
    } else if !at.is_empty() {
        // of several, the one the song goes by: the first order, all the labels, else the last
        let i = if matches!(wanted, "flow" | "keywords") { at.remove(0) } else { at.pop().unwrap_or_default() };
        if let Some(new) = read(&lines[i]).map(|(_, start)| written(&start)) {
            lines[i] = new;
        }
        if wanted == "keywords" {
            at.iter().rev().for_each(|&i| drop(lines.remove(i)));
        }
    } else {
        let end = crate::formats::body_start(text).min(lines.len());
        let braces = lines[..end].iter().any(|l| read(l).is_some_and(|r| r.1.starts_with('{')));
        lines.insert(end, written(&if braces { format!("{{{lower}: ") } else { format!("{name}: ") }));
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::parse;

    #[test]
    fn a_detail_is_written_once_and_where_it_was() {
        assert_eq!(set("T\nA\nCapo: 2\n\nla\n", "Capo", "3"), "T\nA\nCapo: 3\n\nla\n");
        assert_eq!(set("{title: T}\n{Capo:2}\n\nla\n", "Capo", "3"), "{title: T}\n{Capo: 3}\n\nla\n");
        assert_eq!(set("T\nA\nTags: a\nEtiquetas: b\n\nla\n", "Keywords", "a, c"), "T\nA\nTags: a, c\n\nla\n");
        assert_eq!(set("{title: T}\n{capo: 2}\nCapo: 3\n\nla\n", "Capo", ""), "{title: T}\n\nla\n");
        assert_eq!(set("{title: T}\n{Meta: Capo 2}\n{tags a}\n{meta: keywords: b}\n\nla\n", "Capo", "3"), "{title: T}\n{Meta: Capo 3}\n{tags a}\n{meta: keywords: b}\n\nla\n");
        assert_eq!(set("{title: T}\n{tags a}\n{meta: keywords: b}\n\nla\n", "Keywords", "a, c"), "{title: T}\n{tags a, c}\n\nla\n");
        assert_eq!(set("", "Capo", "1"), "Capo: 1\n");
        assert_eq!(set("{title: T}\nla la\nli\n", "Capo", "1"), "{title: T}\n{capo: 1}\nla la\nli\n");
        assert_eq!(set("T\r\nA\r\n\r\nla", "Flow", "V1"), "T\nA\nFlow: V1\n\nla\n");
    }

    #[test]
    fn what_is_written_is_what_is_read() {
        for text in ["", "T", "[G]la", "T\nA\nCapo: 1\n\nla\nCapo: 4\nla", "{title: T}\n{capo: 1}\n[G]la\nCapo: 2", "{title: T}\n{capo 1}\n\nla", "{meta: title T}\n{meta: capo 1}\n\nla", "{title T}\n{capo}\n\nla", "\u{feff}{capo: 1}\n{title: T}\n\nla", "\n\nT\nA\n\nla", "T\nRefrão\nla"] {
            for (value, capo) in [("5", Some(5)), ("", None)] {
                let new = set(text, "Capo", value);
                assert_eq!(parse(&new).meta.capo, capo, "{text:?} -> {new:?}");
                assert_eq!(parse(&new).meta.title, parse(text).meta.title, "{text:?} -> {new:?}");
            }
        }
    }
}
