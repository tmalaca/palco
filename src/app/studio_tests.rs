    use super::*;

    fn pointer(h: &mut egui_kittest::Harness<'_, PalcoApp>, p: egui::Pos2, pressed: Option<bool>) {
        h.input_mut().events.push(Event::PointerMoved(p));
        if let Some(pressed) = pressed {
            h.input_mut().events.push(Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(1);
    }

    #[test]
    fn a_dragged_part_and_its_undo() {
        let mut h = crate::app::tests::app();
        h.state_mut().studio_example(false);
        h.run_steps(3);
        let parts = |h: &egui_kittest::Harness<'_, PalcoApp>| h.state().studio.result.as_ref().unwrap().sections.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>();
        let before = parts(&h);
        let band = h.state().studio.band_at.unwrap();
        // the verse's end, a quarter of the song later
        let at = |t: f32| pos2(band.left() + t / 40.0 * band.width(), band.center().y);
        pointer(&mut h, at(20.0), Some(true));
        for t in [22.0, 26.0, 30.0] {
            pointer(&mut h, at(t), None);
            // a pause longer than a step of typing: the harness counts 1/60 s a frame
            h.run_steps(80);
        }
        pointer(&mut h, at(30.0), Some(false));
        h.run_steps(2);
        assert_eq!(parts(&h), vec![(0.0, 8.0), (8.0, 30.0), (30.0, 40.0)]);
        h.input_mut().events.push(Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
        h.run_steps(2);
        assert_eq!(parts(&h), before, "one undo takes the whole drag back");
        assert!(!h.state().studio.parts_hist.can_undo());
    }

    #[test]
    fn a_finished_analysis_waits_for_its_song_before_another_recording() {
        let mut h = crate::app::tests::app();
        h.state_mut().studio_example(false);
        let other = std::env::temp_dir().join("outra.mp3");
        let chart = std::env::temp_dir().join(format!("palco-open-{}.cho", crate::sync::new_uid()));
        std::fs::write(&chart, "{title: Com a gravação}\n\n[C]la\n").unwrap();
        let songs = h.state().lib.songs.len();
        for file in [chart.clone(), other.clone()] {
            h.state_mut().to_open.push(file);
            h.run_steps(3);
        }
        assert!(h.state().studio.result.is_some() && h.state().studio.title == "Exemplo");
        h.state_mut().studio.open = false;
        h.run_steps(3);
        assert!(h.state().to_open.is_empty() && h.state().studio.path == Some(other));
        assert_eq!(h.state().lib.songs.len(), songs + 1, "the chart that waited too");
        std::fs::remove_file(chart).unwrap();
    }

    #[test]
    fn space_in_the_studio_leaves_the_song_behind_it_alone() {
        let mut h = crate::app::tests::app();
        h.state_mut().studio_example(false);
        h.state_mut().studio.path = None;
        h.state_mut().studio.result = None;
        h.run_steps(2);
        let before = h.state().current;
        for _ in 0..6 {
            for pressed in [true, false] {
                h.input_mut().events.push(Event::Key { key: Key::Space, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
                h.run_steps(1);
            }
            h.run_steps(20);
        }
        assert_eq!(h.state().current, before);
    }

    #[test]
    fn video_titles_lose_their_tags() {
        assert_eq!(names_from_file(Path::new("Artista_Exemplo_-_Cancao_Nova_Official_Video.m4a")), ("Cancao Nova".into(), "Artista Exemplo".into()));
        assert_eq!(names_from_file(Path::new("Artista - Canção (Videoclip Oficial).m4a")), ("Canção".into(), "Artista".into()));
        assert_eq!(names_from_file(Path::new("Banda - Tema [Lyric Video] (Ao Vivo).mp3")), ("Tema (Ao Vivo)".into(), "Banda".into()));
        assert_eq!(names_from_file(Path::new("Video Killed the Radio Star.mp3")).0, "Video Killed the Radio Star");
    }

    #[test]
    fn a_track_number_is_not_the_artist() {
        let names = |f: &str| names_from_file(Path::new(f));
        assert_eq!(names("01 - Canção.mp3"), ("Canção".into(), String::new()));
        assert_eq!(names("07 - Banda - Tema.mp3"), ("Tema".into(), "Banda".into()));
        assert_eq!(names("03. Tema.mp3").0, "Tema");
        assert_eq!(names("02 Tema.mp3").0, "Tema");
        // numbers that are the name
        assert_eq!(names("99 Luftballons.mp3").0, "99 Luftballons");
        assert_eq!(names("Banda - 1979.mp3"), ("1979".into(), "Banda".into()));
        assert_eq!(names("1979.mp3").0, "1979");
    }
