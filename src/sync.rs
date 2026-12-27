//! Keeping the computer and the tablet in step (same Wi-Fi, no cloud).
//!
//! Every song carries a permanent code (`Song::uid`). The computer keeps, for
//! each tablet, a fingerprint of every song and set as they were after the
//! last sync; with that it can tell which side changed what (a three-way
//! merge): a change on one side wins, a song deleted on one side is deleted
//! on the other, and when both sides changed the same song both versions are
//! kept. Both devices end with the same songs and sets.
//!
//! On the wire: 4-byte length + JSON for messages, 8-byte length + bytes for
//! attached files.

use crate::library::{Library, SongSet};
use crate::song::Song;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};

pub const SYNC_PORT: u16 = 48732;
/// Beacon text the computer sends on the beacon port: "PALCOSYNC <port> <name>".
pub const BEACON: &str = "PALCOSYNC";

/// A new random code (16 hex digits).
pub fn new_uid() -> String {
    use std::hash::BuildHasher;
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    std::time::SystemTime::now().hash(&mut h);
    std::thread::current().id().hash(&mut h);
    format!("{:016x}", h.finish())
}

/// A song as sent: its code, the song (local id ignored) and its files by name.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct WireSong {
    pub song: Song,
    pub files: Vec<String>,
}

/// A set as sent: songs and per-set keys by song code.
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct WireSet {
    pub set: SongSet,
    pub songs: Vec<String>,
    pub keys: BTreeMap<String, i32>,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct WireLib {
    pub songs: Vec<WireSong>,
    pub sets: Vec<WireSet>,
}

/// Fingerprints after the last sync with one device.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct Base {
    pub songs: BTreeMap<String, u64>,
    pub sets: BTreeMap<String, u64>,
}

/// Both separators count: a library written on Windows is read on Android,
/// where `\` would otherwise be an ordinary letter of the name.
pub fn file_name(path: &str) -> String {
    match path.rsplit(['/', '\\']).next() {
        Some(n) if !n.is_empty() && n != "." && n != ".." => n.to_string(),
        _ => "f".to_string(),
    }
}

fn set_key(s: &SongSet) -> String {
    format!("{}{}", if s.folder { "folder:" } else { "set:" }, s.name)
}

fn fingerprint<T: Serialize>(v: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(v).unwrap_or_default().hash(&mut h);
    h.finish()
}

fn song_print(w: &WireSong) -> u64 {
    let mut s = w.song.clone();
    s.id = 0;
    s.zoom = None;
    for f in &mut s.files {
        f.path = file_name(&f.path);
    }
    fingerprint(&s)
}

fn set_print(w: &WireSet) -> u64 {
    let mut s = w.set.clone();
    s.songs.clear();
    s.keys.clear();
    fingerprint(&(s, &w.songs, &w.keys))
}

/// Give every song a code (older libraries have none).
pub fn ensure_uids(lib: &mut Library) {
    let mut seen = HashSet::new();
    for s in &mut lib.songs {
        if s.uid.is_empty() || !seen.insert(s.uid.clone()) {
            s.uid = new_uid();
            seen.insert(s.uid.clone());
        }
    }
}

/// The library as sent.
pub fn to_wire(lib: &Library) -> WireLib {
    let uid_of: HashMap<u64, String> = lib.songs.iter().map(|s| (s.id, s.uid.clone())).collect();
    WireLib {
        songs: lib.songs.iter().map(|s| WireSong { song: s.clone(), files: s.files.iter().map(|f| file_name(&f.path)).collect() }).collect(),
        sets: lib
            .sets
            .iter()
            .map(|s| WireSet {
                set: s.clone(),
                songs: s.songs.iter().filter_map(|id| uid_of.get(id).cloned()).collect(),
                keys: s.keys.iter().filter_map(|(id, k)| uid_of.get(id).map(|u| (u.clone(), *k))).collect(),
            })
            .collect(),
    }
}

/// What a merge did, to tell the person.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub to_tablet: usize,
    pub to_computer: usize,
    pub deleted: usize,
    pub both_changed: usize,
}

