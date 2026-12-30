//! Joining two copies of the library (this device's and the cloud's) without losing or
//! repeating anything. No network and no screen here: see `app/connect.rs` for WebDAV.
//!
//! Every song and set has a `uid` that is the same on all devices, and remembers in
//! `synced` the fingerprint of the version last seen in the cloud. That tells which side
//! changed: only the cloud's → take it; only ours → keep it; both → ours stays and the
//! other is kept too (a song in the recycle bin, a set as a second set). What was
//! deleted leaves a `Tombstone`, so it does not come back — unless it was edited
//! elsewhere since, and then the edit wins. See docs/agents/adr/0001.

use crate::library::{unix_now, Library, SongSet, TrashItem};
use crate::song::Song;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// A song or set that was deleted, and the versions of it that the deletion covers.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Tombstone {
    pub uid: String,
    pub versions: Vec<u64>,
}

/// For each cloud folder, the version of each song and set last seen in it. The folder left
/// last is at the end.
pub type SeenElsewhere = Vec<(String, BTreeMap<String, u64>)>;

/// The library turns to the cloud folder `to`: what was seen in the one before is kept
/// apart, and what had been seen in this one comes back.
pub fn change_folder(lib: &mut Library, to: &str) {
    let known = lib.seen_elsewhere.iter().position(|f| f.0 == to);
    let had = known.map(|i| lib.seen_elsewhere.remove(i).1).unwrap_or_default();
    // songs known by two identities may have changed name meanwhile
    let had: HashMap<String, u64> = had.into_iter().map(|(uid, v)| (crate::names::current(&lib.renamed, &uid).to_string(), v)).collect();
    // what was deleted meanwhile is also deleted there, if it is still what was seen there
    for t in &mut lib.deleted {
        if let Some(v) = had.get(&t.uid).filter(|v| !t.versions.contains(v)) {
            t.versions.push(*v);
        }
    }
    let mut seen = BTreeMap::new();
    for (uid, synced) in lib.songs.iter_mut().map(|s| (&s.uid, &mut s.synced)).chain(lib.sets.iter_mut().map(|s| (&s.uid, &mut s.synced))) {
        if let Some(v) = std::mem::replace(synced, had.get(uid).copied()) {
            seen.insert(uid.clone(), v);
        }
    }
    // a few addresses are enough
    if lib.seen_elsewhere.len() >= 4 {
        lib.seen_elsewhere.remove(0);
    }
    lib.seen_elsewhere.push((lib.synced_with.clone(), seen));
}

/// Fingerprints by uid of what a library holds.
#[derive(Clone, Default, Debug)]
pub struct Versions {
    songs: HashMap<String, u64>,
    sets: HashMap<String, u64>,
}

impl Versions {
    /// Songs and sets, each by uid.
    pub fn into_maps(self) -> (BTreeMap<String, u64>, BTreeMap<String, u64>) {
        (self.songs.into_iter().collect(), self.sets.into_iter().collect())
    }
}

/// What joining changed on this device.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Outcome {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub conflicts: usize,
    /// songs that both had under two identities
    pub recognized: usize,
}

impl Outcome {
    pub fn changed(&self) -> bool {
        self.added + self.updated + self.removed + self.conflicts > 0
    }
}

