//! The copy that goes to Google Drive, Dropbox… by itself. The person says once where
//! it is kept, and after that it is written again at most once a day, when something
//! changed. No account and no key: on a computer it is a file in the folder that the
//! Drive or Dropbox program keeps in the cloud; on a phone it is a file made with the
//! system's "save to" screen, which the app may write again later.

use super::backup::{backup_zip, BACKUP_EXT};
use super::*;
use crate::widgets::*;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

const DAY: u64 = 24 * 3600;

#[derive(Default)]
pub(crate) struct AutoCopy {
    /// Android: waiting for the place, or for the file to be written
    placing: Option<i64>,
    writing: Option<i64>,
    /// the file being made (and, on a computer, put in its folder)
    making: Option<Receiver<Result<PathBuf, String>>>,
    /// computer: the "choose a folder" window
    choosing: Option<Receiver<Option<PathBuf>>>,
    /// computer: cloud folders found on this machine
    looking: Option<Receiver<Vec<(String, PathBuf)>>>,
    pub places: Option<Vec<(String, PathBuf)>>,
    looked: Option<Instant>,
    failed: Option<Instant>,
}

impl AutoCopy {
    fn busy(&self) -> bool {
        self.making.is_some() || self.writing.is_some()
    }
}

/// The file's name. Each kind of device has its own, so that a tablet and a computer
/// sharing one Drive never write over each other.
fn copy_file() -> String {
    let who = if cfg!(target_os = "android") { "tablet" } else { "computador" };
    format!("Palco-copia-automatica-{who}.{BACKUP_EXT}")
}

/// Write the whole library to `dir`. The copy that was there is only replaced when the
/// new one is complete.
fn write_copy(lib: &Library, dir: &Path) -> Result<PathBuf, String> {
    let bytes = backup_zip(lib)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let to = dir.join(copy_file());
    let part = dir.join(format!("{}.parte", copy_file()));
    std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&part, &to) {
        let _ = std::fs::remove_file(&part);
        return Err(e.to_string());
    }
    Ok(to)
}

/// Is it time? Only when the library was changed after the last copy, and a day later.
fn due(last: u64, changed: u64, now: u64) -> bool {
    changed > last + 10 && now.saturating_sub(last) >= DAY
}

/// The folders that Google Drive, Dropbox and OneDrive keep on this computer.
fn cloud_folders() -> Vec<(String, PathBuf)> {
    const DRIVE: [&str; 5] = ["My Drive", "O meu disco", "Meu Drive", "Mi unidad", "Mon Drive"];
    let mut out: Vec<(String, PathBuf)> = vec![];
    let mut add = |name: &str, p: PathBuf| {
        if p.is_dir() && !out.iter().any(|(n, _)| n == name) {
            out.push((name.to_string(), p));
        }
    };
    let home = dirs::home_dir();
    if cfg!(windows) {
        for l in b'D'..=b'Z' {
            for d in DRIVE {
                add("Google Drive", PathBuf::from(format!("{}:\\{d}", l as char)));
            }
        }
    }
    if let Some(h) = &home {
        for d in DRIVE {
            add("Google Drive", h.join(d));
            add("Google Drive", h.join("Google Drive").join(d));
        }
        add("Google Drive", h.join("Google Drive"));
    }
    for base in [std::env::var_os("LOCALAPPDATA"), std::env::var_os("APPDATA")].into_iter().flatten().map(PathBuf::from).chain(home.iter().map(|h| h.join(".dropbox"))) {
        for f in [base.join("Dropbox").join("info.json"), base.join("info.json")] {
            if let Some(p) = std::fs::read_to_string(f).ok().and_then(|t| dropbox_folder(&t)) {
                add("Dropbox", p);
            }
        }
    }
    if let Some(h) = &home {
        add("Dropbox", h.join("Dropbox"));
    }
    if let Some(p) = std::env::var_os("OneDrive") {
        add("OneDrive", PathBuf::from(p));
    }
    out
}

/// Where Dropbox says its folder is.
fn dropbox_folder(info: &str) -> Option<PathBuf> {
    let v: serde_json::Value = serde_json::from_str(info).ok()?;
    let who = v.get("personal").or_else(|| v.get("business"))?;
    Some(PathBuf::from(who.get("path")?.as_str()?))
}

impl PalcoApp {
    /// Look now and then whether a copy is due, and collect the answers.
    pub(super) fn auto_copy_tick(&mut self, ctx: &egui::Context, now: f64) {
        self.auto_copy_answers(ctx, now);
        if self.shot_mode || self.no_backup || self.lib.settings.copy_to.is_empty() || self.auto_copy.busy() {
            return;
        }
        if self.auto_copy.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return;
        }
        self.auto_copy.looked = Some(Instant::now());
        // after a failure (no network, Drive closed) wait before trying again
        if self.auto_copy.failed.is_some_and(|t| t.elapsed() < Duration::from_secs(1800)) {
            return;
        }
        let changed = self.data_file.as_ref().and_then(|p| std::fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        // an empty library never replaces a good copy by itself
        if !self.lib.songs.is_empty() && due(self.lib.settings.copy_last, changed, library::unix_now()) {
            self.auto_copy_start();
        }
    }

