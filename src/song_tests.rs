    use super::*;

    #[test]
    fn words_are_not_chords() {
        for w in ["Assim", "Duas", "Cama", "Ama", "Dama", "Fama", "Audion", "Cansada", "Adiado", "Gama", "Bossa", "G/", "C//"] {
            assert!(parse_chord(w).is_none(), "{w}");
        }
        for c in [
            "C", "Em", "F#m7", "Bbmaj7", "CM7", "Cma7", "Cmin7", "Cmi", "C7M", "C7M(9)", "A7(4)", "A7(13-)", "Bm7(b5)", "Bm7(5-)", "Dsus4", "Dsus", "D7sus4", "Gadd9", "G(add9)", "Cdim7",
            "C°", "Cø", "Caug", "C5+", "Cm(maj7)", "Cmmaj7", "C5(no3)", "D/F#", "Em7/B", "G6/9", "CΔ", "Eb7(#9)", "C7(9/13)", "Am7M", "A7/4", "D/9", "Em7/9", "A7(b9/13)", "C7(9/#11)", "G6/9/D", "Bº", "A#º7", "E7(13–)",
        ] {
            assert!(parse_chord(c).is_some(), "{c}");
        }
    }

    #[test]
    fn transpose_basic() {
        let o = ChordOpts { shift: 2, flats: Some(false), style: ChordStyle::Alpha, key_root: None, lowercase_minor: 0, decoration: 0 };
        assert_eq!(render_chord("G", &o), "A");
        assert_eq!(render_chord("D/F#", &o), "E/G#");
        assert_eq!(render_chord("Em7", &o), "F#m7");
        assert_eq!(render_chord("Cdom7", &o), "Ddom7");
        assert!(parse_chord("Adom").is_none());
    }

    #[test]
    fn numbers() {
        let sol = ChordOpts { shift: 0, flats: None, style: ChordStyle::Solfege, key_root: Some(7), lowercase_minor: 0, decoration: 0 };
        let scale = |language: usize| {
            crate::i18n::set_language(language);
            ["C", "D", "E", "F", "G", "A", "B"].map(|c| render_chord(c, &sol)).join(" ")
        };
        assert_eq!([0, 1, 2, 3].map(scale), ["Do Re Mi Fa Sol La Si", "Dó Ré Mi Fá Sol Lá Si", "Do Ré Mi Fa Sol La Si", "Do Re Mi Fa Sol La Si"]);
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        assert_eq!(render_chord("G7", &sol), "Sol7");
        assert_eq!(render_chord("Bb/F", &sol), "Sib/Fá");
        assert_eq!(render_chord("C#m", &sol), "Dó#m");
        let sol2 = ChordOpts { shift: 2, flats: Some(false), ..sol };
        assert_eq!(render_chord("G", &sol2), "Lá");
        let o = ChordOpts { shift: 0, flats: None, style: ChordStyle::Numeric, key_root: Some(7), lowercase_minor: 0, decoration: 0 };
        assert_eq!(render_chord("C", &o), "4");
        assert_eq!(render_chord("Em", &o), "6m");
        assert_eq!(render_chord("D/F#", &o), "5/7");
    }

    #[test]
    fn header() {
        let p = parse("Amazing Grace\nJohn Newton\nKey: G\nTempo: 68\nTime: 3/4\n\nVerse 1:\nA[G]mazing grace");
        assert_eq!(p.meta.title, "Amazing Grace");
        assert_eq!(p.meta.artist, "John Newton");
        assert_eq!(p.meta.key.as_deref(), Some("G"));
        assert_eq!(p.meta.time, Some((3, 4)));
        assert_eq!(p.sections(), vec!["Verse 1".to_string()]);
    }

    #[test]
    fn flat_keys() {
        assert_eq!(transpose_key("C", 5, Enharmonic::Auto), "F");
        assert_eq!(transpose_key("C", 10, Enharmonic::Auto), "Bb");
        assert_eq!(transpose_key("G", 2, Enharmonic::Auto), "A");
    }

    #[test]
    fn headings_without_a_colon_are_sections() {
        let p = parse("Canção\nAlguém\n\nRefrão\n[G]Linha um\n\n[Verse 2]\nLinha dois\n{c: Ponte}\nLinha três\n{c: Mais devagar aqui}\n(Refrão)\n[G] [C]");
        assert_eq!(p.meta.title, "Canção");
        assert_eq!(p.meta.artist, "Alguém");
        assert_eq!(p.sections(), vec!["Refrão", "Verse 2", "Ponte"]);
        assert!(p.blocks.iter().any(|b| matches!(b, Block::Comment(c) if c == "Mais devagar aqui")));
        // the title line is never taken as a section
        assert_eq!(parse("Intro\nletra").meta.title, "Intro");
        let q = parse("Título\n\nVerso 1\n[G]a\n\nrefrão 1\nb\n\nVerso 2\nc\n\nRefrão 2\nd\n\nPré-Refrão\ne");
        assert_eq!(q.sections(), vec!["Verso 1", "refrão 1", "Verso 2", "Refrão 2", "Pré-Refrão"]);
    }

    #[test]
    fn each_song_keeps_its_own_zoom() {
        let old: Song = serde_json::from_str(r#"{"id":1,"text":"T"}"#).unwrap();
        assert_eq!(old.zoom, None);
        let mut s = old.clone();
        s.zoom = Some(1.4);
        let back: Song = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.zoom, Some(1.4));
    }

    #[test]
    fn a_heading_over_a_staff_is_no_chord() {
        let p = parse("T\nA\n\n[Solo]\ne|--3--|\nB|--0--|\n\n[G] [Am]\ne|--3--|\n");
        assert!(p.blocks.iter().any(|b| matches!(b, Block::Section(n) if n == "Solo")));
        let over: Vec<usize> = p.blocks.iter().filter_map(|b| if let Block::Tab(t) = b { Some(t.chords.len()) } else { None }).collect();
        assert_eq!(over, [0, 2]);
    }