/// Three-way merge of the computer's (`mine`) and the tablet's (`theirs`)
/// libraries with the fingerprints of the last sync. Returns the merged
/// library, the new fingerprints and what happened.
pub fn merge(mine: &WireLib, theirs: &WireLib, base: &Base) -> (WireLib, Base, Summary) {
    let mut sum = Summary::default();
    let mut theirs = theirs.clone();
    // first time: the same song made on both sides becomes one
    let my_uids: HashSet<&str> = mine.songs.iter().map(|s| s.song.uid.as_str()).collect();
    let their_uids: HashSet<String> = theirs.songs.iter().map(|s| s.song.uid.clone()).collect();
    let mut renamed: HashMap<String, String> = HashMap::new();
    for t in &mut theirs.songs {
        if my_uids.contains(t.song.uid.as_str()) || base.songs.contains_key(&t.song.uid) {
            continue;
        }
        if let Some(m) = mine.songs.iter().find(|m| m.song.text == t.song.text && !their_uids.contains(&m.song.uid)) {
            renamed.insert(t.song.uid.clone(), m.song.uid.clone());
            t.song.uid = m.song.uid.clone();
        }
    }
    for set in &mut theirs.sets {
        for u in set.songs.iter_mut() {
            if let Some(n) = renamed.get(u) {
                *u = n.clone();
            }
        }
        set.keys = std::mem::take(&mut set.keys).into_iter().map(|(u, k)| (renamed.get(&u).cloned().unwrap_or(u), k)).collect();
    }

    let my: HashMap<&str, &WireSong> = mine.songs.iter().map(|s| (s.song.uid.as_str(), s)).collect();
    let th: HashMap<&str, &WireSong> = theirs.songs.iter().map(|s| (s.song.uid.as_str(), s)).collect();
    let mut out = WireLib::default();
    // songs, in the computer's order, then the tablet's new ones
    let mut order: Vec<&str> = mine.songs.iter().map(|s| s.song.uid.as_str()).collect();
    order.extend(theirs.songs.iter().map(|s| s.song.uid.as_str()).filter(|u| !my.contains_key(u)));
    for uid in order {
        let was = base.songs.get(uid).copied();
        match (my.get(uid), th.get(uid)) {
            (Some(m), Some(t)) => {
                let (hm, ht) = (song_print(m), song_print(t));
                if hm == ht || was == Some(ht) {
                    out.songs.push((*m).clone());
                    if hm != ht {
                        sum.to_tablet += 1;
                    }
                } else if was == Some(hm) {
                    out.songs.push((*t).clone());
                    sum.to_computer += 1;
                } else {
                    // both changed: keep both
                    out.songs.push((*m).clone());
                    let mut copy = (*t).clone();
                    copy.song.uid = new_uid();
                    let mut lines = copy.song.text.lines();
                    let first = lines.next().unwrap_or("").to_string();
                    let rest: Vec<&str> = lines.collect();
                    copy.song.text = format!("{first} (tablet)\n{}", rest.join("\n"));
                    out.songs.push(copy);
                    sum.both_changed += 1;
                }
            }
            (Some(m), None) => match was {
                // gone from the tablet and not changed here since: delete
                Some(h) if h == song_print(m) => sum.deleted += 1,
                _ => {
                    out.songs.push((*m).clone());
                    sum.to_tablet += 1;
                }
            },
            (None, Some(t)) => match was {
                Some(h) if h == song_print(t) => sum.deleted += 1,
                _ => {
                    out.songs.push((*t).clone());
                    sum.to_computer += 1;
                }
            },
            (None, None) => {}
        }
    }
    // sets by name
    let kept: HashSet<&str> = out.songs.iter().map(|s| s.song.uid.as_str()).collect();
    let mys: HashMap<String, &WireSet> = mine.sets.iter().map(|s| (set_key(&s.set), s)).collect();
    let ths: HashMap<String, &WireSet> = theirs.sets.iter().map(|s| (set_key(&s.set), s)).collect();
    let mut keys: Vec<String> = mine.sets.iter().map(|s| set_key(&s.set)).collect();
    keys.extend(theirs.sets.iter().map(|s| set_key(&s.set)).filter(|k| !mys.contains_key(k)));
    for k in keys {
        let was = base.sets.get(&k).copied();
        let pick = match (mys.get(&k), ths.get(&k)) {
            (Some(m), Some(t)) => {
                let (hm, ht) = (set_print(m), set_print(t));
                if hm == ht || was == Some(ht) {
                    Some((*m).clone())
                } else if was == Some(hm) {
                    Some((*t).clone())
                } else {
                    Some((*m).clone())
                }
            }
            (Some(m), None) => match was {
                Some(h) if h == set_print(m) => None,
                _ => Some((*m).clone()),
            },
            (None, Some(t)) => match was {
                Some(h) if h == set_print(t) => None,
                _ => Some((*t).clone()),
            },
            (None, None) => None,
        };
        if let Some(mut s) = pick {
            s.songs.retain(|u| kept.contains(u.as_str()));
            s.keys.retain(|u, _| kept.contains(u.as_str()));
            out.sets.push(s);
        }
    }
    let base = Base { songs: out.songs.iter().map(|s| (s.song.uid.clone(), song_print(s))).collect(), sets: out.sets.iter().map(|s| (set_key(&s.set), set_print(s))).collect() };
    (out, base, sum)
}

