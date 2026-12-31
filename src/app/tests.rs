//! The app itself, drawn nowhere.

use super::*;
use egui_kittest::Harness;

/// The app with the example songs. Nothing is read or saved.
pub(super) fn app() -> Harness<'static, PalcoApp> {
    let launch = Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: None, files: Vec::new(), unlocked: None };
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
    assert_eq!(h.state().metro.start, h.state().desk.looping.unwrap().start);
}

#[test]
fn backing_track_stays_above_exit_controls() {
    let mut h = app();
    let a = h.state_mut();
    let track = std::env::temp_dir().join(format!("palco-track-{}.mp3", crate::sync::new_uid()));
    std::fs::write(&track, "not really").unwrap();
    let file = serde_json::from_value(serde_json::json!({"path":track,"name":"track.mp3","kind":"Audio"})).unwrap();
    a.lib.song_mut(a.current.unwrap()).unwrap().files.push(file);
    for mode in [desk::Mode::Practice, desk::Mode::Live] {
        h.state_mut().desk.mode = mode;
        h.state_mut().desk.exit = true;
        h.run_steps(4);
        let track = h.ctx.memory(|m| m.area_rect(Id::new("track_bar"))).unwrap();
        assert!(track.bottom() < h.ctx.screen_rect().bottom() - 65.);
    }
    std::fs::remove_file(track).unwrap();
}

#[test]
fn preparing_a_folder_shows_that_folder() {
    let mut h = app();
    let a = h.state_mut();
    let song = a.lib.sets[0].songs[0];
    let dated = a.lib.push_set("Concert", false, vec![song]);
    a.lib.sets[dated].date = "2999-01-01".into();
    let folder = a.lib.push_set("Folder", true, vec![song]);
    a.inspect_set(folder);
    assert_eq!(a.featured(), Some(folder));
    assert_eq!(a.desk.inspection.as_ref().unwrap().0, a.lib.sets[folder].uid);
}

#[test]
fn a_midi_pedal_does_nothing_at_home_but_can_still_be_learned() {
    let mut h = app();
    let a = h.state_mut();
    let press = [0x90, 60, 100];
    a.conn.midi_learn = crate::pedal::Action::Next;
    a.go_home();
    a.on_midi(&press, 0.);
    assert!(a.lib.settings.midi_next.is_some());
    let before = (a.current, a.page, a.set_pos, a.lib.history.len());
    a.on_midi(&press, 1.);
    assert!(a.desk.mode == desk::Mode::Home);
    assert_eq!((a.current, a.page, a.set_pos, a.lib.history.len()), before);
    a.desk.mode = desk::Mode::Read;
    a.on_midi(&press, 2.);
    assert_ne!((a.current, a.page, a.set_pos, a.lib.history.len()), before);
}

#[test]
fn a_loop_boundary_keeps_the_metronome_clock() {
    let mut h = app();
    let a = h.state_mut();
    a.desk.mode = desk::Mode::Practice;
    a.desk.repeat = true;
    a.desk.bars = 1;
    a.metro.running = true;
    h.run_steps(2);
    let a = h.state_mut();
    let span = 60. * a.metro.beats_per_bar as f64 / a.metro.bpm as f64;
    let pass = a.desk.looping.unwrap();
    // As if this pass had begun a little more than one bar ago.
    let earlier = pass.start - span - 0.1;
    a.desk.looping = Some(crate::concert::Pass { start: earlier, ..pass });
    a.metro.start = earlier;
    let epoch = a.metro.epoch;
    h.run_steps(1);
    let a = h.state();
    assert_eq!(a.metro.epoch, epoch, "the audio must not start the bar again");
    assert_eq!(a.metro.start, earlier);
    assert!((a.desk.looping.unwrap().start - (earlier + span)).abs() < 1e-6);
}

