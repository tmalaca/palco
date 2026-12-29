//! Bringing songs in and sending them out, by the buttons a person presses.

use super::tests::app;
use super::*;
use egui_kittest::Harness;

type App = Harness<'static, PalcoApp>;

/// A folder of its own for one test, gone at the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("palco-import-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        Folder(d)
    }

    fn file(&self, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, data).unwrap();
        p
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The app in English on a tall screen, with folders of its own.
fn tall(dir: &Folder) -> App {
    let mut h = app();
    h.set_size(vec2(430.0, 2200.0));
    let a = h.state_mut();
    a.lib.settings.language = crate::i18n::ENGLISH;
    a.files_dir = Some(dir.0.join("files"));
    a.export_dir = Some(dir.0.join("out"));
    h.run_steps(3);
    h
}

fn shown(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect().intersect(clip))),
        Shape::Vec(v) => v.iter().for_each(|s| shown(s, clip, out)),
        _ => {}
    }
}

/// What is written on the screen, and where.
fn texts(h: &App) -> Vec<(String, Rect)> {
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| shown(&s.shape, s.clip_rect, &mut out));
    out.retain(|(_, r)| r.is_positive());
    out
}

fn sees(h: &App, part: &str) -> bool {
    texts(h).iter().any(|(t, _)| t.contains(part))
}

/// Press what has this written on it. Returns what went to the clipboard.
fn press(h: &mut App, label: &str) -> Option<String> {
    let label = tr(label);
    let at = texts(h).iter().rfind(|(t, _)| t == label).unwrap_or_else(|| panic!("no {label:?} in {:?}", texts(h).iter().map(|t| &t.0).collect::<Vec<_>>())).1.center();
    let mut copied = None;
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
        for c in &h.output().platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                copied = Some(t.clone());
            }
        }
    }
    h.run_steps(3);
    // a PDF is made beside the screen
    while h.state().printing.is_some() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.run_steps(1);
    }
    copied
}

const SONG: &str = "Rio de Prata\nAna Exemplo\nKey: G\nTempo: 92\n\nVerso 1:\n[G]Corre o [D]rio\n\nRefrão:\n[C] [D] x2\n[G]Leva-me\n";

#[test]
fn every_way_to_share_a_song_gives_the_key_on_the_screen() {
    let dir = Folder::new();
    let mut h = tall(&dir);
    let a = h.state_mut();
    let id = a.lib.add_song(SONG.into());
    a.open_song(id, 0.);
    a.lib.song_mut(id).unwrap().transpose = 2;
    let si = a.lib.push_set("Domingo", false, vec![id]);
    a.active_set = Some(si);
    a.lib.sets[si].keys.insert(id, 5);
    a.panel = Some(Panel::Share);
    h.run_steps(3);
    // in the set the song is in C: G and 5 semitones
    let pro = press(&mut h, "Copiar como ChordPro").unwrap();
    assert!(pro.contains("{key: C}") && pro.contains("[C]Corre o [G]rio"), "{pro}");
    let text = press(&mut h, "Copiar como texto com acordes").unwrap();
    assert!(text.contains("Key: C") && text.contains("[C]Corre"), "{text}");
    let words = press(&mut h, "Copiar só a letra").unwrap();
    assert_eq!(words, "Rio de Prata\nAna Exemplo\n\nVerso 1:\nCorre o rio\n\nRefrão:\nLeva-me\n");
    let site = press(&mut h, "Enviar para o Cifra Club").unwrap();
    assert_eq!(site, "Tom: C\n\n[Verso 1]\nC       G\nCorre o rio\n\n[Refrão]\nF G x2\nC\nLeva-me");
    let sent = press(&mut h, "Enviar letra e acordes (WhatsApp, e-mail…)").unwrap();
    assert_eq!(sent, pro);
    let list = press(&mut h, "Copiar lista do alinhamento").unwrap();
    assert!(list.contains("1. Rio de Prata — Ana Exemplo (C)"), "{list}");
    // the files, each read back as the song
    let out = dir.0.join("out");
    for (button, name) in [("Guardar .onsong", "Rio de Prata.onsong"), ("Guardar .chordpro", "Rio de Prata.chordpro"), ("Guardar como PDF", "Rio de Prata.pdf")] {
        press(&mut h, button);
        assert!(sees(&h, name), "it says where {name} is");
        let imp = crate::importer::from_bytes(name, &std::fs::read(out.join(name)).unwrap());
        let p = song::parse(&imp.songs[0]);
        assert_eq!((p.meta.title.as_str(), p.meta.artist.as_str(), p.meta.key.as_deref(), p.meta.tempo), ("Rio de Prata", "Ana Exemplo", Some("C"), Some(92.)), "{name}");
        assert_eq!((song::chords_in(&p), p.sections()), (vec!["C".to_string(), "G".into(), "F".into()], vec!["Verso 1".to_string(), "Refrão".into()]), "{name}");
    }
    press(&mut h, "Guardar .txt (só letra)");
    assert_eq!(std::fs::read_to_string(out.join("Rio de Prata.txt")).unwrap(), words);
    press(&mut h, "Guardar como imagem (PNG)");
    assert!(image::open(out.join("Rio de Prata.png")).unwrap().width() >= 1000);
    let all = crate::tf!("PDF do alinhamento \"{name}\"", name = "Domingo");
    press(&mut h, &all);
    assert_eq!(crate::sheet::page_count(&out.join("Domingo.pdf")), 2, "the list and the song");
    press(&mut h, "Imprimir");
    press(&mut h, "Imprimir o alinhamento");
}

