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

#[test]
fn the_pages_switch_leaves_stage_mode() {
    let mut h = app();
    open(&mut h, &long());
    h.state_mut().lib.settings.stage_mode = true;
    h.state_mut().style_tab = 2;
    panel(&mut h, Panel::Style);
    tap_text(&mut h, tr("Dividir a música em páginas pelas secções"));
    assert!(h.state().s().page_mode && !h.state().s().stage_mode);
}

#[test]
fn the_clock_shows_on_a_phone() {
    let mut h = app();
    open(&mut h, "Amor\nAna\n\n[G]la\n");
    h.state_mut().lib.settings.show_clock = true;
    for w in [360., 430., 800., 1280.] {
        h.set_size(vec2(w, 780.));
        h.run_steps(3);
        let clock = texts(&h).into_iter().find(|t| t.0.len() >= 5 && t.0.as_bytes()[2] == b':' && t.0[..2].parse::<u32>().is_ok());
        assert!(clock.is_some_and(|c| c.1.right() < w), "{w} points wide");
        assert!(h.ctx.read_response(Id::new(("mb", Icon::Settings as u8))).is_some());
    }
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
fn going_back_to_the_same_sheet_music_in_a_set_lands_on_its_last_page() {
    let mut h = app();
    open(&mut h, &long());
    let a = h.state_mut();
    let dir = std::env::temp_dir().join(format!("palco-twice-{}", crate::sync::new_uid()));
    a.files_dir = Some(dir.clone());
    let (_, pdf) = a.make_pdf(None).unwrap();
    let id = a.lib.add_song("Pauta\n".into());
    for name in ["a", "b", "c"] {
        a.lib.attach_copy(id, &pdf, name, &dir).unwrap();
    }
    a.lib.song_mut(id).unwrap().sheet = true;
    let si = a.lib.push_set("Bis", false, vec![id, id]);
    a.active_set = Some(si);
    a.set_pos = 1;
    a.open_song(id, 0.);
    h.run_steps(3);
    key(&mut h, Key::PageUp);
    h.run_steps(2);
    let a = h.state();
    assert!(a.page_count >= 3);
    assert_eq!((a.set_pos, a.page), (0, a.page_count - 1));
    std::fs::remove_dir_all(dir).unwrap();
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

/// What is on the screen, as one number.
fn look(h: &mut App) -> u64 {
    use std::hash::{Hash, Hasher};
    h.run_steps(10);
    let mut x = std::collections::hash_map::DefaultHasher::new();
    h.output().shapes.iter().for_each(|s| format!("{:?}", s.shape).hash(&mut x));
    x.finish()
}

/// Each choice of Style and Utilities that is about the page changes the page.
#[test]
fn every_switch_changes_the_page() {
    type Set = fn(&mut library::Settings);
    let staff = "e|--0---3---|\nB|----1---1-|\nG|------0---|\n";
    let text = format!("Amor\nAna\nKey: G\nTempo: 96\nTime: 3/4\nCapo: 2\nFlow: V1 R\n\nVerso 1:\n[G]la [Am]la la la\n{staff}\nRefrão:\n[C]lo [Ebm]lo\n\nPonte:\n[D]li\n");
    let scroll: Set = |s| s.page_mode = false;
    let pages: Set = |s| s.page_mode = true;
    let cases: Vec<(&str, Set, Set)> = vec![
        ("capo", scroll, |s| s.capo_enabled = true),
        ("capo up", |s| { s.page_mode = false; s.capo_enabled = true }, |s| s.capo_modulates_down = false),
        ("instrument", scroll, |s| s.instrument = 2),
        ("sharps", scroll, |s| s.enharmonic = Enharmonic::Sharp),
        ("inline", scroll, |s| s.chord_position = ChordPosition::Inline),
        ("numbers", scroll, |s| s.chord_style = song::ChordStyle::Numeric),
        ("roman", scroll, |s| s.chord_style = song::ChordStyle::Roman),
        ("solfege", scroll, |s| s.chord_style = song::ChordStyle::Solfege),
        ("decoration", scroll, |s| s.decoration = 1),
        ("lowercase", scroll, |s| s.lowercase_minor = 1),
        ("lowercase all", scroll, |s| s.lowercase_minor = 2),
        ("colour", scroll, |s| s.chord_color = 2),
        ("size", scroll, |s| s.font_scale = 1.3),
        ("monospace", scroll, |s| s.monospace = true),
        ("classic", scroll, |s| s.classic_font = true),
        ("spacing", scroll, |s| s.line_spacing = 1.5),
        ("light", scroll, |s| s.low_light = false),
        ("metadata", scroll, |s| s.show_metadata = false),
        ("notes", scroll, |s| s.show_notes = false),
        ("clock", scroll, |s| s.show_clock = true),
        ("flow", scroll, |s| s.follow_flow = false),
        ("diagrams", scroll, |s| s.show_diagrams_bar = true),
        ("diagrams for", |s| { s.page_mode = false; s.show_diagrams_bar = true }, |s| s.diagram_instrument = 2),
        ("left-handed", |s| { s.page_mode = false; s.show_diagrams_bar = true }, |s| s.left_handed = true),
        ("tabs", scroll, |s| s.show_tabs = false),
        ("lyrics only", scroll, |s| s.show_mode = 1),
        ("chords only", scroll, |s| s.show_mode = 2),
        ("section colours", scroll, |s| s.section_colors = true),
        ("bottom bar", scroll, |s| s.show_live_bar = true),
        ("pages", scroll, |s| s.page_mode = true),
        ("stage", scroll, |s| s.stage_mode = true),
        ("columns", pages, |s| s.page_columns = 2),
        ("one page", |s| { s.page_mode = true; s.font_scale = 2. }, |s| s.fit_page = true),
        ("arrows", |s| { s.page_mode = true; s.font_scale = 2. }, |s| s.page_arrows = false),
        ("language", |s| s.show_diagrams_bar = false, |s| s.language = 1),
    ];
    for (name, before, change) in cases {
        let mut h = app();
        let id = open(&mut h, &text);
        h.state_mut().lib.song_mut(id).unwrap().notes = "devagar".into();
        before(&mut h.state_mut().lib.settings);
        let a = look(&mut h);
        assert_eq!(a, look(&mut h), "{name}: still");
        change(&mut h.state_mut().lib.settings);
        assert_ne!(a, look(&mut h), "{name} changes nothing");
    }
}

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
fn the_view_and_size_menus_do_what_they_say() {
    let mut h = app();
    let id = open(&mut h, &long());
    crate::i18n::set_language(h.state().lib.settings.language);
    for (name, paged, stage) in [("Páginas", true, false), ("Palco", true, true), ("Rolar", false, false)] {
        let at = h.ctx.read_response(Id::new("mb_view")).unwrap().rect.center();
        tap(&mut h, at);
        h.run_steps(3);
        tap_text(&mut h, tr(name));
        assert_eq!((h.state().s().page_mode, h.state().s().stage_mode), (paged, stage), "{name}");
        assert!(h.state().view_menu.is_none());
    }
    let at = h.ctx.read_response(Id::new("mb_zoom")).unwrap().rect.center();
    tap(&mut h, at);
    h.run_steps(3);
    tap_text(&mut h, "A+");
    tap_text(&mut h, "A+");
    assert_eq!(h.state().lib.song(id).unwrap().zoom.map(|z| (z * 10.).round()), Some(12.));
    assert_eq!(h.state().s().font_scale, 1., "the other songs keep theirs");
    tap_text(&mut h, tr("Repor 100%"));
    assert_eq!(h.state().lib.song(id).unwrap().zoom, None);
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
fn the_stage_clock_starts_with_the_show_and_shows_what_is_left() {
    let mut h = app();
    crate::i18n::set_language(h.state().lib.settings.language);
    h.state_mut().lib.sets[0].start_time = "21:05".into();
    h.state_mut().go_home();
    h.run_steps(4);
    tap_text(&mut h, tr("Preparar"));
    let total = crate::tf!("Duração total {t}", t = "").trim_end().to_string();
    assert!(texts(&h).iter().any(|t| t.0.starts_with(&total)), "{:?}", texts(&h).iter().map(|t| t.0.as_str()).collect::<Vec<_>>());
    let planned_label = crate::tf!("Início previsto {t}", t = "21:05");
    assert!(texts(&h).iter().any(|t| t.0 == planned_label), "planned start before the show: {:?}", texts(&h).iter().map(|t| t.0.as_str()).collect::<Vec<_>>());
    tap_text(&mut h, tr("Entrar em palco"));
    let a = h.state();
    let start = a.desk.show_start.expect("the show clock starts on entering");
    assert_eq!(a.desk.song_start, Some(start));
    let si = a.active_set.unwrap();
    let set = &a.lib.sets[si];
    let durations: Vec<Option<u32>> = set.songs.iter().map(|id| a.lib.song(*id).and_then(|s| song::parse(&s.text).meta.duration)).collect();
    let now = h.ctx.input(|i| i.time);
    let clock = a.stage_clock(now).expect("a clock while a set is on stage");
    let planned = crate::concert::stage_clock(&durations, 0, (now - start).max(0.0), (now - start).max(0.0));
    assert_eq!(clock.elapsed, planned.elapsed);
    assert_eq!(clock.remaining, planned.remaining);
    let elapsed = crate::tf!("Decorrido {t}", t = "").trim_end().to_string();
    assert!(texts(&h).iter().any(|t| t.0.starts_with(&elapsed)), "elapsed label");
    let left = if clock.remaining == 0 && clock.unknown > 0 {
        crate::tf!("{n} música(s) sem duração", n = "\u{1}")
    } else if clock.unknown > 0 {
        crate::tf!("Restam {t} (+{n} sem duração)", t = "\u{1}", n = clock.unknown)
    } else {
        crate::tf!("Restam {t}", t = "\u{1}")
    };
    let (pre, post) = left.split_once('\u{1}').expect("the remaining template has its time");
    let shown = texts(&h);
    assert!(shown.iter().any(|t| t.0.starts_with(pre) && t.0.ends_with(post)), "remaining label: {:?}", shown.iter().map(|t| t.0.as_str()).collect::<Vec<_>>());
    assert!(shown.iter().any(|t| t.0 == planned_label), "planned start on stage");
    let status = [crate::tf!("Adiantado {t}", t = "\u{1}"), crate::tf!("Atrasado {t}", t = "\u{1}")];
    let on_time = tr("À hora");
    assert!(
        shown.iter().any(|t| t.0 == on_time || status.iter().any(|s| s.split_once('\u{1}').is_some_and(|(p, q)| t.0.starts_with(p) && t.0.ends_with(q)))),
        "ahead/behind/on-time label: {:?}",
        shown.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()
    );
    // changing song starts its own time but keeps the show running
    let next = h.ctx.input(|i| i.time) + 5.0;
    h.state_mut().step_song(1, next);
    h.run_steps(2);
    let a = h.state();
    assert_eq!(a.set_pos, 1);
    assert_eq!(a.desk.song_start, Some(next));
    assert_eq!(a.desk.show_start, Some(start));
    let after = a.stage_clock(next).unwrap();
    assert_eq!(after.elapsed, (next - start).round() as u32);
    assert_eq!(after.remaining, durations.iter().skip(1).flatten().copied().sum::<u32>());
}

#[test]
fn quick_jump_opens_the_setlist_finds_a_song_and_moves_the_stage() {
    let mut h = app();
    crate::i18n::set_language(h.state().lib.settings.language);
    h.set_size(vec2(430.0, 900.0));
    h.state_mut().go_home();
    h.run_steps(4);
    tap_text(&mut h, tr("Entrar em palco"));
    let si = h.state().active_set.expect("a set on stage");
    let ids = h.state().lib.sets[si].songs.clone();
    let second = ids[1];
    let second_title = song::parse(&h.state().lib.song(second).unwrap().text).meta.title;
    // the counter is the way into the setlist
    let counter = texts(&h).into_iter().find(|(t, _)| t.contains(tr("Ir para")) && t.contains(" / ")).expect("the position button").0;
    tap_text(&mut h, &counter);
    assert!(h.state().jump.open);
    assert!(texts(&h).iter().any(|t| t.0 == tr("Salto rápido")));
    // a search with no match says so
    h.state_mut().jump.query = "zzzzzz".into();
    h.run_steps(2);
    assert!(texts(&h).iter().any(|t| t.0 == tr("Sem resultados")));
    h.state_mut().jump.query = second_title.clone();
    h.run_steps(2);
    assert!(texts(&h).iter().any(|t| t.0 == second_title), "{:?}", texts(&h).iter().map(|t| t.0.as_str()).collect::<Vec<_>>());
    tap_text(&mut h, &second_title);
    let a = h.state();
    assert!(!a.jump.open);
    assert_eq!((a.set_pos, a.current), (1, Some(second)));
    assert!(a.desk.mode == desk::Mode::Live, "still on stage");
    // Esc / Back closes the list without leaving the stage
    let counter = texts(&h).into_iter().find(|(t, _)| t.contains(tr("Ir para")) && t.contains(" / ")).expect("the position button").0;
    tap_text(&mut h, &counter);
    assert!(h.state().jump.open);
    key(&mut h, Key::Escape);
    let a = h.state();
    assert!(!a.jump.open && a.desk.mode == desk::Mode::Live && !a.desk.exit);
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

#[test]
fn what_is_chosen_survives_closing_the_app() {
    let dir = std::env::temp_dir().join(format!("palco-reader-{}", crate::sync::new_uid()));
    std::fs::create_dir_all(&dir).unwrap();
    let start = |dir: &Path| -> App {
        let launch = Launch { data_dir: Some(dir.join("dados")), export_dir: Some(dir.join("copias")), login_file: None, screenshot: None, open: None, files: Vec::new(), unlocked: None };
        let mut h = Harness::builder().with_size(vec2(430.0, 900.0)).build_eframe(|cc| PalcoApp::new(cc, launch));
        h.run_steps(3);
        h
    };
    let mut h = start(&dir);
    h.state_mut().ask_language = false;
    let a = h.state_mut();
    a.lib.settings.language_chosen = true;
    let ids = a.lib.sets[0].songs.clone();
    a.active_set = Some(0);
    a.set_pos = 1;
    a.open_song(ids[1], 1.);
    a.set_current_transpose(3);
    a.set_song_zoom(1.4);
    a.edit_meta("Capo", "4");
    a.lib.settings.stage_mode = true;
    a.lib.settings.scroll_percentage = 0.5;
    a.dirty = true;
    h.run_steps(12);
    h.state_mut().save_before_leaving();
    drop(h);
    let h = start(&dir);
    let a = h.state();
    assert_eq!((a.current, a.active_set, a.set_pos), (Some(ids[1]), Some(0), 1), "the set goes on where it was");
    let s = a.current_song().unwrap();
    assert_eq!((a.song_transpose(&s), s.transpose, s.zoom, a.meta_of(&s).capo), (3, 0, Some(1.4), Some(4)));
    assert!(a.s().stage_mode && a.s().scroll_percentage == 0.5);
    drop(h);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "draws pictures to look at: PALCO_SHOTS=<folder>"]
fn screens_to_look_at() {
    let long = "Uma canção de título comprido\nBanda Exemplo e Convidados\nKey: F#m\nTempo: 120\nTime: 4/4\nCapo: 2\nDuration: 3:20\n\nPrimeira Parte Instrumental:\n[F#m] [G]\n\nVerso 1:\n[C]Uma noite de [G]verão, misericordiosamente\n{c: Devagar, com o baixo a entrar só na segunda vez e a guitarra a fechar}\n[Am]e a guitarra à es[F]pera\n\nRefrão:\n[C]Canta [G]comigo\n\nVerso 2:\n[Am]De[F]pois\n";
    for (w, hh, n) in [(360., 780., "phone"), (1280., 800., "desk")] {
        let mut h = Harness::builder().with_size(vec2(w, hh)).wgpu().build_eframe(|cc| PalcoApp::new(cc, Launch { data_dir: None, export_dir: None, login_file: None, screenshot: Some("unused.png".into()), open: None, files: Vec::new(), unlocked: None }));
        h.run_steps(3);
        open(&mut h, long);
        h.state_mut().lib.settings.capo_enabled = true;
        h.state_mut().lib.settings.show_clock = true;
        h.run_steps(4);
        shot(&mut h, &format!("{n}-scroll"));
        tap(&mut h, pos2(w / 2., hh / 2.));
        shot(&mut h, &format!("{n}-full"));
        h.run_steps(16);
        shot(&mut h, &format!("{n}-full-later"));
        h.state_mut().full_screen = false;
        h.state_mut().lib.settings.font_scale = 1.6;
        h.run_steps(4);
        shot(&mut h, &format!("{n}-big"));
        h.state_mut().lib.settings.font_scale = 1.0;
        h.state_mut().desk.mode = desk::Mode::Live;
        for p in 0..3 {
            h.state_mut().page = p;
            h.run_steps(8);
            shot(&mut h, &format!("{n}-live{p}"));
        }
        h.state_mut().desk.mode = desk::Mode::Read;
        for (p, s, k) in [(Panel::Style, 0, "style0"), (Panel::Style, 1, "style1"), (Panel::Style, 2, "style2"), (Panel::Playback, 0, "playback"), (Panel::Pedals, 0, "pedals"), (Panel::Flow, 0, "flow"), (Panel::Diagrams, 0, "diagrams"), (Panel::Utilities, 0, "utilities")] {
            if n == "phone" {
                h.set_size(vec2(w, 1700.));
            }
            h.state_mut().panel = Some(p);
            h.state_mut().style_tab = s;
            h.run_steps(6);
            shot(&mut h, &format!("{n}-{k}"));
        }
    }
}

// ------------------------------------------------ panels, bars and turning the device

#[test]
fn every_row_of_utilities_does_something() {
    let mut h = app();
    let rows = [
        ("Nova música", Panel::Editor), ("Nova música só com a letra (sem acordes)", Panel::LyricsOnly), ("Editar música atual", Panel::Editor), ("Importar da internet", Panel::WebImport),
        ("Ficheiros desta música (partitura, áudio)", Panel::Attachments), ("Importar texto", Panel::Import), ("Computador e tablet (sincronizar e controlar)", Panel::Sync),
        ("Ligar à banda (líder e seguidores)", Panel::Band), ("MIDI", Panel::Midi), ("Nuvem (WebDAV / Nextcloud)", Panel::Cloud), ("Procurar e substituir em todas as músicas", Panel::Replace),
        ("Mais tocadas / relatório CCLI", Panel::Usage), ("Perfis de definições (voz, guitarra…)", Panel::Profiles), ("Preferências de estilo", Panel::Style), ("Organizador", Panel::Organizer),
        ("Partilhar", Panel::Share), ("Reprodução", Panel::Playback), ("Gerador de notas", Panel::Tones), ("Diagramas de acordes", Panel::Diagrams), ("Ordem das secções (Flow)", Panel::Flow),
        ("Pedais", Panel::Pedals), ("Anotações", Panel::Annotations), ("Projetor (letra num ecrã ou TV)", Panel::Video), ("Restaurar cópia / importar ficheiros", Panel::Restore),
        ("Histórico de atuações", Panel::History), ("Reciclagem", Panel::Trash), ("Acerca", Panel::About),
    ];
    for (label, to) in rows {
        panel(&mut h, Panel::Utilities);
        tap_text(&mut h, tr(label));
        assert!(h.state().panel == Some(to), "{label} opens {:?}", h.state().panel);
    }
    type Get = fn(&library::Settings) -> bool;
    let switches: [(&str, Get); 10] = [
        ("Modo de pouca luz", |s| s.low_light), ("Barra de baixo (secções e posição)", |s| s.show_live_bar), ("Barra de acentos ao escrever (ç, ã, é…)", |s| s.accent_bar),
        ("Mostrar a música seguinte na barra de baixo", |s| s.show_next_song), ("Reabrir o alinhamento ao iniciar", |s| s.resume_set), ("Diagramas de acordes para canhotos", |s| s.left_handed),
        ("Ignorar \"The\" ao ordenar", |s| s.strip_the), ("Numerar músicas nos alinhamentos", |s| s.set_show_numbers), ("Cópia de segurança automática semanal", |s| s.auto_backup),
        ("Modo de pouca luz", |s| s.low_light),
    ];
    for (label, get) in switches {
        panel(&mut h, Panel::Utilities);
        let was = get(h.state().s());
        tap_text(&mut h, tr(label));
        assert_ne!(get(h.state().s()), was, "{label}");
    }
}

#[test]
fn the_metronome_does_what_its_panel_says() {
    let mut h = app();
    open(&mut h, "Amor\nAna\nTempo: 90\nTime: 3/4\n\n[G]la\n");
    assert_eq!((h.state().metro.bpm, h.state().metro.beats_per_bar), (90., 3));
    panel(&mut h, Panel::Playback);
    tap_beside(&mut h, "+", "BPM");
    assert_eq!(h.state().metro.bpm, 91.);
    tap_beside(&mut h, "6/8", "4/4"); // there is a drum rhythm of the same name
    assert_eq!(h.state().metro.beats_per_bar, 6);
    tap_text(&mut h, tr("Guardar BPM e compasso na música"));
    let m = song::parse(&text_of(&h)).meta;
    assert_eq!((m.tempo, m.time), (Some(91.), Some((6, 8))));
    // the tempo tapped
    let at = find(&h, tr("Marcar o ritmo")).unwrap().center();
    let mut times = Vec::new();
    for _ in 0..4 {
        times.push(time(&h));
        tap(&mut h, at);
    }
    assert_eq!(h.state().metro.bpm, (180. / (times[3] - times[0]) as f32).round());
    h.state_mut().panel = None;
    h.state_mut().lib.settings.metronome_timeout = 60;
    key(&mut h, Key::M);
    assert!(h.state().metro.running);
    let t0 = time(&h);
    while time(&h) - t0 < 61. {
        h.run_steps(10);
    }
    assert!(!h.state().metro.running, "stops by itself after a minute");
}

#[test]
fn the_bottom_bar_follows_the_set() {
    let mut h = app();
    let a = h.state_mut();
    let ids: Vec<u64> = ["Z", "Y", "X"].iter().map(|t| a.lib.add_song(format!("{t}\nAna\nKey: C\n\n{}", long().split_once("1:00\n\n").unwrap().1))).collect();
    let other = a.lib.add_song("Fora\nAna\n\nla\n".into());
    let si = a.lib.push_set("Concerto", false, ids.clone());
    a.active_set = Some(si);
    a.set_pos = 0;
    a.desk.mode = desk::Mode::Read;
    a.lib.settings.show_next_song = true;
    a.open_song(ids[0], 1.);
    for (w, wide) in [(360., false), (1280., true)] {
        h.set_size(vec2(w, 780.));
        h.run_steps(4);
        assert_eq!(find(&h, &crate::tf!("A seguir: {t}", t = "Y (C)")).is_some(), wide, "{w}");
        tap_text(&mut h, "›");
        assert_eq!((h.state().current, h.state().set_pos), (Some(ids[1]), 1));
        tap_text(&mut h, "‹");
        assert_eq!((h.state().current, h.state().set_pos), (Some(ids[0]), 0));
        // the button of a part goes there, in the long page and in pages
        for paged in [false, true] {
            h.state_mut().lib.settings.page_mode = paged;
            h.run_steps(4);
            tap_text(&mut h, "V2");
            h.run_steps(8);
            let v = find(&h, "Verso 2").unwrap();
            assert!(v.top() > 50. && v.bottom() < 700., "{w} {paged}: {v:?}");
            h.state_mut().page = 0;
            h.state_mut().set_scroll = Some(0.);
            h.run_steps(2);
        }
        h.state_mut().lib.settings.page_mode = false;
    }
    // a song from outside, and back to the set
    h.state_mut().pause_set();
    h.state_mut().open_song(other, 1.);
    h.run_steps(4);
    let back = texts(&h).into_iter().find(|t| t.0.contains("Concerto")).expect("the way back to the set").1;
    tap(&mut h, back.center());
    assert_eq!((h.state().active_set, h.state().current), (Some(si), Some(ids[0])));
}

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

#[test]
fn details_without_a_colon_or_in_meta_change_where_they_are() {
    for (line, after) in [("{capo 2}", "{capo 1}"), ("{meta: capo 2}", "{meta: capo 1}"), ("{meta capo: 2}", "{meta capo: 1}")] {
        let mut h = app();
        open(&mut h, &format!("{{title: Amor}}\n{line}\n\n[G]la la\n"));
        panel(&mut h, Panel::Style);
        tap_beside(&mut h, "−", &crate::tf!("Capo {capo}", capo = 2));
        assert_eq!(text_of(&h), format!("{{title: Amor}}\n{after}\n\n[G]la la\n"));
        tap_beside(&mut h, "−", &crate::tf!("Capo {capo}", capo = 1));
        assert_eq!(text_of(&h), "{title: Amor}\n\n[G]la la\n");
    }
    // the last label goes too
    let mut h = app();
    open(&mut h, "{title: Amor}\n{keywords a}\n\n[G]la\n");
    h.state_mut().edit_meta("Keywords", "");
    assert_eq!(text_of(&h), "{title: Amor}\n\n[G]la\n");
}

#[test]
fn what_is_sent_is_in_the_key_on_the_screen() {
    let mut h = app();
    let id = open(&mut h, "Amor\nAna\nKey: G\n\n[G]la\n");
    crate::i18n::set_language(crate::i18n::PORTUGUESE);
    let a = h.state_mut();
    a.lib.song_mut(id).unwrap().transpose = 2;
    let si = a.lib.push_set("Baile", false, vec![id]);
    let sent = |a: &PalcoApp| a.shared_text(&a.current_song().unwrap());
    let printed = |a: &PalcoApp, set| String::from_utf8_lossy(&std::fs::read(a.make_pdf(set).unwrap().1).unwrap()).into_owned();
    let dir = std::env::temp_dir().join(format!("palco-key-{}", crate::sync::new_uid()));
    a.files_dir = Some(dir.clone());
    assert!(sent(a).contains("[A]la"), "{}", sent(a));
    assert!(printed(a, None).contains("Tom: A"), "{}", printed(a, None));
    a.lib.settings.perform_transposition = false;
    assert_eq!(sent(a), "Amor\nAna\nKey: G\n\n[G]la\n");
    for set in [None, Some(si)] {
        let pdf = printed(a, set);
        assert!(pdf.contains("Tom: G") && !pdf.contains("Tom: A") && !pdf.contains("\\(A\\)"), "{pdf}");
    }
    // led by the band, the leader's key is on the screen whatever the switch says
    a.conn.lead_key = Some((id, a.lib.song(id).unwrap().text.clone(), 5));
    assert!(sent(a).contains("[C]la"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// The key each set plays the song in, and the song outside them.
fn keys(h: &mut App, id: u64) -> Vec<String> {
    let a = h.state_mut();
    let (set, pos) = (a.active_set, a.current);
    a.current = Some(id);
    let song = a.lib.song(id).unwrap().clone();
    let key = song::parse(&song.text).meta.key.unwrap();
    let holds: Vec<usize> = (0..a.lib.sets.len()).filter(|i| a.lib.sets[*i].songs.contains(&id)).collect();
    let mut out = Vec::new();
    for si in [None].into_iter().chain(holds.into_iter().map(Some)) {
        a.active_set = si;
        out.push(song::transpose_key(&key, a.song_transpose(&song), Enharmonic::Auto));
    }
    (a.active_set, a.current) = (set, pos);
    out
}

#[test]
fn writing_the_key_in_the_song_leaves_every_set_in_its_key() {
    let mut h = app();
    let id = open(&mut h, "Amor\nAna\nKey: C\n\n[C]la\n");
    let a = h.state_mut();
    a.lib.sets.clear();
    a.lib.song_mut(id).unwrap().transpose = 2;
    for (name, key) in [("Missa", Some(5)), ("Baile", None), ("Festa", Some(0))] {
        let si = a.lib.push_set(name, false, vec![id]);
        a.lib.sets[si].keys.extend(key.map(|k| (id, k)));
    }
    a.active_set = Some(0);
    assert_eq!(keys(&mut h, id), ["D", "F", "D", "C"]);
    panel(&mut h, Panel::Style);
    tap_text(&mut h, tr("Gravar na música"));
    assert!(text_of(&h).contains("Key: F\n\n[F]la"));
    assert_eq!(keys(&mut h, id), ["F", "F", "D", "C"]);
    // in a set that plays it as it is written there is nothing to write: the song keeps its key
    let a = h.state_mut();
    a.lib.song_mut(id).unwrap().transpose = 2;
    a.lib.sets[0].keys.insert(id, 0);
    let before = keys(&mut h, id);
    tap_text(&mut h, tr("Gravar na música"));
    assert_eq!(keys(&mut h, id), before);
}
