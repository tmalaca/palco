//! Starting the app: opening the library, and the screens asked for by `--open`.

use super::*;

impl PalcoApp {
    /// The library to start with, the file to save it in (none: do not save) and what the
    /// person must be told about it.
    pub(super) fn open_library(file: Option<PathBuf>, export_dir: Option<&std::path::Path>, unlocked: Option<&str>) -> (Library, Option<PathBuf>, Option<String>) {
        use crate::storage::Opened;
        let Some(path) = file else { return (Library::seeded(), None, None) };
        if let Some(e) = unlocked {
            // another Palco may be writing it: only to look at
            let mut lib = Library::load(&path).or_else(|| Library::load(&crate::storage::previous_file(&path))).unwrap_or_else(Library::seeded);
            lib.upgrade();
            lib.settings.cloud_auto = false;
            lib.settings.allow_nothing(); // it may be the version before a revocation
            crate::i18n::set_language(lib.settings.language);
            let msg = crate::tf!("Não consegui confirmar que este é o único Palco aberto ({e}). Pode ver as músicas, mas nada do que fizer agora será guardado.");
            return (lib, None, Some(msg));
        }
        let backup = export_dir.map(|d| d.join(BACKUP_FILE));
        // older versions wrote the cloud password in them
        for name in [BACKUP_FILE, "palco-antes-de-restaurar.json", "palco-antes-da-nuvem.json", "palco-antes-de-sincronizar.json"] {
            if let Some(Err(e)) = export_dir.map(|d| crate::storage::clean_backup(&d.join(name))) {
                eprintln!("could not clean {name}: {e}");
            }
        }
        let mut out = match crate::storage::open(&path, backup.as_slice()) {
            Opened::New => (Library::seeded(), Some(path), None),
            Opened::Loaded(lib) => (*lib, Some(path), None),
            Opened::Recovered { lib, kept } => {
                crate::i18n::set_language(lib.settings.language);
                let mut msg = crate::tf!("O ficheiro da biblioteca estava danificado. Foi recuperada a última cópia boa, com {} música(s). As últimas alterações podem faltar.", lib.songs.len());
                if let Some(k) = kept {
                    msg += "\n\n";
                    msg += &crate::tf!("O ficheiro danificado foi guardado em {}", k.display());
                }
                (*lib, Some(path), Some(msg))
            }
            Opened::Lost { kept } => {
                let msg = crate::tf!("O ficheiro da biblioteca está danificado e não há nenhuma cópia boa. A app começa com as músicas de exemplo. O ficheiro danificado foi guardado em {}", kept.display());
                (Library::seeded(), Some(path), Some(msg))
            }
            Opened::Unreadable(e) => {
                let msg = crate::tf!("Não consegui abrir a biblioteca ({e}). Para não a estragar, nada do que fizer agora será guardado. Feche a app e tente outra vez.");
                (Library::seeded(), None, Some(msg))
            }
        };
        out.0.upgrade();
        out
    }

