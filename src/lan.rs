//! Keeping two devices in step over the Wi-Fi (computer and tablet). The rules for joining
//! are those of the cloud (`crate::sync`): here is only what each device last saw in the
//! other, and the messages. The screen and the sockets' threads: `app/pcsync.rs`.
//!
//! Nothing is encrypted. The code is asked before anything big is read or any song is sent.
//! See docs/agents/adr/0004.

use crate::library::Library;
use crate::sync::{self, file_name, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const PORT: u16 = 48735;
/// What the computer announces on the band's beacon port: "PALCOBETASYNC <port> <name>".
pub const BEACON: &str = "PALCOBETASYNC";
pub const VERSION: u32 = 1;
/// Wrong codes in a row before the computer stops answering.
pub const MAX_WRONG: u32 = 5;

const MAX_KNOCK: usize = 4 << 10;
const MAX_LIBRARY: usize = 128 << 20;
const MAX_FILE: u64 = 2 << 30;
const MAX_FILES: usize = 20_000;

/// Fingerprints, by uid, of what both devices had after their last sync. Only the tablet
/// keeps it, once it has the answer on disk: the computer cannot know whether its answer
/// arrived, and a base ahead of the tablet would make an old copy look like a new edit.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Base {
    pub songs: BTreeMap<String, u64>,
    pub sets: BTreeMap<String, u64>,
}

impl Base {
    pub fn of(lib: &Library) -> Base {
        let (songs, sets) = sync::versions(lib).into_maps();
        Base { songs, sets }
    }
}

/// What is sent: songs, sets and deletions, nothing of this device's own.
pub fn outgoing(lib: &Library) -> Library {
    let mut out = Library { songs: lib.songs.clone(), sets: lib.sets.clone(), deleted: lib.deleted.clone(), renamed: lib.renamed.clone(), ..Default::default() };
    for s in &mut out.songs {
        s.synced = None;
        s.zoom = None;
        for f in &mut s.files {
            f.path = file_name(&f.path);
        }
    }
    out.sets.iter_mut().for_each(|s| s.synced = None);
    out
}

fn set_seen(lib: &mut Library, seen: &Base) {
    for s in &mut lib.songs {
        s.synced = seen.songs.get(&s.uid).copied();
    }
    for s in &mut lib.sets {
        s.synced = seen.sets.get(&s.uid).copied();
    }
}

/// The deletions `lib` knows of also stand for the versions in `seen`.
fn cover(lib: &mut Library, seen: &Base) {
    for grave in &mut lib.deleted {
        for v in seen.songs.get(&grave.uid).into_iter().chain(seen.sets.get(&grave.uid)) {
            if !grave.versions.contains(v) {
                grave.versions.insert(0, *v);
            }
        }
    }
}

/// Join `theirs` into a copy of `mine`. `base`: what both had after their last sync;
/// `answered`: what this device had sent, when `theirs` is the answer to it. The answer
/// already decided the conflicts, so it wins, and a version of ours that lost goes to the
/// recycle bin. Also returns what `theirs` holds, by the names now in use.
pub fn join(mine: &Library, theirs: &Library, base: &Base, answered: Option<&Base>, files_dir: &Path) -> (Library, Outcome, Base) {
    let mut joined = mine.clone();
    let mut other = theirs.clone();
    let aligned = crate::names::align(&mut joined, &mut other, true);
    let base = &aligned.base(base, &joined.renamed);
    let answered = answered.map(|a| aligned.base(a, &joined.renamed));
    let answered = answered.as_ref();
    let (mine, held) = (&joined.clone(), Base::of(&other));
    // `synced` speaks of the cloud: lent to this merge, then put back
    let cloud = Base {
        songs: mine.songs.iter().filter_map(|s| Some((s.uid.clone(), s.synced?))).collect(),
        sets: mine.sets.iter().filter_map(|s| Some((s.uid.clone(), s.synced?))).collect(),
    };
    // a deletion here covers what the other device was last known to have, even if the song
    // was edited before it went; and the other way round
    for seen in std::iter::once(base).chain(answered) {
        cover(&mut joined, seen);
        cover(&mut other, seen);
    }
    set_seen(&mut joined, base);
    set_seen(&mut other, answered.unwrap_or(base));
    let before = answered.map(|_| Base::of(mine));
    let out = sync::merge(&mut joined, &other, files_dir);
    if let Some(before) = before {
        for s in &mine.songs {
            let was = before.songs.get(&s.uid);
            let now = joined.songs.iter().find(|j| j.uid == s.uid).map(sync::song_version);
            if now.is_some() && now.as_ref() != was && was != base.songs.get(&s.uid) {
                let mut lost = s.clone();
                lost.id = joined.new_id();
                joined.trash.insert(0, crate::library::TrashItem { song: lost, deleted: crate::library::unix_now() });
            }
        }
    }
    set_seen(&mut joined, &cloud);
    // the words that were replaced stay among the song's versions
    for s in &mine.songs {
        if let Some(i) = joined.songs.iter().position(|j| j.uid == s.uid && j.text != s.text) {
            let now = std::mem::replace(&mut joined.songs[i].text, s.text.clone());
            joined.remember_edit(i);
            joined.songs[i].text = now;
        }
    }
    // what went away here also goes from the cloud as it was last seen
    cover(&mut joined, &cloud);
    (joined, Outcome { recognized: aligned.recognized, ..out }, held)
}

