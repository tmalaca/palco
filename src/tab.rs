//! Tablature inside a chart: the staff kept as it was written, with the chords above it.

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
pub(crate) fn only_chords(l: &str) -> Option<Vec<(usize, String)>> {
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
    /// The first string again: `line` begins another staff.
    pub(crate) fn ends_before(&self, line: &str) -> bool {
        let first = |l: &str| l.trim_start().chars().next();
        self.lines.len() >= if line.trim_start().starts_with('E') { 6 } else { 4 } && first(&self.lines[0]) == first(line)
    }

    /// Bytes it takes, more or less.
    pub(crate) fn size(&self) -> usize {
        self.chords.iter().map(|(_, c)| 32 + c.len()).sum::<usize>() + self.lines.iter().map(|l| 24 + l.len()).sum::<usize>()
    }

    pub(crate) fn to_chordpro(&self) -> String {
        let (mut above, mut col) = (String::new(), 0);
        for (at, c) in &self.chords {
            above += &" ".repeat(at.saturating_sub(col));
            above += &format!("[{c}]");
            col = at.max(&col) + c.chars().count();
        }
        if !above.is_empty() {
            above.push('\n');
        }
        format!("{above}{{start_of_tab}}\n{}\n{{end_of_tab}}\n", self.lines.join("\n"))
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlyrics::convert_chords_over_lyrics;
    use crate::song::{chords_in, parse, to_chordpro, to_plain_lyrics, Block};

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
        assert_eq!(crate::above::song_text(&crate::above::units(&text)), text);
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
        assert!(!is_tab_line("E | A | D - G - A - B") && !is_tab_line("Amor - - - -") && !is_tab_line("F|---"));
        assert!(is_tab_line("Eb|--3--|") && is_tab_line("  D|-0-0-0-|"));
    }

    fn shown(text: &str) -> Vec<String> {
        let one = |b: &Block| match b {
            Block::Section(s) => format!("# {s}"),
            Block::Tab(t) => format!("tab {} {}", t.chords.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join(" "), t.lines.join("/")),
            Block::Line(l) => l.segs.iter().map(|(c, t)| c.as_ref().map(|c| format!("[{c}]")).unwrap_or_default() + t).collect(),
            Block::Comment(c) => format!("({c})"),
            Block::Blank => String::new(),
        };
        parse(text).blocks.iter().map(one).filter(|s| !s.is_empty()).collect()
    }

    /// {sot} that nobody closed goes only as far as the next part.
    #[test]
    fn a_new_part_ends_a_tab_left_open() {
        let sung = ["[C]Canta co[G]migo", "outra linha"];
        for (part, name) in [("{soc}", "Chorus"), ("{sov: Verso 2}", "Verso 2"), ("{start_of_intro}", "Intro"), ("{c: Refrão}", "Refrão"), ("Refrão:", "Refrão"), ("[Refrão]", "Refrão"), ("Refrão", "Refrão")] {
            let text = format!("{{t: T}}\n{{sot}}\n|--3--|\n{part}\n{}\n{{sot}}\n|--5--|\n{{eot}}\n", sung.join("\n"));
            let name = format!("# {name}");
            assert_eq!(shown(&text), ["tab  |--3--|", &name, sung[0], sung[1], "tab  |--5--|"], "{part}");
            assert!(to_plain_lyrics(&text).contains("Canta comigo\noutra linha"), "{part}");
        }
        // one that is closed keeps everything up to its end
        assert_eq!(shown("{t: T}\n{sot}\n|--3--|\nSolo:\n|--5--|\n{eot}\nla"), ["tab  |--3--|/Solo:/|--5--|", "la"]);
    }

    /// A song may come from anybody, and is read at each frame.
    #[test]
    fn a_text_full_of_one_mark_is_read_at_once() {
        let marks = ["{sog}", "{sot}", "{eot}", "{soc}", "{c: x}", "{meta: title x}", "{title x}", "{comment: Verso}", "|--3--|", "[Am]", "[C] [G]", "Verso 1:", "a:", "Am C", "{sot}\n|-3-|", "{sot}\n[Am]", "{sog}\nla", "[", "{", "&red:", "*a", "Key: G", "---", "1a"];
        // and what is different in each: tags, details, parts, chords
        let each = |f: fn(usize) -> String| (0..12_000).map(f).collect::<String>();
        let different = [each(|n| format!("Tags: {n}\n")), format!("Tags: {}\n", each(|n| format!("{n},"))), each(|n| format!("campo{n}: x\n")), each(|n| format!("{{x{n}: y}}\n")), each(|n| format!("Verso {n}:\n[C{n}]la\n"))];
        let texts = marks.iter().map(|m| format!("{m}\n").repeat(100_000 / (m.len() + 1))).chain(different);
        for text in texts.map(|t| format!("T\n{t}")) {
            let m: String = text.chars().skip(2).take(20).collect();
            let t = std::time::Instant::now();
            parse(&text);
            assert!(t.elapsed().as_secs_f32() < 2.0, "{m}: {:?}", t.elapsed());
        }
    }

    #[test]
    fn lines_of_chords_in_a_tab_are_all_kept() {
        let rows = "[Am] [F]\n[C] [G]\n[Dm]\n";
        for staff in ["|--3--|", "e|--3--|"] {
            let got = shown(&format!("{{t: T}}\n{{sot}}\n{rows}{staff}\n{{eot}}\n"));
            assert_eq!(got, ["[Am] [F]", "[C] [G]", &format!("tab Dm {staff}")]);
        }
        assert_eq!(shown("{t: T}\n[Am]\n{sot}\n[C]\n|--3--|\n{eot}\n"), ["[Am]", "tab C |--3--|"]);
        // and before another part, when the tab was left open
        assert_eq!(shown("{t: T}\n{sot}\n|--3--|\n[Am]\nRefrão:\nla\n"), ["tab  |--3--|", "[Am]", "# Refrão", "la"]);
        assert_eq!(shown("{t: T}\n[Am]\n{sot}\n{eot}\nla\n"), ["[Am]", "la"]);
    }
}
