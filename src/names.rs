//! A song brought in on two devices has two identities (`uid`) until they meet. Then it goes
//! by the smaller one everywhere, and `Library::renamed` remembers what the other became, so
//! that whoever still uses the old name is understood. Every device picks the same name,
//! whatever the order in which they meet.

use crate::lan::Base;
use crate::library::Library;
use crate::sync::{ensure_identities, file_names, is_uid, set_version, MAX_VERSIONS};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Old uid → the one it became, always a smaller one (so there are no loops).
pub type Renamed = BTreeMap<String, String>;

/// Beyond this a song found under two names is renamed here only.
const MAX_RENAMED: usize = 20_000;

/// What changed so that two libraries speak of the same songs by the same names.
#[derive(Default)]
pub struct Aligned {
    /// songs found to be the same in this meeting
    pub recognized: usize,
    /// fingerprints of sets, before → after: they name their songs by uid
    sets: HashMap<u64, u64>,
    /// names left for another without `Library::renamed` saying so
    once: Renamed,
}

pub fn current<'a>(renamed: &'a Renamed, uid: &'a str) -> &'a str {
    let mut at = uid;
    while let Some(next) = renamed.get(at).filter(|n| n.as_str() < at) {
        at = next;
    }
    at
}

/// Every name straight to the last one. The chains of another device can be long, on purpose.
fn flat(renamed: &mut Renamed) {
    let mut done = Renamed::new();
    // from the smallest: what a name became is settled before the name itself
    for (a, b) in std::mem::take(renamed) {
        if b < a {
            let last = done.get(&b).cloned().unwrap_or(b);
            done.insert(a, last);
        }
    }
    *renamed = done;
}

/// `current`, leaving the way there short for the next time.
fn settle(renamed: &mut Renamed, uid: &str) -> String {
    let root = current(renamed, uid).to_string();
    let mut at = uid.to_string();
    while at != root {
        match renamed.insert(at, root.clone()) {
            Some(next) if next <= root => break,
            Some(next) => at = next,
            None => break,
        }
    }
    root
}

fn same(renamed: &mut Renamed, a: &str, b: &str) -> bool {
    let (a, b) = (settle(renamed, a), settle(renamed, b));
    if a != b {
        if renamed.len() >= MAX_RENAMED {
            return false;
        }
        renamed.insert(a.clone().max(b.clone()), a.min(b));
    }
    true
}

/// Make `ours` and `theirs` name the same songs alike, by what each knows. `look`: also find
/// songs with the same words and files under two names.
pub fn align(ours: &mut Library, theirs: &mut Library, look: bool) -> Aligned {
    ensure_identities(ours);
    ensure_identities(theirs);
    // nothing of ours: not worth the work of renaming
    theirs.revisions.clear();
    for t in &mut theirs.deleted {
        t.versions.truncate(MAX_VERSIONS);
    }
    let mut done = Aligned::default();
    theirs.renamed.retain(|a, b| is_uid(a) && is_uid(b));
    let names = [song_names(ours), song_names(theirs)];
    let buried = [&*ours, &*theirs].map(|l| l.deleted.iter().map(|t| t.uid.clone()).collect::<Vec<_>>());
    let before = [set_versions(ours, &names[0]), set_versions(theirs, &names[1])];
    flat(&mut ours.renamed);
    flat(&mut theirs.renamed);
    for (a, b) in &theirs.renamed {
        same(&mut ours.renamed, a, b);
    }
    flat(&mut ours.renamed);
    rename_songs(ours, None);
    rename_songs(theirs, Some(&ours.renamed));
    if look {
        done.recognized = done.look(ours, theirs);
        flat(&mut ours.renamed);
        rename_songs(ours, None);
        rename_songs(theirs, Some(&ours.renamed));
    }
    // a set last seen under this device's old names may since have been edited or deleted
    // here: what it was is found by reading the other device's set with those names
    let now = [song_names(ours), song_names(theirs)];
    // (deleted songs too: they may have been in it)
    let old: Vec<HashMap<&str, &str>> = (0..2)
        .map(|i| {
            let gone = buried[i].iter().map(|o| (current(&ours.renamed, o), o.as_str()));
            gone.chain(now[i].iter().filter_map(|(id, n)| Some((n.as_str(), names[i].get(id)?.as_str())))).filter(|(n, o)| n != o).collect()
        })
        .collect();
    for (i, lib) in [&*ours, &*theirs].into_iter().enumerate() {
        let after = set_versions(lib, &now[i]);
        done.sets.extend(before[i].iter().copied().zip(after.iter().copied()));
        for old in &old {
            let then = now[i].iter().map(|(id, n)| (*id, old.get(n.as_str()).map_or(n.clone(), |o| o.to_string()))).collect();
            done.sets.extend(set_versions(lib, &then).into_iter().zip(after.iter().copied()));
        }
    }
    done.sets.retain(|a, b| a != b);
    theirs.renamed.clone_from(&ours.renamed);
    for lib in [&mut *ours, theirs] {
        done.follow(lib);
    }
    done
}

