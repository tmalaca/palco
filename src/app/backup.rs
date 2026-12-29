//! Full backups in one file (`.palcobackup`, a ZIP: `palco-biblioteca.json` and the
//! attached files in `anexos/`), saved wherever the person picks: on a phone the
//! system's "save to" screen lists Google Drive, Dropbox, OneDrive… (the apps installed);
//! on a computer a save dialog (a Dropbox or Google Drive folder keeps it in the cloud).
//! Picking that file again (Restore ▸ from a file, or Import) brings it back.

use super::*;
use std::io::{Read, Write};

pub const BACKUP_EXT: &str = "palcobackup";
use crate::importer::BACKUP_ENTRY as LIB_ENTRY;

/// The whole library (recycle bin too) and its attached files, without any password. Also
/// how many files could not be read.
pub fn backup_zip(lib: &Library) -> Result<(Vec<u8>, usize), String> {
    let lib = lib.without_secrets();
    let mut missing = std::collections::HashSet::new();
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        z.start_file(LIB_ENTRY, opt).map_err(|e| e.to_string())?;
        z.write_all(serde_json::to_string_pretty(&lib).unwrap_or_default().as_bytes()).map_err(|e| e.to_string())?;
        let mut done = std::collections::HashSet::new();
        for s in lib.songs.iter().chain(lib.trash.iter().map(|t| &t.song)) {
            for f in &s.files {
                let name = crate::sync::file_name(&f.path);
                if done.contains(&name) {
                    continue;
                }
                let Ok(b) = std::fs::read(&f.path) else {
                    // on a tablet a recording is only a mention of the computer's
                    if crate::sync::KEEPS_AUDIO || !crate::sync::is_audio(&name) {
                        missing.insert(name);
                    }
                    continue;
                };
                missing.remove(&name);
                done.insert(name.clone());
                // pictures and sound are already compressed
                let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
                z.start_file(format!("anexos/{name}"), stored).map_err(|e| e.to_string())?;
                z.write_all(&b).map_err(|e| e.to_string())?;
            }
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok((buf.into_inner(), missing.len()))
}

/// Is this a Palco backup? Then its library (attached files not yet unpacked). Also the
/// copies Palco keeps by itself, which are only the library ("palco-antes-de-restaurar.json").
pub fn read_backup(bytes: &[u8]) -> Option<Library> {
    if !crate::importer::is_zip(bytes) {
        let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        // any other JSON would be read as an empty library
        return (v["songs"].is_array() && v["sets"].is_array() && v["settings"].is_object()).then(|| serde_json::from_value(v).ok()).flatten();
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut f = z.by_name(LIB_ENTRY).ok()?;
    let mut t = String::new();
    f.by_ref().take(200 << 20).read_to_string(&mut t).ok()?;
    serde_json::from_str(&t).ok()
}

/// Unpack the backup's attached files into `files_dir`. A file that is already there under
/// that name stays: file names are unique, so it is the same one.
pub fn unpack_files(bytes: &[u8], files_dir: &Path) -> std::io::Result<()> {
    if !crate::importer::is_zip(bytes) {
        return Ok(()); // only the library
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(files_dir)?;
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(std::io::Error::other)?;
        let name = f.name().to_string();
        let Some(file) = name.strip_prefix("anexos/").filter(|n| !n.starts_with('.') && crate::sync::file_name(n) == **n) else { continue };
        let to = files_dir.join(file);
        if to.exists() {
            continue;
        }
        let part = files_dir.join(format!(".{}.part", crate::sync::new_uid()));
        let done = std::fs::File::create(&part).and_then(|mut out| std::io::copy(&mut f.take(2 << 30), &mut out)).and_then(|_| std::fs::rename(&part, &to));
        if done.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        done?;
    }
    Ok(())
}

impl PalcoApp {
    pub(super) fn backup_row(&mut self, ui: &mut Ui, now: f64) {
        if menu_row(ui, tr("Guardar cópia no Google Drive, Dropbox…"), "").clicked() {
            self.save_backup_to(now);
        }
        ui.label(RichText::new(tr("Uma cópia completa (músicas, alinhamentos, partituras e faixas) num só ficheiro, guardada onde escolher: Google Drive, Dropbox, OneDrive ou outra app instalada. Para a trazer de volta: Restaurar › de um ficheiro.")).size(12.0).color(DARK_LABEL));
    }

    /// "Save a backup to…": the file goes where the person chooses.
    pub(super) fn save_backup_to(&mut self, now: f64) {
        let (bytes, missing) = match backup_zip(&self.lib) {
            Ok(b) => b,
            Err(e) => {
                self.toast(crate::tf!("Erro: {e}"), now);
                return;
            }
        };
        let name = format!("Palco-copia-{}.{BACKUP_EXT}", chrono::Local::now().format("%Y-%m-%d"));
        let tmp = self.files_dir().join("copias").join(&name);
        if let Err(e) = std::fs::create_dir_all(tmp.parent().unwrap_or(Path::new("."))).and_then(|_| std::fs::write(&tmp, &bytes)) {
            self.toast(crate::tf!("Erro: {e}"), now);
            return;
        }
        let lacking = if missing > 0 { crate::tf!("Faltam {missing} ficheiros na cópia: não foi possível lê-los") } else { String::new() };
        if missing > 0 {
            self.toast(lacking.clone(), now);
        }
        // phone: the system's save screen (Google Drive, Dropbox… when installed)
        self.next_token += 1;
        if crate::ime::save(self.next_token, &tmp.to_string_lossy(), &name, "application/zip") {
            return;
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let start = self.export_dir.clone().unwrap_or_default();
            if let Some(dest) = rfd::FileDialog::new().set_title(tr("Guardar cópia de segurança")).set_directory(start).set_file_name(&name).add_filter("Palco", &[BACKUP_EXT]).save_file() {
                let msg = match std::fs::copy(&tmp, &dest) {
                    Ok(_) if missing > 0 => lacking,
                    Ok(_) => crate::tf!("Cópia guardada em {}", dest.display()),
                    Err(e) => crate::tf!("Erro: {e}"),
                };
                self.toast(msg, now);
            }
            let _ = std::fs::remove_file(&tmp); // our own temporary copy, also when cancelled
            return;
        }
        #[allow(unreachable_code)]
        {
            self.toast(crate::tf!("Cópia guardada em {}", tmp.display()), now);
        }
    }

    /// A picked file that is a Palco backup: show it in Restore (nothing changes yet).
    pub(super) fn offer_restore(&mut self, path: &Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else { return false };
        let Some(lib) = read_backup(&bytes) else { return false };
        let when = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| library::format_date_time(d.as_secs())).unwrap_or_default();
        let name = Self::picked_name(path.file_name().and_then(|n| n.to_str()).unwrap_or("")).to_string();
        self.pending_restore = Some(PendingRestore { name, when, songs: lib.songs.len(), sets: lib.sets.len(), bytes });
        self.panel = Some(Panel::Restore);
        true
    }

    /// Put the picked backup in place of the library (the current one is kept as a file).
    pub(super) fn restore_pending(&mut self, now: f64) {
        let Some(p) = self.pending_restore.take() else { return };
        let dir = self.files_dir();
        let Some(lib) = read_backup(&p.bytes) else {
            self.toast(tr("Não foi possível ler a cópia"), now);
            return;
        };
        if self.look_only {
            return self.restore_library(lib, now); // it says why not, and no file is unpacked
        }
        if let Err(e) = unpack_files(&p.bytes, &dir) {
            self.toast(crate::tf!("Erro: {e}"), now);
            return;
        }
        self.restore_library(lib, now);
    }

    /// Go back to a backup, keeping a copy of what there is now.
    pub(super) fn restore_library(&mut self, backup: Library, now: f64) {
        if let Err(e) = self.keep_copy("palco-antes-de-restaurar.json") {
            self.toast(crate::tf!("Nada foi trocado: não consegui guardar antes a biblioteca atual ({e})"), now);
            return;
        }
        let dir = self.files_dir();
        self.lib.restore_from(backup, &dir);
        self.sheet.forget();
        self.dirty = true;
        self.active_set = None;
        self.paused_set = None;
        self.desk.inspection = None;
        match self.lib.songs.first().map(|s| s.id) {
            Some(id) => self.open_song(id, now),
            None => self.current = None,
        }
        self.panel = None;
        self.toast(tr("Cópia restaurada"), now);
    }
}

/// A backup file picked to restore, waiting for "Restore".
pub(crate) struct PendingRestore {
    pub name: String,
    pub when: String,
    pub songs: usize,
    pub sets: usize,
    pub bytes: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picker_number_is_not_shown() {
        assert_eq!(PalcoApp::picked_name("1798304788687-teste-windows.palcobackup"), "teste-windows.palcobackup");
        assert_eq!(PalcoApp::picked_name("palco-in-1798304788687-a.pdf"), "a.pdf");
        assert_eq!(PalcoApp::picked_name("2026-concerto.pdf"), "2026-concerto.pdf");
    }

    #[test]
    fn a_backup_holds_the_songs_sets_and_files() {
        let dir = std::env::temp_dir().join(format!("palco-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sheet = dir.join("folha.pdf");
        std::fs::write(&sheet, b"%PDF-1.4 x").unwrap();
        let mut lib = Library::default();
        let a = lib.add_song("Uma\n\n[C]la\n".into());
        lib.song_mut(a).unwrap().files.push(crate::song::Attachment { name: "folha.pdf".into(), path: sheet.to_string_lossy().into_owned(), kind: crate::sheet::FileKind::Pdf });
        lib.sets.push(library::SongSet { name: "Domingo".into(), songs: vec![a], ..Default::default() });
        lib.settings.cloud_pass = "segredo".into();
        let gone = crate::song::Attachment { name: "x.pdf".into(), path: dir.join("x.pdf").to_string_lossy().into_owned(), kind: crate::sheet::FileKind::Pdf };
        lib.song_mut(a).unwrap().files.push(gone);
        let old = dir.join("velha.pdf");
        std::fs::write(&old, b"velha").unwrap();
        let mut trashed = lib.songs[0].clone();
        trashed.files[0].path = old.to_string_lossy().into_owned();
        lib.trash.push(library::TrashItem { song: trashed, deleted: 1 });
        let (z, missing) = backup_zip(&lib).unwrap();
        assert_eq!(missing, 1, "said, not hidden");
        assert!(!String::from_utf8_lossy(&z).contains("segredo"));
        unpack_files(&z, &dir.join("restored")).unwrap();
        let mut back = Library::default();
        back.restore_from(read_backup(&z).unwrap(), &dir.join("restored"));
        assert_eq!((back.songs.len(), back.sets[0].name.as_str()), (1, "Domingo"));
        let p = std::path::PathBuf::from(&back.songs[0].files[0].path);
        assert!(p.starts_with(dir.join("restored")));
        assert_eq!(std::fs::read(&p).unwrap(), b"%PDF-1.4 x");
        assert!(dir.join("restored/velha.pdf").exists());
        // a ZIP that is not a Palco backup
        assert!(read_backup(b"PK\x03\x04 nothing").is_none());
        // a backup made on Windows and restored elsewhere
        let mut win = Library::default();
        let id = win.add_song("Duas\n".into());
        win.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "f".into(), path: r"C:\Palco\anexos\folha.pdf".into(), kind: crate::sheet::FileKind::Pdf });
        let to = dir.join("tablet");
        let mut back = Library::default();
        back.restore_from(read_backup(&backup_zip(&win).unwrap().0).unwrap(), &to);
        assert_eq!(Path::new(&back.songs[0].files[0].path), to.join("folha.pdf"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
