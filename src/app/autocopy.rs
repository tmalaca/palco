//! The copy that goes to Google Drive, Dropbox… by itself. The person says once where
//! it is kept, and after that it is written again at most once a day, when something
//! changed. No account and no key: on a computer it is a file in the folder that the
//! Drive or Dropbox program keeps in the cloud; on a phone it is a file made with the
//! system's "save to" screen, which the app may write again later.

use super::backup::{backup_zip, BACKUP_EXT};
use super::*;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

const DAY: u64 = 24 * 3600;
/// After a failure (no network, Drive closed) it waits this long before trying again.
const AGAIN: Duration = Duration::from_secs(1800);

type Places = Vec<(String, PathBuf)>;

/// The file made, and how many attached files could not be read into it.
type Made = Result<(PathBuf, usize), String>;

#[derive(Default)]
pub(crate) struct AutoCopy {
    /// Android: waiting for the place, or for the file to be written (and what it lacks)
    placing: Option<i64>,
    writing: Option<(i64, PathBuf, usize)>,
    /// the file being made (and, on a computer, put in its folder)
    making: Option<Receiver<Made>>,
    /// computer: the "choose a folder" window
    choosing: Option<Receiver<Option<PathBuf>>>,
    /// computer: the cloud folders of this machine, looked for when the person asks
    looking: Option<Receiver<Places>>,
    pub(super) places: Option<Places>,
    looked: Option<Instant>,
    failed: Option<Instant>,
    /// the person is waiting for this one: say when it arrives
    asked: bool,
}

impl AutoCopy {
    fn busy(&self) -> bool {
        self.making.is_some() || self.writing.is_some()
    }
}

/// The file's name. Each device has its own, so that two that share one Drive never write
/// over each other.
fn copy_file(id: &str) -> String {
    let who = if cfg!(any(target_os = "android", target_os = "ios")) { "tablet" } else { "computador" };
    format!("Palco-copia-automatica-{who}-{id}.{BACKUP_EXT}")
}

/// Write the whole library to `dir`. The copy that was there is only put aside, as
/// "-anterior", when the new one is complete.
fn write_copy(lib: &Library, dir: &Path, name: &str) -> Made {
    let (bytes, missing) = backup_zip(lib)?;
    let written = (|| {
        // only the last folder: the ones above are the Drive's, and without them it is not there
        if !dir.is_dir() {
            std::fs::create_dir(dir)?;
        }
        let to = dir.join(name);
        let part = dir.join(format!("{name}.parte"));
        let whole = std::fs::File::create(&part).and_then(|mut f| {
            use std::io::Write;
            f.write_all(&bytes)?;
            f.sync_all()
        });
        let put = whole.and_then(|_| {
            if to.exists() {
                std::fs::rename(&to, dir.join(name.replace(&format!(".{BACKUP_EXT}"), &format!("-anterior.{BACKUP_EXT}"))))?;
            }
            std::fs::rename(&part, &to)
        });
        if put.is_err() {
            let _ = std::fs::remove_file(&part); // our own, half done
        }
        put.map(|_| to)
    })();
    written.map(|to| (to, missing)).map_err(|e: std::io::Error| e.to_string())
}

/// Is it time? Only when the library was changed after the last copy, and a day later.
fn due(last: u64, changed: u64, now: u64) -> bool {
    // (writing down that the copy was made changes the file too)
    changed > last.saturating_add(10) && now.saturating_sub(last) >= DAY
}

const DRIVE: [&str; 6] = ["My Drive", "O meu disco", "Meu Drive", "Mi unidad", "Mon Drive", "Mon disque"];

