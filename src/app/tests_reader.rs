//! What a musician sees and touches while playing, pressed on the app itself.

use super::tests::app;
use super::*;
use egui_kittest::Harness;

type App = Harness<'static, PalcoApp>;

/// A song of its own on the screen, outside any set, in one long page.
fn open(h: &mut App, text: &str) -> u64 {
    let now = h.ctx.input(|i| i.time);
    let a = h.state_mut();
    let id = a.lib.add_song(text.into());
    a.active_set = None;
    a.desk.mode = desk::Mode::Read;
    a.lib.settings.page_mode = false;
    a.lib.settings.stage_mode = false;
    a.open_song(id, now);
    h.run_steps(4);
    id
}

/// The pointer goes there first: jumping and pressing in the same frame counts as a drag.
fn tap(h: &mut App, pos: egui::Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
}

fn key(h: &mut App, key: Key) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
        h.run_steps(1);
    }
}

/// Every text on the screen and where it is.
fn texts(h: &App) -> Vec<(String, Rect)> {
    fn walk(s: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            Shape::Text(t) => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                if clip.intersects(r) {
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

fn find(h: &App, text: &str) -> Option<Rect> {
    texts(h).into_iter().rev().find(|t| t.0 == text).map(|t| t.1)
}

fn tap_text(h: &mut App, text: &str) {
    let r = find(h, text).unwrap_or_else(|| panic!("{text:?} is not on the screen: {:?}", texts(h).iter().map(|t| t.0.as_str()).collect::<Vec<_>>()));
    tap(h, r.center());
}

/// A panel with room for everything in it.
fn panel(h: &mut App, p: Panel) {
    crate::i18n::set_language(h.state().lib.settings.language);
    h.set_size(vec2(430., 3000.));
    h.state_mut().panel = Some(p);
    h.run_steps(4);
}

fn text_of(h: &App) -> String {
    h.state().current_song().unwrap().text
}

/// Saves the screen in the folder `PALCO_SHOTS`, to look at.
fn shot(h: &mut App, name: &str) {
    let d = PathBuf::from(std::env::var_os("PALCO_SHOTS").expect("PALCO_SHOTS=<folder>"));
    std::fs::create_dir_all(&d).unwrap();
    h.render().unwrap().save(d.join(format!("{name}.png"))).unwrap();
}

/// The text `label` nearest to the one that reads `beside`.
fn tap_beside(h: &mut App, label: &str, beside: &str) {
    let at = find(h, beside).unwrap_or_else(|| panic!("no {beside:?}")).center();
    let r = texts(h).into_iter().filter(|t| t.0 == label).map(|t| t.1).min_by(|a, b| (a.center().y - at.y).abs().total_cmp(&(b.center().y - at.y).abs()));
    tap(h, r.unwrap_or_else(|| panic!("no {label:?}")).center());
}

fn time(h: &App) -> f64 {
    h.ctx.input(|i| i.time)
}

fn count(text: &str, word: &str) -> usize {
    text.to_lowercase().matches(word).count()
}

const CHORDPRO: &str = "{title: Amor}\n{artist: Ana}\n{key: G}\n{capo: 2}\n{tempo: 96}\n{time: 12/8}\n{duration: 3:00}\n\n[G]la la\n";

// ------------------------------------------------ what is saved in the song

#[test]
fn the_capo_of_a_chordpro_song_changes_where_it_is_written() {
    let mut h = app();
    open(&mut h, CHORDPRO);
    panel(&mut h, Panel::Style);
    tap_beside(&mut h, "+", &crate::tf!("Capo {capo}", capo = 2));
    let text = text_of(&h);
    assert_eq!((song::parse(&text).meta.capo, count(&text, "capo")), (Some(3), 1), "{text}");
    assert!(text.contains("{capo: 3}"));
    for _ in 0..3 {
        let now = song::parse(&text_of(&h)).meta.capo.unwrap();
        tap_beside(&mut h, "−", &crate::tf!("Capo {capo}", capo = now));
    }
    assert_eq!((song::parse(&text_of(&h)).meta.capo, count(&text_of(&h), "capo")), (None, 0));
    // and back, in the way the rest of the song is written
    tap_beside(&mut h, "+", tr("Sem capo"));
    assert!(text_of(&h).contains("{duration: 3:00}\n{capo: 1}\n\n[G]la"), "{}", text_of(&h));
}

#[test]
fn a_capo_goes_in_the_header_and_not_among_the_words() {
    let mut h = app();
    open(&mut h, "Amor\nAna\n[G]um\n[C]dois\ntrês\nquatro\n");
    panel(&mut h, Panel::Style);
    tap_beside(&mut h, "+", tr("Sem capo"));
    assert_eq!(text_of(&h), "Amor\nAna\nCapo: 1\n[G]um\n[C]dois\ntrês\nquatro\n");
}

#[test]
fn saving_the_tempo_and_the_duration_replaces_them() {
    let mut h = app();
    open(&mut h, CHORDPRO);
    panel(&mut h, Panel::Playback);
    assert_eq!(h.state().metro.beats_per_bar, 12);
    h.state_mut().metro.bpm = 101.;
    h.state_mut().auto.duration = 200;
    h.run_steps(1);
    tap_text(&mut h, tr("Guardar BPM e compasso na música"));
    tap_text(&mut h, tr("Guardar duração na música"));
    let text = text_of(&h);
    let m = song::parse(&text).meta;
    assert_eq!((m.tempo, m.duration), (Some(101.), Some(200)), "{text}");
    assert_eq!((count(&text, "tempo"), count(&text, "time"), count(&text, "duration")), (1, 1, 1), "{text}");
    // the other name of the same thing
    open(&mut h, "Amor\nAna\nLength: 3:00\n\n[G]la\n");
    h.state_mut().auto.duration = 100;
    h.run_steps(3);
    tap_text(&mut h, tr("Guardar duração na música"));
    assert_eq!(text_of(&h), "Amor\nAna\nLength: 1:40\n\n[G]la\n");
}

#[test]
fn write_into_the_song_uses_the_key_of_the_set_in_use() {
    let mut h = app();
    let id = open(&mut h, "Amor\nAna\n{key: G}\n\n[G]la [D/F#]la\n");
    let a = h.state_mut();
    let one = a.lib.push_set("Um", false, vec![id]);
    let two = a.lib.push_set("Dois", false, vec![id]);
    a.lib.sets[two].keys.insert(id, 5);
    a.active_set = Some(one);
    a.set_pos = 0;
    panel(&mut h, Panel::Style);
    tap_text(&mut h, "A");
    assert_eq!(h.state().lib.sets[one].keys.get(&id), Some(&2));
    tap_text(&mut h, tr("Gravar na música"));
    let a = h.state();
    let s = a.lib.song(id).unwrap();
    assert_eq!((s.text.as_str(), s.transpose), ("Amor\nAna\n{key: A}\n\n[A]la [E/G#]la\n", 0));
    assert_eq!(a.lib.sets[one].keys.get(&id), Some(&0));
    assert_eq!(a.lib.sets[two].keys.get(&id), Some(&3), "the other set still plays it in C");
}

// ------------------------------------------------ reading a chart

#[test]
fn no_line_of_a_chordpro_song_is_lost() {
    let lines = |t: &str| {
        let p = song::parse(t);
        let l: Vec<String> = p.blocks.iter().filter_map(|b| if let Block::Line(l) = b { Some(l.segs.iter().map(|s| s.1.as_str()).collect()) } else { None }).collect();
        (p.meta.artist, l)
    };
    assert_eq!(lines("{title: Amor}\n{artist: Ana}\nprimeira linha\n[G]segunda\n").1, ["primeira linha", "segunda"]);
    assert_eq!(lines("{title: Amor}\nprimeira linha\n[G]segunda\n").1, ["primeira linha", "segunda"]);
    assert_eq!(lines("Amor\nAna\nprimeira linha\n").0, "Ana");
}

#[test]
fn a_tempo_with_words_around_it_is_read() {
    let m = song::parse("T\nA\nTempo: 120bpm\n\nla").meta;
    assert_eq!(m.tempo, Some(120.));
    let m = song::parse("{title: T}\n{tempo: inf}\n\nla").meta;
    assert_eq!(m.tempo, None);
}

#[test]
fn minor_chords_in_every_style() {
    let o = |style, lowercase_minor| ChordOpts { shift: 0, flats: None, style, key_root: Some(0), lowercase_minor, decoration: 0 };
    use song::ChordStyle::*;
    for (c, roman, small) in [("Am", "vi", "a"), ("Amin7", "vi7", "a7"), ("Ammaj7", "vimaj7", "amaj7"), ("A-7", "vi7", "a7"), ("Cma7", "Ima7", "Cma7"), ("Cmadd9", "iadd9", "cadd9"), ("F#m", "#iv", "f#"), ("Em/G", "iii/5", "e/G")] {
        assert_eq!(song::render_chord(c, &o(Roman, 0)), roman, "{c}");
        assert_eq!(song::render_chord(c, &o(Alpha, 1)), small, "{c}");
    }
}

#[test]
fn a_chord_pasted_with_typeset_signs_can_be_read() {
    let ctx = egui::Context::default();
    crate::theme::set_fonts(&ctx, false);
    let _ = ctx.run(Default::default(), |_| {});
    let o = ChordOpts { shift: 0, flats: None, style: song::ChordStyle::Alpha, key_root: None, lowercase_minor: 0, decoration: 0 };
    for raw in ["F\u{266f}m7", "B\u{266d}/D", "E7(13\u{2013})", "B\u{ba}", "C\u{394}", "B\u{f8}7", "C7(\u{266d}9)", "E\u{266d}\u{2212}7"] {
        let shown = song::render_chord(raw, &o);
        let missing: Vec<char> = shown.chars().filter(|c| !ctx.fonts(|f| f.has_glyph(&FontId::proportional(16.), *c))).collect();
        assert!(missing.is_empty(), "{raw:?} is shown as {shown:?}: {missing:?} cannot be drawn");
        assert!(song::parse_chord(raw).is_some(), "{raw:?} is a chord");
    }
}

#[test]
fn nothing_written_goes_past_the_edge_of_the_page() {
    let mut h = app();
    let note = "Devagar, com o baixo a entrar só na segunda vez e a guitarra a fechar com um acorde longo";
    let id = open(&mut h, &format!("Uma canção de título comprido\nAna\nKey: F#m\nTempo: 120\nTime: 4/4\nCapo: 2\n\nPrimeira Parte Instrumental Longa Demais:\n[G]la\n{{c: {note}}}\nfim\n"));
    h.state_mut().lib.settings.capo_enabled = true;
    let ctx = h.ctx.clone();
    for scale in [1., 1.6, 2.] {
        h.state_mut().lib.song_mut(id).unwrap().zoom = Some(scale);
        let a = h.state();
        let song = a.current_song().unwrap();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let l = a.layout_song(ui, &song, &song::parse(&song.text), 324., 1.);
                let mut boxes = Vec::new();
                for op in &l.ops {
                    let (r, t) = match op {
                        Op::Text { pos, text, font, .. } => (Rect::from_min_size(*pos, ui.fonts(|f| f.layout_no_wrap(text.clone(), font.clone(), Color32::WHITE).size())), text.clone()),
                        Op::Galley { pos, galley, .. } => (galley.rect.translate(pos.to_vec2()), galley.text().to_string()),
                        Op::Rect { .. } => continue,
                    };
                    assert!(r.right() <= 326., "{t:?} ends at {} at {scale}", r.right());
                    boxes.push((r.shrink(2.), t));
                }
                for (i, a) in boxes.iter().enumerate() {
                    for b in &boxes[i + 1..] {
                        assert!(!a.0.intersects(b.0), "{:?} over {:?} at {scale}", a.1, b.1);
                    }
                }
            });
        });
    }
}

