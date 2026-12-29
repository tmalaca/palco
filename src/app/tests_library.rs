//! The library, the sets and the editor as a person uses them: touched on the screen, closed
//! and opened again. Always on temporary folders.

use super::tests::app;
use super::*;
use egui_kittest::Harness;

type App = Harness<'static, PalcoApp>;

/// A folder for one test, gone when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("palco-library-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        Folder(d)
    }
    fn library(&self) -> PathBuf {
        self.0.join("dados/library.json")
    }
    fn export(&self) -> PathBuf {
        self.0.join("copias")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The app as the person starts it, with its folders inside `d`.
fn start(d: &Folder, open: Option<&str>, size: egui::Vec2) -> App {
    let launch = Launch { data_dir: Some(d.0.join("dados")), export_dir: Some(d.export()), login_file: None, screenshot: None, open: open.map(Into::into), files: Vec::new(), unlocked: None };
    let mut h = Harness::builder().with_size(size).build_eframe(|cc| PalcoApp::new(cc, launch));
    h.run_steps(4);
    h
}

/// Close the window.
fn close(mut h: App) {
    eframe::App::on_exit(h.state_mut(), None);
}

const PHONE: egui::Vec2 = vec2(360., 780.);
const DESKTOP: egui::Vec2 = vec2(1280., 800.);

/// Every text on the screen, where the person sees it, from the back to the front.
fn texts(h: &App) -> Vec<(String, Rect)> {
    fn walk(s: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            Shape::Text(t) => {
                let r = t.visual_bounding_rect();
                if clip.contains(r.center()) {
                    out.push((t.galley.text().to_string(), r));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for s in &h.output().shapes {
        walk(&s.shape, s.clip_rect, &mut out);
    }
    out
}

fn sees(h: &App, text: &str) -> bool {
    texts(h).iter().any(|t| t.0 == text)
}

fn place(h: &App, text: &str) -> egui::Pos2 {
    let all = texts(h);
    all.iter().rev().find(|t| t.0 == text).unwrap_or_else(|| panic!("{text:?} is not on the screen: {:?}", all.iter().map(|t| &t.0).collect::<Vec<_>>())).1.center()
}

fn press(h: &mut App, at: egui::Pos2, button: egui::PointerButton) {
    h.input_mut().events.push(Event::PointerMoved(at));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(3);
}

fn tap(h: &mut App, text: &str) {
    let at = place(h, text);
    press(h, at, egui::PointerButton::Primary);
}

fn drag(h: &mut App, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.push(Event::PointerMoved(from));
    h.run_steps(1);
    h.input_mut().events.push(button(from, true));
    h.run_steps(1);
    for k in 1..=5 {
        h.input_mut().events.push(Event::PointerMoved(from.lerp(to, k as f32 / 5.)));
        h.run_steps(1);
    }
    h.input_mut().events.push(button(to, false));
    h.run_steps(3);
}

/// The song's menu: hold it, or the right button.
fn menu(h: &mut App, text: &str) {
    let at = place(h, text);
    press(h, at, egui::PointerButton::Secondary);
}

fn write(h: &mut App, text: &str) {
    h.input_mut().events.push(Event::Text(text.into()));
    h.run_steps(2);
}

fn key(h: &mut App, key: Key) {
    h.press_key(key);
    h.run_steps(2);
}

/// The app with no songs but these, reading, in Portuguese.
fn with(songs: &[&str], size: egui::Vec2) -> (App, Vec<u64>) {
    let mut h = app();
    h.set_size(size);
    let a = h.state_mut();
    a.lib = Library::default();
    a.lib.settings.language = crate::i18n::PORTUGUESE;
    crate::i18n::set_language(crate::i18n::PORTUGUESE);
    a.active_set = None;
    a.current = None;
    a.desk.mode = desk::Mode::Read;
    let ids: Vec<u64> = songs.iter().map(|s| a.lib.add_song(s.to_string())).collect();
    if let Some(id) = ids.first() {
        a.open_song(*id, 0.);
    }
    h.run_steps(3);
    (h, ids)
}

fn titles(h: &App, set: usize) -> Vec<String> {
    let l = &h.state().lib;
    l.sets[set].songs.iter().map(|id| library::song_title(l.song(*id).unwrap())).collect()
}

fn json(l: &Library) -> serde_json::Value {
    serde_json::to_value(l).unwrap()
}

// ---------------------------------------------------------------- the disk

#[test]
fn what_is_done_on_the_screen_is_there_after_closing() {
    let d = Folder::new();
    let mut h = start(&d, None, DESKTOP);
    tap(&mut h, "Português");
    assert!(!h.state().ask_language);
    tap(&mut h, "Alinhamentos");
    tap(&mut h, "Todos os alinhamentos");
    tap(&mut h, "Nome do novo alinhamento");
    write(&mut h, "Baile de Verão");
    tap(&mut h, "Criar");
    tap(&mut h, "+ Adicionar músicas");
    tap(&mut h, "Amazing Grace");
    tap(&mut h, "Bem-vindo ao Palco");
    tap(&mut h, "Concluído");
    // a song's menu, in the library
    tap(&mut h, "Todas as músicas");
    menu(&mut h, "Bem-vindo ao Palco");
    tap(&mut h, "Adicionar aos favoritos");
    menu(&mut h, "Bem-vindo ao Palco");
    tap(&mut h, "Duplicar");
    menu(&mut h, "Bem-vindo ao Palco (cópia)");
    tap(&mut h, "Apagar");
    tap(&mut h, "Apagar");
    let a = h.state();
    assert_eq!(titles(&h, a.lib.sets.len() - 1), ["Amazing Grace", "Bem-vindo ao Palco"]);
    assert!(a.lib.songs.iter().any(|s| s.favorite && s.text.starts_with("Bem-vindo")));
    assert_eq!(a.lib.trash.len(), 1);
    let before = json(&a.lib);
    close(h);
    assert_eq!(json(&Library::load(&d.library()).unwrap()), before);
    let h = start(&d, None, PHONE);
    assert!(!h.state().ask_language, "asked once");
    assert_eq!(json(&h.state().lib), before);
}

#[test]
fn closing_the_window_keeps_the_song_being_written() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    let a = h.state_mut();
    a.begin_edit(None);
    a.editor_text = "Nova\nEu\n\n[C]por acabar\n".into();
    h.run_steps(8);
    close(h);
    assert!(Library::load(&d.library()).unwrap().songs.iter().any(|s| s.text.contains("por acabar")));
}

/// Ask for the window to close: is it held open?
fn held_open(h: &mut App) -> bool {
    let id = h.input().viewport_id;
    h.input_mut().viewports.entry(id).or_default().events.push(egui::ViewportEvent::Close);
    h.run_steps(1);
    let held = h.output().viewport_output[&id].commands.contains(&ViewportCommand::CancelClose);
    h.input_mut().viewports.entry(id).or_default().events.clear();
    h.run_steps(2);
    held
}

/// The draft fits on the disk and the library does not: the draft is the only copy left.
#[test]
fn a_refused_close_keeps_what_was_being_written() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    h.state_mut().ask_language = false;
    h.run_steps(8);
    h.state_mut().begin_edit(None);
    h.state_mut().editor_text = "Escrita à pressa\n".into();
    let blocked = d.library().with_extension("tmp");
    std::fs::create_dir(&blocked).unwrap();
    assert!(held_open(&mut h), "the window stays");
    h.run_steps(4);
    assert!(d.library().with_file_name("rascunho.json").is_file());
    killed(h);
    std::fs::remove_dir(blocked).unwrap();
    let h = start(&d, None, DESKTOP);
    assert!(h.state().lib.songs.iter().any(|s| s.text == "Escrita à pressa\n"));
}

/// The draft cannot be written and the library can: leaving saves the text there.
#[test]
fn leaving_saves_the_text_whatever_happens_to_the_draft() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    h.state_mut().ask_language = false;
    h.run_steps(8);
    h.state_mut().begin_edit(None);
    h.state_mut().editor_text = "Sem rascunho\n".into();
    std::fs::create_dir(d.library().with_file_name("rascunho.tmp")).unwrap();
    close(h);
    assert!(Library::load(&d.library()).unwrap().songs.iter().any(|s| s.text == "Sem rascunho\n"));
}

#[test]
fn a_draft_that_cannot_be_removed_is_said_once() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    let a = h.state_mut();
    a.begin_edit(None);
    a.editor_text = "Uma\n".into();
    a.keep_draft_file(&egui::Context::default(), 2.0);
    // held by another program: a folder with something in it is not removed either
    let draft = d.library().with_file_name("rascunho.json");
    std::fs::remove_file(&draft).unwrap();
    std::fs::create_dir_all(draft.join("x")).unwrap();
    a.panel = None;
    a.dirty = false;
    h.run_steps(2);
    assert!(h.state_mut().notice.take().is_some());
    h.run_steps(3);
    assert_eq!(h.state().notice, None);
}

/// A folder that cannot lock files: the songs are there, and nothing is written.
#[test]
fn a_library_nobody_can_lock_is_only_looked_at() {
    let d = Folder::new();
    let mut mine = Library::default();
    mine.add_song("Minha\n".into());
    mine.settings.lan_serve = true;
    std::fs::create_dir_all(d.library().parent().unwrap()).unwrap();
    crate::storage::save(&mine, &d.library()).unwrap();
    let before = std::fs::read(d.library()).unwrap();
    let launch = Launch { data_dir: Some(d.0.join("dados")), export_dir: Some(d.export()), login_file: None, screenshot: None, open: None, files: Vec::new(), unlocked: Some("no locks".into()) };
    let mut h = Harness::builder().with_size(DESKTOP).build_eframe(|cc| PalcoApp::new(cc, launch));
    h.run_steps(4);
    let a = h.state_mut();
    assert_eq!(a.lib.songs[0].text, "Minha\n");
    assert!(a.notice.as_ref().is_some_and(|n| n.contains("no locks")) && !a.lib.settings.lan_serve);
    a.lib.songs[0].text = "Outra\n".into();
    a.dirty = true;
    h.run_steps(8);
    close(h);
    assert_eq!(std::fs::read(d.library()).unwrap(), before);
}

