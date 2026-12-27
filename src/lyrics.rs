//! The words of a song, without chords: looked for on the internet (LRCLIB, a
//! free and open lyrics library; then sixteen other sites, see `lyricsites`)
//! and made ready to be a song.

use crate::i18n::tr;
use crate::song;
use crate::lyricsites;
use crate::webimport::{fetch_quick, url_encode};
use std::collections::BTreeSet;
use std::sync::mpsc::{channel, Receiver};

/// One song whose lyrics were found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub seconds: f32,
    pub text: String,
    /// the site it came from
    pub source: &'static str,
    /// title and artist are the ones asked for (not just something alike)
    pub sure: bool,
}

pub type Answer = Result<Vec<Found>, String>;

/// Look for the lyrics on another thread.
pub fn find(title: &str, artist: &str) -> Receiver<Answer> {
    let (tx, rx) = channel();
    let (t, a) = (title.to_string(), artist.to_string());
    std::thread::spawn(move || {
        let _ = tx.send(search(&t, &a));
    });
    rx
}

/// The lyrics found, the right song first. An empty list = nothing found; an
/// error only when no site could be asked.
pub fn search(title: &str, artist: &str) -> Answer {
    let (t, a) = (core(title), core(artist));
    let mut asks: Vec<String> = Vec::new();
    if !a.is_empty() && !t.is_empty() {
        asks.push(format!("track_name={}&artist_name={}", url_encode(&t), url_encode(&a)));
    }
    for q in [format!("{a} {t}"), t.clone()] {
        let q = format!("q={}", url_encode(q.trim()));
        if q != "q=" && !asks.contains(&q) {
            asks.push(q);
        }
    }
    if asks.is_empty() {
        return Err(tr("escreva primeiro o título da música").to_string());
    }
    let first = asks[0].clone();
    let mut all: Vec<Found> = Vec::new();
    let mut failed = None;
    for q in asks {
        match fetch_quick(&format!("https://lrclib.net/api/search?{q}")) {
            Ok(body) => all.extend(read_lrclib(&body)),
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
        if all.iter().any(|f| is_the_song(f, title, artist)) {
            break;
        }
    }
    if !all.iter().any(|f| is_the_song(f, title, artist)) {
        let (more, reached) = lyricsites::ask_all(title, artist);
        all.extend(more);
        // it may have been only a busy moment
        if failed.is_some() && !all.iter().any(|f| is_the_song(f, title, artist)) {
            if let Ok(body) = fetch_quick(&format!("https://lrclib.net/api/search?{first}")) {
                all.extend(read_lrclib(&body));
            }
        }
        failed = failed.filter(|_| !reached);
    }
    let out = ranked(all, title, artist);
    match failed {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok(out),
    }
}

/// The words of a song's text: no title, artist, notes or chords.
pub(crate) fn chart_words(text: &str) -> String {
    let song = song::parse(text);
    let heads = [song.meta.title.as_str(), song.meta.artist.as_str()];
    let mut top = true;
    let body: Vec<&str> = text
        .lines()
        .filter(|l| {
            let l = l.trim();
            if l.starts_with('{') || (top && (l.is_empty() || heads.contains(&l) || song::meta_line(l).is_some() || l.starts_with("Tom:"))) {
                return false;
            }
            top = false;
            true
        })
        .collect();
    words_only(&body.join("\n"))
}

fn read_lrclib(body: &str) -> Vec<Found> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let s = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or("").trim().to_string();
    let one = |x: &serde_json::Value| {
        let text = tidy(x["plainLyrics"].as_str().unwrap_or(""));
        (!text.is_empty()).then(|| Found { title: s(x, "trackName"), artist: s(x, "artistName"), album: s(x, "albumName"), seconds: x["duration"].as_f64().unwrap_or(0.0) as f32, text, source: "LRCLIB", sure: false })
    };
    v.as_array().map(|l| l.iter().filter_map(one).collect()).unwrap_or_default()
}

