//! Sound, sheet music and drawing, used through the screen. Nothing plays and nothing is recorded.

use super::tests::app;
use super::*;
use crate::sheet::FileKind;
use eframe::egui::Pos2;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

type App = Harness<'static, PalcoApp>;

const PHONE: egui::Vec2 = vec2(360.0, 780.0);
const DESKTOP: egui::Vec2 = vec2(1280.0, 800.0);

fn now(h: &App) -> f64 {
    h.ctx.input(|i| i.time)
}

fn press(h: &mut App, at: Pos2) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(at));
        h.input_mut().events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// Pull from the first point to the last with the button down.
fn drag(h: &mut App, points: &[Pos2]) {
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.push(Event::PointerMoved(points[0]));
    h.input_mut().events.push(button(points[0], true));
    h.run_steps(1);
    for p in points {
        h.input_mut().events.push(Event::PointerMoved(*p));
        h.run_steps(1);
    }
    h.input_mut().events.push(button(points[points.len() - 1], false));
    h.run_steps(2);
}

/// The app with one song open, made of `text`.
fn with_song(text: &str) -> (App, u64) {
    let mut h = app();
    let id = h.state_mut().lib.add_song(text.into());
    h.state_mut().active_set = None;
    let t = now(&h);
    h.state_mut().open_song(id, t);
    h.run_steps(2);
    (h, id)
}