/// The app on a library nobody can lock.
fn only_look(d: &Folder) -> App {
    let launch = Launch { data_dir: Some(d.0.join("dados")), export_dir: Some(d.export()), login_file: None, screenshot: None, open: None, files: Vec::new(), unlocked: Some("no locks".into()) };
    let mut h = Harness::builder().with_size(PHONE).build_eframe(|cc| PalcoApp::new(cc, launch));
    h.run_steps(4);
    h.state_mut().notice = None;
    h.state_mut().ask_language = false;
    h.state_mut().lib.settings.language = crate::i18n::PORTUGUESE;
    h
}

/// The library on the disk goes on naming the file, and another Palco may be using it.
#[test]
fn only_looking_removes_no_attachment() {
    let d = Folder::new();
    std::fs::create_dir_all(d.library().parent().unwrap()).unwrap();
    let file = d.0.join("dados/anexos/um.pdf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "pdf").unwrap();
    let mut mine = Library::default();
    let id = mine.add_song("Minha\n".into());
    mine.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "um.pdf".into(), path: file.to_string_lossy().into_owned(), kind: crate::sheet::FileKind::Pdf });
    crate::storage::save(&mine, &d.library()).unwrap();
    let mut h = only_look(&d);
    h.state_mut().open_song(id, 1.0);
    h.state_mut().panel = Some(Panel::Attachments);
    h.run_steps(4);
    tap(&mut h, "Tirar");
    tap(&mut h, "Apagar?");
    assert!(h.state().lib.songs[0].files.is_empty(), "taken off on the screen");
    assert!(file.is_file());
}

/// The library is damaged, or another Palco is between its two renames: the version before
/// may allow what was taken back since.
#[test]
fn only_looking_allows_nothing() {
    let d = Folder::new();
    std::fs::create_dir_all(d.library().parent().unwrap()).unwrap();
    let mut mine = Library::default();
    mine.add_song("Minha\n".into());
    let s = &mut mine.settings;
    (s.lan_serve, s.lan_code, s.midi_songs, s.midi_sysex) = (true, "123456".into(), true, true);
    crate::storage::save(&mine, &d.library()).unwrap();
    mine.settings.clear_lan();
    crate::storage::save(&mine, &d.library()).unwrap();
    std::fs::write(d.library(), "bad").unwrap();
    let h = only_look(&d);
    let s = &h.state().lib.settings;
    assert_eq!(h.state().lib.songs[0].text, "Minha\n");
    assert!(!s.lan_serve && s.lan_code.is_empty() && !s.midi_songs && !s.midi_sysex);
}

/// beta.1 kept what each computer had seen with the songs. Without it, the next sync would
/// take a song changed only on this tablet for one changed on both sides.
#[test]
fn an_update_from_beta_1_keeps_what_was_seen_but_no_permission() {
    for (private_file, seen) in [(true, 1), (false, 0)] {
        let d = Folder::new();
        std::fs::create_dir_all(d.library().parent().unwrap()).unwrap();
        let mut old = Library::seeded();
        old.lan_bases.insert("computador".into(), Default::default());
        (old.settings.lan_serve, old.settings.lan_code, old.settings.midi_songs) = (true, "123456".into(), true);
        crate::storage::save(&old, &d.library()).unwrap();
        let login = d.0.join("login.json");
        if private_file {
            std::fs::write(&login, r#"{"url":"","pass":""}"#).unwrap();
        }
        for _ in 0..2 {
            let launch = Launch { data_dir: Some(d.0.join("dados")), export_dir: Some(d.export()), login_file: Some(login.clone()), screenshot: None, open: None, files: Vec::new(), unlocked: None };
            let mut h = Harness::builder().with_size(PHONE).build_eframe(|cc| PalcoApp::new(cc, launch));
            h.run_steps(8);
            let lib = &h.state().lib;
            assert_eq!(lib.lan_bases.len(), seen);
            assert!(!lib.settings.lan_serve && lib.settings.lan_code.is_empty() && !lib.settings.midi_songs);
            close(h);
        }
    }
}

#[test]
fn a_library_that_cannot_be_saved_holds_the_window_and_says_why() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    h.state_mut().ask_language = false;
    h.run_steps(8);
    // the disk refuses: a folder is in the way of the temporary file
    std::fs::create_dir(d.library().with_extension("tmp")).unwrap();
    h.state_mut().lib.songs[0].notes = "nova".into();
    h.state_mut().dirty = true;
    assert!(held_open(&mut h), "the window stays");
    assert!(h.state().notice.as_ref().is_some_and(|n| n.contains("biblioteca") || n.contains("library")), "{:?}", h.state().notice);
    assert!(!held_open(&mut h), "closing again closes");
    // and once the disk is back, nothing is in the way
    std::fs::remove_dir(d.library().with_extension("tmp")).unwrap();
    h.run_steps(40);
    assert_eq!(Library::load(&d.library()).unwrap().songs[0].notes, "nova");
}

#[test]
fn starting_on_a_screen_adds_nothing_to_the_library() {
    let d = Folder::new();
    std::fs::create_dir_all(d.library().parent().unwrap()).unwrap();
    let mut mine = Library::default();
    mine.add_song("Minha\nEu\nKey: G\n\n[G]la\n".into());
    mine.settings.language_chosen = true;
    mine.settings.font_scale = 1.5;
    mine.save_profile("Voz");
    mine.settings.font_scale = 1.;
    crate::storage::save(&mine, &d.library()).unwrap();
    for open in ["profiles", "usage", "tab", "songs", "sets", "groups", "artist", "trash", "history", "replace", "folder", "folderpick", "bandset", "setpick", "flow", "restore", "drawing"] {
        close(start(&d, Some(open), PHONE));
        let l = Library::load(&d.library()).unwrap();
        assert_eq!((l.songs.len(), l.history.len(), l.profiles.len()), (1, 0, 1), "{open}");
        assert_eq!(l.profiles[0].1.font_scale, 1.5, "{open}");
    }
}

#[test]
fn every_screen_name_opens_with_no_songs_at_all() {
    // names in the README, on an empty library: only the pictures' mode, so no device is touched
    for open in "songs sets style playback tuner diagrams tones trash history flow restore web drawing folder folderpick bandset groups artist files band midi cloud replace usage cavaquinho solfege profiles lyricsonly chordsonly sectioncolors tunerguitar stage stage2 page2 fitpage".split(' ') {
        for size in [PHONE, DESKTOP] {
            let launch = Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: Some(open.into()), files: Vec::new(), unlocked: None };
            let mut h: App = Harness::builder().with_size(size).build_eframe(|cc| PalcoApp::new(cc, launch));
            h.run_steps(2);
            let a = h.state_mut();
            a.lib = Library::default();
            a.current = None;
            a.active_set = None;
            h.run_steps(3);
        }
    }
}

#[test]
fn a_full_backup_comes_back_with_its_files() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    let a = h.state_mut();
    a.lib.settings.language = crate::i18n::PORTUGUESE;
    a.lib.settings.language_chosen = true;
    a.ask_language = false;
    let id = a.lib.songs[0].id;
    let sheet = d.0.join("folha.pdf");
    std::fs::write(&sheet, "%PDF-1.4").unwrap();
    let dir = a.files_dir();
    a.lib.attach(id, &sheet, &dir).unwrap();
    let uid = a.lib.songs[0].uid.clone();
    let zip = d.0.join("1798304788687-copia.palcobackup");
    std::fs::write(&zip, backup::backup_zip(&a.lib).unwrap().0).unwrap();
    // everything goes wrong
    std::fs::remove_dir_all(&dir).unwrap();
    a.lib.delete_song(id);
    let left = a.lib.songs.len();
    assert!(a.offer_restore(&zip));
    h.run_steps(3);
    tap(&mut h, "Restaurar esta cópia");
    let a = h.state();
    assert_eq!(a.lib.songs.len(), left + 1);
    let s = a.lib.songs.iter().find(|s| s.files.len() == 1).expect("the song with its sheet");
    assert_eq!(std::fs::read(&s.files[0].path).unwrap(), b"%PDF-1.4");
    assert_ne!(s.uid, uid, "it was deleted: a new song to the other devices");
    // the way back from the restore, which the panel promises
    let kept = d.export().join("palco-antes-de-restaurar.json");
    assert_eq!(Library::load(&kept).unwrap().songs.len(), left);
    assert!(h.state_mut().offer_restore(&kept), "the copy kept can be restored");
    h.run_steps(3);
    tap(&mut h, "Restaurar esta cópia");
    assert_eq!(h.state().lib.songs.len(), left);
    let other = d.0.join("outra.json");
    std::fs::write(&other, "{\"a\": 1}").unwrap();
    assert!(!h.state_mut().offer_restore(&other), "any other file is not a library");
}

// ---------------------------------------------------------------- nothing is lost

/// The system ends the app without a word, as Android does with one left behind.
fn killed(h: App) {
    drop(h);
}

#[test]
fn what_is_being_written_survives_the_app_being_killed() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    h.run_steps(8);
    let count = h.state().lib.songs.len();
    // a new song
    h.state_mut().begin_edit(None);
    h.state_mut().editor_text = "Nova\nEu\n\n[C]por acabar\n".into();
    h.run_steps(8);
    killed(h);
    let mut h = start(&d, None, PHONE);
    h.run_steps(8);
    let text = |h: &App| h.state().current_song().unwrap().text;
    assert_eq!(h.state().lib.songs.len(), count + 1);
    assert_eq!(text(&h), "Nova\nEu\n\n[C]por acabar\n");
    assert!(h.state().notice.is_some(), "and the person is told");
    // the same song again, with more words, killed twice
    let id = h.state().current;
    h.state_mut().begin_edit(id);
    h.state_mut().editor_text += "mais\n";
    h.run_steps(8);
    killed(h);
    killed(start(&d, None, PHONE));
    let mut h = start(&d, None, PHONE);
    h.run_steps(8);
    assert_eq!(h.state().lib.songs.len(), count + 1);
    assert!(text(&h).ends_with("mais\n"));
    assert_eq!(h.state().lib.revisions.len(), 1, "with the way back");
    // saved or given up: nothing comes back
    for save in [true, false] {
        let had = text(&h);
        let id = h.state().current;
        h.state_mut().begin_edit(id);
        h.state_mut().editor_text += "fim\n";
        h.run_steps(8);
        let at = place(&h, if save { "Guardar" } else { "Cancelar" });
        press(&mut h, at, egui::PointerButton::Primary);
        h.run_steps(8);
        assert_eq!(text(&h), if save { had.clone() + "fim\n" } else { had });
        let before = json(&h.state().lib);
        killed(h);
        h = start(&d, None, PHONE);
        h.run_steps(8);
        assert_eq!(json(&h.state().lib), before);
        assert!(h.state().notice.is_none());
    }
}