/// The folders that Google Drive, Dropbox and OneDrive keep on this computer.
fn cloud_folders(home: Option<&Path>) -> Places {
    let mut out: Places = vec![];
    let mut add = |name: &str, p: PathBuf| {
        if p.is_dir() && !out.iter().any(|(_, q)| *q == p) {
            out.push((name.to_string(), p));
        }
    };
    if cfg!(windows) {
        for l in b'D'..=b'Z' {
            for d in DRIVE {
                add("Google Drive", PathBuf::from(format!("{}:\\{d}", l as char)));
            }
        }
        if let Some(p) = std::env::var_os("OneDrive") {
            add("OneDrive", PathBuf::from(p));
        }
        for base in ["LOCALAPPDATA", "APPDATA"].into_iter().filter_map(std::env::var_os) {
            if let Some(p) = dropbox_folder(&Path::new(&base).join("Dropbox").join("info.json")) {
                add("Dropbox", p);
            }
        }
    }
    let Some(home) = home else { return out };
    // macOS: one folder for each account, "GoogleDrive-…", "OneDrive-…", "Dropbox"
    let mounted = std::fs::read_dir(home.join("Library").join("CloudStorage"));
    let mut mounted: Vec<PathBuf> = mounted.map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
    mounted.sort();
    for p in mounted {
        let folder = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if folder.starts_with("GoogleDrive") {
            for d in DRIVE {
                add("Google Drive", p.join(d));
            }
        } else if folder.starts_with("OneDrive") {
            add("OneDrive", p);
        } else if folder.starts_with("Dropbox") {
            add("Dropbox", p);
        }
    }
    for d in DRIVE {
        add("Google Drive", home.join("Google Drive").join(d));
    }
    if let Some(p) = dropbox_folder(&home.join(".dropbox").join("info.json")) {
        add("Dropbox", p);
    }
    // (on a Mac this one points to the one above)
    if !out.iter().any(|p| p.0 == "Dropbox") && home.join("Dropbox").is_dir() {
        out.push(("Dropbox".into(), home.join("Dropbox")));
    }
    // two accounts of the same service: tell them apart
    let names: Vec<String> = out.iter().map(|p| p.0.clone()).collect();
    for (name, p) in &mut out {
        if names.iter().filter(|n| *n == name).count() > 1 {
            let account = p.components().rev().map(|c| c.as_os_str().to_string_lossy().into_owned()).find(|c| !DRIVE.contains(&c.as_str())).unwrap_or_default();
            *name = format!("{name} ({account})");
        }
    }
    out
}

/// Where Dropbox says its folder is.
fn dropbox_folder(info: &Path) -> Option<PathBuf> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(info).ok()?).ok()?;
    let who = v.get("personal").or_else(|| v.get("business"))?;
    Some(PathBuf::from(who.get("path")?.as_str()?))
}