    /// The very first start: which language.
    pub(super) fn language_question(&mut self, ctx: &egui::Context) {
        if !self.ask_language {
            return;
        }
        egui::Modal::new(egui::Id::new("palco-language")).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Palco").font(crate::theme::title(30.0)).color(APP_COLOR));
                ui.add_space(4.0);
                // before the choice there is no language to write in
                for t in ["Choose your language", "Escolha a língua", "Choisissez la langue", "Elija el idioma"] {
                    ui.label(RichText::new(t).size(14.0).color(DARK_LABEL));
                }
                ui.add_space(10.0);
                for (i, name) in crate::i18n::LANGUAGES.iter().enumerate() {
                    if ui.add(egui::Button::new(RichText::new(*name).size(18.0)).min_size(vec2(260.0, 46.0))).clicked() {
                        let all = |l: &Library| crate::sync::versions(l).into_maps();
                        let untouched = all(&self.lib) == all(&Library::seeded()) && self.lib.trash.is_empty() && self.lib.profiles.is_empty();
                        self.lib.settings.language = i;
                        self.lib.settings.language_chosen = true;
                        crate::i18n::set_language(i);
                        self.ask_language = false;
                        self.dirty = true;
                        // the examples were written before there was a language
                        if untouched {
                            let settings = std::mem::take(&mut self.lib.settings);
                            self.lib = Library { settings, ..Library::seeded() };
                        }
                    }
                    ui.add_space(4.0);
                }
            });
        });
    }

    pub fn new(cc: &eframe::CreationContext<'_>, launch: Launch) -> Self {
        apply(&cc.egui_ctx);
        crate::theme::set_fonts(&cc.egui_ctx, false);
        let shot = launch.screenshot.is_some();
        let data_file = if shot { None } else { launch.data_dir.as_ref().map(|d| library::library_path(d)) };
        let export_dir = if shot {
            None
        } else {
            launch.export_dir.clone().or_else(|| dirs::document_dir().map(|d| d.join("Palco Beta"))).or_else(|| launch.data_dir.clone().map(|d| d.join("exports")))
        };
        let wanted = data_file.is_some();
        let (mut lib, data_file, notice) = Self::open_library(data_file, export_dir.as_deref(), launch.unlocked.as_deref());
        if let Some(file) = launch.login_file.as_deref() {
            // Old backups can contain permissions from another device. Trust only no_backup.
            lib.settings.clear_lan();
            match crate::storage::read_login(file) {
                Some(login) => lib.restore_login(login),
                None => lib.lan_bases.clear(),
            }
        }
        let dirty = data_file.is_some();
        let bpm = lib.settings.metronome_bpm;
        let mut app = Self {
            desk: Default::default(),
            current: None,
            lib,
            look_only: wanted && data_file.is_none(),
            data_file,
            login_file: launch.login_file,
            export_dir,
            dirty,
            saved_at: f64::NEG_INFINITY,
            save_failed: false,
            backup_warned: false,
            notice,
            active_set: None,
            set_pos: 0,
            panel: None,
            songs_open: false,
            songs_tab: 0,
            search: String::new(),
            set_view: None,
            new_set_name: String::new(),
            editor_text: String::new(),
            editor_drag: false,
            editor_above: Default::default(),
            editor_hist: Default::default(),
            key_pick: None,
            tempo_pick: None,
            editor_song: None,
            import_text: String::new(),
            words_new: Default::default(),
            import_convert: true,
            message_text: String::new(),
            recent_messages: Vec::new(),
            flash: None,
            toast: None,
            metro: Metronome { running: false, bpm, start: 0.0, paced: bpm, last: 0.0, since: 0.0, taps: Vec::new(), beats_per_bar: 4, epoch: 0 },
            count_in: None,
            auto: Autoscroll { running: false, start: 0.0, from: 0.0, duration: 300, delay: 0.0, page: None, long: false, progress: 0.0 },
            scroll_offset: 0.0,
            set_scroll: None,
            scroll_to: None,
            page_shown: None,
            page_slide: None,
            page_dir: 1.0,
            drag_x: 0.0,
            metas: Default::default(),
            content_h: 0.0,
            view_h: 0.0,
            sections_y: Vec::new(),
            selected_section: None,
            style_tab: 0,
            full_screen: false,
            swipe_origin: None,
            swipe_last: None,
            text_focus: None,
            pending_text: None,
            accent_caps: false,
            accent_seen: -10.0,
            ime_on: false,
            set_pick: false,
            pick_folder: None,
            set_search: String::new(),
            set_undo: None,
            placeholder_name: String::new(),
            lib_filter: None,
            paused_set: None,
            import_sets: Vec::new(),
            tag_input: String::new(),
            sheet: Default::default(),
            picks: Default::default(),
            view_menu: None,
            zoom_menu: None,
            fonts_classic: None,
            next_token: 0,
            desktop_pick: None,
            picking: None,
            saving: None,
            printing: None,
            to_open: launch.files,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            handed: launch.data_dir.as_ref().filter(|_| !shot).map(|d| {
                let ctx = cc.egui_ctx.clone();
                crate::single::watch(d, move || ctx.request_repaint())
            }),
            awake: false,
            // a window closed while filling the screen opens as a window
            window_full: true,
            pdf_set: None,
            pick_path: String::new(),
            player: None,
            track_loop: Default::default(),
            drum_style: None,
            recorder: None,
            rec_song: None,
            link_input: String::new(),
            battery: None,
            battery_at: None,
            files_dir: if shot { Some(std::env::temp_dir().join("palco-shot-anexos")) } else { launch.data_dir.clone().map(|d| d.join("anexos")) },
            conn: Default::default(),
            pedal: Default::default(),
            auto_copy: Default::default(),
            manual: Default::default(),
            sync: Default::default(),
            pending_restore: None,
            ask_language: false,
            #[cfg(feature = "studio")]
            studio: Default::default(),
            present: Default::default(),
            tools: Default::default(),
            jump: Default::default(),
            page: 0,
            page_count: 1,
            page_starts: Vec::new(),
            fit_cache: None,
            stage_cache: None,
            screenshot: launch.screenshot,
            frame_no: 0,
            shot_requested: false,
            sound: None,
            tone_last: 0.0,
            tuner: None,
            tuner_error: None,
            tuner_smooth: Default::default(),
            tuner_last_poll: 0.0,
            tuner_flats: false,
            shot_mode: shot,
            chord_lookup: String::new(),
            tone: None,
            tone_on: false,
            tone_midi: 69,
            tone_error: None,
            history_tab: 0,
            draft_kept: Default::default(),
            flow_song: None,
            flow_text: String::new(),
            drawing: false,
            draw_from: None,
            pen_color: 1,
            pen_width: 1,
            pen_stroke: None,
            web_query: String::new(),
            web_url: String::new(),
            web_job: None,
            web_status: String::new(),
            web_page: None,
            web_failed: false,
            web_paste: String::new(),
            web_hits: Vec::new(),
            web_preview: String::new(),
            web_one_tap: false,
        };
        app.recover_draft();
        app.recover_words_draft();
        let first = app.lib.last_song.filter(|id| app.lib.song(*id).is_some()).or(app.lib.songs.first().map(|s| s.id));
        if let Some(id) = first {
            app.open_song(id, 0.0);
            // MobileSheets "Resume Viewing Song or Setlist at Startup"
            if app.lib.settings.resume_set && !shot {
                if let Some((name, pos)) = app.lib.last_set.clone() {
                    if let Some(i) = app.lib.sets.iter().position(|s| s.name == name && s.songs.get(pos) == Some(&id)) {
                        app.active_set = Some(i);
                        app.set_pos = pos;
                    }
                }
            }
        }
        if shot {
            app.active_set = Some(0);
            app.set_pos = 0;
        }
        // checks: PALCO_LANG=en|pt|fr|es picks the interface language
        if let Ok(l) = std::env::var("PALCO_LANG") {
            if let Some(i) = ["en", "pt", "fr", "es"].iter().position(|c| *c == l) {
                app.lib.settings.language = i;
                app.lib.settings.language_chosen = true;
                crate::i18n::set_language(i);
            }
        }
        app.ask_language = !shot && !app.lib.settings.language_chosen;
        match launch.open.as_deref() {
            Some("language") => app.ask_language = true,
            Some("sync") => app.panel = Some(Panel::Sync),
            #[cfg(feature = "studio")]
            Some("studio") => app.open_studio(None),
            // the band link from the start: leading, or following the leader at an address
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Some("lead") => app.band_lead(0.0),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Some(o) if o.starts_with("follow:") => app.band_follow(o["follow:".len()..].to_string()),
            #[cfg(feature = "studio")]
            Some("studioparts") | Some("studiochords") if shot => app.studio_example(launch.open.as_deref() == Some("studiochords")),
            None if !shot && !app.s().start_in_song => app.go_home(),
            Some("home") => app.go_home(),
            Some("check") if shot => app.inspect_set(0),
            Some("live") if shot => { app.lib.sets[0].start_time = "21:05".into(); app.desk.mode=desk::Mode::Live; },
            Some("loop") if shot => {
                let dir = std::env::temp_dir().join("palco-shot-anexos");
                let _ = std::fs::create_dir_all(&dir);
                let file = dir.join("loop.wav");
                let n = 44_100u32;
                let mut bytes = crate::audio::wav_header(44_100, n).to_vec();
                bytes.extend((0..n).flat_map(|i| (((i as f32 * 0.06).sin() * 4000.0) as i16).to_le_bytes()));
                let _ = std::fs::write(&file, bytes);
                if let Some(id) = app.current {
                    if let Some(song) = app.lib.song_mut(id) {
                        song.files.push(crate::song::Attachment { name: "loop.wav".into(), path: file.to_string_lossy().into(), kind: crate::sheet::FileKind::Audio });
                        let path = file.to_string_lossy().to_string();
                        app.track_loop.mark_a(&path, 1.0);
                        app.track_loop.mark_b(&path, 3.2);
                    }
                }
            }
            Some("jump") if shot => { app.desk.mode = desk::Mode::Live; app.open_jump(); }
            Some("rehearse") if shot => {app.desk.mode=desk::Mode::Practice;app.desk.bars=4;},
            Some("songs") => app.songs_open = true,
            Some("sets") => {
                app.songs_open = true;
                app.songs_tab = 1;
                app.set_view = Some(0);
            }
            Some("folder") | Some("folderpick") | Some("bandset") => {
                app.songs_open = true;
                let want_folder = launch.open.as_deref() != Some("bandset");
                if let Some(i) = app.lib.sets.iter().position(|s| if want_folder { s.folder } else { s.parent.is_some() }) {
                    app.songs_tab = if want_folder { 3 } else { 1 };
                    app.set_view = Some(i);
                    app.set_pick = launch.open.as_deref() == Some("folderpick");
                }
            }
            Some("groups") => {
                app.songs_open = true;
                app.songs_tab = 4;
            }
            Some("artist") => {
                app.songs_open = true;
                app.lib_filter = app.lib.groups().artists.first().map(|(a, _)| LibFilter::Artist(a.clone()));
            }
            // sheet music check: the current chart printed to PDF and shown as sheet music
            Some("sheet") | Some("sheethalf") if shot => {
                if let Some((_, path)) = app.make_pdf(None) {
                    let dir = app.files_dir.clone().unwrap_or_else(std::env::temp_dir);
                    if let Ok(id) = app.lib.song_from_file(&path, &dir) {
                        app.open_song(id, 0.0);
                        app.sheet.half = launch.open.as_deref() == Some("sheethalf");
                        app.lib.settings.half_page = true;
                    }
                }
            }
            // import check: a file brought in as new songs ("importlist:" then shows the song list)
            // "importstage:<file>[#n]": the imported song in stage mode, part n
            Some(o) if shot && (o.starts_with("import:") || o.starts_with("importlist:") || o.starts_with("importstage:")) => {
                let (kind, path) = o.split_once(':').unwrap_or(("import", o));
                let (path, part) = match path.rsplit_once('#') {
                    Some((p, n)) if kind == "importstage" => (p, n.parse().unwrap_or(0)),
                    _ => (path, 0),
                };
                app.handle_picked(files::PickFor::NewSongs, &[std::path::PathBuf::from(path)], false, 0.0);
                app.songs_open = kind == "importlist";
                if kind == "importstage" {
                    app.lib.settings.stage_mode = true;
                    app.panel = None;
                    app.page = part;
                }
            }
            Some("files") => app.panel = Some(Panel::Attachments),
            Some("band") => app.panel = Some(Panel::Band),
            // something to show in the pictures; the person's library is only looked at
            Some("replace") if shot => {
                app.panel = Some(Panel::Replace);
                app.tools.find = "grace".into();
                app.tools.with = "graça".into();
            }
            Some("replace") => app.panel = Some(Panel::Replace),
            Some("profiles") if !shot => app.panel = Some(Panel::Profiles),
            Some("usage") if !shot => app.panel = Some(Panel::Usage),
            Some("profiles") => {
                app.panel = Some(Panel::Profiles);
                app.lib.save_profile("Voz");
                app.lib.save_profile("Guitarra");
            }
            Some("usage") => {
                app.panel = Some(Panel::Usage);
                // a few plays to show (screenshot library only)
                let ids: Vec<u64> = app.lib.songs.iter().map(|s| s.id).take(3).collect();
                let t = library::unix_now();
                for (k, id) in ids.iter().enumerate() {
                    for d in 0..(3 - k as u64) {
                        app.lib.history.push(library::HistoryEntry { song: *id, title: String::new(), at: t - d * 86_400 * 7, set: None });
                    }
                }
            }
            Some("projector") => {
                app.panel = Some(Panel::Video);
                app.present.window = true; // slides prepared; no window is opened in shot mode
            }
            Some("midi") => app.panel = Some(Panel::Midi),
            Some("cloud") => app.panel = Some(Panel::Cloud),
            // page view checks (screenshot only, never saved)
            Some("page2") if shot => app.page = 1,
            Some("fitpage") if shot => app.lib.settings.fit_page = true,
            Some("share") => app.panel = Some(Panel::Share),
            Some("playback") => app.panel = Some(Panel::Playback),
            Some("pedals") => app.panel = Some(Panel::Pedals),
            Some("settings") => app.panel = Some(Panel::Utilities),
            Some("style") => app.panel = Some(Panel::Style),
            Some("chords") => {
                app.panel = Some(Panel::Style);
                app.style_tab = 1;
            }
            Some("styletext") => {
                app.panel = Some(Panel::Style);
                app.style_tab = 2;
            }
            Some("organizer") => app.panel = Some(Panel::Organizer),
            Some("messages") => app.panel = Some(Panel::Messages),
            Some("tuner") => app.panel = Some(Panel::Tuner),
            Some("diagrams") => app.panel = Some(Panel::Diagrams),
            Some("cavaquinho") => {
                app.panel = Some(Panel::Diagrams);
                app.lib.settings.diagram_instrument = 3;
            }
            Some("lyricsonly") => {
                app.lib.settings.show_mode = 1;
                app.lib.settings.section_colors = true;
                app.lib.settings.show_clock = true;
            }
            Some("chordsonly") => app.lib.settings.show_mode = 2,
            Some("sectioncolors") => {
                app.lib.settings.section_colors = true;
                let pick = app.lib.songs.iter().find(|s| {
                    let t = s.text.to_lowercase();
                    (t.contains("chorus") || t.contains("refrão")) && (t.contains("bridge") || t.contains("ponte"))
                });
                if let Some(id) = pick.or_else(|| app.lib.songs.iter().find(|s| s.text.to_lowercase().contains("chorus") || s.text.to_lowercase().contains("refrão"))).map(|s| s.id) {
                    app.active_set = None;
                    app.open_song(id, 0.0);
                }
            }
            // the view-mode menu open (placed under its button on the first frame)
            Some("viewmenu") => app.view_menu = Some(Rect::NOTHING),
            Some("zoommenu") => app.zoom_menu = Some(Rect::NOTHING),
            // the light page, and the pill shown when no set is playing
            Some("paper") if shot => app.lib.settings.low_light = false,
            Some("classic") if shot => app.lib.settings.classic_font = true,
            Some("scroll") if shot => {
                app.lib.settings.page_mode = false;
                app.active_set = None;
            }
            Some("noset") if shot => app.active_set = None,
            Some(o @ ("stage" | "stage2" | "paperstage" | "stagenoset")) => {
                app.lib.settings.stage_mode = true;
                if o == "paperstage" {
                    app.lib.settings.low_light = false;
                }
                if o == "stagenoset" {
                    app.active_set = None;
                }
                app.lib.settings.section_colors = true;
                if launch.open.as_deref() == Some("stage2") {
                    app.page = 1;
                }
            }
            Some("tunerguitar") => {
                app.panel = Some(Panel::Tuner);
                app.lib.settings.tuner_instrument = 1;
            }
            Some("solfege") => app.lib.settings.chord_style = song::ChordStyle::Solfege,
            Some("tones") => app.panel = Some(Panel::Tones),
            Some("trash") => app.panel = Some(Panel::Trash),
            Some("history") => app.panel = Some(Panel::History),
            Some("flow") => app.panel = Some(Panel::Flow),
            Some("restore") => app.panel = Some(Panel::Restore),
            Some("web") => app.panel = Some(Panel::WebImport),
            Some("import") => app.panel = Some(Panel::Import),
            // "Só a letra": empty, or with the answer to a search ("lyricsadd:<title>|<artist>")
            Some("lyricsadd") => {
                app.words_new = Default::default();
                app.panel = Some(Panel::LyricsOnly);
            }
            Some(o) if o.starts_with("lyricsadd:") => {
                let (t, a) = o["lyricsadd:".len()..].split_once('|').unwrap_or((&o["lyricsadd:".len()..], ""));
                app.words_new = Default::default();
                app.words_new.title = t.into();
                app.words_new.artist = a.into();
                app.words_new.search.show(crate::lyrics::search(t, a));
                app.panel = Some(Panel::LyricsOnly);
            }
            // Estúdio IA with a recording chosen and its lyrics looked for ("studiolyrics:<recording>|<title>|<artist>")
            #[cfg(feature = "studio")]
            Some(o) if o.starts_with("studiolyrics:") => {
                let p: Vec<&str> = o["studiolyrics:".len()..].split('|').collect();
                app.open_studio(Some(std::path::PathBuf::from(p[0])));
                app.studio_lyrics_shown(p.get(1).unwrap_or(&""), p.get(2).unwrap_or(&""));
            }
            // a chart with tablature, scrolling and in pages
            Some(o @ ("tab" | "tabpages")) if shot => {
                let staff = "e|--0---3---0---2---3---2---0-------|\nB|----1---1---3---3---3---3---1--3--|\nG|------0-------2-----------2-------|\nD|----------------------------------|\nA|--3-------3-----------------------|\nE|----------------------------------|\n";
                let text = format!("Noite de verão\nBanda Exemplo\nKey: C\n\nIntro:\n[C]            [G]\n{staff}\n[Am] [F] x2\n\nVerso 1:\n[C]Uma noite de [G]verão sobre a cidade\n[Am]e a guitarra à es[F]pera\n\nSolo:\n[C]            [G]\n{staff}");
                let id = app.lib.add_song(text);
                app.lib.settings.page_mode = o == "tabpages";
                app.active_set = None;
                app.open_song(id, 0.0);
            }
            // the internet panel after a site refused the page
            Some("webrefused") => {
                app.panel = Some(Panel::WebImport);
                app.web_page = Some(("https://www.cifraclub.com.br/banda-exemplo/noite-de-verao/".into(), "Noite De Verão".into(), "Banda Exemplo".into()));
                app.web_failed = true;
                let e = tr("o site recusou o pedido (bloqueia aplicações)");
                app.web_status = crate::tf!("Não foi possível importar: {e}");
            }
            Some("drawing") => app.start_drawing(0.0),
            Some("manual") => app.open_manual(),
            Some("manualchapter") => app.open_manual_at("tocar"),
            Some("manualsearch") => {
                app.open_manual();
                app.manual.search = "pedal".into();
            }
            Some("about") => app.panel = Some(Panel::About),
            Some("setpick") => {
                if let Some(i) = app.lib.sets.iter().position(|s| !s.folder && s.parent.is_none()) {
                    app.songs_open = true;
                    app.songs_tab = 1;
                    app.set_view = Some(i);
                    app.set_pick = true;
                    app.pick_folder = app.lib.sets.iter().find(|s| s.folder && !s.songs.is_empty()).map(|s| s.name.clone());
                }
            }
            Some("keypick") if shot => app.key_pick = Some(pos2(380.0, 200.0)),
            Some("tempopick") if shot => app.open_tempo(pos2(380.0, 200.0)),
            Some("importsets") if shot => {
                let from = app.lib.sets.len();
                let songs: Vec<u64> = app.lib.songs.iter().map(|s| s.id).collect();
                for name in ["Domingo de manhã", "Casamento", "Ensaio"] {
                    app.lib.push_set(name, false, songs.clone());
                }
                app.after_import(&songs, from, None, Vec::new(), Vec::new(), 0.0);
            }
            Some("editor") | Some("editorinline") | Some("editordrag") => {
                let c = app.current;
                app.lib.settings.editor_chords_above = launch.open.as_deref() != Some("editorinline");
                app.begin_edit(c);
                app.editor_drag = launch.open.as_deref() == Some("editordrag");
            }
            Some("practice") => {
                if let Some(id) = app.lib.songs.iter().find(|s| s.text.starts_with("Canção")).map(|s| s.id) {
                    app.lib.settings.capo_enabled = true;
                    app.active_set = None;
                    app.open_song(id, 0.0);
                }
            }
            Some("welcome") => {
                if let Some(id) = app.lib.songs.first().map(|s| s.id) {
                    app.active_set = None;
                    app.open_song(id, 0.0);
                }
            }
            _ => {}
        }
        #[cfg(target_os = "android")]
        if !shot {
            crate::ime::init(&cc.egui_ctx);
            if let Some(ip)=crate::ime::invitation(){
                app.conn.ip_text=ip;
                app.panel=Some(Panel::Band);
            }
        }
        app
    }

    // ------------------------------------------------------------ helpers
}