#[test]
fn what_cannot_be_undone_asks_first() {
    let (mut h, ids) = playing(PHONE);
    tap(&mut h, "Apagar alinhamento");
    assert_eq!(h.state().lib.sets.len(), 1, "one touch is not enough");
    tap(&mut h, "Tem a certeza? Apagar");
    assert!(h.state().lib.sets.is_empty());
    // the bin: one song, and all of it
    let (mut h, _) = with(&["Um\n", "Dois\n", "Tres\n"], PHONE);
    for id in ids.iter().take(3) {
        h.state_mut().lib.delete_song(*id);
    }
    h.state_mut().panel = Some(Panel::Trash);
    h.run_steps(4);
    tap(&mut h, "Apagar de vez");
    assert_eq!(h.state().lib.trash.len(), 3);
    tap(&mut h, "Apagar?");
    assert_eq!(h.state().lib.trash.len(), 2);
    tap(&mut h, "Esvaziar reciclagem");
    assert_eq!(h.state().lib.trash.len(), 2);
    // left there, the question goes away
    h.run_steps(40);
    tap(&mut h, "Esvaziar reciclagem");
    tap(&mut h, "Tem a certeza? Apagar");
    assert!(h.state().lib.trash.is_empty());
}

#[test]
fn in_the_bin_and_the_history_every_title_can_be_read() {
    let long = "Uma canção com um título mesmo muito comprido que não cabe\n";
    let (mut h, ids) = with(&["It Is Well With My Soul\n", long, "Fica\n"], PHONE);
    let apart = |h: &App, title: &str| {
        let all: Vec<_> = texts(h).into_iter().filter(|t| t.1.top() > 60. && !t.0.is_empty()).collect();
        let r = all.iter().find(|t| t.0.starts_with(title)).unwrap().1.shrink(1.);
        for (t, o) in all.iter().filter(|t| !t.0.starts_with(title)) {
            assert!(!r.intersects(*o), "{t:?} over {title:?}");
        }
    };
    for id in &ids[..2] {
        let title = library::song_title(h.state().lib.song(*id).unwrap());
        h.state_mut().lib.history.push(library::HistoryEntry { song: *id, title, at: 1_790_000_000, set: Some("Ensaio de domingo de manhã".into()) });
    }
    h.state_mut().panel = Some(Panel::History);
    h.run_steps(4);
    apart(&h, "It Is Well");
    apart(&h, "Uma canção");
    ids[..2].iter().for_each(|id| h.state_mut().lib.delete_song(*id));
    h.state_mut().panel = Some(Panel::Trash);
    h.run_steps(4);
    apart(&h, "It Is Well");
    apart(&h, "Uma canção");
}

#[test]
fn a_chart_pasted_is_still_there_when_the_panel_opens_again() {
    let (mut h, _) = with(&["Um\n"], PHONE);
    h.state_mut().songs_open = true;
    h.run_steps(3);
    tap(&mut h, "+");
    h.state_mut().import_text = "Colada\n\n[C]la\n".into();
    h.run_steps(2);
    key(&mut h, Key::Escape);
    h.state_mut().songs_open = true;
    h.run_steps(3);
    tap(&mut h, "+");
    assert_eq!(h.state().import_text, "Colada\n\n[C]la\n");
    // with the studio's row the button is below a phone's edge: the panel scrolls to it
    let at = place(&h, "Colar texto");
    h.input_mut().events.push(Event::PointerMoved(at));
    h.input_mut().events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., -400.), modifiers: Default::default() });
    h.run_steps(30);
    tap(&mut h, "Adicionar à biblioteca");
    assert_eq!(h.state().lib.songs.len(), 2);
    assert!(h.state().import_text.is_empty());
}

#[test]
fn choosing_the_language_touches_only_the_examples() {
    let d = Folder::new();
    std::fs::create_dir_all(d.library().parent().unwrap()).unwrap();
    // from a version that did not ask: the examples, and a set of the person's
    let mut l = Library::seeded();
    l.push_set("Baile de Verão", false, vec![l.songs[0].id]);
    crate::storage::save(&l, &d.library()).unwrap();
    let mut h = start(&d, None, PHONE);
    tap(&mut h, "Português");
    assert!(h.state().lib.sets.iter().any(|s| s.name == "Baile de Verão"));
    // a first start: in the language chosen
    let d = Folder::new();
    let mut h = start(&d, None, PHONE);
    tap(&mut h, "Português");
    assert!(h.state().lib.songs.iter().any(|s| s.text.starts_with("Bem-vindo ao Palco")));
}

#[test]
fn a_set_made_of_these_has_only_the_songs_shown() {
    let (mut h, _) = with(&["Rosa\nZeca\n", "Mar\nZeca\n"], PHONE);
    let a = h.state_mut();
    a.songs_open = true;
    a.lib_filter = Some(LibFilter::Artist("Zeca".into()));
    a.search = "rosa".into();
    h.run_steps(3);
    tap(&mut h, "+ Alinhamento com estas");
    assert_eq!(titles(&h, 0), ["Rosa"]);
}

#[test]
fn dragging_in_a_set_left_for_a_moment_keeps_the_place_in_it() {
    let (mut h, ids) = playing(PHONE);
    h.state_mut().pause_set();
    h.run_steps(3);
    let y = |h: &App, t: &str| place(h, t).y;
    let (x, from, to) = (h.ctx.screen_rect().right() - 28., y(&h, "Dois") + 9., y(&h, "Um"));
    drag(&mut h, pos2(x, from), pos2(x, to));
    assert_eq!(h.state().lib.sets[0].songs[0], ids[1]);
    h.state_mut().resume_set(0.);
    assert_eq!((h.state().current, h.state().set_pos), (Some(ids[1]), 0));
}

#[test]
fn deleting_from_home_stays_at_home() {
    let (mut h, ids) = with(&["Um\n", "Dois\n"], DESKTOP);
    h.state_mut().go_home();
    h.state_mut().panel = Some(Panel::ConfirmDelete(ids[0]));
    h.run_steps(3);
    tap(&mut h, "Apagar");
    assert_eq!(h.state().current, Some(ids[1]));
    assert!(h.state().desk.mode == desk::Mode::Home);
}

// ---------------------------------------------------------------- lists and search

#[test]
fn titles_with_accents_stand_with_their_letter() {
    let songs = ["Zulmira\nXana\n", "Água Viva\nÉlio\n", "Amor\nZeca\n", "Êxtase\nBia\n", "Fado\nEva\n"];
    let (mut h, _) = with(&songs, PHONE);
    let order = |h: &App| h.state().sorted_ids().into_iter().map(|s| s.1.title).collect::<Vec<_>>();
    assert_eq!(order(&h), ["Água Viva", "Amor", "Êxtase", "Fado", "Zulmira"]);
    h.state_mut().lib.settings.sort_by = SortBy::Artist;
    assert_eq!(order(&h), ["Êxtase", "Água Viva", "Fado", "Zulmira", "Amor"]);
    let a = h.state_mut();
    a.lib.settings.sort_by = SortBy::Title;
    a.lib.settings.min_rows_for_index = 1;
    a.songs_open = true;
    a.current = None;
    h.run_steps(4);
    let heads: Vec<String> = texts(&h).into_iter().map(|t| t.0).filter(|t| t.chars().count() == 1 && t.chars().all(char::is_alphabetic)).collect();
    assert_eq!(heads, ["A", "E", "F", "Z"]);
}

#[test]
fn search_finds_words_keys_and_chords() {
    let songs = ["Canção do Mar\nDulce\nKey: Am\n\n[Am]Fui bai[E7]lar no meu ba[Dm]tel\n", "Mon c\u{153}ur\nÉdith\nKey: G\n\n[G]Un jour\n", "Jose\u{301}\nZeca\nKey: G\n\n[C]la\n"];
    let (mut h, _) = with(&songs, PHONE);
    h.state_mut().songs_open = true;
    h.state_mut().current = None; // its title behind the list would be seen too
    for (q, found) in [("cancao", 0), ("BAILAR", 0), ("batel dulce", 0), ("#am", 0), ("[dm]", 0), ("coeur", 1), ("#G edith", 1), ("josé", 2), ("jose", 2)] {
        h.state_mut().search = q.into();
        h.run_steps(3);
        for (i, t) in ["Canção do Mar", "Mon c\u{153}ur", "Jose\u{301}"].iter().enumerate() {
            let rows = texts(&h).iter().filter(|x| x.0 == *t).count();
            assert_eq!(rows > 0, i == found, "{q}: {t}");
        }
    }
}

#[test]
fn a_tag_or_artist_with_an_accent_shows_every_song_it_counts() {
    let (mut h, _) = with(&["Um\nÉlio\nKeywords: Órgão\n", "Dois\nélio\nKeywords: órgão\n"], PHONE);
    h.state_mut().songs_open = true;
    h.state_mut().songs_tab = 4;
    h.run_steps(3);
    tap(&mut h, "Órgão");
    assert!(sees(&h, "Um") && sees(&h, "Dois"));
    tap(&mut h, "‹ Grupos");
    tap(&mut h, "Élio");
    assert!(sees(&h, "Um") && sees(&h, "Dois"));
    // and two sets made from it keep two names
    for _ in 0..2 {
        h.state_mut().songs_tab = 0;
        h.state_mut().set_view = None;
        h.state_mut().lib_filter = Some(LibFilter::Artist("Élio".into()));
        h.run_steps(3);
        tap(&mut h, "+ Alinhamento com estas");
    }
    let names: Vec<_> = h.state().lib.sets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Élio", "Élio (2)"]);
    assert_eq!(titles(&h, 0).len(), 2);
}

