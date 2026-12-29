//! The library file on disk: opened without ever losing what is there, and saved so
//! that a crash or a power cut leaves a good copy behind.

use crate::library::{unix_now, Library};
use crate::login::Login;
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

/// A previous library may predate a revocation: what the person allowed is asked again. On
/// Android the permissions are kept apart (ADR 0006), on a computer they are in the library.
fn recovered(mut lib: Library, kept: Option<PathBuf>) -> Opened {
    lib.device_generation.clear();
    lib.settings.allow_nothing();
    Opened::Recovered { lib: Box::new(lib), kept }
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
                return recovered(lib, None);
            }
            let aside = if previous.exists() { put_aside(&previous, path).map(Some) } else { Ok(last_put_aside(path)) };
            return match aside {
                Ok(None) => Opened::New,
                Ok(Some(kept)) => match backups.iter().find_map(|p| Library::load(p)) {
                    Some(lib) => recovered(lib, Some(kept)),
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
        Some(lib) => recovered(lib, Some(kept)),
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

/// Scrub cloud credentials and device permissions from previous backups.
pub fn clean_backup(file: &Path) -> std::io::Result<()> {
    let Some(lib) = Library::load(file) else { return Ok(()) };
    if !lib.has_secrets() && lib.lan_bases.is_empty() && std::iter::once(&lib.settings).chain(lib.profiles.iter().map(|p| &p.1)).all(|s| {
        s.lan_device.is_empty() && s.lan_code.is_empty() && !s.lan_serve && s.lan_last.is_empty() && !s.midi_songs && !s.midi_sysex
    }) {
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

/// Save the library without the cloud login, which goes to `login`: a file the system does
/// not copy to the person's online backup (Android; see ADR 0002). The songs are saved even
/// if the login cannot be: that problem is what comes back inside `Ok`.
pub fn save_apart(lib: &Library, path: &Path, login: &Path) -> std::io::Result<Option<std::io::Error>> {
    let mut account = lib.login();
    let mut previous = read_login(login);
    let generation = previous.as_mut().map(|old| std::mem::take(&mut old.generation)).unwrap_or_default();
    let kept = if !generation.is_empty() && previous.as_ref() == Some(&account) {
        account.generation = generation;
        Ok(())
    } else {
        account.generation = crate::sync::new_uid();
        write_beside(&account, login).and_then(|tmp| std::fs::rename(tmp, login))
    };
    let mut copy = lib.without_secrets();
    // A failed private write leaves the old permissions on disk. Never authorise them.
    if kept.is_ok() {
        copy.device_generation.clone_from(&account.generation);
    }
    copy.revisions.clone_from(&lib.revisions);
    copy.seen_elsewhere.clone_from(&lib.seen_elsewhere);
    copy.brought.clone_from(&lib.brought);
    if kept.is_err() && lib.has_secrets() {
        // Only retain the very same login we opened, never a new one or a profile's.
        if let Some(mut old) = Library::load(path).or_else(|| Library::load(&previous_file(path))) {
            old.settings.tidy_login();
            if old.settings.cloud_url == lib.settings.cloud_url && old.settings.cloud_pass == lib.settings.cloud_pass {
                copy.restore_password(lib.settings.cloud_url.clone(), lib.settings.cloud_pass.clone());
            }
        }
    }
    if let Err(e) = save(&copy, path) {
        // The disk took neither file, and the old pair would allow again what was just taken
        // back. The login is still in memory, and goes with the next save.
        if kept.is_err() && previous.is_some_and(|old| old.allows_more_than(&account)) {
            std::fs::remove_file(login)?;
        }
        return Err(e);
    }
    // written by a version that kept the login in the library
    clean_backup(&previous_file(path))?;
    Ok(kept.err())
}

pub fn read_login(login: &Path) -> Option<Login> {
    serde_json::from_slice(&std::fs::read(login).ok()?).ok()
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
pub(crate) fn write_beside(what: &impl serde::Serialize, path: &Path) -> std::io::Result<PathBuf> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_vec_pretty(what).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("tmp");
    fill(&tmp, |f| f.write_all(&json))?;
    Ok(tmp)
}

/// Half a file is of no use, and holds the space a smaller one (the draft) could still have.
fn fill(tmp: &Path, write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut f = options.open(tmp)?;
    // private too when an older version left it behind
    let done = make_private(tmp).and_then(|()| write(&mut f)).and_then(|()| f.sync_all());
    drop(f); // Windows does not remove an open file
    if done.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    done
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
    fn a_write_that_stops_halfway_gives_the_space_back() {
        let tmp = folder("halfway").join("library.tmp");
        let full = || std::io::Error::from(std::io::ErrorKind::StorageFull);
        let r = fill(&tmp, |f| f.write_all(b"{\"songs\": [").and(Err(full())));
        assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::StorageFull);
        assert!(!tmp.exists());
        fill(&tmp, |f| f.write_all(b"{}")).unwrap();
        assert!(tmp.is_file());
    }

    /// On a computer the permissions are in the library itself: the version before may still
    /// have the ones the person took back.
    #[test]
    fn a_recovered_library_allows_nothing() {
        let d = folder("allows");
        let p = d.join("library.json");
        let mut lib = with_song("Um\n");
        (lib.settings.lan_serve, lib.settings.lan_code, lib.settings.lan_device) = (true, "old-code".into(), "this".into());
        (lib.settings.midi_songs, lib.settings.midi_sysex) = (true, true);
        save(&lib, &p).unwrap();
        lib.settings.clear_lan();
        save(&lib, &p).unwrap();
        for corrupt in [true, false] {
            if corrupt { std::fs::write(&p, "bad").unwrap() } else { std::fs::remove_file(&p).unwrap_or_default() }
            let Opened::Recovered { lib, .. } = open(&p, &[]) else { panic!("not recovered") };
            let s = &lib.settings;
            assert!(!s.lan_serve && s.lan_code.is_empty() && !s.midi_songs && !s.midi_sysex);
            assert_eq!((s.lan_device.as_str(), lib.songs[0].text.as_str()), ("this", "Um\n"));
        }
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
    fn stale_permissions_do_not_return_after_a_failed_revocation() {
        let d = folder("revoked");
        let p = d.join("files/library.json");
        let login = d.join("no_backup/login.json");
        let mut lib = with_song("Um\n");
        lib.settings.lan_serve = true;
        lib.settings.midi_songs = true;
        lib.settings.midi_sysex = true;
        assert!(save_apart(&lib, &p, &login).unwrap().is_none());
        lib.settings.clear_lan();
        std::fs::create_dir(login.with_extension("tmp")).unwrap();
        assert!(save_apart(&lib, &p, &login).unwrap().is_some());
        let mut back = Library::load(&p).unwrap();
        back.restore_login(read_login(&login).unwrap());
        assert!(!back.settings.lan_serve && !back.settings.midi_songs && !back.settings.midi_sysex);
        for corrupt in [false, true] {
            if corrupt {
                std::fs::write(&p, "bad").unwrap();
            } else {
                std::fs::remove_file(&p).unwrap();
            }
            let Opened::Recovered { mut lib, .. } = open(&p, &[]) else { panic!("no recovery") };
            lib.restore_login(read_login(&login).unwrap());
            assert!(!lib.settings.lan_serve && !lib.settings.midi_songs && !lib.settings.midi_sysex);
        }
    }

    #[test]
    fn a_revocation_no_file_could_take_still_holds() {
        let d = folder("full");
        let p = d.join("files/library.json");
        let login = d.join("no_backup/login.json");
        let mut lib = with_song("Um\n");
        (lib.settings.lan_serve, lib.settings.lan_code, lib.settings.midi_sysex) = (true, "123456".into(), true);
        assert!(save_apart(&lib, &p, &login).unwrap().is_none());
        lib.settings.clear_lan();
        for f in [&login, &p] {
            std::fs::create_dir(f.with_extension("tmp")).unwrap();
        }
        assert!(save_apart(&lib, &p, &login).is_err());
        let mut back = Library::load(&p).unwrap();
        if let Some(kept) = read_login(&login) {
            back.restore_login(kept);
        }
        assert!(!back.settings.lan_serve && back.settings.lan_code.is_empty() && !back.settings.midi_sysex);
    }

    #[test]
    fn device_permissions_stay_out_of_android_backups() {
        let d = folder("device");
        let p = d.join("files/library.json");
        let login = d.join("no_backup/login.json");
        let mut lib = with_song("Um\n");
        lib.settings.lan_code = "local-code".into();
        lib.settings.lan_serve = true;
        lib.settings.midi_songs = true;
        lib.settings.midi_sysex = true;
        lib.lan_bases.insert("device".into(), Default::default());
        save(&lib, &p).unwrap();
        assert!(save_apart(&lib, &p, &login).unwrap().is_none());
        for f in [&p, &previous_file(&p)] {
            let copy = Library::load(f).unwrap();
            assert!(copy.settings.lan_code.is_empty() && !copy.settings.lan_serve);
            assert!(!copy.settings.midi_songs && !copy.settings.midi_sysex);
            assert!(copy.lan_bases.is_empty() && !copy.songs.is_empty());
        }
        let mut back = Library::load(&p).unwrap();
        back.restore_login(read_login(&login).unwrap());
        assert!(back.settings.lan_serve && back.settings.midi_sysex && back.lan_bases.contains_key("device"));
    }

    #[test]
    fn the_login_stays_out_of_the_files_the_system_copies() {
        let d = folder("apart");
        let (files, login) = (d.join("files"), d.join("no_backup/login.json"));
        let p = files.join("library.json");
        let mut lib = with_song("Um\n");
        for no_scheme in ["ana:CHAVE@nuvem.pt/palco", "ana:CHAVE@nuvem.pt"] {
            lib.settings.cloud_url = no_scheme.into();
            assert!(!lib.without_secrets().settings.cloud_url.contains("CHAVE"));
        }
        lib.settings.cloud_url = "https://ana:CHAVE@nuvem.pt/palco".into();
        lib.settings.cloud_pass = "SEGREDO".into();
        save(&lib, &p).unwrap(); // an older version
        assert!(save_apart(&lib, &p, &login).unwrap().is_none());
        for f in std::fs::read_dir(&files).unwrap() {
            let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
            assert!(text.contains("Um") && !text.contains("SEGREDO") && !text.contains("CHAVE"));
        }
        let mut back = Library::load(&p).unwrap();
        back.restore_login(read_login(&login).unwrap());
        assert_eq!((back.settings.cloud_url.as_str(), back.settings.cloud_pass.as_str()), ("https://nuvem.pt/palco", "SEGREDO"));
        // not for another server
        let mut other = Library::default();
        other.settings.cloud_url = "https://outra.pt".into();
        other.restore_login(read_login(&login).unwrap());
        assert!(!other.has_secrets());
        // forgotten here, forgotten there
        back.settings.cloud_pass.clear();
        assert!(save_apart(&back, &p, &login).unwrap().is_none());
        assert!(!std::fs::read_to_string(&login).unwrap().contains("SEGREDO"));
    }

    #[test]
    fn songs_are_saved_even_when_the_login_cannot_be() {
        let d = folder("no-login");
        let (p, login) = (d.join("library.json"), d.join("login.json"));
        std::fs::create_dir(&login).unwrap();
        assert!(save_apart(&with_song("Um\n"), &p, &login).unwrap().is_some());
        assert_eq!(Library::load(&p).unwrap().songs[0].text, "Um\n");
    }

    #[test]
    fn a_failed_migration_never_puts_a_new_password_in_the_library() {
        let d = folder("login-changed");
        let (p, login) = (d.join("library.json"), d.join("login.json"));
        std::fs::create_dir(&login).unwrap();
        let mut lib = with_song("Um\n");
        lib.settings.cloud_url = "https://nuvem.pt/".into();
        lib.settings.cloud_pass = "antiga".into();
        save(&lib, &p).unwrap();
        lib.upgrade();
        assert!(save_apart(&lib, &p, &login).unwrap().is_some());
        assert_eq!(Library::load(&p).unwrap().settings.cloud_pass, "antiga");

        lib.settings.cloud_pass = "nova".into();
        lib.settings.password_typed();
        lib.add_song("Dois\n".into());
        assert!(save_apart(&lib, &p, &login).unwrap().is_some());
        assert_eq!(Library::load(&p).unwrap().songs.len(), 2);
        for file in [p.clone(), previous_file(&p)] {
            assert!(!Library::load(&file).unwrap().has_secrets());
        }
        std::fs::remove_dir(&login).unwrap();
        assert!(save_apart(&lib, &p, &login).unwrap().is_none());
        let mut back = Library::load(&p).unwrap();
        back.restore_login(read_login(&login).unwrap());
        assert_eq!(back.settings.cloud_pass, "nova");
    }

    #[test]
    fn a_login_that_cannot_be_moved_is_not_lost() {
        let d = folder("login-stays");
        let (files, login) = (d.join("files"), d.join("login.json"));
        let p = files.join("library.json");
        std::fs::create_dir(&login).unwrap();
        let mut lib = with_song("Um\n");
        lib.settings.cloud_pass = "SEGREDO".into();
        save(&lib, &p).unwrap(); // an older version
        lib.add_song("Dois\n".into());
        // only the previous version has it: the library itself was lost
        std::fs::rename(&p, previous_file(&p)).unwrap();
        for _ in 0..2 {
            assert!(save_apart(&lib, &p, &login).unwrap().is_some());
            let back = Library::load(&p).unwrap();
            assert_eq!((back.songs.len(), back.settings.cloud_pass.as_str()), (2, "SEGREDO"));
        }
        std::fs::remove_dir(&login).unwrap();
        assert!(save_apart(&lib, &p, &login).unwrap().is_none());
        assert!(std::fs::read_to_string(&login).unwrap().contains("SEGREDO"));
        for f in std::fs::read_dir(&files).unwrap() {
            assert!(!std::fs::read_to_string(f.unwrap().path()).unwrap().contains("SEGREDO"));
        }
    }

    #[test]
    fn a_backup_finds_attached_files_with_long_names() {
        let d = folder("long-names");
        let long = format!("{}.pdf", "a".repeat(220));
        std::fs::write(d.join(&long), "x").unwrap();
        let mut backup = with_song("Um\n");
        for path in [format!("/outro/{long}"), "/outro/../b.pdf".into()] {
            backup.songs[0].files.push(serde_json::from_value(serde_json::json!({ "path": path, "name": "", "kind": "Pdf" })).unwrap());
        }
        let mut lib = Library::default();
        lib.restore_from(backup, &d);
        let paths: Vec<_> = lib.songs[0].files.iter().map(|f| PathBuf::from(&f.path)).collect();
        assert_eq!(paths, [d.join(&long), d.join("b.pdf")]);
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
