//! The song editor's "chords above" view: each line's [chords] on a line of their own over
//! the words, like a usual chart. The song keeps its [chords]; only the lines around a
//! change are read again, so everything else stays exactly as it was.

use std::collections::HashMap;

use crate::formats::{body_start, only_counts};
use crate::song::{is_section_label, meta_line, parse_chord, section_heading};

/// One line of the song and how the view shows it (one line, or a chord line and its words).
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub above: Vec<String>,
    pub inline: String,
    /// A chord line that lost its words: the letters its chords stood on, until they return.
    letters: Letters,
}

/// Where the view shows each chord (column and name), and its letter in the song.
type Letters = HashMap<(usize, String), usize>;

impl Unit {
    fn new(above: Vec<String>, inline: String) -> Self {
        Unit { above, inline, letters: Letters::new() }
    }

    fn letters(&self) -> Letters {
        if self.above.len() == 2 {
            columns(&self.above[0]).into_iter().zip(split_chords(&self.inline).1.into_iter().map(|c| c.0)).collect()
        } else {
            self.letters.clone()
        }
    }
}

/// `parse_chord` goes by letters and takes "Amada" or "Emma"; here words are being typed, so
/// what follows the note has to be made of whole names ("maj7", "sus4", "7M").
fn is_chord(w: &str) -> bool {
    let Some(chord) = parse_chord(w) else { return false };
    let mut rest = chord.suffix.as_str();
    let (mut minor, mut major) = (false, false);
    while let Some(c) = rest.chars().next() {
        let number = |n: usize| rest[n..].starts_with(|c: char| c.is_ascii_digit());
        let n = if !c.is_alphabetic() {
            c.len_utf8()
        } else if ["maj", "Maj", "min", "dim", "sus", "aug", "add"].iter().any(|n| rest.starts_with(n)) {
            3
        } else if ["ma", "Ma", "mi"].iter().any(|n| rest.starts_with(n)) && number(2) {
            2
        } else if c == 'm' && !std::mem::replace(&mut minor, true) || c == 'M' && !std::mem::replace(&mut major, true) || c == 'b' && number(1) {
            1
        } else {
            return false;
        };
        rest = &rest[n..];
    }
    true
}

/// A line of chords, with bar marks and repeat counts too ("Am | F x4"). A chord whose bass
/// is still to be typed ("G/") counts.
pub fn is_chord_row(line: &str) -> bool {
    let chord = |w: &str| is_chord(w.strip_suffix('/').unwrap_or(w));
    let bare = |w: &str| w.trim_matches(['|', '(', ')']).to_string();
    line.split_whitespace().any(|w| chord(&bare(w)))
        && line.split_whitespace().all(|w| {
            let b = bare(w);
            b.is_empty() || b == "/" || b == "-" || b.eq_ignore_ascii_case("n.c.") || only_counts(w) || chord(&b)
        })
}

fn has_count(row: &str) -> bool {
    row.split_whitespace().any(only_counts)
}

fn is_directive(t: &str) -> bool {
    t.starts_with('{') && t.ends_with('}')
}

/// Would the view read this line as the words under a chord line?
fn takes_chords(l: &str) -> bool {
    let t = l.trim();
    !t.is_empty() && !t.contains('[') && !is_directive(t) && !is_chord_row(t) && !is_section_label(t) && meta_line(t).is_none() && section_heading(t, false).is_none() && !crate::tab::is_tab_line(t)
}

/// The title block as `song::parse` sees it: a title or an artist may look like a chord ("A").
struct Names {
    end: usize,
    title: Option<usize>,
}

impl Names {
    fn of(text: &str) -> Self {
        let end = body_start(text);
        let title = text.split('\n').take(end).position(|l| {
            let t = l.trim();
            !t.is_empty() && !is_directive(t) && meta_line(t).is_none()
        });
        Names { end, title }
    }

    /// The title is never chords; the artist only when words come right under it, which is
    /// how a song without an artist begins.
    fn holds(&self, line: usize, next: &str) -> bool {
        self.title == Some(line) || (line < self.end && !takes_chords(next))
    }
}