/// A folder that goes away with the test.
pub(super) struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        let d = std::env::temp_dir().join(format!("palco-audio-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A PDF of `n` pages, each with its number.
fn pdf(dir: &Path, name: &str, n: usize) -> PathBuf {
    let songs: Vec<_> = (1..=n).map(|i| crate::pdfout::PrintSong { sheets: Vec::new(), text: format!("Page {i}\n\n[C]Words of page {i}\n"), shift: 0, number: None }).collect();
    let p = dir.join(name);
    std::fs::write(&p, crate::pdfout::songs_pdf("x", &songs, None, Enharmonic::Auto)).unwrap();
    assert_eq!(crate::sheet::page_count(&p), n);
    p
}

fn attach(h: &mut App, id: u64, path: &Path, kind: FileKind) {
    let s = h.state_mut().lib.song_mut(id).unwrap();
    s.files.push(song::Attachment { name: path.file_name().unwrap().to_string_lossy().into(), path: path.to_string_lossy().into(), kind });
    s.sheet = kind != FileKind::Audio;
}

/// Let the pages asked for be drawn.
fn settle(h: &mut App) {
    for _ in 0..200 {
        h.run_steps(2);
        if !h.state().sheet.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(3);
}

// ------------------------------------------------------------ metronome

#[test]
fn a_tempo_change_does_not_make_the_flash_jump() {
    let (mut h, _) = with_song("Song\nTempo: 100\nTime: 4/4\n\nla");
    let t = now(&h);
    h.state_mut().metro.start = t - 60.0;
    h.state_mut().metro.running = true;
    h.run_steps(1);
    let beats = |h: &App| {
        let (b, p) = h.state().metro_phase(now(h)).unwrap();
        b as f64 + p as f64
    };
    for bpm in [101.0, 102.0, 140.0, 60.0] {
        let (t0, before) = (now(&h), beats(&h));
        h.state_mut().metro.bpm = bpm;
        h.run_steps(1);
        let went = (beats(&h) - before).rem_euclid(4.0);
        let want = (now(&h) - t0) * bpm as f64 / 60.0;
        assert!((went - want).abs() < 0.02, "{bpm}: {went} beats instead of {want}");
    }
}

#[test]
fn saving_the_tempo_keeps_the_time_signature() {
    for (time, tempo) in [("2/4", "90"), ("3/4", "90"), ("5/4", "90"), ("6/8", "90"), ("6/4", "90"), ("7/8", "150"), ("9/8", "90"), ("12/8", "72.5"), ("2/2", "60"), ("4/4", "30"), ("4/4", "220")] {
        let (mut h, id) = with_song(&format!("Song\nTempo: {tempo}\nTime: {time}\n\nla"));
        h.state_mut().panel = Some(Panel::Playback);
        h.run_steps(3);
        h.get_by_label(tr("Guardar BPM e compasso na música")).click();
        h.run_steps(2);
        let text = &h.state().lib.song(id).unwrap().text;
        assert!(text.contains(&format!("Time: {time}\n")), "{time}: {text}");
        assert!(text.contains(&format!("Tempo: {tempo}\n")), "{tempo}: {text}");
    }
}

#[test]
fn a_running_metronome_takes_the_next_songs_tempo() {
    let (mut h, _) = with_song("One\nTempo: 100\nTime: 4/4\n\nla");
    let (two, three) = (h.state_mut().lib.add_song("Two\nTempo: 72\nTime: 6/8\n\nla".into()), h.state_mut().lib.add_song("Three\n\nla".into()));
    let t = now(&h);
    h.state_mut().toggle_metronome(t);
    h.run_steps(3);
    let t = now(&h);
    h.state_mut().open_song(two, t);
    assert_eq!((h.state().metro.bpm, h.state().metro.beats_per_bar, h.state().metro.running), (72.0, 6, true));
    assert!(h.state().metro_phase(t).unwrap().1 < 0.01, "from the first beat");
    // a song without a tempo goes on with the one playing
    h.state_mut().open_song(three, t);
    assert_eq!(h.state().metro.bpm, 72.0);
}

#[test]
fn the_metronome_stops_after_its_limit_even_if_the_tempo_changes() {
    let (mut h, _) = with_song("One\nTempo: 100\n\nla");
    h.state_mut().lib.settings.metronome_timeout = 60;
    let t = now(&h);
    h.state_mut().toggle_metronome(t);
    for i in 0..300 {
        if i % 20 == 0 {
            h.state_mut().metro.bpm = 60.0 + i as f32 / 4.0;
        }
        h.run_steps(1);
        if !h.state().metro.running {
            break;
        }
    }
    let ran = now(&h) - t;
    assert!((60.0..61.0).contains(&ran), "ran {ran} s");
}

#[test]
fn tapping_finds_the_tempo() {
    let (mut h, _) = with_song("One\n\nla");
    h.state_mut().panel = Some(Panel::Playback);
    h.run_steps(3);
    for _ in 0..6 {
        h.get_by_label(tr("Marcar o ritmo")).click();
        h.run_steps(2); // half a second: 120 BPM
    }
    assert_eq!(h.state().metro.bpm, 120.0);
}

#[test]
fn every_time_signature_has_its_lamps_inside_the_panel() {
    for beats in [2u32, 3, 5, 7, 9, 12, 16] {
        let mut h = app();
        h.set_size(PHONE);
        h.state_mut().metro.beats_per_bar = beats;
        h.state_mut().panel = Some(Panel::Playback);
        h.run_steps(4);
        let b = h.get_by_label(tr("Marcar o ritmo")).raw_bounds().unwrap();
        let sliders: Vec<_> = h.get_all_by_role(egui::accesskit::Role::Slider).map(|n| n.raw_bounds().unwrap().x1).collect();
        assert!(b.x1 <= 360.0 && sliders.iter().all(|x| *x <= 360.0), "{beats}: {sliders:?}");
    }
}

// ------------------------------------------------------------ sheet music

#[test]
fn two_pages_stay_in_pairs() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    let next = h.state_mut().lib.add_song("Sheet, the next\n\nla".into());
    h.set_size(DESKTOP);
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 4), FileKind::Pdf);
    settle(&mut h);
    assert!(h.state().sheet.two_up);
    // back from the next song: the last pair, not the last page alone
    let t = now(&h);
    h.state_mut().lib.settings.sort_by = SortBy::Title;
    h.state_mut().open_song(next, t);
    h.run_steps(2);
    let t = now(&h);
    h.state_mut().turn_page(-1, t);
    settle(&mut h);
    assert_eq!((h.state().current, h.state().page), (Some(id), 2));
    // turned upright on the second page and back
    h.set_size(PHONE);
    h.state_mut().page = 1;
    settle(&mut h);
    assert_eq!(h.state().page, 1);
    h.set_size(DESKTOP);
    settle(&mut h);
    assert_eq!(h.state().page, 0);
}