/// Make `lib` hold exactly the merged songs and sets. Songs it already has
/// keep their local number; new ones get one; songs no longer there go to the
/// recycle bin. Attached files are looked for in `files_dir` by name.
pub fn apply(lib: &mut Library, merged: &WireLib, files_dir: &std::path::Path) {
    let local: HashMap<String, u64> = lib.songs.iter().map(|s| (s.uid.clone(), s.id)).collect();
    let zooms: HashMap<String, Option<f32>> = lib.songs.iter().map(|s| (s.uid.clone(), s.zoom)).collect();
    let paths = local_files(lib);
    let keep: HashSet<&str> = merged.songs.iter().map(|s| s.song.uid.as_str()).collect();
    let gone: Vec<u64> = lib.songs.iter().filter(|s| !keep.contains(s.uid.as_str())).map(|s| s.id).collect();
    for id in gone {
        lib.delete_song(id);
    }
    let mut ids: HashMap<String, u64> = HashMap::new();
    let mut songs = Vec::with_capacity(merged.songs.len());
    for w in &merged.songs {
        let mut s = w.song.clone();
        s.id = match local.get(&s.uid) {
            Some(id) => *id,
            None => {
                lib.next_id += 1;
                lib.next_id
            }
        };
        // the text size is each screen's own
        s.zoom = zooms.get(&s.uid).copied().unwrap_or(None);
        for f in &mut s.files {
            let name = file_name(&f.path);
            f.path = match paths.get(&name) {
                Some(p) => p.to_string_lossy().into_owned(),
                None => files_dir.join(&name).to_string_lossy().into_owned(),
            };
        }
        ids.insert(s.uid.clone(), s.id);
        songs.push(s);
    }
    lib.songs = songs;
    lib.sets = merged
        .sets
        .iter()
        .map(|w| {
            let mut s = w.set.clone();
            s.songs = w.songs.iter().filter_map(|u| ids.get(u).copied()).collect();
            s.keys = w.keys.iter().filter_map(|(u, k)| ids.get(u).map(|id| (*id, *k))).collect();
            s
        })
        .collect();
}

/// The attached files this device really has, by name.
pub fn local_files(lib: &Library) -> HashMap<String, std::path::PathBuf> {
    let mut m = HashMap::new();
    for s in lib.songs.iter().chain(lib.trash.iter().map(|t| &t.song)) {
        for f in &s.files {
            let p = std::path::PathBuf::from(&f.path);
            if p.is_file() {
                m.insert(file_name(&f.path), p);
            }
        }
    }
    m
}

/// File names a library refers to.
pub fn files_of(w: &WireLib) -> HashSet<String> {
    w.songs.iter().flat_map(|s| s.files.iter().cloned()).collect()
}

/// Recordings stay on the computer: a tablet or phone gets the songs, the
/// sets, the sheets and the images, but never the audio (it fills it up).
pub const KEEPS_AUDIO: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// Is this file a recording?
pub fn is_audio(name: &str) -> bool {
    crate::sheet::kind_of(std::path::Path::new(name)) == crate::sheet::FileKind::Audio
}

/// What to send to the other device and what to ask it for, out of the files
/// the merged library names. Audio only travels to a device that keeps it.
pub fn plan_files(merged: &WireLib, mine: &HashMap<String, std::path::PathBuf>, theirs: &HashSet<String>, they_keep_audio: bool, i_keep_audio: bool) -> (Vec<(String, std::path::PathBuf)>, Vec<String>) {
    let (mut sending, mut need) = (Vec::new(), Vec::new());
    for f in files_of(merged) {
        let audio = is_audio(&f);
        match (mine.get(&f), theirs.contains(&f)) {
            (Some(p), false) if they_keep_audio || !audio => sending.push((f, p.clone())),
            (None, true) if i_keep_audio || !audio => need.push(f),
            _ => {}
        }
    }
    (sending, need)
}