#[test]
fn tapping_twice_in_the_same_place_does_not_leave_the_stage() {
    use egui_kittest::kittest::Queryable;
    for language in 0..crate::i18n::LANGUAGES.len() {
        for (mode, label) in [(desk::Mode::Live, "Em palco"), (desk::Mode::Practice, "Fim")] {
            for place in [0.01, 0.5, 0.99] {
                let mut h = app();
                h.state_mut().lib.settings.language = language;
                crate::i18n::set_language(language);
                h.state_mut().desk.mode = mode;
                h.run_steps(3);
                let b = h.get_by_label(tr(label)).raw_bounds().unwrap();
                let at = pos2((b.x0 + (b.x1 - b.x0) * place) as f32, (b.y0 + b.y1) as f32 / 2.);
                for tap in 0..2 {
                    for pressed in [true, false] {
                        h.input_mut().events.push(egui::Event::PointerMoved(at));
                        h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
                        h.run_steps(1);
                    }
                    h.run_steps(2);
                    assert!(tap == 1 || h.state().desk.exit, "the first tap asks");
                }
                assert!(h.state().desk.mode == mode, "{} at {place}", crate::i18n::LANGUAGES[language]);
            }
        }
    }
}

#[test]
fn asking_to_leave_keeps_the_page_buttons_in_place() {
    use egui_kittest::kittest::Queryable;
    for language in 0..crate::i18n::LANGUAGES.len() {
        for (mode, label) in [(desk::Mode::Live, "Em palco"), (desk::Mode::Practice, "Fim")] {
            for size in [vec2(360., 780.), vec2(1180., 820.)] {
                let name = format!("{} {label} {size}", crate::i18n::LANGUAGES[language]);
                let mut h = app();
                h.set_size(size);
                h.state_mut().lib.settings.language = language;
                crate::i18n::set_language(language);
                h.state_mut().desk.mode = mode;
                h.run_steps(3);
                let place = |h: &Harness<'static, PalcoApp>, label: &str| h.get_by_label(label).raw_bounds().unwrap();
                let before = (place(&h, "‹"), place(&h, "›"));
                h.get_by_label(tr(label)).click();
                h.run_steps(3);
                assert!(h.state().desk.exit, "{name}");
                assert_eq!((place(&h, "‹"), place(&h, "›")), before, "{name}");
                h.get_by_label("›").click();
                h.run_steps(3);
                assert!(h.state().desk.mode == mode, "{name}");
                assert!(!h.state().desk.exit, "turning the page forgets the question: {name}");
            }
        }
    }
}

#[test]
fn changing_song_forgets_the_question_to_leave() {
    let mut h = app();
    let a = h.state_mut();
    a.desk.mode = desk::Mode::Live;
    a.desk.exit = true;
    a.step_song(1, 0.);
    assert!(!a.desk.exit);
}

#[test]
fn a_stray_pedal_does_not_restart_the_loop() {
    let mut h = app();
    let a = h.state_mut();
    a.desk.mode = desk::Mode::Practice;
    a.desk.repeat = true;
    a.desk.bars = 64;
    a.metro.running = true;
    h.run_steps(2);
    let before = (h.state().desk.looping, h.state().metro.epoch);
    h.state_mut().turn_page(1, 0.);
    h.run_steps(2);
    assert_eq!((h.state().desk.looping, h.state().metro.epoch), before);
}

#[test]
fn the_key_in_the_header_opens_the_keys_but_not_on_stage() {
    let mut h = app();
    let id = h.state_mut().lib.add_song("Song\nArtist\nKey: G\n\n[G]Hello".into());
    h.state_mut().open_song(id, 0.);
    h.run_steps(4);
    let spot = h.ctx.read_response(egui::Id::new("song-key")).expect("the key can be touched").rect.center();
    let press = |h: &mut egui_kittest::Harness<'_, PalcoApp>, p: egui::Pos2| {
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerMoved(p));
            h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.run_steps(1);
        }
        h.run_steps(2);
    };
    press(&mut h, spot);
    assert!(h.state().key_pick.is_some());
    press(&mut h, spot);
    assert!(h.state().key_pick.is_none(), "touching the key again closes the box");
    press(&mut h, spot);
    // a swipe that starts on the box, and a touch beside it, leave the song alone
    let current = h.state().current;
    for (x, pressed) in [(330., Some(true)), (250., None), (150., None), (90., None), (90., Some(false))] {
        let p = egui::pos2(x, spot.y + 60.);
        h.input_mut().events.push(egui::Event::PointerMoved(p));
        if let Some(pressed) = pressed {
            h.input_mut().events.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(1);
    }
    assert_eq!(h.state().current, current);
    h.state_mut().key_pick = Some(spot);
    h.run_steps(1);
    press(&mut h, egui::pos2(400., 700.));
    assert_eq!((h.state().current, h.state().key_pick), (current, None));
    press(&mut h, spot);
    h.state_mut().desk.mode = desk::Mode::Live;
    h.run_steps(2);
    assert!(h.state().key_pick.is_none(), "going on stage closes it");
    press(&mut h, spot);
    assert!(h.state().key_pick.is_none(), "and the key cannot be touched there");
}