#[test]
fn pedals_turn_the_sheet_in_the_scrolling_view_too() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    h.state_mut().lib.settings.page_mode = false;
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 3), FileKind::Pdf);
    settle(&mut h);
    for (key, page) in [(Key::PageDown, 1), (Key::ArrowRight, 2), (Key::PageUp, 1), (Key::ArrowLeft, 0)] {
        h.press_key(key);
        h.run_steps(3);
        assert_eq!((h.state().current, h.state().page), (Some(id), page), "{key:?}");
    }
}

#[test]
fn a_swipe_on_the_sheet_turns_its_page_in_the_scrolling_view_too() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    h.state_mut().lib.settings.page_mode = false;
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 3), FileKind::Pdf);
    settle(&mut h);
    drag(&mut h, &[pos2(380.0, 400.0), pos2(250.0, 400.0), pos2(120.0, 400.0)]);
    assert_eq!((h.state().current, h.state().page), (Some(id), 1));
}

#[test]
fn half_pages_turn_one_half_at_a_time() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    h.state_mut().lib.settings.half_page = true;
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 2), FileKind::Pdf);
    settle(&mut h);
    let mut seen = Vec::new();
    for dir in [1, -1, 1, 1, -1] {
        let t = now(&h);
        h.state_mut().turn_page(dir, t);
        settle(&mut h);
        seen.push((h.state().page, h.state().sheet.half));
    }
    assert_eq!(seen, [(0, true), (0, false), (0, true), (1, false), (0, false)]);
    assert_eq!(h.state().current, Some(id));
}

#[test]
fn a_repeat_link_jumps_when_touched() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 3), FileKind::Pdf);
    settle(&mut h);
    h.state_mut().sheet.link_mode = true;
    h.run_steps(1);
    let mid = h.ctx.screen_rect().center();
    press(&mut h, mid);
    let t = now(&h);
    h.state_mut().turn_page(1, t);
    h.state_mut().turn_page(1, t);
    settle(&mut h);
    press(&mut h, mid + vec2(20.0, 60.0));
    assert_eq!(h.state().lib.song(id).unwrap().links.len(), 1);
    assert_eq!(h.state().page, 2);
    press(&mut h, mid + vec2(20.0, 60.0));
    assert_eq!(h.state().page, 0, "to the first place");
    settle(&mut h);
    press(&mut h, mid);
    assert_eq!(h.state().page, 2, "and to the other");
    assert!(!h.state().full_screen);
}

#[test]
fn a_link_can_start_on_the_ring_of_another() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 3), FileKind::Pdf);
    settle(&mut h);
    let mid = h.ctx.screen_rect().center();
    let link = |h: &mut App, to: i32| {
        h.state_mut().sheet.link_mode = true;
        h.run_steps(1);
        press(h, mid);
        let t = now(h);
        (0..to).for_each(|_| h.state_mut().turn_page(1, t));
        settle(h);
        press(h, mid + vec2(20.0, 60.0));
        h.state_mut().page = 0;
        settle(h);
    };
    link(&mut h, 1);
    link(&mut h, 2);
    let links = &h.state().lib.song(id).unwrap().links;
    assert_eq!(links.iter().map(|l| (l.a_page, l.b_page)).collect::<Vec<_>>(), [(0, 1), (0, 2)]);
}

#[test]
fn a_file_taken_away_keeps_the_marks_of_the_others() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 2), FileKind::Pdf);
    attach(&mut h, id, &pdf(&d.0, "b.pdf", 3), FileKind::Pdf);
    let s = h.state_mut().lib.song_mut(id).unwrap();
    s.bookmarks = vec![song::Bookmark { name: "a2".into(), page: 1 }, song::Bookmark { name: "b2".into(), page: 3 }];
    s.links = vec![song::LinkPoint { a_page: 0, a: [0.5; 2], b_page: 4, b: [0.5; 2] }, song::LinkPoint { a_page: 2, a: [0.5; 2], b_page: 4, b: [0.5; 2] }];
    h.state_mut().panel = Some(Panel::Attachments);
    h.run_steps(3);
    let first = h.get_all_by_label(tr("Tirar")).next().unwrap().raw_bounds().unwrap();
    let at = pos2((first.x0 + first.x1) as f32 / 2.0, (first.y0 + first.y1) as f32 / 2.0);
    press(&mut h, at);
    assert_eq!(h.state().lib.song(id).unwrap().files.len(), 2, "the file goes from the disk too: it asks first");
    press(&mut h, at);
    let s = h.state().lib.song(id).unwrap();
    assert_eq!(s.files.len(), 1);
    assert_eq!(s.bookmarks.iter().map(|b| (b.name.as_str(), b.page)).collect::<Vec<_>>(), [("b2", 1)]);
    assert_eq!(s.links.iter().map(|l| (l.a_page, l.b_page)).collect::<Vec<_>>(), [(0, 2)]);
}

