//! Draws the main screens off-screen (no window) to catch crashes and blank screens.
//! `PALCO_SHOTS=<dir>` also saves each one as a PNG to look at or compare.

mod support;
use eframe::egui::vec2;
use egui_kittest::Harness;
use palco::{app::PalcoApp, library::Library, Launch};
use std::path::{Path, PathBuf};

/// No screen here may use the microphone, MIDI or the network.
const SCREENS: [&str; 80] = [
    "share", "playback", "loop", "pedals", "organizer", "messages", "tuner", "tunerguitar", "diagrams", "cavaquinho", "tones", "flow",
    "restore", "web", "drawing", "files", "usage", "projector", "band", "midi", "lyricsonly", "chordsonly", "sectioncolors",
    "solfege", "fitpage", "practice", "welcome", "folderpick", "bandset", "sheet", "sheethalf", "styletext",
    "import", "lyricsadd", "webrefused", "tab", "tabpages",
    "importsets", "editorinline",
    "keypick","tempopick","manual","manualchapter","manualsearch","editordrag","setpick","about","home","check","live","jump","rehearse","sync","language",
    "", "songs", "sets", "folder", "groups", "artist", "settings", "style", "chords", "profiles", "cloud", "trash", "history", "replace", "stage",
    "stage2", "paper", "paperstage", "noset", "stagenoset", "classic", "scroll", "editor", "page2", "viewmenu", "zoommenu",
];

fn save_shot(img: &image::RgbaImage, name: &str) {
    if let Some(d) = std::env::var_os("PALCO_SHOTS").map(PathBuf::from) {
        std::fs::create_dir_all(&d).unwrap();
        img.save(d.join(format!("{name}.png"))).unwrap();
    }
}

/// Half of the screens each, so they are drawn side by side.
fn every_screen_draws(name: &str, size: [f32; 2], half: usize) {
    draw(name, size, &SCREENS.into_iter().skip(half).step_by(2).collect::<Vec<_>>());
}

static SHEETS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn draw(name: &str, size: [f32; 2], screens: &[&str]) {
    for open in screens.iter().copied() {
        // the tests share one temporary folder, and these screens make the same PDF in it
        let _one = open.starts_with("sheet").then(|| SHEETS.lock().unwrap_or_else(|e| e.into_inner()));
        let launch = Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: Some(open.to_string()), files: Vec::new(), unlocked: None };
        let b = Harness::builder().with_size(vec2(size[0], size[1]));
        let mut h = renderer(b).build_eframe(|cc| PalcoApp::new(cc, launch));
        h.run_steps(10);
        let mut img = h.render().expect("drawn off-screen");
        // sheet music is prepared beside the screen: the page has to come, with its red chords
        // (red, and not the orange of the app's own buttons)
        if open.starts_with("sheet") {
            let drawn = |img: &image::RgbaImage| img.pixels().filter(|p| p.0[0] > 170 && p.0[1] < 140 && p.0[1].abs_diff(p.0[2]) < 40).count() > 10;
            for _ in 0..100 {
                if drawn(&img) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
                h.run_steps(1);
                img = h.render().expect("drawn off-screen");
            }
            assert!(drawn(&img), "{open} on a {name}: the page never came");
        }
        let first = *img.get_pixel(0, 0);
        assert!(img.pixels().any(|p| *p != first), "{open} on a {name} is blank");
        save_shot(&img, &format!("{name}-{}", if open.is_empty() { "song" } else { open }));
    }
}

#[cfg(feature = "studio")]
#[test]
fn the_studio_draws_its_parts_and_chords() {
    draw("tablet", [1280.0, 800.0], &["studio", "studioparts", "studiochords"]);
}

/// The narrowest phones (`no_panel_is_wider_than_a_narrow_phone` measures them in each language).
#[test]
fn screens_on_a_narrow_phone_1() {
    every_screen_draws("narrow", [360.0, 640.0], 0);
}

#[test]
fn screens_on_a_narrow_phone_2() {
    every_screen_draws("narrow", [360.0, 640.0], 1);
}

#[test]
fn screens_on_a_tablet_1() {
    every_screen_draws("tablet", [1280.0, 800.0], 0);
}

#[test]
fn screens_on_a_tablet_2() {
    every_screen_draws("tablet", [1280.0, 800.0], 1);
}

#[test]
fn screens_on_a_phone_1() {
    every_screen_draws("phone", [390.0, 844.0], 0);
}

#[test]
fn screens_on_a_phone_2() {
    every_screen_draws("phone", [390.0, 844.0], 1);
}

/// Start the app for real on `dir` (its data and its exports), never on the person's folders.
fn start(dir: &Path, shot: &str) {
    let launch = Launch { data_dir: Some(dir.join("dados")), export_dir: Some(dir.join("copias")), login_file: None, screenshot: None, open: None, files: Vec::new(), unlocked: None };
    let mut h = renderer(Harness::builder().with_size(vec2(430.0, 900.0))).build_eframe(|cc| PalcoApp::new(cc, launch));
    h.run_steps(10);
    save_shot(&h.render().expect("drawn off-screen"), shot);
}

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("palco-smoke-{name}-{}", palco::sync::new_uid()));
    std::fs::create_dir_all(d.join("dados")).unwrap();
    d
}

#[test]
fn a_damaged_library_is_recovered_and_no_backup_is_lost() {
    let d = folder("damaged");
    let (file, backup) = (d.join("dados/library.json"), d.join("copias/palco-copia-de-seguranca.json"));
    let mut mine = Library::default();
    mine.add_song("A minha música\n".into());
    palco::storage::save_backup(&mine, &backup).unwrap();
    std::fs::write(&file, "{\"songs\": [").unwrap();
    start(&d, "phone-recovered");
    assert_eq!(Library::load(&file).unwrap().songs[0].text, "A minha música\n");
    let kept = std::fs::read_dir(d.join("dados")).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("library-danificada-")).count();
    assert_eq!(kept, 1);
    let copies: Vec<Library> = std::fs::read_dir(d.join("copias")).unwrap().filter_map(|e| Library::load(&e.unwrap().path())).collect();
    assert!(!copies.is_empty() && copies.iter().all(|l| l.songs[0].text == "A minha música\n"));
}

#[test]
fn an_unreadable_library_is_never_written_over() {
    let d = folder("unreadable");
    std::fs::create_dir(d.join("dados/library.json")).unwrap();
    start(&d, "phone-unreadable");
    assert!(d.join("dados/library.json").is_dir());
    assert!(!d.join("copias").exists(), "no backup of the examples");
}

fn renderer(b: egui_kittest::HarnessBuilder<PalcoApp>) -> egui_kittest::HarnessBuilder<PalcoApp> {
    if std::env::var_os("PALCO_CPU").is_some() { b.renderer(support::Cpu::default()) } else { b.wgpu() }
}
