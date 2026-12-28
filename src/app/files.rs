//! Files coming in and going out: the system's "open" and "save as" screens, files opened
//! with Palco, and what is done with each kind.

use super::panels::primary_button;
use super::*;
use crate::sheet::{self, FileKind};

/// What a file picked in the system's file screen is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum PickFor {
    /// sheet music (PDF/image) for this song
    Attach(u64),
    /// a backing track for this song
    Audio(u64),
    /// each file becomes a new song (PDF/image as sheet, text as chart)
    NewSongs,
}

impl PalcoApp {
    pub(super) fn start_pick(&mut self, purpose: PickFor) {
        let mimes = match purpose {
            PickFor::Attach(_) => sheet::MIME_SHEETS,
            PickFor::Audio(_) => sheet::MIME_AUDIO,
            PickFor::NewSongs => sheet::MIME_SONGS,
        };
        self.next_token += 1;
        let token = self.next_token;
        if crate::ime::pick(token, mimes, !matches!(purpose, PickFor::Audio(_))) {
            self.picks.insert(token, purpose);
            return;
        }
        // computer: the system's window for opening files, in its own thread
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if !self.shot_mode {
            if self.picking.is_some() {
                return; // that window is already open
            }
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let d = rfd::FileDialog::new();
                let all = tr("Todos os ficheiros");
                let paths = match purpose {
                    PickFor::Audio(_) => d.add_filter(tr("Áudio"), &sheet::EXT_AUDIO).pick_file().map(|p| vec![p]),
                    PickFor::Attach(_) => d.add_filter(tr("PDF e imagens"), &sheet::EXT_SHEETS).pick_files(),
                    PickFor::NewSongs => {
                        let ext: Vec<&str> = super::extras::IMPORT_EXT.iter().chain(&sheet::EXT_SHEETS[1..]).copied().filter(|e| !e.is_empty()).collect();
                        // OpenSong files have no ending: "all files" shows them
                        d.add_filter(tr("Músicas, PDF e imagens"), &ext).add_filter(all, &["*"]).pick_files()
                    }
                };
                let _ = tx.send(paths.unwrap_or_default());
            });
            self.picking = Some((purpose, rx));
            return;
        }
        // choose from the import folder or type a path
        self.desktop_pick = Some(purpose);
        self.panel = Some(Panel::FilePick);
    }

    /// Answers from the system's file screens.
    pub(super) fn poll_files(&mut self, ctx: &egui::Context, now: f64) {
        self.printing_tick(ctx, now);
        if let Some((purpose, rx)) = self.picking.take() {
            match rx.try_recv() {
                Ok(paths) if !paths.is_empty() => self.handle_picked(purpose, &paths, false, now),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.picking = Some((purpose, rx));
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
                _ => {} // closed without choosing
            }
        }
        if let Some(rx) = self.saving.take() {
            match rx.try_recv() {
                Ok(Some(Ok(dest))) => self.toast(crate::tf!("Guardado em {}", dest.display()), now),
                Ok(Some(Err(e))) => self.toast(crate::tf!("Não foi possível guardar: {e}"), now),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.saving = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
                _ => {} // closed without choosing
            }
        }
        for ev in crate::ime::take_file_events() {
            match ev {
                crate::ime::FileEvent::Picked(token, paths) => {
                    if let Some(p) = self.picks.remove(&token) {
                        if !paths.is_empty() {
                            self.handle_picked(p, &paths, true, now);
                        }
                    }
                }
                crate::ime::FileEvent::Saved(_, ok) => {
                    self.toast(if ok { tr("Ficheiro guardado") } else { tr("Não foi guardado") }, now);
                }
            }
        }
    }

    /// Save a file the app made (`src`) where the person chooses: the system's "save as"
    /// screen on a phone, the usual "save as" window on a computer. Where there is neither,
    /// it goes to the export folder.
    pub(super) fn save_as(&mut self, src: PathBuf, name: &str, mime: &str, now: f64) {
        self.next_token += 1;
        if crate::ime::save(self.next_token, &src.to_string_lossy(), name, mime) {
            return;
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if !self.shot_mode {
            if self.saving.is_some() {
                // that window is already open
                self.toast(tr("Não foi guardado"), now);
                return;
            }
            let start = self.export_dir.clone().filter(|d| std::fs::create_dir_all(d).is_ok());
            let name = name.to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut d = rfd::FileDialog::new().set_file_name(&name);
                if let Some(s) = start {
                    d = d.set_directory(s);
                }
                let ext = Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_string();
                if !ext.is_empty() {
                    d = d.add_filter(format!(".{ext}"), &[ext.as_str()]);
                }
                let done = d.save_file().map(|dest| std::fs::copy(&src, &dest).map(|_| dest).map_err(|e| e.to_string()));
                // a full backup may be big: our own copy is not kept
                if src.parent().is_some_and(|p| p.ends_with("copias")) {
                    let _ = std::fs::remove_file(&src);
                }
                let _ = tx.send(done);
            });
            self.saving = Some(rx);
            return;
        }
        let msg = match &self.export_dir {
            Some(dir) => {
                let dest = dir.join(name);
                match std::fs::create_dir_all(dir).and_then(|_| std::fs::copy(&src, &dest)) {
                    Ok(_) => crate::tf!("Guardado em {}", dest.display()),
                    Err(e) => crate::tf!("Não foi possível guardar: {e}"),
                }
            }
            None => crate::tf!("Guardado em {}", src.display()),
        };
        self.toast(msg, now);
    }

    /// The same for text (a song, a list, a report).
    pub(super) fn save_text_as(&mut self, name: &str, text: &str, mime: &str, now: f64) {
        let tmp = self.files_dir().join("exportar").join(name);
        if let Err(e) = std::fs::create_dir_all(tmp.parent().unwrap_or(Path::new("."))).and_then(|_| std::fs::write(&tmp, text)) {
            self.toast(crate::tf!("Não foi possível guardar: {e}"), now);
            return;
        }
        self.save_as(tmp, name, mime, now);
    }

    /// The file's own name, without what the phone's file picker put before it
    /// ("1798304788687-concerto.pdf" → "concerto.pdf").
    pub(super) fn picked_name(name: &str) -> &str {
        let name = name.strip_prefix("palco-in-").unwrap_or(name);
        match name.split_once('-') {
            Some((d, rest)) if d.len() >= 12 && !rest.is_empty() && d.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => name,
        }
    }

    /// The set name offered for an import: the file's name ("Concerto_de_Natal.pdf" →
    /// "Concerto de Natal"), or a general name when several files came in.
    pub(super) fn set_name_for(src: Option<&Path>) -> String {
        let Some(src) = src else { return tr("Alinhamento importado").to_string() };
        let stem = src.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        let stem = stem.strip_prefix("palco-in-").unwrap_or(stem);
        let stem = match stem.split_once('-') {
            Some((d, rest)) if d.len() >= 12 && d.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => stem,
        };
        let name = stem.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            tr("Alinhamento importado").to_string()
        } else {
            name
        }
    }

    /// Files double-clicked, opened "with Palco", or left by a second start of the app.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(super) fn open_files(&mut self, ctx: &egui::Context, now: f64) {
        let mut asked = false;
        if let Some(rx) = &self.handed {
            while let Ok(files) = rx.try_recv() {
                self.to_open.extend(files);
                asked = true;
            }
        }
        if asked {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if self.to_open.is_empty() {
            return;
        }
        #[cfg(feature = "studio")]
        {
            // the Studio is at work, or has a song not created yet: they wait
            // until the person closes it
            if self.studio.open && (self.studio.job.is_some() || self.studio.result.is_some()) {
                if asked {
                    self.toast(tr("O ficheiro abre quando fechar o Estúdio. Crie antes a música, se a quiser guardar."), now);
                }
                return;
            }
            self.studio.open = false;
        }
        self.keep_draft(now);
        if self.panel == Some(Panel::Editor) {
            self.panel = None;
        }
        let files = std::mem::take(&mut self.to_open);
        // a chart that is already in the library is shown, not brought in twice
        if let [one] = files.as_slice() {
            if let Some(id) = self.already_here(one) {
                self.pause_set();
                self.panel = None;
                self.songs_open = false;
                self.open_song(id, now);
                return;
            }
        }
        self.bring_in(&files, now);
    }

    /// What is being written is saved before something else takes its place.
    /// Nothing written, nothing saved: the song may have changed by sync meanwhile.
    pub(super) fn keep_draft(&mut self, now: f64) {
        if self.panel == Some(Panel::Editor) && self.draft_written() {
            self.save_editor(now);
        }
    }

    /// The editor has something the library does not.
    pub(super) fn draft_written(&self) -> bool {
        match &self.editor_song {
            Some((_, _, base)) => self.editor_text != *base,
            None => self.editor_text != tr(library::NEW_SONG_TEMPLATE),
        }
    }

    /// The song in the library with exactly the text this file has.
    fn already_here(&self, file: &Path) -> Option<u64> {
        if matches!(crate::sheet::kind_of(file), FileKind::Audio | FileKind::Image) {
            return None;
        }
        let bytes = std::fs::read(file).ok()?;
        if crate::importer::is_pdf(&bytes) || crate::importer::is_zip(&bytes) {
            return None;
        }
        let imp = crate::importer::from_bytes(Self::picked_name(file.file_name()?.to_str()?), &bytes);
        let [text] = imp.songs.as_slice() else { return None };
        self.lib.songs.iter().find(|s| s.text.trim() == text.trim()).map(|s| s.id)
    }

    /// Is everything this file brings in the library already?
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(super) fn all_here(&self, file: &Path) -> bool {
        let Ok(bytes) = std::fs::read(file) else { return false };
        let imp = crate::importer::from_bytes(file.file_name().and_then(|n| n.to_str()).unwrap_or(""), &bytes);
        if imp.songs.is_empty() && crate::importer::is_pdf(&bytes) {
            // a scan: the same file is some song's sheet music
            let same = |p: &str| std::fs::metadata(p).is_ok_and(|m| m.len() == bytes.len() as u64) && std::fs::read(p).is_ok_and(|b| b == bytes);
            return self.lib.songs.iter().flat_map(|s| &s.files).any(|f| same(&f.path));
        }
        let here = |t: &String| self.lib.songs.iter().any(|s| s.text.trim() == t.trim());
        !imp.songs.is_empty() && imp.sheets.is_empty() && imp.songs.iter().all(here)
    }

    /// Files from outside: a recording opens in the Studio; songs, PDFs, images and
    /// packages come in as from "Importar".
    pub(super) fn bring_in(&mut self, files: &[PathBuf], now: f64) {
        #[cfg(feature = "studio")]
        if let Some(p) = files.iter().find(|p| crate::sheet::kind_of(p) == FileKind::Audio).cloned() {
            self.keep_draft(now);
            // the charts that came with it are not left behind
            let charts: Vec<PathBuf> = files.iter().filter(|f| crate::sheet::kind_of(f) != FileKind::Audio).cloned().collect();
            if !charts.is_empty() {
                self.handle_picked(PickFor::NewSongs, &charts, false, now);
            }
            self.open_studio(Some(p));
            return;
        }
        if !files.is_empty() {
            self.handle_picked(PickFor::NewSongs, files, false, now);
        }
    }

    /// Use picked files. `moved`: the files are our own copies (Android) and may be moved.
    pub(super) fn handle_picked(&mut self, purpose: PickFor, paths: &[PathBuf], moved: bool, now: f64) {
        self.keep_draft(now);
        let dir = self.files_dir();
        let mut msgs = Vec::new();
        let mut info = Vec::new();
        let mut new_songs: Vec<u64> = Vec::new();
        let sets_from = self.lib.sets.len();
        for p in paths {
            // on a computer keep the person's file where it is: copy it first
            let src = if moved {
                p.clone()
            } else {
                // a name of its own, so that two files called the same do not meet (`picked_name` takes the number off)
                let mark = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
                let tmp = std::env::temp_dir().join(format!("palco-in-{mark:019}-{}", p.file_name().and_then(|n| n.to_str()).unwrap_or("f")));
                if std::fs::copy(p, &tmp).is_err() {
                    msgs.push(crate::tf!("Não consegui ler {}", p.display()));
                    continue;
                }
                tmp
            };
            match purpose {
                PickFor::Attach(id) | PickFor::Audio(id) => match self.lib.attach(id, &src, &dir) {
                    Ok(FileKind::Audio) => {
                        msgs.push(tr("Faixa de acompanhamento anexada").into());
                        self.load_track_for(id);
                    }
                    Ok(_) => {
                        if let Some(s) = self.lib.song_mut(id) {
                            s.sheet = true;
                        }
                        msgs.push(tr("Partitura anexada").into());
                    }
                    Err(e) => msgs.push(e),
                },
                PickFor::NewSongs => {
                    // a Palco backup (from Google Drive, Dropbox…): offered for restoring
                    if paths.len() == 1 && self.offer_restore(&src) {
                        return if moved { drop(std::fs::remove_file(&src)) };
                    }
                    let (ids, _) = self.import_file(&src, true, &mut msgs, &mut info);
                    new_songs.extend(ids);
                }
            }
        }
        self.dirty = true;
        let one = (paths.len() == 1).then(|| paths[0].as_path());
        self.after_import(&new_songs, sets_from, one, msgs, info, now);
        if self.panel == Some(Panel::FilePick) {
            self.panel = None;
        }
    }

    /// "Create a set with these songs, in this order?" and its name.
    pub(super) fn pdf_set_panel(&mut self, ui: &mut Ui, now: f64) {
        let Some((ids, mut name)) = self.pdf_set.clone() else {
            self.panel = None;
            return;
        };
        ui.label(RichText::new(crate::tf!("Foram importadas {n} músicas. Criar um alinhamento com elas, por esta ordem?", n = ids.len())).size(17.0));
        ui.add_space(6.0);
        for (k, id) in ids.iter().enumerate().take(12) {
            let t = self.lib.song(*id).map(crate::library::song_title).unwrap_or_default();
            ui.label(RichText::new(format!("{}. {t}", k + 1)).color(DARK_LABEL));
        }
        if ids.len() > 12 {
            ui.label(RichText::new("…").color(DARK_LABEL));
        }
        ui.add_space(8.0);
        ui.label(tr("Nome do alinhamento:"));
        let edit = ui.add(egui::TextEdit::singleline(&mut name).margin(FIELD_MARGIN).hint_text(tr("Alinhamento importado")).desired_width(f32::INFINITY));
        if edit.changed() {
            self.pdf_set = Some((ids.clone(), name.clone()));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if primary_button(ui, tr("Criar alinhamento"), APP_COLOR) {
                let i = self.lib.push_set(&name, false, ids.clone());
                let made = self.lib.sets[i].name.clone();
                self.dirty = true;
                self.pdf_set = None;
                self.panel = None;
                self.songs_open = true;
                self.songs_tab = 1;
                self.set_view = Some(i);
                self.toast(crate::tf!("Alinhamento \"{made}\" criado"), now);
            }
            if ui.button(tr("Não, obrigado")).clicked() {
                self.pdf_set = None;
                self.panel = None;
            }
        });
    }

    /// Computer: choose a file from the import folder or type its path.
    pub(super) fn file_pick_panel(&mut self, ui: &mut Ui, now: f64) {
        let Some(purpose) = self.desktop_pick else {
            ui.label(tr("Nada para escolher."));
            return;
        };
        let want: &[FileKind] = match purpose {
            PickFor::Attach(_) => &[FileKind::Pdf, FileKind::Image],
            PickFor::Audio(_) => &[FileKind::Audio],
            PickFor::NewSongs => &[FileKind::Pdf, FileKind::Image, FileKind::Other],
        };
        ui.label(tr("Escreva o caminho do ficheiro:"));
        ui.add(egui::TextEdit::singleline(&mut self.pick_path).margin(FIELD_MARGIN).hint_text("/caminho/para/ficheiro.pdf").desired_width(f32::INFINITY));
        if primary_button(ui, tr("Usar este ficheiro"), APP_COLOR) && !self.pick_path.trim().is_empty() {
            let p = PathBuf::from(self.pick_path.trim());
            self.pick_path.clear();
            self.handle_picked(purpose, &[p], false, now);
            return;
        }
        if let Some(dir) = self.export_dir.as_ref().map(|d| d.join("Importar")) {
            group_label(ui, &crate::tf!("Na pasta {}", dir.display()));
            let _ = std::fs::create_dir_all(&dir);
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
            files.retain(|p| p.is_file() && want.contains(&sheet::kind_of(p)));
            files.sort();
            let mut pick = None;
            for f in &files {
                if menu_row(ui, f.file_name().and_then(|n| n.to_str()).unwrap_or("?"), "›").clicked() {
                    pick = Some(f.clone());
                }
            }
            if files.is_empty() {
                ui.label(RichText::new(tr("Não há ficheiros deste tipo nessa pasta.")).color(DARK_LABEL));
            }
            if let Some(f) = pick {
                self.handle_picked(purpose, &[f], false, now);
            }
        }
    }
}
