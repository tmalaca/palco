//! The app's state and what every screen shares: opening songs, transposition, saving,
//! keys and the frame loop. Each area of the screen has its own file in `app/`.

mod accidentals;
mod backup;
mod band;
mod bars;
mod chordmove;
mod connect;
mod desk;
mod draft;
mod editor;
mod extras;
mod files;
mod follower;
mod glow;
mod history;
mod importsets;
mod keypick;
mod keys;
mod launch;
mod leader;
mod lyrics_only;
mod media;
mod nets;
mod panels;
mod pcsync;
mod present;
mod saving;
mod setpick;
mod songs;
mod stage;
#[cfg(feature = "studio")]
mod studio;
mod tools;
mod turning;
mod viewer;
use bars::{PILL_H, PILL_W};
use turning::Autoscroll;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_library;

use crate::i18n::tr;
use crate::library::{self, ChordPosition, Library, SongSet, SortBy};
use crate::song::{self, Block, ChordOpts, Enharmonic, Meta, Parsed, Song};
use crate::anim;
use crate::theme::*;
use crate::widgets::*;
use crate::Launch;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Event, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Order,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder, ViewportCommand,
};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Panel {
    Share,
    Video,
    Playback,
    Pedals,
    Utilities,
    Style,
    Annotations,
    Attachments,
    Organizer,
    Messages,
    Editor,
    Import,
    /// a new song with only its words
    LyricsOnly,
    ConfirmDelete(u64),
    About,
    Tuner,
    Diagrams,
    Tones,
    Trash,
    History,
    Flow,
    Restore,
    WebImport,
    /// computer: choose a file to import or attach
    FilePick,
    /// band devices: leader and followers on the same WiFi
    Band,
    /// MIDI devices and messages
    Midi,
    /// copy of the library on a WebDAV server (Nextcloud...)
    Cloud,
    /// computer and tablet: same library over the WiFi, and control
    Sync,
    /// find and replace in every song
    Replace,
    /// songs played, most first (CCLI report)
    Usage,
    /// named copies of the settings
    Profiles,
    /// after a file with several songs: make a set of them, in the file's order?
    PdfSet,
    /// after a file with several sets: which to keep?
    ImportSets,
}

pub(crate) struct Metronome {
    running: bool,
    bpm: f32,
    start: f64,
    taps: Vec<f64>,
    beats_per_bar: u32,
    epoch: u64,
}

/// Library limited to one group (MobileSheets-style Artists / Keys tabs).
#[derive(Clone, PartialEq)]
pub(crate) enum LibFilter {
    Artist(String),
    Key(String),
    Tag(String),
    NoTags,
    /// at least this many stars
    Stars(u8),
    /// last songs played, most recent first (MobileSheets "Recent")
    Recent,
}

impl LibFilter {
    fn label(&self) -> String {
        match self {
            LibFilter::Artist(a) => crate::tf!("Só de {a}"),
            LibFilter::Key(k) => crate::tf!("Só em tom de {k}"),
            LibFilter::Tag(t) => crate::tf!("Etiqueta: {t}"),
            LibFilter::NoTags => tr("Sem etiquetas").to_string(),
            LibFilter::Stars(n) => crate::tf!("{n} estrelas ou mais"),
            LibFilter::Recent => tr("Tocadas há pouco").to_string(),
        }
    }

    fn title(&self) -> String {
        match self {
            LibFilter::Artist(a) => a.clone(),
            LibFilter::Key(k) => crate::tf!("Tom de {k}"),
            LibFilter::Tag(t) => t.clone(),
            LibFilter::NoTags => tr("Sem etiquetas").to_string(),
            LibFilter::Stars(n) => crate::tf!("{n}+ estrelas"),
            LibFilter::Recent => tr("Recentes").to_string(),
        }
    }
}

/// How long (s) a silent audio output stays open after its last sound.
pub(crate) const SOUND_TAIL: f64 = 3.0;

/// The backup made every week, or by hand, in the export folder.
pub(crate) const BACKUP_FILE: &str = "palco-copia-de-seguranca.json";

