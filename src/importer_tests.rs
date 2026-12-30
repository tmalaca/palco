    use super::*;
    use std::io::Write;

    pub(super) fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (n, t) in files {
                z.start_file(*n, opt).unwrap();
                z.write_all(t.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn untitled_file_takes_its_name() {
        let title = |file: &str, text: &str| crate::song::parse(&from_bytes(file, text.as_bytes()).songs[0]).meta.title;
        assert_eq!(title("As_Rosas.txt", "[C]Olá [G]mundo\n"), "As Rosas");
        assert_eq!(title("outro.cho", "{title: Certo}\n[C]Olá\n"), "Certo");
        assert_ne!(title("1000023.txt", "[C]Olá [G]mundo\n"), "1000023");
    }

    #[test]
    fn songbookpro_package_gives_songs_and_sets() {
        let data = r#"1.0
{"songs":[
 {"Id":11,"name":"Hino A","author":"Autor A","key":"G","Capo":2,"tempo":"80","timeSig":"3/4","content":"{c: Intro}\n[G]Santo, [D]santo\n"},
 {"Id":12,"name":"Hino B","author":"","subTitle":"Trad.","key":3,"content":"[C]Glória\n","Deleted":false},
 {"Id":13,"name":"Apagado","content":"x","Deleted":true}
],
"sets":[{"name":"Domingo","contents":[{"SongId":12},{"SongId":11}]}],
"folders":[{"name":"Coro","songs":[11]}]}"#;
        let imp = from_bytes("Backup.sbpbackup", &zip_of(&[("dataFile.txt", data), ("dataFile.hash", "x")]));
        assert_eq!(imp.songs.len(), 2, "{imp:#?}");
        let a = crate::song::parse(&imp.songs[0]);
        assert_eq!((a.meta.title.as_str(), a.meta.artist.as_str()), ("Hino A", "Autor A"));
        assert_eq!(a.meta.key.as_deref(), Some("G"));
        assert_eq!(a.meta.capo, Some(2));
        assert_eq!(a.meta.time, Some((3, 4)));
        assert!(imp.songs[0].contains("[G]Santo, [D]santo"));
        let b = crate::song::parse(&imp.songs[1]);
        assert_eq!(b.meta.artist, "Trad.");
        assert_eq!(b.meta.key.as_deref(), Some("C"), "key 3 = C (semitones above A)");
        assert_eq!(imp.sets, vec![("Domingo".to_string(), false, vec![1, 0]), ("Coro".to_string(), true, vec![0])]);
    }

    #[test]
    fn songbookpro_sets_as_a_link_table() {
        let data = r#"{"data":{"songs":[{"Id":"a","name":"Um","content":"[C]x"},{"Id":"b","name":"Dois","content":"[G]y"}],
            "sets":[{"Id":7,"name":"Missa"}],
            "setSongs":[{"SetId":7,"SongId":"a","Order":2},{"SetId":7,"SongId":"b","Order":1}]}}"#;
        let imp = from_text(data);
        assert_eq!(imp.songs.len(), 2);
        assert_eq!(imp.sets, vec![("Missa".to_string(), false, vec![1, 0])]);
    }

    #[test]
    fn songbookpro_real_layout() {
        // the layout of a SongbookPro 26 backup, with made-up songs
        let data = r#"1.0
{"songs":[
 {"Id":4,"author":"Banda A","Capo":0,"content":"Intro\n\n[Bm]   Ah [D]ah\n\nPrimeira Parte\n\nUma [Em7]linha\n\nRefrão\n\n[G]Canta","key":5,"KeyShift":11,"name":"Canção Um","subTitle":"","Deleted":false,"timeSig":"","TempoInt":96,"_tags":"[\"rock\"]","NotesText":"Entrar devagar","_folders":"[2]","Duration":200},
 {"Id":6,"author":"Banda B","Capo":2,"content":"{c: Verse}\n[C]Dó ré [G]mi","key":3,"KeyShift":0,"name":"Canção Dois","subTitle":"","Deleted":false,"timeSig":"","TempoInt":0,"_tags":"[]","NotesText":"","_folders":"[]","Duration":0},
 {"Id":7,"author":"","Capo":0,"content":"[D]x","key":0,"KeyShift":0,"name":"Sem Tom","subTitle":"(Medley)","Deleted":false,"timeSig":"","TempoInt":0,"_tags":"[]","NotesText":"","_folders":"[2,6]","Duration":0}
],
"sets":[{"details":{"Id":28,"name":"Concerto","Deleted":0},"contents":[
  {"Id":786,"Order":1,"SetId":28,"SongId":4,"keyOfset":2,"Deleted":0,"ItemType":1},
  {"Id":785,"Order":0,"SetId":28,"SongId":6,"keyOfset":0,"Deleted":0,"ItemType":1},
  {"Id":787,"Order":2,"SetId":28,"SongId":99,"keyOfset":0,"Deleted":0,"ItemType":1}]}],
"folders":[{"Id":2,"Name":"Banda","Order":0,"Deleted":0},{"Id":6,"Name":"Outra","Order":0,"Deleted":0}]}"#;
        let imp = songbookpro_json(data).unwrap();
        assert_eq!(imp.songs.len(), 3);
        let a = crate::song::parse(&imp.songs[0]);
        assert_eq!(a.meta.key.as_deref(), Some("Bm"), "key 5 with a Bm first chord");
        assert!(imp.songs[0].contains("Intro:") && imp.songs[0].contains("Primeira Parte:") && imp.songs[0].contains("Refrão:"), "{}", imp.songs[0]);
        assert!(imp.songs[1].contains("Verse:") && !imp.songs[1].contains("{c"), "{}", imp.songs[1]);
        assert!(imp.songs[0].contains("Tempo: 96") && imp.songs[0].contains("Keywords: rock") && imp.songs[0].contains("Duration: 3:20"));
        assert_eq!(crate::song::parse(&imp.songs[1]).meta.key.as_deref(), Some("C"));
        assert_eq!(crate::song::parse(&imp.songs[2]).meta.key, None, "0 that doesn't match: unset");
        assert_eq!(crate::song::parse(&imp.songs[2]).meta.artist, "(Medley)");
        assert_eq!(imp.shifts, vec![(0, -1)]);
        assert_eq!(imp.notes, vec![(0, "Entrar devagar".to_string())]);
        assert_eq!(imp.sets, vec![("Concerto".to_string(), false, vec![1, 0]), ("Banda".to_string(), true, vec![0, 2]), ("Outra".to_string(), true, vec![2])]);
        assert_eq!(imp.set_keys, vec![(0, 0, 2)]);
        // into a library: transpose, notes and the set's key
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        let mut lib = crate::library::Library::default();
        let (ids, sets) = lib.add_imported(imp);
        assert_eq!(sets, 3);
        assert_eq!(lib.song(ids[0]).unwrap().transpose, -1);
        assert_eq!(lib.song(ids[0]).unwrap().notes, "Entrar devagar");
        let set = lib.sets.iter().find(|s| s.name == "Concerto").unwrap();
        assert_eq!(set.keys.get(&ids[0]), Some(&2));
    }

    /// A ZIP of ZIPs cannot unpack more than one alone, nor go on for ever.
    #[test]
    fn packages_inside_packages_share_one_limit() {
        let song = |t: &str| format!("{{t: {t}}}\n{}", "la la\n".repeat(2000));
        let pack = |files: &[(&str, &[u8])]| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (n, data) in files {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        let one = |t: &str| pack(&[("a.cho", song(t).as_bytes())]);
        let all = pack(&[("1.zip", &one("Um")), ("2.zip", &one("Dois")), ("3.zip", &one("Três"))]);
        assert_eq!(from_zip(&all).songs.len(), 3);
        // room for two of them (each about 12 KB, and its own ZIP)
        let mut left = 30_000;
        assert_eq!(unzip(&all, &mut left, 2).songs.len(), 2);
        assert!(left < 6_000, "{left}");
        // a file that says it is small is still counted by what it has
        let mut lying = one("Um");
        let at = lying.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        lying[at + 24..at + 28].copy_from_slice(&10u32.to_le_bytes());
        let mut left = 5_000;
        assert_eq!((unzip(&lying, &mut left, 2).songs.len(), left), (0, 0));
        // two packages deep, and no more
        let two = pack(&[("b.zip", &pack(&[("a.zip", &one("Um"))]))]);
        assert_eq!(from_zip(&two).songs.len(), 1);
        assert_eq!(from_zip(&pack(&[("c.zip", &two)])).songs.len(), 0);
    }

    /// `PALCO_SBP=backup.sbpbackup cargo test --lib real_songbookpro -- --ignored --nocapture`
    /// An OnSong library database like the app's own (2026.4 schema, the columns used).
    pub(super) fn onsong_db() -> Vec<u8> {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE Song (ID TEXT PRIMARY KEY, title TEXT, byline TEXT, content TEXT, key TEXT, transposedKey TEXT,
                capo INTEGER, tempo REAL, transpose INTEGER, deleted INTEGER, loaned INTEGER, usefile INTEGER, filepath TEXT, notes TEXT);
             CREATE TABLE SongSet (ID TEXT PRIMARY KEY, title TEXT, archived INTEGER, orderIndex INTEGER);
             CREATE TABLE SongSetItem (setID TEXT, songID TEXT, orderIndex INTEGER, transpose TEXT, transposedKey TEXT);
             CREATE TABLE OSBook (ID TEXT PRIMARY KEY, name TEXT, deleted INTEGER);
             CREATE TABLE OSBookSong (ID TEXT PRIMARY KEY, bookID TEXT, songID TEXT);
             INSERT INTO Song VALUES ('a', 'Hino A', 'Autor A', 'Hino A\nAutor A\nKey: G\n\nVerso 1:\n[G]Santo, [D]santo\n', 'G', 'G', 0, 80, 0, 0, 0, 0, NULL, '{}');
             INSERT INTO Song VALUES ('b', 'Hino B', 'Trad.', '[C]Glória\n', 'C', 'C', 2, 96.0, 2, 0, 0, 0, NULL, '{}');
             INSERT INTO Song VALUES ('c', 'Do ficheiro', '', '', NULL, NULL, NULL, NULL, 0, 0, 0, 1, 'Songs/do_ficheiro/Do ficheiro.onsong', NULL);
             INSERT INTO Song VALUES ('d', 'No lixo', '', 'x', NULL, NULL, NULL, NULL, 0, 1, 0, 0, NULL, NULL);
             INSERT INTO Song VALUES ('t', 'Modelo', '', 'Modelo\n', NULL, NULL, NULL, NULL, 0, 0, 3, 0, NULL, NULL);
             INSERT INTO SongSet VALUES ('s2', 'Ensaio', 0, 1);
             INSERT INTO SongSet VALUES ('s1', 'Domingo', NULL, 0);
             INSERT INTO SongSetItem VALUES ('s1', 'c', 2, '', NULL);
             INSERT INTO SongSetItem VALUES ('s1', 'b', 0, '', NULL);
             INSERT INTO SongSetItem VALUES ('s1', 'a', 1, '', 'A');
             INSERT INTO SongSetItem VALUES ('s1', 'd', 3, '', NULL);
             INSERT INTO SongSetItem VALUES ('s2', 'a', 0, '-2', NULL);
             INSERT INTO OSBook VALUES ('k', 'Coro', 0);
             INSERT INTO OSBookSong VALUES ('x', 'k', 'b');",
        )
        .unwrap();
        c.serialize("main").unwrap().to_vec()
    }

    #[test]
    fn onsong_backup_gives_songs_and_sets() {
        let db = onsong_db();
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default();
            z.start_file("OnSong.sqlite3", opt).unwrap();
            z.write_all(&db).unwrap();
            z.start_file("Songs/do_ficheiro/Do ficheiro.onsong", opt).unwrap();
            z.write_all("Do ficheiro\nAutor C\n\n[E]Linha\n".as_bytes()).unwrap();
            // the copy of a song's text OnSong keeps beside the database is not a second song
            z.start_file("Songs/hino_a/Hino A.onsong", opt).unwrap();
            z.write_all("Hino A\n\n[G]Santo\n".as_bytes()).unwrap();
            z.start_file("OnSong.preferences", opt).unwrap();
            z.write_all(b"<plist/>").unwrap();
            z.finish().unwrap();
        }
        let all = buf.into_inner();
        // what does not fit is said, not passed over; room is ten times what other packages get
        let mut left = (db.len() as u64 + 10) / 10;
        let short = unzip(&all, &mut left, DEEPEST);
        assert_eq!((short.songs.len(), short.left_out, short.songs[2].contains("Linha")), (3, 1, false));
        assert_eq!(unzip(&all, &mut (db.len() as u64 / 10 + 100), DEEPEST).left_out, 0);
        // but not to packages inside another
        assert!(unzip(&all, &mut (db.len() as u64 / 10 + 100), 1).songs.len() < 3);
        let imp = from_bytes("Library.backup", &all);
        assert_eq!(imp.left_out, 0);
        assert_eq!(imp.songs.len(), 3, "{imp:#?}");
        let titles: Vec<String> = imp.songs.iter().map(|t| crate::song::parse(t).meta.title).collect();
        assert_eq!(titles, ["Hino A", "Hino B", "Do ficheiro"]);
        // a song without its title in the text gets it, with the artist, capo and tempo
        let b = crate::song::parse(&imp.songs[1]);
        assert_eq!((b.meta.artist.as_str(), b.meta.capo), ("Trad.", Some(2)));
        assert!(imp.songs[1].contains("[C]Glória"));
        assert!(imp.songs[2].contains("[E]Linha"));
        assert_eq!(imp.shifts, vec![(1, 2)]);
        // sets in their order, songs in theirs; the key of a song in a set
        assert_eq!(imp.sets, vec![("Domingo".to_string(), false, vec![1, 0, 2]), ("Ensaio".to_string(), false, vec![0]), ("Coro".to_string(), true, vec![1])]);
        assert_eq!(imp.set_keys, vec![(0, 0, 2), (1, 0, -2)]);
    }

    /// A database from anybody: a table that is a query without end is not asked.
    #[test]
    fn an_onsong_database_that_never_ends_is_refused() {
        let made = |sql: &str| {
            let mut c = rusqlite::Connection::open_in_memory().unwrap();
            c.execute_batch(sql).unwrap();
            c.serialize("main").unwrap().to_vec()
        };
        let songs = |db: Vec<u8>| onsong_database(db, &mut |_| None).map_or(0, |i| i.songs.len());
        let t = std::time::Instant::now();
        assert_eq!(songs(made("CREATE VIEW Song AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i AS ID, 'x' AS title, 'la' AS content FROM n;")), 0);
        assert!(t.elapsed().as_secs_f32() < 2.0, "{:?}", t.elapsed());
        // and one that takes too long is cut, which is said
        let many = made("CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 20000) INSERT INTO Song SELECT i, 'x' || i, 'la' FROM n;");
        let short = onsong_within(std::time::Duration::ZERO, many.clone(), &mut |_| None).unwrap();
        assert!(short.cut && short.songs.len() < 20_000);
        let whole = onsong_database(many, &mut |_| None).unwrap();
        assert!(!whole.cut && whole.songs.len() == 20_000);
        assert_eq!(songs(made("CREATE TABLE song (ID TEXT, title TEXT, content TEXT); INSERT INTO song VALUES ('a', 'Um', 'la');")), 1);
    }

    /// Small files from anybody that used to hold the app or its memory.
    #[test]
    fn hostile_onsong_databases_are_read_at_once() {
        let made = |sql: &str| {
            let mut c = rusqlite::Connection::open_in_memory().unwrap();
            c.execute_batch(sql).unwrap();
            c.serialize("main").unwrap().to_vec()
        };
        let many = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 5000)";
        let t = std::time::Instant::now();
        // hundreds of sets that say they are the same one, and items of the last song
        let db = made(&format!(
            "CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); {many} INSERT INTO Song SELECT i, 'x', 'la' FROM n;
             CREATE TABLE SongSet (ID TEXT, title TEXT); {many} INSERT INTO SongSet SELECT 's', 'x' FROM n LIMIT 300;
             CREATE TABLE SongSetItem (setID TEXT, songID TEXT); {many} INSERT INTO SongSetItem SELECT 's', '5000' FROM n;"
        ));
        let imp = onsong_database(db, &mut |_| None).unwrap();
        assert_eq!((imp.sets.len(), imp.sets.iter().map(|s| s.2.len()).sum::<usize>()), (300, 5000));
        // a table of another kind, however it is written
        let db = made("CREATE TABLE v (ID TEXT, title TEXT, content TEXT); CREATE  VIRTUAL TABLE Song USING fts5(ID, title, content, content='v', content_rowid='rowid'); INSERT INTO v VALUES ('a', 'Um', 'la');");
        assert!(onsong_database(db, &mut |_| None).unwrap().songs.is_empty());
        assert!(t.elapsed().as_secs_f32() < 4.0, "{:?}", t.elapsed());
        // the same big file for many songs
        let db = made("CREATE TABLE Song (ID TEXT, title TEXT, usefile INTEGER, filepath TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 12) INSERT INTO Song SELECT i, 'x', 1, 'Songs/a.txt' FROM n;");
        let imp = onsong_database(db, &mut |_| Some(vec![b'a'; 30 << 20])).unwrap();
        assert_eq!((imp.songs.len(), imp.left_out), (12, 9));
    }

    /// Views nobody asks for, each reading the one before twice.
    #[test]
    fn an_onsong_database_full_of_views_does_not_hold_the_app() {
        let views: String = (1..=16).map(|i| format!("CREATE VIEW v{i} AS SELECT a.x FROM v{0} a, v{0} b;", i - 1)).collect();
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(&format!("CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); INSERT INTO Song VALUES ('a', 'Um', 'la'); CREATE TABLE v0 (x); {views}")).unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let t = std::time::Instant::now();
        assert_eq!(onsong_database(db, &mut |_| None).unwrap().songs.len(), 1);
        assert!(t.elapsed().as_secs_f32() < 1.0, "{:?}", t.elapsed());
    }

    /// Another table's inner workings, made slow, and a plain name over a table of another kind.
    #[test]
    fn an_onsong_database_does_not_run_what_is_not_a_song() {
        let songs = "CREATE TABLE Song (ID TEXT, title TEXT, content TEXT); INSERT INTO Song VALUES ('a', 'Um', 'la');";
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(&format!(
            "{songs} CREATE VIRTUAL TABLE z USING fts5(x); CREATE TABLE big (t TEXT);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 3000) INSERT INTO big SELECT hex(zeroblob(2000)) FROM n;
             PRAGMA writable_schema = ON;
             UPDATE sqlite_master SET type = 'view', rootpage = 0, sql = 'CREATE VIEW z_config AS SELECT a.t AS k, 1 AS v FROM big a, big b WHERE a.t || b.t LIKE ''%0%0%0%0%0%0%0%1''' WHERE name = 'z_config';"
        ))
        .unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let t = std::time::Instant::now();
        assert_eq!(onsong_database(db, &mut |_| None).unwrap().songs.len(), 1);
        assert!(t.elapsed().as_secs_f32() < 1.0, "{:?}", t.elapsed());
        // a plain table's row, with Song itself made by another
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE VIRTUAL TABLE Song USING fts5(ID, title, content); INSERT INTO Song VALUES ('a', 'Um', 'la'); CREATE TABLE other (x);
             PRAGMA writable_schema = ON;
             UPDATE sqlite_master SET name = 'other' WHERE name = 'Song'; UPDATE sqlite_master SET name = 'Song', tbl_name = 'Song' WHERE sql LIKE 'CREATE TABLE other%';",
        )
        .unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        assert!(onsong_database(db, &mut |_| None).is_none_or(|i| i.songs.is_empty()));
    }

    /// One slow PDF under many names is read once.
    #[test]
    fn an_onsong_file_reached_by_many_paths_is_read_once() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE Song (ID TEXT, title TEXT, usefile INTEGER, filepath TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 50) INSERT INTO Song SELECT i, 'x', 1, 'a' || i || '/Songs/a.pdf' FROM n;").unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let mut reads = 0;
        let imp = onsong_database(db, &mut |p| {
            (p == "Songs/a.pdf").then(|| {
                reads += 1;
                b"%PDF-1.4 nada".to_vec()
            })
        });
        assert_eq!((imp.unwrap().songs.len(), reads), (50, 1));
    }

    #[test]
    fn an_opensong_set_cut_in_the_middle_is_read_so_far() {
        assert_eq!(opensong_set("<set name=\"a\"><slide_group type=\"song\" name=\"Um\"/><slide_group é"), Some(("a".into(), vec!["Um".into()])));
    }

    /// Reading hundreds of PDFs takes longer than the database may: the sets come all the same.
    #[test]
    fn slow_files_do_not_cost_an_onsong_backup_its_sets() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE Song (ID TEXT, title TEXT, usefile INTEGER, filepath TEXT); INSERT INTO Song VALUES ('a', 'Um', 1, 'Songs/um.txt');
             CREATE TABLE SongSet (ID TEXT, title TEXT, orderIndex INTEGER); INSERT INTO SongSet VALUES ('s', 'Domingo', 0);
             CREATE TABLE SongSetItem (setID TEXT, songID TEXT, orderIndex INTEGER);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 4000) INSERT INTO SongSetItem SELECT 's', 'a', i FROM n;",
        )
        .unwrap();
        let db = c.serialize("main").unwrap().to_vec();
        let time = std::time::Duration::from_millis(700);
        let imp = onsong_within(time, db, &mut |_| {
            std::thread::sleep(time);
            Some(b"Um\n\n[C]la\n".to_vec())
        })
        .unwrap();
        assert_eq!((imp.sets[0].2.len(), imp.cut), (4000, false));
    }

    /// PALCO_ONSONG_BACKUP=<a .backup file>
    #[test]
    #[ignore]
    fn real_onsong_backup() {
        let p = std::env::var("PALCO_ONSONG_BACKUP").unwrap();
        let imp = from_bytes(&p, &std::fs::read(&p).unwrap());
        for t in &imp.songs {
            let s = crate::song::parse(t);
            println!("song: {} / {} / key {:?} / {} lines", s.meta.title, s.meta.artist, s.meta.key, t.lines().count());
        }
        for (n, f, ids) in &imp.sets {
            println!("{} {n}: {ids:?}", if *f { "folder" } else { "set" });
        }
        println!("keys in sets {:?}, shifts {:?}", imp.set_keys, imp.shifts);
        assert!(!imp.songs.is_empty());
    }

    #[test]
    #[ignore]
    fn real_songbookpro_backup() {
        let p = std::env::var("PALCO_SBP").expect("PALCO_SBP");
        let imp = from_bytes("x.sbpbackup", &std::fs::read(p).unwrap());
        let keyed = imp.songs.iter().filter(|t| crate::song::parse(t).meta.key.is_some()).count();
        let sectioned = imp.songs.iter().filter(|t| crate::song::parse(t).blocks.iter().any(|b| matches!(b, crate::song::Block::Section(_)))).count();
        eprintln!("songs {} with key {keyed} with sections {sectioned} shifts {} notes {} set keys {}", imp.songs.len(), imp.shifts.len(), imp.notes.len(), imp.set_keys.len());
        for (n, f, m) in &imp.sets {
            eprintln!("{} {n}: {} songs", if *f { "folder" } else { "set" }, m.len());
        }
        if let Ok(i) = std::env::var("PALCO_SBP_SHOW").map(|v| v.parse::<usize>().unwrap_or(0)) {
            eprintln!("-----\n{}", imp.songs[i]);
        }
    }

    #[test]
    fn chordpro_file_with_several_songs() {
        let t = "{title: Um}\n{artist: X}\n[C]Lá\n{new_song}\n{title: Dois}\n[G]Ré\n{t: Três}\n[D]Mi\n";
        let imp = from_text(t);
        assert_eq!(imp.songs.len(), 3);
        assert_eq!(crate::song::parse(&imp.songs[1]).meta.title, "Dois");
        assert_eq!(crate::song::parse(&imp.songs[2]).meta.title, "Três");
    }

    #[test]
    fn opensong_backup_with_songs_and_a_set() {
        let song = "<?xml version=\"1.0\"?><song><title>Luz</title><author>Ana</author><key>D</key><lyrics>[V]\n.D      A\n Vem a luz\n</lyrics></song>";
        let set = "<?xml version=\"1.0\"?><set name=\"Ensaio\"><slide_groups><slide_group name=\"Luz\" type=\"song\" path=\"\"/><slide_group name=\"Aviso\" type=\"custom\"/></slide_groups></set>";
        let imp = from_bytes("backup.osb", &zip_of(&[("OpenSong/Songs/Luz", song), ("OpenSong/Sets/Ensaio", set), ("OpenSong/Settings/x.png", "png")]));
        assert_eq!(imp.songs.len(), 1);
        assert_eq!(crate::song::parse(&imp.songs[0]).meta.title, "Luz");
        assert_eq!(imp.sets_by_title, vec![("Ensaio".to_string(), vec!["Luz".to_string()])]);
    }

    #[test]
    fn text_encodings() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFCan\xC3\xA7\xC3\xA3o"), "Canção");
        assert_eq!(decode_text(b"Can\xe7\xe3o"), "Canção");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'O', 0, b'l', 0, 0xE1, 0]), "Olá");
    }