#[test]
fn damaged_and_missing_sheets_say_so_and_the_rest_goes_on() {
    let d = Folder::new();
    for (name, bytes) in [("cut.pdf", &b"%PDF-1.7\n1 0 obj"[..]), ("junk.pdf", b"not a pdf"), ("junk.png", b"\x89PNG\r\n\x1a\njunk"), ("empty.jpg", b"")] {
        let (mut h, id) = with_song("Sheet\n");
        let p = d.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        attach(&mut h, id, &p, FileKind::Pdf);
        attach(&mut h, id, &pdf(&d.0, "good.pdf", 1), FileKind::Pdf);
        settle(&mut h);
        assert_eq!(h.state().page_count, 2, "{name}: the damaged file has a page that says so");
        let t = now(&h);
        h.state_mut().turn_page(1, t);
        settle(&mut h);
        assert!(h.state().sheet.shown() >= 1, "{name}: the good one is drawn");
    }
}

#[test]
fn a_long_book_does_not_keep_every_page_in_memory() {
    let d = Folder::new();
    let (mut h, id) = with_song("Sheet\n");
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 30), FileKind::Pdf);
    settle(&mut h);
    for _ in 0..29 {
        let t = now(&h);
        h.state_mut().turn_page(1, t);
        settle(&mut h);
    }
    assert_eq!(h.state().page, 29);
    assert!(h.state().sheet.shown() <= 10, "{} pages kept", h.state().sheet.shown());
}

// ------------------------------------------------------------ backing track, pad and drums

fn wav(dir: &Path, name: &str, secs: f32) -> PathBuf {
    let n = (44_100.0 * secs) as u32;
    let mut b = crate::audio::wav_header(44_100, n).to_vec();
    b.extend((0..n).flat_map(|i| (((i as f32 * 0.0627).sin() * 9000.0) as i16).to_le_bytes()));
    let p = dir.join(name);
    std::fs::write(&p, b).unwrap();
    p
}

#[test]
fn any_of_the_songs_recordings_can_be_played() {
    let d = Folder::new();
    let (mut h, id) = with_song("Song\n\nla");
    attach(&mut h, id, &wav(&d.0, "track.wav", 1.0), FileKind::Audio);
    let take = wav(&d.0, "rehearsal.wav", 2.0);
    attach(&mut h, id, &take, FileKind::Audio);
    h.state_mut().player = Some(crate::player::Player::silent(48_000).0);
    h.state_mut().panel = Some(Panel::Attachments);
    h.run_steps(3);
    h.get_by_label(tr("Usar")).click();
    h.run_steps(2);
    assert_eq!(h.state().player.as_ref().unwrap().loaded.as_deref(), Some(take.as_path()));
    assert_eq!(h.state().lib.song(id).unwrap().files.len(), 2);
}

#[test]
fn the_pad_and_the_drums_follow_changes_to_the_song() {
    let (mut h, id) = with_song("Song\nKey: G\nTempo: 90\n\n[G]la");
    h.state_mut().player = Some(crate::player::Player::silent(48_000).0);
    h.state_mut().update_pad(true);
    h.state_mut().update_drums(true);
    h.state_mut().set_current_transpose(2);
    let s = h.state_mut().lib.song_mut(id).unwrap();
    s.text = s.text.replace("90", "120");
    h.run_steps(2);
    let p = h.state().player.as_ref().unwrap();
    assert!((p.pad_hz() - 220.0).abs() < 0.1, "{}", p.pad_hz());
    assert_eq!(p.drums_bpm(), 120.0);
}

