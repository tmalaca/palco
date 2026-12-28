//! Concert preparation, song search and the local editor journal.
use crate::library::Library;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revision {
    pub uid: String,
    pub text: String,
    pub at: u64,
}

pub(crate) struct Readiness {
    pub title: String,
    pub key: Option<String>,
    pub placeholder: bool,
    pub no_duration: bool,
    pub attached: bool,
    pub missing: Vec<String>,
}

/// Rehearsal tempo after a step, within what the metronome plays.
pub(crate) fn step_tempo(bpm: f32, step: f32) -> f32 {
    (bpm + step).clamp(30., 260.)
}

/// One pass over the part being rehearsed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pass {
    pub start: f64,
    pub page: usize,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Loop {
    /// A new part or tempo: the bar starts now.
    Begin(Pass),
    /// The next pass begins on the bar line just crossed; the metronome keeps its own clock.
    Again(Pass),
    Playing(Pass),
}

/// Seconds in a pass of `bars` bars.
pub(crate) fn pass_length(bars: u32, beats_per_bar: u32, bpm: f32) -> f64 {
    60. * bars.max(1) as f64 * beats_per_bar.max(1) as f64 / bpm.max(1.) as f64
}

pub(crate) fn rehearse(current: Option<Pass>, page: usize, now: f64, length: f64) -> Loop {
    match current {
        Some(pass) if pass.page == page => {
            let passes = ((now - pass.start) / length).floor();
            if passes >= 1. {
                Loop::Again(Pass { start: pass.start + passes * length, page })
            } else {
                Loop::Playing(pass)
            }
        }
        _ => Loop::Begin(Pass { start: now, page }),
    }
}

impl Library {
    /// The set the person chose (a folder too), else the next concert, else the first set with songs.
    pub(crate) fn featured_set(&self, selected: Option<&str>, today: &str) -> Option<usize> {
        selected
            .and_then(|uid| self.sets.iter().position(|s| s.uid == uid && !s.songs.is_empty()))
            .or_else(|| self.next_concert(today))
            .or_else(|| self.set_order(false).into_iter().find(|&i| !self.sets[i].songs.is_empty()))
    }

    pub(crate) fn preflight(&self, i: usize, available: impl Fn(&str) -> bool) -> Vec<Option<Readiness>> {
        let Some(set) = self.sets.get(i) else { return Vec::new() };
        set.songs
            .iter()
            .map(|&id| {
                let song = self.song(id)?;
                let meta = crate::song::parse(&song.text).meta;
                let shift = set.keys.get(&id).copied().unwrap_or(song.transpose);
                Some(Readiness {
                    title: meta.title,
                    key: meta.key.map(|k| crate::song::transpose_key(&k, shift, crate::song::Enharmonic::Auto)),
                    placeholder: meta.artist == crate::library::PLACEHOLDER_ARTIST,
                    no_duration: meta.duration.is_none(),
                    attached: !song.files.is_empty(),
                    missing: song.files.iter().filter(|f| !available(&f.path)).map(|f| f.name.clone()).collect(),
                })
            })
            .collect()
    }

    pub fn next_concert(&self, today: &str) -> Option<usize> {
        let today = day(today)?;
        self.sets
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.folder && !s.songs.is_empty())
            .filter_map(|(i, s)| Some((day(&s.date).filter(|d| *d >= today)?, !s.pinned, i)))
            .min()
            .map(|(_, _, i)| i)
    }
    /// Keep only this device's history for songs still present after replacement.
    pub(crate) fn take_local_history(&mut self, local: &mut Self) {
        let active: std::collections::HashSet<_> = self.songs.iter().map(|s| s.uid.as_str()).collect();
        self.revisions = std::mem::take(&mut local.revisions);
        self.revisions.retain(|v| active.contains(v.uid.as_str()));
    }
    pub(crate) fn remember_edit(&mut self, i: usize) {
        let s = &self.songs[i];
        if s.uid.is_empty() || s.text.len() > 2 << 20 {
            return;
        }
        self.revisions.insert(
            0,
            Revision {
                uid: s.uid.clone(),
                text: s.text.clone(),
                at: crate::library::unix_now(),
            },
        );
        let mut count = 0;
        let mut bytes = 0;
        self.revisions.retain(|r| {
            if r.uid == s.uid {
                count += 1;
                if count > 10 {
                    return false;
                }
            }
            bytes += r.text.len() + r.uid.len() + 32;
            bytes <= 8 << 20
        });
    }
}