#[test]
fn a_package_opens_its_set_and_never_hides_behind_an_older_one() {
    let dir = Folder::new();
    let mut other = Library::default();
    let ids = [other.add_song(SONG.into()), other.add_song("Outra\n\n[C]la\n".into())];
    let si = other.push_set("Domingo", false, ids.to_vec());
    other.sets[si].keys.insert(ids[0], 3);
    let first = dir.file("um.palco", crate::formats::make_bundle(&other, si).unwrap());
    other.sets[si].songs.reverse();
    let second = dir.file("dois.palco", crate::formats::make_bundle(&other, si).unwrap());
    let mut h = tall(&dir);
    let (sets, songs) = (h.state().lib.sets.len(), h.state().lib.songs.len());
    // the first again: nothing new
    for (file, name, n) in [(&first, "Domingo", 1), (&first, "Domingo", 1), (&second, "Domingo (2)", 2), (&second, "Domingo (2)", 2), (&first, "Domingo", 2)] {
        h.state_mut().songs_open = false;
        h.state_mut().panel = Some(Panel::Import);
        h.state_mut().handle_picked(files::PickFor::NewSongs, std::slice::from_ref(file), false, 0.);
        h.run_steps(3);
        let a = h.state();
        assert_eq!((a.lib.sets.len(), a.lib.songs.len()), (sets + n, songs + 2));
        let set = &a.lib.sets[a.set_view.unwrap()];
        assert_eq!(set.name, name);
        assert!(a.songs_open && a.panel.is_none(), "the set that came is on the screen");
        assert_eq!(set.keys.values().copied().collect::<Vec<_>>(), [3]);
        assert!(sees(&h, "Outra"));
    }
}

#[test]
fn a_zip_brings_scans_as_sheet_music() {
    let dir = Folder::new();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(40, 60).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [("Um.cho", &b"{t: Um}\n[C]a\n"[..]), ("Folha_Antiga.png", png.get_ref())] {
        use std::io::Write;
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    }
    let file = dir.file("pasta.zip", z.finish().unwrap().into_inner());
    let mut h = tall(&dir);
    let before = h.state().lib.songs.len();
    h.state_mut().handle_picked(files::PickFor::NewSongs, &[file], false, 0.);
    h.run_steps(3);
    let a = h.state();
    let new = &a.lib.songs[before..];
    assert_eq!(new.iter().map(library::song_title).collect::<Vec<_>>(), ["Um", "Folha Antiga"]);
    assert!(new[1].sheet && Path::new(&new[1].files[0].path).is_file());
    assert_eq!(a.panel, Some(Panel::PdfSet), "two songs: a set is offered");
    press(&mut h, "Criar alinhamento");
    assert_eq!(h.state().lib.sets.last().unwrap().songs.len(), 2);
}