#[test]
fn stage_mode_shrinks_a_part_before_breaking_a_word() {
    let mut h = app();
    open(&mut h, "T\nA\n\nRefrão:\n[C]misericordiosamente [G]vem\n");
    h.set_size(vec2(360., 780.));
    h.state_mut().lib.settings.stage_mode = true;
    h.run_steps(4);
    assert!(find(&h, "misericordiosamente ").is_some(), "{:?}", texts(&h));
}

// ------------------------------------------------ keys, pedals, taps and fingers

/// Several pages of song.
fn long() -> String {
    format!("Longa\nAna\nKey: C\nDuration: 1:00\n\n{}", (1..9).map(|i| format!("Verso {i}:\n[C]uma linha\noutra linha\nmais uma\nquarta\nquinta\n\n")).collect::<String>())
}

#[test]
fn the_autoscroll_key_works_in_pages_too() {
    let mut h = app();
    open(&mut h, &long());
    for paged in [false, true] {
        h.state_mut().lib.settings.page_mode = paged;
        h.run_steps(2);
        key(&mut h, Key::A);
        assert!(h.state().auto.running, "pages: {paged}");
        key(&mut h, Key::A);
        assert!(!h.state().auto.running, "pages: {paged}");
    }
}

#[test]
fn a_pedal_or_the_wheel_moves_a_page_that_scrolls_by_itself() {
    let mut h = app();
    open(&mut h, &long());
    let now = time(&h);
    h.state_mut().start_autoscroll(now, 0.);
    h.run_steps(4);
    let before = h.state().scroll_offset;
    key(&mut h, Key::PageDown);
    h.run_steps(8);
    let after = h.state().scroll_offset;
    assert!(after > before + 300., "{before} -> {after}");
    assert!(h.state().auto.running);
    h.run_steps(4);
    assert!(h.state().scroll_offset > after, "and it goes on from there");
    h.input_mut().events.push(Event::PointerMoved(pos2(200., 400.)));
    h.input_mut().events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., 250.), modifiers: Default::default() });
    h.run_steps(6);
    assert!(h.state().scroll_offset < after - 100., "back by hand: {}", h.state().scroll_offset);
}

