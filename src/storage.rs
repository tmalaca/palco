//! The library file on disk: opened without ever losing what is there, and saved so
//! that a crash or a power cut leaves a good copy behind.

use crate::library::{unix_now, Library};
use std::io::Write;
use std::path::{Path, PathBuf};

/// What was found when opening the library.
#[derive(Debug)]
pub enum Opened {
    /// no library yet: first start
    New,
    Loaded(Box<Library>),
    /// the file was damaged or missing; this is the newest good copy. `kept` is where the
    /// damaged file was put aside.
    Recovered { lib: Box<Library>, kept: Option<PathBuf> },
    /// damaged, and no copy could be read; the damaged file was put aside
    Lost { kept: PathBuf },
    /// the file is there but cannot be read or put aside: it must not be written over
    Unreadable(String),
}

/// The version before the last save, next to the library.
pub fn previous_file(path: &Path) -> PathBuf {
    path.with_extension("anterior.json")
}

/// Open the library at `path`. If it is damaged it is renamed (never deleted) and the
/// previous version, then each of `backups`, is tried.
pub fn open(path: &Path, backups: &[PathBuf]) -> Opened {
    let previous = previous_file(path);
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // stopped between the two renames of `save`, or before saving what was recovered
            if let Some(lib) = Library::load(&previous) {
                return Opened::Recovered { lib: Box::new(lib), kept: None };
            }
            let aside = if previous.exists() { put_aside(&previous, path).map(Some) } else { Ok(last_put_aside(path)) };
            return match aside {
                Ok(None) => Opened::New,
                Ok(Some(kept)) => match backups.iter().find_map(|p| Library::load(p)) {
                    Some(lib) => Opened::Recovered { lib: Box::new(lib), kept: Some(kept) },
                    None => Opened::Lost { kept },
                },
                Err(e) => Opened::Unreadable(e.to_string()),
            };
        }
        Err(e) => return Opened::Unreadable(e.to_string()),
    };
    if let Ok(lib) = serde_json::from_slice::<Library>(&bytes) {
        return Opened::Loaded(Box::new(lib));
    }
    let kept = match put_aside(path, path) {
        Ok(k) => k,
        Err(e) => return Opened::Unreadable(e.to_string()),
    };
    // the next saves would write over it
    if previous.exists() && Library::load(&previous).is_none() {
        if let Err(e) = put_aside(&previous, path) {
            return Opened::Unreadable(e.to_string());
        }
    }
    match std::iter::once(&previous).chain(backups).find_map(|p| Library::load(p)) {
        Some(lib) => Opened::Recovered { lib: Box::new(lib), kept: Some(kept) },
        None => Opened::Lost { kept },
    }
}

/// The newest damaged file put aside earlier.
fn last_put_aside(library: &Path) -> Option<PathBuf> {
    let files = std::fs::read_dir(library.parent()?).ok()?.filter_map(|e| e.ok().map(|e| e.path()));
    files.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("library-danificada-"))).max()
}

/// Only this user may read it: it may hold the cloud login.
fn make_private(file: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600))?;
    }
    let _ = file;
    Ok(())
}

/// Take the cloud password out of a backup made by an older version. Anything that is not
/// a library with a password in it is left as it is.
pub fn clean_backup(file: &Path) -> std::io::Result<()> {
    let Some(lib) = Library::load(file) else { return Ok(()) };
    if !lib.has_secrets() {
        return Ok(());
    }
    std::fs::rename(write_beside(&lib.without_secrets(), file)?, file)
}

/// Rename `file` to a free "library-danificada-<time>.json" beside `library`.
fn put_aside(file: &Path, library: &Path) -> std::io::Result<PathBuf> {
    let t = unix_now();
    let kept = (0..)
        .map(|n| library.with_file_name(if n == 0 { format!("library-danificada-{t}.json") } else { format!("library-danificada-{t}-{n}.json") }))
        .find(|p| !p.exists())
        .expect("a free name");
    std::fs::rename(file, &kept)?;
    if kept.is_file() {
        make_private(&kept)?;
    }
    Ok(kept)
}

/// Save the library, keeping the version it replaces.
pub fn save(lib: &Library, path: &Path) -> std::io::Result<()> {
    let tmp = write_beside(lib, path)?;
    if path.exists() {
        make_private(path)?;
        std::fs::rename(path, previous_file(path))?;
    }
    std::fs::rename(tmp, path)
}

/// Save a copy outside the app's own folder (backups): without the cloud password, and
/// with the copy it replaces kept as "<name>-anterior.json".
pub fn save_backup(lib: &Library, path: &Path) -> std::io::Result<()> {
    clean_backup(path)?;
    let tmp = write_beside(&lib.without_secrets(), path)?;
    if path.exists() {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("palco");
        std::fs::rename(path, path.with_file_name(format!("{stem}-anterior.json")))?;
    }
    std::fs::rename(tmp, path)
}