/// Files in a folder (names).
pub fn files_in(dir: &std::path::Path) -> HashSet<String> {
    std::fs::read_dir(dir).map(|rd| rd.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().map(|s| s.to_string())).collect()).unwrap_or_default()
}

// ------------------------------------------------------------ messages

/// Tablet → computer.
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Hello {
    pub version: u32,
    /// the tablet's own permanent code and name
    pub device: String,
    pub name: String,
    /// the code shown on the computer
    pub pin: String,
    pub lib: WireLib,
    pub have_files: Vec<String>,
    /// does this device keep recordings? (older tablets don't say: no)
    #[serde(default)]
    pub audio: bool,
}

/// Computer → tablet.
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Reply {
    pub ok: bool,
    pub error: String,
    /// why not, for the tablet to say in its own language (0 = see `error`)
    #[serde(default)]
    pub refusal: u8,
    pub lib: WireLib,
    /// files the computer wants from the tablet
    pub need: Vec<String>,
    /// files that follow this message
    pub sending: Vec<String>,
    pub summary: Summary,
    pub name: String,
}

pub const WRONG_PIN: u8 = 1;
pub const OTHER_VERSION: u8 = 2;

const MAX_MSG: usize = 512 << 20;

pub fn send_msg<T: Serialize>(w: &mut impl Write, v: &T) -> std::io::Result<()> {
    let b = serde_json::to_vec(v).map_err(std::io::Error::other)?;
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(&b)?;
    w.flush()
}

pub fn read_msg<T: for<'de> Deserialize<'de>>(r: &mut impl Read) -> std::io::Result<T> {
    let mut n = [0u8; 4];
    r.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > MAX_MSG {
        return Err(std::io::Error::other("message too big"));
    }
    let mut b = vec![0u8; n];
    r.read_exact(&mut b)?;
    serde_json::from_slice(&b).map_err(std::io::Error::other)
}

/// Send files (8-byte length, then the bytes; a missing file is sent empty).
pub fn send_files(w: &mut impl Write, files: &[(String, std::path::PathBuf)]) -> std::io::Result<()> {
    for (_, path) in files {
        let b = std::fs::read(path).unwrap_or_default();
        w.write_all(&(b.len() as u64).to_le_bytes())?;
        w.write_all(&b)?;
    }
    w.flush()
}