/// The words without their [chords], and each chord with its letter.
fn split_chords(l: &str) -> (String, Vec<(usize, String)>) {
    let (mut words, mut at, mut rest, mut n) = (String::new(), Vec::new(), l, 0);
    while let Some(a) = rest.find('[') {
        let Some(b) = rest[a..].find(']') else { break };
        words += &rest[..a];
        n += rest[..a].chars().count();
        at.push((n, rest[a + 1..a + b].to_string()));
        rest = &rest[a + b + 1..];
    }
    (words + rest, at)
}

/// Each word of a chord line and the column where it starts.
fn columns(row: &str) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut gap = true;
    for (i, c) in row.chars().enumerate() {
        if c.is_whitespace() {
            gap = true;
        } else if gap {
            out.push((i, c.to_string()));
            gap = false;
        } else if let Some(w) = out.last_mut() {
            w.1.push(c);
        }
    }
    out
}

/// A chord line with no words of its own: each chord in brackets, the rest as typed.
fn lone_row(row: &str) -> String {
    let (mut out, mut n) = (String::new(), 0);
    for (col, w) in columns(row) {
        out += &" ".repeat(col - n);
        let bare = w.trim_matches(['|', '(', ')']);
        let chord = !bare.is_empty() && bare != "/" && bare != "-" && !only_counts(bare);
        out += &if chord { w.replacen(bare, &format!("[{bare}]"), 1) } else { w.clone() };
        n = col + w.chars().count();
    }
    out
}

/// How the view shows a line with [chords], or nothing when it would not be read back as the
/// same chords: such a line keeps its brackets.
fn shown(l: &str, next: &str, first: bool) -> Option<Vec<String>> {
    let (words, at) = split_chords(l);
    if at.is_empty() || at.iter().any(|(_, c)| c.is_empty() || c.contains(char::is_whitespace)) {
        return None;
    }
    if words.split_whitespace().all(|w| only_counts(w) || w.chars().all(|c| "|()-/".contains(c))) {
        let spaced = l.trim_end().replace("][", "] [");
        let row = spaced.replace(['[', ']'], "");
        let alone = has_count(&row) || !takes_chords(next);
        return (!first && alone && is_chord_row(&row) && lone_row(&row) == spaced).then(|| vec![row]);
    }
    let (mut row, mut n) = (String::new(), 0);
    for (i, c) in at {
        // a chord too close to the last one moves right, one space after it
        let col = if n == 0 { i } else { i.max(n + 1) };
        row += &" ".repeat(col - n);
        row += &c;
        n = col + c.chars().count();
    }
    let words = words.trim_end().to_string();
    (is_chord_row(&row) && !has_count(&row) && takes_chords(&words)).then(|| vec![row, words])
}

/// The song's lines as the view shows them.
pub fn units(text: &str) -> Vec<Unit> {
    let lines: Vec<&str> = text.split('\n').collect();
    let names = Names::of(text);
    // chords in the place of the title or of the artist would be read back as names
    let named = lines.iter().take(names.end).filter(|l| !l.trim().is_empty() && !is_directive(l.trim()) && meta_line(l.trim()).is_none()).count();
    lines
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let next = lines.get(k + 1).copied().unwrap_or("");
            let at_names = k == names.end;
            let view = if at_names && named == 0 { None } else { shown(l, next, at_names && named < 2) };
            Unit::new(view.unwrap_or_else(|| vec![l.to_string()]), l.to_string())
        })
        .collect()
}

pub fn view_text(units: &[Unit]) -> String {
    units.iter().flat_map(|u| u.above.iter().map(String::as_str)).collect::<Vec<_>>().join("\n")
}

pub fn song_text(units: &[Unit]) -> String {
    units.iter().map(|u| u.inline.as_str()).collect::<Vec<_>>().join("\n")
}