/// The attached files this device really has, by name.
pub fn local_files(lib: &Library) -> HashMap<String, PathBuf> {
    lib.songs.iter().flat_map(|s| &s.files).map(|f| PathBuf::from(&f.path)).filter(|p| p.is_file()).map(|p| (file_name(&p.to_string_lossy()), p)).collect()
}

pub fn file_names(lib: &Library) -> HashSet<String> {
    lib.songs.iter().flat_map(|s| &s.files).map(|f| file_name(&f.path)).collect()
}

// ------------------------------------------------------------ messages

/// Tablet → computer, first of all.
#[derive(Serialize, Deserialize, Default)]
pub struct Knock {
    pub version: u32,
    pub code: String,
}

/// Computer → tablet.
#[derive(Serialize, Deserialize, Default, PartialEq, Debug)]
pub enum Door {
    /// with the computer's own permanent code
    Open(String),
    #[default]
    WrongCode,
    OtherVersion,
}

/// Tablet → computer, once the code is right.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Hello {
    pub name: String,
    /// what both had after their last sync, as this tablet knows it
    pub base: Base,
    pub lib: Library,
    pub have: Vec<String>,
    /// it also keeps recordings (a tablet does not; one from before this does not say)
    pub audio: bool,
}

/// Which files to send to the other device and which to ask it for, out of those the joined
/// library names. Recordings only travel to a device that keeps them.
pub fn plan_files(names: &HashSet<String>, mine: &HashMap<String, PathBuf>, theirs: &HashSet<String>, they_keep_audio: bool, i_keep_audio: bool) -> (Vec<String>, Vec<String>) {
    let (mut sending, mut need) = (Vec::new(), Vec::new());
    for n in names {
        let audio = sync::is_audio(n);
        match (mine.contains_key(n), theirs.contains(n)) {
            (true, false) if they_keep_audio || !audio => sending.push(n.clone()),
            (false, true) if i_keep_audio || !audio => need.push(n.clone()),
            _ => {}
        }
    }
    (sending, need)
}

/// Computer → tablet; then the files in `sending`, and the tablet sends those in `need`.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Reply {
    pub name: String,
    pub lib: Library,
    pub need: Vec<String>,
    pub sending: Vec<String>,
}

fn send<T: Serialize>(w: &mut impl Write, v: &T) -> std::io::Result<()> {
    let b = serde_json::to_vec(v).map_err(std::io::Error::other)?;
    let n = u32::try_from(b.len()).map_err(std::io::Error::other)?;
    w.write_all(&n.to_le_bytes())?;
    w.write_all(&b)?;
    w.flush()
}

