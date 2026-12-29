//! Computers: one Palco at a time, and files opened with it.
//!
//! Two windows would both write the same library, and the last one to close would undo what
//! was done in the other. So the first Palco keeps a file locked in the library's folder;
//! a second one leaves the files it was asked to open in a small "inbox" there and closes,
//! and the first one opens them and comes to the front.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant, SystemTime};

/// Held for as long as this Palco is open.
pub struct Only {
    _lock: File,
}

/// Whether this Palco may write the library.
pub enum Claim {
    /// it is the only one open, for as long as this is kept
    Only(Only),
    /// another one took the files: close
    Taken,
    /// the folder cannot say (some network ones cannot lock files): look, and write nothing
    Unknown(String),
}

fn inbox(dir: &Path) -> PathBuf {
    dir.join("abrir")
}

/// Leave `files` (possibly none: "just come to the front") for the Palco that is open.
fn hand_over(dir: &Path, files: &[PathBuf]) -> std::io::Result<PathBuf> {
    let inbox = inbox(dir);
    std::fs::create_dir_all(&inbox)?;
    let text = files.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>().join("\n");
    let name = std::process::id().to_string();
    // written under another name first, so it is never read half done
    let part = inbox.join(format!("{name}.part"));
    let full = inbox.join(format!("{name}.txt"));
    std::fs::write(&part, text)?;
    std::fs::rename(&part, &full)?;
    Ok(full)
}

pub fn claim(dir: &Path, files: &[PathBuf]) -> Claim {
    let _ = std::fs::create_dir_all(dir);
    let lock = match File::options().create(true).truncate(false).write(true).open(dir.join("palco.aberto")) {
        Ok(lock) => lock,
        Err(e) => return Claim::Unknown(e.to_string()),
    };
    let mut left: Option<PathBuf> = None;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => {
                // the other one was closing: what was left for it is opened here
                if let Some(f) = &left {
                    let _ = std::fs::remove_file(f);
                }
                return Claim::Only(Only { _lock: lock });
            }
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(e)) => return Claim::Unknown(e.to_string()),
        }
        match &left {
            None => {
                #[cfg(windows)]
                unsafe {
                    // let the open window come to the front
                    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                match hand_over(dir, files) {
                    Ok(f) => left = Some(f),
                    Err(_) => return Claim::Taken,
                }
            }
            Some(f) if !f.exists() || start.elapsed() > Duration::from_secs(10) => return Claim::Taken,
            Some(_) => {}
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The files other starts leave in the inbox, oldest first. `woke` runs after each delivery.
pub fn watch(dir: &Path, woke: impl Fn() + Send + 'static) -> Receiver<Vec<PathBuf>> {
    let inbox = inbox(dir);
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new().name("abrir".into()).spawn(move || loop {
        let mut found: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(&inbox)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "txt"))
                    .map(|p| (p.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), p))
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        for (when, note) in found {
            let Ok(text) = std::fs::read_to_string(&note) else { continue };
            // left behind long ago (the computer went off in the middle): not wanted any more
            let old = when.elapsed().is_ok_and(|d| d > Duration::from_secs(120));
            if !old {
                let files = text.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect();
                if tx.send(files).is_err() {
                    return;
                }
                woke();
            }
            let _ = std::fs::remove_file(&note);
        }
        std::thread::sleep(Duration::from_millis(300));
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unavailable_lock_never_allows_a_writer() {
        let dir = std::env::temp_dir().join(crate::sync::new_uid());
        std::fs::create_dir_all(dir.join("palco.aberto")).unwrap();
        assert!(matches!(claim(&dir, &[]), Claim::Unknown(_)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn second_palco_hands_its_files_to_the_first() {
        let dir = std::env::temp_dir().join(format!("palco-um-so-{}", std::process::id()));
        let first = claim(&dir, &[]);
        assert!(matches!(first, Claim::Only(_)), "the first one opens");
        let rx = watch(&dir, || {});
        let files = vec![PathBuf::from("C:/Músicas/Canção do mar.onsong"), PathBuf::from("b.pdf")];
        assert!(matches!(claim(&dir, &files), Claim::Taken), "the second one closes");
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), files);
        // with no files it only asks for the window
        assert!(matches!(claim(&dir, &[]), Claim::Taken));
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().is_empty());
        drop(rx);
        // the first closes while the other waits: the other one opens
        let d2 = dir.clone();
        let waiting = std::thread::spawn(move || matches!(claim(&d2, &[]), Claim::Only(_)));
        std::thread::sleep(Duration::from_millis(400));
        drop(first);
        assert!(waiting.join().unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
}