#[test]
fn files_of_every_kind_and_one_that_is_nothing() {
    let dir = Folder::new();
    let mut h = tall(&dir);
    let files = [
        dir.file("a.onsong", SONG),
        dir.file("Sem Fim", "<song><title>Aberta</title><lyrics>[V1]\n.C\n la\n</lyrics></song>"),
        dir.file("nada.txt", [0u8, 1, 0, 0, 2, 3, 0, 0, 0, 9]),
    ];
    let before = h.state().lib.songs.len();
    let now = h.ctx.input(|i| i.time);
    h.state_mut().handle_picked(files::PickFor::NewSongs, &files, false, now);
    h.run_steps(3);
    assert_eq!(h.state().lib.songs.len(), before + 2);
    assert!(files.iter().all(|f| f.exists()), "the person's files stay");
    assert!(sees(&h, tr("Ficheiro sem texto legível")), "the one that failed is said");
}

#[test]
fn a_pasted_chart_is_read_as_a_file_is() {
    let dir = Folder::new();
    let mut h = tall(&dir);
    let a = h.state_mut();
    let before = a.lib.songs.len();
    a.import_text = "Uma\nAna\nTom: G\n\n[Refrão]\nG     D\nCanta comigo\n---\n{t: Duas}\n{transpose: 2}\n[C]la\n{ns}\n{t: Três}\n[C]la\n".into();
    a.panel = Some(Panel::Import);
    h.run_steps(3);
    press(&mut h, "Adicionar à biblioteca");
    let a = h.state();
    let new = &a.lib.songs[before..];
    assert_eq!(new.iter().map(library::song_title).collect::<Vec<_>>(), ["Uma", "Duas", "Três"]);
    let p = song::parse(&new[0].text);
    assert_eq!((p.meta.key.as_deref(), p.sections()), (Some("G"), vec!["Refrão".to_string()]));
    assert!(new[0].text.contains("[G]Canta [D]comigo"), "{}", new[0].text);
    assert_eq!(new[1].transpose, 2);
    assert!(a.panel.is_none() && a.import_text.is_empty());
}

/// A site that refuses programs ends in a message and the way to paste the chart.
#[test]
fn a_site_that_refuses_ends_in_the_paste_box() {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/banda/noite/", l.local_addr().unwrap());
    let site = std::thread::spawn(move || {
        // to the app, and to the system's own program
        for _ in 0..2 {
            let (mut c, _) = l.accept().unwrap();
            let _ = c.read(&mut [0u8; 4096]);
            c.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 27\r\nConnection: close\r\n\r\n<title>Just a moment</title>").unwrap();
        }
    });
    let dir = Folder::new();
    let mut h = tall(&dir);
    let a = h.state_mut();
    a.web_hits = vec![crate::webimport::SearchHit { title: "Noite".into(), artist: "Banda".into(), kind: "Chords".into(), rating: None, votes: 0, url }];
    a.panel = Some(Panel::WebImport);
    h.run_steps(3);
    press(&mut h, "Noite — Banda");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while h.state().web_job.is_some() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(50));
        h.run_steps(1);
    }
    h.run_steps(3);
    site.join().unwrap();
    assert!(sees(&h, tr("o site recusou o pedido (bloqueia aplicações)")), "{}", h.state().web_status);
    assert!(sees(&h, tr("Abrir a página")));
    h.state_mut().web_paste = "Tom: A\n[Refrão]\nA      E\nVem cantar comigo\n".into();
    h.run_steps(3);
    press(&mut h, "Ver a música");
    press(&mut h, "Adicionar à biblioteca");
    let s = h.state().current_song().unwrap();
    assert_eq!(s.text, "Noite\nBanda\nKey: A\n\nRefrão:\n[A]Vem can[E]tar comigo\n");
}

