    #[test]
    fn folders_order_and_band_sets() {
        let mut lib = Library::default();
        let a = lib.add_song("A\n".into());
        let b = lib.add_song("B\n".into());
        let c = lib.add_song("C\n".into());
        let mut f = SongSet::new_folder("Banda X");
        f.songs = vec![a, b, c];
        lib.sets.push(f);
        move_item(&mut lib.sets[0].songs, 2, 0);
        assert_eq!(lib.sets[0].songs, vec![c, a, b]);
        move_item(&mut lib.sets[0].songs, 0, 2);
        assert_eq!(lib.sets[0].songs, vec![a, b, c]);
        let mut s = SongSet::new("Concerto");
        s.parent = Some("Banda X".into());
        lib.sets.push(s);
        lib.sets[0].songs.retain(|x| *x != b);
        assert_eq!(lib.pick_pool(1), vec![a, c]);
        lib.rename_set(0, "Banda Y".into());
        assert_eq!(lib.sets[1].parent.as_deref(), Some("Banda Y"));
        lib.delete_song(a);
        assert_eq!(lib.sets[0].songs, vec![c]);
        lib.remove_set(0);
        assert_eq!(lib.sets[0].parent, None);
    }

    use super::*;

    #[test]
    fn each_set_keeps_its_own_key() {
        let mut lib = Library::default();
        let id = lib.add_song("Canção\nKey: C\n\n[C]Lá [G]lá\n".into());
        let a = lib.push_set("Missa", false, vec![id]);
        let b = lib.push_set("Concerto", false, vec![id]);
        lib.sets[a].keys.insert(id, 2); // D in one set
        lib.sets[b].keys.insert(id, -3); // A in the other
        lib.song_mut(id).unwrap().transpose = 5; // F elsewhere
        lib.write_transpose(id, 5, song::Enharmonic::Auto);
        let s = lib.song(id).unwrap();
        assert_eq!(s.transpose, 0);
        assert!(s.text.contains("Key: F") && s.text.contains("[F]"), "{}", s.text);
        // still D and A: 2 - 5 = -3 (F down to D), -3 - 5 = -8 → +4 (F up to A)
        assert_eq!(lib.sets[a].keys.get(&id), Some(&-3));
        assert_eq!(lib.sets[b].keys.get(&id), Some(&4));
    }

    #[test]
    fn saving_the_editor_keeps_what_a_sync_brought_meanwhile() {
        let mut lib = Library::default();
        let id = lib.add_song("Um\n".into());
        let uid = lib.songs[0].uid.clone();
        lib.songs[0].text = "Um\ndo outro aparelho\n".into();
        assert_eq!(lib.save_edit(id, &uid, "Um\n", "Um\ndaqui\n".into()), id);
        assert_eq!(lib.songs[0].text, "Um\ndaqui\n");
        assert_eq!(lib.trash[0].song.text, "Um\ndo outro aparelho\n");
        // the usual case leaves nothing in the bin
        lib.save_edit(id, &uid, "Um\ndaqui\n", "Um\nfim\n".into());
        assert_eq!(lib.trash.len(), 1);
        // the library was replaced: the same id is another song now
        lib.songs[0] = Song { uid: "outra".into(), text: "Outra\n".into(), ..lib.songs[0].clone() };
        lib.save_edit(id, &uid, "Um\nfim\n", "Um\nnova\n".into());
        assert_eq!(lib.songs.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Outra\n", "Um\nnova\n"]);
    }

    #[test]
    fn undoing_a_replace_leaves_songs_changed_since() {
        let mut lib = Library::default();
        lib.add_song("graça\n".into());
        lib.add_song("graça e paz\n".into());
        let done: Vec<_> = lib.songs.iter().map(|s| (s.uid.clone(), s.text.replace("graça", "grace"), s.text.clone())).collect();
        lib.songs[1].text = "do outro aparelho\n".into();
        lib.undo_replace(done);
        assert_eq!(lib.songs[0].text, "grace\n");
        assert_eq!(lib.songs[1].text, "do outro aparelho\n");
    }

    #[test]
    fn a_corrected_file_with_the_same_name_is_another_file() {
        let d = std::env::temp_dir().join(format!("palco-test-attach-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        let mut lib = Library::default();
        let id = lib.add_song("Um\n".into());
        for text in ["velha", "nova"] {
            let src = d.join("pauta.pdf");
            std::fs::write(&src, text).unwrap();
            lib.attach(id, &src, &d.join("anexos")).unwrap();
        }
        let f = &lib.songs[0].files;
        assert_ne!(crate::sync::file_name(&f[0].path), crate::sync::file_name(&f[1].path));
        assert!(f.iter().all(|f| f.name == "pauta.pdf" && f.path.ends_with("-pauta.pdf")));
    }

    #[test]
    fn the_login_in_the_address_is_a_secret_too() {
        let mut lib = Library::default();
        lib.settings.cloud_url = "https://eu:SEGREDO@nuvem.pt/a/".into();
        assert!(lib.has_secrets() && !lib.without_secrets().has_secrets());
        assert_eq!(lib.without_secrets().settings.cloud_url, "https://nuvem.pt/a/");
    }

    #[test]
    fn dates() {
        use chrono::TimeZone;
        let t = chrono::Local.with_ymd_and_hms(2025, 12, 19, 13, 13, 20).unwrap().timestamp() as u64;
        assert_eq!(civil(t), (2025, 12, 19, 13, 13));
        assert_eq!(format_date_time(t), "19/12/2025 13:13");
    }

    #[test]
    fn trash_and_restore() {
        let mut lib = Library::seeded();
        let id = lib.songs[1].id;
        let n = lib.songs.len();
        lib.delete_song(id);
        assert_eq!(lib.songs.len(), n - 1);
        assert!(lib.sets.iter().all(|s| !s.songs.contains(&id)));
        assert_eq!(lib.restore_song(0), Some(id));
        assert_eq!(lib.songs.len(), n);
        assert!(lib.trash.is_empty());
    }

    #[test]
    fn sort_shuffle_placeholder_duration_groups() {
        let mut lib = Library::default();
        let c = lib.add_song("Cedo\nBanda B\nKey: G\nDuration: 3:00\n".into());
        let a = lib.add_song("Amor\nBanda A\nKey: D\nDuration: 4:30\n".into());
        let b = lib.add_song("Brisa\nbanda a\nKey: G\n".into());
        let mut s = SongSet::new("Concerto");
        s.songs = vec![c, a, b];
        lib.sets.push(s);
        let old = lib.sort_set(0, SetSort::Title, 0).unwrap();
        assert_eq!(old, vec![c, a, b]);
        assert_eq!(lib.sets[0].songs, vec![a, b, c]);
        lib.sort_set(0, SetSort::Key, 0);
        assert_eq!(lib.sets[0].songs, vec![a, b, c]);
        lib.sort_set(0, SetSort::Shuffle, 12345);
        let mut sh = lib.sets[0].songs.clone();
        sh.sort();
        assert_eq!(sh, {
            let mut v = vec![a, b, c];
            v.sort();
            v
        });
        assert_eq!(lib.set_duration(0), (450, 1));
        let p = lib.add_placeholder(0, "  Música nova ").unwrap();
        assert_eq!(*lib.sets[0].songs.last().unwrap(), p);
        let m = song::parse(&lib.song(p).unwrap().text).meta;
        assert_eq!(m.title, "Música nova");
        assert_eq!(m.artist, PLACEHOLDER_ARTIST);
        assert!(lib.add_placeholder(0, "   ").is_none());
        let g = lib.groups();
        // "Banda A" and "banda a" are one artist; the placeholder is not one
        assert_eq!(g.artists, vec![("Banda A".to_string(), 2), ("Banda B".to_string(), 1)]);
        assert_eq!(g.keys, vec![("D".to_string(), 1), ("G".to_string(), 2)]);
    }

    #[test]
    fn profiles_keep_login() {
        let mut lib = Library::default();
        lib.settings.font_scale = 1.5;
        lib.save_profile("Voz");
        lib.settings.font_scale = 1.0;
        lib.settings.cloud_user = "eu".into();
        lib.save_profile("Guitarra");
        assert_eq!(lib.profiles.len(), 2);
        lib.use_profile(0);
        assert_eq!(lib.settings.font_scale, 1.5);
        assert_eq!(lib.settings.cloud_user, "eu", "login kept");
        assert!(lib.profiles.iter().all(|p| p.1.cloud_user.is_empty()), "login not copied into profiles");
        lib.save_profile("Voz");
        assert_eq!(lib.profiles.len(), 2, "same name replaces");
    }

    #[test]
    fn usage_counts_days_most_first() {
        let mut lib = Library::default();
        let a = lib.add_song("Um\nCCLI: 123\n".into());
        let b = lib.add_song("Dois\n".into());
        let day = 86_400;
        for (id, at) in [(a, 10 * day), (a, 10 * day + 60), (a, 12 * day), (b, 11 * day), (b, 2 * day)] {
            lib.history.push(HistoryEntry { song: id, title: String::new(), at, set: None });
        }
        let r = lib.usage_report(5 * day);
        assert_eq!(r[0].0, a);
        assert_eq!(r[0].2, "123");
        assert_eq!(r[0].3, 2, "same day counts once");
        assert_eq!(r[1].3, 1, "older play left out");
    }

    #[test]
    fn tags_stars_duplicates_and_set_details() {
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        let mut lib = Library::default();
        let a = lib.add_song("Alfa\nBanda\nKey: C\nKeywords: Louvor, lento\nDuration: 2:00\n".into());
        let b = lib.add_song("Beta\nBanda\nTags: louvor; Rápido\n".into());
        let c = lib.add_song("Gama\nBanda\n".into());
        lib.song_mut(a).unwrap().rating = 4;
        lib.song_mut(b).unwrap().rating = 2;
        let g = lib.groups();
        assert_eq!(g.tags, vec![("lento".to_string(), 1), ("Louvor".to_string(), 2), ("Rápido".to_string(), 1)]);
        assert_eq!(g.untagged, 1);
        assert_eq!(g.stars[1], 2);
        assert_eq!(g.stars[3], 1);
        assert_eq!(g.stars[5], 0);
        let d = lib.duplicate_song(a).unwrap();
        let dm = song::parse(&lib.song(d).unwrap().text).meta;
        assert_eq!(dm.title, "Alfa (cópia)");
        assert_eq!(lib.song(d).unwrap().rating, 4);
        let mut s = SongSet::new("Festa");
        s.songs = vec![a, c];
        s.date = "2027-01-09".into();
        s.notes = "Levar capo".into();
        s.keys.insert(a, 2);
        lib.sets.push(s);
        let mut p = SongSet::new("Ensaio");
        p.pinned = true;
        lib.sets.push(p);
        lib.sets.push(SongSet::new("Sem data"));
        assert_eq!(lib.set_order(false), vec![1, 0, 2]);
        let t = lib.set_overview(0);
        assert!(t.starts_with("Festa — 2027-01-09"), "{t}");
        assert!(t.contains("1. Alfa — Banda (D) 2:00"), "{t}");
        assert!(t.contains("2. Gama — Banda"), "{t}");
        assert!(t.contains("Notas: Levar capo"), "{t}");
        let i = lib.duplicate_set(0).unwrap();
        assert_eq!(lib.sets[i].name, "Festa (cópia)");
        assert_eq!(lib.sets[i].keys.get(&a), Some(&2));
        // set keys survive saving
        let json = serde_json::to_string(&lib).unwrap();
        let back: Library = serde_json::from_str(&json).unwrap();
        assert_eq!(back.sets[0].keys.get(&a), Some(&2));
    }

    #[test]
    fn attaching_a_copy_leaves_the_original_and_takes_any_title() {
        let d = std::env::temp_dir().join(format!("palco-test-copy-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        let take = d.join("take.wav");
        std::fs::write(&take, "som").unwrap();
        let mut lib = Library::default();
        let id = lib.add_song("Uma".into());
        lib.attach_copy(id, &take, &format!("AC/DC (ao vivo){}", " x".repeat(200)), &d.join("anexos")).unwrap();
        assert!(lib.songs[0].files[0].name.starts_with("AC_DC (ao vivo)"));
        assert!(take.exists());
        assert_eq!(std::fs::read(&lib.songs[0].files[0].path).unwrap(), b"som");
        std::fs::remove_dir_all(&d).unwrap();
    }