#[test]
fn the_quarters_of_the_page_scroll_on_both_sides() {
    let mut h = app();
    open(&mut h, &long());
    for x in [60., 370.] {
        h.state_mut().set_scroll = Some(0.);
        h.run_steps(2);
        tap(&mut h, pos2(x, 780.));
        h.run_steps(8);
        assert!(h.state().scroll_offset > 300., "{x}: {}", h.state().scroll_offset);
        tap(&mut h, pos2(x, 90.));
        h.run_steps(8);
        assert!(h.state().scroll_offset < 10., "{x}: {}", h.state().scroll_offset);
        tap(&mut h, pos2(x, 400.));
        assert!(h.state().full_screen, "{x}");
        tap(&mut h, pos2(x, 400.));
        assert!(!h.state().full_screen, "{x}");
    }
}

#[test]
fn a_slow_pinch_changes_the_size() {
    let mut h = app();
    open(&mut h, &long());
    for _ in 0..60 {
        h.input_mut().events.push(Event::Zoom(1.003));
        h.run_steps(1);
    }
    let z = h.state().current_song().unwrap().zoom;
    assert!(z.is_some_and(|z| z > 1.1), "{z:?}");
}

#[test]
fn sheet_music_turns_with_the_pedal_whatever_the_view_of_the_charts() {
    let mut h = app();
    open(&mut h, &long());
    let a = h.state_mut();
    let dir = std::env::temp_dir().join(format!("palco-sheet-{}", crate::sync::new_uid()));
    std::fs::create_dir_all(&dir).unwrap();
    a.files_dir = Some(dir.clone());
    let (_, pdf) = a.make_pdf(None).unwrap();
    let pdf2 = dir.join("mais.pdf");
    std::fs::copy(&pdf, &pdf2).unwrap();
    let id = a.lib.song_from_file(&pdf, &dir).unwrap();
    for name in ["b.pdf", "c.pdf", "d.pdf"] {
        a.lib.attach_copy(id, &pdf2, name, &dir).unwrap();
    }
    a.lib.song_mut(id).unwrap().sheet = true;
    a.open_song(id, 0.);
    h.run_steps(3);
    let n = h.state().page_count;
    assert!(n >= 4, "{n}");
    assert!(h.state().sections_y.is_empty(), "no buttons for the parts of the song before");
    key(&mut h, Key::PageDown);
    assert_eq!((h.state().current, h.state().page), (Some(id), 1));
    // two by two when the screen lies down: pairs stay pairs
    h.set_size(vec2(1280., 800.));
    h.run_steps(2);
    assert_eq!((h.state().sheet.two_up, h.state().page), (true, 0));
    h.state_mut().panel = Some(Panel::Style);
    h.state_mut().style_tab = 2;
    h.run_steps(3);
    assert!(find(&h, tr("Virar meia página de cada vez")).is_some(), "its settings are there too");
    std::fs::remove_dir_all(dir).unwrap();
}