#[test]
fn an_older_version_put_in_the_editor_can_be_undone() {
    let mut h = app();
    let id = h.state_mut().lib.add_song("Song\n\nold".into());
    h.state_mut().open_song(id, 0.);
    h.state_mut().begin_edit(Some(id));
    h.run_steps(2);
    let a = h.state_mut();
    let before = a.editor_text.clone();
    a.editor_text = "Song\n\nnew".into();
    a.editor_hist.watch(&before, &a.editor_text, 1., None);
    h.input_mut().events.push(egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    h.run_steps(2);
    assert_eq!(h.state().editor_text, "Song\n\nold");
    h.state_mut().begin_edit(Some(id));
    assert!(!h.state().editor_hist.can_undo(), "another song starts with nothing to undo");
}

/// Type `text` with the cursor in `line` of the text box, at its start.
fn type_at(h: &mut Harness<'static, PalcoApp>, line: usize, text: &str) {
    use egui::Key;
    use egui_kittest::kittest::Queryable;
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).focus();
    h.run_steps(2);
    h.press_key_modifiers(egui::Modifiers::COMMAND, Key::ArrowUp);
    h.press_key_modifiers(egui::Modifiers::CTRL, Key::Home);
    h.run_steps(1);
    for _ in 0..line {
        h.press_key(Key::ArrowDown);
        h.run_steps(1);
    }
    h.input_mut().events.push(egui::Event::Text(text.into()));
    h.run_steps(2);
}

