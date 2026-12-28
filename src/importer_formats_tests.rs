//! Files as other apps write them, and what Palco writes read back. All invented.

use super::*;
use crate::formats::{import_text, to_chords_over_lyrics};
use crate::library::Library;
use crate::pdfout::{songs_pdf, PrintSong};
use crate::song::{parse, to_chordpro, to_plain_lyrics, transpose_text, Block, Enharmonic, Parsed};

fn one(name: &str, text: &str) -> Parsed {
    let imp = from_bytes(name, text.as_bytes());
    assert_eq!(imp.songs.len(), 1, "{imp:#?}");
    parse(&imp.songs[0])
}

/// A song as it is played: every part, line, chord and staff.
fn played(p: &Parsed) -> Vec<String> {
    let show = |b: &Block| match b {
        Block::Section(s) => format!("# {s}"),
        Block::Comment(s) => format!("({s})"),
        Block::Blank => String::new(),
        Block::Tab(t) => format!("{:?} {}", t.chords, t.lines.join("\n")),
        Block::Line(l) => l.segs.iter().map(|(c, t)| c.as_ref().map(|c| format!("[{c}]")).unwrap_or_default() + t).collect::<String>().trim_end().to_string(),
    };
    p.blocks.iter().map(show).filter(|l| !l.is_empty()).collect()
}

fn facts(p: &Parsed) -> String {
    let mut extra = p.meta.extra.clone();
    extra.sort();
    format!("{:?}", crate::song::Meta { extra, ..p.meta.clone() })
}

const FULL: &str = "# written by hand
{title: Rio de Prata}
{subtitle: Do disco Margens}
{artist: Ana Exemplo}
{composer: Rui Inventado}
{album: Margens}
{key: G}
{capo: 3rd fret}
{tempo: 92}
{time: 3/4}
{duration: 3:45}
{copyright: 1999 Editora X}
{meta: ccli 1234}
{textsize: 14}
{comment: Entrada suave}