#[test]
fn the_drums_keep_the_metronomes_bar() {
    // seconds of a bar with the drums, against the metronome's
    for (time, tempo) in [("4/4", 100.0f32), ("3/4", 100.0), ("2/4", 100.0), ("6/8", 180.0), ("6/8", 60.0), ("9/8", 180.0), ("12/8", 200.0), ("5/4", 120.0), ("7/8", 200.0)] {
        let (h, _) = with_song(&format!("Song\nTempo: {tempo}\nTime: {time}\n\nla"));
        let (bpm, style) = h.state().drum_setup();
        let st = &crate::drums::STYLES[style];
        let groove = 60.0 / bpm * st.beats as f32;
        let bar = 60.0 / tempo * h.state().metro.beats_per_bar as f32;
        let bars = groove / bar;
        // one groove a bar, or whole bars of a simple time
        assert!([0.5, 1.0, 2.0].iter().any(|b| (bars - b).abs() < 0.001), "{time} at {tempo}: {} lasts {bars} bars", st.name);
    }
}

fn said(h: &App) -> String {
    h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
}

#[test]
fn a_sound_output_that_goes_away_says_so_and_can_be_opened_again() {
    let (mut h, _) = with_song("Song\nKey: G\n\n[G]la");
    let p = crate::player::Player::silent(48_000).0;
    p.lose();
    h.state_mut().player = Some(p);
    h.run_steps(1);
    assert!(h.state().player.is_none() && said(&h).contains(tr("a saída de som desligou-se")), "{}", said(&h));
    h.state_mut().toast = None;
    h.state_mut().metro.running = true;
    h.state_mut().sound = Some(crate::audio::MetronomeOut::silent(0, 0.0, true));
    h.run_steps(1);
    assert!(h.state().sound.is_none() && said(&h).contains(tr("a saída de som desligou-se")), "{}", said(&h));
    assert!(h.state().metro.running, "the lamps go on");
}

#[test]
fn the_flash_goes_to_where_the_click_is_heard() {
    let (mut h, _) = with_song("Song\nTempo: 60\n\nla");
    let t = now(&h);
    h.state_mut().toggle_metronome(t);
    let epoch = h.state().metro.epoch;
    h.state_mut().sound = Some(crate::audio::MetronomeOut::silent(epoch, 2.5, false));
    h.run_steps(1);
    let (beat, phase) = h.state().metro_phase(now(&h)).unwrap();
    assert!(beat == 2 && (phase - 0.5).abs() < 0.05, "{beat} {phase}");
}

#[test]
fn volumes_are_kept() {
    let (mut h, _) = with_song("Song\n\nla");
    h.state_mut().panel = Some(Panel::Playback);
    h.run_steps(3);
    h.get_by_label(tr("Som")).click();
    h.run_steps(2);
    assert!(!h.state().lib.settings.levels.click);
    h.state_mut().lib.settings.levels.pad = 0.2;
    let json = serde_json::to_string(&h.state().lib).unwrap();
    let back: Library = serde_json::from_str(&json).unwrap();
    assert_eq!(back.settings.levels, h.state().lib.settings.levels);
    // a library from before has the usual ones
    let old: library::Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.levels, Default::default());
}

// ------------------------------------------------------------ microphone

/// A recording of `sound` under way for the open song.
fn recording(h: &mut App, d: &Folder, sound: Vec<i16>, lost: bool) {
    let a = h.state_mut();
    a.files_dir = Some(d.0.join("files"));
    a.recorder = Some(crate::audio::Recorder::fed(&d.0.join("Ensaio.wav"), 48_000, sound, lost));
    a.rec_song = a.current_song().map(|s| s.uid);
}

#[test]
fn a_recording_ends_in_the_songs_files_however_it_stops() {
    let d = Folder::new();
    // stopped by hand, by the microphone going away, by closing the app
    for how in 0..3 {
        let (mut h, id) = with_song("Song\n\nla");
        recording(&mut h, &d, vec![900; 96_000], how == 1);
        let t = now(&h);
        match how {
            0 => h.state_mut().rec_stop(t),
            1 => h.run_steps(1),
            _ => h.state_mut().save_before_leaving(),
        }
        assert!(h.state().recorder.is_none());
        assert_eq!(said(&h).contains(tr("sem microfone")), how == 1, "{}", said(&h));
        let f = &h.state().lib.song(id).unwrap().files;
        assert_eq!(f.len(), 1, "{how}");
        let (_, total) = crate::player::open_source(Path::new(&f[0].path), 48_000).unwrap();
        assert!((total - 2.0).abs() < 0.01, "{how}: {total}");
    }
}