pub struct PalcoApp {
    desk: desk::Desk,
    lib: Library,
    data_file: Option<PathBuf>,
    login_file: Option<PathBuf>,
    export_dir: Option<PathBuf>,
    dirty: bool,
    /// when the library was last saved, or saving last failed
    saved_at: f64,
    save_failed: bool,
    backup_warned: bool,
    /// something about the library the person must read and dismiss
    notice: Option<String>,
    current: Option<u64>,
    active_set: Option<usize>,
    set_pos: usize,
    panel: Option<Panel>,
    songs_open: bool,
    songs_tab: usize,
    search: String,
    set_view: Option<usize>,
    new_set_name: String,
    editor_text: String,
    /// the editor shows the chords as boxes to drag instead of the text
    editor_drag: bool,
    /// the editor's text with the chords above the words
    editor_above: editor::Above,
    /// undo and redo in the song editor
    editor_hist: history::History<String>,
    /// where the box of keys opened from the song's header is
    key_pick: Option<egui::Pos2>,
    /// song in the editor: id, uid and its text when editing began (none: a new song)
    editor_song: Option<(u64, String, String)>,
    import_text: String,
    words_new: lyrics_only::LyricsDraft,
    import_convert: bool,
    message_text: String,
    recent_messages: Vec<String>,
    flash: Option<(String, f64)>,
    toast: Option<(String, f64)>,
    metro: Metronome,
    auto: Autoscroll,
    scroll_offset: f32,
    set_scroll: Option<f32>,
    /// where eased scrolling is heading
    scroll_to: Option<f32>,
    /// song, page and frame last drawn, to notice a page turn
    page_shown: Option<(u64, usize, u64)>,
    /// page turn under way: start, direction, page leaving (same song), part already done by the finger
    page_slide: Option<(f64, f32, Option<usize>, f32)>,
    page_dir: f32,
    /// how far the finger is pulling the page sideways
    drag_x: f32,
    /// song details already read, by id, with a hash of the text they came from
    metas: std::cell::RefCell<std::collections::HashMap<u64, (u64, Meta)>>,
    content_h: f32,
    view_h: f32,
    sections_y: Vec<(String, f32, f32)>,
    selected_section: Option<usize>,
    style_tab: usize,
    full_screen: bool,
    screenshot: Option<PathBuf>,
    frame_no: u64,
    shot_requested: bool,
    /// Metronome sound (opened the first time the metronome starts).
    sound: Option<crate::audio::MetronomeOut>,
    sound_failed: bool,
    /// when the tone generator was last sounding
    tone_last: f64,
    sound_on: bool,
    metro_gain: f32,
    metro_pan: f32,
    tuner: Option<crate::audio::TunerIn>,
    tuner_error: Option<String>,
    tuner_smooth: crate::audio::TunerSmoother,
    tuner_last_poll: f64,
    tuner_flats: bool,
    shot_mode: bool,
    /// first start: the language window is open
    ask_language: bool,
    chord_lookup: String,
    tone: Option<crate::audio::ToneOut>,
    tone_on: bool,
    tone_midi: i32,
    tone_gain: f32,
    tone_error: Option<String>,
    history_tab: usize,
    draft_kept: draft::Kept,
    flow_song: Option<u64>,
    flow_text: String,
    drawing: bool,
    pen_color: usize,
    pen_width: usize,
    pen_stroke: Option<song::PenStroke>,
    web_query: String,
    web_url: String,
    web_job: Option<crate::webimport::Job>,
    web_status: String,
    /// the page being imported (address, title, artist); kept when the import
    /// fails, to offer the way by hand
    web_page: Option<(String, String, String)>,
    web_failed: bool,
    web_paste: String,
    web_hits: Vec<crate::webimport::SearchHit>,
    web_preview: String,
    /// the song being fetched was tapped in the results: save it at once
    web_one_tap: bool,
    /// Where the current touch started (for left/right swipes between songs).
    swipe_origin: Option<egui::Pos2>,
    swipe_last: Option<egui::Pos2>,
    /// Accent bar: the text field that was being typed in, text waiting to
    /// be typed into it, capitals on/off, and when it was last in use.
    text_focus: Option<Id>,
    pending_text: Option<String>,
    accent_caps: bool,
    accent_seen: f64,
    /// The Android keyboard is up for a text field.
    ime_on: bool,
    /// Set/folder screen: picking songs to add, and its search text.
    set_pick: bool,
    /// While picking songs for a set: only those of this folder.
    pick_folder: Option<String>,
    set_search: String,
    /// Order of a set before "Ordenar"/"Baralhar", so it can be undone.
    set_undo: Option<(usize, Vec<u64>)>,
    /// Name typed for a placeholder ("song still to get") in a set.
    placeholder_name: String,
    /// Library limited to one artist or one key (from the "Grupos" tab).
    lib_filter: Option<LibFilter>,
    /// Set left for a request: (set, position) to go back to.
    paused_set: Option<(usize, usize)>,
    /// sets just brought in from a file (uid), and whether each is kept
    import_sets: Vec<(String, bool)>,
    pub(crate) sheet: media::SheetState,
    picks: std::collections::HashMap<i64, files::PickFor>,
    /// a backup file picked to restore, waiting for the person's "Restore"
    pending_restore: Option<backup::PendingRestore>,
    /// the view-mode menu under its top-bar button: open, and where the button is
    view_menu: Option<Rect>,
    /// the text-size (magnifier) menu, under its button
    zoom_menu: Option<Rect>,
    /// the typeface in use (classic or not), to change it when the setting does
    fonts_classic: Option<bool>,
    /// Estúdio IA (computer)
    #[cfg(feature = "studio")]
    studio: studio::StudioState,
    next_token: i64,
    desktop_pick: Option<files::PickFor>,
    /// A computer's "open file" window that is open now, and where its answer arrives.
    picking: Option<(files::PickFor, std::sync::mpsc::Receiver<Vec<PathBuf>>)>,
    /// computer: the "save as" window that is open (None in the answer: closed without saving)
    saving: Option<std::sync::mpsc::Receiver<Option<Result<PathBuf, String>>>>,
    /// Files to open: double-clicked, or given to a second Palco (see single.rs).
    to_open: Vec<PathBuf>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    handed: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    /// The screen is being kept on.
    awake: bool,
    /// F11 made the window fill the screen.
    window_full: bool,
    /// songs just read from files with several songs, and the name offered for their set
    pdf_set: Option<(Vec<u64>, String)>,
    pick_path: String,
    player: Option<crate::player::Player>,
    player_failed: bool,
    track_gain: f32,
    pad_gain: f32,
    /// drum groove chosen by hand (None = from the time signature)
    drum_style: Option<usize>,
    drum_gain: f32,
    /// microphone recording in progress, and the song it belongs to
    recorder: Option<crate::audio::Recorder>,
    rec_song: Option<u64>,
    link_input: String,
    battery: Option<u8>,
    battery_at: Option<std::time::Instant>,
    /// where attached files are kept
    files_dir: Option<PathBuf>,
    pub(crate) conn: connect::ConnState,
    pub(crate) sync: pcsync::SyncState,
    pub(crate) present: present::PresentState,
    pub(crate) tools: tools::ToolsState,
    /// Tag being typed in the star (organizer) panel.
    pub(crate) tag_input: String,
    /// Page view: page shown, how many pages, and the text size found by
    /// "fit to one page" (keyed by what it depends on).
    page: usize,
    page_count: usize,
    /// content y where each page starts (to jump to a section's page)
    page_starts: Vec<f32>,
    fit_cache: Option<(u64, f32)>,
    /// stage mode: (layout key, text size that fills the screen)
    stage_cache: Option<(u64, f32)>,
}

