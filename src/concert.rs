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

/// What the stage clock shows: time since the show began, time still to play
/// from the current song onwards (known durations only), and how many songs
/// still have no duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StageClock {
    pub elapsed: u32,
    pub remaining: u32,
    pub unknown: usize,
}

/// `durations` in set order, `pos` the current song, `in_song` seconds already
/// played of it, `since_start` seconds since the show began.
pub(crate) fn stage_clock(durations: &[Option<u32>], pos: usize, in_song: f64, since_start: f64) -> StageClock {
    let elapsed = since_start.max(0.0).round() as u32;
    let mut remaining = 0.0;
    let mut unknown = 0;
    for (i, d) in durations.iter().enumerate().skip(pos) {
        match d {
            Some(d) => {
                let d = *d as f64;
                remaining += if i == pos { (d - in_song.max(0.0)).max(0.0) } else { d };
            }
            None => unknown += 1,
        }
    }
    StageClock { elapsed, remaining: remaining.round() as u32, unknown }
}

/// A clock face "HH:MM" for a time of day in seconds (wraps at midnight).
pub(crate) fn hhmm(secs: u32) -> String {
    format!("{:02}:{:02}", (secs / 3600) % 24, (secs % 3600) / 60)
}

/// Seconds since midnight when a show ends, from now and what is left.
pub(crate) fn ends_at(now_secs: u32, remaining: u32) -> u32 {
    (now_secs + remaining) % 86_400
}

/// Reads a planned start "HH:MM" as seconds since midnight.
pub(crate) fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let h: u32 = h.trim().parse().ok()?;
    let m: u32 = m.trim().parse().ok()?;
    (h < 24 && m < 60).then_some(h * 3600 + m * 60)
}

/// How far the show is from its planned start at `now`: positive when it is
/// behind the plan (less played than the hour says), negative when ahead.
pub(crate) fn schedule_offset(planned: u32, now: u32, elapsed: u32) -> i64 {
    let mut expected = (now as i64 - planned as i64).rem_euclid(86_400);
    if expected > 12 * 3600 {
        expected -= 86_400;
    }
    expected - elapsed as i64
}

/// A time span for the schedule: "3h05", "12:30" or "0:08".
pub(crate) fn format_span(secs: u32) -> String {
    if secs >= 3600 {
        format!("{}h{:02}", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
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
        self.seen_elsewhere = std::mem::take(&mut local.seen_elsewhere);
        self.brought = std::mem::take(&mut local.brought);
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

/// A song as the search reads it.
struct Searched {
    body: String,
    /// without the chords, which cut words in two
    lyrics: String,
    key: Option<String>,
}

thread_local! {
    /// Kept by the song's text: the lists search the whole library at each frame.
    static SEARCHED: std::cell::RefCell<std::collections::HashMap<u64, std::rc::Rc<Searched>>> = Default::default();
}

fn searched(text: &str) -> std::rc::Rc<Searched> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    SEARCHED.with_borrow_mut(|kept| {
        // old versions of songs being written also stay here
        if kept.len() > 20_000 {
            kept.clear();
        }
        kept.entry(h.finish())
            .or_insert_with(|| {
                let body = fold(text);
                let lyrics = if body.contains('[') { fold(&crate::song::to_plain_lyrics(text)) } else { String::new() };
                std::rc::Rc::new(Searched { body, lyrics, key: crate::song::parse(text).meta.key })
            })
            .clone()
    })
}

pub fn matches_song(text: &str, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let s = searched(text);
    fold(query).split_whitespace().all(|word| match word.strip_prefix('#') {
        Some(key) => s.key.as_ref().is_some_and(|k| k.eq_ignore_ascii_case(key)),
        None => s.body.contains(word) || s.lyrics.contains(word),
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
    fn a_copy_is_told_apart_however_the_title_is_written() {
        for (text, copy) in [
            ("{title Um}\n[C]la\n", "{title Um (cópia)}\n[C]la\n"),
            ("{meta: title Um}\nla\n", "{meta: title Um (cópia)}\nla\n"),
            ("{t: t}\nt\n", "{t: t (cópia)}\nt\n"),
            ("Um\nArtista\n", "Um (cópia)\nArtista\n"),
            ("Title: Title\nla\n", "Title: Title (cópia)\nla\n"),
        ] {
            let title = crate::song::parse(text).meta.title;
            assert_eq!(crate::song::retitle(text, &title, &format!("{title} (cópia)")), copy);
        }
    }
    /// `cargo test --lib search_time -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn search_time() {
        let songs: Vec<String> = (0..2000).map(|i| format!("Song {i}\nArtist\nKey: G\n\n{}", "[G]Uma linha com a[C]cordes e palavras\n".repeat(40))).collect();
        for word in ["palavras", "acordes", "#g"] {
            let t = std::time::Instant::now();
            assert_eq!(songs.iter().filter(|s| matches_song(s, word)).count(), 2000);
            println!("{word}: {:?}", t.elapsed());
        }
    }
    #[test]
    fn rehearsal_tempo_stays_within_the_metronome() {
        assert_eq!(step_tempo(120., 5.), 125.);
        assert_eq!(step_tempo(32., -5.), 30.);
        assert_eq!(step_tempo(258., 5.), 260.);
    }

    #[test]
    fn the_stage_clock_counts_what_is_left_from_the_current_song() {
        let d = [Some(180), None, Some(120)];
        let c = stage_clock(&d, 0, 30., 35.);
        assert_eq!(c, StageClock { elapsed: 35, remaining: 270, unknown: 1 });
        let c = stage_clock(&d, 2, 30., 720.);
        assert_eq!(c, StageClock { elapsed: 720, remaining: 90, unknown: 0 });
        // a song that ran long leaves nothing of itself, but the next ones still count
        let c = stage_clock(&d, 0, 999., 10.);
        assert_eq!((c.remaining, c.unknown), (120, 1));
        // a show that has not started yet does not count backwards
        assert_eq!(stage_clock(&d, 0, 0., -5.).elapsed, 0);
        // past the end there is nothing left to play
        assert_eq!(stage_clock(&d, 3, 0., 999.).remaining, 0);
    }

    #[test]
    fn the_expected_end_wraps_at_midnight() {
        let now = 23 * 3600 + 50 * 60;
        assert_eq!(hhmm(ends_at(now, 20 * 60)), "00:10");
        assert_eq!(hhmm(ends_at(9 * 3600 + 5 * 60, 65 * 60)), "10:10");
        assert_eq!(hhmm(3725), "01:02");
    }

    #[test]
    fn the_planned_start_tells_if_the_show_is_ahead_or_behind() {
        assert_eq!(parse_hhmm("21:05"), Some(21 * 3600 + 5 * 60));
        assert_eq!(parse_hhmm(" 9:30 "), Some(9 * 3600 + 30 * 60));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("21:60"), None);
        assert_eq!(parse_hhmm("noite"), None);
        let planned = 21 * 3600;
        // ten minutes past the planned start, only three played: two behind
        assert_eq!(schedule_offset(planned, planned + 300, 180), 120);
        // started ten minutes early
        assert_eq!(schedule_offset(planned, planned - 600, 0), -600);
        // exactly on time
        assert_eq!(schedule_offset(planned, planned + 600, 600), 0);
        // after midnight, still behind by ten minutes
        assert_eq!(schedule_offset(23 * 3600 + 50 * 60, 10 * 60, 10 * 60), 600);
        assert_eq!(format_span(3 * 3600 + 5 * 60), "3h05");
        assert_eq!(format_span(12 * 60 + 30), "12:30");
        assert_eq!(format_span(8), "0:08");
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