#[test]
fn a_tag_can_be_taken_out_wherever_it_is_written() {
    for text in ["{title: Um}\n{keywords: Lenta, Baile}\n\n[C]la\n", "Um\nEu\nKeywords: Lenta\nTags: Baile\n\n[C]la\n", "Um\nEu\nKeywords: Lenta\nKeywords: Baile\n\n[C]la\n"] {
        let (mut h, ids) = with(&[text], DESKTOP);
        h.state_mut().panel = Some(Panel::Organizer);
        h.run_steps(4);
        tap(&mut h, "Lenta  ×");
        let tags = |h: &App| song::parse(&h.state().lib.song(ids[0]).unwrap().text).meta.tags;
        assert_eq!(tags(&h), ["Baile"], "{text}");
        tap(&mut h, "Baile  ×");
        assert!(tags(&h).is_empty(), "{text}: {}", h.state().lib.songs[0].text);
        assert!(h.state().lib.songs[0].text.contains("[C]la"));
    }
}

#[test]
fn a_copy_changes_the_title_and_nothing_else() {
    let (mut h, _) = with(&[], PHONE);
    let l = &mut h.state_mut().lib;
    for text in ["{artist: Amor}\n{title: Amor}\n\n[C]Amor\n", "{t: t}\n\nla\n", "Key: C\nTitle: C\n\n[C]la\n", "Amor\nBanda\n\n[C]Amor\n", "{title: Amor}\r\n\r\nla\r\n"] {
        let id = l.add_song(text.into());
        l.song_mut(id).unwrap().zoom = Some(1.4);
        let (was, copy) = (l.song(id).unwrap().clone(), l.duplicate_song(id).unwrap());
        let copy = l.song(copy).unwrap().clone();
        let (a, b) = (song::parse(&was.text).meta, song::parse(&copy.text).meta);
        assert_eq!((b.title, b.artist, b.key), (format!("{} (cópia)", a.title), a.artist, a.key), "{}", copy.text);
        assert_eq!(copy.zoom, Some(1.4));
    }
}

// ---------------------------------------------------------------- sets and folders