impl PalcoApp {
    /// Look now and then whether a copy is due, and collect the answers.
    pub(super) fn auto_copy_tick(&mut self, ctx: &egui::Context, now: f64) {
        self.auto_copy_answers(ctx, now);
        let wait = |t: Option<Instant>, d: Duration| t.is_some_and(|t| t.elapsed() < d);
        if self.lib.settings.copy.to.is_empty() || self.auto_copy.busy() || wait(self.auto_copy.looked, Duration::from_secs(60)) {
            return;
        }
        self.auto_copy.looked = Some(Instant::now());
        if wait(self.auto_copy.failed, AGAIN) {
            return;
        }
        let changed = self.data_file.as_ref().and_then(|p| std::fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        if due(self.lib.settings.copy.last, changed, library::unix_now()) {
            self.auto_copy_start(false);
        }
    }

    /// Make the copy. `asked`: the person is waiting for it.
    fn auto_copy_start(&mut self, asked: bool) {
        // the library could not be opened, or is empty: it must not replace a good copy
        if self.auto_copy.busy() || self.shot_mode || self.look_only || self.data_file.is_none() || self.lib.songs.is_empty() || self.lib.settings.copy.to.is_empty() {
            return;
        }
        self.auto_copy.asked = asked;
        let (lib, name) = (self.lib.clone(), copy_file(&self.lib.settings.copy.id));
        // a phone: made here first, then written over the chosen file
        let phone = cfg!(target_os = "android");
        let dir = if phone { self.files_dir().join("copias") } else { PathBuf::from(&self.lib.settings.copy.to) };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let made = if phone { std::fs::create_dir_all(&dir).map_err(|e| e.to_string()) } else { Ok(()) };
            let _ = tx.send(made.and_then(|_| write_copy(&lib, &dir, &name))); // (the app was closed)
        });
        self.auto_copy.making = Some(rx);
    }

    fn auto_copy_done(&mut self, r: Result<usize, String>, now: f64) {
        let asked = std::mem::take(&mut self.auto_copy.asked);
        if self.lib.settings.copy.to.is_empty() {
            return; // turned off meanwhile
        }
        let c = &mut self.lib.settings.copy;
        let msg = match r {
            Ok(missing) => {
                c.last = library::unix_now();
                c.error = if missing > 0 { crate::tf!("Faltam {missing} ficheiros na cópia: não foi possível lê-los") } else { String::new() };
                self.auto_copy.failed = None;
                let msg = if missing > 0 { c.error.clone() } else { crate::tf!("Cópia guardada em {}", c.name) };
                asked.then_some(msg)
            }
            Err(e) => {
                let first = self.auto_copy.failed.is_none();
                self.auto_copy.failed = Some(Instant::now());
                let msg = crate::tf!("A cópia automática falhou: {e}");
                c.error = msg.clone();
                (asked || first).then_some(msg)
            }
        };
        self.dirty = true;
        if let Some(m) = msg {
            self.toast(m, now);
        }
    }

    fn auto_copy_answers(&mut self, ctx: &egui::Context, now: f64) {
        let stopped = || tr("Não foi guardado").to_string();
        if let Some(rx) = self.auto_copy.making.take() {
            match rx.try_recv() {
                Ok(Ok((file, missing))) if cfg!(target_os = "android") => {
                    self.next_token += 1;
                    if self.lib.settings.copy.to.is_empty() {
                        self.auto_copy_done(Ok(missing), now);
                    } else if crate::ime::rewrite(self.next_token, &file.to_string_lossy(), &self.lib.settings.copy.to) {
                        self.auto_copy.writing = Some((self.next_token, file, missing));
                    } else {
                        self.auto_copy_done(Err(stopped()), now);
                    }
                }
                Ok(r) => self.auto_copy_done(r.map(|m| m.1), now),
                Err(TryRecvError::Empty) => self.auto_copy.making = Some(rx),
                Err(TryRecvError::Disconnected) => self.auto_copy_done(Err(stopped()), now),
            }
        }
        if let Some(rx) = self.auto_copy.choosing.take() {
            match rx.try_recv() {
                Ok(Some(dir)) => {
                    let name = dir.file_name().map_or_else(|| dir.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
                    self.auto_copy_keep_at(dir.to_string_lossy().into_owned(), name);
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
    fn auto_copy_keep_at(&mut self, to: String, name: String) {
        let id = std::mem::take(&mut self.lib.settings.copy.id);
        let id = if id.is_empty() { crate::sync::new_uid().chars().take(4).collect() } else { id };
        self.lib.settings.copy = library::DeviceCopy { to, name, id, last: 0, error: String::new() };
        self.auto_copy.places = None;
        self.auto_copy.failed = None;
        self.dirty = true;
        self.auto_copy_start(true);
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
                self.auto_copy_keep_at(get(0), name);
                true
            }
            crate::ime::FileEvent::Saved(t, ok) if self.auto_copy.writing.as_ref().is_some_and(|w| w.0 == *t) => {
                let Some((_, file, missing)) = self.auto_copy.writing.take() else { return true };
                // The one made here to be sent stays while the other may be half written.
                if *ok {
                    let _ = std::fs::remove_file(file);
                }
                self.auto_copy_done(if *ok { Ok(missing) } else { Err(tr("não foi possível escrever nesse sítio").into()) }, now);
                true
            }
            _ => false,
        }
    }

    /// The part of Utilities where this copy is turned on, seen and stopped.
    pub(super) fn auto_copy_rows(&mut self, ui: &mut Ui) {
        let small = |ui: &mut Ui, t: &str| {
            ui.label(RichText::new(t).size(12.0).color(DARK_LABEL));
        };
        if self.lib.settings.copy.to.is_empty() {
            self.auto_copy_choice(ui);
            small(ui, tr("Escolha o sítio uma vez. Depois a cópia vai sozinha, uma vez por dia, quando há mudanças."));
            return;
        }
        let c = &self.lib.settings.copy;
        let last = if c.last > 0 { crate::tf!("Última cópia: {}", library::format_date_time(c.last)) } else { tr("Ainda sem nenhuma cópia").to_string() };
        let about = if self.auto_copy.busy() {
            tr("A guardar…").to_string()
        } else if !c.error.is_empty() {
            format!("{}. {last}", c.error)
        } else {
            last
        };
        let mut on = true;
        if toggle_row(ui, &crate::tf!("Cópia automática: {}", c.name), &mut on) {
            // the copies already made stay where they are
            let id = std::mem::take(&mut self.lib.settings.copy.id);
            self.lib.settings.copy = library::DeviceCopy { id, ..Default::default() };
            self.dirty = true;
        }
        small(ui, &about);
        if menu_row(ui, tr("Copiar agora"), "").clicked() {
            self.auto_copy_start(true);
        }
    }

    fn auto_copy_choice(&mut self, ui: &mut Ui) {
        let row = menu_row(ui, tr("Cópia automática na nuvem"), if self.auto_copy.places.is_some() { "" } else { "›" });
        if cfg!(any(target_os = "android", target_os = "ios")) {
            if row.clicked() {
                self.next_token += 1;
                let id = &mut self.lib.settings.copy.id;
                if id.is_empty() {
                    *id = crate::sync::new_uid().chars().take(4).collect();
                }
                if crate::ime::place(self.next_token, &copy_file(id), "application/octet-stream") {
                    self.auto_copy.placing = Some(self.next_token);
                }
            }
            return;
        }
        if row.clicked() && self.auto_copy.places.take().is_none() && self.auto_copy.looking.is_none() && !self.shot_mode {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(cloud_folders(dirs::home_dir().as_deref())); // (the app was closed)
            });
            self.auto_copy.looking = Some(rx);
        }
        let Some(places) = self.auto_copy.places.clone() else { return };
        for (name, dir) in &places {
            if menu_row(ui, name, "›").clicked() {
                self.auto_copy_keep_at(dir.join("Palco").to_string_lossy().into_owned(), name.clone());
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if menu_row(ui, tr("Escolher pasta…"), "›").clicked() && self.auto_copy.choosing.is_none() && !self.shot_mode {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(rfd::FileDialog::new().pick_folder()); // (the app was closed)
            });
            self.auto_copy.choosing = Some(rx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::backup::read_backup;
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("palco-autocopy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn once_a_day_and_only_after_changes() {
        let t = 1_800_000_000;
        assert!(due(0, t, t)); // never copied
        assert!(!due(t, t + 3600, t + 3600)); // changed, but the same day
        assert!(due(t, t + 3600, t + DAY));
        assert!(!due(t, t + 1, t + 3 * DAY)); // nothing changed but the note of the copy itself
    }

    #[test]
    fn the_copy_brings_everything_back_and_keeps_the_one_before() {
        let dir = folder("write");
        let cloud = dir.join("Dropbox").join("Palco");
        let mut lib = Library::default();
        lib.add_song("Uma\n\n[C]la\n".into());
        lib.settings.copy = library::DeviceCopy { to: cloud.to_string_lossy().into_owned(), ..Default::default() };
        // the Drive is not there: a folder is not made up in its place
        assert!(write_copy(&lib, &cloud, "a.palcobackup").is_err());
        assert!(!dir.join("Dropbox").exists());
        std::fs::create_dir(dir.join("Dropbox")).unwrap();
        let (file, missing) = write_copy(&lib, &cloud, "a.palcobackup").unwrap();
        assert_eq!(missing, 0);
        lib.add_song("Outra\n\n[G]la\n".into());
        write_copy(&lib, &cloud, "a.palcobackup").unwrap();
        let read = |p: &Path| read_backup(&std::fs::read(p).unwrap()).unwrap();
        assert_eq!((read(&file).songs.len(), read(&cloud.join("a-anterior.palcobackup")).songs.len()), (2, 1));
        assert_eq!(std::fs::read_dir(&cloud).unwrap().count(), 2, "nothing half done is left");
        // where this device keeps its copy does not travel with it
        assert!(read(&file).settings.copy.to.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Let the threads answer.
    fn settle(h: &mut egui_kittest::Harness<'static, PalcoApp>) {
        for _ in 0..200 {
            h.step();
            if !h.state().auto_copy.busy() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the copy did not end");
    }

    #[test]
    fn a_chosen_folder_gets_a_copy_and_a_failure_is_said() {
        let dir = folder("app");
        let mut h = super::super::tests::app();
        let a = h.state_mut();
        a.shot_mode = false;
        // without a library on the disk nothing is copied: it could be the examples
        a.data_file = None;
        a.auto_copy_keep_at(dir.join("Palco").to_string_lossy().into_owned(), "Dropbox".into());
        assert!(!a.auto_copy.busy());
        a.data_file = Some(dir.join("library.json"));
        a.auto_copy_start(true);
        settle(&mut h);
        let c = h.state().lib.settings.copy.clone();
        assert!(c.last > 0 && c.error.is_empty(), "{c:?}");
        assert!(dir.join("Palco").join(copy_file(&c.id)).is_file());
        // the Drive went away
        std::fs::remove_dir_all(dir.join("Palco")).unwrap();
        std::fs::write(dir.join("Palco"), "not a folder").unwrap();
        h.state_mut().auto_copy_start(false);
        settle(&mut h);
        let now = h.state().lib.settings.copy.clone();
        assert!(!now.error.is_empty() && now.last == c.last, "{now:?}");
        assert!(h.state().auto_copy.failed.is_some());
        // another person's settings, a copy or another device do not get the place
        let lib = &mut h.state_mut().lib;
        lib.save_profile("Voz");
        assert!(lib.profiles[0].1.copy.to.is_empty() && lib.without_secrets().settings.copy.to.is_empty());
        lib.use_profile(0);
        assert_eq!(lib.settings.copy, now, "and changing profile keeps it here");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_the_cloud_folders_of_a_mac() {
        let home = folder("home");
        for p in ["Library/CloudStorage/GoogleDrive-a/O meu disco", "Library/CloudStorage/GoogleDrive-b/My Drive", "Library/CloudStorage/OneDrive-Personal", "Dropbox"] {
            std::fs::create_dir_all(home.join(p)).unwrap();
        }
        let names: Vec<String> = cloud_folders(Some(&home)).into_iter().map(|p| p.0).collect();
        if !cfg!(windows) {
            assert_eq!(names, ["Google Drive (GoogleDrive-a)", "Google Drive (GoogleDrive-b)", "OneDrive", "Dropbox"]);
        }
        let info = home.join("info.json");
        std::fs::write(&info, r#"{"personal": {"path": "C:\\Users\\x\\Dropbox", "host": 1}}"#).unwrap();
        assert_eq!(dropbox_folder(&info).unwrap(), PathBuf::from(r"C:\Users\x\Dropbox"));
        std::fs::write(&info, "{}").unwrap();
        assert!(dropbox_folder(&info).is_none());
        let _ = std::fs::remove_dir_all(&home);
    }
}