// ------------------------------------------------ switches that must do something

#[test]
fn choosing_a_key_is_heard_even_with_transposition_off() {
    let mut h = app();
    open(&mut h, "Amor\nAna\nKey: G\n\n[G]la\n");
    h.state_mut().lib.settings.perform_transposition = false;
    panel(&mut h, Panel::Style);
    tap_text(&mut h, "A");
    h.state_mut().panel = None;
    h.run_steps(3);
    assert!(find(&h, "A").is_some(), "{:?}", texts(&h));
}

// ------------------------------------------------ order of the sections

#[test]
fn every_section_can_be_put_in_the_order() {
    let mut h = app();
    open(&mut h, "Amor\nAna\n\nEstrofe 1:\n[G]um\n\nEstrofe 2:\n[G]dois\n\nSolo:\n[G]três\n\nParte Lenta:\n[G]quatro\n");
    panel(&mut h, Panel::Flow);
    for name in ["Solo", "Parte Lenta", "Estrofe 2", "Solo", "Estrofe 1"] {
        let chip = texts(&h).into_iter().find(|t| t.0.ends_with(&format!("· {name}"))).unwrap();
        tap(&mut h, chip.1.center());
    }
    tap_text(&mut h, tr("Guardar na música"));
    let p = song::parse(&text_of(&h));
    assert!(crate::flow::flow_of(&p).is_some(), "{:?}", h.state().flow_text);
    assert_eq!(crate::flow::apply_flow(&p).unwrap().sections(), ["Solo", "Parte Lenta", "Estrofe 2", "Solo", "Estrofe 1"], "{:?}", h.state().flow_text);
    // changed elsewhere: the panel shows what the song has now
    let id = h.state().current.unwrap();
    h.state_mut().lib.song_mut(id).unwrap().text = "Amor\nAna\nFlow: Solo\n\nSolo:\n[G]três\n".into();
    h.run_steps(2);
    assert_eq!(h.state().flow_text, "Solo");
}

