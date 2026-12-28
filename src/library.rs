//! The song library, sets and preferences, saved as one JSON file.

use crate::concert::fold;
use crate::i18n::tr;
use crate::song::{self, ChordStyle, Enharmonic, Song};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct SongSet {
    /// The same on every device (see `crate::sync`).
    #[serde(default)]
    pub uid: String,
    /// Fingerprint of the version last seen in the cloud.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced: Option<u64>,
    pub name: String,
    pub songs: Vec<u64>,
    /// A folder (for example one per band) rather than a set: its songs, in
    /// the order the user put them, and it can be played as a set straight away.
    #[serde(default)]
    pub folder: bool,
    /// For a set made inside a folder: that folder's name (its songs are
    /// picked from the folder only).
    #[serde(default)]
    pub parent: Option<String>,
    /// Kept at the top of the lists (SongbookPro "Pin set").
    #[serde(default)]
    pub pinned: bool,
    /// Date of the gig or rehearsal, "AAAA-MM-DD" (SongbookPro set date).
    #[serde(default)]
    pub date: String,
    /// Notes for the whole set (SongbookPro "Set Notes").
    #[serde(default)]
    pub notes: String,
    /// Semitones for a song in this set only (SongbookPro SetItems.keyOfset).
    #[serde(default)]
    pub keys: std::collections::BTreeMap<u64, i32>,
}

impl SongSet {
    pub fn new(name: impl Into<String>) -> Self {
        SongSet { uid: crate::sync::new_uid(), name: name.into(), ..Default::default() }
    }

    pub fn new_folder(name: impl Into<String>) -> Self {
        SongSet { folder: true, ..SongSet::new(name) }
    }
}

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

/// How "Ordenar" reorders a set or folder.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SetSort {
    Title,
    Artist,
    Key,
    Shuffle,
}

/// Second line of a placeholder song (shown where the artist goes).
pub const PLACEHOLDER_ARTIST: &str = "(por arranjar)";

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from >= v.len() || to >= v.len() || from == to {
        return;
    }
    let x = v.remove(from);
    v.insert(to, x);
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ChordPosition {
    Above,
    Inline,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum SortBy {
    Title,
    Artist,
    Key,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    // Style ▸ Key
    pub perform_transposition: bool,
    pub capo_enabled: bool,
    pub capo_modulates_down: bool,
    pub instrument: i32,
    pub enharmonic: Enharmonic,
    // Style ▸ Chords
    pub chord_position: ChordPosition,
    pub chord_style: ChordStyle,
    pub decoration: usize,
    pub lowercase_minor: u8,
    pub chord_color: usize,
    // Style ▸ Text
    pub font_scale: f32,
    pub monospace: bool,
    /// the older typeface instead of the modern one (whole app)
    pub classic_font: bool,
    pub line_spacing: f32,
    // Display
    pub low_light: bool,
    /// no slides or fades
    pub reduce_motion: bool,
    pub show_metadata: bool,
    pub show_notes: bool,
    // Metronome
    pub metronome_bpm: f32,
    pub min_bpm: f32,
    pub max_bpm: f32,
    pub metronome_count_in: u32,
    pub blink_divisor: f32,
    // Autoscroll / playback
    pub default_duration: u32,
    pub autoscroll_auto_start: f32,
    // Pedals / scrolling
    pub scroll_percentage: f32,
    // Songs menu
    pub strip_the: bool,
    pub min_rows_for_index: usize,
    pub sort_by: SortBy,
    pub set_show_numbers: bool,
    // Messages
    pub flash_per_word: f32,
    // Song editor: chords on their own line above the words (no brackets)
    pub editor_chords_above: bool,
    // Song order: follow the song's "Flow:" line
    pub follow_flow: bool,
    // Chord diagrams: 0 guitar, 1 ukulele, 2 piano, 3 cavaquinho, 4 mandolin (OpenSong instrument list)
    pub diagram_instrument: usize,
    pub show_diagrams_bar: bool,
    // Tablature in the charts (hidden, only its chords are shown)
    pub show_tabs: bool,
    // Tuner / tone generator reference A4
    pub reference_hz: f32,
    // Bottom bar with set position and section shortcuts (always shown while a set plays)
    pub show_live_bar: bool,
    // Row of accented letters above the text being typed (Android keyboard can't send them)
    pub accent_bar: bool,
    // Page view (SongbookPro style): sections fill screen-sized pages, swipe to turn
    pub page_mode: bool,
    // 0 automatic (2 on a wide landscape screen), else 1–3 columns per page
    pub page_columns: usize,
    // shrink the text until the whole song fits on one page
    pub fit_page: bool,
    // faint arrows at the page edges (MobileSheets "Show semi-transparent arrows for page turns")
    pub page_arrows: bool,
    // mirror chord diagrams (SongbookPro "Left handed chord charts")
    pub left_handed: bool,
    // stop the metronome after this many seconds, 0 = never (SongbookPro "Metronome timeout")
    pub metronome_timeout: u32,
    // save a copy of the library every week (SongbookPro "Auto backup")
    pub auto_backup: bool,
    // open on the last song instead of the home screen
    pub start_in_song: bool,
    // reopen the set that was playing (MobileSheets "Resume Viewing Song or Setlist at Startup")
    pub resume_set: bool,
    // show the next song of the set at the bottom (SongbookPro "Next song (Compact)")
    pub show_next_song: bool,
    // sheet music: two pages side by side on a wide screen (MobileSheets two-page mode)
    pub sheet_two_pages: bool,
    // turn half a page first (MobileSheets "Half page turns")
    pub half_page: bool,
    // cut white margins (SongbookPro/MobileSheets "Auto crop")
    pub sheet_crop: bool,
    // invert sheet colours in low light (SongbookPro "Invert pdf colors")
    pub sheet_invert: bool,
    // start the backing track with the song
    pub track_autoplay: bool,
    // band link: name shown to the others, and port
    pub band_name: String,
    // MIDI: next/previous song or page from these notes/controllers
    pub midi_next: Option<u8>,
    pub midi_prev: Option<u8>,
    // MIDI channel 1-16 for messages sent when a song opens
    pub midi_channel: u8,
    // WebDAV: folder address, user and password, sync at start
    pub cloud_url: String,
    pub cloud_user: String,
    pub cloud_pass: String,
    /// the server that password was typed for (`login::server_of`)
    pub cloud_pass_for: String,
    pub cloud_auto: bool,
    // projector: lyric lines per slide (OpenSong "Lines per slide")
    pub present_lines: usize,
    // autoscroll lasts as long as the backing track when the song has no Duration (OpenSong "Use duration of link audio file")
    pub autoscroll_track: bool,
    // 0 lyrics and chords, 1 lyrics only (singers), 2 chords only (OpenSong "Show chords" / "Show lyrics")
    pub show_mode: usize,
    // tint behind choruses, bridges and pre-choruses (OpenSong "Chorus background", "Bridge background")
    pub section_colors: bool,
    // clock and battery in the top bar (OpenSong action bar "Clock", "Battery")
    pub show_clock: bool,
    // OpenSong "Stage Mode": one section at a time, as large as fits, in a box
    pub stage_mode: bool,
    // interface language: 0 English (default), 1 Portuguese, 2 French, 3 Spanish (crate::i18n::LANGUAGES)
    pub language: usize,
    /// The language was picked on the first start (a library from before has it)
    #[serde(default = "yes")]
    pub language_chosen: bool,
    // metronome sound: 0 click, 1 wood, 2 bell, 3 hi-hat, 4 digital (OpenSong metronome sounds)
    pub metronome_sound: usize,
    pub levels: crate::player::Levels,
    // tuner instrument (index into audio::TUNINGS; 0 chromatic)
    pub tuner_instrument: usize,
    // computer and tablet: this device's permanent code, the code others must type to
    // sync with it, whether it answers them, and the last computer used
    pub lan_device: String,
    pub lan_code: String,
    pub lan_serve: bool,
    pub lan_last: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            perform_transposition: true,
            capo_enabled: false,
            capo_modulates_down: true,
            instrument: 0,
            enharmonic: Enharmonic::Auto,
            chord_position: ChordPosition::Above,
            chord_style: ChordStyle::Alpha,
            decoration: 0,
            lowercase_minor: 0,
            chord_color: 0,
            font_scale: 1.0,
            monospace: false,
            classic_font: false,
            line_spacing: 1.0,
            low_light: true,
            reduce_motion: false,
            show_metadata: true,
            show_notes: true,
            metronome_bpm: 96.0,
            min_bpm: 40.0,
            max_bpm: 200.0,
            metronome_count_in: 0,
            blink_divisor: 2.0,
            default_duration: 300,
            autoscroll_auto_start: 0.0,
            scroll_percentage: 0.75,
            strip_the: true,
            min_rows_for_index: 30,
            sort_by: SortBy::Title,
            set_show_numbers: true,
            flash_per_word: 0.3,
            editor_chords_above: true,
            follow_flow: true,
            diagram_instrument: 0,
            show_diagrams_bar: false,
            show_tabs: true,
            reference_hz: 440.0,
            show_live_bar: false,
            accent_bar: true,
            page_mode: true,
            page_columns: 0,
            fit_page: false,
            page_arrows: true,
            left_handed: false,
            metronome_timeout: 0,
            auto_backup: true,
            start_in_song: false,
            resume_set: true,
            show_next_song: true,
            sheet_two_pages: true,
            half_page: false,
            sheet_crop: true,
            sheet_invert: true,
            track_autoplay: false,
            band_name: String::new(),
            midi_next: None,
            midi_prev: None,
            midi_channel: 1,
            cloud_url: String::new(),
            cloud_user: String::new(),
            cloud_pass: String::new(),
            cloud_pass_for: String::new(),
            cloud_auto: false,
            present_lines: 4,
            autoscroll_track: true,
            show_mode: 0,
            section_colors: false,
            show_clock: false,
            stage_mode: false,
            language: 0,
            language_chosen: false,
            metronome_sound: 0,
            levels: Default::default(),
            tuner_instrument: 0,
            lan_device: String::new(),
            lan_code: String::new(),
            lan_serve: false,
            lan_last: String::new(),
        }
    }
}