type SongNames = HashMap<u64, String>;

fn song_names(lib: &Library) -> SongNames {
    lib.songs.iter().map(|s| (s.id, s.uid.clone())).collect()
}

fn set_versions(lib: &Library, names: &SongNames) -> Vec<u64> {
    let u = names.iter().map(|(id, n)| (*id, n.as_str())).collect();
    lib.sets.iter().map(|s| set_version(s, &u)).collect()
}

/// The same words with other files (two scans called "scan") are two songs.
fn pairs(ours: &Library, theirs: &Library) -> Vec<(String, String)> {
    let here: HashSet<&str> = ours.songs.iter().map(|s| s.uid.as_str()).collect();
    let there: HashSet<&str> = theirs.songs.iter().map(|s| s.uid.as_str()).collect();
    let mut by_text: HashMap<&str, _> = ours.songs.iter().filter(|s| !there.contains(s.uid.as_str())).map(|s| (s.text.as_str(), s)).collect();
    let mut found = Vec::new();
    for s in theirs.songs.iter().filter(|s| !here.contains(s.uid.as_str())) {
        if by_text.get(s.text.as_str()).is_some_and(|o| file_names(o) == file_names(s)) {
            if let Some(o) = by_text.remove(s.text.as_str()) {
                found.push((o.uid.clone(), s.uid.clone()));
            }
        }
    }
    found
}

/// Two songs of one library never end under one name: both stay, the second as "<uid>-2".
fn rename_songs(lib: &mut Library, names: Option<&Renamed>) {
    let names = names.unwrap_or(&lib.renamed);
    let mut used: HashSet<String> = lib.songs.iter().map(|s| s.uid.clone()).filter(|u| current(names, u) == u).collect();
    let mut old: Vec<(String, usize)> = lib.songs.iter().enumerate().filter(|(_, s)| current(names, &s.uid) != s.uid).map(|(i, s)| (s.uid.clone(), i)).collect();
    old.sort();
    let mut moved = HashMap::new();
    for (uid, i) in old {
        let mut to = current(names, &uid).to_string();
        let mut n = 1;
        while !used.insert(to.clone()) {
            n += 1;
            to = format!("{uid}-{n}");
        }
        moved.insert(uid, to.clone());
        lib.songs[i].uid = to;
    }
    for r in &mut lib.revisions {
        if let Some(to) = moved.get(&r.uid) {
            r.uid.clone_from(to);
        }
    }
}