    pub(super) fn auto_copy_start(&mut self) {
        if self.auto_copy.busy() || self.lib.settings.copy_to.is_empty() {
            return;
        }
        let lib = self.lib.clone();
        // Android: made here first, then written over the chosen file
        let dir = if cfg!(target_os = "android") { self.files_dir().join("copias") } else { PathBuf::from(&self.lib.settings.copy_to) };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(write_copy(&lib, &dir));
        });
        self.auto_copy.making = Some(rx);
    }

    fn auto_copy_done(&mut self, r: Result<(), String>, now: f64) {
        match r {
            Ok(()) => {
                self.lib.settings.copy_last = library::unix_now();
                self.lib.settings.copy_error.clear();
                self.auto_copy.failed = None;
                self.toast(crate::tf!("Cópia guardada em {}", self.lib.settings.copy_name), now);
            }
            Err(e) => {
                self.auto_copy.failed = Some(Instant::now());
                self.lib.settings.copy_error = e;
            }
        }
        self.dirty = true;
    }

    fn auto_copy_answers(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(rx) = self.auto_copy.making.take() {
            match rx.try_recv() {
                Ok(Ok(file)) if cfg!(target_os = "android") => {
                    self.next_token += 1;
                    if crate::ime::rewrite(self.next_token, &file.to_string_lossy(), &self.lib.settings.copy_to) {
                        self.auto_copy.writing = Some(self.next_token);
                    } else {
                        self.auto_copy_done(Err(tr("Não foi guardado").into()), now);
                    }
                }
                Ok(r) => self.auto_copy_done(r.map(|_| ()), now),
                Err(TryRecvError::Empty) => self.auto_copy.making = Some(rx),
                Err(TryRecvError::Disconnected) => self.auto_copy_done(Err(tr("Não foi guardado").into()), now),
            }
        }
        if let Some(rx) = self.auto_copy.choosing.take() {
            match rx.try_recv() {
                Ok(Some(dir)) => {
                    let name = dir.file_name().map_or_else(|| dir.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
                    self.auto_copy_keep_at(dir, name);
                }
                Err(TryRecvError::Empty) => self.auto_copy.choosing = Some(rx),
                _ => {} // closed without choosing
            }
        }
        if let Some(rx) = self.auto_copy.looking.take() {
            match rx.try_recv() {
                Ok(p) => self.auto_copy.places = Some(p),
                Err(TryRecvError::Empty) => self.auto_copy.looking = Some(rx),
                Err(TryRecvError::Disconnected) => self.auto_copy.places = Some(vec![]),
            }
        }
        if self.auto_copy.busy() || self.auto_copy.choosing.is_some() || self.auto_copy.looking.is_some() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    /// The first copy goes at once: the person sees it arrive.
    fn auto_copy_keep_at(&mut self, dir: PathBuf, name: String) {
        let s = &mut self.lib.settings;
        s.copy_to = dir.to_string_lossy().into_owned();
        s.copy_name = name;
        s.copy_last = 0;
        s.copy_error.clear();
        self.dirty = true;
        self.auto_copy_start();
    }

    /// Android: an answer of the system's file screens. True if it was for this copy.
    pub(super) fn auto_copy_event(&mut self, ev: &crate::ime::FileEvent, now: f64) -> bool {
        match ev {
            crate::ime::FileEvent::Picked(t, lines) if self.auto_copy.placing == Some(*t) => {
                self.auto_copy.placing = None;
                let get = |i: usize| lines.get(i).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                if get(0).is_empty() {
                    return true; // closed without choosing
                }
                if get(2) != "1" {
                    self.toast(tr("Esse sítio só aceita cópias manuais: escolha outro"), now);
                    return true;
                }
                let name = if get(1) == "-" { tr("Ficheiro escolhido").to_string() } else { get(1) };
                self.auto_copy_keep_at(PathBuf::from(get(0)), name);
                true
            }
            crate::ime::FileEvent::Saved(t, ok) if self.auto_copy.writing == Some(*t) => {
                self.auto_copy.writing = None;
                // our own copy, made to be sent, is not kept
                let _ = std::fs::remove_file(self.files_dir().join("copias").join(copy_file()));
                self.auto_copy_done(if *ok { Ok(()) } else { Err(tr("Não foi possível escrever nesse sítio").into()) }, now);
                true
            }
            _ => false,
        }
    }

    /// The part of Utilities where this copy is turned on, seen and stopped.
    pub(super) fn auto_copy_card(&mut self, ui: &mut Ui, now: f64) {
        group_label(ui, tr("Cópia automática na nuvem"));
        if self.lib.settings.copy_to.is_empty() {
            self.auto_copy_off(ui, now);
            return;
        }
        let s = &self.lib.settings;
        let about = if self.auto_copy.busy() {
            tr("A guardar…").to_string()
        } else if !s.copy_error.is_empty() {
            crate::tf!("A última tentativa falhou: {}", s.copy_error)
        } else if s.copy_last > 0 {
            crate::tf!("Última cópia: {}", library::format_date_time(s.copy_last))
        } else {
            tr("Ainda sem nenhuma cópia").to_string()
        };
        let name = s.copy_name.clone();
        card(ui, |ui| {
            let mut on = true;
            if switch_row(ui, &name, &about, &mut on) {
                let s = &mut self.lib.settings;
                s.copy_to.clear();
                s.copy_error.clear();
                self.dirty = true;
            }
            if option_row(ui, Icon::Save, SECONDARY, tr("Copiar agora"), tr("Sozinha, vai uma vez por dia quando há mudanças"), "").clicked() {
                self.auto_copy_start();
            }
        });
    }

    fn auto_copy_off(&mut self, ui: &mut Ui, now: f64) {
        let _ = now;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        card(ui, |ui| {
            let row = option_row(ui, Icon::Cloud, SECONDARY, tr("Escolher Google Drive, Dropbox…"), tr("Escolha o sítio uma vez; depois a cópia vai sozinha"), "›");
            if row.clicked() {
                self.next_token += 1;
                if crate::ime::place(self.next_token, &copy_file(), "application/octet-stream") {
                    self.auto_copy.placing = Some(self.next_token);
                }
            }
        });
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            if self.auto_copy.places.is_none() && self.auto_copy.looking.is_none() {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(cloud_folders());
                });
                self.auto_copy.looking = Some(rx);
                ui.ctx().request_repaint_after(Duration::from_millis(150));
            }
            let places = self.auto_copy.places.clone().unwrap_or_default();
            card(ui, |ui| {
                for (name, dir) in &places {
                    if option_row(ui, Icon::Cloud, SECONDARY, name, tr("Guardar aqui uma cópia por dia"), "›").clicked() {
                        self.auto_copy_keep_at(dir.join("Palco"), name.clone());
                    }
                }
                let about = if places.is_empty() {
                    tr("Instale o Google Drive ou a Dropbox no computador e escolha a pasta deles")
                } else {
                    tr("Qualquer pasta deste computador ou de um disco")
                };
                let row = option_row(ui, Icon::Books, SECONDARY, tr("Escolher pasta…"), about, "›");
                if row.clicked() && self.auto_copy.choosing.is_none() && !self.shot_mode {
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(rfd::FileDialog::new().pick_folder());
                    });
                    self.auto_copy.choosing = Some(rx);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::backup::unpack_backup;
    use super::*;

    #[test]
    fn once_a_day_and_only_after_changes() {
        let t = 1_800_000_000;
        assert!(due(0, t, t)); // never copied
        assert!(!due(t, t + 3600, t + 3600)); // changed, but the same day
        assert!(due(t, t + 3600, t + DAY));
        assert!(!due(t, t + 1, t + 3 * DAY)); // nothing changed but the note of the copy itself
    }

    #[test]
    fn the_copy_in_the_folder_brings_everything_back() {
        let dir = std::env::temp_dir().join(format!("palco-autocopy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cloud = dir.join("Dropbox").join("Palco");
        let mut lib = Library::default();
        for i in 0..3 {
            lib.add_song(format!("Música {i}\n\n[C]la\n"));
        }
        lib.settings.copy_to = cloud.to_string_lossy().into_owned();
        let file = write_copy(&lib, &cloud).unwrap();
        // a second one takes the place of the first, and leaves nothing half done
        lib.add_song("Outra\n\n[G]la\n".into());
        assert_eq!(write_copy(&lib, &cloud).unwrap(), file);
        assert_eq!(std::fs::read_dir(&cloud).unwrap().count(), 1);
        let bytes = std::fs::read(&file).unwrap();
        let back = unpack_backup(&bytes, &dir.join("voltou")).unwrap();
        assert_eq!(back.songs.len(), 4);
        // where this device keeps its copy does not travel with it
        assert!(back.settings.copy_to.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_the_dropbox_folder() {
        let info = r#"{"personal": {"path": "C:\\Users\\x\\Dropbox", "host": 1, "is_team": false}}"#;
        assert_eq!(dropbox_folder(info).unwrap(), PathBuf::from(r"C:\Users\x\Dropbox"));
        assert!(dropbox_folder("{}").is_none());
    }
}