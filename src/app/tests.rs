//! The app itself, drawn nowhere.

use super::*;
use egui_kittest::Harness;

/// The app with the example songs. Nothing is read or saved.
pub(super) fn app() -> Harness<'static, PalcoApp> {
    let launch = Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: None };
    let mut h = Harness::builder().with_size(vec2(430.0, 900.0)).build_eframe(|cc| PalcoApp::new(cc, launch));
    h.run_steps(3);
    h
}

/// Where the rows of a song stand: rows, then the top and bottom of each section.
fn places(h: &mut Harness<'static, PalcoApp>, text: &str, width: f32) -> Vec<i32> {
    let ctx = h.ctx.clone();
    let app = h.state_mut();
    app.lib.settings.low_light = false;
    app.lib.songs[0].text = text.into();
    let song = app.lib.songs[0].clone();
    let mut out = Vec::new();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let l = app.layout_song(ui, &song, &song::parse(&song.text), width, 1.0);
            let words = l.ops.iter().filter_map(|o| match o {
                Op::Text { pos, text, .. } if text.starts_with("fim") => Some(pos.x),
                _ => None,
            });
            out = l.rows.iter().copied().chain(l.sections.iter().flat_map(|s| [s.1, s.2])).chain(words).map(|y| y.round() as i32).collect();
        });
    });
    out
}

const LONG: &str = "Uma canção com um título mesmo muito comprido para caber\nUm artista, outro artista e ainda mais outro artista convidado\nKey: F#m\nTempo: 120\nTime: 4/4\n\nVerso 1:\n[F#m7(b5)]A [G#m7(b5)]b [Bbmaj7/D]c [Ebsus4]d [F#m7(b5)]e [G#m7]fim\nQuando a [Bm7(b5)]noite [E7(#9)]cai de[Amaj7]vagar sobre a ci[F#m7(b5)]dade inteira fim\n\nRefrão:\n[D]Canta\n";

const GOLDEN: [(f32, &[i32]); 3] = [
    (394.0, &[427, 485, 543, 600, 706, 398, 669, 677, 764, 103, 267]),
    (584.0, &[254, 312, 370, 446, 225, 408, 416, 503, 496, 67]),
    (900.0, &[188, 246, 352, 159, 315, 323, 410, 496, 628]),
];

/// Old drawings are kept in page coordinates, so words may not move. Measured in 0.3.0.
#[test]
fn words_stand_where_they_always_did() {
    let mut h = app();
    // The reference layout was measured with the English key/tempo labels.
    crate::i18n::set_language(crate::i18n::ENGLISH);
    for (width, before) in GOLDEN {
        assert_eq!(places(&mut h, LONG, width), before, "{width} points wide");
    }
}

#[test]
fn rehearsal_repeats_one_part_and_returns_to_reading() {
    let mut h = app();
    let a = h.state_mut();
    a.desk.mode = desk::Mode::Practice;
    a.desk.repeat = true;
    a.page_count = 3;
    a.page = 1;
    a.turn_page(1, 0.0);
    assert_eq!(a.page, 1);
    a.desk.repeat = false;
    a.turn_page(1, 0.0);
    assert_eq!(a.page, 2);
    assert!(!a.lib.settings.stage_mode);
}

#[test]
fn preflight_flags_an_unavailable_attachment_without_editing_the_set() {
    let mut h = app();
    let a = h.state_mut();
    let id = a.lib.sets[0].songs[0];
    let path = std::env::temp_dir().join(crate::sync::new_uid());
    let file = serde_json::from_value(serde_json::json!({"path":path,"name":"part.pdf","kind":"Pdf"})).unwrap();
    a.lib.song_mut(id).unwrap().files.push(file);
    let order = a.lib.sets[0].songs.clone();
    a.inspect_set(0);
    assert!(a.desk.inspection.as_ref().unwrap().1[0].1.contains("part.pdf"));
    assert_eq!(a.lib.sets[0].songs, order);
}

#[test]
fn returning_home_clears_edit_and_playback_state() {
    let mut h = app();
    let a = h.state_mut();
    a.metro.running = true;
    a.sheet.link_mode = true;
    a.sheet.link_first = Some((0, [0.2, 0.3]));
    a.go_home();
    assert!(!a.metro.running);
    assert!(!a.sheet.link_mode && a.sheet.link_first.is_none());
}

#[test]
fn starting_a_loop_restarts_the_bar() {
    let mut h = app();
    let a = h.state_mut();
    a.desk.mode = desk::Mode::Practice;
    a.desk.repeat = true;
    a.metro.running = true;
    a.metro.start = -2.;
    h.run_steps(2);
    assert_eq!(h.state().metro.start, h.state().desk.looping.unwrap().0);
}

#[test]
fn backing_track_stays_above_exit_controls() {
    let mut h = app();
    let a = h.state_mut();
    let file = serde_json::from_value(serde_json::json!({"path":"track.mp3","name":"track.mp3","kind":"Audio"})).unwrap();
    a.lib.song_mut(a.current.unwrap()).unwrap().files.push(file);
    for mode in [desk::Mode::Practice, desk::Mode::Live] {
        h.state_mut().desk.mode = mode;
        h.state_mut().desk.exit = true;
        h.run_steps(4);
        let track = h.ctx.memory(|m| m.area_rect(Id::new("track_bar"))).unwrap();
        assert!(track.bottom() < h.ctx.screen_rect().bottom() - 65.);
    }
}