{start_of_verse: Verso 1}
A [G]margem do [D/F#]rio [Em7]corre
# not sung
{end_of_verse}
{soc}
[G]Rio de [C]prata
{eoc}
{chorus}
{start_of_verse label=\"Verso 2\"}
Segunda [G]parte
{end_of_verse}
{start_of_part: Parte do João}
[C]Outra
{end_of_part}
{sot}
[Am]   [G]
|--0--1--|
|--1--1--|
{eot}
{chorus: Final}
[C] [G] x4
";

#[test]
fn every_common_chordpro_directive() {
    let p = one("rio.cho", FULL);
    let m = &p.meta;
    assert_eq!((m.title.as_str(), m.artist.as_str(), m.key.as_deref()), ("Rio de Prata", "Ana Exemplo", Some("G")));
    assert_eq!((m.capo, m.tempo, m.time, m.duration), (Some(3), Some(92.0), Some((3, 4)), Some(225)));
    assert!(m.extra.contains(&("Ccli".into(), "1234".into())) && m.extra.contains(&("Subtitle".into(), "Do disco Margens".into())));
    assert_eq!(p.sections(), ["Verso 1", "Chorus", "Chorus", "Verso 2", "Parte do João", "Final"]);
    let lines = played(&p);
    assert!(!lines.iter().any(|l| l.contains("not sung") || l.contains("written by hand")), "{lines:?}");
    assert!(lines.contains(&"[(0, \"Am\"), (5, \"G\")] |--0--1--|\n|--1--1--|".to_string()), "{lines:?}");
}

#[test]
fn directives_written_in_other_ways() {
    let p = one("a.cho", "{Title Uma}\n{meta: artist Alguém}\n{ meta: key Em }\n{start_of_verse}\nSem acordes\n{end_of_verse}\n");
    assert_eq!((p.meta.title.as_str(), p.meta.artist.as_str(), p.meta.key.as_deref()), ("Uma", "Alguém", Some("Em")));
    assert_eq!(played(&p), ["# Verse", "Sem acordes"], "the first sung line is no artist");
    let p = one("b.cho", "{t: Uma}\n{st: Alguém}\n[C]x\n");
    assert_eq!(p.meta.artist, "Alguém", "a subtitle is the artist when nothing else says who it is");
    let p = one("c.cho", "{start_of_chorus: align=\"center\"}\n[C]x\n{eoc}\n");
    assert_eq!(p.sections(), ["Chorus"]);
}

#[test]
fn several_songs_and_their_transposition() {
    let t = "{title: Um}\n{key: G}\n{transpose: 2}\n[G]a\n{transpose: -1}\n[G]b\n{new_song: toc=no}\n{title: Dois}\n[G]a\n{ns}\n{meta: title Três}\n[D]Mi\n";
    for t in [t.to_string(), t.replace('\n', "\r\n"), t.replace('\n', "\r")] {
        let imp = from_bytes("x.cho", t.as_bytes());
        let titles: Vec<String> = imp.songs.iter().map(|s| parse(s).meta.title).collect();
        assert_eq!(titles, ["Um", "Dois", "Três"]);
        assert_eq!(imp.shifts, [(0, 2)]);
        assert!(!imp.songs[0].contains("{transpose: 2}"), "or a copy sent on would be shifted twice");
    }
}

#[test]
fn text_from_older_programs_and_from_a_mac() {
    assert_eq!(decode_text(b"\x93Can\xe7\xe3o\x94 d\x92\xc9vora \x96 5\x80\x85"), "“Canção” d’Évora – 5€…");
    let t = "{title: Olá}\n[C]Canção\n";
    for le in [true, false] {
        let b: Vec<u8> = t.encode_utf16().flat_map(|u| if le { u.to_le_bytes() } else { u.to_be_bytes() }).collect();
        assert_eq!(decode_text(&b), t);
    }
    assert_eq!(decode_text("Canc\u{327}a\u{303}o\rJose\u{301}".as_bytes()), "Canção\nJosé");
    let p = one("Canc\u{327}a\u{303}o.txt", "[C]la\n");
    assert_eq!(p.meta.title, "Canção");
}

const OVER: &str = "Sol de Inverno
Marta Exemplo

Tom: Am
Capo: 2ª casa

[Intro] Am  F  C  G

[Verso 1]
Am             F
Quando o sol se esconde

(Am F) 2x

Refrão:
F        G
Sol, sol
";

#[test]
fn chords_over_words_with_names_in_brackets() {
    let p = one("sol.txt", OVER);
    assert_eq!((p.meta.title.as_str(), p.meta.artist.as_str(), p.meta.key.as_deref(), p.meta.capo), ("Sol de Inverno", "Marta Exemplo", Some("Am"), Some(2)));
    assert_eq!(p.sections(), ["Intro", "Verso 1", "Refrão"]);
    assert_eq!(played(&p), ["# Intro", "[Am] [F] [C] [G]", "# Verso 1", "[Am]Quando o sol se[F] esconde", "[(] [Am] [F] [)] 2x", "# Refrão", "[F]Sol, sol [G]"]);
    // a song of words only, with one that is a letter
    assert_eq!(import_text("Só Letra\nAna\n\nEu\nE\ntu"), "Só Letra\nAna\n\nEu\nE\ntu\n");
    // a chord line closed by a directive keeps the directive
    let p = one("x.cho", "{t: X}\n{soc}\nAm  F\n{eoc}\nC\nla\n");
    assert_eq!(played(&p), ["# Chorus", "[Am] [F]", "[C]la"]);
    // chords inside the words: a line that is one letter is sung
    assert!(import_text("T\nA\n\n[C]Eu\nE\n[G]tu\n").contains("\nE\n"));
}

#[test]
fn onsong_writes_the_key_in_brackets() {
    let p = one("x.onsong", "Barco\nBanda\nKey: [D]\nTempo: 88\n\nVerse 1:\nO [D]barco\n");
    assert_eq!((p.meta.key.as_deref(), p.meta.tempo, p.meta.artist.as_str()), (Some("D"), Some(88.0), "Banda"));
    assert!(transpose_text("Barco\nBanda\nKey: [D]\n\n[D]x\n", 2, Enharmonic::Auto).contains("[E]x"));
}

const OPEN: &str = "<?xml version=\"1.0\"?>
<song><title>Luz do Dia</title><author>Ana &amp; Rui</author><key>D</key><capo print=\"true\">3</capo>
<presentation>V1 C V2 C</presentation>
<lyrics>[V]
.D       A   Bm
1A luz do di_a vem
2A noite foi embora

[C]
.G   A
 Bri_lha | sempre
---
;Repetir
</lyrics></song>";

#[test]
fn opensong_verses_written_together() {
    let p = one("Luz (D)", OPEN);
    assert_eq!(p.sections(), ["Verse 1", "Verse 2", "Chorus"]);
    assert_eq!(played(&p), ["# Verse 1", "[D]A luz do[A] di[Bm]a vem", "# Verse 2", "[D]A noite [A]foi [Bm]embora", "# Chorus", "[G]Bri[A]lha  sempre", "(Repetir)"]);
    let order = crate::flow::apply_flow(&p).expect("the order of the parts");
    assert_eq!(order.sections(), ["Verse 1", "Chorus", "Verse 2", "Chorus"]);
}

/// A number that begins the words is not the number of a verse.
#[test]
fn opensong_words_that_begin_with_a_number() {
    let song = |l: &str| played(&one("x", &format!("<song><title>T</title><lyrics>[V]\n{l}\n</lyrics></song>")));
    assert_eq!(song("10,000 reasons\n2 corações"), ["# Verse", "10,000 reasons", "2 corações"]);
    assert_eq!(song("1 coração\n 3 vezes"), ["# Verse", "1 coração", "3 vezes"]);
    assert_eq!(song("100 anos\n1.000 anos\n2.000 anos"), ["# Verse", "100 anos", "1.000 anos", "2.000 anos"]);
    // one verse, or not the first ones, with the number stuck to the words
    assert_eq!(song("1Amazing grace"), ["# Verse 1", "Amazing grace"]);
    assert_eq!(song("1Um\n3Três"), ["# Verse 1", "Um", "# Verse 3", "Três"]);
    for words in ["2x", "3rd day", "1º amor"] {
        assert_eq!(song(words), ["# Verse", words]);
        let chorus = played(&one("x", &format!("<song><title>T</title><lyrics>[C]\n{words}\n</lyrics></song>")));
        assert_eq!(chorus, ["# Chorus", words]);
    }
    // verses written together, one with such a line
    assert_eq!(song("1Um\n2Dois\n10,000 reasons"), ["# Verse 1", "Um", "10,000 reasons", "# Verse 2", "Dois", "10,000 reasons"]);
}

#[test]
fn opensong_sets_name_files_not_titles() {
    let set = "<?xml version='1.0'?>\n<set name='Domingo &amp; Festa'><slide_groups><slide_group type=\"song\" name='Luz (D)' path='Louvor/'/><slide_group\n name=\"Tom&#39;s\" type=\"song\"/><slide_group name=\"Aviso\" type=\"custom\"/></slide_groups></set>";
    let other = OPEN.replace("Luz do Dia", "Tom&apos;s");
    let imp = from_bytes("b.osb", &tests::zip_of(&[("Sets/Domingo", set), ("Songs/Louvor/Luz (D)", OPEN), ("Songs/x", &other), ("Backgrounds/mar.png", "x")]));
    assert!(imp.sheets.is_empty(), "a background is no sheet music");
    let mut lib = Library::default();
    let (ids, sets) = lib.add_imported(imp);
    assert_eq!((sets, lib.sets[0].name.as_str()), (1, "Domingo & Festa"));
    assert_eq!(lib.sets[0].songs, ids);
}

#[test]
fn a_title_without_a_colon_starts_a_song_too() {
    let songs = from_text("{title Um}\n[C]a\n{title Dois}\n[C]b\n").songs;
    assert_eq!(songs.len(), 2, "{songs:?}");
    // the first words are no artist: what is written in the header goes above them
    assert_eq!(crate::formats::body_start("{title Um}\num verso\noutro verso\n"), 1);
}

#[test]
fn a_zip_keeps_its_scans() {
    let imp = from_bytes("x.zip", &tests::zip_of(&[("pasta/Um.cho", "{t: Um}\n[C]a\n"), ("pasta/Folha.png", "png"), ("pasta/Digitalizado.pdf", "%PDF-1.4 nothing"), ("pasta/vazio.txt", "")]));
    assert_eq!(imp.songs.len(), 1);
    assert_eq!(imp.sheets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Digitalizado.pdf", "Folha.png"]);
}

#[test]
fn what_is_sent_reads_back_the_same() {
    for t in [FULL.to_string(), import_text(OVER), import_text(OPEN), "Barco\nBanda\nKey: D\nFlow: V1 C\nKeywords: Mar, Festa\nCCLI: 5\n\nVerse 1:\n[D]x\n\nChorus:\n[G]y\n".into()] {
        let p = parse(&t);
        let back = one("x.chordpro", &to_chordpro(&t));
        assert_eq!(played(&back), played(&p), "{}", to_chordpro(&t));
        let plain = |p: &Parsed| facts(p).replace(", (\"Textsize\", \"14\")", "");
        assert_eq!(plain(&back), plain(&p));
        // chords over the words, as chord sites want them (the title goes in another box)
        let site = one("x.txt", &format!("{}\n{}\n\n{}", p.meta.title, p.meta.artist, to_chords_over_lyrics(&t)));
        assert_eq!(site.meta.key, p.meta.key);
        assert_eq!(crate::song::chords_in(&site), crate::song::chords_in(&p));
        // (a name of its own in brackets, "[Parte do João]", is only known to the site)
        assert!(site.sections().len() + 1 >= p.sections().len(), "{:?} {:?}", site.sections(), p.sections());
    }
    assert!(!to_plain_lyrics("T\nA\n\n[C] [G] x4\n[C]la\n").contains("x4"));
    let up = transpose_text("{Title: T}\n{Key: G}\n{meta: key G}\n[G]a\n", 2, Enharmonic::Auto);
    assert_eq!(up, "{Title: T}\n{key: A}\n{key: A}\n[A]a\n");
}

#[test]
fn a_printed_song_reads_back_in_every_language() {
    let text = "Uma Canção com um Nome Mesmo Muito Comprido que Não Cabe Numa Linha Só do Papel\nBanda “Azul”\nKey: Bb\nCapo: 3\nTempo: 92\nTime: 6/8\nDuration: 3:45\n\nIntro:\n[Bb] [F/A] [Gm7] x2\n\nVerso 1:\nO [Bb]sol d’inverno [F/A]nasce – e [Gm7]fica\n(Devagar)\nLinha sem acordes\n\nRefrão:\n[Eb]Canta [F]Šárka\n";
    for lang in 0..crate::i18n::LANGUAGES.len() {
        crate::i18n::set_language(lang);
        let pdf = songs_pdf("x", &[PrintSong { text: text.into(), shift: 0, number: None, ..Default::default() }], None, Enharmonic::Auto);
        let ends = String::from_utf8_lossy(&pdf).split("/F2 20.0 Tf").skip(1).map(|l| l.split(") Tj").next().unwrap().len()).max();
        assert!(ends < Some(80), "a long title goes on in the next line, not off the page");
        let songs = from_bytes("x.pdf", &pdf).songs;
        assert_eq!(songs.len(), 1, "{songs:#?}");
        let (p, was) = (parse(&songs[0]), parse(text));
        assert_eq!(p.meta.title, was.meta.title);
        assert_eq!((&p.meta.artist, &p.meta.key, p.meta.capo, p.meta.tempo, p.meta.time), (&was.meta.artist, &was.meta.key, was.meta.capo, was.meta.tempo, was.meta.time), "{lang}");
        assert_eq!(p.sections(), was.sections());
        assert_eq!(played(&p), played(&was), "{}", songs[0]);
    }
}

#[test]
fn pasted_charts() {
    let read = |t: &str, convert| pasted_songs(t, convert).into_iter().flat_map(|i| i.songs).collect::<Vec<_>>();
    // the chords of a first line keep their columns, and dashes divide only on their own line
    let s = read("    C     G\nUma linha aqui\n---\r\nOutra\nAna\n\n[Verse 1]\nC\nla\n--- fim ---\n-----\n{t: A}\n[C]a\n{ns}\n{t: B}\n[C]b\n", true);
    assert_eq!(s.len(), 4, "{s:#?}");
    assert_eq!(s[0], "Uma [C]linha [G]aqui\n");
    assert!(s[1].contains("[C]la\n--- fim ---"), "{}", s[1]);
    assert_eq!(read("T\n\nC  G\nla la\n", false), ["T\n\nC  G\nla la\n"]);
    assert_eq!(parse(&read(OPEN, true)[0]).meta.title, "Luz do Dia");
}

#[test]
fn a_long_printed_line_keeps_its_chords_whole_and_over_their_words() {
    // each chord starts at its word; one is longer than the word before the end of the line
    let words = "uma linha de palavras que nunca mais acaba e que tem de continuar na linha de baixo sem perder nada do que se toca enquanto se canta devagar";
    for from in 0..words.split(' ').count() {
        let text: String = words.split(' ').enumerate().map(|(i, w)| if i == from || i == from + 4 { format!("[F#m7(11)]{w} ") } else { format!("{w} ") }).collect();
        let pdf = songs_pdf("x", &[PrintSong { text: format!("T\nAna\n\n{text}"), shift: 0, number: None, ..Default::default() }], None, Enharmonic::Auto);
        let back = from_bytes("x.pdf", &pdf).songs;
        let got = played(&parse(&back[0])).join(" ");
        assert_eq!(got.split_whitespace().collect::<Vec<_>>(), text.split_whitespace().collect::<Vec<_>>(), "{from}");
    }
}

#[test]
fn a_folder_of_the_persons_own_keeps_its_scans() {
    let imp = from_bytes("x.zip", &tests::zip_of(&[("My Songs/Um.cho", "{t: Um}\n[C]a\n"), ("My Songs/Folha.png", "png")]));
    assert_eq!((imp.songs.len(), imp.sheets.len()), (1, 1));
}

/// Read at every frame: long tags that differ only at the end are not compared one by one.
#[test]
fn many_long_tags_alike_are_read_at_once() {
    let text = format!("Um\nTags: {}\n\nla\n", (0..4000).map(|i| format!("{}{}", "a".repeat(250), i % 299)).collect::<Vec<_>>().join(","));
    let quickest = (0..3).map(|_| {
        let t = std::time::Instant::now();
        assert_eq!(crate::song::parse(&text).meta.tags.len(), 299);
        t.elapsed().as_secs_f32()
    });
    let quickest = quickest.fold(f32::MAX, f32::min);
    assert!(quickest < 0.3, "{quickest} s");
}