fn read<T: for<'de> Deserialize<'de>>(r: &mut impl Read, max: usize) -> std::io::Result<T> {
    let mut n = [0u8; 4];
    r.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > max {
        return Err(std::io::Error::other("message too big"));
    }
    // memory grows with what really arrives, not with what was announced
    let mut b = Vec::new();
    r.take(n as u64).read_to_end(&mut b)?;
    if b.len() != n {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    serde_json::from_slice(&b).map_err(std::io::Error::other)
}

/// Each file: 8 bytes with its length, then the file. One that is gone goes empty.
fn send_files(w: &mut impl Write, names: &[String], files: &HashMap<String, PathBuf>) -> std::io::Result<()> {
    for n in names {
        let open = files.get(n).and_then(|p| std::fs::File::open(p).ok()).and_then(|f| Some((f.metadata().ok()?.len(), f)));
        let Some((len, f)) = open else {
            w.write_all(&0u64.to_le_bytes())?;
            continue;
        };
        w.write_all(&len.to_le_bytes())?;
        if std::io::copy(&mut f.take(len), w)? != len {
            return Err(std::io::Error::other("the file changed while being sent"));
        }
    }
    w.flush()
}

/// Files go to `dir` under a plain name, whole or not at all, and never over one that is
/// there. `audio`: whether recordings are kept too.
fn read_files(r: &mut impl Read, dir: &Path, names: &[String], audio: bool) -> std::io::Result<()> {
    if names.len() > MAX_FILES {
        return Err(std::io::Error::other("too many files"));
    }
    std::fs::create_dir_all(dir)?;
    for n in names {
        let mut len = [0u8; 8];
        r.read_exact(&mut len)?;
        let len = u64::from_le_bytes(len);
        if len > MAX_FILE {
            return Err(std::io::Error::other("file too big"));
        }
        let to = dir.join(n);
        if len == 0 || file_name(n) != *n || n.starts_with('.') || to.exists() || (!audio && sync::is_audio(n)) {
            if std::io::copy(&mut r.take(len), &mut std::io::sink())? < len {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            continue;
        }
        let tmp = dir.join(format!(".{}.part", sync::new_uid()));
        let got = std::fs::File::create(&tmp).and_then(|mut f| std::io::copy(&mut r.take(len), &mut f));
        match got {
            Ok(g) if g == len => std::fs::rename(&tmp, &to)?,
            other => {
                let _ = std::fs::remove_file(&tmp);
                other?;
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
        }
    }
    Ok(())
}

/// Computer's side of a visit. `check` judges the code; `answer` joins the libraries.
pub fn serve<S: Read + Write>(s: &mut S, device: &str, dir: &Path, check: impl FnOnce(&str) -> bool, answer: impl FnOnce(Hello) -> Option<(Reply, HashMap<String, PathBuf>)>) -> std::io::Result<Door> {
    let knock: Knock = read(s, MAX_KNOCK)?;
    let door = match knock.version {
        VERSION if check(knock.code.trim()) => Door::Open(device.into()),
        VERSION => Door::WrongCode,
        _ => Door::OtherVersion,
    };
    send(s, &door)?;
    if matches!(door, Door::Open(_)) {
        let hello: Hello = read(s, MAX_LIBRARY)?;
        let (reply, files) = answer(hello).ok_or_else(|| std::io::Error::other("closed"))?;
        send(s, &reply)?;
        send_files(s, &reply.sending, &files)?;
        read_files(s, dir, &reply.need, sync::KEEPS_AUDIO)?;
    }
    Ok(door)
}

/// Tablet's side: the computer's permanent code and its answer. `bases`: what was last seen
/// in each computer. A door that did not open comes back as `Err(Ok(door))`.
pub fn visit<S: Read + Write>(s: &mut S, code: &str, mut hello: Hello, bases: &BTreeMap<String, Base>, files: &HashMap<String, PathBuf>, dir: &Path) -> Result<(String, Reply), Result<Door, std::io::Error>> {
    let io = Err;
    send(s, &Knock { version: VERSION, code: code.trim().into() }).map_err(io)?;
    let door: Door = read(s, MAX_KNOCK).map_err(io)?;
    let device = match door {
        Door::Open(d) if (1..=64).contains(&d.len()) => d,
        Door::Open(_) => return Err(Err(std::io::ErrorKind::InvalidData.into())),
        closed => return Err(Ok(closed)),
    };
    hello.base = bases.get(&device).cloned().unwrap_or_default();
    send(s, &hello).map_err(io)?;
    let reply: Reply = read(s, MAX_LIBRARY).map_err(io)?;
    read_files(s, dir, &reply.sending, sync::KEEPS_AUDIO).map_err(io)?;
    // only what the songs have, whatever is asked for
    let ours = file_names(&hello.lib);
    let asked: HashMap<String, PathBuf> = files.iter().filter(|(n, _)| ours.contains(*n)).map(|(n, p)| (n.clone(), p.clone())).collect();
    send_files(s, &reply.need, &asked).map_err(io)?;
    Ok((device, reply))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::SongSet;

    struct Device {
        lib: Library,
        base: Base,
    }

    fn device(texts: &[&str]) -> Device {
        let mut lib = Library::default();
        for t in texts {
            lib.add_song(t.to_string());
        }
        Device { lib, base: Base::default() }
    }

    /// The computer joins what the tablet sent; the answer may never arrive.
    fn ask(pc: &mut Device, tab: &Device) -> (Base, Library) {
        pc.lib = join(&pc.lib, &outgoing(&tab.lib), &tab.base, None, Path::new("/pc")).0;
        (Base::of(&tab.lib), outgoing(&pc.lib))
    }

    fn take(tab: &mut Device, (sent, answer): (Base, Library)) {
        (tab.lib, _, tab.base) = join(&tab.lib, &answer, &tab.base, Some(&sent), Path::new("/tab"));
    }

    fn meet(pc: &mut Device, tab: &mut Device) {
        let answer = ask(pc, tab);
        take(tab, answer);
        assert_eq!(texts(&pc.lib), texts(&tab.lib));
        assert_eq!(Base::of(&pc.lib), Base::of(&tab.lib));
    }

    #[test]
    fn an_answer_that_never_arrives_undoes_nothing() {
        let (mut pc, mut tab) = (device(&["A", "B"]), device(&[]));
        meet(&mut pc, &mut tab);
        edit(&mut pc, "A", "A pc");
        edit(&mut tab, "B", "B tablet");
        let _lost = ask(&mut pc, &tab);
        assert_eq!(texts(&tab.lib), ["A", "B tablet"]);
        edit(&mut pc, "A pc", "A pc 2");
        meet(&mut pc, &mut tab);
        assert_eq!(texts(&tab.lib), ["A pc 2", "B tablet"]);
    }

    #[test]
    fn the_first_meeting_settles_on_the_computers_version() {
        let (mut pc, mut tab) = (device(&["A"]), device(&["A"]));
        pc.lib.songs[0].notes = "capo 2".into();
        for _ in 0..3 {
            meet(&mut pc, &mut tab);
            assert_eq!((pc.lib.songs[0].notes.as_str(), tab.lib.songs[0].notes.as_str()), ("capo 2", "capo 2"));
        }
    }

    #[test]
    fn words_replaced_by_another_device_stay_among_the_versions() {
        let (mut pc, mut tab) = (device(&["A"]), device(&[]));
        meet(&mut pc, &mut tab);
        edit(&mut tab, "A", "A2");
        meet(&mut pc, &mut tab);
        assert_eq!((pc.lib.revisions.len(), pc.lib.revisions[0].text.as_str()), (1, "A"));
    }

    /// "Sync" with the cloud: join, then send.
    fn cloud_sync(d: &mut Device, cloud: &mut Library) {
        sync::merge(&mut d.lib, cloud, Path::new("/x"));
        *cloud = outgoing(&d.lib);
        let v = sync::versions(&d.lib);
        sync::mark_synced(&mut d.lib, &v);
    }

    #[test]
    fn a_song_brought_in_on_each_device_stays_one_with_the_cloud_too() {
        for cloud_on_the_tablet in [false, true] {
            for delete in [false, true] {
                let (mut pc, mut tab, mut cloud) = (device(&["A", "B"]), device(&["A", "B"]), Library::default());
                cloud_sync(if cloud_on_the_tablet { &mut tab } else { &mut pc }, &mut cloud);
                meet(&mut pc, &mut tab);
                let d = if cloud_on_the_tablet { &mut tab } else { &mut pc };
                if delete {
                    let id = d.lib.songs.iter().find(|s| s.text == "A").unwrap().id;
                    d.lib.delete_song(id);
                } else {
                    edit(d, "A", "A2");
                }
                cloud_sync(d, &mut cloud);
                meet(&mut pc, &mut tab);
                let left: &[&str] = if delete { &["B"] } else { &["A2", "B"] };
                assert_eq!(texts(&cloud), left);
                assert_eq!(texts(&pc.lib), left);
            }
        }
    }

    #[test]
    fn a_song_edited_over_wifi_and_then_deleted_leaves_the_cloud() {
        let (mut pc, mut tab, mut cloud) = (device(&["A", "B"]), device(&[]), Library::default());
        cloud_sync(&mut pc, &mut cloud);
        meet(&mut pc, &mut tab);
        edit(&mut tab, "A", "A2");
        meet(&mut pc, &mut tab);
        let id = tab.lib.songs.iter().find(|s| s.text == "A2").unwrap().id;
        tab.lib.delete_song(id);
        meet(&mut pc, &mut tab);
        cloud_sync(&mut pc, &mut cloud);
        assert_eq!(texts(&cloud), ["B"]);
    }

    #[test]
    fn two_tablets_with_their_own_copy_of_a_song_do_not_double_it() {
        let (mut pc, mut a, mut b) = (device(&["A"]), device(&["A"]), device(&["A"]));
        meet(&mut pc, &mut a);
        meet(&mut pc, &mut b);
        edit(&mut pc, "A", "A2");
        meet(&mut pc, &mut a);
        meet(&mut pc, &mut b);
        edit(&mut a, "A2", "A3");
        meet(&mut pc, &mut a);
        meet(&mut pc, &mut b);
        assert_eq!(texts(&b.lib), ["A3"]);
    }

    #[test]
    fn trying_again_after_a_lost_answer_adds_no_more_copies() {
        let (mut pc, mut tab) = (device(&["A", "B"]), device(&[]));
        let mut set = SongSet::new("Domingo");
        set.songs = vec![pc.lib.songs[0].id];
        pc.lib.sets.push(set);
        meet(&mut pc, &mut tab);
        pc.lib.sets[0].notes = "pc".into();
        tab.lib.sets[0].notes = "tablet".into();
        edit(&mut pc, "A", "A pc");
        edit(&mut tab, "A", "A tablet");
        for _ in 0..3 {
            let _lost = ask(&mut pc, &tab);
        }
        meet(&mut pc, &mut tab);
        assert_eq!((pc.lib.sets.len(), pc.lib.trash.len()), (2, 1));
        assert_eq!(tab.lib.sets.len(), 2);
        assert!(tab.lib.sets.iter().any(|s| s.notes == "tablet"));
    }

    #[test]
    fn what_was_edited_and_then_deleted_stays_deleted() {
        for on_the_computer in [true, false] {
            let (mut pc, mut tab) = (device(&["A", "B"]), device(&[]));
            let mut set = SongSet::new("Domingo");
            set.songs = vec![pc.lib.songs[0].id, pc.lib.songs[1].id];
            pc.lib.sets.push(set);
            meet(&mut pc, &mut tab);
            let d = if on_the_computer { &mut pc } else { &mut tab };
            edit(d, "A", "A2");
            let id = d.lib.songs.iter().find(|s| s.text == "A2").unwrap().id;
            d.lib.delete_song(id);
            d.lib.rename_set(0, "Outro".into());
            d.lib.remove_set(0);
            meet(&mut pc, &mut tab);
            assert_eq!(texts(&pc.lib), ["B"]);
            assert!(pc.lib.sets.is_empty() && tab.lib.sets.is_empty());
        }
    }

    #[test]
    fn a_third_device_gets_the_same() {
        let (mut pc, mut a, mut b) = (device(&["A", "B"]), device(&[]), device(&["C"]));
        meet(&mut pc, &mut a);
        meet(&mut pc, &mut b);
        edit(&mut b, "A", "A b");
        let id = a.lib.songs.iter().find(|s| s.text == "B").unwrap().id;
        a.lib.delete_song(id);
        for _ in 0..2 {
            meet(&mut pc, &mut a);
            meet(&mut pc, &mut b);
        }
        meet(&mut pc, &mut a);
        assert_eq!(texts(&a.lib), ["A b", "C"]);
        assert_eq!(texts(&b.lib), ["A b", "C"]);
    }

    fn texts(l: &Library) -> Vec<String> {
        let mut v: Vec<String> = l.songs.iter().map(|s| s.text.clone()).collect();
        v.sort();
        v
    }

    fn edit(d: &mut Device, from: &str, to: &str) {
        d.lib.songs.iter_mut().find(|s| s.text == from).unwrap().text = to.into();
    }

    #[test]
    fn the_first_meeting_joins_both_without_doubles() {
        let (mut pc, mut tab) = (device(&["A", "B"]), device(&["B", "C"]));
        meet(&mut pc, &mut tab);
        assert_eq!(texts(&pc.lib), ["A", "B", "C"]);
    }

    #[test]
    fn edits_and_deletions_reach_the_other_side() {
        let (mut pc, mut tab) = (device(&["A", "B", "C"]), device(&[]));
        meet(&mut pc, &mut tab);
        edit(&mut tab, "A", "A2");
        let b = pc.lib.songs.iter().find(|s| s.text == "B").unwrap().id;
        pc.lib.delete_song(b);
        meet(&mut pc, &mut tab);
        assert_eq!(texts(&pc.lib), ["A2", "C"]);
        assert!(tab.lib.trash.iter().any(|t| t.song.text == "B"));
        // and it stays that way
        meet(&mut pc, &mut tab);
        assert_eq!(texts(&tab.lib), ["A2", "C"]);
    }

    #[test]
    fn a_song_changed_on_both_sides_loses_neither_version() {
        let (mut pc, mut tab) = (device(&["A"]), device(&[]));
        meet(&mut pc, &mut tab);
        edit(&mut pc, "A", "A pc");
        edit(&mut tab, "A", "A tablet");
        meet(&mut pc, &mut tab);
        assert_eq!(texts(&tab.lib), ["A pc"]);
        for d in [&pc, &tab] {
            assert!(d.lib.trash.iter().any(|t| t.song.text == "A tablet"));
        }
    }

    #[test]
    fn an_edit_made_during_the_sync_goes_in_the_next_one() {
        let (mut pc, mut tab) = (device(&["A"]), device(&[]));
        meet(&mut pc, &mut tab);
        edit(&mut tab, "A", "A2");
        let answer = ask(&mut pc, &tab);
        edit(&mut tab, "A2", "A3");
        take(&mut tab, answer);
        assert_eq!((texts(&pc.lib), texts(&tab.lib)), (vec!["A2".into()], vec!["A3".into()]));
        meet(&mut pc, &mut tab);
        assert_eq!(texts(&pc.lib), ["A3"]);
    }

    #[test]
    fn sets_travel_and_what_was_seen_in_the_cloud_stays() {
        let (mut pc, mut tab) = (device(&["A", "B"]), device(&["C"]));
        let mut set = SongSet::new("Domingo");
        set.songs = vec![pc.lib.songs[1].id, pc.lib.songs[0].id];
        set.keys.insert(pc.lib.songs[0].id, 2);
        pc.lib.sets.push(set);
        pc.lib.songs[0].synced = Some(7);
        tab.lib.songs[0].synced = Some(9);
        meet(&mut pc, &mut tab);
        let names: Vec<_> = tab.lib.sets[0].songs.iter().map(|id| tab.lib.song(*id).unwrap().text.as_str()).collect();
        assert_eq!(names, ["B", "A"]);
        let a = tab.lib.songs.iter().find(|s| s.text == "A").unwrap();
        assert_eq!((tab.lib.sets[0].keys.get(&a.id), a.synced), (Some(&2), None));
        assert_eq!(pc.lib.songs[0].synced, Some(7));
        assert_eq!(tab.lib.songs[0].synced, Some(9));
        let index = pc.lib.sets.iter().position(|s| s.name == "Domingo").unwrap();
        pc.lib.remove_set(index);
        meet(&mut pc, &mut tab);
        assert!(tab.lib.sets.is_empty());
    }

    #[test]
    fn nothing_of_the_device_itself_is_sent() {
        let mut d = device(&["A"]);
        d.lib.settings.cloud_pass = "segredo".into();
        d.lib.settings.lan_code = "123456".into();
        d.lib.save_profile("Voz");
        let id = d.lib.songs[0].id;
        let uid = d.lib.songs[0].uid.clone();
        d.lib.save_edit(id, &uid, "A", "B".into());
        let sent = serde_json::to_string(&outgoing(&d.lib)).unwrap();
        assert!(!sent.contains("segredo") && !sent.contains("123456") && !sent.contains("Voz"));
        assert!(outgoing(&d.lib).revisions.is_empty());
    }

    #[test]
    fn a_wrong_code_gets_no_song() {
        use std::net::{TcpListener, TcpStream};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let mut s = listener.accept().unwrap().0;
            serve(&mut s, "pc", Path::new("/none"), |c| c == "123456", |_| panic!("no library may be read")).unwrap()
        });
        let mut s = TcpStream::connect(at).unwrap();
        let got = visit(&mut s, "000000", Hello::default(), &BTreeMap::new(), &HashMap::new(), Path::new("/none"));
        assert!(matches!(got, Err(Ok(Door::WrongCode))));
        assert_eq!(server.join().unwrap(), Door::WrongCode);
    }

    #[test]
    fn announced_sizes_are_not_believed() {
        let mut big = std::io::Cursor::new(u32::MAX.to_le_bytes().to_vec());
        assert!(read::<Knock>(&mut big, MAX_KNOCK).is_err());
        let mut cut = std::io::Cursor::new([&100u32.to_le_bytes()[..], b"{}"].concat());
        assert!(read::<Knock>(&mut cut, MAX_KNOCK).is_err());
    }

    #[test]
    fn recordings_go_to_the_computer_and_not_to_the_tablet() {
        let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<HashSet<_>>();
        let names = set(&["pc.pdf", "pc.mp3", "tab.pdf", "tab.mp3"]);
        let mine = [("pc.pdf", "/pc/pc.pdf"), ("pc.mp3", "/pc/pc.mp3")].map(|(n, p)| (n.to_string(), PathBuf::from(p))).into();
        let theirs = set(&["tab.pdf", "tab.mp3"]);
        let plan = |they, me| {
            let (sending, need) = plan_files(&names, &mine, &theirs, they, me);
            (sending.into_iter().collect::<HashSet<_>>(), need.into_iter().collect::<HashSet<_>>())
        };
        assert_eq!(plan(false, true), (set(&["pc.pdf"]), theirs.clone()));
        assert_eq!(plan(true, false), (set(&["pc.pdf", "pc.mp3"]), set(&["tab.pdf"])));
        // a tablet from before recordings stayed behind does not say
        assert!(!serde_json::from_str::<Hello>("{}").unwrap().audio);
    }

    #[test]
    fn files_stay_in_their_folder_and_replace_nothing() {
        let dir = std::env::temp_dir().join(format!("palco-lan-{}", sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), "ours").unwrap();
        let file = |b: &[u8]| [&(b.len() as u64).to_le_bytes()[..], b].concat();
        let mut all = std::io::Cursor::new([file(b"evil"), file(b"theirs"), file(b"new")].concat());
        read_files(&mut all, &dir, &["../out.pdf".into(), "a.pdf".into(), "b.pdf".into()], true).unwrap();
        assert!(!dir.parent().unwrap().join("out.pdf").exists());
        assert_eq!(std::fs::read(dir.join("a.pdf")).unwrap(), b"ours");
        assert_eq!(std::fs::read(dir.join("b.pdf")).unwrap(), b"new");
        // cut in the middle: nothing is left behind
        let mut cut = std::io::Cursor::new([&9u64.to_le_bytes()[..], b"abc"].concat());
        assert!(read_files(&mut cut, &dir, &["c.pdf".into()], true).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        // a tablet reads past a recording it was sent anyway
        let mut both = std::io::Cursor::new([file(b"sound"), file(b"sheet")].concat());
        read_files(&mut both, &dir, &["d.mp3".into(), "d.pdf".into()], false).unwrap();
        assert!(!dir.join("d.mp3").exists());
        assert_eq!(std::fs::read(dir.join("d.pdf")).unwrap(), b"sheet");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