/// Receive files into `dir` (names checked: no folders). Recordings are read
/// past, not kept, on a device that has no use for them.
pub fn read_files(r: &mut impl Read, dir: &std::path::Path, names: &[String], keep_audio: bool) -> std::io::Result<usize> {
    let _ = std::fs::create_dir_all(dir);
    let mut got = 0;
    for n in names {
        let mut len = [0u8; 8];
        r.read_exact(&mut len)?;
        let len = u64::from_le_bytes(len);
        if len > (2u64 << 30) {
            return Err(std::io::Error::other("file too big"));
        }
        if !keep_audio && is_audio(n) {
            if std::io::copy(&mut r.by_ref().take(len), &mut std::io::sink())? < len {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            continue;
        }
        let mut b = vec![0u8; len as usize];
        r.read_exact(&mut b)?;
        let safe = file_name(n);
        if len > 0 && safe == *n && !safe.starts_with('.') {
            std::fs::write(dir.join(&safe), &b)?;
            got += 1;
        }
    }
    Ok(got)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib_with(texts: &[&str]) -> Library {
        let mut l = Library::default();
        for t in texts {
            l.add_song(t.to_string());
        }
        l
    }

    /// Sync like the app does: the computer merges, both apply.
    fn sync(pc: &mut Library, tab: &mut Library, base: &mut Base) -> Summary {
        let (m, b, s) = merge(&to_wire(pc), &to_wire(tab), base);
        apply(pc, &m, std::path::Path::new("/pc"));
        apply(tab, &m, std::path::Path::new("/tab"));
        *base = b;
        s
    }

    fn texts(l: &Library) -> Vec<String> {
        let mut v: Vec<String> = l.songs.iter().map(|s| s.text.clone()).collect();
        v.sort();
        v
    }

    #[test]
    fn file_names_from_any_system() {
        assert_eq!(file_name(r"C:\Users\Ana\AppData\Roaming\Palco\anexos\folha 1.pdf"), "folha 1.pdf");
        assert_eq!(file_name("/data/user/0/org.palco.app/files/anexos/folha.png"), "folha.png");
        assert_eq!(file_name("folha.png"), "folha.png");
        for bad in ["", "/", r"C:\x\..", "a/.."] {
            assert_eq!(file_name(bad), "f", "{bad}");
        }
    }

    /// Songs, sheets and images reach the tablet; recordings don't, and the
    /// computer never loses track of them.
    #[test]
    fn recordings_stay_on_the_computer() {
        let attach = |l: &mut Library, id: u64, path: &str| {
            let path = std::path::Path::new(path);
            l.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "f".into(), path: path.to_string_lossy().into_owned(), kind: crate::sheet::kind_of(path) });
        };
        let mut pc = lib_with(&["Estudio\nG C"]);
        let id = pc.songs[0].id;
        for f in ["/pc/gravacao.mp3", "/pc/take.WAV", "/pc/folha.pdf", "/pc/foto.png"] {
            attach(&mut pc, id, f);
        }
        let mine: HashMap<String, std::path::PathBuf> = pc.songs[0].files.iter().map(|f| (file_name(&f.path), f.path.clone().into())).collect();
        let mut tab = Library::default();
        let mut base = Base::default();
        let (m, _, _) = merge(&to_wire(&pc), &to_wire(&tab), &base);
        let plan = |audio| {
            let mut v: Vec<String> = plan_files(&m, &mine, &HashSet::new(), audio, true).0.into_iter().map(|f| f.0).collect();
            v.sort();
            v
        };
        assert_eq!(plan(false), ["folha.pdf", "foto.png"]);
        assert_eq!(plan(true).len(), 4, "another computer still gets everything");
        // a tablet's own recording may go to the computer, never the other way round
        let theirs: HashSet<String> = ["gravacao.mp3".to_string()].into();
        assert_eq!(plan_files(&m, &HashMap::new(), &theirs, false, true).1, ["gravacao.mp3"]);
        assert!(plan_files(&m, &HashMap::new(), &theirs, true, false).1.is_empty());

        // the tablet changes the chart: the computer keeps its recordings, no conflict
        sync(&mut pc, &mut tab, &mut base);
        tab.songs[0].text = "Estudio\nG D".into();
        let s = sync(&mut pc, &mut tab, &mut base);
        assert_eq!((s.both_changed, pc.songs.len()), (0, 1));
        assert_eq!(pc.songs[0].text, "Estudio\nG D");
        assert_eq!(pc.songs[0].files.len(), 4);

        // a tablet from before this rule doesn't say it: no recordings for it either
        let mut v = serde_json::to_value(Hello { audio: true, ..Default::default() }).unwrap();
        v.as_object_mut().unwrap().remove("audio");
        assert!(!serde_json::from_value::<Hello>(v).unwrap().audio);
    }

    /// An older computer still sends the recording: it is skipped, and what
    /// comes after it arrives whole.
    #[test]
    fn an_unwanted_recording_is_read_past() {
        let root = std::env::temp_dir().join(format!("palco-audio-{}", new_uid()));
        let (from, to) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("x.mp3"), vec![7u8; 100_000]).unwrap();
        std::fs::write(from.join("y.pdf"), b"sheet").unwrap();
        let names = ["x.mp3".to_string(), "y.pdf".to_string()];
        let mut wire = Vec::new();
        send_files(&mut wire, &names.clone().map(|n| (n.clone(), from.join(n)))).unwrap();
        assert_eq!(read_files(&mut &wire[..], &to, &names, false).unwrap(), 1);
        assert!(!to.join("x.mp3").exists());
        assert_eq!(std::fs::read(to.join("y.pdf")).unwrap(), b"sheet");
        assert_eq!(read_files(&mut &wire[..], &to, &names, true).unwrap(), 2);
        assert!(read_files(&mut &wire[..50_000], &to, &names, false).is_err(), "cut short");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The tablet must look for a computer's attachment in its own folder.
    #[test]
    fn a_windows_attachment_lands_in_the_local_folder() {
        let mut pc = Library::default();
        let id = pc.add_song("Uma\n\n[C]la\n".into());
        pc.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "Folha".into(), path: r"C:\Palco\anexos\folha.png".into(), kind: crate::sheet::FileKind::Image });
        ensure_uids(&mut pc);
        let mut wire = to_wire(&pc);
        // as an older version sends it: the whole Windows path
        for s in &mut wire.songs {
            s.song.files[0].path = r"C:\Palco\anexos\folha.png".into();
        }
        let dir = std::path::Path::new("anexos-do-tablet");
        let mut tablet = Library::default();
        apply(&mut tablet, &wire, dir);
        assert_eq!(std::path::Path::new(&tablet.songs[0].files[0].path), dir.join("folha.png"));
    }

    #[test]
    fn first_sync_joins_both_libraries_without_doubles() {
        let mut pc = lib_with(&["A\nx", "B\ny"]);
        let mut tab = lib_with(&["B\ny", "C\nz"]);
        let mut base = Base::default();
        let s = sync(&mut pc, &mut tab, &mut base);
        assert_eq!(texts(&pc), vec!["A\nx", "B\ny", "C\nz"]);
        assert_eq!(texts(&tab), texts(&pc));
        assert_eq!((s.to_computer, s.to_tablet), (1, 1));
        // the same codes on both sides now
        let mut a: Vec<String> = pc.songs.iter().map(|s| s.uid.clone()).collect();
        let mut b: Vec<String> = tab.songs.iter().map(|s| s.uid.clone()).collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }

    #[test]
    fn a_change_or_a_deletion_on_one_side_reaches_the_other() {
        let mut pc = lib_with(&["A\nx", "B\ny"]);
        let mut tab = Library::default();
        let mut base = Base::default();
        sync(&mut pc, &mut tab, &mut base);
        // the tablet edits A, the computer deletes B
        let a_tab = tab.songs.iter().find(|s| s.text.starts_with('A')).unwrap().id;
        tab.song_mut(a_tab).unwrap().text = "A\nnovo".into();
        let b_pc = pc.songs.iter().find(|s| s.text.starts_with('B')).unwrap().id;
        pc.delete_song(b_pc);
        let s = sync(&mut pc, &mut tab, &mut base);
        assert_eq!(texts(&pc), vec!["A\nnovo"]);
        assert_eq!(texts(&tab), vec!["A\nnovo"]);
        assert_eq!((s.to_computer, s.deleted), (1, 1));
        // the deleted song is in the tablet's recycle bin, not lost
        assert!(tab.trash.iter().any(|t| t.song.text.starts_with('B')));
    }

    #[test]
    fn both_sides_changing_a_song_keeps_both() {
        let mut pc = lib_with(&["A\nx"]);
        let mut tab = Library::default();
        let mut base = Base::default();
        sync(&mut pc, &mut tab, &mut base);
        pc.songs[0].text = "A\npc".into();
        tab.songs[0].text = "A\ntablet".into();
        let s = sync(&mut pc, &mut tab, &mut base);
        assert_eq!(s.both_changed, 1);
        assert_eq!(texts(&pc), vec!["A\npc", "A (tablet)\ntablet"]);
        assert_eq!(texts(&tab), texts(&pc));
    }

    #[test]
    fn sets_travel_with_their_songs_and_keys() {
        let mut pc = lib_with(&["A\nx", "B\ny"]);
        let mut tab = Library::default();
        let mut set = SongSet::new("Domingo");
        set.songs = vec![pc.songs[1].id, pc.songs[0].id];
        set.keys.insert(pc.songs[0].id, 2);
        pc.sets.push(set);
        let mut base = Base::default();
        sync(&mut pc, &mut tab, &mut base);
        let s = &tab.sets[0];
        assert_eq!(s.name, "Domingo");
        let names: Vec<String> = s.songs.iter().map(|id| tab.song(*id).unwrap().text.clone()).collect();
        assert_eq!(names, vec!["B\ny", "A\nx"]);
        let a = tab.songs.iter().find(|x| x.text == "A\nx").unwrap().id;
        assert_eq!(s.keys.get(&a), Some(&2));
    }

    #[test]
    fn messages_and_files_go_through_a_pipe() {
        let dir = std::env::temp_dir().join(format!("palco-sync-test-{}", new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), b"pdf!").unwrap();
        let mut buf = Vec::new();
        send_msg(&mut buf, &Hello { version: 1, name: "Tablet".into(), ..Default::default() }).unwrap();
        send_files(&mut buf, &[("a.pdf".into(), dir.join("a.pdf"))]).unwrap();
        let mut r = std::io::Cursor::new(buf);
        let h: Hello = read_msg(&mut r).unwrap();
        assert_eq!(h.name, "Tablet");
        let out = dir.join("out");
        assert_eq!(read_files(&mut r, &out, &["a.pdf".into()], true).unwrap(), 1);
        assert_eq!(std::fs::read(out.join("a.pdf")).unwrap(), b"pdf!");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