/// The song was deleted, or a sync gave its number to another one.
#[test]
fn a_recording_never_goes_to_another_song_and_is_never_lost() {
    let d = Folder::new();
    let (mut h, id) = with_song("Song\n\nla");
    recording(&mut h, &d, vec![900; 48_000], false);
    let a = h.state_mut();
    a.lib.delete_song(id);
    let other = a.lib.add_song("Other\n".into());
    a.lib.song_mut(other).unwrap().id = id;
    let there = d.0.join("Ensaio.wav");
    let gone = a.lib.trash.remove(0);
    a.rec_stop(1.0);
    assert!(a.lib.song(id).unwrap().files.is_empty());
    assert!(a.lib.attach(777, &there, &d.0.join("files")).is_err(), "no such song");
    assert!(there.is_file() && said(&h).contains(&*there.to_string_lossy()), "{}", said(&h));
    // deleted while recording: it goes with the song to the Trash
    recording(&mut h, &d, vec![900; 48_000], false);
    let a = h.state_mut();
    a.rec_song = Some(gone.song.uid.clone());
    a.lib.trash.push(gone);
    a.rec_stop(1.5);
    assert!(std::path::Path::new(&a.lib.trash[0].song.files[0].path).is_file() && !there.exists());
    // the same song under another number
    recording(&mut h, &d, vec![900; 48_000], false);
    let a = h.state_mut();
    let song = a.lib.add_song("Song\n".into());
    a.rec_song = a.lib.song(song).map(|s| s.uid.clone());
    a.lib.song_mut(song).unwrap().id = 99_999;
    a.rec_stop(2.0);
    assert_eq!(a.lib.song(99_999).unwrap().files.len(), 1);
}

#[test]
fn a_recording_with_nothing_in_it_leaves_no_file() {
    let d = Folder::new();
    let (mut h, id) = with_song("Song\n\nla");
    recording(&mut h, &d, vec![], false);
    h.state_mut().rec_stop(1.0);
    assert!(h.state().lib.song(id).unwrap().files.is_empty() && !d.0.join("Ensaio.wav").exists());
}

#[test]
fn a_microphone_that_gives_nothing_is_said() {
    let d = Folder::new();
    let (mut h, _) = with_song("Song\n\nla");
    recording(&mut h, &d, vec![0; 144_000], false);
    h.run_steps(1);
    assert_eq!(said(&h), tr(media::DEAF));
    let t = now(&h);
    h.state_mut().rec_stop(t);
    h.state_mut().panel = Some(Panel::Tuner);
    h.state_mut().tuner = Some(crate::audio::TunerIn::broken(false));
    h.run_steps(2);
    h.get_by_label(tr(media::DEAF));
    h.state_mut().tuner = Some(crate::audio::TunerIn::broken(true));
    h.run_steps(2);
    h.get_by_label(tr("Tentar outra vez"));
}

// ------------------------------------------------------------ drawing

#[test]
fn drawing_starts_on_the_page_being_read() {
    let verse = (0..8).map(|i| format!("[C]line {i} of words\n")).collect::<String>();
    let text = format!("Song\n\n{}", (1..6).map(|i| format!("Verse {i}:\n{verse}\n")).collect::<String>());
    let (mut h, id) = with_song(&text);
    h.state_mut().lib.settings.page_mode = true;
    h.run_steps(3);
    let t = now(&h);
    h.state_mut().turn_page(1, t);
    h.run_steps(5);
    let y = h.state().page_starts[1];
    h.state_mut().panel = Some(Panel::Annotations);
    h.run_steps(2);
    h.get_by_label(tr("Desenhar sobre a página")).click();
    h.run_steps(5);
    assert!((h.state().scroll_offset - y).abs() < 80.0, "at {} instead of {y}", h.state().scroll_offset);
    drag(&mut h, &[pos2(100.0, 400.0), pos2(150.0, 420.0), pos2(200.0, 400.0)]);
    let s = &h.state().lib.song(id).unwrap().drawings;
    assert_eq!(s.len(), 1);
    assert!(s[0].points[0][1] > y);
    h.get_by_label(tr("Concluído")).click();
    h.run_steps(3);
    assert_eq!(h.state().page, 1, "and goes back to it");
}