/// A name no other device will pick.
pub fn new_uid() -> String {
    use std::hash::{BuildHasher, Hasher};
    // the standard library seeds each RandomState from the system's random source
    let part = || {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        h.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

/// FNV-1a: the same on every device and version (std's hashers do not promise that).
pub(crate) fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// The file's own name: folders differ from device to device. It may come from another
/// device, so what comes out is always a plain name on every system.
pub fn file_name(path: &str) -> String {
    let last = path.rsplit(['/', '\\']).next().unwrap_or("");
    let plain: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*%#".contains(c) { '_' } else { c }).collect();
    let plain = plain.trim_end_matches(['.', ' ']);
    let stem = plain.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || (stem.chars().count() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    match plain {
        "" => "f".into(),
        p if device => format!("_{p}"),
        // the end tells what kind of file it is
        p if p.len() > 200 => p.char_indices().find(|(i, _)| p.len() - i <= 200).map(|(i, _)| p[i..].to_string()).unwrap_or_else(|| "f".into()),
        p => p.to_string(),
    }
}

/// Recordings stay on the computer: a tablet or phone gets the songs, the sets, the sheets
/// and the images, but not the audio (it fills it up).
pub const KEEPS_AUDIO: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// Is this file a recording?
pub fn is_audio(name: &str) -> bool {
    crate::sheet::kind_of(Path::new(name)) == crate::sheet::FileKind::Audio
}

pub(crate) fn is_uid(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Fingerprint of what matters in a song. The text size and the folder of its files
/// belong to each device. A field added to `Song` must be skipped when saved with its
/// default value, or every song looks changed after an update.
pub fn song_version(s: &Song) -> u64 {
    let mut c = s.clone();
    c.id = 0;
    c.uid.clear();
    c.synced = None;
    c.zoom = None;
    for f in &mut c.files {
        f.path = file_name(&f.path);
    }
    fnv(&serde_json::to_string(&c).unwrap_or_default())
}

pub(crate) fn file_names(s: &Song) -> Vec<String> {
    let mut v: Vec<String> = s.files.iter().map(|f| file_name(&f.path)).collect();
    v.sort();
    v
}

pub(crate) fn uids(lib: &Library) -> HashMap<u64, &str> {
    lib.songs.iter().map(|s| (s.id, s.uid.as_str())).collect()
}

/// Fingerprint of a set, with its songs named by uid.
pub(crate) fn set_version(s: &SongSet, uids: &HashMap<u64, &str>) -> u64 {
    let songs: Vec<&str> = s.songs.iter().filter_map(|id| uids.get(id).copied()).collect();
    let keys: BTreeMap<&str, i32> = s.keys.iter().filter_map(|(id, k)| uids.get(id).map(|u| (*u, *k))).collect();
    let mut text = serde_json::to_string(&(&s.name, s.folder, &s.parent, s.pinned, &s.date, &s.notes, songs, keys)).unwrap_or_default();
    // sets without a start time keep the fingerprint they always had
    if !s.start_time.is_empty() {
        text.push('|');
        text.push_str(&s.start_time);
    }
    fnv(&text)
}

pub fn versions(lib: &Library) -> Versions {
    let u = uids(lib);
    Versions {
        songs: lib.songs.iter().map(|s| (s.uid.clone(), song_version(s))).collect(),
        sets: lib.sets.iter().map(|s| (s.uid.clone(), set_version(s, &u))).collect(),
    }
}

/// Give a uid to songs and sets without a proper one (older versions). It comes from the
/// content, so devices that hold the same song arrive at the same uid.
pub fn ensure_identities(lib: &mut Library) {
    fn fill<'a>(items: impl Iterator<Item = (&'a mut String, String)>) {
        let mut used = HashSet::new();
        let mut empty = Vec::new();
        for (uid, base) in items {
            if !is_uid(uid) || !used.insert(uid.clone()) {
                empty.push((uid, base));
            }
        }
        for (uid, base) in empty {
            let mut name = base.clone();
            let mut n = 1;
            while !used.insert(name.clone()) {
                n += 1;
                name = format!("{base}-{n}");
            }
            *uid = name;
        }
    }
    fill(lib.songs.iter_mut().map(|s| {
        // with files, only a copy with the same files is the same song
        let base = format!("t{:016x}", fnv(&std::iter::once(s.text.clone()).chain(file_names(s)).collect::<Vec<_>>().join("\n")));
        (&mut s.uid, base)
    }));
    fill(lib.sets.iter_mut().map(|s| {
        let base = format!("s{:016x}", fnv(&format!("{}\n{}", s.folder, s.name)));
        (&mut s.uid, base)
    }));
}

/// Remember that a song is being deleted (call before removing it).
pub fn bury_song(deleted: &mut Vec<Tombstone>, s: &Song) {
    bury(deleted, &s.uid, [Some(song_version(s)), s.synced]);
}

/// Remember that a set is being deleted (call before removing it).
pub fn bury_set(lib: &mut Library, index: usize) {
    let v = set_version(&lib.sets[index], &uids(lib));
    let (uid, synced) = (lib.sets[index].uid.clone(), lib.sets[index].synced);
    bury(&mut lib.deleted, &uid, [Some(v), synced]);
}

fn bury(deleted: &mut Vec<Tombstone>, uid: &str, versions: impl IntoIterator<Item = Option<u64>>) {
    if uid.is_empty() {
        return;
    }
    let i = deleted.iter().position(|t| t.uid == uid).unwrap_or_else(|| {
        deleted.push(Tombstone { uid: uid.to_string(), versions: Vec::new() });
        deleted.len() - 1
    });
    for v in versions.into_iter().flatten() {
        if !deleted[i].versions.contains(&v) {
            deleted[i].versions.push(v);
        }
    }
}

/// Note what the cloud now holds, after it was sent or taken whole.
pub fn mark_synced(lib: &mut Library, sent: &Versions) {
    // deleted here while it was being sent: the deletion covers what was sent
    for t in &mut lib.deleted {
        for v in [sent.songs.get(&t.uid), sent.sets.get(&t.uid)].into_iter().flatten() {
            if !t.versions.contains(v) {
                t.versions.push(*v);
            }
        }
    }
    for s in &mut lib.songs {
        s.synced = sent.songs.get(&s.uid).copied().or(s.synced);
    }
    for s in &mut lib.sets {
        s.synced = sent.sets.get(&s.uid).copied().or(s.synced);
    }
}

/// Sending `local` now would undo something in the cloud's copy that this device has not
/// seen yet.
pub fn cloud_is_ahead(local: &Library, cloud: &Library) -> bool {
    // sent under another identity, a song the cloud already has would double later
    let o = merge(&mut local.clone(), cloud, Path::new(""));
    o.changed() || o.recognized > 0
}

/// Add the deletions the other library knows of, except of what is alive here.
pub fn learn_deletions(lib: &mut Library, other: &Library) {
    let mut known: HashMap<String, usize> = lib.deleted.iter().enumerate().map(|(i, t)| (t.uid.clone(), i)).collect();
    for t in other.deleted.iter().filter(|t| is_uid(&t.uid)) {
        let i = *known.entry(t.uid.clone()).or_insert_with(|| {
            lib.deleted.push(Tombstone { uid: t.uid.clone(), versions: Vec::new() });
            lib.deleted.len() - 1
        });
        let mine = &mut lib.deleted[i].versions;
        // a song has a handful of versions; more than this is not ours
        for v in t.versions.iter().take(MAX_VERSIONS) {
            if !mine.contains(v) {
                mine.push(*v);
            }
        }
    }
    forget_living(lib);
}

/// Versions taken from another device's deletion.
pub(crate) const MAX_VERSIONS: usize = 32;

enum Change {
    Same,
    Theirs,
    Ours,
    Both,
}

/// `based_on`: the version the other device had when theirs was made.
fn compare(synced: Option<u64>, ours: u64, theirs: u64, based_on: Option<u64>) -> Change {
    if ours == theirs {
        Change::Same
    } else if synced == Some(theirs) {
        Change::Ours
    } else if synced == Some(ours) || based_on == Some(ours) {
        Change::Theirs
    } else {
        Change::Both
    }
}

/// Bring the cloud's changes into `local`. Files of new songs are expected in `files_dir`.
pub fn merge(local: &mut Library, cloud: &Library, files_dir: &Path) -> Outcome {
    let mut cloud = cloud.clone();
    let mut out = Outcome { recognized: crate::names::align(local, &mut cloud, true).recognized, ..Default::default() };
    // before songs come and go, so that alone does not count as a change to a set
    let sets_before = versions(local).sets;
    let ids = merge_songs(local, &cloud, files_dir, &mut out);
    merge_sets(local, &cloud, &ids, &sets_before, &mut out);

    learn_deletions(local, &cloud);
    out
}

/// Drop the tombstones of songs and sets that are in the library.
pub fn forget_living(lib: &mut Library) {
    let alive: HashSet<&str> = lib.songs.iter().map(|s| s.uid.as_str()).chain(lib.sets.iter().map(|s| s.uid.as_str())).collect();
    lib.deleted.retain(|t| !alive.contains(t.uid.as_str()));
}

type Buried<'a> = HashMap<&'a str, &'a Tombstone>;

fn buried(lib: &Library) -> Buried<'_> {
    lib.deleted.iter().map(|t| (t.uid.as_str(), t)).collect()
}

/// This device's copy goes too: untouched since the last sync, or exactly what was deleted.
fn goes_too(graves: &Buried, uid: &str, synced: Option<u64>, version: u64) -> bool {
    graves.get(uid).is_some_and(|t| synced == Some(version) || t.versions.contains(&version))
}

/// Returns the cloud's song ids → this device's.
fn merge_songs(local: &mut Library, cloud: &Library, files_dir: &Path, out: &mut Outcome) -> HashMap<u64, u64> {
    let mut ids = HashMap::new();
    let cloud_uids: HashSet<&str> = cloud.songs.iter().map(|s| s.uid.as_str()).collect();
    let mut by_uid: HashMap<String, usize> = local.songs.iter().enumerate().map(|(i, s)| (s.uid.clone(), i)).collect();
    let deleted = std::mem::take(&mut local.deleted);
    let mine_buried: Buried = deleted.iter().map(|t| (t.uid.as_str(), t)).collect();
    for theirs in &cloud.songs {
        let version = song_version(theirs);
        let mut new = theirs.clone();
        new.synced = Some(version);
        for f in &mut new.files {
            f.path = files_dir.join(file_name(&f.path)).to_string_lossy().into_owned();
        }
        let Some(i) = by_uid.get(&theirs.uid).copied() else {
            if mine_buried.get(theirs.uid.as_str()).is_some_and(|t| t.versions.contains(&version)) {
                continue;
            }
            new.id = local.new_id();
            ids.insert(theirs.id, new.id);
            by_uid.insert(new.uid.clone(), local.songs.len());
            local.songs.push(new);
            out.added += 1;
            continue;
        };
        let mine = &mut local.songs[i];
        ids.insert(theirs.id, mine.id);
        match compare(mine.synced, song_version(mine), version, theirs.synced) {
            Change::Same => mine.synced = Some(version),
            Change::Ours => {}
            Change::Theirs => {
                new.id = mine.id;
                new.zoom = mine.zoom;
                *mine = new;
                out.updated += 1;
            }
            Change::Both => {
                mine.synced = Some(version);
                // a sync cut in the middle meets the same conflict again
                if !local.trash.iter().any(|t| t.song.uid == new.uid && song_version(&t.song) == version) {
                    new.id = local.new_id();
                    local.trash.insert(0, TrashItem { song: new, deleted: unix_now() });
                }
                out.conflicts += 1;
            }
        }
    }
    local.deleted = deleted;
    // deleted on another device and not touched here since
    let graves = buried(cloud);
    let gone: Vec<u64> = local
        .songs
        .iter()
        .filter(|s| !cloud_uids.contains(s.uid.as_str()) && goes_too(&graves, &s.uid, s.synced, song_version(s)))
        .map(|s| s.id)
        .collect();
    for id in gone {
        local.delete_song(id);
        out.removed += 1;
    }
    ids
}

fn merge_sets(local: &mut Library, cloud: &Library, ids: &HashMap<u64, u64>, before: &HashMap<String, u64>, out: &mut Outcome) {
    let cloud_songs = uids(cloud);
    let names: Vec<(u64, String)> = local.songs.iter().map(|s| (s.id, s.uid.clone())).collect();
    let u: HashMap<u64, &str> = names.iter().map(|(id, n)| (*id, n.as_str())).collect();
    let deleted = std::mem::take(&mut local.deleted);
    let mine_buried: Buried = deleted.iter().map(|t| (t.uid.as_str(), t)).collect();
    for theirs in &cloud.sets {
        let version = set_version(theirs, &cloud_songs);
        let mut new = theirs.clone();
        new.synced = Some(version);
        new.songs = theirs.songs.iter().filter_map(|id| ids.get(id).copied()).collect();
        new.keys = theirs.keys.iter().filter_map(|(id, k)| ids.get(id).map(|m| (*m, *k))).collect();
        let Some(i) = local.sets.iter().position(|s| s.uid == theirs.uid) else {
            // the name stays even if another set has it: changing it would count as an
            // edit, and two devices would go on renaming each other's sets
            if !mine_buried.get(theirs.uid.as_str()).is_some_and(|t| t.versions.contains(&version)) {
                local.sets.push(new);
                out.added += 1;
            }
            continue;
        };
        let (now, incoming) = (set_version(&local.sets[i], &u), set_version(&new, &u));
        if now == incoming {
            local.sets[i].synced = Some(version);
            continue;
        }
        let ours = before.get(&theirs.uid).copied().unwrap_or(now);
        match compare(local.sets[i].synced, ours, version, theirs.synced) {
            Change::Same | Change::Ours => {}
            Change::Theirs => {
                local.sets[i] = new;
                out.updated += 1;
            }
            Change::Both => {
                local.sets[i].synced = Some(version);
                // named after what it is: the same conflict met again adds no other copy
                new.uid = format!("s{:016x}", fnv(&format!("{}\n{version}", theirs.uid)));
                if !local.sets.iter().chain(&cloud.sets).any(|s| s.uid == new.uid) {
                    new.synced = None;
                    new.name = local.free_set_name(&new.name, None);
                    local.sets.push(new);
                }
                out.conflicts += 1;
            }
        }
    }
    local.deleted = deleted;
    let graves = buried(cloud);
    let gone: Vec<String> = local
        .sets
        .iter()
        .filter(|s| !cloud.sets.iter().any(|c| c.uid == s.uid) && before.get(&s.uid).is_some_and(|v| goes_too(&graves, &s.uid, s.synced, *v)))
        .map(|s| s.uid.clone())
        .collect();
    for uid in gone {
        if let Some(i) = local.sets.iter().position(|s| s.uid == uid) {
            local.remove_set(i);
            out.removed += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two devices and the copy they share.
    struct World {
        a: Library,
        b: Library,
        cloud: Library,
    }

    /// "Sync" on one device: join, then send.
    fn sync(device: &mut Library, cloud: &mut Library) -> Outcome {
        let out = merge(device, cloud, Path::new("/anexos"));
        *cloud = serde_json::from_str(&serde_json::to_string(device).unwrap()).unwrap();
        let v = versions(device);
        mark_synced(device, &v);
        out
    }

    /// Both devices hold "Um" and "Dois", in the set "Festa".
    fn world() -> World {
        let mut a = Library::default();
        let x = a.add_song("Um\n[G]Olá\n".into());
        let y = a.add_song("Dois\n".into());
        a.push_set("Festa", false, vec![x, y]);
        let (mut b, mut cloud) = (Library::default(), Library::default());
        b.add_song("Só para os números serem outros\n".into());
        let first = b.songs[0].id;
        b.delete_song(first);
        sync(&mut a, &mut cloud);
        sync(&mut b, &mut cloud);
        World { a, b, cloud }
    }

    fn texts(l: &Library) -> Vec<&str> {
        let mut v: Vec<&str> = l.songs.iter().map(|s| s.text.as_str()).collect();
        v.sort();
        v
    }

    fn edit(l: &mut Library, title: &str, text: &str) {
        l.songs.iter_mut().find(|s| s.text.starts_with(title)).unwrap().text = text.into();
    }

    fn id_of(l: &Library, title: &str) -> u64 {
        l.songs.iter().find(|s| s.text.starts_with(title)).unwrap().id
    }

    fn with_file(l: &mut Library, text: &str, path: &str) {
        let id = l.add_song(text.into());
        l.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "scan.pdf".into(), path: path.into(), kind: crate::sheet::FileKind::Pdf });
    }

    #[test]
    fn two_scans_with_the_same_name_are_two_songs() {
        for legacy in [false, true] {
            let (mut a, mut b, mut cloud) = (Library::default(), Library::default(), Library::default());
            with_file(&mut a, "scan\n", "/a/1111-scan.pdf");
            with_file(&mut b, "scan\n", "/b/2222-scan.pdf");
            if legacy {
                a.songs[0].uid.clear();
                b.songs[0].uid.clear();
            }
            sync(&mut a, &mut cloud);
            sync(&mut b, &mut cloud);
            sync(&mut a, &mut cloud);
            for l in [&a, &b] {
                let mut files: Vec<String> = l.songs.iter().flat_map(file_names).collect();
                files.sort();
                assert_eq!(files, ["1111-scan.pdf", "2222-scan.pdf"]);
                assert!(l.trash.is_empty());
            }
        }
    }

    #[test]
    fn sending_alone_does_not_double_a_song_written_on_both_devices() {
        let (mut a, mut b, mut cloud) = (Library::default(), Library::default(), Library::default());
        a.add_song("Igual\n".into());
        b.add_song("Igual\n".into());
        sync(&mut a, &mut cloud);
        ensure_identities(&mut b);
        assert!(cloud_is_ahead(&b, &cloud), "sent as it is, it would take the cloud's identity away");
        sync(&mut b, &mut cloud);
        assert!(!cloud_is_ahead(&b, &cloud));
        edit(&mut a, "Igual", "Igual\nmais\n");
        sync(&mut a, &mut cloud);
        sync(&mut b, &mut cloud);
        assert_eq!((texts(&a), texts(&b)), (vec!["Igual\nmais\n"], vec!["Igual\nmais\n"]));
    }

    #[test]
    fn an_old_copy_on_another_server_does_not_undo_newer_songs() {
        let mut a = Library::default();
        let (mut one, mut two) = (Library::default(), Library::default());
        a.add_song("Um\n".into());
        a.use_server("https://um.pt/");
        sync(&mut a, &mut one);
        a.use_server("https://dois.pt/");
        edit(&mut a, "Um", "Um\nnova\n");
        sync(&mut a, &mut two);
        a.use_server("https://um.pt/");
        sync(&mut a, &mut one);
        // the version in the first folder is the one seen there: nothing to keep apart
        assert_eq!((texts(&a), a.trash.len()), (vec!["Um\nnova\n"], 0));
        assert!(a.without_secrets().seen_elsewhere.is_empty());
    }

    #[test]
    fn what_is_deleted_while_on_another_folder_does_not_come_back() {
        let (mut a, mut one, mut wrong) = (Library::default(), Library::default(), Library::default());
        a.add_song("Um\n".into());
        a.use_server("https://um.pt/");
        sync(&mut a, &mut one);
        a.use_server("https://um.pt/engano");
        edit(&mut a, "Um", "Um\nnova\n");
        sync(&mut a, &mut wrong);
        a.delete_song(a.songs[0].id);
        sync(&mut a, &mut wrong);
        a.use_server("https://um.pt/");
        sync(&mut a, &mut one);
        assert!(a.songs.is_empty() && one.songs.is_empty(), "{:?}", texts(&a));
    }

    #[test]
    fn the_folder_left_long_ago_is_the_one_forgotten() {
        let mut a = Library::default();
        for f in ["z", "a", "b", "z", "c", "d", "e"] {
            a.use_server(&format!("https://um.pt/{f}"));
        }
        let kept: Vec<&str> = a.seen_elsewhere.iter().map(|f| &f.0[14..]).collect();
        assert_eq!(kept, ["b", "z", "c", "d"]);
    }

    #[test]
    fn an_edit_replaces_the_song_on_the_other_device() {
        let mut w = world();
        edit(&mut w.a, "Um", "Um\n[A]Olá\n");
        assert_eq!(sync(&mut w.a, &mut w.cloud), Outcome::default());
        let out = sync(&mut w.b, &mut w.cloud);
        assert_eq!(out, Outcome { updated: 1, ..Default::default() });
        assert_eq!(texts(&w.b), ["Dois\n", "Um\n[A]Olá\n"]);
        assert_eq!(w.b.sets[0].songs.len(), 2);
        // and nothing more happens
        assert!(!sync(&mut w.a, &mut w.cloud).changed());
        assert!(!sync(&mut w.b, &mut w.cloud).changed());
    }

    #[test]
    fn a_deleted_song_stays_deleted_everywhere() {
        let mut w = world();
        let id = id_of(&w.a, "Dois");
        w.a.delete_song(id);
        sync(&mut w.a, &mut w.cloud);
        assert_eq!(texts(&w.a), ["Um\n[G]Olá\n"]);
        assert_eq!(sync(&mut w.b, &mut w.cloud).removed, 1);
        sync(&mut w.a, &mut w.cloud);
        assert_eq!(texts(&w.a), ["Um\n[G]Olá\n"]);
        assert_eq!(texts(&w.b), ["Um\n[G]Olá\n"]);
        assert!(w.b.trash.iter().any(|t| t.song.text == "Dois\n"), "still in the recycle bin");
        assert_eq!(w.b.sets.len(), 1, "no second copy of the set");
        assert_eq!(w.b.sets[0].songs.len(), 1);
    }

    #[test]
    fn an_edit_wins_over_a_deletion() {
        let mut w = world();
        let id = id_of(&w.a, "Dois");
        w.a.delete_song(id);
        edit(&mut w.b, "Dois", "Dois\nNova letra\n");
        sync(&mut w.a, &mut w.cloud);
        sync(&mut w.b, &mut w.cloud);
        sync(&mut w.a, &mut w.cloud);
        assert_eq!(texts(&w.a), ["Dois\nNova letra\n", "Um\n[G]Olá\n"]);
        assert_eq!(texts(&w.a), texts(&w.b));
    }

    #[test]
    fn edits_on_both_keep_one_song_and_the_other_version_in_the_bin() {
        let mut w = world();
        edit(&mut w.a, "Um", "Um\nde A\n");
        edit(&mut w.b, "Um", "Um\nde B\n");
        sync(&mut w.a, &mut w.cloud);
        assert_eq!(sync(&mut w.b, &mut w.cloud).conflicts, 1);
        assert_eq!(texts(&w.b), ["Dois\n", "Um\nde B\n"]);
        assert_eq!(w.b.trash[0].song.text, "Um\nde A\n");
        sync(&mut w.a, &mut w.cloud);
        assert_eq!(texts(&w.a), texts(&w.b));
        assert!(!sync(&mut w.b, &mut w.cloud).changed(), "settled");
    }

    #[test]
    fn a_song_taken_out_of_the_bin_comes_back_everywhere() {
        let mut w = world();
        let id = id_of(&w.a, "Dois");
        w.a.delete_song(id);
        sync(&mut w.a, &mut w.cloud);
        sync(&mut w.b, &mut w.cloud);
        let i = w.b.trash.iter().position(|t| t.song.text == "Dois\n").unwrap();
        w.b.restore_song(i);
        for _ in 0..2 {
            sync(&mut w.b, &mut w.cloud);
            sync(&mut w.a, &mut w.cloud);
        }
        assert_eq!(texts(&w.a), ["Dois\n", "Um\n[G]Olá\n"]);
        assert_eq!(texts(&w.b), texts(&w.a));
    }

    #[test]
    fn sets_change_and_go_on_the_other_device_too() {
        let mut w = world();
        w.a.sets[0].songs.reverse();
        w.a.sets[0].date = "2027-01-10".into();
        let id = w.a.sets[0].songs[0];
        w.a.sets[0].keys.insert(id, 3);
        sync(&mut w.a, &mut w.cloud);
        sync(&mut w.b, &mut w.cloud);
        assert_eq!(w.b.sets.len(), 1);
        assert_eq!(w.b.sets[0].date, "2027-01-10");
        assert_eq!(w.b.song(w.b.sets[0].songs[0]).unwrap().text, "Dois\n");
        assert_eq!(w.b.sets[0].keys.get(&w.b.sets[0].songs[0]), Some(&3));
        w.b.remove_set(0);
        sync(&mut w.b, &mut w.cloud);
        sync(&mut w.a, &mut w.cloud);
        assert!(w.a.sets.is_empty() && w.b.sets.is_empty());
    }

    #[test]
    fn deleting_one_song_and_adding_another_does_not_double_the_set() {
        let mut w = world();
        let id = id_of(&w.a, "Dois");
        w.a.delete_song(id);
        let new = w.a.add_song("Três\n".into());
        w.a.sets[0].songs.push(new);
        sync(&mut w.a, &mut w.cloud);
        let out = sync(&mut w.b, &mut w.cloud);
        assert_eq!(out.conflicts, 0);
        assert_eq!(w.b.sets.len(), 1);
        assert_eq!(w.b.sets[0].songs.len(), 2);
    }

    #[test]
    fn a_set_changed_on_both_devices_is_kept_twice() {
        let mut w = world();
        w.a.sets[0].notes = "de A".into();
        w.b.sets[0].notes = "de B".into();
        sync(&mut w.a, &mut w.cloud);
        assert_eq!(sync(&mut w.b, &mut w.cloud).conflicts, 1);
        sync(&mut w.a, &mut w.cloud);
        for l in [&w.a, &w.b] {
            let mut notes: Vec<_> = l.sets.iter().map(|s| (s.name.as_str(), s.notes.as_str())).collect();
            notes.sort();
            assert_eq!(notes, [("Festa", "de B"), ("Festa (2)", "de A")]);
        }
    }

    #[test]
    fn libraries_from_older_versions_do_not_double() {
        let old = r#"{"songs":[{"id":1,"text":"Um\n"},{"id":2,"text":"Dois\n"}],"sets":[{"name":"Festa","songs":[1,2]}],"next_id":2}"#;
        let mut a: Library = serde_json::from_str(old).unwrap();
        let cloud: Library = serde_json::from_str(old).unwrap();
        assert!(!merge(&mut a, &cloud, Path::new("")).changed());
        assert_eq!((a.songs.len(), a.sets.len()), (2, 1));
        assert!(a.songs.iter().all(|s| !s.uid.is_empty()));
    }

    #[test]
    fn the_same_song_brought_in_on_both_devices_is_one() {
        let mut w = world();
        w.a.add_song("Três\n".into());
        w.b.add_song("Três\n".into());
        sync(&mut w.a, &mut w.cloud);
        sync(&mut w.b, &mut w.cloud);
        assert_eq!(texts(&w.b), ["Dois\n", "Três\n", "Um\n[G]Olá\n"]);
    }

    #[test]
    fn sending_is_refused_only_when_the_cloud_has_something_unseen() {
        let mut w = world();
        edit(&mut w.a, "Um", "Um\nde A\n");
        assert!(!cloud_is_ahead(&w.a, &w.cloud), "our own edit");
        sync(&mut w.a, &mut w.cloud);
        assert!(cloud_is_ahead(&w.b, &w.cloud), "A's edit is new to B");
    }

    #[test]
    fn a_restored_backup_is_not_undone_by_the_next_sync() {
        let mut w = world();
        let backup = w.a.clone();
        edit(&mut w.a, "Um", "Um\nestragada\n");
        let id = id_of(&w.a, "Dois");
        w.a.delete_song(id);
        sync(&mut w.a, &mut w.cloud);
        w.a.restore_from(backup, Path::new("/anexos"));
        for _ in 0..2 {
            sync(&mut w.a, &mut w.cloud);
            sync(&mut w.b, &mut w.cloud);
        }
        assert_eq!(texts(&w.a), ["Dois\n", "Um\n[G]Olá\n"]);
        assert_eq!(texts(&w.b), texts(&w.a));
    }

    /// Two devices that held the same library before this version.
    fn upgraded() -> (Library, Library) {
        let old = r#"{"songs":[{"id":1,"text":"Um\n"},{"id":2,"text":"Dois\n"}],"sets":[{"name":"Festa","songs":[1,2]}],"next_id":2}"#;
        (serde_json::from_str(old).unwrap(), serde_json::from_str(old).unwrap())
    }

    #[test]
    fn a_first_sync_after_updating_does_not_undo_newer_edits() {
        let ((mut a, mut b), mut cloud) = (upgraded(), Library::default());
        sync(&mut a, &mut cloud);
        edit(&mut a, "Um", "Um\ncorrigida\n");
        sync(&mut a, &mut cloud);
        assert_eq!(sync(&mut b, &mut cloud).conflicts, 0);
        assert_eq!(texts(&b), ["Dois\n", "Um\ncorrigida\n"]);
    }

    #[test]
    fn a_first_sync_after_updating_does_not_bring_back_what_was_deleted() {
        let ((mut a, mut b), mut cloud) = (upgraded(), Library::default());
        sync(&mut a, &mut cloud);
        let id = id_of(&a, "Dois");
        a.delete_song(id);
        a.remove_set(0);
        sync(&mut a, &mut cloud);
        sync(&mut b, &mut cloud);
        assert_eq!(texts(&b), ["Um\n"]);
        assert!(b.sets.is_empty());
    }

    #[test]
    fn a_send_whose_answer_was_lost_does_not_undo_later_edits() {
        let mut w = world();
        edit(&mut w.a, "Um", "Um\n2\n");
        // it reached the cloud, but A never knew
        merge(&mut w.a, &w.cloud, Path::new(""));
        w.cloud = w.a.clone();
        sync(&mut w.b, &mut w.cloud);
        edit(&mut w.b, "Um", "Um\n3\n");
        sync(&mut w.b, &mut w.cloud);
        assert_eq!(sync(&mut w.a, &mut w.cloud).conflicts, 0);
        assert_eq!(texts(&w.a), ["Dois\n", "Um\n3\n"]);
    }

    #[test]
    fn a_song_edited_and_deleted_while_being_sent_stays_deleted() {
        let mut w = world();
        edit(&mut w.a, "Um", "Um\n2\n");
        merge(&mut w.a, &w.cloud, Path::new(""));
        w.cloud = w.a.clone();
        let sent = versions(&w.a);
        edit(&mut w.a, "Um", "Um\n3\n");
        let id = id_of(&w.a, "Um");
        w.a.delete_song(id);
        mark_synced(&mut w.a, &sent);
        sync(&mut w.a, &mut w.cloud);
        assert_eq!(texts(&w.a), ["Dois\n"]);
    }

    #[test]
    fn sets_of_the_same_name_on_three_devices_settle() {
        let mut cloud = Library::default();
        let mut all: Vec<Library> = ["a", "b", "c"]
            .iter()
            .map(|n| {
                let mut l = Library::default();
                l.push_set("Domingo", false, vec![]);
                l.sets[0].notes = n.to_string();
                l
            })
            .collect();
        for _ in 0..3 {
            for l in &mut all {
                sync(l, &mut cloud);
            }
        }
        for l in &mut all {
            assert!(!sync(l, &mut cloud).changed());
            assert_eq!(l.sets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Domingo"; 3]);
        }
    }

    #[test]
    fn a_new_device_does_not_bring_back_deleted_examples() {
        let (mut a, mut cloud) = (Library::seeded(), Library::default());
        a.upgrade();
        for s in a.songs.clone() {
            a.delete_song(s.id);
        }
        while !a.sets.is_empty() {
            a.remove_set(0);
        }
        a.add_song("Minha\n".into());
        sync(&mut a, &mut cloud);
        let mut new = Library::seeded();
        new.upgrade();
        sync(&mut new, &mut cloud);
        assert_eq!(texts(&new), ["Minha\n"]);
        assert!(new.sets.is_empty());
    }

    #[test]
    fn a_bad_uid_from_the_cloud_is_replaced() {
        let mut cloud = Library::default();
        cloud.add_song("Um\n".into());
        cloud.songs[0].uid = "../../../../x".into();
        let mut l = Library::default();
        merge(&mut l, &cloud, Path::new("/anexos"));
        assert!(is_uid(&l.songs[0].uid));
    }

    #[test]
    fn a_huge_list_of_deletions_is_quick() {
        let deleted = (0..200_000).map(|i| Tombstone { uid: format!("x{i}"), versions: vec![i] }).collect();
        let cloud = Library { deleted, ..Default::default() };
        let t = std::time::Instant::now();
        merge(&mut Library::default(), &cloud, Path::new(""));
        assert!(t.elapsed().as_secs() < 5);
    }

    #[test]
    fn file_names_never_leave_the_folder() {
        for (from, to) in [("C:x.dll", "C_x.dll"), ("x.pdf:stream", "x.pdf_stream"), ("NUL", "_NUL"), ("com1.pdf", "_com1.pdf"), ("NUL .pdf", "_NUL .pdf"), ("COM¹.pdf", "_COM¹.pdf"), ("%2e%2e", "_2e_2e"), ("a?b#c", "a_b_c"), ("...", "f")] {
            assert_eq!(file_name(from), to);
        }
        let long = file_name(&format!("{}.pdf", "é".repeat(400)));
        assert!(long.ends_with("é.pdf") && long.len() <= 200);
        assert_eq!(file_name("/a/b/5-pauta.pdf"), "5-pauta.pdf");
        assert_eq!(file_name("C:\\x\\y.pdf"), "y.pdf");
        assert_eq!(file_name("../.."), "f");
        assert_eq!(file_name(""), "f");
    }

    /// Many devices doing random things: at the end all hold the same, and nothing written is lost.
    #[test]
    fn random_use_on_three_devices_ends_the_same_everywhere() {
        for seed in 1..=400u64 {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut dice = |n: usize| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x % n as u64) as usize
            };
            let mut cloud = Library::default();
            let mut all = [Library::default(), Library::default(), Library::default()];
            let mut written = Vec::new();
            for step in 0..40 {
                let l = &mut all[dice(3)];
                match dice(7) {
                    0 => {
                        let id = l.add_song(format!("{seed}-{step}\n"));
                        written.push(format!("{seed}-{step}\n"));
                        if l.sets.is_empty() {
                            l.push_set("Domingo", false, vec![]);
                        }
                        l.sets[0].songs.push(id);
                    }
                    1 | 2 if !l.songs.is_empty() => {
                        let i = dice(l.songs.len());
                        l.songs[i].notes = format!("nota {step}");
                    }
                    3 if !l.songs.is_empty() => {
                        let id = l.songs[dice(l.songs.len())].id;
                        l.delete_song(id);
                    }
                    4 if !l.sets.is_empty() && dice(3) == 0 => l.remove_set(0),
                    _ => {
                        sync(l, &mut cloud);
                    }
                }
            }
            for _ in 0..4 {
                for l in &mut all {
                    sync(l, &mut cloud);
                }
            }
            let state = |l: &Library| {
                let v = versions(l);
                let sorted = |m: HashMap<String, u64>| m.into_iter().collect::<BTreeMap<_, _>>();
                (sorted(v.songs), sorted(v.sets))
            };
            for l in &mut all {
                assert!(!sync(l, &mut cloud).changed(), "seed {seed}: does not settle");
            }
            assert_eq!(state(&all[0]), state(&all[1]), "seed {seed}");
            assert_eq!(state(&all[0]), state(&all[2]), "seed {seed}");
            for t in &written {
                assert!(all.iter().any(|l| l.songs.iter().chain(l.trash.iter().map(|t| &t.song)).any(|s| s.text == *t)), "seed {seed}: {t} lost");
            }
        }
    }
}