/// The files stay in the folder: pressing the button again must not double the library.
#[test]
fn the_import_folder_twice_brings_each_song_once() {
    let dir = Folder::new();
    std::fs::create_dir_all(dir.0.join("out/Importar")).unwrap();
    dir.file("out/Importar/a.cho", "{t: Uma}\n[C]la\n{ns}\n{t: Duas}\n[C]la\n");
    dir.file("out/Importar/b.txt", "Quatro\nAna\n\nC\nla\n");
    let scan = crate::pdfout::songs_pdf("", &[], Some(""), song::Enharmonic::Auto);
    dir.file("out/Importar/Folha.pdf", scan);
    let mut h = tall(&dir);
    let before = h.state().lib.songs.len();
    for (new, set) in [(4, true), (0, false)] {
        let had = h.state().lib.songs.len();
        h.state_mut().panel = Some(Panel::Restore);
        h.run_steps(3);
        press(&mut h, "Importar ficheiros da pasta");
        assert_eq!(h.state().lib.songs.len(), had + new);
        assert_eq!(h.state().panel == Some(Panel::PdfSet), set);
        assert_eq!(sees(&h, tr("Tudo o que está na pasta já estava na biblioteca")), !set);
    }
    // a new file beside them comes in alone
    dir.file("out/Importar/c.txt", "Cinco\nAna\n\n[C]la\n");
    press(&mut h, "Importar ficheiros da pasta");
    assert_eq!(h.state().lib.songs.len(), before + 5);
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn press_import_folder(h: &mut App) {
    h.state_mut().panel = Some(Panel::Restore);
    h.run_steps(3);
    press(h, "Importar ficheiros da pasta");
}

/// A newer backup of the other app, with the songs that are here and one more set.
#[test]
fn a_newer_backup_in_the_folder_brings_only_what_is_new() {
    let dir = Folder::new();
    std::fs::create_dir_all(dir.0.join("out/Importar")).unwrap();
    let data = |notes: &str, more: &str| {
        let songs = format!(r#"{{"Id":1,"name":"Uma","content":"[C]la","NotesText":"{notes}"}},{{"Id":2,"name":"Duas","content":"[G]la"}}"#);
        format!(r#"{{"songs":[{songs}],"sets":[{{"details":{{"Id":7,"name":"Sexta"}},"contents":[{{"SongId":1,"Order":0}},{{"SongId":2,"Order":1}}]}}{more}]}}"#)
    };
    let put = |t: String| dir.file("out/Importar/copia.sbp", zip_of(&[("dataFile.txt", t.as_bytes())]));
    let mut h = tall(&dir);
    let (songs, sets) = (h.state().lib.songs.len(), h.state().lib.sets.len());
    put(data("", ""));
    press_import_folder(&mut h);
    assert_eq!((h.state().lib.songs.len(), h.state().lib.sets.len()), (songs + 2, sets + 1));
    // the same songs, and "Domingo", which plays the second one 2 semitones up
    let more = r#",{"details":{"Id":8,"name":"Domingo"},"contents":[{"SongId":2,"Order":0,"keyOfset":2},{"SongId":1,"Order":1}]}"#;
    put(data("", more));
    press_import_folder(&mut h);
    let lib = &h.state().lib;
    assert_eq!((lib.songs.len(), lib.sets.len()), (songs + 2, sets + 2));
    let (a, b) = (lib.songs[songs].id, lib.songs[songs + 1].id);
    let set = lib.sets.last().unwrap();
    assert_eq!((set.name.as_str(), &set.songs, set.keys.get(&b)), ("Domingo", &vec![b, a], Some(&2)));
    assert!(sees(&h, tr(" · {n} alinhamento(s) ou pasta(s)").replace("{n}", "1").trim_start_matches(" · ")), "what came is said");
    // again: nothing
    press_import_folder(&mut h);
    assert_eq!((h.state().lib.songs.len(), h.state().lib.sets.len()), (songs + 2, sets + 2));
    assert!(sees(&h, tr("Tudo o que está na pasta já estava na biblioteca")));
    // notes written there since, for a song without any here
    put(data("Entrar devagar", more));
    press_import_folder(&mut h);
    assert_eq!(h.state().lib.song(a).unwrap().notes, "Entrar devagar");
    assert!(sees(&h, &crate::tf!("Notas novas em {n} música(s)", n = 1)));
    // the person's own notes stay
    h.state_mut().lib.song_mut(a).unwrap().notes = "Minhas".into();
    press_import_folder(&mut h);
    assert_eq!((h.state().lib.song(a).unwrap().notes.as_str(), h.state().lib.sets.len()), ("Minhas", sets + 2));
}

#[test]
fn a_zip_with_a_scan_in_the_folder_comes_in_once() {
    let dir = Folder::new();
    std::fs::create_dir_all(dir.0.join("out/Importar")).unwrap();
    dir.file("out/Importar/pasta.zip", zip_of(&[("Um.cho", b"{t: Um}\n[C]a\n"), ("Folha.png", b"png 1")]));
    let mut h = tall(&dir);
    let before = h.state().lib.songs.len();
    press_import_folder(&mut h);
    assert_eq!(h.state().lib.songs.len(), before + 2);
    press_import_folder(&mut h);
    assert_eq!(h.state().lib.songs.len(), before + 2);
    assert!(sees(&h, tr("Tudo o que está na pasta já estava na biblioteca")));
    // another scan beside them comes alone
    dir.file("out/Importar/pasta.zip", zip_of(&[("Um.cho", b"{t: Um}\n[C]a\n"), ("Folha.png", b"png 1"), ("Nova.png", b"png 2")]));
    press_import_folder(&mut h);
    assert_eq!(h.state().lib.songs[before + 2..].iter().map(library::song_title).collect::<Vec<_>>(), ["Nova"]);
}

#[test]
fn a_palco_backup_among_other_files_is_not_taken_for_songs() {
    let dir = Folder::new();
    std::fs::create_dir_all(dir.0.join("out/Importar")).unwrap();
    let mut other = Library::default();
    let id = other.add_song(SONG.into());
    let scan = dir.file("folha.png", b"png");
    other.attach_copy(id, &scan, "Folha", &dir.0.join("outra")).unwrap();
    let whole = backup::backup_zip(&other).unwrap().0;
    let zipped = dir.file("out/Importar/a.palcobackup", &whole);
    let json = dir.file("palco-antes-de-restaurar.json", serde_json::to_vec(&other).unwrap());
    let chart = dir.file("b.cho", "{t: Uma}\n[C]la\n");
    let mut h = tall(&dir);
    let before = h.state().lib.songs.len();
    press_import_folder(&mut h);
    assert_eq!(h.state().lib.songs.len(), before);
    let said = |name: &str| crate::tf!("{name} é uma cópia de segurança do Palco. Para a trazer de volta: Restaurar › de um ficheiro.");
    assert!(sees(&h, &said("a.palcobackup")));
    for (n, file) in [zipped, json].into_iter().enumerate() {
        let name = file.file_name().unwrap().to_str().unwrap().to_string();
        let now = h.ctx.input(|i| i.time);
        h.state_mut().handle_picked(files::PickFor::NewSongs, &[file, chart.clone()], false, now);
        h.run_steps(3);
        assert_eq!(h.state().lib.songs.len(), before + n + 1, "only the chart");
        assert!(sees(&h, &said(&name)));
    }
}

/// What a package brings is written only inside the app's folder, and nothing is left behind.
#[test]
fn scans_of_a_package_go_straight_to_the_apps_folder() {
    let dir = Folder::new();
    let name = format!("Folha {}.png", crate::sync::new_uid());
    // whatever else sits in the shared temporary folder under the old name is not touched
    let trap = std::env::temp_dir().join(format!("palco-in-{name}"));
    std::fs::write(&trap, b"de outra pessoa").unwrap();
    let file = dir.file("pasta.zip", zip_of(&[(&name, b"png 1"), ("123456789012-b.png", b"png 2")]));
    let mut h = tall(&dir);
    let before = h.state().lib.songs.len();
    h.state_mut().handle_picked(files::PickFor::NewSongs, std::slice::from_ref(&file), false, 0.);
    let kept = std::fs::read(&trap);
    let _ = std::fs::remove_file(&trap);
    assert_eq!(kept.ok().as_deref(), Some(&b"de outra pessoa"[..]));
    let new: Vec<_> = h.state().lib.songs[before..].iter().map(|s| (s.files[0].name.clone(), std::fs::read(&s.files[0].path).unwrap())).collect();
    assert_eq!(new, [(name, b"png 1".to_vec()), ("123456789012-b.png".into(), b"png 2".to_vec())]);
    assert_eq!(std::fs::read_dir(dir.0.join("files")).unwrap().count(), 2);
    // the folder cannot be written: said, and no song without its sheet
    let a = h.state_mut();
    a.files_dir = Some(file.clone());
    let file = dir.file("outra.zip", zip_of(&[("c.png", b"png 3"), ("d.png", b"png 4")]));
    let had = a.lib.songs.len();
    let (mut errs, mut info) = (Vec::new(), Vec::new());
    let got = a.import_file(&file, false, &mut errs, &mut info);
    assert_eq!((got.0.len(), a.lib.songs.len(), errs.len()), (0, had, 2));
}

#[test]
fn lyrics_found_online_become_a_song_of_words() {
    let dir = Folder::new();
    let mut h = tall(&dir);
    let before = h.state().lib.songs.len();
    h.state_mut().panel = Some(Panel::Import);
    h.run_steps(3);
    press(&mut h, "Só a letra (sem acordes)");
    press(&mut h, "Adicionar à biblioteca");
    assert!(sees(&h, tr("Escreva o título da música")));
    h.state_mut().words_new.title = "Barco".into();
    press(&mut h, "Adicionar à biblioteca");
    assert!(sees(&h, tr("Escreva ou cole a letra")));
    let found = |t: &str, text: &str| crate::lyrics::Found { title: t.into(), artist: "Ana".into(), text: text.into(), source: "LRCLIB", ..Default::default() };
    h.state_mut().words_new.search.show(Ok(vec![found("Barco", "A noite cai\nE\nvem\n\nRefrão:\nRema"), found("Outro Barco", "x\ny")]));
    h.run_steps(3);
    press(&mut h, "Barco — Ana");
    press(&mut h, "Adicionar à biblioteca");
    let a = h.state();
    assert_eq!((a.lib.songs.len(), a.panel), (before + 1, None));
    let s = a.current_song().unwrap();
    assert_eq!(s.text, "Barco\nAna\n\nA noite cai\nE\nvem\n\nRefrão:\nRema\n");
    assert!(song::chords_in(&song::parse(&s.text)).is_empty());
    // nobody has it: said, and the words can be pasted
    h.state_mut().panel = Some(Panel::LyricsOnly);
    h.state_mut().words_new.search.show(Ok(vec![]));
    h.run_steps(3);
    assert!(sees(&h, tr("Não encontrei a letra desta música na internet. Corrija o título e o artista e procure outra vez, ou cole a letra.")));
}

/// A result, or an address: the page is read, checked and saved once.
#[test]
fn a_page_from_the_internet_becomes_a_song() {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/banda/noite/", l.local_addr().unwrap());
    let site = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut c, _) = l.accept().unwrap();
            let _ = c.read(&mut [0u8; 4096]);
            let page = "<html><head><title>Noite - Banda - Cifra Club</title></head><body><p>Tom: <button>A</button></p><pre data-chord-content=\"true\">[Refrão]\n<b>A</b>      <b>E</b>\nVem cantar comigo\n</pre></body></html>";
            write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len()).unwrap();
        }
    });
    let dir = Folder::new();
    let mut h = tall(&dir);
    let before = h.state().lib.songs.len();
    let wait = |h: &mut App| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while h.state().web_job.is_some() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
            h.run_steps(1);
        }
        h.run_steps(2);
    };
    for again in [false, true] {
        h.state_mut().web_hits = vec![crate::webimport::SearchHit { title: "Noite".into(), artist: "Banda".into(), kind: "Chords".into(), rating: None, votes: 0, url: url.clone() }];
        h.state_mut().panel = Some(Panel::WebImport);
        h.run_steps(3);
        press(&mut h, "Noite — Banda");
        wait(&mut h);
        let a = h.state();
        assert_eq!((a.lib.songs.len(), a.panel), (before + 1, None), "{again} {}", a.web_status);
        assert_eq!(a.current_song().unwrap().text, "Noite\nBanda\nKey: A\n\nRefrão:\n[A]Vem can[E]tar comigo\n");
    }
    h.state_mut().panel = Some(Panel::WebImport);
    h.state_mut().web_url = url;
    h.run_steps(3);
    press(&mut h, "Importar");
    wait(&mut h);
    assert!(h.state().web_preview.starts_with("Noite\nBanda\n"), "shown before it is saved");
    press(&mut h, "Voltar aos resultados");
    assert!(h.state().web_preview.is_empty());
    site.join().unwrap();
}

