fn get_page(d: &mut Device, path: &str) -> Option<String> {
    use std::io::{Read, Write};
    let mut c = std::net::TcpStream::connect(("127.0.0.1", d.a().conn.ports.screen)).ok()?;
    c.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).ok()?;
    let mut s = String::new();
    c.read_to_string(&mut s).ok()?;
    Some(s)
}

fn lines(v: &serde_json::Value) -> Vec<String> {
    v["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_projector_shows_the_words_and_follows_the_stage() {
    let mut d = device(&[SONG, "Dois\n\noutra linha\n"]);
    d.a().panel = Some(Panel::Video);
    d.press("Ligar o projetor");
    let first = on_the_tv(&mut d).unwrap();
    assert_eq!((first["mode"].as_str(), lines(&first)), (Some("letra"), vec!["Um".to_string()]));
    d.press("Seguinte ›");
    assert_eq!(lines(&on_the_tv(&mut d).unwrap()), ["primeira linha", "segunda"]);
    // the third of three, drawn as one control without names
    let top = d.h.get_by_label(tr("O que se vê")).raw_bounds().unwrap();
    d.h.input_mut().events.extend(click(pos2(1280.0 - top.x0 as f32 - 40.0, top.y1 as f32 + 25.0)));
    d.h.run_steps(2);
    assert_eq!(on_the_tv(&mut d).unwrap()["mode"], "preto");
    d.press("Seguinte ›");
    assert_eq!(on_the_tv(&mut d).unwrap()["mode"], "letra", "the next slide lights it again");
    // stage mode: its section goes there
    d.a().panel = None;
    d.a().lib.settings.stage_mode = true;
    d.h.run_steps(3);
    d.a().turn_page(1, 1.0);
    d.h.run_steps(3);
    let v = on_the_tv(&mut d).unwrap();
    assert_eq!(lines(&v), ["terceira linha", "quarta"]);
    d.a().lib.settings.stage_mode = false;
    // off, and on again with the same words: the television, still open, shows them
    d.a().panel = Some(Panel::Video);
    d.a().present.idx = 0;
    d.h.run_steps(2);
    d.press("Desligar o projetor");
    assert!(on_the_tv(&mut d).is_none());
    d.press("Ligar o projetor");
    d.until("it is on", |a| a.present.gate.is_open());
    let again = on_the_tv(&mut d).unwrap();
    assert_eq!(lines(&again), ["Um"], "not a black screen");
    assert!(again["v"].as_u64() > v["v"].as_u64(), "the page only draws what is new");
    // the app opened again: the page left open on the television still follows
    d.press("Desligar o projetor");
    d.a().present = Default::default();
    std::thread::sleep(Duration::from_millis(30)); // no app opens faster
    d.press("Ligar o projetor");
    d.until("it is on", |a| a.present.gate.is_open());
    assert!(on_the_tv(&mut d).unwrap()["v"].as_u64() > again["v"].as_u64());
    d.press("Desligar o projetor");
}

/// The small control over the song, on a phone too, and the list of slides.
#[test]
fn the_projector_is_led_from_the_song() {
    let mut d = device(&[SONG]);
    d.h.set_size(vec2(360.0, 780.0));
    d.a().present.window = true;
    d.a().panel = None;
    d.h.run_steps(3);
    let bar = |d: &mut Device, id: &str| {
        let r = d.h.ctx.read_response(Id::new(id)).expect("drawn").rect;
        assert!(d.h.ctx.screen_rect().contains_rect(r), "{id} {r:?}");
        d.h.input_mut().events.extend(click(r.center()));
        d.h.run_steps(2);
    };
    bar(&mut d, "pb-next");
    bar(&mut d, "pb-next");
    assert_eq!(d.a().present.idx, 2);
    bar(&mut d, "pb-prev");
    assert_eq!(d.a().present.idx, 1);
    bar(&mut d, "pb-black");
    assert_eq!(d.a().present.mode, 2);
    // and nothing of the hidden slide goes out
    assert!(d.a().present.last.title.is_empty() && d.a().present.last.lines.is_empty());
    bar(&mut d, "pb-black");
    assert_eq!((d.a().present.mode, d.a().present.idx), (0, 1));
    d.h.set_size(vec2(360.0, 1600.0));
    d.a().panel = Some(Panel::Video);
    d.press_row("Slides desta música");
    assert_eq!(d.a().present.idx, 0);
}

#[test]
fn turning_the_projector_off_leaves_its_window_and_the_title_clear_of_the_bar() {
    let mut d = device(&[SONG]);
    d.a().panel = Some(Panel::Video);
    d.press("Ligar o projetor");
    d.a().present.window = true;
    d.a().panel = None;
    d.h.run_steps(3);
    // the bar has a strip of its own above the song, so it does not cover the title
    let strip = d.h.ctx.read_response(Id::new("present_strip")).expect("present strip").rect;
    let bar = d.h.ctx.memory(|m| m.area_rect(Id::new("present_bar"))).expect("present bar");
    assert!(strip.bottom() >= bar.bottom() - 1.0 && strip.top() <= bar.top() + 1.0, "{strip:?} {bar:?}");
    d.a().panel = Some(Panel::Video);
    d.h.run_steps(2);
    d.press("Desligar o projetor");
    assert!(!d.a().present.on);
    assert!(d.a().present.window, "the window on this computer stays");
    d.a().panel = None;
    d.h.run_steps(2);
    assert!(d.a().present_bar_visible());
}

#[test]
fn the_projector_page_speaks_the_persons_language() {
    let mut d = device(&[SONG]);
    d.a().panel = Some(Panel::Video);
    d.press("Ligar o projetor");
    let page = get_page(&mut d, "/").unwrap();
    assert!(page.contains("lang=\"en\"") && !page.contains("ecrã") && !page.contains("Projetor"));
    d.press("Desligar o projetor");
}

#[test]
fn the_slides_are_those_of_the_open_song() {
    let mut d = device(&[SONG, "Dois\n\noutra linha\n"]);
    d.a().panel = Some(Panel::Video);
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides.len(), 3);
    d.a().panel = None;
    let two = d.a().lib.songs[1].id;
    d.a().open_song(two, 1.0);
    d.a().panel = Some(Panel::Video);
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides.last().unwrap().lines, ["outra linha"]);
    // fewer lines each: another cut, the same place
    d.a().lib.songs[1].text = "Dois\n\na\nb\nc\nd\ne\nf\ng\nh\n".into();
    d.a().lib.settings.present_lines = 4;
    d.h.run_steps(2);
    d.a().present.idx = 2;
    d.a().lib.settings.present_lines = 2;
    d.h.run_steps(2);
    let p = &d.a().present;
    assert_eq!(p.slides[p.idx].lines, ["e", "f"]);
}