#[test]
fn renaming_a_folder_past_another_ones_name_leaves_its_sets_alone() {
    let (mut h, _) = with(&["Um\n"], PHONE);
    let l = &mut h.state_mut().lib;
    let (a, b) = (l.push_set("Banda", true, vec![]), l.push_set("Banda X", true, vec![]));
    for (n, p) in [("Da Banda", "Banda"), ("Da X", "Banda X")] {
        let i = l.push_set(n, false, vec![]);
        l.sets[i].parent = Some(p.into());
    }
    let a_ = h.state_mut();
    a_.songs_open = true;
    a_.songs_tab = 3;
    a_.set_view = Some(b);
    h.run_steps(3);
    let r = texts(&h).into_iter().filter(|t| t.0 == "Banda X").map(|t| t.1).max_by(|x, y| x.top().total_cmp(&y.top())).unwrap();
    press(&mut h, r.right_center(), egui::PointerButton::Primary);
    key(&mut h, Key::End);
    key(&mut h, Key::Backspace);
    key(&mut h, Key::Backspace); // "Banda", for a moment
    write(&mut h, "s");
    let of = |h: &App, i: usize| (h.state().lib.sets[i].name.clone(), h.state().lib.sets[i].parent.clone());
    assert_eq!(of(&h, a).0, "Banda");
    assert_eq!(of(&h, b).0, "Bandas");
    assert_eq!(of(&h, 2).1.as_deref(), Some("Banda"));
    assert_eq!(of(&h, 3).1.as_deref(), Some("Bandas"));
    // left with the other's name, it gets a number
    key(&mut h, Key::Backspace);
    let away = place(&h, "Pastas");
    press(&mut h, away, egui::PointerButton::Primary);
    h.run_steps(3);
    let names: std::collections::HashSet<_> = h.state().lib.sets.iter().filter(|s| s.folder).map(|s| s.name.clone()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(of(&h, 2).1.as_deref(), Some("Banda"));
}

#[test]
fn a_new_set_or_folder_gets_a_name_of_its_own() {
    let (mut h, _) = with(&["Um\n"], PHONE);
    h.state_mut().songs_open = true;
    for tab in [3, 3, 1, 1] {
        h.state_mut().songs_tab = tab;
        h.state_mut().set_view = None;
        h.run_steps(3);
        h.state_mut().new_set_name = "Banda".into();
        h.run_steps(1);
        tap(&mut h, "Criar");
    }
    let i = h.state_mut().lib.duplicate_set(0).unwrap();
    let j = h.state_mut().lib.duplicate_set(0).unwrap();
    assert_ne!(h.state().lib.sets[i].name, h.state().lib.sets[j].name);
    let names: std::collections::HashSet<_> = h.state().lib.sets.iter().map(|s| s.name.clone()).collect();
    assert_eq!(names.len(), 6, "{names:?}");
}

/// Three songs in a set in use, the second one playing.
fn playing(size: egui::Vec2) -> (App, Vec<u64>) {
    let (mut h, ids) = with(&["Um\n\n[C]la\n", "Dois\n\n[C]la\n", "Tres\n\n[C]la\n", "Fora\n\n[C]la\n"], size);
    let a = h.state_mut();
    a.lib.push_set("Baile", false, ids[..3].to_vec());
    a.active_set = Some(0);
    a.set_pos = 1;
    a.open_song(ids[1], 0.);
    a.songs_open = true;
    a.songs_tab = 1;
    a.set_view = Some(0);
    h.run_steps(4);
    (h, ids)
}

#[test]
fn changing_a_set_in_use_keeps_the_place_in_it() {
    let at = |h: &App| (h.state().set_pos, h.state().lib.sets[0].songs.get(h.state().set_pos).copied());
    let (mut h, ids) = playing(PHONE);
    menu(&mut h, "Dois");
    tap(&mut h, "Para o início");
    assert_eq!(at(&h), (0, Some(ids[1])));
    menu(&mut h, "Dois");
    tap(&mut h, "Para o fim");
    assert_eq!(at(&h), (2, Some(ids[1])));
    menu(&mut h, "Um");
    tap(&mut h, "Remover do alinhamento");
    assert_eq!(at(&h), (1, Some(ids[1])));
    // tapped out in the picker
    tap(&mut h, "+ Adicionar músicas");
    tap(&mut h, "Tres");
    assert_eq!(at(&h), (0, Some(ids[1])));
    // and deleted from the library
    let (mut h, ids) = playing(PHONE);
    h.state_mut().panel = Some(Panel::ConfirmDelete(ids[0]));
    h.run_steps(3);
    tap(&mut h, "Apagar");
    assert_eq!(at(&h), (0, Some(ids[1])));
    assert_eq!(h.state().current, Some(ids[1]));
    // the one playing: the show goes on with the next
    h.state_mut().panel = Some(Panel::ConfirmDelete(ids[1]));
    h.run_steps(3);
    tap(&mut h, "Apagar");
    assert_eq!((h.state().current, at(&h)), (Some(ids[2]), (0, Some(ids[2]))));
}

#[test]
fn taking_out_one_of_two_leaves_the_place_where_it_was() {
    for (pos, after, next) in [(3, 3, None), (0, 0, Some(1))] {
        let (mut h, ids) = playing(PHONE);
        let a = h.state_mut();
        a.lib.sets[0].songs = vec![ids[0], ids[1], ids[2], ids[0]];
        a.set_pos = pos;
        a.open_song(ids[0], 0.);
        a.lib.sets[0].songs.remove(pos);
        a.follow_set_move(0, pos, None);
        assert_eq!((a.set_pos, a.next_in_set().map(|s| s.id)), (after, next.map(|n| ids[n])));
    }
}

#[test]
fn a_song_can_be_twice_in_a_set() {
    let (mut h, ids) = playing(PHONE);
    let a = h.state_mut();
    a.lib.sets[0].songs = vec![ids[0], ids[1], ids[0]];
    a.set_pos = 2;
    a.open_song(ids[0], 0.);
    h.run_steps(3);
    // the second time stays the second time
    tap(&mut h, "Ordenar…");
    tap(&mut h, "Por título (A-Z)");
    assert_eq!(titles(&h, 0), ["Dois", "Um", "Um"]);
    assert_eq!(h.state().set_pos, 2);
    tap(&mut h, "Desfazer ordem");
    assert_eq!(titles(&h, 0), ["Um", "Dois", "Um"]);
    assert_eq!(h.state().set_pos, 2);
    h.state_mut().step_song(-1, 0.);
    assert_eq!(h.state().current, Some(ids[1]));
}

#[test]
fn the_menu_of_a_song_in_a_set_can_play_it_again_in_another_set() {
    let (mut h, ids) = playing(PHONE);
    let l = &mut h.state_mut().lib;
    let (set, folder) = (l.push_set("Encore", false, vec![ids[0]]), l.push_set("Banda", true, vec![ids[0]]));
    let ctx = h.ctx.clone();
    for to in [set, folder] {
        h.state_mut().song_asked(&ctx, setpick::Ask::AddTo(ids[0], to), 0.);
    }
    // as from the menu in the library
    assert_eq!((titles(&h, set).len(), titles(&h, folder).len()), (2, 1));
}

#[test]
fn converting_chords_above_leaves_the_rest_as_it_was() {
    let charts: Vec<String> = Library::seeded().songs.into_iter().map(|s| s.text).collect();
    let more = ["Um\nEu\nKey: G\n\nG        D/F#\nÀ beira mar\n\nRefrão:\nC  G  2x\n", "Um\n\nA\nAmor\n\nE agora\nAm\n", "{title: Um}\n\ne|--0--3--|\nB|--1--0--|\n"].map(String::from);
    for text in charts.iter().chain(&more) {
        let once = crate::overlyrics::convert_chords_over_lyrics(text);
        assert_eq!(crate::overlyrics::convert_chords_over_lyrics(&once), once, "{text}");
        let words = |t: &str| {
            let mut depth = 0;
            t.chars().filter(|c| { if *c == '[' { depth += 1 } let keep = depth == 0 && c.is_lowercase(); if *c == ']' { depth -= 1 } keep }).collect::<String>()
        };
        if charts.contains(text) {
            assert_eq!(words(&once), words(text));
            assert_eq!(once.trim_end(), text.trim_end());
        }
    }
}

#[test]
fn undoing_the_order_keeps_what_was_added_twice() {
    let (mut h, ids) = playing(PHONE);
    tap(&mut h, "Ordenar…");
    tap(&mut h, "Por título (A-Z)");
    h.state_mut().lib.sets[0].songs.push(ids[0]);
    h.run_steps(2);
    tap(&mut h, "Desfazer ordem");
    assert_eq!(titles(&h, 0), ["Um", "Dois", "Tres", "Um"]);
}

#[test]
fn by_key_goes_by_the_keys_shown() {
    let (mut h, ids) = with(&["Um\nX\nKey: C\n", "Dois\nX\nKey: D\n", "Tres\nX\nKey: E\n"], PHONE);
    let a = h.state_mut();
    let i = a.lib.push_set("Baile", false, ids.clone());
    a.lib.sets[i].keys.insert(ids[0], 5); // F here
    a.lib.sort_set(i, library::SetSort::Key, 0);
    assert_eq!(titles(&h, 0), ["Dois", "Tres", "Um"]);
}

#[test]
fn dated_sets_go_by_date_however_it_is_typed() {
    let mut l = Library::default();
    for (n, d) in [("Outubro", "2027-10-01"), ("Fevereiro", "2027-2-1"), ("Janeiro", "2027-01-09"), ("Sem", ""), ("Um dia", "no verão")] {
        let i = l.push_set(n, false, vec![]);
        l.sets[i].date = d.into();
    }
    let names: Vec<_> = l.set_order(false).into_iter().map(|i| l.sets[i].name.as_str()).collect();
    assert_eq!(names, ["Janeiro", "Fevereiro", "Outubro", "Um dia", "Sem"]);
}

#[test]
fn a_song_from_the_bin_comes_back_whole() {
    let mut l = Library::default();
    let id = l.add_song("Um\n".into());
    l.song_mut(id).unwrap().notes = "nota".into();
    let set = l.push_set("Baile", false, vec![id]);
    l.sets[set].keys.insert(id, 3);
    l.delete_song(id);
    assert!(l.sets[set].keys.is_empty(), "its key in the set goes with it");
    // another song has its number now, as after a restore
    l.songs.push(Song { uid: "outra".into(), text: "Outra\n".into(), ..l.trash[0].song.clone() });
    let back = l.restore_song(0).unwrap();
    assert_ne!(back, id);
    assert_eq!((l.song(back).unwrap().text.as_str(), l.song(back).unwrap().notes.as_str()), ("Um\n", "nota"));
}

#[test]
fn opening_another_song_from_a_tool_leaves_the_set_for_a_moment() {
    let (mut h, ids) = playing(DESKTOP);
    h.state_mut().songs_open = false;
    let t = library::unix_now();
    h.state_mut().lib.history.push(library::HistoryEntry { song: ids[3], title: "Fora".into(), at: t, set: None });
    h.state_mut().panel = Some(Panel::Usage);
    h.run_steps(4);
    tap(&mut h, "Fora");
    assert_eq!((h.state().current, h.state().active_set, h.state().paused_set), (Some(ids[3]), None, Some((0, 1))));
    h.state_mut().resume_set(0.);
    h.state_mut().panel = Some(Panel::Organizer);
    h.run_steps(4);
    tap(&mut h, "Duplicar esta música");
    assert_eq!((h.state().active_set, h.state().paused_set), (None, Some((0, 1))));
}

// ---------------------------------------------------------------- the editor

#[test]
fn leaving_the_editor_keeps_what_was_written_and_only_that() {
    let ok = |h: &mut App| {
        let at = h.ctx.read_response(Id::new("modal_ok")).unwrap().rect.center();
        press(h, at, egui::PointerButton::Primary);
    };
    let esc = |h: &mut App| key(h, Key::Escape);
    let back = |h: &mut App| {
        let ctx = h.ctx.clone();
        h.state_mut().back(&ctx, 0.);
        h.run_steps(2);
    };
    type Leave<'a> = &'a dyn Fn(&mut App);
    let ways: [(&str, Leave); 3] = [("ok", &ok), ("esc", &esc), ("back", &back)];
    for (name, leave) in ways {
        let (mut h, ids) = with(&["Um\n\n[C]la\n"], DESKTOP);
        // a new song nobody wrote is not a song
        h.state_mut().begin_edit(None);
        h.run_steps(3);
        leave(&mut h);
        assert_eq!((h.state().panel, h.state().lib.songs.len()), (None, 1), "{name}");
        // looked at while a sync brings another version: that one stays
        h.state_mut().begin_edit(Some(ids[0]));
        h.run_steps(3);
        h.state_mut().lib.songs[0].text = "Um\n\n[C]do outro aparelho\n".into();
        leave(&mut h);
        assert_eq!(h.state().lib.songs[0].text, "Um\n\n[C]do outro aparelho\n", "{name}");
        // written: kept
        h.state_mut().begin_edit(Some(ids[0]));
        h.state_mut().editor_text += "mais\n";
        h.run_steps(3);
        leave(&mut h);
        assert!(h.state().lib.songs[0].text.ends_with("mais\n"), "{name}");
        assert_eq!((h.state().panel, h.state().lib.revisions.len()), (None, 1), "{name}");
    }
}

#[test]
fn the_editors_buttons_write_where_the_cursor_is() {
    for above in [false, true] {
        let (mut h, ids) = with(&["Um\nEu\n\nprimeira\nsegunda\n"], DESKTOP);
        h.state_mut().lib.settings.editor_chords_above = above;
        h.state_mut().begin_edit(Some(ids[0]));
        h.run_steps(3);
        let at = texts(&h).into_iter().rev().find(|t| t.0.contains("primeira")).unwrap().1;
        // the end of "primeira", the fourth line
        press(&mut h, pos2(at.right() + 40., at.top() + at.height() * 0.7), egui::PointerButton::Primary);
        let label = if above { "( )" } else { "[ ]" };
        let ins = if above { "()" } else { "[]" };
        tap(&mut h, label);
        assert_eq!(h.state().editor_text, format!("Um\nEu\n\nprimeira{ins}\nsegunda\n"));
        // and between the brackets one goes on writing
        write(&mut h, "G");
        assert_eq!(h.state().editor_text, format!("Um\nEu\n\nprimeira{}\nsegunda\n", ins.replace(['[', '('], if above { "(G" } else { "[G" })));
    }
}

#[test]
fn ten_versions_are_kept_and_one_can_be_restored() {
    let (mut h, ids) = with(&["Um\n\nversao 0\n"], DESKTOP);
    for n in 1..=12 {
        h.state_mut().begin_edit(Some(ids[0]));
        h.state_mut().editor_text = format!("Um\n\nversao {n}\n");
        h.state_mut().save_editor(0.);
    }
    assert_eq!(h.state().lib.revisions.len(), 10);
    let saved = json(&h.state().lib);
    let back: Library = serde_json::from_value(saved).unwrap();
    assert_eq!(back.revisions.len(), 10);
    h.state_mut().begin_edit(Some(ids[0]));
    h.run_steps(3);
    tap(&mut h, "Versões");
    h.run_steps(5);
    let v = texts(&h).into_iter().find(|t| t.0.ends_with("· Um")).expect("a version").1.center();
    press(&mut h, v, egui::PointerButton::Primary);
    assert!(h.state().editor_text.contains("versao 11"));
    let save = place(&h, "Guardar");
    press(&mut h, save, egui::PointerButton::Primary);
    assert!(h.state().lib.songs[0].text.contains("versao 11"));
    assert!(h.state().lib.revisions[0].text.contains("versao 12"));
}

// ---------------------------------------------------------------- the reports

#[test]
fn the_report_opens_in_a_spreadsheet_as_it_is() {
    let (mut h, ids) = with(&["\"Heroes\"; ao vivo\nX\nCCLI: 12;3\n"], PHONE);
    let day = 86_400;
    for at in [10 * day, 12 * day] {
        h.state_mut().lib.history.push(library::HistoryEntry { song: ids[0], title: String::new(), at: at + day / 2, set: None });
    }
    let rows = h.state().lib.usage_report(0);
    let csv = h.state().report_text(&rows, true);
    let line = csv.lines().nth(1).unwrap();
    assert!(line.starts_with("\"\"\"Heroes\"\"; ao vivo\";\"12;3\";2;"), "{line}");
}

#[test]
fn dates_are_those_of_the_persons_clock() {
    use chrono::TimeZone;
    // half past midnight here, whatever the time in Greenwich
    let t = chrono::Local.with_ymd_and_hms(2026, 7, 4, 0, 30, 0).unwrap().timestamp() as u64;
    assert_eq!(library::format_date_time(t), "04/07/2026 00:30");
    let mut l = Library::default();
    let id = l.add_song("Um\n".into());
    // one evening, from half past nine to half past midnight... is two days; three plays in one day is one
    for h in [1, 12, 23] {
        let at = chrono::Local.with_ymd_and_hms(2026, 7, 4, h, 0, 0).unwrap().timestamp() as u64;
        l.history.push(library::HistoryEntry { song: id, title: String::new(), at, set: None });
    }
    assert_eq!(l.usage_report(0)[0].3, 1);
}

// ---------------------------------------------------------------- everything reaches the disk

#[test]
fn every_tool_that_changes_something_saves_it() {
    let d = Folder::new();
    let mut h = start(&d, Some("welcome"), DESKTOP);
    tap(&mut h, "Português");
    h.run_steps(8);
    // after each thing done: what is on the disk is what is on the screen
    let saved = |h: &mut App, what: &str, before: &mut serde_json::Value| {
        h.run_steps(8);
        let now = json(&h.state().lib);
        assert_ne!(now, *before, "{what} did nothing");
        assert_eq!(json(&Library::load(&d.library()).unwrap()), now, "{what} is not on the disk");
        *before = now;
    };
    let mut was = json(&h.state().lib);
    let id = h.state().lib.songs.iter().find(|s| s.text.starts_with("Amazing Grace")).unwrap().id;
    h.state_mut().open_song(id, 0.);
    h.state_mut().panel = Some(Panel::Organizer);
    h.run_steps(4);
    tap(&mut h, "Nova etiqueta");
    write(&mut h, "Baile, Órgão");
    key(&mut h, Key::Enter);
    saved(&mut h, "a tag", &mut was);
    let at = place(&h, "5 de 5");
    press(&mut h, at - vec2(100., 0.), egui::PointerButton::Primary);
    saved(&mut h, "the stars", &mut was);
    let at = place(&h, "Nos favoritos");
    press(&mut h, pos2(at.x - 80., at.y - 10.), egui::PointerButton::Primary);
    saved(&mut h, "the favourite", &mut was);
    h.state_mut().panel = Some(Panel::Annotations);
    h.run_steps(4);
    tap(&mut h, "Começar só com voz no 1.º verso.");
    write(&mut h, "Olá! ");
    saved(&mut h, "the note", &mut was);
    h.state_mut().panel = Some(Panel::Profiles);
    h.run_steps(4);
    tap(&mut h, "Nome (ex.: Voz, Guitarra)");
    write(&mut h, "Voz");
    tap(&mut h, "Guardar as definições atuais");
    saved(&mut h, "a profile", &mut was);
    h.state_mut().lib.settings.font_scale = 1.7;
    tap(&mut h, "Usar");
    assert_eq!(h.state().lib.settings.font_scale, 1.);
    tap(&mut h, "Apagar");
    saved(&mut h, "deleting the profile", &mut was);
    h.state_mut().panel = Some(Panel::Replace);
    h.run_steps(4);
    tap(&mut h, "Procurar");
    write(&mut h, "GRACE");
    tap(&mut h, "Substituir por");
    write(&mut h, "graça");
    let n = texts(&h).into_iter().find(|t| t.0.starts_with("Substituir ") && t.0.ends_with("(es)")).unwrap().0;
    tap(&mut h, &n);
    saved(&mut h, "replacing", &mut was);
    assert!(h.state().lib.songs.iter().any(|s| s.text.contains("graça")));
    let undo = texts(&h).into_iter().find(|t| t.0.starts_with("Desfazer")).unwrap().0;
    tap(&mut h, &undo);
    saved(&mut h, "undoing the replace", &mut was);
    assert!(!h.state().lib.songs.iter().any(|s| s.text.contains("graça")));
    // a song to the bin, back, and the bin emptied
    let id = h.state().current.unwrap();
    for _ in 0..2 {
        h.state_mut().panel = Some(Panel::ConfirmDelete(h.state().lib.songs[0].id));
        h.run_steps(4);
        tap(&mut h, "Apagar");
        saved(&mut h, "deleting", &mut was);
    }
    h.state_mut().panel = Some(Panel::Trash);
    h.run_steps(4);
    tap(&mut h, "Restaurar");
    saved(&mut h, "restoring", &mut was);
    tap(&mut h, "Esvaziar reciclagem");
    tap(&mut h, "Tem a certeza? Apagar");
    saved(&mut h, "emptying the bin", &mut was);
    assert!(h.state().lib.song(id).is_some() || h.state().lib.songs.len() == 4);
    // the history
    h.state_mut().panel = Some(Panel::History);
    h.run_steps(4);
    tap(&mut h, "Mais tocadas");
    tap(&mut h, "Limpar histórico");
    tap(&mut h, "Tem a certeza? Apagar");
    saved(&mut h, "clearing the history", &mut was);
    // a set: date, pin, notes, order by dragging, its own key, deleted
    let a = h.state_mut();
    a.panel = None;
    a.songs_open = true;
    a.songs_tab = 1;
    a.set_view = Some(0);
    let songs: Vec<u64> = a.lib.songs.iter().map(|s| s.id).take(3).collect();
    a.lib.sets[0].songs = songs.clone();
    h.run_steps(4);
    let head = texts(&h).into_iter().find(|t| t.0.starts_with("2027-01-10")).unwrap().0;
    tap(&mut h, &head);
    h.run_steps(4);
    tap(&mut h, "Hoje");
    assert_eq!(h.state().lib.sets[0].date, chrono::Local::now().format("%Y-%m-%d").to_string());
    saved(&mut h, "the date", &mut was);
    tap(&mut h, "Fixar no topo da lista");
    saved(&mut h, "the pin", &mut was);
    let head = texts(&h).into_iter().find(|t| t.0.starts_with(&h.state().lib.sets[0].date) && t.0.contains("9h")).unwrap().0;
    tap(&mut h, &head); // closed again: the songs are in view
    h.run_steps(8);
    let rows: Vec<String> = titles(&h, 0);
    let (x, from, to) = (place(&h, &rows[0]).x, place(&h, &rows[0]).y, place(&h, &rows[2]).y + 30.);
    let handle = h.ctx.screen_rect().left() + 8. + 860. - 28.;
    assert!(x < handle);
    drag(&mut h, pos2(handle, from + 9.), pos2(handle, to));
    assert_eq!(h.state().lib.sets[0].songs, [songs[1], songs[2], songs[0]]);
    saved(&mut h, "the order", &mut was);
    menu(&mut h, &rows[0]);
    tap(&mut h, "Tom neste alinhamento");
    tap(&mut h, "+ meio-tom");
    saved(&mut h, "the key in the set", &mut was);
    key(&mut h, Key::Escape);
    h.state_mut().songs_open = true;
    h.run_steps(3);
    tap(&mut h, "Apagar alinhamento");
    tap(&mut h, "Tem a certeza? Apagar");
    saved(&mut h, "deleting the set", &mut was);
}

#[test]
fn a_file_given_to_a_second_palco_opens_in_the_first() {
    let d = Folder::new();
    let file = d.0.join("Canção nova.cho");
    std::fs::write(&file, "{title: Canção nova}\n\n[C]la\n").unwrap();
    let data = d.0.join("dados");
    let first = crate::single::claim(&data, &[]);
    let mut h = start(&d, None, PHONE);
    let (dir, files) = (data.clone(), vec![file]);
    let second = std::thread::spawn(move || matches!(crate::single::claim(&dir, &files), crate::single::Claim::Taken));
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        h.run_steps(1);
        if h.state().current_song().is_some_and(|s| library::song_title(&s) == "Canção nova") {
            break;
        }
    }
    assert!(second.join().unwrap(), "the second one closes");
    assert_eq!(library::song_title(&h.state().current_song().unwrap()), "Canção nova");
    assert!(h.state().desk.mode == desk::Mode::Read);
    drop(first);
}