/// A deleted song kept for restoring.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct TrashItem {
    pub song: Song,
    /// Unix time (seconds) of the deletion.
    pub deleted: u64,
}

/// One time a song was opened for playing.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct HistoryEntry {
    pub song: u64,
    pub title: String,
    /// Unix time (seconds).
    pub at: u64,
    pub set: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Library {
    pub songs: Vec<Song>,
    pub sets: Vec<SongSet>,
    pub settings: Settings,
    pub next_id: u64,
    pub last_song: Option<u64>,
    pub trash: Vec<TrashItem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<crate::concert::Revision>,
    pub history: Vec<HistoryEntry>,
    /// Set playing when the app was closed, and the position in it.
    pub last_set: Option<(String, usize)>,
    /// Unix time of the last weekly backup.
    pub last_backup: u64,
    /// Named copies of the settings (OpenSong "Profiles"), e.g. one per musician.
    pub profiles: Vec<(String, Settings)>,
    /// Deleted songs and sets, so that syncing does not bring them back.
    pub deleted: Vec<crate::sync::Tombstone>,
    /// What songs known by two identities are called now (see `names`).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub renamed: crate::names::Renamed,
    /// The cloud folder that every `synced` speaks of.
    pub synced_with: String,
    /// What was last seen in each computer this device syncs with (by its code).
    pub lan_bases: std::collections::BTreeMap<String, crate::lan::Base>,
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Unix seconds -> (year, month, day, hour, minute) on the person's clock.
pub fn civil(t: u64) -> (i64, u32, u32, u32, u32) {
    use chrono::{Datelike, TimeZone, Timelike};
    let d = chrono::Local.timestamp_opt(t as i64, 0).earliest().unwrap_or_default();
    (d.year() as i64, d.month(), d.day(), d.hour(), d.minute())
}

pub fn format_date(t: u64) -> String {
    let (y, m, d, _, _) = civil(t);
    format!("{d:02}/{m:02}/{y}")
}

pub fn format_date_time(t: u64) -> String {
    let (y, m, d, h, mi) = civil(t);
    format!("{d:02}/{m:02}/{y} {h:02}:{mi:02}")
}

impl Library {
    pub fn load(path: &Path) -> Option<Library> {
        let data = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&data).ok()
    }

    /// Put right what older versions saved: songs and sets without a uid, and the cloud
    /// login copied into every profile.
    pub fn upgrade(&mut self) {
        crate::sync::ensure_identities(self);
        for (_, p) in &mut self.profiles {
            p.clear_login();
        }
        self.settings.tidy_login();
    }

    /// About to sync with the folder at `url`. What was last seen in another one says
    /// nothing about this one.
    pub fn use_server(&mut self, url: &str) {
        let server = crate::login::url_without_login(url.trim()).trim_end_matches('/').to_string();
        if !self.synced_with.is_empty() && self.synced_with != server {
            for synced in self.songs.iter_mut().map(|s| &mut s.synced).chain(self.sets.iter_mut().map(|s| &mut s.synced)) {
                *synced = None;
            }
        }
        self.synced_with = server;
    }

    /// Some song, also in the Trash, still has this attached file.
    pub fn uses_file(&self, path: &str) -> bool {
        self.songs.iter().chain(self.trash.iter().map(|t| &t.song)).any(|s| s.files.iter().any(|f| f.path == path))
    }

    /// Go back to a backup. This device's cloud account stays, and the backup counts as
    /// a change of the person's to what was here: the next sync sends it instead of
    /// undoing it. Attached files are looked for in `files_dir`, whatever the backup says.
    pub fn restore_from(&mut self, mut backup: Library, files_dir: &Path) {
        backup.upgrade();
        crate::names::align(self, &mut backup, false);
        for f in backup.songs.iter_mut().chain(backup.trash.iter_mut().map(|t| &mut t.song)).flat_map(|s| &mut s.files) {
            // older versions gave longer names than `file_name` does: one that is here stays
            let here = Path::new(&f.path).file_name().map(|n| files_dir.join(n)).filter(|p| p.is_file());
            f.path = here.unwrap_or_else(|| files_dir.join(crate::sync::file_name(&f.path))).to_string_lossy().into_owned();
        }
        backup.settings.copy_login(&self.settings);
        backup.settings.copy_lan(&self.settings);
        backup.lan_bases = std::mem::take(&mut self.lan_bases);
        let gone: std::collections::HashSet<String> = self.deleted.iter().map(|t| t.uid.clone()).collect();
        // the cloud's version that this device had seen
        let seen: std::collections::HashMap<String, Option<u64>> =
            self.songs.iter().map(|s| (s.uid.clone(), s.synced)).chain(self.sets.iter().map(|s| (s.uid.clone(), s.synced))).collect();
        for (uid, synced) in backup.songs.iter_mut().map(|s| (&mut s.uid, &mut s.synced)).chain(backup.sets.iter_mut().map(|s| (&mut s.uid, &mut s.synced))) {
            *synced = seen.get(uid).copied().flatten();
            if gone.contains(uid) {
                *uid = crate::sync::new_uid();
            }
        }
        backup.take_local_history(self);
        backup.deleted = std::mem::take(&mut self.deleted);
        backup.synced_with = std::mem::take(&mut self.synced_with);
        backup.next_id = backup.next_id.max(self.next_id);
        crate::sync::forget_living(&mut backup);
        *self = backup;
    }

    /// Save what was written in the editor. `base` is the song's text when editing began:
    /// if it changed since (a sync), that version is kept in the recycle bin. A song that is
    /// gone is added again. Returns the song's id.
    pub fn save_edit(&mut self, id: u64, uid: &str, base: &str, text: String) -> u64 {
        // the same song may have another id by now, and the id another song
        let uid = crate::names::current(&self.renamed, uid);
        let found = self.songs.iter().position(|s| s.uid == uid).or_else(|| self.songs.iter().position(|s| s.id == id && s.text == base));
        let Some(i) = found else { return self.add_song(text) };
        if self.songs[i].text != base && self.songs[i].text != text {
            let mut other = self.songs[i].clone();
            other.id = self.new_id();
            self.trash.insert(0, TrashItem { song: other, deleted: unix_now() });
        }
        if self.songs[i].text != text { self.remember_edit(i); }
        self.songs[i].text = text;
        self.songs[i].id
    }

    /// Undo a find-and-replace: (song uid, text before, text after). Songs changed since
    /// then, by the person or by a sync, stay as they are.
    pub fn undo_replace(&mut self, changes: Vec<(String, String, String)>) {
        for (uid, before, after) in changes {
            let uid = crate::names::current(&self.renamed, &uid);
            if let Some(s) = self.songs.iter_mut().find(|s| s.uid == uid && s.text == after) {
                s.text = before;
            }
        }
    }

    pub(crate) fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn add_song(&mut self, text: String) -> u64 {
        let id = self.new_id();
        self.songs.push(Song { id, uid: crate::sync::new_uid(), synced: None, text, favorite: false, notes: String::new(), transpose: 0, drawings: Vec::new(), rating: 0, files: Vec::new(), sheet: false, bookmarks: Vec::new(), links: Vec::new(), urls: Vec::new(), zoom: None });
        id
    }

    pub fn song(&self, id: u64) -> Option<&Song> {
        self.songs.iter().find(|s| s.id == id)
    }

    pub fn song_mut(&mut self, id: u64) -> Option<&mut Song> {
        self.songs.iter_mut().find(|s| s.id == id)
    }

    /// Move a song to the recycle bin (it leaves every set).
    pub fn delete_song(&mut self, id: u64) {
        if let Some(pos) = self.songs.iter().position(|s| s.id == id) {
            let song = self.songs.remove(pos);
            self.revisions.retain(|v| v.uid != song.uid);
            crate::sync::bury_song(&mut self.deleted, &song);
            self.trash.insert(0, TrashItem { song, deleted: unix_now() });
        }
        for set in &mut self.sets {
            set.songs.retain(|s| *s != id);
            set.keys.remove(&id);
        }
    }

    /// Rename a folder and keep its sets pointing at it.
    pub fn rename_set(&mut self, index: usize, name: String) {
        let Some(set) = self.sets.get_mut(index) else { return };
        let old = std::mem::replace(&mut set.name, name.clone());
        if set.folder {
            for s in &mut self.sets {
                if s.parent.as_deref() == Some(old.as_str()) {
                    s.parent = Some(name.clone());
                }
            }
        }
    }

    /// Remove a set or folder; sets made inside a removed folder stay, unlinked.
    pub fn remove_set(&mut self, index: usize) {
        if index >= self.sets.len() {
            return;
        }
        crate::sync::bury_set(self, index);
        let set = self.sets.remove(index);
        if set.folder {
            for s in &mut self.sets {
                if s.parent.as_deref() == Some(set.name.as_str()) {
                    s.parent = None;
                }
            }
        }
    }

    /// The songs a set may pick from: its folder's songs, or the whole library.
    pub fn pick_pool(&self, index: usize) -> Vec<u64> {
        let parent = self.sets.get(index).and_then(|s| s.parent.clone());
        match parent.and_then(|p| self.sets.iter().find(|s| s.folder && s.name == p)) {
            Some(f) => f.songs.clone(),
            None => self.songs.iter().map(|s| s.id).collect(),
        }
    }

    /// Reorder a set or folder (MobileSheets "Sort: A-Z / Shuffle").
    /// Returns the old order so it can be undone.
    pub fn sort_set(&mut self, index: usize, how: SetSort, seed: u64) -> Option<Vec<u64>> {
        let old = self.sets.get(index)?.songs.clone();
        let key = |id: &u64| -> (String, String) {
            let m = self.song(*id).map(|s| song::parse(&s.text).meta).unwrap_or_default();
            let t = self.sort_title(&m.title);
            match how {
                SetSort::Artist => (fold(&m.artist), t),
                // the key it has in this set, as the list shows it
                SetSort::Key => {
                    let shift = self.sets[index].keys.get(id).copied().unwrap_or_else(|| self.song(*id).map_or(0, |s| s.transpose));
                    (m.key.map(|k| song::transpose_key(&k, shift, self.settings.enharmonic).to_lowercase()).unwrap_or_default(), t)
                }
                _ => (t, String::new()),
            }
        };
        let mut v = old.clone();
        match how {
            SetSort::Shuffle => {
                // xorshift; no extra crate needed
                let mut x = seed | 1;
                for i in (1..v.len()).rev() {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    v.swap(i, (x % (i as u64 + 1)) as usize);
                }
            }
            _ => {
                let mut keyed: Vec<((String, String), u64)> = v.iter().map(|id| (key(id), *id)).collect();
                keyed.sort();
                v = keyed.into_iter().map(|(_, id)| id).collect();
            }
        }
        self.sets[index].songs = v;
        Some(old)
    }

    /// Put a set back in an earlier order, keeping what was added or taken out since.
    pub fn undo_sort(&mut self, index: usize, old: Vec<u64>) {
        let Some(set) = self.sets.get_mut(index) else { return };
        let mut left = std::mem::take(&mut set.songs);
        set.songs = old.into_iter().filter(|id| left.iter().position(|x| x == id).map(|p| left.remove(p)).is_some()).collect();
        set.songs.append(&mut left);
    }

    /// Add a "still to get" song to a set (MobileSheets "Add Placeholder"):
    /// a title-only song the person can fill in later.
    pub fn add_placeholder(&mut self, index: usize, title: &str) -> Option<u64> {
        let title = title.trim();
        if title.is_empty() || index >= self.sets.len() {
            return None;
        }
        let id = self.add_song(crate::tf!("{title}\n{PLACEHOLDER_ARTIST}\n\n{{c: Ainda sem letra nem acordes. Toque sem largar e escolha Editar.}}\n"));
        self.sets[index].songs.push(id);
        Some(id)
    }

    /// Total time of a set from the songs' durations, and how many have none.
    pub fn set_duration(&self, index: usize) -> (u32, usize) {
        let Some(set) = self.sets.get(index) else { return (0, 0) };
        let mut total = 0;
        let mut missing = 0;
        for id in &set.songs {
            match self.song(*id).and_then(|s| song::parse(&s.text).meta.duration) {
                Some(d) => total += d,
                None => missing += 1,
            }
        }
        (total, missing)
    }

    /// Artists, keys, tags and stars with how many songs each
    /// (MobileSheets library tabs, SongbookPro tags).
    pub fn groups(&self) -> Groups {
        // in alphabetical order, with "Á" beside "A"
        let mut artists: std::collections::BTreeMap<(String, String), (String, usize)> = Default::default();
        let mut keys: std::collections::BTreeMap<String, usize> = Default::default();
        let mut tags = artists.clone();
        let mut g = Groups::default();
        for s in &self.songs {
            let m = song::parse(&s.text).meta;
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

    /// Attach a copy called `name`: `src` stays where the person has it.
    pub fn attach_copy(&mut self, id: u64, src: &Path, name: &str, dir: &Path) -> Result<crate::sheet::FileKind, String> {
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let short: String = safe_file_name(name).chars().take(60).collect();
        let tmp = std::env::temp_dir().join(format!("palco-in-{short}.{ext}"));
        std::fs::copy(src, &tmp).map_err(|e| e.to_string())?;
        let done = self.attach(id, &tmp, dir);
        let _ = std::fs::remove_file(&tmp); // still there only if it could not be used
        if let (Ok(_), Some(f)) = (&done, self.song_mut(id).and_then(|s| s.files.last_mut())) {
            f.name = format!("{}.{ext}", name.replace(['/', '\\'], "_"));
        }
        done
    }

    /// Copy a file into the app's folder and attach it to a song
    /// (MobileSheets/SongbookPro "Files", "Import backing tracks").
    pub fn attach(&mut self, id: u64, src: &Path, dir: &Path) -> Result<crate::sheet::FileKind, String> {
        let kind = crate::sheet::kind_of(src);
        if kind == crate::sheet::FileKind::Other {
            return Err(tr("tipo de ficheiro não suportado (PDF, imagem ou áudio)").into());
        }
        let raw = src.file_name().and_then(|n| n.to_str()).unwrap_or("ficheiro");
        // our temporary copy of a file picked on a computer
        let raw = raw.strip_prefix("palco-in-").unwrap_or(raw).to_string();
        // files picked on Android arrive as "<millis>-<name>"
        let name = match raw.split_once('-') {
            Some((n, rest)) if n.len() >= 12 && n.chars().all(|c| c.is_ascii_digit()) => rest.to_string(),
            _ => raw.clone(),
        };
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // keep the extension: it tells what the file is
        let p = Path::new(&name);
        let stem = safe_file_name(p.file_stem().and_then(|s| s.to_str()).unwrap_or("ficheiro"));
        let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).unwrap_or_default();
        // never used before on any device: the cloud keeps all files in one folder, and a
        // corrected file must not be taken for the old one
        let unique = crate::sync::new_uid();
        let dest = dir.join(crate::sync::file_name(&format!("{}-{stem}.{ext}", &unique[..16])));
        if std::fs::rename(src, &dest).is_err() {
            std::fs::copy(src, &dest).map_err(|e| e.to_string())?;
        }
        let song = self.song_mut(id).ok_or(tr("música não encontrada"))?;
        song.files.push(song::Attachment { name, path: dest.to_string_lossy().into_owned(), kind });
        if matches!(kind, crate::sheet::FileKind::Pdf | crate::sheet::FileKind::Image) {
            // first sheet on a song without a chart of its own: show it
            let p = song::parse(&song.text);
            if p.blocks.iter().all(|b| !matches!(b, song::Block::Line(_) | song::Block::Tab(_))) {
                song.sheet = true;
            }
        }
        Ok(kind)
    }

    /// Rewrite a song's chords and key in its text, `t` semitones away: from then on that is
    /// the song's own key. The keys sets gave it are relative to the old text, so they move
    /// the other way, and a set that went by the song's own key keeps that one: each set
    /// still plays the song in the same key.
    pub fn write_transpose(&mut self, id: u64, t: i32, pref: song::Enharmonic) {
        let Some(s) = self.songs.iter_mut().find(|s| s.id == id).filter(|_| t != 0) else { return };
        s.text = song::transpose_text(&s.text, t, pref);
        let own = std::mem::take(&mut s.transpose);
        for set in &mut self.sets {
            if own != t && set.songs.contains(&id) {
                set.keys.entry(id).or_insert(own);
            }
            if let Some(k) = set.keys.get_mut(&id) {
                // same pitch, from the new text: -6..=5 semitones
                *k = (*k - t + 6).rem_euclid(12) - 6;
            }
        }
    }

    /// `name`, or "name (2)"… if another set (other than `except`) has it.
    pub(crate) fn free_set_name(&self, base: &str, except: Option<usize>) -> String {
        let taken = |n: &str| self.sets.iter().enumerate().any(|(i, s)| Some(i) != except && s.name == n);
        let mut name = base.to_string();
        let mut n = 1;
        while taken(&name) {
            n += 1;
            name = format!("{base} ({n})");
        }
        name
    }

    /// A new set (or folder) with a name no other set has ("Name (2)"…); returns its index.
    pub fn push_set(&mut self, name: &str, folder: bool, songs: Vec<u64>) -> usize {
        let name = if name.trim().is_empty() { tr("Alinhamento importado") } else { name.trim() };
        let name = self.free_set_name(name, None);
        self.sets.push(SongSet { songs, folder, ..SongSet::new(name) });
        self.sets.len() - 1
    }

    /// Songs, sets and folders read from another app's file: songs added in order, each
    /// as a new song; sets get a free name. Returns the new song ids and the number of sets.
    pub fn add_imported(&mut self, imp: crate::importer::Imported) -> (Vec<u64>, usize) {
        let ids: Vec<u64> = imp.songs.into_iter().map(|t| self.add_song(t)).collect();
        for (i, k) in imp.shifts {
            if let Some(s) = ids.get(i).and_then(|id| self.songs.iter_mut().find(|s| s.id == *id)) {
                s.transpose = k;
            }
        }
        for (i, n) in imp.notes {
            if let Some(s) = ids.get(i).and_then(|id| self.songs.iter_mut().find(|s| s.id == *id)) {
                s.notes = n;
            }
        }
        let mut sets = 0;
        let mut add_set = |lib: &mut Library, name: String, folder: bool, songs: Vec<u64>| -> Option<usize> {
            if songs.is_empty() && name.trim().is_empty() {
                return None;
            }
            sets += 1;
            Some(lib.push_set(&name, folder, songs))
        };
        let mut made: Vec<Option<usize>> = Vec::new();
        for (name, folder, members) in imp.sets {
            let songs = members.into_iter().filter_map(|i| ids.get(i).copied()).collect();
            made.push(add_set(self, name, folder, songs));
        }
        // a song played in another key in a set
        for (si, i, k) in imp.set_keys {
            if let (Some(Some(li)), Some(id)) = (made.get(si), ids.get(i)) {
                self.sets[*li].keys.insert(*id, k);
            }
        }
        for (name, titles) in imp.sets_by_title {
            let norm = |t: &str| t.trim().to_lowercase();
            let songs = titles
                .iter()
                .filter_map(|t| {
                    let want = norm(t);
                    // by the name of its file (OpenSong's way), then the songs just brought in, then any with that title
                    if let Some(id) = imp.files.iter().find(|(_, f)| norm(f) == want).and_then(|(i, _)| ids.get(*i)) {
                        return Some(*id);
                    }
                    let found = |id: &u64| self.song(*id).map(|s| norm(&song::parse(&s.text).meta.title) == want).unwrap_or(false);
                    ids.iter().copied().find(|id| found(id)).or_else(|| self.songs.iter().map(|s| s.id).find(|id| found(id)))
                })
                .collect();
            add_set(self, name, false, songs);
        }
        (ids, sets)
    }

    /// New song named after a file, with the file attached (PDF/image shown as the song).
    pub fn song_from_file(&mut self, src: &Path, dir: &Path) -> Result<u64, String> {
        let stem = src.file_stem().and_then(|n| n.to_str()).unwrap_or(tr("Partitura"));
        let stem = stem.strip_prefix("palco-in-").unwrap_or(stem);
        let stem = match stem.split_once('-') {
            Some((n, rest)) if n.len() >= 12 && n.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => stem,
        };
        let title: String = stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
        let id = self.add_song(format!("{}\n", if title.is_empty() { tr("Partitura") } else { &title }));
        match self.attach(id, src, dir) {
            Ok(_) => {
                if let Some(s) = self.song_mut(id) {
                    s.sheet = s.files.iter().any(|f| matches!(f.kind, crate::sheet::FileKind::Pdf | crate::sheet::FileKind::Image));
                }
                Ok(id)
            }
            Err(e) => {
                self.songs.retain(|s| s.id != id);
                Err(e)
            }
        }
    }

    /// Copy of a song with " (cópia)" after its title (SongbookPro "Duplicate Song").
    pub fn duplicate_song(&mut self, id: u64) -> Option<u64> {
        let src = self.song(id)?.clone();
        let title = song::parse(&src.text).meta.title;
        let text = song::retitle(&src.text, &title, &crate::tf!("{title} (cópia)"));
        let nid = self.add_song(text);
        if let Some(n) = self.song_mut(nid) {
            n.notes = src.notes;
            n.transpose = src.transpose;
            n.drawings = src.drawings;
            n.rating = src.rating;
            n.files = src.files;
            n.sheet = src.sheet;
            n.bookmarks = src.bookmarks;
            n.urls = src.urls;
            n.links = src.links;
            n.zoom = src.zoom;
        }
        Some(nid)
    }

    /// Copy of a set or folder (MobileSheets group "Copy").
    pub fn duplicate_set(&mut self, index: usize) -> Option<usize> {
        let mut s = self.sets.get(index)?.clone();
        s.name = self.free_set_name(&crate::tf!("{} (cópia)", s.name), None);
        s.pinned = false;
        s.uid = crate::sync::new_uid();
        s.synced = None;
        // added at the end so the other sets keep their places
        self.sets.push(s);
        Some(self.sets.len() - 1)
    }

    /// Semitones a set shows a song moved by.
    pub fn set_shift(&self, set: &SongSet, song: &Song) -> i32 {
        if self.settings.perform_transposition { set.keys.get(&song.id).copied().unwrap_or(song.transpose) } else { 0 }
    }

    /// Plain-text overview of a set (SongbookPro "Set Overview" / "Share Set").
    pub fn set_overview(&self, index: usize) -> String {
        let Some(set) = self.sets.get(index) else { return String::new() };
        let mut t = set.name.clone();
        if !set.date.trim().is_empty() {
            t += &format!(" — {}", set.date.trim());
        }
        t += "\n\n";
        for (i, id) in set.songs.iter().enumerate() {
            let Some(s) = self.song(*id) else { continue };
            let m = song::parse(&s.text).meta;
            let shift = self.set_shift(set, s);
            let key = m.key.as_deref().map(|k| song::transpose_key(k, shift, self.settings.enharmonic)).unwrap_or_default();
            let mut line = format!("{}. {}", i + 1, m.title);
            if !m.artist.is_empty() && m.artist != PLACEHOLDER_ARTIST {
                line += &format!(" — {}", m.artist);
            }
            if !key.is_empty() {
                line += &format!(" ({key})");
            }
            if let Some(d) = m.duration {
                line += &format!(" {}", song::format_duration(d));
            }
            t += &line;
            t += "\n";
        }
        let (secs, _) = self.set_duration(index);
        if secs > 0 {
            t += &crate::tf!("\nTotal: {}\n", song::format_duration(secs));
        }
        if !set.notes.trim().is_empty() {
            t += &crate::tf!("\nNotas: {}\n", set.notes.trim());
        }
        t
    }

    /// Indices of sets (or folders) in display order: pinned first, then
    /// dated ones soonest first, then the rest as created.
    pub fn set_order(&self, folders: bool) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.sets.len()).filter(|i| self.sets[*i].folder == folders).collect();
        v.sort_by_key(|i| {
            let s = &self.sets[*i];
            // what is not a date comes after those that are
            let day = crate::concert::day(&s.date).unwrap_or(chrono::NaiveDate::MAX);
            (!s.pinned, s.date.trim().is_empty(), day, s.date.trim().to_string(), *i)
        });
        v
    }

    /// Put a song from the recycle bin back in the library.
    pub fn restore_song(&mut self, index: usize) -> Option<u64> {
        if index >= self.trash.len() {
            return None;
        }
        let mut item = self.trash.remove(index);
        // a new song to the other devices, which were told that the old one is gone
        item.song.uid = crate::sync::new_uid();
        item.song.synced = None;
        if self.song(item.song.id).is_some() {
            item.song.id = self.new_id();
        }
        let id = item.song.id;
        self.songs.push(item.song);
        Some(id)
    }

    /// Log that a song was played (at most once per 15 minutes per song).
    pub fn log_play(&mut self, id: u64, set: Option<String>) {
        let now = unix_now();
        if self.history.iter().rev().take(50).any(|h| h.song == id && now.saturating_sub(h.at) < 15 * 60) {
            return;
        }
        let Some(song) = self.song(id) else { return };
        let title = song_title(song);
        self.history.push(HistoryEntry { song: id, title, at: now, set });
        if self.history.len() > 5000 {
            let extra = self.history.len() - 5000;
            self.history.drain(0..extra);
        }
    }

    /// Save the current settings under `name` (replacing a profile of that name).
    pub fn save_profile(&mut self, name: &str) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let mut st = self.settings.clone();
        st.clear_login();
        st.clear_lan();
        match self.profiles.iter_mut().find(|p| p.0 == name) {
            Some(p) => p.1 = st,
            None => self.profiles.push((name, st)),
        }
    }

    /// Use a profile's settings; the cloud login, band name and MIDI pedals stay.
    pub fn use_profile(&mut self, i: usize) {
        let Some((_, p)) = self.profiles.get(i).cloned() else { return };
        let keep = self.settings.clone();
        self.settings = Settings {
            band_name: keep.band_name.clone(),
            midi_next: keep.midi_next,
            midi_prev: keep.midi_prev,
            language: keep.language,
            language_chosen: keep.language_chosen,
            ..p
        };
        self.settings.copy_login(&keep);
        self.settings.copy_lan(&keep);
    }

    /// Songs played since `since` (unix s), most played first: (id, title, CCLI number,
    /// days played, last time). A song counts once per day (CCLI reports count uses).
    pub fn usage_report(&self, since: u64) -> Vec<(u64, String, String, usize, u64)> {
        let mut map: std::collections::BTreeMap<u64, (std::collections::BTreeSet<String>, u64, String)> = Default::default();
        for h in self.history.iter().filter(|h| h.at >= since) {
            let e = map.entry(h.song).or_insert_with(|| (Default::default(), 0, h.title.clone()));
            e.0.insert(format_date(h.at));
            e.1 = e.1.max(h.at);
        }
        let mut out: Vec<(u64, String, String, usize, u64)> = map
            .into_iter()
            .map(|(id, (days, last, title))| {
                let (t, ccli) = match self.song(id) {
                    Some(s) => {
                        let m = song::parse(&s.text).meta;
                        let c = m.extra.iter().find(|(k, _)| k.eq_ignore_ascii_case("ccli")).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
                        (m.title, c)
                    }
                    None => (title, String::new()),
                };
                (id, t, ccli, days.len(), last)
            })
            .collect();
        out.sort_by(|a, b| b.3.cmp(&a.3).then(b.4.cmp(&a.4)));
        out
    }

    /// Sort key: title without accents or a leading "The " (stripTitleThe).
    pub fn sort_title(&self, title: &str) -> String {
        let t = fold(title.trim());
        match t.strip_prefix("the ") {
            Some(rest) if self.settings.strip_the => rest.to_string(),
            _ => t,
        }
    }
}