/// Write the whole file under a temporary name and wait for it to reach the disk.
fn write_beside(lib: &Library, path: &Path) -> std::io::Result<PathBuf> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_vec_pretty(lib).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    make_private(&tmp)?;
    f.write_all(&json)?;
    f.sync_all()?;
    Ok(tmp)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new empty folder for one test.
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("palco-test-{name}-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn with_song(text: &str) -> Library {
        let mut l = Library::default();
        l.add_song(text.into());
        l
    }

    #[test]
    fn first_start_is_new() {
        let d = folder("new");
        assert!(matches!(open(&d.join("library.json"), &[]), Opened::New));
    }

    #[test]
    fn a_damaged_library_is_kept_and_the_previous_version_comes_back() {
        let d = folder("damaged");
        let p = d.join("library.json");
        save(&with_song("Antiga\n"), &p).unwrap();
        save(&with_song("Nova\n"), &p).unwrap();
        std::fs::write(&p, "{\"songs\": [").unwrap();
        let Opened::Recovered { lib, kept: Some(kept) } = open(&p, &[]) else { panic!("not recovered") };
        assert_eq!(lib.songs[0].text, "Antiga\n");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{\"songs\": [");
        // saving afterwards touches neither the damaged file nor the good copy
        save(&lib, &p).unwrap();
        assert!(kept.exists());
        assert!(Library::load(&previous_file(&p)).is_some());
    }

    #[test]
    fn without_a_previous_version_the_weekly_backup_is_used() {
        let d = folder("weekly");
        let (p, b) = (d.join("library.json"), d.join("copia.json"));
        save_backup(&with_song("Da cópia\n"), &b).unwrap();
        std::fs::write(&p, "").unwrap();
        let Opened::Recovered { lib, .. } = open(&p, &[b]) else { panic!("not recovered") };
        assert_eq!(lib.songs[0].text, "Da cópia\n");
    }

    #[test]
    fn when_both_copies_are_damaged_both_stay() {
        let d = folder("both");
        let p = d.join("library.json");
        std::fs::write(&p, "lixo 1").unwrap();
        std::fs::write(previous_file(&p), "lixo 2").unwrap();
        assert!(matches!(open(&p, &[]), Opened::Lost { .. }));
        for _ in 0..3 {
            save(&with_song("Um\n"), &p).unwrap();
        }
        let all: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap()).collect();
        assert!(["lixo 1", "lixo 2"].iter().all(|t| all.iter().any(|a| a == t)));
    }

    #[test]
    fn with_no_copy_at_all_the_damaged_file_still_stays() {
        let d = folder("lost");
        let p = d.join("library.json");
        std::fs::write(&p, "lixo").unwrap();
        let Opened::Lost { kept } = open(&p, &[]) else { panic!("should be lost") };
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "lixo");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_alone() {
        let d = folder("unreadable");
        let p = d.join("library.json");
        std::fs::create_dir(&p).unwrap(); // reading a folder fails, but it is not "missing"
        assert!(matches!(open(&p, &[]), Opened::Unreadable(_)));
        assert!(p.is_dir());
    }

    #[test]
    fn a_stop_in_the_middle_of_saving_is_recovered() {
        let d = folder("middle");
        let p = d.join("library.json");
        save(&with_song("Inteira\n"), &p).unwrap();
        std::fs::rename(&p, previous_file(&p)).unwrap();
        let Opened::Recovered { lib, kept: None } = open(&p, &[]) else { panic!("not recovered") };
        assert_eq!(lib.songs[0].text, "Inteira\n");
    }

    #[test]
    fn a_recovery_that_was_never_saved_is_recovered_again() {
        let d = folder("again");
        let (p, b) = (d.join("library.json"), d.join("copia.json"));
        save_backup(&with_song("Da cópia\n"), &b).unwrap();
        std::fs::write(&p, "lixo").unwrap();
        for _ in 0..2 {
            let Opened::Recovered { lib, kept: Some(_) } = open(&p, std::slice::from_ref(&b)) else { panic!("not recovered") };
            assert_eq!(lib.songs[0].text, "Da cópia\n");
        }
    }

    #[test]
    fn a_backup_from_an_older_version_loses_its_password() {
        let d = folder("old-backup");
        let p = d.join("copia.json");
        let mut old = with_song("Antiga\n");
        old.settings.cloud_pass = "SEGREDO".into();
        std::fs::write(&p, serde_json::to_string(&old).unwrap()).unwrap();
        save_backup(&with_song("Nova\n"), &p).unwrap();
        assert_eq!(Library::load(&d.join("copia-anterior.json")).unwrap().songs[0].text, "Antiga\n");
        assert_eq!(Library::load(&p).unwrap().songs[0].text, "Nova\n");
        for f in std::fs::read_dir(&d).unwrap() {
            assert!(!std::fs::read_to_string(f.unwrap().path()).unwrap().contains("SEGREDO"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_the_library() {
        use std::os::unix::fs::PermissionsExt;
        let d = folder("private");
        let p = d.join("library.json");
        let open_to_all = |f: &Path, text: &str| {
            std::fs::write(f, text).unwrap();
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o644)).unwrap();
        };
        open_to_all(&p, "lixo");
        open(&p, &[]);
        open_to_all(&p, "{}");
        save(&with_song("Um\n"), &p).unwrap();
        for f in std::fs::read_dir(&d).unwrap() {
            assert_eq!(f.unwrap().metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_backup_keeps_the_one_before_and_has_no_password() {
        let d = folder("backup");
        let p = d.join("copia.json");
        let mut a = with_song("Primeira\n");
        a.settings.cloud_pass = "SEGREDO".into();
        save_backup(&a, &p).unwrap();
        save_backup(&with_song("Segunda\n"), &p).unwrap();
        let before = std::fs::read_to_string(d.join("copia-anterior.json")).unwrap();
        assert!(before.contains("Primeira") && !before.contains("SEGREDO"));
    }
}