#[test]
fn the_slides_follow_the_order_only_when_asked() {
    let mut d = device(&["Um\nFlow: C V1\n\nVerse 1:\n[C]verso\n\nChorus:\n[F]coro\n"]);
    d.a().present.window = true; // no window opens in a test
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides[1].lines, ["coro"]);
    d.a().lib.settings.follow_flow = false;
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides[1].lines, ["verso"]);
}

// ------------------------------------------------------------ MIDI

const MIDI_HINT: &str = "Esta música tem mensagens MIDI. Para as enviar, ligue-as em Utilitários › MIDI.";

/// The app opened again, and nobody went to the MIDI screen.
fn opened(songs: &[&str], settings: impl Fn(&mut library::Settings)) -> Device {
    let mut d = device(songs);
    settings(&mut d.a().lib.settings);
    d.a().shot_mode = false;
    d.a().panel = None;
    d.a().desk.mode = desk::Mode::Read;
    d.h.run_steps(2);
    d
}

#[test]
fn a_songs_midi_lines_are_sent_when_it_opens() {
    let two = "Dois\nMIDI: PC5 CC7:100\nMIDI: F0 43 10 4C F7\nlinha\n";
    let mut d = opened(&["Um\n", two], |s| (s.midi_songs, s.midi_sysex) = (true, true));
    let id = d.a().lib.songs[1].id;
    d.a().open_song(id, 1.0);
    assert_eq!(d.a().conn.midi_sent, [vec![0xC0, 4], vec![0xB0, 7, 100], vec![0xF0, 0x43, 0x10, 0x4C, 0xF7]]);
    // the messages of the system are asked for apart
    let mut e = opened(&["Um\n", two], |s| s.midi_songs = true);
    let id = e.a().lib.songs[1].id;
    e.a().open_song(id, 1.0);
    assert_eq!(e.a().conn.midi_sent, [vec![0xC0, 4], vec![0xB0, 7, 100]]);
    // the first song with such a line, written after opening the app
    let mut e = opened(&["Um\n"], |s| s.midi_songs = true);
    assert!(!e.a().conn.midi_started);
    let new = e.a().lib.add_song("Novo\nMIDI: PC2\n".into());
    e.a().open_song(new, 1.0);
    assert_eq!(e.a().conn.midi_sent, [[0xC0, 1]]);
    // and the line is not on the page, nor on the projector
    let slides = present::song_slides(&d.a().lib.songs[1].text, false, 4);
    assert!(slides.iter().all(|s| s.lines.iter().all(|l| !l.contains("PC5"))), "{slides:?}");
}