#[test]
fn the_song_and_the_set_in_use_come_back() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    let a = h.state_mut();
    a.active_set = Some(0);
    a.set_pos = 1;
    let id = a.lib.sets[0].songs[1];
    a.open_song(id, 1.);
    h.run_steps(2);
    close(h);
    let h = start(&d, None, PHONE);
    let a = h.state();
    assert_eq!((a.current, a.active_set, a.set_pos), (Some(id), Some(0), 1));
    assert!(a.desk.mode == desk::Mode::Home, "it opens on Home");
    close(h);
    let mut l = Library::load(&d.library()).unwrap();
    l.settings.start_in_song = true;
    crate::storage::save(&l, &d.library()).unwrap();
    assert!(start(&d, None, PHONE).state().desk.mode == desk::Mode::Read);
}

#[test]
fn a_placeholder_speaks_the_persons_language() {
    let (mut h, _) = with(&["Um\nX\n"], PHONE);
    let a = h.state_mut();
    a.lib.settings.language = crate::i18n::ENGLISH;
    let i = a.lib.push_set("Gig", false, vec![]);
    a.lib.add_placeholder(i, "Later").unwrap();
    a.songs_open = true;
    a.songs_tab = 1;
    a.set_view = Some(i);
    h.run_steps(4);
    assert!(sees(&h, "Later") && sees(&h, "(still to get)"));
}

/// The editor takes any chart without changing what was not touched.
#[test]
fn looking_at_a_chart_in_any_editor_changes_nothing() {
    let charts = [
        "Um\r\nEu\r\n\r\n[C]la [G]la\r\n[Am]\r\n",
        "\u{feff}Um\nEu\nKey: Bb\n\n[Bb]Ação [Cm7(b5)]coração[F7sus4]\n[Eb/G] [Bb] x4\n| [C] | [G] |\n",
        "{title: Um}\n{artist: Eu}\n{soc}\n[C]la[G\n{eoc}\n\n\ne|--0--3--|\nB|--1--0--|\n",
        "",
        "\n\n",
        "[C]sem título\n",
        "Um\n\nRefrão:\n[C][G][Am]\n[N.C.]fala\n\u{1F3B8} [E]olé\n",
    ];
    for chart in charts {
        assert_eq!(crate::above::song_text(&crate::above::units(chart)), chart);
        assert_eq!(chordmove::join(&chordmove::split(chart)), chart);
        for (above, drag) in [(true, false), (false, false), (true, true)] {
            let (mut h, ids) = with(&[chart], PHONE);
            h.state_mut().lib.settings.editor_chords_above = above;
            h.state_mut().begin_edit(Some(ids[0]));
            h.state_mut().editor_drag = drag;
            h.run_steps(4);
            assert_eq!(h.state().editor_text, chart, "above {above} drag {drag}");
        }
    }
}