pub(crate) const CHORD_COLORS: [(&str, Color32); 6] = [
    ("Padrão", APP_COLOR),
    ("Preto", Color32::from_rgb(0x10, 0x10, 0x10)),
    ("Azul", Color32::from_rgb(0x00, 0x55, 0xD6)),
    ("Vermelho", Color32::from_rgb(0xD0, 0x10, 0x10)),
    ("Laranja", Color32::from_rgb(0xE0, 0x7A, 0x00)),
    ("Roxo", Color32::from_rgb(0x88, 0x2D, 0xC0)),
];

impl PalcoApp {
    fn s(&self) -> &library::Settings {
        &self.lib.settings
    }

    fn current_song(&self) -> Option<Song> {
        self.current.and_then(|id| self.lib.song(id).cloned())
    }

    /// Open a song picked at random (MobileSheets random selection).
    fn random_song(&mut self, now: f64) {
        let n = self.lib.songs.len();
        if n == 0 {
            return;
        }
        let mut x = ((now * 1000.0) as u64) ^ 0x2545_F491_4F6C_DD1D;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let mut i = (x % n as u64) as usize;
        if n > 1 && Some(self.lib.songs[i].id) == self.current {
            i = (i + 1) % n;
        }
        let id = self.lib.songs[i].id;
        self.pause_set();
        self.open_song(id, now);
        self.songs_open = false;
        self.toast(tr("Música ao calhas"), now);
    }