/// Put the chords of `row` into `words`. The view moves crowded chords to the right to fit:
/// one that was already there, in the same column, keeps its own letter.
fn join(row: &str, words: &str, was: &Letters) -> String {
    let mut at = columns(row);
    let mut limit = usize::MAX;
    for c in at.iter_mut().rev() {
        c.0 = was.get(c).copied().unwrap_or(c.0).min(limit);
        limit = c.0;
    }
    let mut letters: Vec<char> = words.chars().collect();
    let last = at.last().map_or(0, |c| c.0);
    letters.resize(letters.len().max(last), ' ');
    let (mut out, mut n) = (String::new(), 0);
    for (i, c) in at {
        out.extend(&letters[n..i]);
        out += &format!("[{c}]");
        n = i;
    }
    out.extend(&letters[n..]);
    out.trim_end().to_string()
}

/// Read the lines `from..to` of the view. A line that `was` there stays exactly as it was.
fn read(text: &str, from: usize, to: usize, was: &[Unit]) -> Vec<Unit> {
    let lines: Vec<&str> = text.split('\n').collect();
    let names = Names::of(text);
    let mut out = Vec::new();
    let (mut i, mut seen) = (from, 0);
    while i < to {
        let l = lines[i];
        let next = if i + 1 < to { lines[i + 1] } else { "" };
        let pairs = is_chord_row(l) && !l.contains('[') && !has_count(l) && takes_chords(next);
        let same = was[seen..].iter().position(|u| match &u.above[..] {
            // one that was words or an artist, as "E", does not become a chord; several
            // chords right under the title do, once they have words
            [one] => one == l && (!pairs || names.holds(i, next) || (u.inline == l && (i >= names.end || l.split_whitespace().count() == 1))),
            [row, words] => i + 1 < to && row == l && words == next,
            _ => false,
        });
        if let Some(k) = same {
            let u = was[seen + k].clone();
            seen += k + 1;
            i += u.above.len();
            out.push(u);
            continue;
        }
        let mut above = vec![l.to_string()];
        let mut letters = Letters::new();
        let inline = if !is_chord_row(l) || l.contains('[') || names.holds(i, next) {
            l.to_string()
        } else {
            let old = was[seen..].iter().find(|u| u.above[0] == l && (u.above.len() == 2 || !u.letters.is_empty()));
            let old = old.or_else(|| was[seen..].iter().find(|u| pairs && u.above.len() == 2 && u.above[1] == next));
            letters = old.map(Unit::letters).unwrap_or_default();
            if pairs {
                above.push(next.to_string());
                join(l, next, &std::mem::take(&mut letters))
            } else {
                lone_row(l)
            }
        };
        i += above.len();
        out.push(Unit { above, inline, letters });
    }
    out
}