impl Aligned {
    /// Songs with the same words and files under two names get one.
    fn look(&mut self, ours: &mut Library, theirs: &mut Library) -> usize {
        let found = pairs(ours, theirs);
        let n = found.len();
        let gone: HashSet<String> = ours.deleted.iter().chain(&theirs.deleted).map(|t| t.uid.clone()).collect();
        let mut here = HashMap::new();
        let mut there = HashMap::new();
        for (a, b) in found {
            // a name that was deleted stays so: a song taken out of the bin has a new one on
            // purpose, and joining the two would delete it again
            let (gone_a, gone_b) = (gone.contains(&a), gone.contains(&b));
            if !gone_a && !gone_b && same(&mut ours.renamed, &a, &b) {
                continue;
            }
            // away from the deleted one; with both alike, to the smaller as everywhere else
            let ours_moves = if gone_a == gone_b { a > b } else { gone_a };
            let (from, to) = if ours_moves { (a, b) } else { (b, a) };
            if ours_moves { &mut here } else { &mut there }.insert(from.clone(), to.clone());
            self.once.insert(from, to);
        }
        for (lib, names) in [(ours, here), (theirs, there)] {
            for uid in lib.songs.iter_mut().map(|s| &mut s.uid).chain(lib.revisions.iter_mut().map(|r| &mut r.uid)) {
                if let Some(to) = names.get(uid) {
                    uid.clone_from(to);
                }
            }
        }
        n
    }

    fn set(&self, version: u64) -> u64 {
        self.sets.get(&version).copied().unwrap_or(version)
    }

    /// What `lib` remembers of other devices, in the new names.
    fn follow(&self, lib: &mut Library) {
        for v in lib.sets.iter_mut().filter_map(|s| s.synced.as_mut()) {
            *v = self.set(*v);
        }
        let mut at: HashMap<String, usize> = HashMap::new();
        for mut t in std::mem::take(&mut lib.deleted) {
            t.uid = current(&lib.renamed, &t.uid).to_string();
            t.versions.iter_mut().for_each(|v| *v = self.set(*v));
            match at.get(&t.uid) {
                Some(i) => {
                    let known: &mut Vec<u64> = &mut lib.deleted[*i].versions;
                    t.versions.retain(|v| !known.contains(v));
                    known.append(&mut t.versions);
                }
                None => {
                    at.insert(t.uid.clone(), lib.deleted.len());
                    lib.deleted.push(t);
                }
            }
        }
        for base in lib.lan_bases.values_mut() {
            *base = self.base(base, &lib.renamed);
        }
    }