    /// Leave the set for a moment (a request) but remember where it was
    /// (MobileSheets "Pause Setlist for Song").
    fn pause_set(&mut self) {
        if let Some(si) = self.active_set.take() {
            self.paused_set = Some((si, self.set_pos));
        }
    }

    /// Go back to the set left by `pause_set`.
    fn resume_set(&mut self, now: f64) {
        if let Some((si, pos)) = self.paused_set.take() {
            if let Some(id) = self.lib.sets.get(si).and_then(|s| s.songs.get(pos)).copied() {
                self.active_set = Some(si);
                self.set_pos = pos;
                self.open_song(id, now);
            }
        }
    }

    /// After a set was reordered, keep the song being played selected.
    fn follow_set_pos(&mut self, si: usize, old: &[u64]) {
        if self.active_set != Some(si) {
            return;
        }
        if let Some(id) = old.get(self.set_pos) {
            if let Some(p) = self.lib.sets[si].songs.iter().position(|x| x == id) {
                self.set_pos = p;
            }
        }
    }

    fn toast(&mut self, msg: impl Into<String>, now: f64) {
        self.toast = Some((msg.into(), now + 2.5));
    }

    fn open_song(&mut self, id: u64, now: f64) {
        if self.desk.mode == desk::Mode::Home { self.desk.mode=desk::Mode::Read; }
        // coming back from the next song lands on this one's last page
        let back = self.page == usize::MAX;
        self.page = if back { usize::MAX - 1 } else { 0 };
        self.current = Some(id);
        self.set_scroll = Some(0.0);
        self.scroll_to = None;
        self.scroll_offset = 0.0;
        self.selected_section = None;
        self.auto.running = false;
        self.lib.last_song = Some(id);
        self.dirty = true;
        self.pen_stroke = None;
        if now > 0.0 {
            let set = self.active_set.and_then(|i| self.lib.sets.get(i)).map(|s| s.name.clone());
            self.lib.log_play(id, set);
        }
        if let Some(song) = self.lib.song(id) {
            let p = song::parse(&song.text);
            if !self.metro.running {
                self.metro.bpm = p.meta.tempo.unwrap_or(self.lib.settings.metronome_bpm);
            }
            self.metro.beats_per_bar = p.meta.time.map(|t| t.0).unwrap_or(4).clamp(1, 16);
            self.auto.duration = p.meta.duration.unwrap_or(self.lib.settings.default_duration);
            if p.meta.duration.is_none() && self.lib.settings.autoscroll_track {
                if let Some(path) = song.files.iter().find(|f| f.kind == crate::sheet::FileKind::Audio).map(|f| f.path.clone()) {
                    if let Ok((_, total)) = crate::player::open_source(std::path::Path::new(&path), 48_000) {
                        if total > 5.0 {
                            self.auto.duration = total.round() as u32;
                        }
                    }
                }
            }
        }
        let auto = self.lib.settings.autoscroll_auto_start;
        if auto > 0.0 && now > 0.0 {
            self.start_autoscroll(now, auto);
        }
        self.on_song_opened(id, now);
    }