#[test]
fn while_the_instruments_open_only_the_song_on_the_screen_waits() {
    let mut d = opened(&["Um\nMIDI: PC1\n", "Dois\nMIDI: PC2\n"], |s| s.midi_songs = true);
    let ids: Vec<u64> = d.a().lib.songs.iter().map(|s| s.id).collect();
    d.a().conn.midi_sent.clear();
    d.a().conn.midi_wait = Some(Default::default());
    d.a().open_song(ids[0], 1.0);
    d.a().open_song(ids[1], 1.0);
    assert!(d.a().conn.midi_sent.is_empty());
    d.a().midi_tick(1.0);
    assert_eq!(d.a().conn.midi_sent, [[0xC0, 1]]);
    assert!(d.a().conn.midi_wait.is_none());
}

/// A song may come from anybody, also from the leader of the band.
#[test]
fn a_song_sends_no_midi_unless_the_person_wants_it() {
    let mut d = opened(&["Um\n", "Dois\nMIDI: PC5\nMIDI: F0 43 F7\n"], |_| ());
    let ids: Vec<u64> = d.a().lib.songs.iter().map(|s| s.id).collect();
    d.a().open_song(ids[0], 1.0);
    assert!(d.a().toast.is_none());
    d.a().open_song(ids[1], 1.0);
    assert_eq!(d.a().toast.take().unwrap().0, tr(MIDI_HINT));
    let leader = connect::BandState { title: "Tres".into(), text: "Tres\nMIDI: PC9\n".into(), ..Default::default() };
    d.a().conn.take_songs = true;
    d.a().follow(leader, 2.0);
    assert_eq!(library::song_title(&d.a().current_song().unwrap()), "Tres");
    assert!(d.a().toast.is_none(), "said once");
    assert!(d.a().conn.midi_sent.is_empty() && !d.a().conn.midi_started);
    // a pedal already learned works as soon as the app opens, and sends nothing either
    let mut d = opened(&["Um\nMIDI: PC5\n"], |s| s.midi_next = Some(60));
    let id = d.a().lib.songs[0].id;
    d.a().open_song(id, 1.0);
    assert!(d.a().conn.midi_started && d.a().conn.midi_sent.is_empty());
}

#[test]
fn midi_is_allowed_on_each_device_by_its_person() {
    let mut d = device(&["Um\nMIDI: PC5\n"]);
    let (songs, system) = ("Enviar as mensagens MIDI das músicas", "Incluir mensagens de sistema (SysEx)");
    d.a().panel = Some(Panel::Midi);
    d.h.run_steps(2);
    assert!(d.h.query_by_label(tr(system)).is_none());
    d.a().lib.save_profile("antes");
    d.press(songs);
    d.press(system);
    let on = |s: &library::Settings| (s.midi_songs, s.midi_sysex);
    assert_eq!(on(&d.a().lib.settings), (true, true));
    // a profile changes neither, nor carries them
    d.a().lib.use_profile(0);
    assert_eq!(on(&d.a().lib.settings), (true, true));
    d.a().lib.save_profile("depois");
    assert_eq!(on(&d.a().lib.profiles[1].1), (false, false));
    // they do not leave the device, nor come from another one
    assert_eq!(on(&d.a().lib.without_secrets().settings), (false, false));
    let theirs = d.a().lib.clone();
    let mut other = Library::default();
    other.restore_from(theirs, Path::new("."));
    assert_eq!(on(&other.settings), (false, false));
    // switched off, the other one says nothing
    d.press(songs);
    assert!(!d.a().lib.settings.midi_songs);
    assert!(d.h.query_by_label(tr(system)).is_none());
}