#[test]
fn drawing_with_the_sheet_on_screen_says_where_it_goes() {
    let d = Folder::new();
    let (mut h, id) = with_song("Song\n\nla");
    attach(&mut h, id, &pdf(&d.0, "a.pdf", 1), FileKind::Pdf);
    settle(&mut h);
    h.state_mut().panel = Some(Panel::Annotations);
    h.run_steps(2);
    h.get_by_label(tr("Desenhar sobre a página")).click();
    h.run_steps(2);
    assert!(h.state().drawing);
    assert_eq!(said(&h), tr("O desenho fica na cifra, não na partitura"));
}

#[test]
fn pen_undo_clear_and_dot() {
    let (mut h, id) = with_song("Song\n\nla");
    h.state_mut().drawing = true;
    h.run_steps(3);
    let n = |h: &App| h.state().lib.song(id).unwrap().drawings.len();
    drag(&mut h, &[pos2(60.0, 300.0), pos2(150.0, 320.0), pos2(250.0, 300.0)]);
    press(&mut h, pos2(100.0, 700.0));
    assert_eq!(n(&h), 2, "a stroke, and a dot below the last line");
    h.get_by_label(tr("Desfazer")).click();
    h.run_steps(2);
    assert_eq!(n(&h), 1);
    // it goes with the song's text size, reload and back
    let json = serde_json::to_string(&h.state().lib).unwrap();
    let back: Library = serde_json::from_str(&json).unwrap();
    assert_eq!(back.song(id).unwrap().drawings.len(), 1);
    h.get_by_label(tr("Apagar tudo")).click();
    h.run_steps(2);
    assert_eq!(n(&h), 0);
}

#[test]
fn nothing_covers_the_backing_track_or_the_words_on_a_phone() {
    let d = Folder::new();
    let (mut h, id) = with_song("Song\n\n[C]la");
    h.set_size(PHONE);
    attach(&mut h, id, &wav(&d.0, "track.wav", 1.0), FileKind::Audio);
    h.run_steps(5);
    let area = |h: &App, name: &str| h.ctx.memory(|m| m.area_rect(Id::new(name))).unwrap();
    assert!(!area(&h, "track_bar").intersects(area(&h, "fab")));
    let seek = h.ctx.read_response(Id::new("tb_play")).unwrap().rect;
    assert!(seek.bottom() < area(&h, "fab").top());
    // the pens stay clear of the page
    let t = now(&h);
    h.state_mut().start_drawing(t);
    h.run_steps(5);
    let bar = area(&h, "draw_bar");
    drag(&mut h, &[pos2(60.0, bar.bottom() + 12.0), pos2(200.0, bar.bottom() + 12.0)]);
    let first = h.state().lib.song(id).unwrap().drawings[0].points[0][1];
    assert!((0.0..20.0).contains(&first), "the pen reaches the top of the page: {first}");
}