#[test]
fn typing_with_the_chords_above_keeps_the_song_in_brackets() {
    let mut h = app();
    let song = "Song\nArtist\n\nVerse:\n[F#m7]A [G]noit\nplain";
    let id = h.state_mut().lib.add_song(song.into());
    h.state_mut().open_song(id, 0.);
    h.state_mut().begin_edit(Some(id));
    h.run_steps(2);
    assert_eq!(h.state().editor_text, song, "looking changes nothing");
    type_at(&mut h, 6, "x");
    assert_eq!(h.state().editor_text, "Song\nArtist\n\nVerse:\n[F#m7]A [G]noit\nxplain");
    type_at(&mut h, 5, "É");
    assert_eq!(h.state().editor_text, "Song\nArtist\n\nVerse:\n[F#m7]ÉA[G] noit\nxplain");
    for _ in 0..2 {
        h.input_mut().events.push(egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
        h.run_steps(2);
    }
    assert_eq!(h.state().editor_text, song);
    h.state_mut().save_editor(1.);
    assert_eq!(h.state().lib.song(id).unwrap().text, song);
}

#[test]
fn only_the_ticked_sets_of_a_file_stay() {
    use egui_kittest::kittest::Queryable;
    let mut h = app();
    let a = h.state_mut();
    let (from, songs) = (a.lib.sets.len(), a.lib.songs.iter().map(|s| s.id).collect::<Vec<_>>());
    for name in ["One", "Two", "Three"] {
        a.lib.push_set(name, false, songs.clone());
    }
    a.after_import(&songs, from, None, vec![], vec![], 0.);
    assert_eq!(a.panel, Some(Panel::ImportSets));
    assert!(a.pdf_set.is_none(), "it brought its own sets");
    a.import_sets[1].1 = false;
    // a sync takes a set out while the window is open
    a.lib.sets.remove(0);
    let before: Vec<String> = a.lib.sets.iter().map(|s| s.name.clone()).collect();
    h.run_steps(3);
    h.get_by_label(&crate::tf!("Só os {k} escolhidos", k = 2)).click();
    h.run_steps(3);
    let a = h.state();
    let left: Vec<String> = a.lib.sets.iter().map(|s| s.name.clone()).collect();
    assert_eq!(left, before.into_iter().filter(|n| n != "Two").collect::<Vec<_>>());
    assert_eq!((a.lib.songs.len(), a.panel), (songs.len(), None), "every song stays");
}

#[test]
fn ok_goes_by_the_ticks_too() {
    let mut h = app();
    let a = h.state_mut();
    let (from, songs) = (a.lib.sets.len(), a.lib.songs.iter().map(|s| s.id).collect::<Vec<_>>());
    for name in ["One", "Two"] {
        a.lib.push_set(name, false, songs.clone());
    }
    a.after_import(&songs, from, None, vec![], vec![], 0.);
    a.import_sets[0].1 = false;
    h.run_steps(3);
    let ok = h.ctx.read_response(Id::new("modal_ok")).unwrap().rect.center();
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerMoved(ok));
        h.input_mut().events.push(egui::Event::PointerButton { pos: ok, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(3);
    let a = h.state();
    assert_eq!(a.lib.sets[from..].iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Two"]);
    assert_eq!(a.panel, None);
}

#[test]
fn one_set_in_a_file_is_kept_without_asking() {
    let mut h = app();
    let a = h.state_mut();
    let (from, songs) = (a.lib.sets.len(), a.lib.songs.iter().map(|s| s.id).collect::<Vec<_>>());
    a.lib.push_set("One", false, songs.clone());
    a.after_import(&songs, from, None, vec![], vec![], 0.);
    assert_eq!(a.panel, None);
    a.after_import(&songs, from + 1, None, vec![], vec![], 0.);
    assert_eq!(a.panel, Some(Panel::PdfSet), "songs with no set are offered one");
}

/// A chart of several pages, shown in pages.
fn paged(h: &mut Harness<'static, PalcoApp>) {
    let a = h.state_mut();
    let id = a.lib.add_song(format!("Longa\nX\n\n{}", "Verso:\n[C]uma linha\noutra linha\nmais uma\n\n".repeat(12)));
    a.lib.settings.page_mode = true;
    a.active_set = None;
    a.desk.mode = desk::Mode::Read;
    a.open_song(id, 0.);
    h.run_steps(40);
    assert!(h.state().page_count > 2);
}

#[test]
fn a_page_slides_out_and_the_next_one_in() {
    let mut h = app();
    paged(&mut h);
    let now = h.ctx.input(|i| i.time);
    h.state_mut().turn_page(1, now);
    h.run_steps(1); // a quarter of a second each
    assert!(h.state().page_slide.is_some_and(|s| s.1 > 0. && s.2 == Some(0)), "forward, from the first page");
    h.run_steps(30);
    assert!(h.state().page_slide.is_none() && h.state().page == 1);
    // with less movement asked for, it is simply there
    crate::motion::set_reduced(true);
    let ctx = egui::Context::default();
    h.state_mut().page_shown = Some((h.state().current.unwrap(), 0, 0));
    let mut seen = None;
    let _ = ctx.run(Default::default(), |ctx| seen = h.state_mut().page_turn_anim(ctx, 400., 100.));
    crate::motion::set_reduced(false);
    assert!(seen.is_none());
}

#[test]
fn a_page_follows_the_finger_and_goes_back_when_let_go() {
    let mut h = app();
    paged(&mut h);
    let touch = |h: &mut Harness<'static, PalcoApp>, x: f32, pressed: Option<bool>| {
        let pos = pos2(x, 500.);
        h.input_mut().events.push(Event::PointerMoved(pos));
        if let Some(pressed) = pressed {
            h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(2);
    };
    touch(&mut h, 300., Some(true));
    touch(&mut h, 220., None);
    assert_eq!(h.state().drag_x, -80.);
    touch(&mut h, 220., Some(false));
    h.run_steps(60);
    assert_eq!((h.state().drag_x, h.state().page), (0., 0), "too short to turn");
}

#[test]
fn autoscroll_turns_the_pages_and_stops_at_the_last() {
    let mut h = app();
    paged(&mut h);
    let now = h.ctx.input(|i| i.time);
    h.state_mut().auto.duration = 2;
    h.state_mut().start_autoscroll(now, 0.);
    let (song, last) = (h.state().current, h.state().page_count - 1);
    for _ in 0..200 {
        h.run_steps(1);
    }
    assert_eq!((h.state().current, h.state().page, h.state().auto.running), (song, last, false));
}

#[test]
fn the_back_button_closes_one_thing_at_a_time() {
    let mut h = app();
    let ctx = h.ctx.clone();
    let a = h.state_mut();
    a.desk.mode = desk::Mode::Read;
    a.songs_open = true;
    a.panel = Some(Panel::About);
    assert!(a.back(&ctx, 0.) && a.panel.is_none() && a.songs_open);
    assert!(a.back(&ctx, 0.) && !a.songs_open && a.desk.mode == desk::Mode::Read);
    assert!(a.back(&ctx, 0.) && a.desk.mode == desk::Mode::Home);
    assert!(!a.back(&ctx, 0.), "nothing left: the phone's own home screen");
    a.desk.mode = desk::Mode::Live;
    assert!(a.back(&ctx, 0.) && a.desk.exit && a.desk.mode == desk::Mode::Live, "on stage it asks first");
}

#[test]
fn a_chart_opened_from_outside_comes_in_once() {
    let mut h = app();
    let file = std::env::temp_dir().join(format!("palco-open-{}.cho", crate::sync::new_uid()));
    std::fs::write(&file, "{title: De fora}\n{artist: Alguém}\n\n[C]la la\n").unwrap();
    let before = h.state().lib.songs.len();
    for _ in 0..2 {
        h.state_mut().go_home();
        h.state_mut().to_open.push(file.clone());
        h.run_steps(3);
        assert_eq!(h.state().lib.songs.len(), before + 1);
        assert_eq!(library::song_title(&h.state().current_song().unwrap()), "De fora");
        assert!(h.state().desk.mode == desk::Mode::Read);
    }
    assert!(file.exists(), "the person's file stays");
    std::fs::remove_file(file).unwrap();
}

#[test]
fn an_untitled_chart_takes_its_files_name_and_comes_in_once() {
    let mut h = app();
    let dir = std::env::temp_dir().join(format!("palco-open-{}", crate::sync::new_uid()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("As_Rosas.txt");
    std::fs::write(&file, "[C]la la [G]la\n[Am]la la\n").unwrap();
    let before = h.state().lib.songs.len();
    for _ in 0..2 {
        h.state_mut().to_open.push(file.clone());
        h.run_steps(3);
        assert_eq!(h.state().lib.songs.len(), before + 1);
        assert_eq!(library::song_title(&h.state().current_song().unwrap()), "As Rosas");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_being_written_survives_files_and_late_imports() {
    let mut h = app();
    let file = std::env::temp_dir().join(format!("palco-open-{}.cho", crate::sync::new_uid()));
    std::fs::write(&file, "{title: De fora}\n\n[C]la la\n").unwrap();
    // already in the library, and then a new one: both ways in
    for again in [false, true] {
        let id = h.state().lib.songs[0].id;
        h.state_mut().open_song(id, 0.);
        h.state_mut().begin_edit(Some(id));
        let draft = format!("{{title: Rascunho {again}}}\n\npor gravar\n");
        h.state_mut().editor_text = draft.clone();
        // a page asked for before, which only now arrives
        h.state_mut().web_save(&format!("{{title: Tarde {again}}}\n\nla\n"), 0.);
        let a = h.state();
        assert!(a.panel == Some(Panel::Editor) && a.current == Some(id) && a.editor_text == draft);
        h.state_mut().to_open.push(file.clone());
        h.run_steps(3);
        assert_eq!(h.state().lib.song(id).unwrap().text.trim(), draft.trim());
        assert!(h.state().panel.is_none(), "the chart opened is on the screen");
    }
    // nothing written: nothing saved, and what a sync brought meanwhile stays
    let id = h.state().lib.songs[0].id;
    let (songs, trash) = (h.state().lib.songs.len(), h.state().lib.trash.len());
    h.state_mut().begin_edit(Some(id));
    h.state_mut().lib.song_mut(id).unwrap().text = "Do outro aparelho\n".into();
    h.state_mut().to_open.push(file.clone());
    h.run_steps(3);
    h.state_mut().begin_edit(None);
    h.state_mut().to_open.push(file.clone());
    h.run_steps(3);
    assert_eq!(h.state().lib.song(id).unwrap().text, "Do outro aparelho\n");
    assert_eq!((h.state().lib.songs.len(), h.state().lib.trash.len()), (songs, trash));
    std::fs::remove_file(file).unwrap();
}

#[test]
fn a_page_that_repeats_keeps_the_question_about_leaving() {
    let mut h = app();
    paged(&mut h);
    let now = h.ctx.input(|i| i.time);
    let ctx = h.ctx.clone();
    let a = h.state_mut();
    a.auto.duration = 1;
    a.start_autoscroll(now, 0.);
    a.desk.exit = true;
    a.auto_pages(&ctx, 0.1, now + 5.);
    assert!(a.page == 1 && a.desk.exit, "the page turned by itself and the question stays");
}