/// The view was edited into `new_text`: read again only the lines around the change.
pub fn edit(units: &mut Vec<Unit>, new_text: &str) {
    let new: Vec<&str> = new_text.split('\n').collect();
    let (mut old, mut unit_of, mut first): (Vec<&str>, Vec<usize>, Vec<usize>) = Default::default();
    for (u, unit) in units.iter().enumerate() {
        first.push(old.len());
        for l in &unit.above {
            old.push(l);
            unit_of.push(u);
        }
    }
    if old.is_empty() {
        *units = read(new_text, 0, new.len(), &[]);
        return;
    }
    if old == new {
        return;
    }
    let same_start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let room = old.len().min(new.len()) - same_start;
    let same_end = old.iter().rev().zip(new.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
    // with the line before (a chord line goes with the words under it) and the line after
    let a = unit_of[same_start.saturating_sub(1).min(old.len() - 1)];
    let b = unit_of[(old.len() - same_end).min(old.len() - 1)];
    let end = first[b] + units[b].above.len() + new.len() - old.len();
    let made = read(new_text, first[a], end, &units[a..=b]);
    units.splice(a..=b, made);
}

/// A chord typed into a chord line takes the spaces after it, and one rubbed out leaves
/// them, so the chords further along stay over their letters. One space is always left
/// before the next chord. Spaces typed or rubbed out still move the chords along.
pub fn keep_in_place(old: &str, new: &mut String) {
    let (ol, nl): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
    let mut changed = (0..ol.len().min(nl.len())).filter(|&k| ol[k] != nl[k]);
    let (Some(k), None) = (changed.next(), changed.next()) else { return };
    if ol.len() != nl.len() || !is_chord_row(ol[k]) || !(is_chord_row(nl[k]) || nl[k].trim().is_empty()) {
        return;
    }
    let (a, b): (Vec<char>, Vec<char>) = (ol[k].chars().collect(), nl[k].chars().collect());
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a.iter().rev().zip(b.iter().rev()).take(a.len().min(b.len()) - start).take_while(|(x, y)| x == y).count();
    let (gone, typed) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    if gone.iter().chain(typed).any(|c| c.is_whitespace()) {
        return;
    }
    let after = b.len() - end;
    let mut line = b.clone();
    if typed.len() > gone.len() {
        let run = b[after..].iter().take_while(|c| **c == ' ').count();
        let free = if after + run == b.len() { run } else { run.saturating_sub(1) };
        line.drain(after..after + free.min(typed.len() - gone.len()));
    } else if b[after..].iter().any(|c| !c.is_whitespace()) {
        line.splice(after..after, std::iter::repeat_n(' ', gone.len() - typed.len()));
    }
    let line: String = line.into_iter().collect();
    let mut lines = nl;
    lines[k] = &line;
    let text = lines.join("\n");
    *new = text;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(song: &str) -> String {
        view_text(&units(song))
    }

    fn read_whole(view: &str) -> String {
        song_text(&read(view, 0, view.split('\n').count(), &[]))
    }

    /// Type into the view one change at a time, as the editor does.
    fn typed(song: &str, edits: &[(&str, &str)]) -> String {
        let mut u = units(song);
        for (from, to) in edits {
            let now = view_text(&u);
            assert!(now.contains(from), "{from:?} not in {now:?}");
            edit(&mut u, &now.replacen(from, to, 1));
        }
        song_text(&u)
    }

    #[test]
    fn chords_stand_over_their_letters_and_go_back() {
        let song = "Song\nArtist\nKey: G\n\nIntro:\n[G] [C] [D] [G] x4\n\nVerse 1:\n[G]Amazing [C]grace, how [D]sweet\nthe sound\nHow sw[G]eet[D]\n";
        let v = view(song);
        assert_eq!(v, "Song\nArtist\nKey: G\n\nIntro:\nG C D G x4\n\nVerse 1:\nG       C          D\nAmazing grace, how sweet\nthe sound\n      G  D\nHow sweet\n");
        assert_eq!(read_whole(&v), song);
        assert_eq!(read_whole("T\n\n   Am\nEu estou\nF | G x2"), "T\n\nEu [Am]estou\n[F] | [G] x2");
        assert_eq!(read_whole("T\n\nE a vida"), "T\n\nE a vida");
    }

    #[test]
    fn only_the_line_typed_in_changes() {
        let song = "T\nA\n\nVerse:\n[G][D]Two chords on one letter\nplain words\n[Am] [F]\nno chords here\nVerse 2:\n[C]la la\n";
        assert!(view(song).contains("[Am] [F]\nno chords here"), "or they would be the chords of those words");
        assert_eq!(typed(song, &[("plain words", "plain words!")]), song.replace("plain words", "plain words!"));
        assert_eq!(typed(song, &[("no chords here", "no chords there")]), song.replace("here", "there"));
        assert_eq!(typed(song, &[("plain words", "   Em\nplain words")]), song.replace("plain words", "pla[Em]in words"));
        assert_eq!(typed(song, &[("plain", "plane"), ("plane", "plain")]), song);
        assert_eq!(typed("T\n\n[C]la la\n", &[("C\n", "   C\n")]), "T\n\nla [C]la\n");
        assert_eq!(typed("T\n\n[C]la [G]la\n", &[("C  G", "   G")]), "T\n\nla [G]la\n");
        assert_eq!(typed("T\n\n[C]la [G]la\n", &[("C  G", "C  D")]), "T\n\n[C]la [D]la\n");
        let part = [("la\n", "la\n\nChorus:\n"), ("Chorus:\n", "Chorus:\nA"), ("Chorus:\nA", "Chorus:\nAm"), ("Chorus:\nAm", "Chorus:\nAm\nyes")];
        assert_eq!(typed("T\n\n[C]la\n", &part), "T\n\n[C]la\n\nChorus:\n[Am]yes");
    }

    #[test]
    fn crowded_chords_keep_their_letters_when_the_words_are_corrected() {
        let song = "T\n\n[F#m7(b5)]A [G#m7]noit cai[D]\n";
        assert_eq!(typed(song, &[("noit", "noite")]), "T\n\n[F#m7(b5)]A [G#m7]noite ca[D]i\n");
        assert_eq!(typed("T\n\n[G][D]Two\n", &[("Two", "Two!")]), "T\n\n[G][D]Two!\n");
        assert_eq!(typed("T\n\n[G][D]Two more\n", &[("G D", "G D  C")]), "T\n\n[G][D]Two m[C]ore\n");
    }

    #[test]
    fn crowded_chords_wait_for_their_words() {
        let two = "T\n\n[G][D]Two\n";
        assert_eq!(typed(two, &[("Two", "Two:"), ("Two:", "Two: a")]), "T\n\n[G][D]Two: a\n");
        assert_eq!(typed(two, &[("Two", ""), ("G D\n", "G D\nT"), ("G D\nT", "G D\nTwo")]), two);
        let song = "T\n\n[F#m7(b5)]A [G#m7]noit cai[D]\n";
        assert_eq!(typed(song, &[("noit", "noit["), ("noit[", "noit")]), song);
    }

    #[test]
    fn words_made_of_chord_letters_stay_words() {
        for w in ["Amada", "Cada", "Cama", "Ama", "Dama", "Da", "Adam", "Emma", "Bad", "Do", "Ed", "Gui"] {
            assert_eq!(typed("T\nB\n\nx", &[("x", w), (w, &format!("{w}\nte quero"))]), format!("T\nB\n\n{w}\nte quero"));
        }
        for c in ["A", "Bb", "F#m", "Cmaj7", "CMaj7", "Cma7", "Gm7b5", "Gm7(b5)", "A7M", "Am7M", "CM7", "Bbmaj7/D", "Esus", "G7sus4", "Cadd9", "E7(#9)", "Bdim", "B°", "Caug", "A5+", "Dmin7", "Cmaj7(#11)"] {
            assert!(is_chord_row(c), "{c}");
        }
    }

    #[test]
    fn a_line_with_very_many_chords_opens_and_changes_at_once() {
        let song = format!("T\n\n{}", "[C]a".repeat(100_000));
        let start = std::time::Instant::now();
        let mut u = units(&song);
        let v = view_text(&u);
        edit(&mut u, &(v + "b"));
        assert_eq!(song_text(&u), song + "b");
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }

    #[test]
    fn a_title_or_artist_that_looks_like_a_chord_stays_a_name() {
        let song = "A\nBand\n\n[C]la\n";
        assert_eq!(typed(song, &[("Band", "Bands")]), "A\nBands\n\n[C]la\n");
        assert_eq!(typed("Song\nAm\nKey: G\n\n[C]la", &[("Song", "Songs")]), "Songs\nAm\nKey: G\n\n[C]la");
        assert_eq!(typed("Song\nX\n\n[C]la", &[("X", "E")]), "Song\nE\n\n[C]la");
        assert_eq!(typed("Song\nA\nla la", &[("la la", "la li")]), "Song\nA\nla li");
        assert_eq!(typed("Song\n", &[("Song\n", "Song\nG  C"), ("G  C", "G  C\nla la")]), "Song\n[G]la [C]la");
        // a song with no title or artist keeps its first chords
        assert_eq!(view("[C]la\n[G]li"), "[C]la\nG\nli");
        assert_eq!(view("Song\n[G]la la"), "Song\nG\nla la");
        assert_eq!(typed("Song\n[G]la la", &[("la la", "la li")]), "Song\n[G]la li");
        assert_eq!(view("Song\n[G] [C]\n\nla"), "Song\n[G] [C]\n\nla");
    }

    #[test]
    fn chords_never_go_into_details_or_part_names() {
        for under in ["Tempo: 90", "{c: Chorus}", "Refrão", "Refrão:"] {
            let v = format!("T\nB\n\nG C\n{under}\n");
            assert_eq!(read_whole(&v), format!("T\nB\n\n[G] [C]\n{under}\n"));
        }
    }

    #[test]
    fn a_counted_row_is_a_line_of_its_own() {
        assert_eq!(read_whole("T\n\nAm F x4\nla la"), "T\n\n[Am] [F] x4\nla la");
        assert_eq!(view("T\n\n[Am] [F] x4\nla la"), "T\n\nAm F x4\nla la");
        assert_eq!(view("T\n\n[Am][F]\n\nla"), "T\n\nAm F\n\nla");
        assert_eq!(view("T\n\n[Am]la [x2]la"), "T\n\n[Am]la [x2]la");
    }

    #[test]
    fn a_bass_note_can_be_typed() {
        assert_eq!(typed("T\n\n[G]la la [D]la", &[("G  ", "G/"), ("G/", "G/B")]), "T\n\n[G/B]la la [D]la");
    }

    #[test]
    fn the_other_chords_stay_in_place() {
        let old = "x\n     G      D\nthat saved me\n";
        let after = |from: &str, to: &str| {
            let mut t = old.replacen(from, to, 1);
            keep_in_place(old, &mut t);
            t
        };
        assert_eq!(after("     G", "C    G"), "x\nC    G      D\nthat saved me\n");
        assert_eq!(after("     G", "Am     G"), "x\nAm   G      D\nthat saved me\n");
        assert_eq!(after("G ", "G7 "), "x\n     G7     D\nthat saved me\n");
        assert_eq!(after("G ", "G/ "), "x\n     G/     D\nthat saved me\n");
        assert_eq!(after("     G", "      G"), "x\n      G      D\nthat saved me\n", "a space moves them along");
        assert_eq!(after("G ", " "), "x\n            D\nthat saved me\n", "rubbed out");
        assert_eq!(after("that", "thatt"), old.replacen("that", "thatt", 1));
        let mut tight = String::from("G7 D\nla la");
        keep_in_place("G D\nla la", &mut tight);
        assert_eq!(tight, "G7 D\nla la");
        let mut back = String::from("G   D\nla la");
        keep_in_place("G7   D\nla la", &mut back);
        assert_eq!(back, "G    D\nla la");
    }

    /// Whatever the song, opening the view changes nothing, and a letter typed on any line
    /// and taken out again leaves the song as it was.
    #[test]
    fn a_letter_typed_and_taken_out_leaves_the_song() {
        let seeded = crate::library::Library::seeded().songs;
        let songs = [
            "A\nE\nKey: G\n\nIntro:\n[Am][F] [C/G] x4\n\nVerso:\n[F#m7(b5)]A [G#m7(b5)]b [Bbmaj7/D]c\nE\nla la\n[|][G][|]la\n[N.C.]silêncio\n[ C ]x\n[]y\n[z\n",
            "[G]Sem [C]título\r\n[D]la\r\n\r\n{c: Chorus}\r\n[G] [C]\r\n[Verse 2]\r\nação [Am]é   [F]\r\n",
            "\n\nB\nC\nD\n[G]la\n[Am]\nRefrão\n(G)\n| [C] | [D] |\n",
            "",
        ];
        for song in songs.into_iter().chain(seeded.iter().map(|s| s.text.as_str())) {
            let start = units(song);
            assert_eq!(song_text(&start), song);
            let v = view_text(&start);
            let lines: Vec<&str> = v.split('\n').collect();
            for (k, typed) in (0..lines.len()).flat_map(|k| ["z", ":", "[", ""].map(|t| (k, t))) {
                let mut l: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
                l[k] = if typed.is_empty() { String::new() } else { format!("{}{typed}", l[k]) };
                let mut u = start.clone();
                edit(&mut u, &l.join("\n"));
                assert_eq!(view_text(&u), l.join("\n"));
                edit(&mut u, &v);
                assert_eq!(view_text(&u), v);
                if !is_chord_row(lines[k]) {
                    // (a Windows line end is no part of the words)
                    assert_eq!(song_text(&u).replace('\r', ""), song.replace('\r', ""), "line {k}");
                }
            }
        }
    }
}