/// A set of long scores takes a while: the screen goes on, says so, and then what is missing.
#[test]
fn a_set_is_printed_beside_the_screen_and_says_what_is_missing() {
    let dir = Folder::new();
    let (mut h, id) = with_song("Score\n");
    let score = pdf(&dir.0, "score.pdf", 12);
    attach(&mut h, id, &score, FileKind::Pdf);
    attach(&mut h, id, &dir.0.join("gone.pdf"), FileKind::Pdf);
    let a = h.state_mut();
    a.files_dir = Some(dir.0.join("files"));
    a.export_dir = Some(dir.0.join("out"));
    let si = a.lib.push_set("Sunday", false, vec![id]);
    a.active_set = Some(si);
    a.panel = Some(Panel::Share);
    h.set_size(vec2(430.0, 2200.0));
    h.run_steps(3);
    let t = now(&h);
    h.state_mut().print(Some(si), printing::Use::Print, t);
    assert_eq!(h.state().toast.as_ref().unwrap().0, tr("A preparar…"));
    assert!(!dir.0.join("out/Sunday.pdf").exists(), "the screen did not wait for it");
    // the song is changed meanwhile, and asked for again
    h.state_mut().lib.sets[si].songs.clear();
    h.state_mut().print(Some(si), printing::Use::Save, t);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while h.state().printing.is_some() {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.run_steps(1);
    }
    assert_eq!(crate::sheet::page_count(&dir.0.join("out/Sunday.pdf")), 13);
    let said = h.state().notice.clone().unwrap();
    assert!(said.contains(&crate::tf!("Ficheiros de partitura em falta ou ilegíveis: {}", 1)), "{said}");
    // nothing missing, nothing said
    h.state_mut().notice = None;
    h.state_mut().lib.sets[si].songs = vec![id];
    h.state_mut().lib.song_mut(id).unwrap().files.pop();
    h.run_steps(2);
    let t = now(&h);
    h.state_mut().print(Some(si), printing::Use::Save, t);
    while h.state().printing.is_some() {
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.run_steps(1);
    }
    assert!(h.state().notice.is_none());
}

#[test]
fn the_backing_track_loop_keeps_its_points_per_track_and_wraps() {
    let mut l = trackloop::TrackLoop::default();
    l.mark_a("a.mp3", 12.0);
    assert!(!l.mark_b("a.mp3", 12.1), "too close to A");
    assert!(l.mark_b("a.mp3", 25.0));
    assert_eq!(l.region("a.mp3"), Some((12.0, 25.0)));
    assert_eq!(l.a("a.mp3"), Some(12.0));
    assert_eq!(l.wrap_to("a.mp3", 24.9, 1.0), None);
    assert_eq!(l.wrap_to("a.mp3", 25.0, 1.0), Some(12.0));
    assert_eq!(l.wrap_to("a.mp3", 25.0, 1.1), None, "one seek while it is on its way");
    assert_eq!(l.wrap_to("a.mp3", 30.0, 2.0), Some(12.0));
    assert_eq!(l.region("b.mp3"), None);
    l.mark_a("b.mp3", 3.0);
    assert_eq!(l.region("a.mp3"), None);
    assert_eq!(l.a("a.mp3"), None);
    l.clear_points();
    assert_eq!(l.a("b.mp3"), None);
}

#[test]
fn count_in_starts_the_track_and_autoscroll_after_one_bar() {
    let d = Folder::new();
    let (mut h, id) = with_song("Song\nTempo: 120\nTime: 4/4\nDuration: 1:00\n\nla");
    attach(&mut h, id, &wav(&d.0, "track.wav", 1.0), FileKind::Audio);
    h.state_mut().player = Some(crate::player::Player::silent(48_000).0);
    h.state_mut().lib.settings.count_in = true;
    let t0 = now(&h);
    h.state_mut().start_track(t0, true);
    assert!(h.state().count_in.is_some(), "waiting for the count-in bar");
    assert!(!h.state().player.as_ref().unwrap().playing(), "the track waits for the bar");
    let until = h.state().count_in.unwrap().until;
    assert!((until - t0 - 2.0).abs() < 0.05, "4 beats at 120 BPM: {until}");
    let ctx = h.ctx.clone();
    h.state_mut().metronome_tick(&ctx, until + 0.01);
    let a = h.state();
    assert!(a.count_in.is_none());
    assert!(a.player.as_ref().unwrap().playing(), "the track starts after the bar");
    assert!(!a.metro.running, "a metronome that was off goes off again");
    // autoscroll waits for the same bar, and a second press cancels it
    h.state_mut().player.as_ref().unwrap().set_playing(false);
    let t = now(&h);
    h.state_mut().toggle_autoscroll(t);
    assert!(h.state().count_in.is_some() && !h.state().auto.running);
    h.state_mut().toggle_autoscroll(t + 0.1);
    assert!(h.state().count_in.is_none() && !h.state().auto.running);
    h.state_mut().toggle_autoscroll(t + 0.2);
    let until = h.state().count_in.unwrap().until;
    h.state_mut().metronome_tick(&ctx, until + 0.01);
    let a = h.state();
    assert!(a.count_in.is_none() && a.auto.running, "autoscroll starts after the bar");
}