    /// `base` in the new names.
    pub fn base(&self, base: &Base, renamed: &Renamed) -> Base {
        let name = |u: &String| {
            let u = current(renamed, u);
            self.once.get(u).map_or(u, |n| n.as_str()).to_string()
        };
        let (now, old): (Vec<_>, Vec<_>) = base.songs.iter().partition(|(u, _)| name(u) == **u);
        Base {
            songs: old.into_iter().chain(now).map(|(u, v)| (name(u), *v)).collect(),
            sets: base.sets.iter().map(|(u, v)| (u.clone(), self.set(*v))).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::{mark_synced, merge, versions};
    use std::path::Path;

    #[test]
    fn names_come_to_one_whatever_the_order() {
        let (mut one, mut two) = (Renamed::new(), Renamed::new());
        for (a, b) in [("d", "c"), ("b", "d"), ("a", "c")] {
            same(&mut one, a, b);
        }
        for (a, b) in [("a", "c"), ("d", "b"), ("c", "d")] {
            same(&mut two, a, b);
        }
        for u in ["a", "b", "c", "d"] {
            assert_eq!((current(&one, u), current(&two, u)), ("a", "a"));
        }
        // a loop written by somebody else ends
        let looped = Renamed::from([("a".into(), "b".into()), ("b".into(), "a".into())]);
        assert_eq!(current(&looped, "b"), "a");
    }

    #[test]
    fn two_songs_of_one_library_never_become_one() {
        let (mut a, mut b) = (Library::default(), Library::default());
        a.add_song("Uma\n".into());
        a.add_song("Outra\n".into());
        ensure_identities(&mut a);
        same(&mut b.renamed, &a.songs[0].uid, &a.songs[1].uid);
        align(&mut a, &mut b, true);
        assert_eq!(a.songs.len(), 2);
        assert_ne!(a.songs[0].uid, a.songs[1].uid);
        let uids: Vec<_> = a.songs.iter().map(|s| s.uid.clone()).collect();
        align(&mut a, &mut b, true);
        assert_eq!(uids, a.songs.iter().map(|s| s.uid.clone()).collect::<Vec<_>>(), "settled");
    }

    fn cloud(l: &mut Library, cloud: &mut Library) {
        merge(l, cloud, Path::new("/x"));
        *cloud = l.clone();
        let v = versions(l);
        mark_synced(l, &v);
    }

    /// Three devices with the song "Uma" in the set "Domingo"; the third brings its own copy
    /// of the song when it first syncs, under a name that sorts before or after.
    fn trio(smaller: bool) -> ([Library; 2], Library, Library) {
        let mut a = Library::default();
        let id = a.add_song("Uma\n".into());
        a.songs[0].uid = "m".into();
        a.push_set("Domingo", false, vec![id]);
        let (mut b, mut shared) = (Library::default(), Library::default());
        cloud(&mut a, &mut shared);
        cloud(&mut b, &mut shared);
        let mut c = Library::default();
        c.add_song("Uma\n".into());
        c.songs[0].uid = if smaller { "b" } else { "z" }.into();
        ([a, b], c, shared)
    }

    #[test]
    fn a_song_taken_out_of_the_bin_stays_on_every_device() {
        for new in ["b", "z"] {
            let ([mut a, mut b], _, mut shared) = trio(true);
            let mut d = Library::default();
            cloud(&mut d, &mut shared);
            let id = a.songs[0].id;
            a.delete_song(id);
            cloud(&mut a, &mut shared);
            cloud(&mut d, &mut shared);
            a.restore_song(0);
            a.songs[0].uid = new.into();
            let id = a.songs[0].id;
            a.sets[0].songs.push(id);
            cloud(&mut a, &mut shared);
            for _ in 0..3 {
                for l in [&mut b, &mut d, &mut a] {
                    cloud(l, &mut shared);
                }
            }
            for l in [&a, &b, &d] {
                assert_eq!((l.songs.len(), l.sets.len(), l.sets[0].songs.len()), (1, 1, 1), "{new}");
            }
        }
    }

    #[test]
    fn a_set_changed_before_the_new_name_arrives_is_neither_doubled_nor_brought_back() {
        for smaller in [true, false] {
            for delete in [true, false] {
                let ([mut a, mut b], mut c, mut shared) = trio(smaller);
                cloud(&mut c, &mut shared);
                if delete {
                    b.remove_set(0);
                } else {
                    b.sets[0].notes = "novas".into();
                }
                for _ in 0..2 {
                    for l in [&mut b, &mut a, &mut c] {
                        cloud(l, &mut shared);
                    }
                }
                for l in [&a, &b, &c] {
                    let notes: Vec<&str> = l.sets.iter().map(|s| s.notes.as_str()).collect();
                    assert_eq!(notes, if delete { vec![] } else { vec!["novas"] });
                }
            }
        }
    }

    #[test]
    fn a_set_that_lost_the_renamed_song_is_neither_doubled_nor_brought_back() {
        for smaller in [true, false] {
            for (delete, song_first) in [(true, true), (true, false), (false, true)] {
                let ([mut a, mut b], mut c, mut shared) = trio(smaller);
                let two = a.add_song("Duas\n".into());
                a.sets[0].songs.push(two);
                cloud(&mut a, &mut shared);
                cloud(&mut b, &mut shared);
                cloud(&mut c, &mut shared);
                let id = b.songs.iter().find(|s| s.text == "Uma\n").unwrap().id;
                if song_first {
                    b.delete_song(id);
                }
                if delete {
                    b.remove_set(0);
                } else {
                    b.sets[0].notes = "novas".into();
                }
                if !song_first {
                    b.delete_song(id);
                }
                for _ in 0..2 {
                    for l in [&mut b, &mut a, &mut c] {
                        cloud(l, &mut shared);
                    }
                }
                for l in [&a, &b, &c] {
                    let notes: Vec<&str> = l.sets.iter().map(|s| s.notes.as_str()).collect();
                    assert_eq!(notes, if delete { vec![] } else { vec!["novas"] }, "{smaller} {delete} {song_first}");
                    assert_eq!(l.songs.len(), 1);
                }
            }
        }
    }

    #[test]
    fn a_huge_name_is_not_copied_around() {
        let mut other = Library { renamed: (0..5_000).map(|i| (format!("x{i}"), "a".repeat(100_000))).collect(), ..Default::default() };
        let mut l = Library::default();
        align(&mut l, &mut other, true);
        assert!(l.renamed.is_empty());
    }

    #[test]
    fn the_same_over_wifi() {
        for smaller in [true, false] {
            for delete in [true, false] {
                let ([a, _], c, cloud) = trio(smaller);
                let mut band = Band { all: vec![a, Library::default(), c], cloud };
                band.wifi(1, true);
                band.wifi(2, true);
                if delete {
                    band.all[1].remove_set(0);
                } else {
                    band.all[1].sets[0].notes = "novas".into();
                }
                for i in [1, 2, 1, 2] {
                    band.wifi(i, true);
                }
                for l in &band.all {
                    let notes: Vec<&str> = l.sets.iter().map(|s| s.notes.as_str()).collect();
                    assert_eq!(notes, if delete { vec![] } else { vec!["novas"] });
                }
            }
        }
    }

    #[test]
    fn a_long_chain_of_names_is_quick() {
        let name = |i: usize| format!("x{i:06}");
        let mut l = Library { renamed: (1..50_000).map(|i| (name(i), name(i - 1))).collect(), ..Default::default() };
        let mut other = Library { renamed: (1..50_000).map(|i| (name(49_999 - i), name(50_000 - i))).collect(), ..Default::default() };
        l.deleted = (0..2_000).map(|i| crate::sync::Tombstone { uid: name(49_999 - i), versions: vec![i as u64] }).collect();
        let t = std::time::Instant::now();
        align(&mut l, &mut other, true);
        assert_eq!(current(&l.renamed, "x049999"), "x000000");
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    }

    /// Computer, two tablets and a phone. Each brought in the same songs by itself.
    struct Band {
        all: Vec<Library>,
        cloud: Library,
    }

    const PC: usize = 0;

    impl Band {
        fn cloud(&mut self, i: usize) {
            let l = &mut self.all[i];
            merge(l, &self.cloud, Path::new("/x"));
            self.cloud = serde_json::from_str(&serde_json::to_string(&l.without_secrets()).unwrap()).unwrap();
            let v = versions(l);
            mark_synced(l, &v);
        }

        /// `arrives`: the computer's answer gets to the tablet.
        fn wifi(&mut self, i: usize, arrives: bool) {
            let base = self.all[i].lan_bases.get("pc").cloned().unwrap_or_default();
            let sent = Base::of(&self.all[i]);
            self.all[PC] = crate::lan::join(&self.all[PC], &crate::lan::outgoing(&self.all[i]), &base, None, Path::new("/x")).0;
            if arrives {
                let (mut l, _, now) = crate::lan::join(&self.all[i], &crate::lan::outgoing(&self.all[PC]), &base, Some(&sent), Path::new("/x"));
                l.lan_bases.insert("pc".into(), now);
                self.all[i] = l;
            }
        }

        /// The computer and tablet 1 use the cloud too, tablet 2 only the Wi-Fi, the phone only the cloud.
        fn meet(&mut self, i: usize, arrives: bool, wifi: bool) {
            match i {
                1 if wifi => self.wifi(1, arrives),
                2 => self.wifi(2, arrives),
                _ => self.cloud(i),
            }
        }
    }

    /// Wi-Fi and cloud mixed at random: all end the same, nothing written is lost, no song
    /// doubles, and none leaves a set by itself.
    #[test]
    fn wifi_and_cloud_together_settle() {
        for seed in 1..=std::env::var("PALCO_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(150u64) {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut dice = |n: usize| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x % n as u64) as usize
            };
            let deletes = seed % 2 == 0;
            let mut band = Band { all: vec![Library::default(); 4], cloud: Library::default() };
            for l in &mut band.all {
                for t in ["A", "B", "C"] {
                    l.add_song(format!("{t}\n"));
                }
            }
            // words changed before the first meeting make two songs, rightly
            let met = seed % 4 == 1;
            if met {
                for i in [0, 2, 1, 3] {
                    band.meet(i, true, true);
                }
            }
            let mut written = Vec::new();
            let mut in_sets: HashSet<char> = HashSet::new();
            for step in 0..40 {
                let i = dice(4);
                let l = &mut band.all[i];
                match dice(11) {
                    0 if !l.songs.is_empty() => {
                        let s = l.songs[dice(l.songs.len())].clone();
                        in_sets.insert(s.text.chars().next().unwrap());
                        l.push_set(&format!("{seed}-{step}"), false, vec![s.id]);
                    }
                    1 | 2 if !l.songs.is_empty() => {
                        // only the first letter tells which song it is
                        let s = dice(l.songs.len());
                        // replaced by the person: only what a sync replaces counts as lost
                        written.retain(|t| *t != l.songs[s].text);
                        l.songs[s].text = format!("{}\n{step}\n", &l.songs[s].text[..1]);
                        written.push(l.songs[s].text.clone());
                    }
                    3 if !l.songs.is_empty() => {
                        let s = dice(l.songs.len());
                        l.songs[s].notes = format!("nota {step}");
                    }
                    4 if deletes && !l.songs.is_empty() => {
                        let id = l.songs[dice(l.songs.len())].id;
                        l.delete_song(id);
                    }
                    5 if deletes && !l.trash.is_empty() => {
                        let t = dice(l.trash.len());
                        l.restore_song(t);
                    }
                    6 if !l.sets.is_empty() => {
                        let s = dice(l.sets.len());
                        l.sets[s].notes = format!("nota {step}");
                    }
                    _ => band.meet(i, dice(4) > 0, dice(2) == 0),
                }
            }
            for round in 0..6 {
                for i in 0..4 {
                    band.meet(i, true, round % 2 == 0);
                }
            }
            let state = |l: &Library| Base::of(l);
            for i in 0..4 {
                let was = state(&band.all[i]);
                band.meet(i, true, true);
                assert_eq!(was, state(&band.all[i]), "seed {seed}: {i} does not settle");
                assert_eq!(was, state(&band.all[0]), "seed {seed}: {i}");
            }
            for t in &written {
                assert!(band.all.iter().any(|l| l.songs.iter().chain(l.trash.iter().map(|t| &t.song)).any(|s| s.text == *t)), "seed {seed}: {t} lost");
            }
            if !deletes {
                for c in in_sets {
                    let l = &band.all[3];
                    assert!(l.sets.iter().flat_map(|s| &s.songs).filter_map(|id| l.song(*id)).any(|s| s.text.starts_with(c)), "seed {seed}: {c} left its set");
                }
                assert!(!met || band.all[3].songs.len() == 3, "seed {seed}: a song doubled");
                assert!(sets_whole(&band.all[3]), "seed {seed}: an empty set");
            }
        }
    }

    fn sets_whole(l: &Library) -> bool {
        l.sets.iter().all(|s| s.songs.len() == 1 && l.song(s.songs[0]).is_some())
    }
}