    /// A song's details, read again only when its text changed.
    fn meta_of(&self, s: &Song) -> Meta {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        s.text.hash(&mut h);
        let h = h.finish();
        let mut metas = self.metas.borrow_mut();
        match metas.get(&s.id) {
            Some((k, m)) if *k == h => m.clone(),
            _ => {
                let m = song::parse(&s.text).meta;
                metas.insert(s.id, (h, m.clone()));
                m
            }
        }
    }

    /// Library in menu order.
    fn sorted_ids(&self) -> Vec<(u64, Meta, bool)> {
        let mut v: Vec<(u64, Meta, bool)> = self.lib.songs.iter().map(|s| (s.id, self.meta_of(s), s.favorite)).collect();
        match self.s().sort_by {
            SortBy::Title => v.sort_by_key(|a| self.lib.sort_title(&a.1.title)),
            SortBy::Artist => v.sort_by_key(|a| (crate::concert::fold(&a.1.artist), self.lib.sort_title(&a.1.title))),
            SortBy::Key => v.sort_by_key(|a| (a.1.key.clone().unwrap_or_default(), self.lib.sort_title(&a.1.title))),
        }
        v
    }

    fn step_song(&mut self, dir: i32, now: f64) {
        self.page_dir = if dir < 0 { -1.0 } else { 1.0 };
        self.desk.exit = false;
        if let Some(si) = self.active_set {
            if let Some(set) = self.lib.sets.get(si) {
                if set.songs.is_empty() {
                    return;
                }
                let np = (self.set_pos as i32 + dir).clamp(0, set.songs.len() as i32 - 1) as usize;
                if np != self.set_pos || self.current != Some(set.songs[np]) {
                    self.set_pos = np;
                    let id = set.songs[np];
                    self.open_song(id, now);
                }
            }
            return;
        }
        let ids: Vec<u64> = self.sorted_ids().into_iter().map(|a| a.0).collect();
        if ids.is_empty() {
            return;
        }
        let cur = self.current.and_then(|c| ids.iter().position(|x| *x == c)).unwrap_or(0) as i32;
        let n = (cur + dir).clamp(0, ids.len() as i32 - 1) as usize;
        self.open_song(ids[n], now);
    }

    /// The set playing, if it has its own key for the current song
    /// (SongbookPro: key of a song inside a set).
    pub(crate) fn set_key_override(&self) -> Option<usize> {
        let si = self.active_set?;
        let id = self.current?;
        self.lib.sets.get(si)?.keys.contains_key(&id).then_some(si)
    }

    /// Transposition of a song as played now: the band leader's while following,
    /// else the set's own key if it has one, else the song's.
    pub(crate) fn song_transpose(&self, song: &Song) -> i32 {
        // following the band's leader: the leader's key, without touching the song or the set
        if let Some((_, text, shift)) = self.conn.lead_key.as_ref().filter(|k| k.0 == song.id) {
            return connect::follow_transpose(text, *shift, &song.text);
        }
        self.active_set
            .and_then(|si| self.lib.sets.get(si))
            .filter(|set| set.songs.contains(&song.id))
            .and_then(|set| set.keys.get(&song.id).copied())
            .unwrap_or(song.transpose)
    }

    /// Change the transposition of the current song. While a set that holds the song is
    /// in use, the change is that set's own key for it: the song and the other sets keep
    /// theirs. Outside a set it is the song's key (used by sets without a key of their own).
    pub(crate) fn set_current_transpose(&mut self, t: i32) {
        let t = if !(-11..=11).contains(&t) { 0 } else { t };
        let Some(id) = self.current else { return };
        if let Some(own) = self.current_song().filter(|_| self.conn.lead_key.as_ref().is_some_and(|k| k.0 == id)) {
            // until the leader says otherwise
            self.conn.lead_key = Some((id, own.text, t));
            return;
        }
        let in_set = self.active_set.filter(|si| self.lib.sets.get(*si).map(|s| s.songs.contains(&id)).unwrap_or(false));
        if let Some(si) = in_set {
            self.lib.sets[si].keys.insert(id, t);
        } else if let Some(s) = self.lib.song_mut(id) {
            s.transpose = t;
        }
        self.dirty = true;
    }