#[test]
fn pedals_are_learned_and_turn_the_pages() {
    let long = format!("Um\n{}", "linha\n".repeat(200));
    let mut d = device(&[&long, "Vinte\n"]);
    d.a().panel = Some(Panel::Midi);
    d.h.run_steps(2);
    d.h.get_all_by_label(tr("Aprender")).next().unwrap().click();
    d.h.run_steps(2);
    d.a().on_midi(&[0xF8], 1.0); // the clock some keyboards send all the time
    d.a().on_midi(&[0xB0, 64, 0], 1.0);
    d.a().on_midi(&[0xB0, 64, 127], 1.0);
    assert_eq!(d.a().lib.settings.midi_next, Some(192));
    d.h.run_steps(2);
    d.h.get_all_by_label(tr("Aprender")).nth(1).unwrap().click();
    d.h.run_steps(2);
    d.a().on_midi(&[0x90, 60, 90], 1.0);
    assert_eq!(d.a().lib.settings.midi_prev, Some(60));
    d.a().panel = None;
    // pages
    d.h.run_steps(3);
    d.a().on_midi(&[0xB0, 64, 127], 2.0);
    d.a().on_midi(&[0xB0, 64, 0], 2.0);
    assert_eq!(d.a().page, 1);
    d.a().on_midi(&[0x90, 60, 90], 3.0);
    assert_eq!(d.a().page, 0);
    // one long page: down the song first, the next song only at its end
    let first = d.a().current;
    d.a().lib.settings.page_mode = false;
    d.h.run_steps(4);
    d.a().on_midi(&[0xB0, 64, 127], 4.0);
    d.h.run_steps(8);
    assert_eq!(d.a().current, first, "the rest of the song is not skipped");
    assert!(d.a().scroll_offset > 100.0);
    for n in 0..60 {
        d.a().on_midi(&[0xB0, 64, 127], 5.0 + n as f64);
        d.h.run_steps(4);
    }
    assert_ne!(d.a().current, first);
    // one pedal does one thing
    d.a().conn.midi_learn = crate::pedal::Action::Prev;
    d.a().on_midi(&[0xB0, 64, 127], 90.0);
    assert_eq!((d.a().lib.settings.midi_next, d.a().lib.settings.midi_prev), (None, Some(192)));
}

#[test]
fn a_learned_pedal_can_be_cleared() {
    let mut d = device(&["Um\n"]);
    d.a().lib.settings.midi_next = Some(192);
    d.a().lib.settings.midi_prev = Some(60);
    d.a().panel = Some(Panel::Midi);
    d.h.run_steps(3);
    let clears: Vec<_> = d.h.get_all_by_label(tr("Limpar")).collect();
    assert_eq!(clears.len(), 2);
    clears[0].click();
    d.h.run_steps(2);
    assert_eq!((d.a().lib.settings.midi_next, d.a().lib.settings.midi_prev), (None, Some(60)));
    d.h.get_all_by_label(tr("Limpar")).next().unwrap().click();
    d.h.run_steps(2);
    assert_eq!(d.a().lib.settings.midi_prev, None);
}

#[test]
fn the_midi_screen_sends_and_looks_again() {
    // (asked for by hand, without the switch; still nothing of the system)
    let mut d = device(&["Um\nMIDI: PC5 F0 43 F7\n"]);
    d.a().panel = Some(Panel::Midi);
    d.press("Enviar agora");
    assert_eq!(d.a().conn.midi_sent, [[0xC0, 4]]);
    d.a().lib.settings.midi_channel = 3;
    d.press("Procurar outra vez");
    d.press("Enviar agora");
    assert_eq!(d.a().conn.midi_sent[1], [0xC2, 4]);
}
