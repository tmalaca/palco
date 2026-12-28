//! The order a song is played in, from its `Flow:` line.

use crate::song::{Block, Parsed};

/// Short names a section answers to in a `Flow:` line: its own name, "V1", "C", "B",
/// "PC", "I", "E", "T" (English OnSong style) and the Portuguese chips ("R", "P", "In", "F").
pub fn flow_aliases(name: &str) -> Vec<String> {
    let lower = name.trim().to_lowercase();
    let num: String = lower.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut v = vec![lower.clone(), one_word(&lower)];
    let mut add = |bases: &[&str]| {
        for b in bases {
            v.push(format!("{b}{num}"));
        }
    };
    if lower.starts_with("verse") || lower.starts_with("verso") || lower.starts_with("couplet") || lower.starts_with("estrof") {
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

/// A name as one word of a `Flow:` line.
fn one_word(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace() && *c != ',').collect()
}

/// What to write in the order for the section `name`: `short` ("V1") when it leads to that
/// section of the song, else its whole name.
pub fn flow_word(short: &str, name: &str, sections: &[String]) -> String {
    let t = short.to_lowercase();
    match sections.iter().find(|s| flow_aliases(s).contains(&t)) {
        Some(s) if s == name => short.to_string(),
        _ => one_word(name),
    }
}

/// The section order written in the song's `Flow:` line, if any.
pub fn flow_of(p: &Parsed) -> Option<String> {
    p.meta.extra.iter().find(|(k, _)| k.eq_ignore_ascii_case("flow")).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Rebuild the song in the order given by its `Flow:` line (sections can repeat;
/// sections not named are left out; lines before the first section stay first).
/// Returns None when there is no flow, nothing in it matches or it is absurdly long (the
/// song may come from another device or a web page).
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
    const MAX_SIZE: usize = 2 << 20; // bytes, more or less
    let size = |b: &Block| match b {
        Block::Line(l) => 64 + l.segs.iter().map(|(c, t)| 48 + c.as_ref().map_or(0, |c| c.len()) + t.len()).sum::<usize>(),
        Block::Section(t) | Block::Comment(t) => 64 + t.len(),
        Block::Tab(t) => 64 + t.size(),
        Block::Blank => 64,
    };
    let sizes: Vec<usize> = secs.iter().map(|(_, body)| body.iter().map(size).sum()).collect();
    let mut total = 0;
    let names: Vec<_> = secs.iter().map(|(n, _)| flow_aliases(n)).collect();
    let mut blocks = pre;
    let mut matched = 0;
    for tok in flow.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).take(500) {
        let t = tok.to_lowercase();
        if let Some(i) = names.iter().position(|n| n.contains(&t)) {
            let body = &secs[i].1;
            total += sizes[i];
            if total > MAX_SIZE {
                return None;
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{chords_in, parse};

    #[test]
    fn an_absurd_flow_is_ignored() {
        let text = |times: usize, chorus: String| format!("A\nB\nFlow: {}\n\nChorus:\n{chorus}\n", "C ".repeat(times));
        assert!(apply_flow(&parse(&text(100, "[C]la [G]la\n".repeat(20)))).is_some());
        for chorus in ["la\n".repeat(5000), "la ".repeat(300_000), "[C]".repeat(300_000)] {
            assert!(apply_flow(&parse(&text(500, chorus))).is_none());
        }
    }

    #[test]
    fn flow_order() {
        let p = parse("T\nA\nFlow: V1 C V2 C\n\nVerse 1:\n[G]one\n\nChorus:\n[C]la\n\nVerse 2:\n[D]two\n\nBridge:\n[E]skip");
        let f = apply_flow(&p).unwrap();
        assert_eq!(f.sections(), vec!["Verse 1", "Chorus", "Verse 2", "Chorus"]);
        assert_eq!(chords_in(&p), vec!["G", "C", "D", "E"]);
    }
}