    /// Semitones to shift the chords on screen, and the capo in use.
    fn display_shift(&self, song: &Song, meta: &Meta) -> (i32, i32) {
        let s = self.s();
        let led = self.conn.lead_key.as_ref().is_some_and(|k| k.0 == song.id);
        let mut shift = if s.perform_transposition || led { self.song_transpose(song) } else { 0 };
        shift += s.instrument;
        let capo = meta.capo.unwrap_or(0);
        let mut capo_used = 0;
        if s.capo_enabled && capo > 0 {
            capo_used = capo;
            if s.capo_modulates_down {
                shift -= capo;
            } else {
                shift += capo;
            }
        }
        (shift, capo_used)
    }

    fn chord_opts(&self, song: &Song, meta: &Meta) -> ChordOpts {
        let (shift, _) = self.display_shift(song, meta);
        let key = meta.key.as_deref().and_then(song::key_root);
        let flats = match self.s().enharmonic {
            Enharmonic::Flat => Some(true),
            Enharmonic::Sharp => Some(false),
            Enharmonic::Auto => {
                if shift.rem_euclid(12) == 0 {
                    None
                } else {
                    key.map(|(r, m)| song::key_uses_flats(r + shift, m))
                }
            }
        };
        ChordOpts {
            shift,
            flats,
            style: self.s().chord_style,
            key_root: key.map(|k| k.0),
            lowercase_minor: self.s().lowercase_minor,
            decoration: self.s().decoration,
        }
    }

    fn metro_state(&self, now: f64) -> Option<(u32, bool)> {
        self.metro_phase(now).map(|(beat, phase)| (beat, phase < 1.0 / self.s().blink_divisor.max(1.0)))
    }

    fn toggle_metronome(&mut self, now: f64) {
        self.metro.running = !self.metro.running;
        self.metro.start = now;
        self.metro.epoch += 1;
        if self.metro.running && self.sound.is_none() && !self.sound_failed && !self.shot_mode {
            match crate::audio::MetronomeOut::open() {
                Ok(o) => self.sound = Some(o),
                Err(e) => {
                    self.sound_failed = true;
                    self.toast(crate::tf!("Metrónomo sem som: {e}"), now);
                }
            }
        }
        self.sync_sound();
    }

    /// Hand the current metronome settings to the audio callback.
    fn sync_sound(&self) {
        if let Some(o) = &self.sound {
            o.set(crate::audio::MetroParams {
                running: self.metro.running && self.sound_on,
                bpm: self.metro.bpm,
                beats_per_bar: self.metro.beats_per_bar,
                gain: self.metro_gain,
                pan: self.metro_pan,
                epoch: self.metro.epoch,
                sound: self.lib.settings.metronome_sound,
            });
        }
    }

    // ------------------------------------------------------------ menubar

