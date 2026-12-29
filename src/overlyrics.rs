//! Charts with the chords on their own line over the words, turned into [chords] inside them.

use crate::formats::{counted_chords, only_counts};
use crate::song::{is_chord_line, is_section_label, parse_chord};
use crate::tab::is_tab_line;

/// "(Em" -> "(" and "Em": round brackets and bar lines stuck to a chord go on
/// their own, or the chord would not be read (nor change key). "A7(4)" is whole.
pub(crate) fn marks_apart(start: usize, w: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut at = start;
    let mut mid = w;
    while mid.len() > 1 && mid.starts_with(['(', '|']) {
        out.push((at, mid[..1].to_string()));
        mid = &mid[1..];
        at += 1;
    }
    let mut end = mid.len();
    let opened = mid.matches('(').count();
    let mut closed = mid.matches(')').count();
    while end > 1 && (mid[..end].ends_with('|') || (mid[..end].ends_with(')') && closed > opened)) {
        closed -= usize::from(mid[..end].ends_with(')'));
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

/// No line of chords is this long; reading one costs more than its length.
const LONGEST: usize = 1000;

/// "Bm Em  (passagem)" or "C  G  2x": the chord line with its remarks blanked
/// (every chord keeps its column) and the remarks with theirs. None when the
/// line is not chords, or has no chord besides the remarks.
fn chords_and_notes(line: &str) -> Option<(String, Vec<(usize, String)>)> {
    if line.len() > LONGEST {
        return None;
    }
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
        let mut note = only_counts(&chars[i..word_end].iter().collect::<String>());
        if chars[i] == '(' {
            // (a remark is short)
            if let Some(close) = (i..chars.len().min(i + 200)).find(|&j| chars[j] == ')') {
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

/// "[Intro] E A" -> "[Intro]" on its own line, then the chords. A line that
/// starts with a chord ("[E]Lembra…") stays as it is.
pub(crate) fn headings_apart(text: &str) -> String {
    let mut body = String::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with('[') {
            if let Some(end) = t.find(']') {
                let rest = t[end + 1..].trim();
                if !rest.is_empty() && parse_chord(&t[1..end]).is_none() {
                    body.push_str(&t[..=end]);
                    body.push('\n');
                    body.push_str(rest);
                    body.push('\n');
                    continue;
                }
            }
        }
        body.push_str(line);
        body.push('\n');
    }
    body
}

/// Convert "chords on the line above the lyrics" into inline [chords].
pub fn convert_chords_over_lyrics(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if let Some(chords) = counted_chords(l).filter(|_| l.len() <= LONGEST && !l.contains('[')) {
            out.push(chords);
            i += 1;
        } else if let Some((bare, notes)) = chords_and_notes(l).filter(|_| !l.contains('[')) {
            let next = lines.get(i + 1).copied().unwrap_or("");
            let lyric_next = !next.trim().is_empty() && !is_noted_chord_line(next) && !is_section_label(next) && !next.contains('[') && !next.trim_start().starts_with('{') && !is_tab_line(next);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_go_into_the_words_below() {
        assert_eq!(convert_chords_over_lyrics("G       C\nAmazing grace"), "[G]Amazing [C]grace");
    }

    #[test]
    fn a_line_of_open_brackets_is_read_quickly() {
        let start = std::time::Instant::now();
        for line in ["( ".repeat(200_000) + "G", "(z)".repeat(300_000), "C".to_string() + &")".repeat(1_000_000)] {
            convert_chords_over_lyrics(&line);
        }
        for line in ["( ".repeat(490) + ") z\n", "C".to_string() + &")".repeat(990) + "\n"] {
            convert_chords_over_lyrics(&line.repeat(1000));
        }
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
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
    fn remarks_are_no_chords() {
        // remarks on a chord line are no chords, but the chords stay chords
        assert_eq!(convert_chords_over_lyrics("Bm   (passagem)\nE selvagem"), "[Bm]E selvagem  (passagem)");
        assert_eq!(convert_chords_over_lyrics("Bm  Em (2 vezes)\n\nC  G 2x\nAm F (x2)"), "[Bm] [Em] (2 vezes)\n\n[C] [G] 2x\n[Am] [F] (x2)");
        assert_eq!(convert_chords_over_lyrics("A casa (vazia)"), "A casa (vazia)");
        let noted = "[Bm]E selvagem  (passagem)\n[C] [G] 2x\n[Am]lá";
        assert_eq!(crate::above::song_text(&crate::above::units(noted)), noted);
    }
}