/// A set's date. People also type them without the zeros.
pub(crate) fn day(text: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

/// Small letters without accents, to search and to put in alphabetical order.
pub(crate) fn fold(text: &str) -> String {
    let lower = text.to_lowercase();
    // letters written as two ("œuvre"), and accents typed as a mark after the letter
    let lower = if lower.contains(['œ', 'æ', 'ß']) { lower.replace('œ', "oe").replace('æ', "ae").replace('ß', "ss") } else { lower };
    lower
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            _ => c,
        })
        .collect()
}
pub fn matches_song(text: &str, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let body = fold(text);
    let lyrics = if body.contains('[') {
        fold(&crate::song::to_plain_lyrics(text))
    } else {
        String::new()
    };
    fold(query).split_whitespace().all(|word| {
        if let Some(key) = word.strip_prefix('#') {
            return crate::song::parse(text).meta.key.is_some_and(|k| k.eq_ignore_ascii_case(key));
        }
        body.contains(word) || lyrics.contains(word)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognized_songs_keep_their_revisions_until_deleted() {
        let mut local = Library::default();
        let id = local.add_song("Test".into());
        local.remember_edit(0);
        let mut cloud = Library::default();
        cloud.add_song("Test".into());
        crate::sync::merge(&mut local, &cloud, std::path::Path::new(""));
        assert_eq!(local.revisions[0].uid, local.songs[0].uid);
        let mut restored = local.clone();
        restored.restore_from(Library::default(), std::path::Path::new(""));
        assert!(restored.revisions.is_empty());
        local.delete_song(id);
        assert!(local.revisions.is_empty());
    }
    #[test]
    fn preflight_uses_local_availability_and_distinguishes_unset_metadata() {
        let mut l = Library::default();
        let id = l.add_song("Test\nArtist\n".into());
        let i = l.push_set("Set", false, vec![id, 42_313]);
        let file = serde_json::from_value(serde_json::json!({"path":"path","name":"part.pdf","kind":"Pdf"})).unwrap();
        l.song_mut(id).unwrap().files.push(file);
        assert_eq!(l.featured_set(None, "2026-01-01"), Some(i));
        let result = l.preflight(i, |_| false);
        assert!(matches!(result[0].as_ref(),Some(r) if r.key.is_none() && r.no_duration && r.missing == ["part.pdf"]));
        assert!(result[1].is_none());
        assert!(l.preflight(i, |_| true)[0].as_ref().unwrap().missing.is_empty());
    }
    #[test]
    fn rehearsal_tempo_stays_within_the_metronome() {
        assert_eq!(step_tempo(120., 5.), 125.);
        assert_eq!(step_tempo(32., -5.), 30.);
        assert_eq!(step_tempo(258., 5.), 260.);
    }
    #[test]
    fn a_pass_lasts_whole_bars() {
        assert_eq!(pass_length(1, 4, 120.), 2.);
        assert_eq!(pass_length(64, 3, 90.), 128.);
        assert_eq!(pass_length(4, 6, 60.), 24.);
    }
    #[test]
    fn passes_follow_each_other_on_the_bar_line() {
        let first = Pass { start: 10., page: 1 };
        assert_eq!(rehearse(None, 1, 10., 2.), Loop::Begin(first));
        assert_eq!(rehearse(Some(first), 1, 11.9, 2.), Loop::Playing(first));
        assert_eq!(rehearse(Some(first), 1, 12.3, 2.), Loop::Again(Pass { start: 12., page: 1 }));
        // The screen was away for a while.
        assert_eq!(rehearse(Some(first), 1, 17., 2.), Loop::Again(Pass { start: 16., page: 1 }));
        assert_eq!(rehearse(Some(first), 2, 11., 2.), Loop::Begin(Pass { start: 11., page: 2 }));
    }
    #[test]
    fn upcoming_skips_past_dates_and_folders() {
        let mut l = Library::default();
        let song = l.add_song("Uma\n".into());
        for date in ["2026-01-01", "2027-01-02", "2027-01-01", "2026-12-25"] {
            let i = l.push_set(date, date == "2026-12-25", vec![song]);
            l.sets[i].date = date.into();
        }
        assert_eq!(l.next_concert("2026-12-24"), Some(2));
        assert_eq!(l.next_concert("2027-02-01"), None);
    }
    #[test]
    fn upcoming_reads_dates_typed_without_zeros() {
        let mut l = Library::default();
        let song = l.add_song("Uma\n".into());
        for date in ["2026-9-1", "2027-10-02", " 2027-1-5 ", "2027-01-07", "soon"] {
            let i = l.push_set(date, false, vec![song]);
            l.sets[i].date = date.into();
        }
        assert_eq!(l.next_concert("2026-12-23"), Some(2));
        assert_eq!(l.next_concert("2027-01-05"), Some(2));
        assert_eq!(l.next_concert("2027-01-06"), Some(3));
    }
    #[test]
    fn editor_history_is_local_bounded_and_reversible() {
        let mut l = Library::default();
        let id = l.add_song("A".into());
        let uid = l.song(id).unwrap().uid.clone();
        for n in 0..15 {
            let base = l.song(id).unwrap().text.clone();
            l.save_edit(id, &uid, &base, n.to_string());
        }
        assert_eq!(l.revisions.len(), 10);
        assert_eq!(l.revisions[0].text, "13");
        assert!(l.without_secrets().revisions.is_empty());
        let old = l.revisions[0].text.clone();
        l.save_edit(id, &uid, "14", old);
        assert_eq!(l.revisions[0].text, "14");
    }
    #[test]
    fn search_combines_accents_key_and_chords() {
        let s = "Canção\nInês\nKey: G\n\n[Am]Outra [G]vez";
        assert!(matches_song(s, "ines cancao #g [am] vez"));
        assert!(!matches_song(s, "#a"));
        assert!(!matches_song(s, "[a]"));
    }
}