    /// Something about the library file, over everything until dismissed.
    fn notice_window(&mut self, ctx: &egui::Context) {
        let Some(msg) = self.notice.clone() else { return };
        let width = (safe_rect(ctx).width() - 72.0).min(460.0);
        let frame = Frame::popup(&ctx.style()).inner_margin(Margin::same(18)).corner_radius(CornerRadius::same(12));
        let modal = egui::Modal::new(Id::new("notice")).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            ui.label(RichText::new(tr("A sua biblioteca")).size(18.0).strong());
            ui.add_space(6.0);
            ui.label(msg);
            ui.add_space(10.0);
            panels::primary_button(ui, "OK", APP_COLOR)
        });
        if modal.inner {
            self.notice = None;
        }
    }

    fn overlays(&mut self, ctx: &egui::Context, now: f64) {
        self.notice_window(ctx);
        if let Some((msg, until)) = self.flash.clone() {
            if now > until {
                self.flash = None;
            } else {
                let screen = safe_rect(ctx);
                let area = egui::Area::new(Id::new("flash")).order(Order::Foreground).fixed_pos(screen.min).interactable(false).show(ctx, |ui| {
                    let g = ui.painter().layout(msg, crate::theme::title(44.0), MENUBAR_FG, screen.width() - 80.0);
                    let r = Rect::from_center_size(screen.center(), g.size() + vec2(48.0, 32.0));
                    ui.painter().rect_filled(r, CornerRadius::same(16), RAISED_BG);
                    ui.painter().rect_stroke(r, CornerRadius::same(16), Stroke::new(2.0_f32, APP_COLOR), egui::StrokeKind::Inside);
                    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                });
                anim::pop(ctx, area.response.layer_id, egui::Vec2::ZERO);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.0) + 0.02));
            }
        }
        if let Some((msg, until)) = self.toast.clone() {
            if now > until {
                self.toast = None;
            } else {
                let screen = safe_rect(ctx);
                let area = egui::Area::new(Id::new("toast")).order(Order::Tooltip).fixed_pos(screen.min).interactable(false).show(ctx, |ui| {
                    let g = ui.painter().layout(msg, FontId::proportional(14.0), Color32::WHITE, screen.width() - 60.0);
                    let r = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 40.0 - if self.live_bar_visible() { LIVEBAR_H } else { 0.0 }), g.size() + vec2(28.0, 16.0));
                    ui.painter().rect_filled(r, CornerRadius::same(18), PRESSED);
                    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                });
                anim::pop(ctx, area.response.layer_id, vec2(0.0, 14.0));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.0) + 0.02));
            }
        }
        if self.full_screen {
            let screen = safe_rect(ctx);
            egui::Area::new(Id::new("fs_exit")).order(Order::Foreground).fixed_pos(pos2(screen.right() - 52.0, screen.top() + 8.0)).show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(vec2(44.0, 32.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(8), RAISED_BG);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "×", FontId::proportional(16.0), Color32::WHITE);
                if resp.clicked() {
                    self.full_screen = false;
                }
            });
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frame_no += 1;
        ctx.request_repaint();
        // PALCO_SHOT_AT=frame: another moment, to catch a movement half way
        let at = std::env::var("PALCO_SHOT_AT").ok().and_then(|f| f.parse().ok()).unwrap_or(120);
        if self.frame_no >= at && !self.shot_requested {
            self.shot_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        let image = ctx.input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(img) = image {
            let [w, h] = img.size;
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, img.as_raw().to_vec()) {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(e) = buf.save(&path) {
                    eprintln!("could not save screenshot: {e}");
                }
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if self.frame_no > 900 {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

impl eframe::App for PalcoApp {
    /// Only the window's size and place are remembered, not what was open or scrolled.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        // A frame drawn while Android resizes the surface is dropped and nobody asks for
        // another: a still screen would stay black until touched.
        #[cfg(target_os = "android")]
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        crate::i18n::set_language(self.lib.settings.language);
        crate::motion::set_reduced(self.lib.settings.reduce_motion);
        let fades = if self.lib.settings.reduce_motion { 0.0 } else { FADES };
        if ctx.style().animation_time != fades {
            ctx.style_mut(|s| s.animation_time = fades);
        }
        if self.fonts_classic != Some(self.lib.settings.classic_font) {
            self.fonts_classic = Some(self.lib.settings.classic_font);
            crate::theme::set_fonts(ctx, self.lib.settings.classic_font);
        }
        crate::ime::init(ctx);
        let typed = crate::ime::take_events();
        if !typed.is_empty() {
            ctx.input_mut(|i| i.events.extend(typed));
        }
        self.inject_pending_text(ctx);
        extras::LEFT_HANDED.store(self.lib.settings.left_handed, std::sync::atomic::Ordering::Relaxed);
        #[cfg(feature = "studio")]
        let behind = self.studio.open;
        #[cfg(not(feature = "studio"))]
        let behind = false;
        if (self.desk.mode!=desk::Mode::Home && !behind) || self.panel.is_some() {self.keyboard(ctx, now);}
        while crate::ime::take_back() {
            if !self.back(ctx, now) {
                crate::ime::go_home();
            }
        }
        self.pcsync_tick(ctx, now);
        if self.window_full && !self.full_screen {
            self.window_full = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        // Keep clear of the phone's/tablet's system bars.
        let screen = ctx.screen_rect();
        let safe = safe_rect(ctx);
        for (id, h, top) in [("sys_top", safe.top() - screen.top(), true), ("sys_bottom", screen.bottom() - safe.bottom(), false)] {
            if h > 0.5 {
                let panel = if top { egui::TopBottomPanel::top(id) } else { egui::TopBottomPanel::bottom(id) };
                panel.exact_height(h).show_separator_line(false).frame(Frame::NONE.fill(Color32::BLACK)).show(ctx, |_| {});
            }
        }
        let mode=self.desk.mode;
        let reading=mode==desk::Mode::Read;
        if !self.full_screen && reading {
            self.menubar(ctx, now);
            self.view_menu_popup(ctx);
            self.zoom_menu_popup(ctx);
        }
        self.keep_awake();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        self.open_files(ctx, now);
        // Estúdio IA takes the whole window (computer)
        #[cfg(feature = "studio")]
        if self.studio.open {
            self.studio_view(ctx, now);
            self.panels(ctx, now);
            self.overlays(ctx, now);
            self.save_if_dirty(ctx, now);
            self.handle_screenshot(ctx);
            return;
        }
        // an audio file dropped on the window opens it in the Studio
        #[cfg(feature = "studio")]
        {
            let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
            self.bring_in(&dropped, now);
        }
        // pinch with two fingers (or Ctrl + wheel) on the song: text size
        if reading && self.current.is_some() && self.panel.is_none() && !self.songs_open && !self.drawing {
            let z = ctx.input(|i| i.zoom_delta());
            if (z - 1.0).abs() > 0.001 {
                let now_scale = self.current_song().and_then(|s| s.zoom).unwrap_or(self.lib.settings.font_scale);
                self.set_song_zoom(now_scale * z);
            }
        }
        if reading && self.live_bar_visible() {
            self.live_bar(ctx, now);
        }
        self.poll_files(ctx, now);
        self.conn_tick(ctx, now);
        self.present_tick(ctx);
        if mode==desk::Mode::Home {
            self.home(ctx,now);
        } else {
            if self.performance(){self.live_controls(ctx,now);}
            let bottom=ctx.available_rect().bottom();
            self.viewer(ctx, now);
            self.track_bar(ctx, now, bottom);
            if reading {self.floating_buttons(ctx, now);}
        }
        if !matches!(mode, desk::Mode::Home) { self.present_bar(ctx); }
        self.rec_bar(ctx, now);
        if self.songs_open {
            self.songs_menu(ctx, now);
        }
        self.panels(ctx, now);
        self.overlays(ctx, now);
        self.drawing_toolbar(ctx);
        self.accent_bar(ctx, now);
        // Android keyboard: up while a text field has the cursor.
        let typing = ctx.output(|o| o.ime.is_some());
        if typing != self.ime_on {
            self.ime_on = typing;
            crate::ime::set_typing(typing);
        } else if typing && ctx.input(|i| i.pointer.any_pressed()) {
            crate::ime::restart();
        }
        self.sync_sound();
        // a stopped metronome gives the audio device back (after its last click)
        if !self.metro.running && self.sound.is_some() {
            if now - self.metro.start > SOUND_TAIL {
                self.sound = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(SOUND_TAIL));
            }
        }
        self.tuner_tick(ctx, now);
        self.tone_tick(ctx, now);
        self.web_tick(ctx, now);
        if self.metro.running {
            // SongbookPro "Metronome timeout"
            let limit = self.s().metronome_timeout;
            if limit > 0 && now - self.metro.start > limit as f64 {
                self.toggle_metronome(now);
                self.toast(tr("Metrónomo parado (tempo limite)"), now);
            }
            ctx.request_repaint();
        }
        self.key_popup(ctx);
        self.language_question(ctx);
        self.save_if_dirty(ctx, now);
        self.handle_screenshot(ctx);
    }

    #[cfg(not(target_os = "android"))]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_before_leaving();
    }

    // drawn with wgpu there: eframe has no OpenGL context to give
    #[cfg(target_os = "android")]
    fn on_exit(&mut self) {
        self.save_before_leaving();
    }
}