// ------------------------------------------------ sets

#[test]
fn going_back_to_the_same_song_in_a_set_lands_on_its_last_page() {
    let mut h = app();
    let id = open(&mut h, &long());
    let a = h.state_mut();
    a.lib.settings.page_mode = true;
    let si = a.lib.push_set("Bis", false, vec![id, id]);
    a.active_set = Some(si);
    a.set_pos = 1;
    a.page = 0;
    h.run_steps(3);
    key(&mut h, Key::PageUp);
    h.run_steps(2);
    let a = h.state();
    assert_eq!((a.set_pos, a.page), (0, a.page_count - 1));
}

#[test]
fn a_drawing_is_made_on_the_page_it_is_shown_on() {
    let mut h = app();
    open(&mut h, &long());
    h.state_mut().lib.settings.page_mode = true;
    for size in [vec2(430., 900.), vec2(1280., 800.)] {
        h.set_size(size);
        h.state_mut().drawing = false;
        h.run_steps(8);
        // the key is at the right edge: where it stands tells how wide the page is
        let wide = |h: &App| (find(h, &crate::tf!("Tom de {sounding}", sounding = "C")).unwrap().right() - find(h, "Verso 1").unwrap().left()).round();
        let page = wide(&h);
        h.state_mut().drawing = true;
        h.run_steps(8);
        assert_eq!(wide(&h), page, "{size}");
    }
}

// ------------------------------------------------ what already worked

#[test]
fn swipes_and_side_taps_turn_pages_and_change_song() {
    let mut h = app();
    let id = open(&mut h, &long());
    let swipe = |h: &mut App, from: f32, to: f32| {
        for (x, pressed) in [(from, Some(true)), ((from + to) / 2., None), (to, None), (to, Some(false))] {
            let pos = pos2(x, 500.);
            h.input_mut().events.push(Event::PointerMoved(pos));
            if let Some(pressed) = pressed {
                h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            }
            h.run_steps(1);
        }
        h.run_steps(8);
    };
    h.state_mut().lib.settings.page_mode = true;
    h.run_steps(2);
    swipe(&mut h, 350., 100.);
    assert_eq!((h.state().current, h.state().page), (Some(id), 1));
    swipe(&mut h, 100., 350.);
    assert_eq!((h.state().current, h.state().page), (Some(id), 0));
    tap(&mut h, pos2(400., 500.));
    assert_eq!(h.state().page, 1);
    tap(&mut h, pos2(20., 500.));
    assert_eq!(h.state().page, 0);
    tap(&mut h, pos2(215., 500.));
    assert!(h.state().full_screen);
    tap(&mut h, pos2(215., 500.));
    h.state_mut().lib.settings.page_mode = false;
    h.run_steps(2);
    swipe(&mut h, 350., 100.);
    assert_ne!(h.state().current, Some(id), "in one long page a swipe changes song");
}