pub fn library_path(dir: &Path) -> PathBuf {
    dir.join("library.json")
}

pub fn safe_file_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let n = n.trim().to_string();
    if n.is_empty() {
        "musica".into()
    } else {
        n
    }
}

pub fn song_title(song: &Song) -> String {
    song::parse(&song.text).meta.title
}

pub const NEW_SONG_TEMPLATE: &str = "Título da Música
Nome do Artista
Key: C
Tempo: 100
Time: 4/4

Verso 1:
[C]Escreva aqui a letra com os [F]acordes
entre [G]parênteses retos, onde [C]quiser

Refrão:
[Am]Use uma linha em branco para [G]separar secções
(Repetir 2x)
";

#[cfg(test)]
mod tests {
    #[test]
    fn folders_order_and_band_sets() {
        let mut lib = Library::default();
        let a = lib.add_song("A\n".into());
        let b = lib.add_song("B\n".into());
        let c = lib.add_song("C\n".into());
        let mut f = SongSet::new_folder("Banda X");
        f.songs = vec![a, b, c];
        lib.sets.push(f);
        move_item(&mut lib.sets[0].songs, 2, 0);
        assert_eq!(lib.sets[0].songs, vec![c, a, b]);
        move_item(&mut lib.sets[0].songs, 0, 2);
        assert_eq!(lib.sets[0].songs, vec![a, b, c]);
        let mut s = SongSet::new("Concerto");
        s.parent = Some("Banda X".into());
        lib.sets.push(s);
        lib.sets[0].songs.retain(|x| *x != b);
        assert_eq!(lib.pick_pool(1), vec![a, c]);
        lib.rename_set(0, "Banda Y".into());
        assert_eq!(lib.sets[1].parent.as_deref(), Some("Banda Y"));
        lib.delete_song(a);
        assert_eq!(lib.sets[0].songs, vec![c]);
        lib.remove_set(0);
        assert_eq!(lib.sets[0].parent, None);
    }