/// How long the lists take with a big library. Run by hand: `-- --ignored --nocapture big_library`.
#[test]
#[ignore]
fn a_big_library_stays_quick() {
    let (mut h, _) = with(&[], DESKTOP);
    let a = h.state_mut();
    for n in 0..2000 {
        a.lib.add_song(format!("Canção {n}\nArtista {}\nKey: G\n\n{}", n % 90, "[G]uma linha de [Am]letra com acordes\n".repeat(30)));
    }
    let time = |what: &str, h: &mut App| {
        h.run_steps(2);
        let t = std::time::Instant::now();
        h.run_steps(10);
        println!("{what}: {:.1} ms a frame", t.elapsed().as_secs_f32() * 100.);
    };
    for by in [SortBy::Title, SortBy::Artist] {
        h.state_mut().lib.settings.sort_by = by;
        h.state().sorted_ids();
        let t = std::time::Instant::now();
        (0..10).for_each(|_| drop(h.state().sorted_ids()));
        println!("sorted by {by:?}: {:.1} ms", t.elapsed().as_secs_f32() * 100.);
    }
    h.state_mut().songs_open = true;
    time("list", &mut h);
    h.state_mut().search = "acordes #g".into();
    time("search", &mut h);
    h.state_mut().songs_tab = 4;
    time("groups", &mut h);
    h.state_mut().songs_open = false;
    h.state_mut().panel = Some(Panel::Replace);
    h.state_mut().tools.find = "letra".into();
    time("replace", &mut h);
    h.state_mut().panel = Some(Panel::Organizer);
    time("organizer", &mut h);
}

/// Pictures to look at: `PALCO_SHOTS=<folder> cargo test --lib -- --ignored pictures_of_the_library`.
#[test]
#[ignore]
fn pictures_of_the_library() {
    let Some(dir) = std::env::var_os("PALCO_SHOTS").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for (size, s) in [(PHONE, "phone"), (DESKTOP, "desktop")] {
        for shot in ["library", "menu", "set", "folder", "pick", "organizer", "trash", "history", "usage", "profiles", "replace", "restore", "editor", "versions", "delete", "sets", "empty", "language"] {
            let launch = Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: None, files: Vec::new(), unlocked: None };
            let mut h: App = Harness::builder().with_size(size).wgpu().build_eframe(|cc| PalcoApp::new(cc, launch));
            crate::i18n::set_language(crate::i18n::PORTUGUESE);
            let a = h.state_mut();
            a.lib = Library::seeded();
            a.lib.settings.language = crate::i18n::PORTUGUESE;
            let long = a.lib.add_song("Uma canção com um título mesmo muito comprido que não cabe\nUm artista, outro artista e ainda mais outro artista convidado\nKey: F#m\nKeywords: Casamento, Baile, Entrada, Muito lenta\n\n[F#m]la\n".into());
            a.lib.sets[0].songs.push(long);
            a.lib.sets[2].songs.push(long);
            a.open_song(long, 1.);
            a.active_set = Some(0);
            a.set_pos = 3;
            let ids: Vec<u64> = a.lib.songs.iter().map(|s| s.id).collect();
            for (k, id) in ids.iter().enumerate() {
                let title = library::song_title(a.lib.song(*id).unwrap());
                a.lib.history.push(library::HistoryEntry { song: *id, title, at: 1_790_000_000 + k as u64 * 50_000, set: Some("Ensaio de domingo de manhã".into()) });
            }
            match shot {
                "library" | "menu" => a.songs_open = true,
                "set" | "pick" => (a.songs_open, a.songs_tab, a.set_view, a.set_pick) = (true, 1, Some(0), shot == "pick"),
                "folder" => (a.songs_open, a.songs_tab, a.set_view) = (true, 3, Some(2)),
                "sets" => (a.songs_open, a.songs_tab) = (true, 1),
                "organizer" => a.panel = Some(Panel::Organizer),
                "trash" => {
                    a.lib.delete_song(long);
                    a.lib.delete_song(ids[0]);
                    a.current = None;
                    a.active_set = None;
                    a.panel = Some(Panel::Trash);
                }
                "history" => a.panel = Some(Panel::History),
                "usage" => (a.panel, a.tools.period) = (Some(Panel::Usage), 3),
                "profiles" => {
                    a.lib.save_profile("Voz");
                    a.lib.save_profile("Guitarra elétrica do Zé Manel (ensaios de quinta)");
                    a.panel = Some(Panel::Profiles);
                }
                "replace" => (a.panel, a.tools.find, a.tools.with) = (Some(Panel::Replace), "a".into(), "b".into()),
                "restore" => a.panel = Some(Panel::Restore),
                "editor" => a.begin_edit(Some(long)),
                "versions" => {
                    for n in 0..3 {
                        a.begin_edit(Some(long));
                        a.editor_text += &format!("mais {n}\n");
                        a.save_editor(0.);
                    }
                    a.begin_edit(Some(long));
                }
                "delete" => a.panel = Some(Panel::ConfirmDelete(long)),
                "empty" => {
                    a.lib = Library { settings: a.lib.settings.clone(), ..Default::default() };
                    a.current = None;
                    a.active_set = None;
                    a.songs_open = true;
                }
                _ => a.ask_language = true,
            }
            h.run_steps(6);
            if shot == "menu" {
                menu(&mut h, "Nascer do Dia");
            }
            if shot == "versions" {
                tap(&mut h, "Versões");
                h.run_steps(4);
            }
            h.render().unwrap().save(dir.join(format!("{s}-{shot}.png"))).unwrap();
        }
    }
}

/// What the bar and stage mode say comes next is what "›" opens, also when the song playing
/// was just taken out of the set.
#[test]
fn the_next_song_named_is_the_one_that_opens() {
    let next = |t: &str| crate::tf!("A seguir: {t}");
    let start = |pos: usize| {
        let (mut h, ids) = with(&["Um\n\n[C]la\n", "Dois\n\n[C]la\n", "Tres\n\n[C]la\n", "Quatro\n\n[C]la\n"], vec2(1280., 1100.));
        let a = h.state_mut();
        a.lib.push_set("Baile", false, ids.clone());
        a.active_set = Some(0);
        a.set_pos = pos;
        a.open_song(ids[pos], 0.);
        (a.songs_open, a.songs_tab, a.set_view) = (true, 1, Some(0));
        h.run_steps(4);
        menu(&mut h, ["Um", "Dois", "Tres", "Quatro"][pos]);
        tap(&mut h, "Remover do alinhamento");
        h.state_mut().songs_open = false;
        h.run_steps(3);
        (h, ids)
    };
    let (mut h, ids) = start(1);
    assert!(sees(&h, &next("Tres")), "{:?}", texts(&h));
    h.state_mut().lib.settings.stage_mode = true;
    h.run_steps(3);
    assert!(sees(&h, &crate::tf!("A seguir: {t} (próxima música)", t = "Tres")), "{:?}", texts(&h));
    h.state_mut().lib.settings.stage_mode = false;
    h.run_steps(3);
    tap(&mut h, "›");
    assert_eq!(h.state().current, Some(ids[2]));
    assert!(sees(&h, &next("Quatro")));
    // the first one gone: nothing comes before it
    let (mut h, ids) = start(0);
    tap(&mut h, "‹");
    assert_eq!(h.state().current, Some(ids[0]));
    // the last one gone: nothing comes after it, and the one before is still before
    let (mut h, ids) = start(3);
    assert!(sees(&h, "Última música"), "{:?}", texts(&h));
    tap(&mut h, "›");
    assert_eq!(h.state().current, Some(ids[3]));
    tap(&mut h, "‹");
    assert_eq!(h.state().current, Some(ids[2]));
}

#[test]
fn draft_retries_and_recovers_the_right_song() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    let id = h.state_mut().lib.add_song("First\n".into());
    h.state_mut().lib.add_song("Second\n".into());
    h.state_mut().dirty = true;
    h.state_mut().save_now().unwrap();
    let path = d.library().with_file_name("rascunho.json");
    std::fs::create_dir(&path).unwrap();
    h.state_mut().begin_edit(Some(id));
    h.state_mut().editor_text = "Second\n".into();
    let ctx = egui::Context::default();
    h.state_mut().keep_draft_file(&ctx, 2.0);
    std::fs::remove_dir(&path).unwrap();
    h.state_mut().keep_draft_file(&ctx, 9.0);
    assert!(path.is_file());
    killed(h);
    let h = start(&d, None, PHONE);
    assert_eq!(h.state().lib.song(id).unwrap().text, "Second\n");
}

#[test]
fn saving_before_the_next_frame_retires_the_old_draft() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    let a = h.state_mut();
    a.begin_edit(None);
    a.editor_text = "Earlier\n".into();
    a.keep_draft_file(&egui::Context::default(), 2.0);
    a.editor_text = "Latest\n".into();
    a.save_editor(2.1);
    a.panel = None;
    a.save_now().unwrap();
    killed(h);
    let h = start(&d, None, PHONE);
    assert!(!h.state().lib.songs.iter().any(|s| s.text == "Earlier\n"));
    assert!(h.state().lib.songs.iter().any(|s| s.text == "Latest\n"));
}