/// Do two texts say the same (but for a few words, commas or a repeated line)?
fn alike(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    let (x, y): (BTreeSet<_>, BTreeSet<_>) = (a.iter().collect(), b.iter().collect());
    let (few, many) = (a.len().min(b.len()), a.len().max(b.len()));
    x == y && few * 10 >= many * 9 || (x.len() > 12 && x.intersection(&y).count() * 100 >= x.len().max(y.len()) * 88 && few * 100 >= many * 88)
}

/// Right songs first, studio versions before live ones, each text once.
fn ranked(mut all: Vec<Found>, title: &str, artist: &str) -> Vec<Found> {
    let asked = words(&format!("{title} {artist}"));
    for f in &mut all {
        // lyrics.ovh does not say which song it found: never taken as certain
        f.sure = f.source != lyricsites::OVH && is_the_song(f, title, artist);
    }
    // nothing in common with what was asked: noise
    all.retain(|f| f.sure || words(&format!("{} {}", f.title, f.artist)).iter().any(|w| w.len() > 2 && asked.contains(w)));
    let other_version = |f: &Found| words(&format!("{} {}", f.title, f.album)).iter().any(|w| ["live", "vivo", "acoustic", "acustico", "remix", "karaoke"].contains(&w.as_str()) && !asked.contains(w));
    all.sort_by_key(|f| (!f.sure, other_version(f), !f.text.contains("\n\n"), lyricsites::place(f.source)));
    // a text other sites have too comes before one that only one site has
    let mut kept: Vec<(usize, Found)> = Vec::new();
    for f in all {
        match kept.iter_mut().find(|(_, k)| alike(&k.text, &f.text)) {
            Some(k) => k.0 += usize::from(k.1.source != f.source && f.sure),
            None => kept.push((0, f)),
        }
    }
    kept.sort_by_key(|(more, f)| (!f.sure, other_version(f), *more == 0));
    kept.truncate(12);
    kept.into_iter().map(|(_, f)| f).collect()
}

/// What may be between a song and its artist, in one line.
pub(crate) const JOINS: [&str; 7] = ["de", "do", "da", "dos", "das", "by", "por"];

