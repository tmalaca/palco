//! A song brought in on two devices has two identities (`uid`) until they meet. Then it goes
//! by the smaller one everywhere, and `Library::renamed` remembers what the other became, so
//! that whoever still uses the old name is understood. Every device picks the same name,
//! whatever the order in which they meet.

use crate::lan::Base;
use crate::library::Library;
use crate::sync::{ensure_identities, file_names, is_uid, set_version, uids};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Old uid → the one it became, always a smaller one (so there are no loops).
pub type Renamed = BTreeMap<String, String>;

const MAX_RENAMED: usize = 100_000;

/// What changed so that two libraries speak of the same songs by the same names.
#[derive(Default)]
pub struct Aligned {
    /// songs found to be the same in this meeting
    pub recognized: usize,
    /// fingerprints of sets, before → after: they name their songs by uid
    sets: HashMap<u64, u64>,
}

pub fn current<'a>(renamed: &'a Renamed, uid: &'a str) -> &'a str {
    let mut at = uid;
    while let Some(next) = renamed.get(at).filter(|n| n.as_str() < at) {
        at = next;
    }
    at
}

fn same(renamed: &mut Renamed, a: &str, b: &str) {
    let (a, b) = (current(renamed, a).to_string(), current(renamed, b).to_string());
    if a != b && renamed.len() < MAX_RENAMED {
        renamed.insert(a.clone().max(b.clone()), a.min(b));
    }
}

/// Make `ours` and `theirs` name the same songs alike, by what each knows. `look`: also find
/// songs with the same words and files under two names.
pub fn align(ours: &mut Library, theirs: &mut Library, look: bool) -> Aligned {
    ensure_identities(ours);
    ensure_identities(theirs);
    let mut done = Aligned::default();
    let before = [set_versions(ours), set_versions(theirs)];
    for (a, b) in theirs.renamed.iter().filter(|(a, b)| is_uid(a) && is_uid(b)) {
        same(&mut ours.renamed, a, b);
    }
    rename_songs(ours, None);
    rename_songs(theirs, Some(&ours.renamed));
    if look {
        for (a, b) in pairs(ours, theirs) {
            same(&mut ours.renamed, &a, &b);
            done.recognized += 1;
        }
        rename_songs(ours, None);
        rename_songs(theirs, Some(&ours.renamed));
    }
    let after = [set_versions(ours), set_versions(theirs)];
    done.sets = before.into_iter().flatten().zip(after.into_iter().flatten()).filter(|(a, b)| a != b).collect();
    theirs.renamed.clone_from(&ours.renamed);
    for lib in [&mut *ours, theirs] {
        done.follow(lib);
    }
    done
}

fn set_versions(lib: &Library) -> Vec<u64> {
    let u = uids(lib);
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
    for (uid, i) in old {
        let mut to = current(names, &uid).to_string();
        let mut n = 1;
        while !used.insert(to.clone()) {
            n += 1;
            to = format!("{uid}-{n}");
        }
        for r in lib.revisions.iter_mut().filter(|r| r.uid == uid) {
            r.uid.clone_from(&to);
        }
        lib.songs[i].uid = to;
    }
}

impl Aligned {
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
        let (now, old): (Vec<_>, Vec<_>) = base.songs.iter().partition(|(u, _)| current(renamed, u) == u.as_str());
        Base {
            songs: old.into_iter().chain(now).map(|(u, v)| (current(renamed, u).to_string(), *v)).collect(),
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
        for seed in 1..=150u64 {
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
            let mut written = Vec::new();
            let mut in_sets: HashSet<char> = HashSet::new();
            for step in 0..40 {
                let i = dice(4);
                let l = &mut band.all[i];
                match dice(9) {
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
                assert!(sets_whole(&band.all[3]), "seed {seed}: an empty set");
            }
        }
    }

    fn sets_whole(l: &Library) -> bool {
        l.sets.iter().all(|s| s.songs.len() == 1 && l.song(s.songs[0]).is_some())
    }
}
