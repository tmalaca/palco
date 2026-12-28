//! The library by artist, key, tag and stars (the "Grupos" tab).

use crate::concert::fold;
use crate::library::{Library, PLACEHOLDER_ARTIST};
use crate::song::{self, Meta, Song};

/// Artists, keys, tags and star counts of the library (the "Grupos" tab).
#[derive(Default, Debug)]
pub struct Groups {
    pub artists: Vec<(String, usize)>,
    pub keys: Vec<(String, usize)>,
    pub tags: Vec<(String, usize)>,
    pub untagged: usize,
    /// songs with at least n stars, n = 1..=5 (index 0 unused)
    pub stars: [usize; 6],
}

impl Library {
    /// Artists, keys, tags and stars with how many songs each
    /// (MobileSheets library tabs, SongbookPro tags).
    pub fn groups(&self) -> Groups {
        self.groups_by(|s| song::parse(&s.text).meta)
    }

    /// The same, with each song's details already read by who asks every frame.
    pub fn groups_by(&self, details: impl Fn(&Song) -> Meta) -> Groups {
        // in alphabetical order, with "Á" beside "A"
        let mut artists: std::collections::BTreeMap<(String, String), (String, usize)> = Default::default();
        let mut keys: std::collections::BTreeMap<String, usize> = Default::default();
        let mut tags = artists.clone();
        let mut g = Groups::default();
        for s in &self.songs {
            let m = details(s);
            let a = m.artist.trim();
            if !a.is_empty() && a != PLACEHOLDER_ARTIST {
                artists.entry((fold(a), a.to_lowercase())).or_insert_with(|| (a.to_string(), 0)).1 += 1;
            }
            if let Some(k) = m.key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
                *keys.entry(k.to_string()).or_default() += 1;
            }
            if m.tags.is_empty() {
                g.untagged += 1;
            }
            for t in &m.tags {
                tags.entry((fold(t), t.to_lowercase())).or_insert_with(|| (t.clone(), 0)).1 += 1;
            }
            for n in 1..=5u8 {
                if s.rating >= n {
                    g.stars[n as usize] += 1;
                }
            }
        }
        g.artists = artists.into_values().collect();
        g.keys = keys.into_iter().collect();
        g.tags = tags.into_values().collect();
        g
    }
}
