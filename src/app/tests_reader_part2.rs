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
    // every line can be told from the others
    let verses: String = (1..9).map(|v| format!("Verso {v}:\n[C]linha {v}.1\n{}\n", (2..6).map(|l| format!("linha {v}.{l}\n")).collect::<String>())).collect();
    let id = open(&mut h, &format!("Longa\nAna\nKey: C\n\n{verses}"));
    h.state_mut().lib.settings.page_mode = true;
    h.set_size(vec2(360., 780.));
    h.run_steps(4);
    let first = |h: &App| texts(h).into_iter().filter(|t| t.0.starts_with("linha ")).min_by(|a, b| a.1.top().total_cmp(&b.1.top())).expect("a line of the song").0;
    let shows = |h: &App, line: &str| texts(h).iter().any(|t| t.0 == line);
    // from every page, whether it starts with a section or in the middle of one
    let pages = h.state().page_count;
    assert!(pages > 2);
    for page in 1..pages {
        h.state_mut().page = page;
        h.run_steps(4);
        let line = first(&h);
        h.set_size(vec2(780., 360.));
        h.run_steps(4);
        assert!(shows(&h, &line), "{line}: page {} of {}", h.state().page, h.state().page_count);
        h.set_size(vec2(360., 780.));
        h.run_steps(4);
        assert!(shows(&h, &line), "{line}: and back");
    }
    // another size of text, and the stage
    let line = first(&h);
    h.state_mut().lib.song_mut(id).unwrap().zoom = Some(1.6);
    h.run_steps(4);
    assert!(shows(&h, &line));
    h.state_mut().lib.settings.stage_mode = true;
    h.run_steps(8);
    assert!(shows(&h, &line));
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