/// Lowercase words without accents or punctuation.
pub(crate) fn words(s: &str) -> Vec<String> {
    crate::pdftext::fold(s).replace(['\'', '’'], "").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The same without the last "s" of the longer words.
pub(crate) fn singular(s: &str) -> Vec<String> {
    words(s).into_iter().map(|w| if w.len() > 3 { w.trim_end_matches('s').to_string() } else { w }).collect()
}

/// A title without what is not its name: "(Ao Vivo)", "[Remastered]",
/// "feat. Fulano", "- Remastered 2011", "| Canal".
pub(crate) fn core(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.split('|').next().unwrap_or("").chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let low = out.to_lowercase();
    let same = low.len() == out.len();
    let cut = [" feat.", " feat ", " ft.", " ft ", " - remaster", " - ao vivo", " - live"].iter().filter_map(|m| low.find(m)).min();
    if let (Some(i), true) = (cut, same) {
        if out.is_char_boundary(i) {
            out.truncate(i);
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // a name that is all in brackets stays as it is
    if out.is_empty() {
        s.replace(['(', ')', '[', ']', '{', '}', '|'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        out
    }
}

/// Is this the song asked for? With no artist known, only when the title asked
/// holds both ("Rui Veloso Porto Sentido").
pub(crate) fn is_the_song(f: &Found, title: &str, artist: &str) -> bool {
    let within = |a: &[String], b: &[String]| a.iter().all(|w| b.contains(w));
    let same_title = |a: &str, b: &str| {
        let (a, b) = (words(&core(a)), words(&core(b)));
        !a.is_empty() && (a.concat() == b.concat() || (within(&a, &b) && within(&b, &a)))
    };
    let same_artist = |a: &str, b: &str| {
        // "Irmãos Verdade" is "Irmãos Verdades"
        let (a, b) = (singular(a), singular(b));
        // "GNR" and "GNR & Isabel Silvestre"; "D.A.M.A" and "DAMA"
        !a.is_empty() && !b.is_empty() && (a.concat() == b.concat() || within(&a, &b) || within(&b, &a))
    };
    // some entries repeat the artist in the title: "D.A.M.A - Era Eu"
    let ft = f.title.split_once(" - ").filter(|(a, _)| same_artist(a, &f.artist)).map_or(f.title.as_str(), |x| x.1);
    if artist.trim().is_empty() {
        let (q, t, a) = (singular(&core(title)), singular(&core(ft)), singular(&f.artist));
        // "Garota Atrevida dos Irmãos Verdade"
        let joins = |w: &str| w == "e" || JOINS.contains(&w);
        return !t.is_empty() && !a.is_empty() && within(&t, &q) && within(&a, &q) && q.iter().all(|w| t.contains(w) || a.contains(w) || joins(w));
    }
    (same_title(ft, title) && same_artist(&f.artist, artist))
        // a video called "Title - Artist"
        || (same_title(ft, artist) && same_artist(&f.artist, title))
}

/// Lyrics from a site as the app writes them: "[Chorus]" becomes "Chorus:",
/// nothing in them reads as a chord or a style mark, one blank line between
/// stanzas.
pub fn tidy(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let l = raw.trim().trim_start_matches(['*', '/', '>', '&', '!']).trim();
        let whole = l.strip_prefix('[').and_then(|x| x.strip_suffix(']'));
        // "[Verse 2: Rihanna]"
        let name = whole.map(|x| x.split(':').next().unwrap_or("").trim());
        // "Refrão: Hey, garota": the name goes on a line of its own
        let l = match l.split_once(':') {
            Some((n, sung)) if !sung.trim().is_empty() && ["refrao", "refrão", "coro", "chorus", "ponte", "bridge"].contains(&n.trim().to_lowercase().as_str()) => {
                lines.push(format!("{}:", n.trim()));
                sung.trim()
            }
            _ => l,
        };
        lines.push(match name {
            Some(n) if !n.contains(['[', ']']) && crate::studio::heading_part(&format!("{n}:")).is_some() => format!("{n}:"),
            _ => l.replace(['[', '{'], "(").replace([']', '}'], ")"),
        });
    }
    // every line followed by a blank one: the stanzas are where there are more
    let doubled = lines.iter().filter(|l| !l.is_empty()).count() >= 6 && !lines.windows(2).any(|w| !w[0].is_empty() && !w[1].is_empty());
    let mut out: Vec<String> = Vec::new();
    let mut blanks = 0;
    for l in lines {
        if l.is_empty() {
            blanks += 1;
            continue;
        }
        if blanks > usize::from(doubled) && !out.is_empty() {
            out.push(String::new());
        }
        blanks = 0;
        out.push(l);
    }
    out.join("\n")
}

/// Only the words of what was typed or pasted: chords (over the lines or in
/// brackets) and tablature are left out.
pub fn words_only(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    // "Am  F  C": letter names only ("la la la" is sung)
    let chords = |l: &str| song::is_chord_line(l) && l.split_whitespace().any(|w| w.starts_with(|c: char| c.is_ascii_uppercase())) && l.split_whitespace().all(|w| !w.starts_with(|c: char| c.is_alphabetic()) || w.starts_with(['A', 'B', 'C', 'D', 'E', 'F', 'G']));
    let many = |l: &str| l.split_whitespace().count() > 1;
    // a lone "E" or "Em" is a chord only in a text that has lines of chords
    let chart = text.lines().any(|l| many(l) && chords(l));
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        if crate::tab::is_tab_line(l) || (chords(l) && (many(l) || chart)) {
            continue;
        }
        let mut line = String::new();
        let mut rest = l;
        while let Some((before, after)) = rest.split_once('[') {
            line.push_str(before);
            match after.split_once(']') {
                Some((c, r)) if song::parse_chord(c.trim()).is_some() => rest = r,
                Some((c, r)) => {
                    line.push_str(&format!("[{c}]"));
                    rest = r;
                }
                None => {
                    line.push('(');
                    rest = after;
                }
            }
        }
        line.push_str(rest);
        // a line that only had chords in brackets
        if line.trim().is_empty() && !l.trim().is_empty() {
            continue;
        }
        let whole = line.trim().starts_with('[') && line.trim().ends_with(']') && line.matches('[').count() == 1;
        out.push(if whole { line.trim().to_string() } else { line.replace('[', "(").replace(']', ")").trim_end().to_string() });
    }
    out.join("\n").trim_matches('\n').trim_end().to_string()
}

/// The text of a song that has only lyrics.
pub fn song_text(title: &str, artist: &str, lyrics: &str) -> String {
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (t, a, body) = (one_line(title), one_line(artist), words_only(lyrics));
    let plain = if a.is_empty() { format!("{t}\n\n{body}\n") } else { format!("{t}\n{a}\n\n{body}\n") };
    let m = song::parse(&plain).meta;
    if m.title == t && m.artist == a {
        return plain;
    }
    // a name that would read as something else ("Tempo: a canção", "[Sic]")
    let safe = |s: &str| s.replace(['{', '}'], "");
    let artist = if a.is_empty() { String::new() } else { format!("{{artist: {}}}\n", safe(&a)) };
    format!("{{title: {}}}\n{artist}\n{body}\n", safe(&t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(title: &str, artist: &str) -> Found {
        Found { title: title.into(), artist: artist.into(), text: "a\nb".into(), ..Default::default() }
    }

    #[test]
    fn the_song_asked_for() {
        assert!(is_the_song(&f("Às Vezes", "D.A.M.A."), "As vezes", "D.A.M.A"));
        assert!(is_the_song(&f("As Vezes", "D.a.M.A, D.a.M.A"), "Às Vezes (Official Video)", "DAMA") || is_the_song(&f("As Vezes", "D.A.M.A"), "Às Vezes", "DAMA"));
        assert!(is_the_song(&f("D.A.M.A - Era Eu", "D.A.M.A"), "Era Eu", "D.A.M.A"));
        assert!(is_the_song(&f("Pronúncia do Norte", "GNR"), "Pronuncia do Norte (Ao Vivo)", "GNR & Isabel Silvestre"));
        assert!(is_the_song(&f("Exemplo - Remastered 2011", "Banda"), "Exemplo", "Banda"));
        // a video called "Title - Artist"
        assert!(is_the_song(&f("Noite", "Banda Exemplo"), "Banda Exemplo", "Noite"));
        // everything in the title
        assert!(is_the_song(&f("Porto Sentido", "Rui Veloso"), "Rui Veloso Porto Sentido", ""));
        assert!(is_the_song(&f("Garota Atrevida", "Irmãos Verdades"), "garota atrevida", "irmaos verdade"));
        assert!(is_the_song(&f("Garota Atrevida", "Irmãos Verdades"), "garota atrevida dos irmaos verdade", ""));
        // others
        assert!(!is_the_song(&f("Bem Vindo a Casa.", "Slow J"), "Casa", "Slow J"));
        assert!(!is_the_song(&f("Casa", "Outra Banda"), "Casa", "Slow J"));
        assert!(!is_the_song(&f("Casa", "Slow J"), "Casa", ""));
    }

    #[test]
    fn right_song_first_and_each_text_once() {
        let mut live = f("Noite", "Banda");
        live.album = "Ao Vivo".into();
        live.text = "outra\nletra".into();
        let mut again = f("Noite", "Banda");
        again.text = "A,\nb!".into();
        let r = ranked(vec![f("Dia Sem Noite", "Outros"), live.clone(), f("Noite", "Banda"), again, f("Nada", "Ninguém")], "Noite", "Banda");
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(r[0].sure && r[0].album.is_empty());
        assert_eq!(r[1].album, "Ao Vivo");
    }

    #[test]
    fn answers_are_read() {
        let r = read_lrclib(r#"[{"trackName":"T","artistName":"A","albumName":"B","duration":61.5,"instrumental":false,"plainLyrics":"um\r\ndois\n\n\n[Chorus: X]\ntrês [x2]\n"},{"trackName":"I","artistName":"A","instrumental":true,"plainLyrics":null}]"#);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].text.as_str(), r[0].seconds), ("um\ndois\n\nChorus:\ntrês (x2)", 61.5));
        assert!(read_lrclib("<html>").is_empty());
    }

    #[test]
    fn a_chart_gives_its_words() {
        assert_eq!(chart_words("Noite\nBanda\nTom: G\n\n[Refrão]\nG     D\nUma linha\nOutra"), "[Refrão]\nUma linha\nOutra");
    }

    #[test]
    fn a_blank_after_every_line() {
        assert_eq!(tidy("1\n\n2\n\n3\n\n\n4\n\n5\n\n6"), "1\n2\n3\n\n4\n5\n6");
        assert_eq!(tidy("\n\n1\n2\n\n3\n\n"), "1\n2\n\n3");
    }

    #[test]
    fn only_the_words_are_kept() {
        assert_eq!(words_only("Am      F\nOlá mundo\nC\nadeus\n\n[Refrão]\n[G]La la [Am]la [x2]\n[C] [G]"), "Olá mundo\nadeus\n\n[Refrão]\nLa la la (x2)");
        // sung, not chords
        assert_eq!(words_only("La la la\nE\ntu"), "La la la\nE\ntu");
        assert_eq!(words_only("la la la la\nDo Mi\n"), "la la la la\nDo Mi");
    }

    #[test]
    fn a_song_of_words_alone() {
        let t = song_text(" Noite  de Verão ", "Banda", "Primeira linha\nsegunda\n\nRefrão:\nterceira\n");
        assert_eq!(t, "Noite de Verão\nBanda\n\nPrimeira linha\nsegunda\n\nRefrão:\nterceira\n");
        for (t, a) in [("Noite", ""), ("Tempo: a canção", "Banda"), ("Uma [Sic] Outra", "Refrão"), ("Final:", "Banda")] {
            let p = song::parse(&song_text(t, a, "uma\nduas"));
            assert_eq!((p.meta.title.as_str(), p.meta.artist.as_str()), (t, a));
            assert_eq!(p.blocks.iter().filter(|b| matches!(b, song::Block::Line(_))).count(), 2, "{t} {:?}", p.blocks);
        }
    }

    /// `cargo test --lib live_lyrics -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_lyrics() {
        let asks = [
            ("Ouvi Dizer", "Ornatos Violeta"),
            ("Às Vezes", "D.A.M.A"),
            ("Às Vezes", "DAMA"),
            ("Casa", "Slow J"),
            ("Rui Veloso Porto Sentido", ""),
            ("Xutos & Pontapés", "Contentores"),
            ("Pronúncia do Norte (Official Video)", "GNR"),
            ("Yellow", "Coldplay"),
            ("garota atrevida", "irmaos verdade"),
            ("garota atrevida dos irmaos verdade", ""),
            ("Porto Sentido", ""),
            ("Qzxv Wkjh Nada", "Ptrqz"),
        ];
        let jobs: Vec<_> = asks.iter().map(|(t, a)| (t, a, find(t, a))).collect();
        let mut sure = 0;
        for (t, a, rx) in jobs {
            let r = rx.recv().unwrap();
            match &r {
                Ok(l) => println!("{t} / {a}: {} {:?}", l.len(), l.first().map(|f| (f.sure, &f.title, &f.artist, f.text.lines().next().unwrap_or("").to_string(), f.text.matches("\n\n").count()))),
                Err(e) => println!("{t} / {a}: ERR {e}"),
            }
            sure += r.is_ok_and(|l| l.first().is_some_and(|f| f.sure)) as usize;
        }
        assert!(sure >= 8, "{sure}");
    }
}