#[test]
fn from_home_to_the_stage_and_back() {
    let mut h = app();
    crate::i18n::set_language(h.state().lib.settings.language);
    h.state_mut().go_home();
    h.run_steps(4);
    tap_text(&mut h, tr("Preparar"));
    assert!(h.state().desk.inspection.is_some());
    tap_text(&mut h, tr("Entrar em palco"));
    let a = h.state();
    assert!(a.desk.mode == desk::Mode::Live && a.active_set == a.featured() && a.set_pos == 0);
    let set = a.active_set.unwrap();
    let ids = a.lib.sets[set].songs.clone();
    for _ in 0..40 {
        tap_text(&mut h, "›");
    }
    let a = h.state();
    assert_eq!((a.current, a.set_pos), (ids.last().copied(), ids.len() - 1), "through every section to the last song");
    // the middle hides nothing more there
    let now = h.ctx.screen_rect().center();
    tap(&mut h, now);
    assert!(!h.state().full_screen);
    tap_text(&mut h, tr("Em palco"));
    tap_text(&mut h, tr("Sair"));
    assert!(h.state().desk.mode == desk::Mode::Home);
    tap_text(&mut h, tr("Ensaiar"));
    assert!(h.state().desk.mode == desk::Mode::Practice);
    let bpm = h.state().metro.bpm;
    tap_text(&mut h, "+5");
    assert_eq!(h.state().metro.bpm, bpm + 5.);
    tap_text(&mut h, tr("Repetir secção"));
    let page = h.state().page;
    key(&mut h, Key::PageDown);
    assert_eq!(h.state().page, page, "the section is held");
    tap_text(&mut h, tr("Fim"));
    tap_text(&mut h, tr("Sair"));
    tap_text(&mut h, tr("Abrir"));
    assert!(h.state().desk.mode == desk::Mode::Read);
}

#[test]
fn the_song_opens_scrolling_after_the_time_asked_for() {
    let mut h = app();
    let id = open(&mut h, &long());
    assert_eq!(h.state().auto.duration, 60);
    h.state_mut().lib.settings.autoscroll_auto_start = 1.;
    let now = time(&h);
    h.state_mut().open_song(id, now);
    h.run_steps(3);
    assert!(h.state().auto.running && h.state().scroll_offset == 0.);
    h.run_steps(40);
    let y = h.state().scroll_offset;
    let max = h.state().content_h - h.state().view_h;
    let expect = max / 60. * (time(&h) - now - 1.) as f32;
    assert!((y - expect).abs() < max / 60., "{y} for {expect}");
    h.run_steps(300);
    assert!(!h.state().auto.running && (h.state().scroll_offset - max).abs() < 1.);
}

// ------------------------------------------------ panels, bars and turning the device

#[test]
fn turning_the_device_keeps_the_place() {
    let mut h = app();
    let id = open(&mut h, &long());
    h.state_mut().lib.settings.page_mode = true;
    h.set_size(vec2(360., 780.));
    h.run_steps(4);
    h.state_mut().page = h.state().page_count - 1;
    h.run_steps(4);
    let shows = |h: &App, name: &str| find(h, name).is_some();
    assert!(shows(&h, "Verso 7"));
    let page = h.state().page;
    h.set_size(vec2(780., 360.));
    h.run_steps(4);
    assert!(shows(&h, "Verso 7"), "page {} of {}", h.state().page, h.state().page_count);
    h.set_size(vec2(360., 780.));
    h.run_steps(4);
    assert_eq!(h.state().page, page, "and back");
    // another size of text, and the stage
    h.state_mut().lib.song_mut(id).unwrap().zoom = Some(1.6);
    h.run_steps(4);
    assert!(shows(&h, "Verso 7"));
    h.state_mut().lib.settings.stage_mode = true;
    h.run_steps(8);
    assert!(shows(&h, "Verso 7"));
    // the next song starts at its beginning
    let now = time(&h);
    let other = h.state().lib.songs[0].id;
    h.state_mut().open_song(other, now);
    h.run_steps(4);
    assert_eq!(h.state().page, 0);
}