#[test]
fn cancelled_and_undone_drafts_stay_gone_after_a_restart() {
    for cancel in [true, false] {
        let d = Folder::new();
        let mut h = start(&d, Some("songs"), PHONE);
        tap(&mut h, "Português");
        let count = h.state().lib.songs.len();
        h.state_mut().begin_edit(None);
        let template = h.state().editor_text.clone();
        h.state_mut().editor_text = "Discard me\n".into();
        h.run_steps(8);
        let file = d.library().with_file_name("rascunho.json");
        assert!(file.is_file());
        if cancel {
            let at = place(&h, "Cancelar");
            h.state_mut().dirty = true;
            h.state_mut().saved_at = 10000.0;
            press(&mut h, at, egui::PointerButton::Primary);
        } else {
            let a = h.state_mut();
            a.editor_hist.watch(&template, &a.editor_text, 1., None);
            h.input_mut().events.push(egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
            h.run_steps(2);
            assert_eq!(h.state().editor_text, template);
        }
        h.run_steps(4);
        assert!(!file.exists());
        killed(h);
        assert_eq!(start(&d, None, PHONE).state().lib.songs.len(), count);
    }
}

#[test]
fn the_lyrics_only_draft_survives_closing_the_panel_and_a_restart() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    let count = h.state().lib.songs.len();
    h.state_mut().panel = Some(Panel::LyricsOnly);
    h.run_steps(2);
    h.state_mut().words_new.title = "Barco".into();
    h.state_mut().words_new.artist = "Ana".into();
    h.state_mut().words_new.text = "A noite cai\nE vem\n".into();
    h.run_steps(4);
    let file = d.library().with_file_name("rascunho-letra.json");
    assert!(file.is_file());
    // closing the panel keeps what was written
    h.state_mut().panel = None;
    h.run_steps(2);
    h.state_mut().panel = Some(Panel::LyricsOnly);
    h.run_steps(2);
    assert_eq!(h.state().words_new.text, "A noite cai\nE vem\n");
    killed(h);
    // the app opened again: the draft is there, and no song was added yet
    let mut h = start(&d, None, DESKTOP);
    assert_eq!(h.state().lib.songs.len(), count);
    assert_eq!(
        (h.state().words_new.title.as_str(), h.state().words_new.artist.as_str(), h.state().words_new.text.as_str()),
        ("Barco", "Ana", "A noite cai\nE vem\n")
    );
    // adding it makes the song and the draft goes away
    h.state_mut().panel = Some(Panel::LyricsOnly);
    h.run_steps(2);
    tap(&mut h, "Adicionar à biblioteca");
    h.run_steps(3);
    assert_eq!(h.state().lib.songs.len(), count + 1);
    assert!(!file.exists());
    assert!(h.state().words_new.text.is_empty());
}

#[test]
fn another_editor_cannot_replace_a_pending_save() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    let a = h.state_mut();
    a.begin_edit(None);
    a.editor_text = "Earlier\n".into();
    a.keep_draft_file(&egui::Context::default(), 2.0);
    a.editor_text = "Still here\n".into();
    a.save_editor(2.1);
    a.panel = None;
    let blocked = d.library().with_extension("tmp");
    std::fs::create_dir(&blocked).unwrap();
    a.begin_edit(None);
    assert!(a.panel != Some(Panel::Editor) && a.notice.is_some());
    std::fs::remove_dir(blocked).unwrap();
    killed(h);
    let h = start(&d, None, PHONE);
    assert!(h.state().lib.songs.iter().any(|s| s.text == "Still here\n"));
}

#[test]
fn failed_draft_flush_blocks_back_and_preserves_the_last_copy() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    let a = h.state_mut();
    let ctx = egui::Context::default();
    a.begin_edit(None);
    a.editor_text = "First version\n".into();
    a.keep_draft_file(&ctx, 2.0);
    a.editor_text = "Last version\n".into();
    let blocked = d.library().with_file_name("rascunho.tmp");
    let library = d.library().with_extension("tmp");
    for p in [&blocked, &library] {
        std::fs::create_dir(p).unwrap();
    }
    // neither the draft nor the library: it stays and says why, once
    assert!(a.back(&ctx, 2.1));
    assert!(a.panel == Some(Panel::Editor) && a.notice.take().is_some());
    assert!(d.library().with_file_name("rascunho.json").is_file());
    assert!(a.back(&ctx, 2.2));
    assert!(a.panel.is_none() && a.dirty, "still to be saved");
    for p in [&blocked, &library] {
        std::fs::remove_dir(p).unwrap();
    }
    a.save_now().unwrap();
    killed(h);
    let h = start(&d, None, PHONE);
    assert!(h.state().lib.songs.iter().any(|s| s.text == "Last version\n"));
}

/// Neither the draft nor the library fits: "Guardar" never says it is saved, and another song
/// does not take the place of the one that is only in memory.
#[test]
fn a_song_only_in_memory_is_not_called_saved_nor_replaced() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), PHONE);
    tap(&mut h, "Português");
    let a = h.state_mut();
    a.begin_edit(None);
    a.editor_text = "Only here\n".into();
    let blocked = [d.library().with_file_name("rascunho.tmp"), d.library().with_extension("tmp")];
    for p in &blocked {
        std::fs::create_dir(p).unwrap();
    }
    for at in [2.0, 3.0] {
        assert!(!a.save_editor(at), "at {at}");
        assert!(a.notice.take().is_some());
        assert!(a.toast.as_ref().is_none_or(|t| t.0 != tr("Música guardada")), "{:?}", a.toast);
    }
    assert!(a.back(&egui::Context::default(), 4.0) && a.panel.is_none(), "leaving works");
    a.begin_edit(None);
    assert!(a.panel != Some(Panel::Editor) && a.notice.is_some());
    for p in &blocked {
        std::fs::remove_dir(p).unwrap();
    }
    a.save_now().unwrap();
    assert!(Library::load(&d.library()).unwrap().songs.iter().any(|s| s.text == "Only here\n"));
}

/// The window could not close: what was written until then went to the library, still unsaved.
#[test]
fn cancelling_after_a_refused_close_gives_up_only_what_came_later() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    h.state_mut().ask_language = false;
    h.run_steps(8);
    h.state_mut().begin_edit(None);
    h.state_mut().editor_text = "Before\n".into();
    let blocked = d.library().with_extension("tmp");
    std::fs::create_dir(&blocked).unwrap();
    assert!(held_open(&mut h));
    let a = h.state_mut();
    let ctx = egui::Context::default();
    a.editor_text += "later\n";
    a.keep_draft_file(&ctx, 1e6);
    a.give_up_draft(1e6 + 0.1);
    a.panel = None;
    a.keep_draft_file(&ctx, 1e6 + 0.2);
    killed(h);
    // recovered, and killed again before the disk is back
    let h = start(&d, None, DESKTOP);
    assert!(h.state().lib.songs.iter().any(|s| s.text == "Before\n"));
    killed(h);
    std::fs::remove_dir(blocked).unwrap();
    let h = start(&d, None, DESKTOP);
    assert_eq!(h.state().lib.songs.iter().filter(|s| s.text.starts_with("Before")).map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Before\n"]);
}

/// The same, with the text box emptied: leaving it like that gives up nothing from before.
#[test]
fn an_emptied_editor_does_not_lose_what_was_handed_over() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    h.state_mut().ask_language = false;
    h.run_steps(8);
    h.state_mut().begin_edit(None);
    h.state_mut().editor_text = "Before\n".into();
    let blocked = d.library().with_extension("tmp");
    std::fs::create_dir(&blocked).unwrap();
    assert!(held_open(&mut h));
    let a = h.state_mut();
    let ctx = egui::Context::default();
    a.editor_text.clear();
    a.keep_draft_file(&ctx, 1e6);
    a.notice = None;
    assert!(a.back(&ctx, 1e6 + 0.1) && a.panel.is_none());
    killed(h);
    std::fs::remove_dir(blocked).unwrap();
    let h = start(&d, None, DESKTOP);
    assert!(h.state().lib.songs.iter().any(|s| s.text == "Before\n"));
}

#[test]
fn only_looking_says_an_edit_is_not_kept_and_unpacks_no_backup() {
    let d = Folder::new();
    std::fs::create_dir_all(d.library().parent().unwrap()).unwrap();
    let mut mine = Library::default();
    let id = mine.add_song("Minha\n".into());
    crate::storage::save(&mine, &d.library()).unwrap();
    // a whole backup, with a file
    let sheet = d.0.join("folha.pdf");
    std::fs::write(&sheet, "pdf").unwrap();
    let mut other = Library::default();
    let o = other.add_song("Outra\n".into());
    other.song_mut(o).unwrap().files.push(crate::song::Attachment { name: "folha.pdf".into(), path: sheet.to_string_lossy().into_owned(), kind: crate::sheet::FileKind::Pdf });
    let backup = d.0.join("a.palcobackup");
    std::fs::write(&backup, crate::app::backup::backup_zip(&other).unwrap().0).unwrap();
    let mut h = only_look(&d);
    let a = h.state_mut();
    a.begin_edit(Some(id));
    a.editor_text += "mais\n";
    assert!(a.save_editor(1.0));
    assert!(a.toast.as_ref().is_some_and(|t| t.0 == tr("A alteração só dura até fechar a app: nada está a ser guardado.")), "{:?}", a.toast);
    assert!(a.offer_restore(&backup));
    a.restore_pending(2.0);
    assert!(a.lib.songs[0].text.starts_with("Minha"));
    let files = std::fs::read_dir(d.0.join("dados/anexos")).map(|r| r.count()).unwrap_or(0);
    assert_eq!(files, 0);
}

/// Once the library is saved the draft no longer speaks for it: what came by sync since stays.
#[test]
fn an_emptied_draft_does_not_undo_what_came_after_the_save() {
    let d = Folder::new();
    let mut h = start(&d, Some("songs"), DESKTOP);
    h.state_mut().ask_language = false;
    h.run_steps(8);
    h.state_mut().begin_edit(None);
    h.state_mut().editor_text = "Before\n".into();
    let blocked = d.library().with_extension("tmp");
    std::fs::create_dir(&blocked).unwrap();
    assert!(held_open(&mut h));
    let a = h.state_mut();
    a.editor_text.clear();
    a.keep_draft_file(&egui::Context::default(), 1e6);
    std::fs::remove_dir(blocked).unwrap();
    a.save_now().unwrap();
    let id = a.editor_song.as_ref().unwrap().0;
    a.lib.song_mut(id).unwrap().text = "Synced\n".into();
    a.save_now().unwrap();
    let count = a.lib.songs.len();
    killed(h);
    let h = start(&d, None, DESKTOP);
    let songs = &h.state().lib.songs;
    assert!(songs.len() == count && songs.iter().any(|s| s.text == "Synced\n") && songs.iter().all(|s| s.text != "Before\n"));
}
