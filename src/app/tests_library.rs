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
    let launch = Launch { data_dir: Some(d.0.join("dados")), export_dir: Some(d.export()), login_file: None, screenshot: None, open: open.map(Into::into), files: Vec::new() };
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
    let ask = |h: &mut App| {
        let id = h.input().viewport_id;
        h.input_mut().viewports.entry(id).or_default().events.push(egui::ViewportEvent::Close);
        h.run_steps(1);
        let held = h.output().viewport_output[&id].commands.contains(&ViewportCommand::CancelClose);
        h.input_mut().viewports.entry(id).or_default().events.clear();
        h.run_steps(2);
        held
    };
    assert!(ask(&mut h), "the window stays");
    assert!(h.state().notice.as_ref().is_some_and(|n| n.contains("biblioteca") || n.contains("library")), "{:?}", h.state().notice);
    assert!(!ask(&mut h), "closing again closes");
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
            let launch = Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: Some(open.into()), files: Vec::new() };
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




// ---------------------------------------------------------------- lists and search






// ---------------------------------------------------------------- sets and folders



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



// ---------------------------------------------------------------- the reports



// ---------------------------------------------------------------- everything reaches the disk


#[test]
fn a_file_given_to_a_second_palco_opens_in_the_first() {
    let d = Folder::new();
    let file = d.0.join("Canção nova.cho");
    std::fs::write(&file, "{title: Canção nova}\n\n[C]la\n").unwrap();
    let data = d.0.join("dados");
    let first = crate::single::claim(&data, &[]).unwrap();
    let mut h = start(&d, None, PHONE);
    let (dir, files) = (data.clone(), vec![file]);
    let second = std::thread::spawn(move || crate::single::claim(&dir, &files).is_none());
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