/// A scan is a picture or a PDF, not text: what is saved, printed or sent as PDF is the scan.
#[test]
fn sharing_a_scan_gives_the_scan() {
    let dir = Folder::new();
    let mut h = tall(&dir);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(40, 60, image::Rgb([200, 0, 0])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let pic = dir.file("Folha.png", png.get_ref());
    let pdf = crate::pdfout::songs_pdf("", &[], Some("Pauta\nx"), song::Enharmonic::Auto);
    let doc = dir.file("Pauta.pdf", &pdf);
    let a = h.state_mut();
    let id = a.lib.add_song("Pauta\n".into());
    a.handle_picked(files::PickFor::Attach(id), &[doc], false, 0.);
    a.open_song(id, 0.);
    a.panel = Some(Panel::Share);
    h.run_steps(3);
    press(&mut h, "Guardar como PDF");
    assert!(std::fs::read(dir.0.join("out/Pauta.pdf")).unwrap() == pdf, "the PDF itself");
    let a = h.state_mut();
    a.handle_picked(files::PickFor::NewSongs, &[pic], false, 0.);
    a.panel = Some(Panel::Share);
    h.run_steps(3);
    press(&mut h, "Guardar como imagem (PNG)");
    let out = image::open(dir.0.join("out/Folha.png")).unwrap().to_rgb8();
    let red = |p: &[u8; 3]| p[0] > 190 && p[1] < 12 && p[2] < 12;
    assert!(red(&out.get_pixel(out.width() / 2, out.height() / 2).0), "the picture itself");
    // and in the PDF of a set, beside a song with words
    let a = h.state_mut();
    let words = a.lib.add_song(SONG.into());
    let scan = a.current.unwrap();
    let si = a.lib.push_set("Missa", false, vec![id, words, scan]);
    let (_, pdf) = a.make_pdf(Some(si)).unwrap();
    assert_eq!(crate::sheet::page_count(&pdf), 4);
    let page = crate::sheet::render(&pdf, 3, 600, false, false).unwrap();
    let mid = page.pixels[page.size[1] / 2 * page.size[0] + page.size[0] / 2];
    assert!(red(&[mid.r(), mid.g(), mid.b()]), "{mid:?}");
}

/// A song corrected here since it came is still that one.
#[test]
fn a_song_changed_since_it_came_does_not_come_in_again() {
    let dir = Folder::new();
    std::fs::create_dir_all(dir.0.join("out/Importar")).unwrap();
    let put = |sets: &str| {
        let t = format!(r#"{{"songs":[{{"Id":1,"name":"Uma","content":"[C]la"}},{{"Id":2,"name":"Duas","content":"[G]la"}}],"sets":[{{"details":{{"Id":7,"name":"Sexta"}},"contents":[{{"SongId":1,"Order":0}},{{"SongId":2,"Order":1}}]}}{sets}]}}"#);
        dir.file("out/Importar/copia.sbp", zip_of(&[("dataFile.txt", t.as_bytes())]));
    };
    let mut h = tall(&dir);
    let (songs, sets) = (h.state().lib.songs.len(), h.state().lib.sets.len());
    put("");
    press_import_folder(&mut h);
    let a = h.state_mut();
    a.lib.songs[songs + 1].text = a.lib.songs[songs + 1].text.replace("la", "corrigida");
    let id = a.lib.songs[songs + 1].id;
    put(r#",{"details":{"Id":8,"name":"Domingo"},"contents":[{"SongId":2,"Order":0}]}"#);
    press_import_folder(&mut h);
    let lib = &h.state().lib;
    assert_eq!((lib.songs.len(), lib.sets.len()), (songs + 2, sets + 2));
    assert_eq!(lib.sets.last().unwrap().songs, [id]);
    assert!(lib.without_secrets().brought.is_empty() && !lib.brought.is_empty());
}
