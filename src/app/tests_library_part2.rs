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
    assert!(sees(&h, &next("Tres (C)")), "{:?}", texts(&h));
    h.state_mut().lib.settings.stage_mode = true;
    h.run_steps(3);
    assert!(sees(&h, &crate::tf!("A seguir: {t} (próxima música)", t = "Tres")), "{:?}", texts(&h));
    h.state_mut().lib.settings.stage_mode = false;
    h.run_steps(3);
    tap(&mut h, "›");
    assert_eq!(h.state().current, Some(ids[2]));
    assert!(sees(&h, &next("Quatro (C)")));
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
