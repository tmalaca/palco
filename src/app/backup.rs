//! Full backups in one file (`.palcobackup`, a ZIP: `palco-biblioteca.json` and the
//! attached files in `anexos/`), saved wherever the person picks: on a phone the
//! system's "save to" screen lists Google Drive, Dropbox, OneDrive… (the apps installed);
//! on a computer a save dialog (a Dropbox or Google Drive folder keeps it in the cloud).
//! Picking that file again (Restore ▸ from a file, or Import) brings it back.

use super::*;
use std::io::{Read, Write};

pub const BACKUP_EXT: &str = "palcobackup";
const LIB_ENTRY: &str = "palco-biblioteca.json";

/// The whole library and its attached files, without any password.
pub fn backup_zip(lib: &Library) -> Result<Vec<u8>, String> {
    let mut lib = lib.clone();
    super::connect::strip_passwords(&mut lib);
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        z.start_file(LIB_ENTRY, opt).map_err(|e| e.to_string())?;
        z.write_all(serde_json::to_string_pretty(&lib).unwrap_or_default().as_bytes()).map_err(|e| e.to_string())?;
        let mut done = std::collections::HashSet::new();
        for s in &lib.songs {
            for f in &s.files {
                let name = crate::sync::file_name(&f.path);
                if !done.insert(name.clone()) {
                    continue;
                }
                if let Ok(b) = std::fs::read(&f.path) {
                    // pictures and sound are already compressed
                    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
                    z.start_file(format!("anexos/{name}"), stored).map_err(|e| e.to_string())?;
                    z.write_all(&b).map_err(|e| e.to_string())?;
                }
            }
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

/// Is this a Palco backup? Then its library (attached files not yet unpacked).
pub fn read_backup(bytes: &[u8]) -> Option<Library> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut f = z.by_name(LIB_ENTRY).ok()?;
    let mut t = String::new();
    f.by_ref().take(200 << 20).read_to_string(&mut t).ok()?;
    serde_json::from_str(&t).ok()
}

/// The backup's library with its attached files unpacked into `files_dir`.
pub fn unpack_backup(bytes: &[u8], files_dir: &Path) -> Option<Library> {
    let mut lib = read_backup(bytes)?;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let _ = std::fs::create_dir_all(files_dir);
    for i in 0..z.len() {
        let Ok(mut f) = z.by_index(i) else { continue };
        let name = f.name().to_string();
        let Some(file) = name.strip_prefix("anexos/").filter(|n| !n.is_empty() && !n.contains('/') && !n.contains('\\') && !n.starts_with('.')) else { continue };
        let mut data = Vec::new();
        if f.by_ref().take(2 << 30).read_to_end(&mut data).is_ok() {
            let _ = std::fs::write(files_dir.join(file), data);
        }
    }
    for s in &mut lib.songs {
        for f in &mut s.files {
            f.path = files_dir.join(crate::sync::file_name(&f.path)).to_string_lossy().into_owned();
        }
    }
    Some(lib)
}

impl PalcoApp {
    /// "Save a backup to…": the file goes where the person chooses.
    pub(super) fn save_backup_to(&mut self, now: f64) {
        let bytes = match backup_zip(&self.lib) {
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
        // phone: the system's save screen (Google Drive, Dropbox… when installed)
        // not "application/zip": Android would add ".zip" to the name
        self.save_as(tmp, &name, "application/octet-stream", now);
    }

    /// A picked file that is a Palco backup: show it in Restore (nothing changes yet).
    pub(super) fn offer_restore(&mut self, path: &Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else { return false };
        if !crate::importer::is_zip(&bytes) {
            return false;
        }
        let Some(lib) = read_backup(&bytes) else { return false };
        let when = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| library::format_date_time(d.as_secs())).unwrap_or_default();
        let name = Self::picked_name(path.file_name().and_then(|n| n.to_str()).unwrap_or("")).to_string();
        self.pending_restore = Some(PendingRestore { name, when, songs: lib.songs.len(), sets: lib.sets.iter().filter(|s| !s.folder).count(), bytes });
        self.panel = Some(Panel::Restore);
        true
    }

    /// Put the picked backup in place of the library (the current one is kept as a file).
    pub(super) fn restore_pending(&mut self, now: f64) {
        let Some(p) = self.pending_restore.take() else { return };
        let dir = self.files_dir();
        let Some(mut lib) = unpack_backup(&p.bytes, &dir) else {
            self.toast(tr("Não foi possível ler a cópia"), now);
            return;
        };
        if let Some(d) = &self.export_dir {
            let _ = std::fs::create_dir_all(d);
            let _ = std::fs::write(d.join("palco-antes-de-restaurar.json"), serde_json::to_string_pretty(&self.lib).unwrap_or_default());
        }
        // this device's own settings stay (password, language…)
        lib.settings = self.lib.settings.clone();
        lib.sync_bases = self.lib.sync_bases.clone();
        self.lib = lib;
        self.sheet.forget();
        self.dirty = true;
        self.active_set = None;
        self.paused_set = None;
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
        let z = backup_zip(&lib).unwrap();
        assert!(!String::from_utf8_lossy(&z).contains("segredo"));
        let back = unpack_backup(&z, &dir.join("restored")).unwrap();
        assert_eq!((back.songs.len(), back.sets[0].name.as_str()), (1, "Domingo"));
        let p = std::path::PathBuf::from(&back.songs[0].files[0].path);
        assert_eq!(std::fs::read(&p).unwrap(), b"%PDF-1.4 x");
        // a ZIP that is not a Palco backup
        assert!(read_backup(b"PK\x03\x04 nothing").is_none());
        // a backup made on Windows and restored elsewhere
        let mut win = Library::default();
        let id = win.add_song("Duas\n".into());
        win.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "f".into(), path: r"C:\Palco\anexos\folha.pdf".into(), kind: crate::sheet::FileKind::Pdf });
        let to = dir.join("tablet");
        let back = unpack_backup(&backup_zip(&win).unwrap(), &to).unwrap();
        assert_eq!(Path::new(&back.songs[0].files[0].path), to.join("folha.pdf"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