    use super::*;

    #[test]
    fn each_set_keeps_its_own_key() {
        let mut lib = Library::default();
        let id = lib.add_song("Canção\nKey: C\n\n[C]Lá [G]lá\n".into());
        let a = lib.push_set("Missa", false, vec![id]);
        let b = lib.push_set("Concerto", false, vec![id]);
        lib.sets[a].keys.insert(id, 2); // D in one set
        lib.sets[b].keys.insert(id, -3); // A in the other
        lib.song_mut(id).unwrap().transpose = 5; // F elsewhere
        lib.write_transpose(id, 5, song::Enharmonic::Auto);
        let s = lib.song(id).unwrap();
        assert_eq!(s.transpose, 0);
        assert!(s.text.contains("Key: F") && s.text.contains("[F]"), "{}", s.text);
        // still D and A: 2 - 5 = -3 (F down to D), -3 - 5 = -8 → +4 (F up to A)
        assert_eq!(lib.sets[a].keys.get(&id), Some(&-3));
        assert_eq!(lib.sets[b].keys.get(&id), Some(&4));
    }

    #[test]
    fn saving_the_editor_keeps_what_a_sync_brought_meanwhile() {
        let mut lib = Library::default();
        let id = lib.add_song("Um\n".into());
        let uid = lib.songs[0].uid.clone();
        lib.songs[0].text = "Um\ndo outro aparelho\n".into();
        assert_eq!(lib.save_edit(id, &uid, "Um\n", "Um\ndaqui\n".into()), id);
        assert_eq!(lib.songs[0].text, "Um\ndaqui\n");
        assert_eq!(lib.trash[0].song.text, "Um\ndo outro aparelho\n");
        // the usual case leaves nothing in the bin
        lib.save_edit(id, &uid, "Um\ndaqui\n", "Um\nfim\n".into());
        assert_eq!(lib.trash.len(), 1);
        // the library was replaced: the same id is another song now
        lib.songs[0] = Song { uid: "outra".into(), text: "Outra\n".into(), ..lib.songs[0].clone() };
        lib.save_edit(id, &uid, "Um\nfim\n", "Um\nnova\n".into());
        assert_eq!(lib.songs.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Outra\n", "Um\nnova\n"]);
    }

    #[test]
    fn undoing_a_replace_leaves_songs_changed_since() {
        let mut lib = Library::default();
        lib.add_song("graça\n".into());
        lib.add_song("graça e paz\n".into());
        let done: Vec<_> = lib.songs.iter().map(|s| (s.uid.clone(), s.text.replace("graça", "grace"), s.text.clone())).collect();
        lib.songs[1].text = "do outro aparelho\n".into();
        lib.undo_replace(done);
        assert_eq!(lib.songs[0].text, "grace\n");
        assert_eq!(lib.songs[1].text, "do outro aparelho\n");
    }

    #[test]
    fn a_corrected_file_with_the_same_name_is_another_file() {
        let d = std::env::temp_dir().join(format!("palco-test-attach-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        let mut lib = Library::default();
        let id = lib.add_song("Um\n".into());
        for text in ["velha", "nova"] {
            let src = d.join("pauta.pdf");
            std::fs::write(&src, text).unwrap();
            lib.attach(id, &src, &d.join("anexos")).unwrap();
        }
        let f = &lib.songs[0].files;
        assert_ne!(crate::sync::file_name(&f[0].path), crate::sync::file_name(&f[1].path));
        assert!(f.iter().all(|f| f.name == "pauta.pdf" && f.path.ends_with("-pauta.pdf")));
    }

    #[test]
    fn the_login_in_the_address_is_a_secret_too() {
        let mut lib = Library::default();
        lib.settings.cloud_url = "https://eu:SEGREDO@nuvem.pt/a/".into();
        assert!(lib.has_secrets() && !lib.without_secrets().has_secrets());
        assert_eq!(lib.without_secrets().settings.cloud_url, "https://nuvem.pt/a/");
    }

    #[test]
    fn dates() {
        use chrono::TimeZone;
        let t = chrono::Local.with_ymd_and_hms(2025, 12, 19, 13, 13, 20).unwrap().timestamp() as u64;
        assert_eq!(civil(t), (2025, 12, 19, 13, 13));
        assert_eq!(format_date_time(t), "19/12/2025 13:13");
    }

    #[test]
    fn trash_and_restore() {
        let mut lib = Library::seeded();
        let id = lib.songs[1].id;
        let n = lib.songs.len();
        lib.delete_song(id);
        assert_eq!(lib.songs.len(), n - 1);
        assert!(lib.sets.iter().all(|s| !s.songs.contains(&id)));
        assert_eq!(lib.restore_song(0), Some(id));
        assert_eq!(lib.songs.len(), n);
        assert!(lib.trash.is_empty());
    }

    #[test]
    fn sort_shuffle_placeholder_duration_groups() {
        let mut lib = Library::default();
        let c = lib.add_song("Cedo\nBanda B\nKey: G\nDuration: 3:00\n".into());
        let a = lib.add_song("Amor\nBanda A\nKey: D\nDuration: 4:30\n".into());
        let b = lib.add_song("Brisa\nbanda a\nKey: G\n".into());
        let mut s = SongSet::new("Concerto");
        s.songs = vec![c, a, b];
        lib.sets.push(s);
        let old = lib.sort_set(0, SetSort::Title, 0).unwrap();
        assert_eq!(old, vec![c, a, b]);
        assert_eq!(lib.sets[0].songs, vec![a, b, c]);
        lib.sort_set(0, SetSort::Key, 0);
        assert_eq!(lib.sets[0].songs, vec![a, b, c]);
        lib.sort_set(0, SetSort::Shuffle, 12345);
        let mut sh = lib.sets[0].songs.clone();
        sh.sort();
        assert_eq!(sh, {
            let mut v = vec![a, b, c];
            v.sort();
            v
        });
        assert_eq!(lib.set_duration(0), (450, 1));
        let p = lib.add_placeholder(0, "  Música nova ").unwrap();
        assert_eq!(*lib.sets[0].songs.last().unwrap(), p);
        let m = song::parse(&lib.song(p).unwrap().text).meta;
        assert_eq!(m.title, "Música nova");
        assert_eq!(m.artist, PLACEHOLDER_ARTIST);
        assert!(lib.add_placeholder(0, "   ").is_none());
        let g = lib.groups();
        // "Banda A" and "banda a" are one artist; the placeholder is not one
        assert_eq!(g.artists, vec![("Banda A".to_string(), 2), ("Banda B".to_string(), 1)]);
        assert_eq!(g.keys, vec![("D".to_string(), 1), ("G".to_string(), 2)]);
    }

    #[test]
    fn profiles_keep_login() {
        let mut lib = Library::default();
        lib.settings.font_scale = 1.5;
        lib.save_profile("Voz");
        lib.settings.font_scale = 1.0;
        lib.settings.cloud_user = "eu".into();
        lib.save_profile("Guitarra");
        assert_eq!(lib.profiles.len(), 2);
        lib.use_profile(0);
        assert_eq!(lib.settings.font_scale, 1.5);
        assert_eq!(lib.settings.cloud_user, "eu", "login kept");
        assert!(lib.profiles.iter().all(|p| p.1.cloud_user.is_empty()), "login not copied into profiles");
        lib.save_profile("Voz");
        assert_eq!(lib.profiles.len(), 2, "same name replaces");
    }

    #[test]
    fn usage_counts_days_most_first() {
        let mut lib = Library::default();
        let a = lib.add_song("Um\nCCLI: 123\n".into());
        let b = lib.add_song("Dois\n".into());
        let day = 86_400;
        for (id, at) in [(a, 10 * day), (a, 10 * day + 60), (a, 12 * day), (b, 11 * day), (b, 2 * day)] {
            lib.history.push(HistoryEntry { song: id, title: String::new(), at, set: None });
        }
        let r = lib.usage_report(5 * day);
        assert_eq!(r[0].0, a);
        assert_eq!(r[0].2, "123");
        assert_eq!(r[0].3, 2, "same day counts once");
        assert_eq!(r[1].3, 1, "older play left out");
    }

    #[test]
    fn tags_stars_duplicates_and_set_details() {
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        let mut lib = Library::default();
        let a = lib.add_song("Alfa\nBanda\nKey: C\nKeywords: Louvor, lento\nDuration: 2:00\n".into());
        let b = lib.add_song("Beta\nBanda\nTags: louvor; Rápido\n".into());
        let c = lib.add_song("Gama\nBanda\n".into());
        lib.song_mut(a).unwrap().rating = 4;
        lib.song_mut(b).unwrap().rating = 2;
        let g = lib.groups();
        assert_eq!(g.tags, vec![("lento".to_string(), 1), ("Louvor".to_string(), 2), ("Rápido".to_string(), 1)]);
        assert_eq!(g.untagged, 1);
        assert_eq!(g.stars[1], 2);
        assert_eq!(g.stars[3], 1);
        assert_eq!(g.stars[5], 0);
        let d = lib.duplicate_song(a).unwrap();
        let dm = song::parse(&lib.song(d).unwrap().text).meta;
        assert_eq!(dm.title, "Alfa (cópia)");
        assert_eq!(lib.song(d).unwrap().rating, 4);
        let mut s = SongSet::new("Festa");
        s.songs = vec![a, c];
        s.date = "2027-01-09".into();
        s.notes = "Levar capo".into();
        s.keys.insert(a, 2);
        lib.sets.push(s);
        let mut p = SongSet::new("Ensaio");
        p.pinned = true;
        lib.sets.push(p);
        lib.sets.push(SongSet::new("Sem data"));
        assert_eq!(lib.set_order(false), vec![1, 0, 2]);
        let t = lib.set_overview(0);
        assert!(t.starts_with("Festa — 2027-01-09"), "{t}");
        assert!(t.contains("1. Alfa — Banda (D) 2:00"), "{t}");
        assert!(t.contains("2. Gama — Banda"), "{t}");
        assert!(t.contains("Notas: Levar capo"), "{t}");
        let i = lib.duplicate_set(0).unwrap();
        assert_eq!(lib.sets[i].name, "Festa (cópia)");
        assert_eq!(lib.sets[i].keys.get(&a), Some(&2));
        // set keys survive saving
        let json = serde_json::to_string(&lib).unwrap();
        let back: Library = serde_json::from_str(&json).unwrap();
        assert_eq!(back.sets[0].keys.get(&a), Some(&2));
    }

    #[test]
    fn attaching_a_copy_leaves_the_original_and_takes_any_title() {
        let d = std::env::temp_dir().join(format!("palco-test-copy-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        let take = d.join("take.wav");
        std::fs::write(&take, "som").unwrap();
        let mut lib = Library::default();
        let id = lib.add_song("Uma".into());
        lib.attach_copy(id, &take, &format!("AC/DC (ao vivo){}", " x".repeat(200)), &d.join("anexos")).unwrap();
        assert!(lib.songs[0].files[0].name.starts_with("AC_DC (ao vivo)"));
        assert!(take.exists());
        assert_eq!(std::fs::read(&lib.songs[0].files[0].path).unwrap(), b"som");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
