//! Main screen: menubar, song viewer, live bar and the Songs menu.
//! The menubar panels live in `app/panels.rs`.

mod backup;
mod chordmove;
mod connect;
mod extras;
mod history;
mod lyrics_only;
mod media;
mod panels;
mod pcsync;
mod present;
mod stage;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod studio;
mod tools;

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
    /// after a backup with several sets: keep them all, or only some?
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

pub(crate) struct Autoscroll {
    running: bool,
    start: f64,
    from: f32,
    duration: u32,
    delay: f32,
    /// In page view and stage mode: the page it is on and since when.
    /// `None` until the first page is seen.
    page: Option<(usize, f64)>,
    /// It has already moved the long page (changing the view then stops it)
    long: bool,
    /// How far it is, 0 to 1, for the small bar next to its button
    progress: f32,
}

impl Autoscroll {
    /// Page view: is it time for the next page? `key` is the page on screen
    /// and `share` the part of the song's duration that belongs to it. Turning
    /// a page by hand gives the new page its own full time.
    fn page_due(&mut self, key: usize, share: f32, now: f64) -> bool {
        let since = match self.page {
            Some((k, since)) if k == key => since,
            Some(_) => now,
            None => self.start + self.delay as f64,
        };
        self.page = Some((key, since));
        now - since >= (self.duration.max(1) as f32 * share) as f64
    }
}

pub struct PalcoApp {
    lib: Library,
    data_file: Option<PathBuf>,
    /// A message that stays until the person closes it (the library could not be read…)
    alert: Option<String>,
    /// The library file could not be read and nothing was recovered: no weekly backup
    /// (it would replace a good one with the example songs)
    no_backup: bool,
    export_dir: Option<PathBuf>,
    dirty: bool,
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
    /// undo/redo in the song editor
    editor_hist: history::History<String>,
    /// the editor's text with the chords above the words, and the song text it was made from
    editor_above: String,
    editor_above_src: Option<String>,
    editor_units: Vec<crate::song::AboveUnit>,
    /// the box of keys opened from the key in the song's header (where)
    key_pick: Option<egui::Pos2>,
    editor_song: Option<u64>,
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
    confirm_clear_history: bool,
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
    /// while picking songs for a set: only those of this folder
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
    pub(crate) sheet: media::SheetState,
    picks: std::collections::HashMap<i64, media::PickFor>,
    /// a backup file picked to restore, waiting for the person's "Restore"
    pending_restore: Option<backup::PendingRestore>,
    /// the view-mode menu under its top-bar button: open, and where the button is
    view_menu: Option<Rect>,
    /// the text-size (magnifier) menu, under its button
    zoom_menu: Option<Rect>,
    /// the typeface in use (classic or not), to change it when the setting does
    fonts_classic: Option<bool>,
    /// Estúdio IA (computer)
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    studio: studio::StudioState,
    next_token: i64,
    desktop_pick: Option<media::PickFor>,
    /// A computer's "open file" window that is open now, and where its answer arrives.
    picking: Option<(media::PickFor, std::sync::mpsc::Receiver<Vec<PathBuf>>)>,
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
    /// sets just brought in from a backup, and whether each is kept
    import_sets: Vec<(usize, bool)>,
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

/// A song laid out as one long column (content coordinates from the top).
struct SongLayout {
    ops: Vec<Op>,
    height: f32,
    /// (name, top, bottom) of every section
    sections: Vec<(String, f32, f32)>,
    diagrams: Vec<(Rect, String)>,
    /// where "Key of …" is written in the header (touch it to change the key)
    key_rect: Option<Rect>,
    /// top of every line (where a page may be cut)
    rows: Vec<f32>,
    /// where every blank line (a break between stanzas) starts
    breaks: Vec<f32>,
}

/// How long (s) a silent audio output stays open after its last sound.
pub(crate) const SOUND_TAIL: f64 = 3.0;

pub(crate) const CHORD_COLORS: [(&str, Color32); 6] = [
    ("Padrão", Color32::from_rgb(0x00, 0x8C, 0x7F)),
    ("Preto", Color32::from_rgb(0x10, 0x10, 0x10)),
    ("Azul", Color32::from_rgb(0x00, 0x55, 0xD6)),
    ("Vermelho", Color32::from_rgb(0xD0, 0x10, 0x10)),
    ("Laranja", Color32::from_rgb(0xE0, 0x7A, 0x00)),
    ("Roxo", Color32::from_rgb(0x88, 0x2D, 0xC0)),
];

/// The library file could not be read: keep it as it is (copied aside), and take the
/// newest copy that can be read (the file being written when the app stopped, the
/// weekly backup, the week before's); else the example songs.
/// Gives (library, message for the person, whether a copy was recovered).
fn recover_library(path: &Path, backups: Option<&Path>, err: &str) -> (Library, String, bool) {
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    let kept = path.with_file_name(format!("library-ilegivel-{stamp}.json"));
    let kept_ok = std::fs::copy(path, &kept).is_ok();
    let mut tries = vec![path.with_extension("tmp")];
    if let Some(d) = backups {
        tries.push(d.join("palco-copia-de-seguranca.json"));
        tries.push(d.join("palco-copia-de-seguranca-anterior.json"));
    }
    let found = tries
        .iter()
        .filter_map(|p| Library::load(p).filter(|l| !l.songs.is_empty()).map(|l| (p, l)))
        .max_by_key(|(p, _)| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let kept_txt = if kept_ok { crate::tf!("O ficheiro original ficou guardado em {}.", kept.display()) } else { String::new() };
    match found {
        Some((from, l)) => {
            let msg = crate::tf!("Não foi possível ler a biblioteca ({err}). Foi recuperada a cópia mais recente ({}), com {} músicas. {kept_txt}", from.display(), l.songs.len());
            (l, msg, true)
        }
        None => {
            let msg = crate::tf!("Não foi possível ler a biblioteca ({err}) e não há cópia de segurança. Nada foi apagado: a app mostra as músicas de exemplo e não escreve por cima até mudar alguma coisa. {kept_txt}");
            (Library::seeded(), msg, false)
        }
    }
}

impl PalcoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: Launch) -> Self {
        apply(&cc.egui_ctx);
        let shot = launch.screenshot.is_some();
        let data_file = if shot { None } else { launch.data_dir.as_ref().map(|d| library::library_path(d)) };
        let mut dirty = false;
        let export_dir = if shot {
            None
        } else {
            dirs::document_dir().filter(|_| std::env::var_os("PALCO_DATA").is_none()).map(|d| d.join("Palco")).or_else(|| launch.data_dir.clone().map(|d| d.join("exports")))
        };
        let mut alert = None;
        let mut no_backup = false;
        let lib = match data_file.as_ref().map(|p| (p, Library::load_checked(p))) {
            None => Library::seeded(),
            Some((_, library::Loaded::Read(l))) => l,
            Some((_, library::Loaded::Missing)) => {
                dirty = true;
                Library::seeded()
            }
            Some((p, library::Loaded::Unreadable(e))) => {
                let (l, msg, recovered) = recover_library(p, export_dir.as_deref(), &e);
                alert = Some(msg);
                dirty = recovered;
                // nothing recovered: the example songs are shown, but neither the
                // library file nor the backup is written over until the person changes something
                no_backup = !recovered;
                l
            }
        };
        let bpm = lib.settings.metronome_bpm;
        let mut app = Self {
            current: None,
            lib,
            data_file,
            export_dir,
            dirty,
            alert,
            no_backup,
            active_set: None,
            set_pos: 0,
            panel: None,
            songs_open: false,
            songs_tab: 0,
            search: String::new(),
            set_view: None,
            new_set_name: String::new(),
            editor_text: String::new(),
            editor_drag: false,
            editor_hist: Default::default(),
            editor_above: String::new(),
            editor_above_src: None,
            editor_units: Vec::new(),
            key_pick: None,
            editor_song: None,
            import_text: String::new(),
            words_new: Default::default(),
            import_convert: true,
            message_text: String::new(),
            recent_messages: Vec::new(),
            flash: None,
            toast: None,
            metro: Metronome { running: false, bpm, start: 0.0, taps: Vec::new(), beats_per_bar: 4, epoch: 0 },
            auto: Autoscroll { running: false, start: 0.0, from: 0.0, duration: 300, delay: 0.0, page: None, long: false, progress: 0.0 },
            scroll_offset: 0.0,
            set_scroll: None,
            scroll_to: None,
            page_shown: None,
            page_slide: None,
            page_dir: 1.0,
            drag_x: 0.0,
            metas: Default::default(),
            content_h: 0.0,
            view_h: 0.0,
            sections_y: Vec::new(),
            selected_section: None,
            style_tab: 0,
            full_screen: false,
            swipe_origin: None,
            swipe_last: None,
            text_focus: None,
            pending_text: None,
            accent_caps: false,
            accent_seen: -10.0,
            ime_on: false,
            set_pick: false,
            pick_folder: None,
            set_search: String::new(),
            set_undo: None,
            placeholder_name: String::new(),
            lib_filter: None,
            paused_set: None,
            tag_input: String::new(),
            sheet: Default::default(),
            picks: Default::default(),
            pending_restore: None,
            view_menu: None,
            zoom_menu: None,
            fonts_classic: None,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            studio: Default::default(),
            next_token: 0,
            desktop_pick: None,
            picking: None,
            saving: None,
            to_open: launch.files,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            handed: launch.data_dir.as_ref().filter(|_| !shot).map(|d| {
                let ctx = cc.egui_ctx.clone();
                crate::single::watch(d, move || ctx.request_repaint())
            }),
            awake: false,
            window_full: false,
            pdf_set: None,
            import_sets: Vec::new(),
            pick_path: String::new(),
            player: None,
            player_failed: false,
            track_gain: 0.8,
            pad_gain: 0.5,
            drum_style: None,
            drum_gain: 0.6,
            recorder: None,
            rec_song: None,
            link_input: String::new(),
            battery: None,
            battery_at: None,
            files_dir: if shot { Some(std::env::temp_dir().join("palco-shot-anexos")) } else { launch.data_dir.clone().map(|d| d.join("anexos")) },
            conn: Default::default(),
            sync: Default::default(),
            present: Default::default(),
            tools: Default::default(),
            page: 0,
            page_count: 1,
            page_starts: Vec::new(),
            fit_cache: None,
            stage_cache: None,
            screenshot: launch.screenshot,
            frame_no: 0,
            shot_requested: false,
            sound: None,
            sound_failed: false,
            tone_last: 0.0,
            sound_on: true,
            metro_gain: 1.0,
            metro_pan: 0.0,
            tuner: None,
            tuner_error: None,
            tuner_smooth: Default::default(),
            tuner_last_poll: 0.0,
            tuner_flats: false,
            shot_mode: shot,
            ask_language: false,
            chord_lookup: String::new(),
            tone: None,
            tone_on: false,
            tone_midi: 69,
            tone_gain: 0.5,
            tone_error: None,
            history_tab: 0,
            confirm_clear_history: false,
            flow_song: None,
            flow_text: String::new(),
            drawing: false,
            pen_color: 1,
            pen_width: 1,
            pen_stroke: None,
            web_query: String::new(),
            web_url: String::new(),
            web_job: None,
            web_status: String::new(),
            web_page: None,
            web_failed: false,
            web_paste: String::new(),
            web_hits: Vec::new(),
            web_preview: String::new(),
            web_one_tap: false,
        };
        let first = app.lib.last_song.filter(|id| app.lib.song(*id).is_some()).or(app.lib.songs.first().map(|s| s.id));
        if let Some(id) = first {
            app.open_song(id, 0.0);
            // MobileSheets "Resume Viewing Song or Setlist at Startup"
            if app.lib.settings.resume_set && !shot {
                if let Some((name, pos)) = app.lib.last_set.clone() {
                    if let Some(i) = app.lib.sets.iter().position(|s| s.name == name && s.songs.get(pos) == Some(&id)) {
                        app.active_set = Some(i);
                        app.set_pos = pos;
                    }
                }
            }
        }
        if shot {
            app.active_set = Some(0);
            app.set_pos = 0;
        }
        // checks: PALCO_LANG=en|pt|fr|es picks the interface language
        if let Ok(l) = std::env::var("PALCO_LANG") {
            if let Some(i) = ["en", "pt", "fr", "es"].iter().position(|c| *c == l) {
                app.lib.settings.language = i;
                app.lib.settings.language_chosen = true;
                crate::i18n::set_language(i);
            }
        }
        app.ask_language = !shot && !app.lib.settings.language_chosen;
        match launch.open.as_deref() {
            Some("language") => app.ask_language = true,
            Some("songs") => app.songs_open = true,
            Some("sets") => {
                app.songs_open = true;
                app.songs_tab = 1;
                app.set_view = Some(0);
            }
            Some("folder") | Some("folderpick") | Some("bandset") => {
                app.songs_open = true;
                let want_folder = launch.open.as_deref() != Some("bandset");
                if let Some(i) = app.lib.sets.iter().position(|s| if want_folder { s.folder } else { s.parent.is_some() }) {
                    app.songs_tab = if want_folder { 3 } else { 1 };
                    app.set_view = Some(i);
                    app.set_pick = launch.open.as_deref() == Some("folderpick");
                }
            }
            Some("groups") => {
                app.songs_open = true;
                app.songs_tab = 4;
            }
            // picking songs for a set, from a folder
            Some("setpick") => {
                if let Some(i) = app.lib.sets.iter().position(|s| !s.folder && s.parent.is_none()) {
                    app.songs_open = true;
                    app.songs_tab = 1;
                    app.set_view = Some(i);
                    app.set_pick = true;
                    app.pick_folder = app.lib.sets.iter().find(|s| s.folder && !s.songs.is_empty()).map(|s| s.name.clone());
                }
            }
            Some("artist") => {
                app.songs_open = true;
                app.lib_filter = app.lib.groups().artists.first().map(|(a, _)| LibFilter::Artist(a.clone()));
            }
            // sheet music check: the current chart printed to PDF and shown as sheet music
            Some("sheet") | Some("sheethalf") if shot => {
                if let Some((_, path)) = app.make_pdf(None) {
                    let dir = app.files_dir.clone().unwrap_or_else(std::env::temp_dir);
                    if let Ok(id) = app.lib.song_from_file(&path, &dir) {
                        app.open_song(id, 0.0);
                        app.sheet.half = launch.open.as_deref() == Some("sheethalf");
                        app.lib.settings.half_page = true;
                    }
                }
            }
            // import check: a file brought in as new songs ("importlist:" then shows the song list)
            // "importstage:<file>[#n]": the imported song in stage mode, part n
            Some(o) if shot && (o.starts_with("import:") || o.starts_with("importlist:") || o.starts_with("importstage:")) => {
                let (kind, path) = o.split_once(':').unwrap_or(("import", o));
                let (path, part) = match path.rsplit_once('#') {
                    Some((p, n)) if kind == "importstage" => (p, n.parse().unwrap_or(0)),
                    _ => (path, 0),
                };
                app.handle_picked(media::PickFor::NewSongs, &[std::path::PathBuf::from(path)], false, 0.0);
                app.songs_open = kind == "importlist";
                if kind == "importstage" {
                    app.lib.settings.stage_mode = true;
                    app.panel = None;
                    app.page = part;
                }
            }
            Some("files") => app.panel = Some(Panel::Attachments),
            Some("band") => app.panel = Some(Panel::Band),
            Some("replace") => {
                app.panel = Some(Panel::Replace);
                app.tools.find = "grace".into();
                app.tools.with = "graça".into();
            }
            Some("profiles") => {
                app.panel = Some(Panel::Profiles);
                app.lib.save_profile("Voz");
                app.lib.save_profile("Guitarra");
            }
            Some("usage") => {
                app.panel = Some(Panel::Usage);
                // a few plays to show (screenshot library only)
                let ids: Vec<u64> = app.lib.songs.iter().map(|s| s.id).take(3).collect();
                let t = library::unix_now();
                for (k, id) in ids.iter().enumerate() {
                    for d in 0..(3 - k as u64) {
                        app.lib.history.push(library::HistoryEntry { song: *id, title: String::new(), at: t - d * 86_400 * 7, set: None });
                    }
                }
            }
            Some("projector") => {
                app.panel = Some(Panel::Video);
                app.present.window = true; // slides prepared; no window is opened in shot mode
            }
            Some("midi") => app.panel = Some(Panel::Midi),
            Some("cloud") => app.panel = Some(Panel::Cloud),
            Some("sync") => app.panel = Some(Panel::Sync),
            // page view checks (screenshot only, never saved)
            Some("page2") if shot => app.page = 1,
            Some("fitpage") if shot => app.lib.settings.fit_page = true,
            Some("share") => app.panel = Some(Panel::Share),
            Some("about") => app.panel = Some(Panel::About),
            Some("playback") => app.panel = Some(Panel::Playback),
            Some("pedals") => app.panel = Some(Panel::Pedals),
            Some("settings") => app.panel = Some(Panel::Utilities),
            Some("style") => app.panel = Some(Panel::Style),
            Some("chords") => {
                app.panel = Some(Panel::Style);
                app.style_tab = 1;
            }
            Some("organizer") => app.panel = Some(Panel::Organizer),
            Some("messages") => app.panel = Some(Panel::Messages),
            Some("tuner") => app.panel = Some(Panel::Tuner),
            Some("diagrams") => app.panel = Some(Panel::Diagrams),
            Some("cavaquinho") => {
                app.panel = Some(Panel::Diagrams);
                app.lib.settings.diagram_instrument = 3;
            }
            Some("lyricsonly") => {
                app.lib.settings.show_mode = 1;
                app.lib.settings.section_colors = true;
                app.lib.settings.show_clock = true;
            }
            Some("chordsonly") => app.lib.settings.show_mode = 2,
            Some("sectioncolors") => {
                app.lib.settings.section_colors = true;
                let pick = app.lib.songs.iter().find(|s| {
                    let t = s.text.to_lowercase();
                    (t.contains("chorus") || t.contains("refrão")) && (t.contains("bridge") || t.contains("ponte"))
                });
                if let Some(id) = pick.or_else(|| app.lib.songs.iter().find(|s| s.text.to_lowercase().contains("chorus") || s.text.to_lowercase().contains("refrão"))).map(|s| s.id) {
                    app.active_set = None;
                    app.open_song(id, 0.0);
                }
            }
            // the view-mode menu open (placed under its button on the first frame)
            Some("viewmenu") => app.view_menu = Some(Rect::NOTHING),
            Some("zoommenu") => app.zoom_menu = Some(Rect::NOTHING),
            // Estúdio IA: the start screen, or a finished analysis from a dump
            // made by the engine ("studiodump:<folder>|<recording>")
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Some("studio") => app.open_studio(None),
            // the band link from the start: leading, or following the leader at an address
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Some("lead") => app.band_lead(0.0),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Some(o) if o.starts_with("follow:") => app.band_follow(o["follow:".len()..].to_string()),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Some(o) if o.starts_with("studiodump:") => {
                let rest = &o["studiodump:".len()..];
                let (dir, rec) = rest.split_once('|').unwrap_or((rest, ""));
                let dir = std::path::PathBuf::from(dir);
                let raw = |n: &str| std::fs::read(dir.join(n)).unwrap_or_default().chunks(4).filter(|c| c.len() == 4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
                let words: Vec<crate::studio::Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap_or_default()).unwrap_or_default();
                let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
                app.open_studio((!rec.is_empty()).then(|| std::path::PathBuf::from(rec)));
                if !mix.is_empty() {
                    // PALCO_CHORD_MODEL=<onnx>: the chords from the ChordMini model
                    let frames = std::env::var_os("PALCO_CHORD_MODEL").and_then(|m| crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).map_err(|e| eprintln!("chord model: {e}")).ok());
                    app.studio_show(crate::studio::analyse_with(&mix, Some(&voice), 44_100, words, frames.as_ref()));
                    // PALCO_STUDIO_PLACE: straight to the chord check
                    if std::env::var_os("PALCO_STUDIO_PLACE").is_some() {
                        app.studio_check_chords();
                    }
                }
            }
            Some("stage") | Some("stage2") => {
                app.lib.settings.stage_mode = true;
                app.lib.settings.section_colors = true;
                if launch.open.as_deref() == Some("stage2") {
                    app.page = 1;
                }
            }
            Some("tunerguitar") => {
                app.panel = Some(Panel::Tuner);
                app.lib.settings.tuner_instrument = 1;
            }
            Some("solfege") => app.lib.settings.chord_style = song::ChordStyle::Solfege,
            Some("tones") => app.panel = Some(Panel::Tones),
            Some("trash") => app.panel = Some(Panel::Trash),
            Some("history") => app.panel = Some(Panel::History),
            Some("flow") => app.panel = Some(Panel::Flow),
            Some("restore") => app.panel = Some(Panel::Restore),
            Some("web") => app.panel = Some(Panel::WebImport),
            Some("import") => app.panel = Some(Panel::Import),
            // "Só a letra": empty, or with the answer to a search ("lyricsadd:<title>|<artist>")
            Some("lyricsadd") => app.panel = Some(Panel::LyricsOnly),
            Some(o) if o.starts_with("lyricsadd:") => {
                let (t, a) = o["lyricsadd:".len()..].split_once('|').unwrap_or((&o["lyricsadd:".len()..], ""));
                app.words_new.title = t.into();
                app.words_new.artist = a.into();
                app.words_new.search.show(crate::lyrics::search(t, a));
                app.panel = Some(Panel::LyricsOnly);
            }
            // Estúdio IA with a recording chosen and its lyrics looked for ("studiolyrics:<recording>|<title>|<artist>")
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Some(o) if o.starts_with("studiolyrics:") => {
                let p: Vec<&str> = o["studiolyrics:".len()..].split('|').collect();
                app.open_studio(Some(std::path::PathBuf::from(p[0])));
                app.studio_lyrics_shown(p.get(1).unwrap_or(&""), p.get(2).unwrap_or(&""));
            }
            // the internet panel after a site refused the page
            Some("webrefused") => {
                app.panel = Some(Panel::WebImport);
                app.web_page = Some(("https://www.cifraclub.com.br/banda-exemplo/noite-de-verao/".into(), "Noite De Verão".into(), "Banda Exemplo".into()));
                app.web_failed = true;
                app.web_status = crate::tf!("Não foi possível importar: {}", tr("o site recusou o pedido (bloqueia aplicações)"));
            }
            Some("drawing") => app.drawing = true,
            Some("editor") | Some("editordrag") => {
                let c = app.current;
                app.begin_edit(c);
                app.editor_drag = launch.open.as_deref() == Some("editordrag");
            }
            Some("practice") => {
                if let Some(id) = app.lib.songs.iter().find(|s| s.text.starts_with("Canção")).map(|s| s.id) {
                    app.lib.settings.capo_enabled = true;
                    app.active_set = None;
                    app.open_song(id, 0.0);
                }
            }
            Some("welcome") => {
                if let Some(id) = app.lib.songs.first().map(|s| s.id) {
                    app.active_set = None;
                    app.open_song(id, 0.0);
                }
            }
            _ => {}
        }
        app
    }

    // ------------------------------------------------------------ helpers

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

    fn start_autoscroll(&mut self, now: f64, delay: f32) {
        if self.auto.duration == 0 {
            return;
        }
        self.scroll_to = None;
        self.auto.running = true;
        self.auto.start = now;
        self.auto.delay = delay;
        self.auto.from = self.scroll_offset;
        self.auto.page = None;
        self.auto.long = false;
        self.auto.progress = 0.0;
    }

    /// Autoscroll where there are pages instead of one long page: each page
    /// stays for its share of the song's duration, then turns by itself. It
    /// stops at the last page and never goes on to the next song.
    fn auto_pages(&mut self, ctx: &egui::Context, share: f32, now: f64) {
        if !self.auto.running {
            return;
        }
        let step = if self.sheet.active && self.sheet.two_up { 2 } else { 1 };
        if self.auto.long || self.page + step >= self.page_count {
            self.auto.running = false;
            return;
        }
        let key = self.page * 2 + (self.sheet.active && self.sheet.half) as usize;
        if self.auto.page_due(key, share, now) {
            self.turn_page(1, now);
        }
        self.auto.progress = self.page as f32 / (self.page_count - 1) as f32;
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// Scroll to `y`, easing.
    fn glide_to(&mut self, y: f32) {
        self.scroll_to = Some(y.clamp(0.0, (self.content_h - self.view_h).max(0.0)));
    }

    /// Scroll by `dy`, counting from where a scroll under way is heading.
    fn glide_by(&mut self, dy: f32) {
        self.glide_to(self.scroll_to.unwrap_or(self.scroll_offset) + dy);
    }

    /// A page turn under way: how far along (0..1, eased), its direction and
    /// the page leaving, when it is of the same song.
    fn page_turn_anim(&mut self, ctx: &egui::Context, width: f32, now: f64) -> Option<(f32, f32, Option<usize>)> {
        let pass = ctx.cumulative_pass_nr();
        let id = self.current.unwrap_or(0);
        if let Some((sid, page, p)) = self.page_shown {
            if p + 1 >= pass && (sid, page) != (id, self.page) {
                let same = sid == id;
                let dir = if !same {
                    self.page_dir
                } else if self.page > page {
                    1.0
                } else {
                    -1.0
                };
                let done = if self.drag_x * dir < 0.0 { (self.drag_x.abs() / width.max(1.0)).min(0.9) } else { 0.0 };
                self.drag_x = 0.0;
                self.page_slide = Some((now, dir, same.then_some(page), done));
            } else if p + 1 < pass {
                self.page_slide = None;
            }
        }
        self.page_shown = Some((id, self.page, pass));
        let (start, dir, from, done) = self.page_slide?;
        let t = (now - start) as f32 / anim::PAGE;
        if t >= 1.0 {
            self.page_slide = None;
            return None;
        }
        ctx.request_repaint();
        Some((done + (1.0 - done) * anim::ease_out(t), dir, from))
    }

    /// How far the page is pulled sideways by the finger; it eases back when let go.
    fn page_drag(&mut self, ctx: &egui::Context) -> f32 {
        let pull = match (self.swipe_origin, self.swipe_last) {
            (Some(o), Some(p)) if (p.x - o.x).abs() > 12.0 && (p.y - o.y).abs() < (p.x - o.x).abs() * 0.4 => Some(p.x - o.x),
            _ => None,
        };
        match pull {
            Some(x) => self.drag_x = x,
            None if self.drag_x != 0.0 => {
                self.drag_x = anim::approach(self.drag_x, 0.0, ctx.input(|i| i.stable_dt), anim::SCROLL_RATE);
                ctx.request_repaint();
            }
            None => {}
        }
        self.drag_x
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
            SortBy::Artist => v.sort_by_key(|a| (a.1.artist.to_lowercase(), self.lib.sort_title(&a.1.title))),
            SortBy::Key => v.sort_by_key(|a| (a.1.key.clone().unwrap_or_default(), self.lib.sort_title(&a.1.title))),
        }
        v
    }

    fn step_song(&mut self, dir: i32, now: f64) {
        self.page_dir = if dir < 0 { -1.0 } else { 1.0 };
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
        if let Some((id, t)) = self.conn.follow_key {
            if self.conn.role == 2 && id == song.id {
                return t;
            }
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
        let t = if t > 11 || t < -11 { 0 } else { t };
        let Some(id) = self.current else { return };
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
        let mut shift = if s.perform_transposition { self.song_transpose(song) } else { 0 };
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

    fn save_if_dirty(&mut self) {
        // remember the set playing, to reopen it next time
        let playing = self.active_set.and_then(|i| self.lib.sets.get(i)).map(|s| (s.name.clone(), self.set_pos));
        if playing != self.lib.last_set && !self.shot_mode {
            self.lib.last_set = playing;
            self.dirty = true;
        }
        if !self.dirty {
            return;
        }
        self.dirty = false;
        if let Some(p) = &self.data_file {
            let _ = self.lib.save(p);
        }
        // a change made by the person: from now on this is their library
        self.no_backup = false;
        self.weekly_backup();
    }

    /// SongbookPro "Automatically save a backup to your local device weekly":
    /// at most once every 7 days, after a change, refresh the backup file.
    fn weekly_backup(&mut self) {
        const WEEK: u64 = 7 * 24 * 3600;
        let now = library::unix_now();
        if !self.lib.settings.auto_backup || self.shot_mode || self.no_backup || now.saturating_sub(self.lib.last_backup) < WEEK {
            return;
        }
        let Some(dir) = self.export_dir.clone() else { return };
        self.lib.last_backup = now;
        let path = dir.join("palco-copia-de-seguranca.json");
        // the week before stays too
        if path.exists() {
            let _ = std::fs::copy(&path, dir.join("palco-copia-de-seguranca-anterior.json"));
        }
        if std::fs::create_dir_all(&dir).is_ok() && self.lib.save(&path).is_ok() {
            if let Some(p) = &self.data_file {
                let _ = self.lib.save(p);
            }
        }
    }

    fn metro_state(&self, now: f64) -> Option<(u32, bool)> {
        if !self.metro.running {
            return None;
        }
        let beat = 60.0 / self.metro.bpm.max(1.0) as f64;
        let e = (now - self.metro.start).max(0.0);
        let idx = (e / beat).floor() as u64;
        let phase = (e / beat).fract();
        let in_bar = (idx % self.metro.beats_per_bar.max(1) as u64) as u32;
        Some((in_bar, phase < 1.0 / self.s().blink_divisor.max(1.0) as f64))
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

    fn menubar(&mut self, ctx: &egui::Context, now: f64) {
        let wide = safe_rect(ctx).width() >= WIDE;
        let mut bg = MENUBAR_BG;
        if let Some((beat, on)) = self.metro_state(now) {
            if on {
                let c = if beat == 0 { APP_COLOR } else { GRAY };
                bg = lerp_color(MENUBAR_BG, c, 0.55);
            }
        }
        egui::TopBottomPanel::top("menubar")
            .exact_height(MENUBAR_H)
            .frame(Frame::default().fill(bg))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let mut x = full.left() + 4.0;
                // Leading: Songs (with its label), Share, Video, Playback, Pedals
                // room for the label in every language ("Songs", "Canciones"…)
                let label_w = ui.fonts(|f| f.layout_no_wrap(tr("Músicas").to_string(), FontId::proportional(19.0), Color32::WHITE).size().x);
                let songs_w = (label_w + 40.0).max(100.0);
                let r = Rect::from_min_size(pos2(x, full.top()), vec2(songs_w, MENUBAR_H));
                let resp = ui.interact(r, Id::new("mb_songs"), Sense::click());
                let col = if self.songs_open { APP_COLOR } else { MENUBAR_FG };
                {
            let lit = anim::hover(ui, &resp);
            if lit > 0.0 {
                ui.painter().rect_filled(r.shrink(4.0), CornerRadius::same(6), anim::white(14.0 * lit));
            }
        }
                ui.painter().text(pos2(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, tr("Músicas"), FontId::proportional(19.0), col);
                if resp.clicked() {
                    self.songs_open = !self.songs_open;
                    self.panel = None;
                }
                x += songs_w - 16.0;
                // view mode (scroll / pages / stage / sheet): its icon shows the mode in use
                {
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    let resp = ui.interact(r, Id::new("mb_view"), Sense::click()).on_hover_text(tr("Modo de visualização"));
                    if self.view_menu == Some(Rect::NOTHING) {
                        self.view_menu = Some(r);
                    }
                    let open = self.view_menu.is_some();
                    {
            let lit = (14.0 * anim::hover(ui, &resp)).max(26.0 * anim::on(ui, resp.id.with("open"), open, anim::HOVER));
            if lit > 0.0 {
                ui.painter().rect_filled(r.shrink(5.0), CornerRadius::same(6), anim::white(lit));
            }
        }
                    draw_icon(ui.painter(), self.view_icon(), r.center(), if open { APP_COLOR } else { MENUBAR_FG });
                    if resp.clicked() {
                        self.view_menu = if open { None } else { Some(r) };
                        self.zoom_menu = None;
                        self.panel = None;
                    }
                    x += 44.0;
                }
                // text size (magnifier): − / + and a slider, also pinch on the song
                {
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    let resp = ui.interact(r, Id::new("mb_zoom"), Sense::click()).on_hover_text(tr("Tamanho do texto"));
                    if self.zoom_menu == Some(Rect::NOTHING) {
                        self.zoom_menu = Some(r);
                    }
                    let open = self.zoom_menu.is_some();
                    {
            let lit = (14.0 * anim::hover(ui, &resp)).max(26.0 * anim::on(ui, resp.id.with("open"), open, anim::HOVER));
            if lit > 0.0 {
                ui.painter().rect_filled(r.shrink(5.0), CornerRadius::same(6), anim::white(lit));
            }
        }
                    draw_icon(ui.painter(), Icon::Zoom, r.center(), if open { APP_COLOR } else { MENUBAR_FG });
                    if resp.clicked() {
                        self.zoom_menu = if open { None } else { Some(r) };
                        self.view_menu = None;
                        self.panel = None;
                    }
                    x += 44.0;
                }
                let mut leading = vec![(Icon::Share, Panel::Share), (Icon::Playback, Panel::Playback)];
                if wide {
                    leading.insert(1, (Icon::Video, Panel::Video));
                }
                // on a phone Pedals stays in Utilities, leaving room for Style
                if wide || full.width() >= 480.0 {
                    leading.push((Icon::Pedals, Panel::Pedals));
                }
                for (icon, panel) in leading {
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    self.menubar_button(ui, r, icon, panel);
                    x += 44.0;
                }
                // Trailing, right to left: Settings, Style, Annotations, Attachments, Organizer, Messages
                let mut trailing = vec![(Icon::Settings, Panel::Utilities), (Icon::Sliders, Panel::Style)];
                // edit the song that is open
                if self.current.is_some() {
                    trailing.push((Icon::Edit, Panel::Editor));
                }
                if wide {
                    trailing.push((Icon::Annotate, Panel::Annotations));
                    trailing.push((Icon::Attach, Panel::Attachments));
                }
                trailing.push((Icon::Star, Panel::Organizer));
                trailing.push((Icon::Message, Panel::Messages));
                let mut rx = full.right() - 4.0;
                for (icon, panel) in trailing {
                    if rx - 44.0 < x {
                        break;
                    }
                    let r = Rect::from_min_size(pos2(rx - 44.0, full.top()), vec2(44.0, MENUBAR_H));
                    self.menubar_button(ui, r, icon, panel);
                    rx -= 44.0;
                }
                // Clock and battery at the right of the middle (OpenSong action bar)
                if self.lib.settings.show_clock && rx - x > 260.0 {
                    let now_t = chrono::Local::now();
                    if self.battery_at.is_none_or(|t| t.elapsed().as_secs() > 60) {
                        self.battery = crate::ime::battery();
                        self.battery_at = Some(std::time::Instant::now());
                    }
                    let mut t = now_t.format("%H:%M").to_string();
                    if let Some(b) = self.battery {
                        t += &format!("  {b}%");
                    }
                    let col = if self.battery.is_some_and(|b| b <= 15) { Color32::from_rgb(0xFF, 0x70, 0x60) } else { MENUBAR_FG };
                    let g = ui.painter().layout_no_wrap(t, FontId::proportional(15.0), col);
                    let w = g.size().x;
                    ui.painter().galley(pos2(rx - 6.0 - w, full.center().y - g.size().y / 2.0), g, col);
                    rx -= w + 12.0;
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
                }
                // Middle: current song title when there is room
                // (centred on the whole bar, bold white, like the original)
                if rx - x > 140.0 {
                    if let Some(song) = self.current_song() {
                        let t = song::parse(&song.text).meta.title;
                        let mid = Rect::from_min_max(pos2(x + 8.0, full.top()), pos2(rx - 8.0, full.bottom()));
                        let size = if wide { 23.0 } else { 18.0 };
                        let tw = ui.painter().layout_no_wrap(t.clone(), FontId::proportional(size), Color32::WHITE).size().x;
                        let cx = (full.center().x - tw / 2.0).clamp(mid.left(), (mid.right() - tw).max(mid.left()));
                        bold_text(&ui.painter().with_clip_rect(mid), pos2(cx, mid.center().y), Align2::LEFT_CENTER, &t, size, Color32::WHITE);
                    }
                }
            });
    }

    /// Which view is in use: the sheet music of this song, one section at a time
    /// (stage), pages, or one long page that scrolls.
    fn view_icon(&self) -> Icon {
        if self.current_song().map(|s| Self::has_sheet(&s)).unwrap_or(false) {
            Icon::ViewSheet
        } else if self.s().stage_mode {
            Icon::ViewStage
        } else if self.s().page_mode {
            Icon::ViewPages
        } else {
            Icon::ViewScroll
        }
    }

    /// The small menu under the view button: scroll, pages, stage and (for a song with a
    /// PDF or image) sheet music.
    fn view_menu_popup(&mut self, ctx: &egui::Context) {
        let Some(btn) = self.view_menu else { return };
        let song = self.current_song();
        let has_sheet = song.as_ref().map(|s| s.files.iter().any(|f| matches!(f.kind, crate::sheet::FileKind::Pdf | crate::sheet::FileKind::Image))).unwrap_or(false);
        let current = self.view_icon();
        let mut choice = None;
        let area = egui::Area::new(Id::new("view_menu")).order(egui::Order::Foreground).fixed_pos(pos2(btn.left().min(safe_rect(ctx).right() - 360.0).max(safe_rect(ctx).left() + 4.0), btn.bottom() + 2.0)).show(ctx, |ui| {
            Frame::default().fill(Color32::from_rgb(0x24, 0x24, 0x24)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(6)).stroke(Stroke::new(1.0_f32, MENU_DARK_STROKE)).show(ui, |ui| {
                ui.set_width(340.0);
                ui.label(RichText::new(tr("Modo de visualização")).size(13.0).color(DARK_LABEL));
                let mut rows = vec![
                    (Icon::ViewScroll, tr("Rolar"), tr("A música numa página contínua")),
                    (Icon::ViewPages, tr("Páginas"), tr("Secções inteiras em páginas; deslize para virar")),
                    (Icon::ViewStage, tr("Palco"), tr("Uma secção de cada vez, em grande")),
                ];
                if has_sheet {
                    rows.push((Icon::ViewSheet, tr("Partitura"), tr("O PDF ou imagem desta música")));
                }
                for (icon, name, hint) in rows {
                    let (r, resp) = ui.allocate_exact_size(vec2(340.0, 52.0), Sense::click());
                    let sel = icon == current;
                    let lit = anim::hover(ui, &resp);
                    if sel || lit > 0.0 {
                        ui.painter().rect_filled(r, CornerRadius::same(6), if sel { Color32::from_rgba_unmultiplied(0x2D, 0xC6, 0xB4, 40) } else { anim::white(12.0 * lit) });
                    }
                    let col = if sel { APP_COLOR } else { Color32::WHITE };
                    draw_icon(ui.painter(), icon, pos2(r.left() + 24.0, r.center().y), col);
                    ui.painter().text(pos2(r.left() + 50.0, r.center().y - 9.0), Align2::LEFT_CENTER, name, FontId::proportional(17.0), col);
                    ui.painter().text(pos2(r.left() + 50.0, r.center().y + 11.0), Align2::LEFT_CENTER, hint, FontId::proportional(12.0), DARK_LABEL);
                    if resp.clicked() {
                        choice = Some(icon);
                    }
                }
            });
        });
        anim::pop(ctx, area.response.layer_id, vec2(0.0, -8.0));
        if let Some(icon) = choice {
            let id = self.current;
            let sheet = |app: &mut Self, on: bool| {
                if let Some(s) = id.and_then(|id| app.lib.song_mut(id)) {
                    s.sheet = on;
                }
            };
            match icon {
                Icon::ViewSheet => sheet(self, true),
                other => {
                    sheet(self, false);
                    let st = &mut self.lib.settings;
                    st.stage_mode = other == Icon::ViewStage;
                    if other != Icon::ViewStage {
                        st.page_mode = other == Icon::ViewPages;
                    }
                }
            }
            self.page = 0;
            self.dirty = true;
            self.view_menu = None;
        } else if area.response.clicked_elsewhere() && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| btn.contains(p))) {
            self.view_menu = None;
        }
    }

    /// The small menu under the magnifier: text size − / + with a slider and
    /// back to 100 %. The same setting as Style ▸ Text ▸ size.
    fn zoom_menu_popup(&mut self, ctx: &egui::Context) {
        let Some(btn) = self.zoom_menu else { return };
        // the open song's own size, else the general one
        let general = self.lib.settings.font_scale;
        let before = self.current_song().and_then(|s| s.zoom).unwrap_or(general);
        let mut scale = before;
        let area = egui::Area::new(Id::new("zoom_menu")).order(egui::Order::Foreground).fixed_pos(pos2(btn.left().min(safe_rect(ctx).right() - 320.0).max(safe_rect(ctx).left() + 4.0), btn.bottom() + 2.0)).show(ctx, |ui| {
            Frame::default().fill(Color32::from_rgb(0x24, 0x24, 0x24)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).stroke(Stroke::new(1.0_f32, MENU_DARK_STROKE)).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(tr("Tamanho do texto")).size(13.0).color(DARK_LABEL));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let b = |t: &str| egui::Button::new(RichText::new(t).size(24.0).color(Color32::WHITE)).fill(SEGMENTED_TRACK).min_size(vec2(56.0, 44.0));
                    if ui.add(b("A−")).clicked() {
                        scale = ((scale * 10.0).round() / 10.0 - 0.1).max(0.6);
                    }
                    ui.add_sized(vec2(160.0, 44.0), egui::Label::new(RichText::new(format!("{:.0}%", scale * 100.0)).size(22.0).color(APP_COLOR)));
                    if ui.add(b("A+")).clicked() {
                        scale = ((scale * 10.0).round() / 10.0 + 0.1).min(2.0);
                    }
                });
                ui.add_space(4.0);
                ui.spacing_mut().slider_width = 284.0;
                ui.add(egui::Slider::new(&mut scale, 0.6..=2.0).show_value(false));
                ui.add_space(4.0);
                if ui.add(egui::Button::new(RichText::new(tr("Repor 100%")).size(15.0).color(Color32::WHITE)).fill(SEGMENTED_TRACK).min_size(vec2(300.0, 36.0))).clicked() {
                    scale = 1.0;
                }
                ui.label(RichText::new(tr("Fica guardado só para esta música. Também pode juntar ou afastar dois dedos sobre ela.")).size(12.0).color(DARK_LABEL));
            });
        });
        anim::pop(ctx, area.response.layer_id, vec2(0.0, -8.0));
        if scale != before {
            self.set_song_zoom(scale);
        }
        if area.response.clicked_elsewhere() && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| btn.contains(p))) {
            self.zoom_menu = None;
        }
    }

    /// Keep a text size for the open song (saved with it); the general size
    /// stays for the other songs. Back at the general size, the song follows it again.
    fn set_song_zoom(&mut self, scale: f32) {
        let general = self.lib.settings.font_scale;
        let scale = scale.clamp(0.6, 2.0);
        if let Some(s) = self.current.and_then(|id| self.lib.song_mut(id)) {
            s.zoom = if (scale - general).abs() < 0.005 { None } else { Some(scale) };
            self.dirty = true;
        }
    }

    fn menubar_button(&mut self, ui: &mut Ui, r: Rect, icon: Icon, panel: Panel) {
        let mut resp = ui.interact(r, Id::new(("mb", icon as u8)), Sense::click());
        if panel == Panel::Editor {
            resp = resp.on_hover_text(tr("Editar música"));
        }
        let active = self.panel == Some(panel);
        {
            let lit = (14.0 * anim::hover(ui, &resp)).max(26.0 * anim::on(ui, resp.id.with("open"), active, anim::HOVER));
            if lit > 0.0 {
                ui.painter().rect_filled(r.shrink(5.0), CornerRadius::same(6), anim::white(lit));
            }
        }
        draw_icon(ui.painter(), icon, r.center(), if active { APP_COLOR } else { MENUBAR_FG });
        if resp.clicked() {
            if panel == Panel::Editor && !active {
                // the editor opens with the open song's text
                let c = self.current;
                self.begin_edit(c);
            } else {
                self.panel = if active { None } else { Some(panel) };
            }
            if safe_rect(ui.ctx()).width() < WIDE {
                self.songs_open = false;
            }
        }
    }

    // ------------------------------------------------------------ live bar

    fn live_bar(&mut self, ctx: &egui::Context, now: f64) {
        egui::TopBottomPanel::bottom("livebar")
            .exact_height(LIVEBAR_H)
            .frame(Frame::default().fill(MENUBAR_BG))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.painter().line_segment([full.left_top(), full.right_top()], Stroke::new(1.0_f32, MENU_DARK_STROKE));
                // left: previous / position / next
                let mut x = full.left() + 4.0;
                let prev = Rect::from_min_size(pos2(x, full.top()), vec2(40.0, LIVEBAR_H));
                if icon_text_button(ui, prev, "‹", 28.0, Id::new("lb_prev")).clicked() {
                    self.step_song(-1, now);
                }
                x += 40.0;
                match self.active_set.and_then(|i| self.lib.sets.get(i).map(|s| (i, s))) {
                    Some((si, set)) => {
                        // the set in use, by name, and the place in it; tap to see the set
                        let pos = format!("{}/{}", (self.set_pos + 1).min(set.songs.len()), set.songs.len());
                        let name = set.name.clone();
                        let pg = ui.painter().layout_no_wrap(pos, FontId::proportional(14.0), DARK_LABEL);
                        let ng = ui.painter().layout_no_wrap(name.clone(), FontId::proportional(14.0), APP_COLOR);
                        let max_w = (full.width() * 0.3).clamp(90.0, 260.0);
                        let w = (ng.size().x + 8.0 + pg.size().x + 12.0).clamp(44.0, max_w);
                        let r = Rect::from_min_size(pos2(x, full.top()), vec2(w, LIVEBAR_H));
                        let resp = ui.interact(r, Id::new("lb_set"), Sense::click()).on_hover_text(crate::tf!("Alinhamento em uso: {name}"));
                        {
                            let lit = anim::hover(ui, &resp);
                            if lit > 0.0 {
                                ui.painter().rect_filled(r.shrink2(vec2(0.0, 6.0)), CornerRadius::same(6), anim::white(14.0 * lit));
                            }
                        }
                        let name_room = (w - pg.size().x - 14.0).max(0.0);
                        let clip = ui.painter().with_clip_rect(Rect::from_min_size(pos2(x + 4.0, full.top()), vec2(name_room, LIVEBAR_H)));
                        let cy = full.center().y;
                        clip.galley(pos2(x + 4.0, cy - ng.size().y / 2.0), ng.clone(), APP_COLOR);
                        if ng.size().x > name_room {
                            // fade the cut end of a long name
                            let fade = Rect::from_min_max(pos2(x + 4.0 + name_room - 14.0, full.top()), pos2(x + 4.0 + name_room, full.bottom()));
                            ui.painter().rect_filled(fade, CornerRadius::ZERO, MENUBAR_BG.gamma_multiply(0.85));
                        }
                        let px = (x + 4.0 + ng.size().x.min(name_room) + 6.0).min(r.right() - pg.size().x - 4.0);
                        ui.painter().galley(pos2(px, cy - pg.size().y / 2.0), pg, DARK_LABEL);
                        if resp.clicked() {
                            self.songs_open = true;
                            self.songs_tab = 1;
                            self.set_view = Some(si);
                            self.panel = None;
                        }
                        x += w;
                    }
                    None => {
                        ui.painter().text(pos2(x + 22.0, full.center().y), Align2::CENTER_CENTER, tr("Bibl."), FontId::proportional(14.0), DARK_LABEL);
                        x += 44.0;
                    }
                }
                let next = Rect::from_min_size(pos2(x, full.top()), vec2(40.0, LIVEBAR_H));
                if icon_text_button(ui, next, "›", 28.0, Id::new("lb_next")).clicked() {
                    self.step_song(1, now);
                }
                x += 44.0;

                // right: metronome and autoscroll
                let mut rx = full.right() - 6.0;
                let mr = Rect::from_min_size(pos2(rx - 46.0, full.top()), vec2(46.0, LIVEBAR_H));
                let mresp = ui.interact(mr, Id::new("lb_metro"), Sense::click());
                let (beat, on) = self.metro_state(now).unwrap_or((0, false));
                let dot = if on {
                    if beat == 0 {
                        APP_COLOR
                    } else {
                        GRAY
                    }
                } else {
                    Color32::from_rgb(0x55, 0x55, 0x55)
                };
                ui.painter().circle_filled(pos2(mr.center().x, mr.center().y - 6.0), 6.0, dot);
                ui.painter().text(
                    pos2(mr.center().x, mr.center().y + 10.0),
                    Align2::CENTER_CENTER,
                    format!("{:.0}", self.metro.bpm),
                    FontId::proportional(11.0),
                    if self.metro.running { Color32::WHITE } else { DARK_LABEL },
                );
                if mresp.clicked() {
                    self.toggle_metronome(now);
                }
                rx -= 50.0;
                let ar = Rect::from_min_size(pos2(rx - 46.0, full.top()), vec2(46.0, LIVEBAR_H));
                let aresp = ui.interact(ar, Id::new("lb_auto"), Sense::click());
                let ac = if self.auto.running { APP_COLOR } else { Color32::WHITE };
                let c = ar.center();
                ui.painter().line_segment([pos2(c.x, c.y - 11.0), pos2(c.x, c.y + 3.0)], Stroke::new(2.0_f32, ac));
                ui.painter().add(Shape::convex_polygon(vec![pos2(c.x - 6.0, c.y + 1.0), pos2(c.x + 6.0, c.y + 1.0), pos2(c.x, c.y + 9.0)], ac, Stroke::NONE));
                if self.auto.running {
                    let p = self.auto.progress.clamp(0.0, 1.0);
                    let bar = Rect::from_min_size(pos2(ar.left() + 8.0, ar.bottom() - 7.0), vec2(30.0, 3.0));
                    ui.painter().rect_filled(bar, CornerRadius::same(1), Color32::from_gray(70));
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(30.0 * p, 3.0)), CornerRadius::same(1), APP_COLOR);
                }
                if aresp.clicked() {
                    if self.auto.running {
                        self.auto.running = false;
                    } else {
                        self.start_autoscroll(now, 0.0);
                    }
                }
                rx -= 50.0;

                // next song of the set (SongbookPro "Next song (Compact)"); tap to go
                if self.s().show_next_song && rx - x > 420.0 {
                    let next = self.active_set.and_then(|i| self.lib.sets.get(i)).and_then(|set| {
                        let id = *set.songs.get(self.set_pos + 1)?;
                        let s = self.lib.song(id)?;
                        let m = song::parse(&s.text).meta;
                        let shift = set.keys.get(&id).copied().unwrap_or(s.transpose);
                        let key = m.key.as_deref().map(|k| song::transpose_key(k, shift, self.lib.settings.enharmonic));
                        Some(match key {
                            Some(k) => format!("{} ({k})", m.title),
                            None => m.title,
                        })
                    });
                    let text = match next {
                        Some(t) => crate::tf!("A seguir: {t}"),
                        None if self.active_set.is_some() => tr("Última música").to_string(),
                        None => String::new(),
                    };
                    if !text.is_empty() {
                        let w = ((rx - x) * 0.4).min(260.0);
                        let r = Rect::from_min_max(pos2(rx - w, full.top()), pos2(rx - 6.0, full.bottom()));
                        let g = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(13.0), Color32::from_gray(190));
                        let clip = ui.painter().with_clip_rect(r);
                        clip.galley(pos2((r.right() - g.size().x).max(r.left()), r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                        if ui.interact(r, Id::new("lb_next_song"), Sense::click()).on_hover_text(text).clicked() {
                            self.step_song(1, now);
                        }
                        rx -= w;
                    }
                }

                // middle: section shortcuts
                let mid = Rect::from_min_max(pos2(x + 4.0, full.top() + 6.0), pos2(rx - 4.0, full.bottom() - 6.0));
                if mid.width() > 40.0 {
                    let mut child = ui.new_child(UiBuilder::new().max_rect(mid).layout(Layout::left_to_right(Align::Center)));
                    let paused = self.paused_set.filter(|_| self.active_set.is_none()).and_then(|(si, pos)| self.lib.sets.get(si).map(|s| (s.name.clone(), pos)));
                    let mut resume = false;
                    ScrollArea::horizontal().id_salt("lb_sections").show(&mut child, |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some((name, pos)) = &paused {
                            let b = egui::Button::new(RichText::new(crate::tf!("‹ Voltar a {name} (n.º {})", pos + 1)).size(13.0).color(Color32::BLACK))
                                .fill(APP_COLOR)
                                .min_size(vec2(34.0, 28.0));
                            resume = ui.add(b).clicked();
                        }
                        let secs = self.sections_y.clone();
                        for (i, (name, y, _)) in secs.iter().enumerate() {
                            let short = abbreviate_section(name);
                            let sel = self.selected_section == Some(i);
                            let b = egui::Button::new(RichText::new(short).size(13.0).color(if sel { Color32::BLACK } else { Color32::WHITE }))
                                .fill(if sel { APP_COLOR } else { SEGMENTED_TRACK })
                                .min_size(vec2(34.0, 28.0));
                            if ui.add(b).on_hover_text(name).clicked() {
                                self.selected_section = Some(i);
                                if !self.s().stage_mode {
                                    self.present_follow_section(i, 0);
                                }
                                // page view: show the page this section is on
                                if let Some(p) = self.page_starts.iter().rposition(|s| *s <= *y) {
                                    self.page = p;
                                }
                                self.glide_to((*y - 8.0).max(0.0));
                                self.auto.running = false;
                            }
                        }
                    });
                    if resume {
                        self.resume_set(now);
                    }
                }
            });
    }

    // ------------------------------------------------------------ floating buttons

    /// The four round buttons at the bottom right of the original's song
    /// view: connect, playback, metronome, autoscroll.
    fn floating_buttons(&mut self, ctx: &egui::Context, now: f64) {
        if self.drawing || self.songs_open {
            return;
        }
        let screen = safe_rect(ctx);
        let wide = screen.width() >= WIDE;
        let d = if wide { 60.0 } else { 50.0 };
        let gap = if wide { 12.0 } else { 10.0 };
        let bottom = screen.bottom() - if self.live_bar_visible() { LIVEBAR_H } else { 0.0 } - 20.0;
        let right = screen.right() - 20.0;
        let origin = pos2(right - 2.0 * d - gap, bottom - 2.0 * d - gap);
        let (beat, on) = self.metro_state(now).unwrap_or((0, false));
        egui::Area::new(Id::new("fab")).order(Order::Middle).fixed_pos(origin).show(ctx, |ui| {
            let cells = [(0, 0, 0u8), (1, 0, 1), (0, 1, 2), (1, 1, 3)];
            for (cx, cy, which) in cells {
                let c = pos2(origin.x + d / 2.0 + cx as f32 * (d + gap), origin.y + d / 2.0 + cy as f32 * (d + gap));
                let r = Rect::from_center_size(c, vec2(d, d));
                let resp = ui.interact(r, Id::new(("fab", which)), Sense::click());
                let active = match which {
                    1 => self.panel == Some(Panel::Playback),
                    2 => self.metro.running,
                    3 => self.auto.running,
                    _ => self.panel == Some(Panel::Share),
                };
                let mut fill = if active { APP_COLOR } else { ROUND_BTN };
                if which == 2 && on {
                    fill = if beat == 0 { APP_COLOR } else { lerp_color(ROUND_BTN, APP_COLOR, 0.5) };
                }
                let alpha = (215.0 + 30.0 * anim::hover(ui, &resp)) as u8;
                let fill = Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), alpha);
                let p = ui.painter();
                p.circle_filled(c, d / 2.0, fill);
                let fg = Color32::from_rgb(0xE6, 0xE6, 0xE6);
                let k = d / 60.0;
                match which {
                    0 => {
                        // connect (wifi waves)
                        p.circle_filled(pos2(c.x, c.y + 11.0 * k), 4.0 * k, fg);
                        for (i, rad) in [9.0_f32, 17.0, 25.0].iter().enumerate() {
                            if i == 0 {
                                continue;
                            }
                            let pts: Vec<egui::Pos2> = (0..=16)
                                .map(|t| {
                                    let a = std::f32::consts::PI * (1.25 + 0.5 * t as f32 / 16.0);
                                    pos2(c.x + rad * k * a.cos(), c.y + 11.0 * k + rad * k * a.sin())
                                })
                                .collect();
                            p.add(Shape::line(pts, Stroke::new(4.5 * k, fg)));
                        }
                    }
                    1 => {
                        let pts = vec![pos2(c.x - 7.0 * k, c.y - 13.0 * k), pos2(c.x + 12.0 * k, c.y), pos2(c.x - 7.0 * k, c.y + 13.0 * k)];
                        p.add(Shape::convex_polygon(pts, fg, Stroke::NONE));
                    }
                    2 => {
                        let st = Stroke::new(3.5 * k, fg);
                        let (t, bl, br) = (pos2(c.x, c.y - 16.0 * k), pos2(c.x - 13.0 * k, c.y + 14.0 * k), pos2(c.x + 13.0 * k, c.y + 14.0 * k));
                        p.line_segment([t, bl], st);
                        p.line_segment([t, br], st);
                        p.line_segment([bl, br], st);
                        p.line_segment([pos2(c.x - 3.0 * k, c.y + 9.0 * k), pos2(c.x + 10.0 * k, c.y - 10.0 * k)], st);
                    }
                    _ => {
                        let st = Stroke::new(6.0 * k, fg);
                        p.line_segment([pos2(c.x, c.y - 16.0 * k), pos2(c.x, c.y + 12.0 * k)], st);
                        p.line_segment([pos2(c.x - 13.0 * k, c.y), pos2(c.x, c.y + 14.0 * k)], st);
                        p.line_segment([pos2(c.x + 13.0 * k, c.y), pos2(c.x, c.y + 14.0 * k)], st);
                    }
                }
                let tip = [tr("Ligar à banda / partilhar"), tr("Faixas de acompanhamento"), tr("Metrónomo"), if self.s().stage_mode && !self.drawing { tr("Secção seguinte") } else if self.page_mode_on() { tr("Página seguinte") } else { tr("Rolagem automática") }][which as usize];
                if resp.on_hover_text(tip).clicked() {
                    match which {
                        0 => self.panel = if self.panel == Some(Panel::Share) { None } else { Some(Panel::Share) },
                        1 => self.panel = if self.panel == Some(Panel::Playback) { None } else { Some(Panel::Playback) },
                        2 => self.toggle_metronome(now),
                        _ if self.page_mode_on() => self.turn_page(1, now),
                        _ => {
                            if self.auto.running {
                                self.auto.running = false;
                            } else {
                                self.start_autoscroll(now, 0.0);
                            }
                        }
                    }
                }
            }
        });
    }

    /// The bottom bar (set position, section shortcuts) only shows while a
    /// set is being played or the user turned it on.
    fn live_bar_visible(&self) -> bool {
        !self.full_screen && (self.active_set.is_some() || self.paused_set.is_some() || self.s().show_live_bar)
    }

    /// Swipe left/right on the page to go to the next/previous song.
    fn swipe(&mut self, ctx: &egui::Context, page: Rect, now: f64) {
        if self.drawing || self.songs_open || self.panel.is_some() {
            self.swipe_origin = None;
            return;
        }
        let (pressed, released, origin, pos) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_released(), i.pointer.press_origin(), i.pointer.latest_pos()));
        if pressed {
            self.swipe_origin = origin.filter(|o| page.contains(*o));
            self.swipe_last = self.swipe_origin;
        }
        // On touch the position is already gone in the frame the finger
        // lifts, so keep the last one seen.
        if pos.is_some() && self.swipe_origin.is_some() {
            self.swipe_last = pos;
        }
        if released {
            if let (Some(o), Some(p)) = (self.swipe_origin.take(), pos.or(self.swipe_last.take())) {
                let (dx, dy) = (p.x - o.x, p.y - o.y);
                if dx.abs() > 140.0 && dy.abs() < dx.abs() * 0.4 {
                    if self.page_mode_on() {
                        self.turn_page(if dx < 0.0 { 1 } else { -1 }, now);
                    } else {
                        self.step_song(if dx < 0.0 { 1 } else { -1 }, now);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ viewer

    fn viewer(&mut self, ctx: &egui::Context, now: f64) {
        let low = self.s().low_light;
        let page_bg = if low { Color32::BLACK } else { PAGE_BG };
        egui::CentralPanel::default().frame(Frame::default().fill(page_bg)).show(ctx, |ui| {
            let Some(song) = self.current_song() else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(tr("Nenhuma música selecionada\nToque em \"Músicas\" para escolher")).color(EMPTY_TEXT).size(18.0));
                });
                return;
            };
            self.sheet.active = false;
            if Self::has_sheet(&song) && !self.drawing {
                self.sheet_view(ui, &song, now);
                return;
            }
            let parsed = song::parse(&song.text);
            let parsed = if self.s().follow_flow { song::apply_flow(&parsed).unwrap_or(parsed) } else { parsed };
            if self.s().stage_mode && !self.drawing {
                self.stage_view(ui, &song, &parsed, now);
                return;
            }
            if self.page_mode_on() {
                self.page_view(ui, &song, &parsed, now);
                return;
            }
            let mut sa = ScrollArea::vertical().id_salt("viewer").auto_shrink([false, false]).drag_to_scroll(!self.drawing);
            if let Some(target) = self.scroll_to {
                // a finger, the wheel or autoscroll takes over
                let taken = self.auto.running || ctx.input(|i| i.smooth_scroll_delta.y != 0.0 || i.pointer.is_decidedly_dragging());
                if taken {
                    self.scroll_to = None;
                } else {
                    if self.set_scroll.is_none() {
                        let target = target.clamp(0.0, (self.content_h - self.view_h).max(0.0));
                        let y = anim::approach(self.scroll_offset, target, ctx.input(|i| i.stable_dt), anim::SCROLL_RATE);
                        self.set_scroll = Some(y);
                        if y == target {
                            self.scroll_to = None;
                        }
                    }
                    ctx.request_repaint();
                }
            }
            if let Some(y) = self.set_scroll.take() {
                let max = (self.content_h - self.view_h).max(0.0);
                sa = sa.vertical_scroll_offset(y.clamp(0.0, max));
            }
            let out = sa.show(ui, |ui| {
                let avail = ui.available_width();
                let wide = avail >= WIDE;
                let margin = if wide { 36.0 } else { 18.0 };
                let content_w = (avail - margin * 2.0).min(900.0);
                let left = ui.max_rect().left() + (avail - content_w) / 2.0;
                let top = ui.max_rect().top();
                let SongLayout { ops, height, sections, diagrams, key_rect, .. } = self.layout_song(ui, &song, &parsed, content_w, 1.0);
                let sense = if self.drawing { Sense::click_and_drag() } else { Sense::click() };
                let (rect, resp) = ui.allocate_exact_size(vec2(avail, height + 80.0), sense);
                let painter = ui.painter_at(rect);
                let origin = pos2(left, top);
                if let Some(i) = self.selected_section {
                    if let Some((_, y0, y1)) = sections.get(i) {
                        let bar = Rect::from_min_max(pos2(left - 12.0, origin.y + y0), pos2(left - 7.0, origin.y + y1));
                        painter.rect_filled(bar, CornerRadius::same(2), section_color());
                    }
                }
                let seen = painter.clip_rect();
                for op in ops {
                    let (y0, y1) = op.span();
                    if origin.y + y0 <= seen.bottom() && origin.y + y1 >= seen.top() {
                        op.paint(&painter, origin.to_vec2());
                    }
                }
                let fg = if low { Color32::from_gray(225) } else { Color32::from_gray(30) };
                let inst = self.s().diagram_instrument;
                for (r, n) in &diagrams {
                    extras::draw_diagram(&painter, r.translate(origin.to_vec2()), n, inst, fg, APP_COLOR);
                }
                self.paint_strokes(&painter, &song, origin);
                self.handle_pen(&resp, origin);
                // the key in the header: touch it to change the key
                if let Some(kr) = key_rect.filter(|_| !self.drawing) {
                    self.key_hotspot(ui, kr.translate(origin.to_vec2()).expand(6.0));
                }
                if resp.clicked() && !self.drawing {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let ly = p.y - origin.y;
                        let hit = sections.iter().position(|(_, y0, y1)| ly >= *y0 && ly <= *y1);
                        let rel = (ly - self.scroll_offset) / self.view_h.max(1.0);
                        if let Some(i) = hit.filter(|_| p.x < left + content_w * 0.5) {
                            self.selected_section = Some(i);
                            // OpenSong hybrid: a tapped section goes to the projector
                            self.present_follow_section(i, 0);
                        } else if rel < 0.25 {
                            self.glide_by(-self.view_h * self.s().scroll_percentage);
                        } else if rel > 0.75 {
                            self.glide_by(self.view_h * self.s().scroll_percentage);
                        } else {
                            self.full_screen = !self.full_screen;
                        }
                    }
                }
                sections
            });
            self.sections_y = out.inner;
            self.swipe(ctx, out.inner_rect, now);
            self.scroll_offset = out.state.offset.y;
            self.content_h = out.content_size.y;
            self.view_h = out.inner_rect.height();

            // autoscroll: linear over the song's duration
            if self.auto.running && self.auto.page.is_some() {
                self.auto.running = false; // it was turning pages: the view changed
            }
            if self.auto.running {
                self.auto.long = true;
                let t = (now - self.auto.start) as f32 - self.auto.delay;
                let max = (self.content_h - self.view_h).max(0.0);
                self.auto.progress = if max > 0.0 { self.scroll_offset / max } else { 0.0 };
                if t >= 0.0 && max > 0.0 {
                    let speed = max / self.auto.duration.max(1) as f32;
                    let y = self.auto.from + speed * t;
                    if y >= max {
                        self.auto.running = false;
                        self.set_scroll = Some(max);
                    } else {
                        self.set_scroll = Some(y);
                    }
                } else if max <= 0.0 && t >= 0.0 {
                    self.auto.running = false;
                }
                ctx.request_repaint();
            }
        });
    }

    /// Page view (or stage mode, whose pages are sections) is on, and not
    /// while drawing, which needs the long page.
    fn page_mode_on(&self) -> bool {
        (self.s().page_mode || self.s().stage_mode) && !self.drawing
    }

    /// Go one page forward or back; past the last/first page, to the
    /// next/previous song.
    fn turn_page(&mut self, dir: i32, now: f64) {
        if self.sheet.active {
            self.sheet_turn(dir, now);
            return;
        }
        if dir > 0 {
            if self.page + 1 < self.page_count {
                self.page += 1;
            } else {
                self.step_song(1, now);
            }
        } else if self.page > 0 {
            self.page -= 1;
        } else {
            let before = self.current;
            self.page = usize::MAX;
            self.step_song(-1, now);
            if self.current == before {
                self.page = 0;
            }
        }
    }

    /// SongbookPro-style pages: sections fill columns of the screen's height
    /// (never cut in two unless taller than a column), columns make pages.
    fn page_view(&mut self, ui: &mut Ui, song: &Song, parsed: &Parsed, now: f64) {
        let full = ui.max_rect();
        let wide = full.width() >= WIDE;
        let margin = if wide { 36.0 } else { 16.0 };
        let gap = 40.0;
        let footer = 30.0;
        let area = Rect::from_min_max(pos2(full.left() + margin, full.top() + 8.0), pos2(full.right() - margin, full.bottom() - footer));
        let ncols = crate::pages::column_count(self.s().page_columns, area.width(), area.height());
        let col_w = ((area.width() - gap * (ncols as f32 - 1.0)) / ncols as f32).min(900.0);
        let col_h = area.height();
        // "Fit to one page": the largest text size (down to 45 %) that needs one page
        let mut mul = 1.0;
        if self.s().fit_page {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (song.text.as_str(), song.zoom.map(f32::to_bits), col_w as i32, col_h as i32, ncols, serde_json::to_string(self.s()).unwrap_or_default()).hash(&mut h);
            let key = h.finish();
            mul = match self.fit_cache {
                Some((k, m)) if k == key => m,
                _ => {
                    let pages_at = |m: f32| -> usize {
                        let l = self.layout_song(ui, song, parsed, col_w, m);
                        let starts: Vec<f32> = l.sections.iter().map(|s| s.1 - 4.0).collect();
                        crate::pages::columns(&crate::pages::blocks(&starts, l.height), &l.rows, col_h).len().div_ceil(ncols)
                    };
                    let m = if pages_at(1.0) <= 1 {
                        1.0
                    } else {
                        let (mut lo, mut hi) = (0.45_f32, 1.0_f32);
                        for _ in 0..7 {
                            let mid = (lo + hi) / 2.0;
                            if pages_at(mid) <= 1 {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        lo
                    };
                    self.fit_cache = Some((key, m));
                    m
                }
            };
        }
        let l = self.layout_song(ui, song, parsed, col_w, mul);
        let starts: Vec<f32> = l.sections.iter().map(|s| s.1 - 4.0).collect();
        let cols = crate::pages::columns(&crate::pages::blocks(&starts, l.height), &l.rows, col_h);
        let pages = cols.len().div_ceil(ncols).max(1);
        self.page_count = pages;
        self.page_starts = cols.iter().step_by(ncols).map(|c| c.y0).collect();
        self.page = self.page.min(pages - 1);
        self.sections_y = l.sections.clone();

        let resp = ui.interact(full, Id::new("page_view"), Sense::click());
        let painter = ui.painter_at(full);
        let total_w = col_w * ncols as f32 + gap * (ncols as f32 - 1.0);
        let x0 = area.left() + (area.width() - total_w) / 2.0;
        let low = self.s().low_light;
        let fg = if low { Color32::from_gray(225) } else { Color32::from_gray(30) };
        let inst = self.s().diagram_instrument;
        let mut key_spot: Option<Rect> = None;
        // the page, and beside it the one leaving or the one the finger is pulling in
        let w = full.width();
        let mut draws: Vec<(usize, f32, f32)> = Vec::new();
        match self.page_turn_anim(ui.ctx(), w, now) {
            Some((t, dir, Some(from))) => {
                draws.push((self.page, w * dir * (1.0 - t), 1.0));
                draws.push((from, -w * dir * t, 1.0));
            }
            Some((t, dir, None)) => draws.push((self.page, w * 0.25 * dir * (1.0 - t), t)),
            None => {
                let dx = self.page_drag(ui.ctx());
                draws.push((self.page, dx, 1.0));
                if dx < 0.0 && self.page + 1 < pages {
                    draws.push((self.page + 1, dx + w, 1.0));
                } else if dx > 0.0 && self.page > 0 {
                    draws.push((self.page - 1, dx - w, 1.0));
                }
            }
        }
        for (pg, dx, alpha) in draws {
            for (k, col) in cols.iter().skip(pg * ncols).take(ncols).enumerate() {
                let cx = x0 + dx + k as f32 * (col_w + gap);
                let rect = Rect::from_min_size(pos2(cx, area.top()), vec2(col_w, col.y1 - col.y0));
                // a little room for the bold offset and chord boxes
                let mut clip = painter.with_clip_rect(rect.expand2(vec2(6.0, 0.0)).intersect(full));
                clip.multiply_opacity(alpha);
                let off = vec2(cx, area.top() - col.y0);
                for op in &l.ops {
                    let y = match op {
                        Op::Text { pos, .. } | Op::Galley { pos, .. } => pos.y,
                        Op::Rect { rect, .. } => rect.top(),
                    };
                    if y >= col.y0 - 1.0 && y < col.y1 {
                        op.clone().paint(&clip, off);
                    }
                }
                for (r, n) in &l.diagrams {
                    if r.top() >= col.y0 - 1.0 && r.top() < col.y1 {
                        extras::draw_diagram(&clip, r.translate(off), n, inst, fg, APP_COLOR);
                    }
                }
                if let Some(kr) = l.key_rect.filter(|r| dx == 0.0 && r.top() >= col.y0 - 1.0 && r.top() < col.y1) {
                    key_spot = Some(kr.translate(off).expand(6.0));
                }
                self.paint_strokes(&clip, song, pos2(off.x, off.y));
                if k > 0 {
                    let lx = cx - gap / 2.0;
                    painter.line_segment([pos2(lx, area.top() + 10.0), pos2(lx, area.bottom() - 10.0)], Stroke::new(1.0_f32, Color32::from_black_alpha(if low { 0 } else { 30 })));
                }
            }
        }
        // page number and dots
        if pages > 1 {
            let y = full.bottom() - footer / 2.0;
            let col = if low { Color32::from_gray(150) } else { Color32::from_gray(110) };
            painter.text(pos2(full.center().x, y), Align2::CENTER_CENTER, format!("{} / {}", self.page + 1, pages), FontId::proportional(14.0), col);
            let n = pages.min(12);
            for i in 0..n {
                let c = if i == self.page { APP_COLOR } else { col.gamma_multiply(0.5) };
                painter.circle_filled(pos2(full.center().x + 34.0 + i as f32 * 12.0, y), 3.5, c);
            }
        }
        // MobileSheets "Show semi-transparent arrows for page turns"
        if self.s().page_arrows && pages > 1 {
            let c = if low { Color32::from_white_alpha(40) } else { Color32::from_black_alpha(38) };
            let y = full.center().y;
            let st = Stroke::new(5.0_f32, c);
            if self.page > 0 {
                let x = full.left() + 14.0;
                painter.line_segment([pos2(x + 12.0, y - 24.0), pos2(x, y)], st);
                painter.line_segment([pos2(x, y), pos2(x + 12.0, y + 24.0)], st);
            }
            if self.page + 1 < pages {
                let x = full.right() - 14.0;
                painter.line_segment([pos2(x - 12.0, y - 24.0), pos2(x, y)], st);
                painter.line_segment([pos2(x, y), pos2(x - 12.0, y + 24.0)], st);
            }
        }
        if let Some(kr) = key_spot {
            self.key_hotspot(ui, kr);
        }
        // taps: left third back, right third forward, middle full screen
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let rel = (p.x - full.left()) / full.width().max(1.0);
                if rel < 0.3 {
                    self.turn_page(-1, now);
                } else if rel > 0.7 {
                    self.turn_page(1, now);
                } else {
                    self.full_screen = !self.full_screen;
                }
            }
        }
        self.swipe(ui.ctx(), full, now);
        let share = match (self.page_starts.get(self.page), self.page_starts.get(self.page + 1)) {
            (Some(a), Some(b)) => (b - a) / l.height.max(1.0),
            _ => 1.0 / pages as f32,
        };
        self.auto_pages(ui.ctx(), share, now);
    }

    /// The key written in the song's header can be touched: it opens a small
    /// box with the twelve keys, and the chart changes key at once.
    fn key_hotspot(&mut self, ui: &mut Ui, r: Rect) {
        let resp = ui.interact(r, Id::new("song-key"), Sense::click()).on_hover_text(tr("Mudar o tom"));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            self.key_pick = if self.key_pick.is_some() { None } else { Some(pos2(r.right(), r.bottom() + 4.0)) };
        }
    }

    /// The box of keys under the key in the header, while it is open.
    fn key_popup(&mut self, ctx: &egui::Context) {
        let Some(at) = self.key_pick else { return };
        if self.current.is_none() {
            self.key_pick = None;
            return;
        }
        let w = 300.0_f32.min(ctx.screen_rect().width() - 16.0);
        let area = egui::Area::new(Id::new("song-key-box")).order(egui::Order::Foreground).fixed_pos(pos2(at.x - w, at.y)).constrain(true).show(ctx, |ui| {
            Frame::popup(ui.style()).fill(MENU_DARK_BG).inner_margin(egui::Margin::same(12)).corner_radius(CornerRadius::same(10)).show(ui, |ui| {
                ui.set_width(w - 24.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Tom")).size(16.0).strong().color(Color32::WHITE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr("Fechar")).clicked() {
                            self.key_pick = None;
                        }
                    });
                });
                self.key_choice(ui);
            });
        });
        anim::pop(ctx, area.response.layer_id, vec2(0.0, -8.0));
        // touching anywhere else closes it
        if area.response.clicked_elsewhere() {
            let on_key = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| ctx.read_response(Id::new("song-key")).is_some_and(|r| r.rect.contains(p)));
            if !on_key {
                self.key_pick = None;
            }
        }
    }

    /// Lay the chart out for `width` points: paint operations, total height
    /// and the y-range of every section.
    fn layout_song(&self, ui: &Ui, song: &Song, parsed: &Parsed, width: f32, mul: f32) -> SongLayout {
        let s = self.s();
        let low = s.low_light;
        let text_col = if low { Color32::from_rgb(0xF0, 0xF0, 0xF0) } else { Color32::from_rgb(0x10, 0x10, 0x10) };
        let sub_col = if low { Color32::from_gray(170) } else { Color32::from_gray(95) };
        // Default look (as in the original): bold black chord on a teal box.
        let chord_box = s.chord_color == 0 && !low;
        let chord_col = if chord_box {
            Color32::BLACK
        } else if low && s.chord_color == 0 {
            APP_COLOR
        } else {
            CHORD_COLORS[s.chord_color.min(5)].1
        };
        let fam = if s.monospace { FontFamily::Monospace } else { FontFamily::Proportional };
        let sc = song.zoom.unwrap_or(s.font_scale) * mul;
        let mut rows_y: Vec<f32> = Vec::new();
        let lyric_f = FontId::new(21.0 * sc, fam.clone());
        let chord_f = FontId::new(20.0 * sc, fam.clone());
        let label_f = FontId::new(21.0 * sc, fam.clone());
        let opts = self.chord_opts(song, &parsed.meta);
        let (shift, capo_used) = self.display_shift(song, &parsed.meta);
        let measure = |t: &str, f: &FontId| -> f32 { ui.fonts(|fs| fs.layout_no_wrap(t.to_string(), f.clone(), Color32::WHITE).size().x) };
        let lyric_h = ui.fonts(|fs| fs.row_height(&lyric_f));
        let chord_h = ui.fonts(|fs| fs.row_height(&chord_f)) + if chord_box { 6.0 } else { 0.0 };
        let mut ops: Vec<Op> = Vec::new();
        let mut y = 20.0;

        // Header: title and artist on the left; key and tempo/time on the
        // right ("Key of F" / "135 BPM in 4/4" in the original).
        let m = &parsed.meta;
        let mut right: Vec<String> = Vec::new();
        let mut parts: Vec<String> = Vec::new();
        if s.show_metadata {
            if let Some(k) = &m.key {
                let sounding = song::transpose_key(k, shift + if s.capo_modulates_down { capo_used } else { -capo_used }, s.enharmonic);
                let sounding = if s.chord_style == song::ChordStyle::Solfege { song::solfege(&sounding) } else { sounding };
                right.push(crate::tf!("Tom de {sounding}"));
            }
            if capo_used > 0 {
                match &m.key {
                    Some(k) => right.push(crate::tf!("Capo {capo_used} (formas em {})", song::transpose_key(k, shift, s.enharmonic))),
                    None => right.push(crate::tf!("Capo {capo_used}")),
                }
            } else if let Some(c) = m.capo.filter(|c| *c > 0) {
                right.push(crate::tf!("Capo {c}"));
            }
            match (m.tempo, m.time) {
                (Some(t), Some((a, b))) => right.push(crate::tf!("{t:.0} BPM em {a}/{b}")),
                (Some(t), None) => right.push(format!("{t:.0} BPM")),
                (None, Some((a, b))) => right.push(format!("{a}/{b}")),
                _ => {}
            }
            if let Some(d) = m.duration {
                parts.push(crate::tf!("Duração {}", song::format_duration(d)));
            }
        }
        let meta_f = FontId::new(21.0 * sc, fam.clone());
        let meta_h = ui.fonts(|fs| fs.row_height(&meta_f));
        let mut right_w: f32 = 0.0;
        let mut key_rect = None;
        for (i, line) in right.iter().enumerate() {
            let w = measure(line, &meta_f);
            right_w = right_w.max(w);
            let at = pos2(width - w, y + 4.0 + i as f32 * meta_h);
            // the key is the first line when the song has one
            if i == 0 && m.key.is_some() {
                key_rect = Some(Rect::from_min_size(at, vec2(w, meta_h)));
                ops.push(Op::Rect { rect: Rect::from_min_size(pos2(at.x, at.y + meta_h - 2.0), vec2(w, 1.5)), color: APP_COLOR });
            }
            ops.push(Op::text(at, line, meta_f.clone(), text_col));
        }
        let right_bottom = y + 4.0 + right.len() as f32 * meta_h;
        let title_w = if right.is_empty() { width } else { (width - right_w - 24.0).max(width * 0.45) };
        let title_f = FontId::new(34.0 * sc, fam.clone());
        let g = ui.fonts(|fs| fs.layout(m.title.clone(), title_f.clone(), text_col, title_w));
        let th = g.size().y;
        ops.push(Op::Galley { pos: pos2(0.0, y), galley: g, color: text_col, bold: true });
        y += th + 2.0;
        if !m.artist.is_empty() {
            let f = FontId::new(21.0 * sc, fam.clone());
            let g = ui.fonts(|fs| fs.layout(m.artist.clone(), f.clone(), text_col, title_w));
            let h = g.size().y;
            ops.push(Op::Galley { pos: pos2(0.0, y), galley: g, color: text_col, bold: false });
            y += h + 2.0;
        }
        if !parts.is_empty() {
            let f = FontId::new(15.0 * sc, fam.clone());
            let g = ui.fonts(|fs| fs.layout(parts.join("   ·   "), f.clone(), sub_col, title_w));
            let h = g.size().y;
            ops.push(Op::Galley { pos: pos2(0.0, y), galley: g, color: sub_col, bold: false });
            y += h;
        }
        y = y.max(right_bottom);
        y += 10.0;
        y += 14.0;
        if s.show_notes && !song.notes.trim().is_empty() {
            let f = FontId::new(16.0 * sc, FontFamily::Proportional);
            let note_w = width.min(420.0);
            let g = ui.fonts(|fs| fs.layout(song.notes.clone(), f, Color32::from_rgb(0x3A, 0x32, 0x00), note_w - 24.0));
            let h = g.size().y + 20.0;
            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(0.0, y), vec2(note_w, h)), color: Color32::from_rgb(0xFF, 0xF1, 0x76) });
            ops.push(Op::Galley { pos: pos2(12.0, y + 10.0), galley: g, color: Color32::BLACK, bold: false });
            y += h + 16.0;
        }
        // chord diagrams strip
        let mut diagrams: Vec<(Rect, String)> = Vec::new();
        if s.show_diagrams_bar {
            let size = extras::diagram_size(s.diagram_instrument);
            let (mut x, mut row_y) = (0.0, y);
            for n in self.display_chords(song, parsed) {
                if x > 0.0 && x + size.x > width {
                    x = 0.0;
                    row_y += size.y + 12.0;
                }
                diagrams.push((Rect::from_min_size(pos2(x, row_y), size), n));
                x += size.x + 14.0;
            }
            if !diagrams.is_empty() {
                y = row_y + size.y + 18.0;
            }
        }

        let mut sections: Vec<(String, f32, f32)> = Vec::new();
        let mut breaks: Vec<f32> = Vec::new();
        let gap = 0.3 * chord_f.size;
        let inline = s.chord_position == ChordPosition::Inline;
        let (lyrics_only, chords_only) = (s.show_mode == 1, s.show_mode == 2);
        // open section tint: (index in ops, top, colour)
        let mut tint: Option<(usize, f32, Color32)> = None;
        let close_tint = |ops: &mut Vec<Op>, tint: &mut Option<(usize, f32, Color32)>, bottom: f32| {
            if let Some((i, top, c)) = tint.take() {
                if bottom > top {
                    ops.insert(i, Op::Rect { rect: Rect::from_min_max(pos2(-10.0, top - 4.0), pos2(width + 6.0, bottom)), color: c });
                }
            }
        };
        for block in &parsed.blocks {
            match block {
                Block::Blank => {
                    breaks.push(y);
                    y += lyric_h * 0.6
                }
                Block::Section(name) => {
                    if let Some(last) = sections.last_mut() {
                        last.2 = y - 4.0;
                    }
                    close_tint(&mut ops, &mut tint, y - 2.0);
                    if s.section_colors {
                        if let Some(c) = section_tint(name, low) {
                            tint = Some((ops.len(), y + 4.0, c));
                        }
                    }
                    y += 4.0;
                    sections.push((name.clone(), y, y));
                    let shown = if name.ends_with(':') { name.clone() } else { format!("{name}:") };
                    ops.push(Op::Text { pos: pos2(0.0, y), text: shown, font: label_f.clone(), color: text_col, bold: true, italic: false });
                    y += ui.fonts(|fs| fs.row_height(&label_f)) + 4.0;
                }
                Block::Comment(c) => {
                    rows_y.push(y);
                    ops.push(Op::Text { pos: pos2(0.0, y), text: c.clone(), font: lyric_f.clone(), color: sub_col, bold: false, italic: true });
                    y += lyric_h * s.line_spacing;
                }
                Block::Tab(_) if lyrics_only => {}
                Block::Tab(tab) if s.show_tabs && !chords_only => {
                    // each piece stays whole when the page turns
                    let letter = |size: f32| measure("----------", &FontId::monospace(size)) / 10.0;
                    let fits = (width / letter(16.0 * sc) * 16.0 * sc / tab.columns().max(1) as f32).min(16.0 * sc);
                    let size = fits.max(11.5 * sc);
                    let (f, col_w) = (FontId::monospace(size), letter(size));
                    let row_h = ui.fonts(|fs| fs.row_height(&f));
                    if shift != 0 {
                        // (the frets are the ones of the chart as it was written)
                        let f = FontId::new(13.0 * sc, fam.clone());
                        let h = ui.fonts(|fs| fs.row_height(&f));
                        ops.push(Op::Text { pos: pos2(0.0, y), text: tr("Tablatura no tom original").into(), font: f, color: sub_col, bold: false, italic: true });
                        y += h + 2.0;
                    }
                    for piece in tab.pieces((width / col_w) as usize) {
                        rows_y.push(y);
                        let mut end = f32::MIN;
                        for (at, c) in &piece.chords {
                            let c = song::render_chord(c, &opts);
                            let cw = measure(&c, &chord_f);
                            let x = (*at as f32 * col_w).max(end);
                            if chord_box {
                                ops.push(Op::Rect { rect: Rect::from_min_size(pos2(x - 3.0, y), vec2(cw + 6.0, chord_h - 2.0)), color: CHORD_BOX });
                            }
                            ops.push(Op::Text { pos: pos2(x, if chord_box { y + 2.0 } else { y }), text: c, font: chord_f.clone(), color: chord_col, bold: true, italic: false });
                            end = x + cw + gap + 6.0;
                        }
                        if !piece.chords.is_empty() {
                            y += chord_h + 2.0;
                        }
                        for l in &piece.lines {
                            ops.push(Op::Text { pos: pos2(0.0, y), text: l.clone(), font: f.clone(), color: text_col, bold: false, italic: false });
                            y += row_h;
                        }
                        y += lyric_h * 0.35;
                    }
                }
                Block::Line(_) | Block::Tab(_) if chords_only || matches!(block, Block::Tab(_)) => {
                    // chords only: the line's chords side by side, no words
                    // (repeat counts and bar lines stay beside them)
                    let chord = |c: &String| (song::render_chord(c, &opts), true);
                    let chords: Vec<(String, bool)> = match block {
                        Block::Line(l) => {
                            let marks = l.only_marks();
                            l.segs.iter().flat_map(|(c, t)| c.as_ref().map(chord).into_iter().chain(t.split_whitespace().filter(move |_| marks).map(|w| (w.to_string(), false)))).collect()
                        }
                        Block::Tab(t) => t.chords.iter().map(|(_, c)| chord(c)).collect(),
                        _ => Vec::new(),
                    };
                    if chords.is_empty() {
                        continue;
                    }
                    rows_y.push(y);
                    let mut x = 0.0;
                    for (c, is_chord) in chords {
                        let chord_box = chord_box && is_chord;
                        let cw = measure(&c, &chord_f);
                        if x > 0.0 && x + cw > width {
                            x = 0.0;
                            y += chord_h + 6.0;
                        }
                        if chord_box {
                            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(x - 3.0, y), vec2(cw + 6.0, chord_h - 2.0)), color: CHORD_BOX });
                        }
                        ops.push(Op::Text { pos: pos2(x, if chord_box { y + 2.0 } else { y }), text: c, font: chord_f.clone(), color: if is_chord { chord_col } else { sub_col }, bold: is_chord, italic: false });
                        x += cw + chord_f.size * 1.4;
                    }
                    y += chord_h + 8.0;
                }
                Block::Line(line) if lyrics_only && line.only_marks() => {}
                Block::Line(line) => {
                    // "x2" and bar lines sit beside the chords, not under them
                    let marks = line.only_marks();
                    let inline = inline || marks;
                    let fmt = &line.fmt;
                    let lcol = if fmt.instruction { sub_col } else { fmt.color.as_deref().and_then(named_color).unwrap_or(text_col) };
                    // unbreakable tokens (a word, even when a chord sits inside it)
                    let mut tokens: Vec<Vec<(Option<String>, String)>> = Vec::new();
                    for (chord, text) in &line.segs {
                        let chord_txt = if lyrics_only { None } else { chord.as_ref().map(|c| song::render_chord(c, &opts)) };
                        let pieces = split_words(text);
                        for (pi, piece) in pieces.iter().enumerate() {
                            let ch = if pi == 0 { chord_txt.clone() } else { None };
                            let start_new = match tokens.last().and_then(|t| t.last()) {
                                None => true,
                                Some((_, t)) => t.ends_with(char::is_whitespace),
                            };
                            if start_new || piece.starts_with(char::is_whitespace) {
                                tokens.push(vec![(ch, piece.clone())]);
                            } else {
                                tokens.last_mut().unwrap().push((ch, piece.clone()));
                            }
                        }
                    }
                    // flow into rows
                    let mut rows: Vec<Vec<(f32, Option<String>, String, f32)>> = vec![Vec::new()];
                    let mut x = 0.0;
                    for tok in tokens {
                        let mut parts = Vec::new();
                        let mut w = 0.0;
                        for (ch, t) in tok {
                            let tw = measure(&t, &lyric_f);
                            let cw = ch.as_ref().map(|c| measure(c, &chord_f)).unwrap_or(0.0);
                            let adv = if ch.is_none() {
                                tw
                            } else if inline && !(marks && t.trim().is_empty()) {
                                cw + 6.0 + tw + if marks { gap } else { 0.0 }
                            } else {
                                tw.max(cw + gap + if chord_box { 6.0 } else { 0.0 })
                            };
                            parts.push((w, ch, t, adv));
                            w += adv;
                        }
                        // the space after a word may hang over the edge
                        let tail = |t: &str| measure(t, &lyric_f) - measure(t.trim_end(), &lyric_f);
                        if w > width && w - parts.last().map_or(0.0, |p| tail(&p.2)) > width {
                            // one word wider than the screen (a link, "hallelu-u-u-u…"):
                            // broken between its chords, and inside when that is not enough
                            for (_, mut ch, t, mut adv) in parts {
                                let mut rest = t.as_str();
                                loop {
                                    let over = adv - tail(rest) > width;
                                    let cut = if over { fit_chars(rest, width, |s| measure(s, &lyric_f)) } else { rest.len() };
                                    let (part, next) = rest.split_at(cut);
                                    let a = if next.is_empty() { adv } else { measure(part, &lyric_f) };
                                    if x > 0.0 && x + a - tail(part) > width {
                                        rows.push(Vec::new());
                                        x = 0.0;
                                    }
                                    rows.last_mut().unwrap().push((x, ch.take(), part.to_string(), a));
                                    x += a;
                                    if next.is_empty() {
                                        break;
                                    }
                                    rest = next;
                                    adv = measure(rest, &lyric_f);
                                }
                            }
                            continue;
                        }
                        if x > 0.0 && x + w > width {
                            rows.push(Vec::new());
                            x = 0.0;
                        }
                        for (dx, ch, t, adv) in parts {
                            rows.last_mut().unwrap().push((x + dx, ch, t, adv));
                        }
                        x += w;
                    }
                    for row in rows {
                        if row.is_empty() {
                            continue;
                        }
                        rows_y.push(y);
                        let has_chord = !inline && row.iter().any(|p| p.1.is_some());
                        let has_text = row.iter().any(|p| !p.2.trim().is_empty());
                        let ly = y + if has_chord { chord_h } else { 0.0 };
                        if let Some(hl) = fmt.highlight.as_deref().and_then(named_color) {
                            let end = row.last().map(|p| p.0 + p.3).unwrap_or(0.0);
                            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(-4.0, ly - 1.0), vec2(end + 8.0, lyric_h + 2.0)), color: hl.gamma_multiply(0.55) });
                        }
                        for (px, ch, t, _) in &row {
                            let mut tx = *px;
                            if let Some(c) = ch {
                                let cw = measure(c, &chord_f);
                                let cy = if inline { ly + (lyric_h - chord_h) * 0.5 } else { y };
                                if chord_box {
                                    ops.push(Op::Rect { rect: Rect::from_min_size(pos2(*px - 3.0, cy), vec2(cw + 6.0, chord_h - 2.0)), color: CHORD_BOX });
                                }
                                let ty = if chord_box { cy + 2.0 } else { cy };
                                ops.push(Op::Text { pos: pos2(*px, ty), text: c.clone(), font: chord_f.clone(), color: chord_col, bold: true, italic: false });
                                if inline {
                                    tx += cw + 6.0;
                                }
                            }
                            if !t.is_empty() {
                                ops.push(Op::Text { pos: pos2(tx, ly), text: t.clone(), font: lyric_f.clone(), color: lcol, bold: fmt.bold, italic: fmt.italic || fmt.instruction });
                            }
                        }
                        let body_h = if has_text || inline { lyric_h * s.line_spacing } else { 2.0 };
                        y = ly + body_h + 2.0;
                    }
                }
                Block::Tab(_) => {}
            }
        }
        if let Some(last) = sections.last_mut() {
            last.2 = y;
        }
        close_tint(&mut ops, &mut tint, y);
        SongLayout { ops, height: y + 20.0, sections, diagrams, key_rect, rows: rows_y, breaks }
    }

    // ------------------------------------------------------------ songs menu

    fn songs_menu(&mut self, ctx: &egui::Context, now: f64) {
        let screen = safe_rect(ctx);
        let wide = screen.width() >= WIDE;
        let rect = if wide {
            let w = (screen.width() - 16.0).min(860.0);
            let h = (screen.height() - MENUBAR_H - 16.0).min(720.0);
            Rect::from_min_size(pos2(screen.left() + 8.0, screen.top() + MENUBAR_H + 8.0), vec2(w, h))
        } else {
            screen
        };
        let mut close = false;
        let head_h = 56.0;
        let foot_h = if wide { 56.0 } else { 0.0 };
        let menu = egui::Area::new(Id::new("songs_menu")).order(Order::Foreground).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(rect);
            let cr = if wide { 12 } else { 0 };
            ui.painter().rect_filled(rect, CornerRadius::same(cr), MENU_DARK_BG);
            if wide {
                // little arrow pointing at the "Songs" button, like the original popover
                let ax = rect.left() + 34.0;
                ui.painter().add(Shape::convex_polygon(
                    vec![pos2(ax - 12.0, rect.top()), pos2(ax + 12.0, rect.top()), pos2(ax, rect.top() - 11.0)],
                    PANE_HEADER_BG,
                    Stroke::NONE,
                ));
            }
            let (left, right) = if wide {
                let half = (rect.width() / 2.0).round();
                (Some(Rect::from_min_size(rect.min, vec2(half, rect.height()))), Rect::from_min_max(pos2(rect.left() + half, rect.top()), rect.max))
            } else {
                (None, rect)
            };

            // ---- left pane: Browse (collections and sets)
            if let Some(l) = left {
                let hr = Rect::from_min_size(l.min, vec2(l.width(), head_h));
                ui.painter().rect_filled(hr, CornerRadius { nw: cr, ne: 0, sw: 0, se: 0 }, PANE_HEADER_BG);
                bold_text(ui.painter(), hr.center(), Align2::CENTER_CENTER, tr("Explorar"), 19.0, Color32::WHITE);
                let fr = Rect::from_min_max(pos2(l.left(), l.bottom() - foot_h), l.max);
                ui.painter().rect_filled(fr, CornerRadius { nw: 0, ne: 0, sw: cr, se: 0 }, PANE_HEADER_BG);
                let gear = Rect::from_min_size(fr.min, vec2(56.0, foot_h));
                if ui.interact(gear, Id::new("browse_gear"), Sense::click()).clicked() {
                    self.panel = Some(Panel::Utilities);
                }
                draw_icon(ui.painter(), Icon::Settings, gear.center(), Color32::WHITE);
                let mid = Rect::from_min_max(pos2(fr.left() + 60.0, fr.top()), pos2(fr.right() - 60.0, fr.bottom()));
                if text_button(ui, mid, tr("Gerir biblioteca"), Color32::WHITE, Id::new("browse_manage")).clicked() {
                    self.panel = Some(Panel::Restore);
                }
                let imp = Rect::from_min_size(pos2(fr.right() - 56.0, fr.top()), vec2(56.0, foot_h));
                draw_import(ui.painter(), imp.center(), Color32::WHITE);
                if ui.interact(imp, Id::new("browse_import"), Sense::click()).on_hover_text(tr("Importar")).clicked() {
                    self.panel = Some(Panel::Import);
                    self.import_text.clear();
                }
                let body = Rect::from_min_max(pos2(l.left(), hr.bottom()), pos2(l.right(), fr.top()));
                ui.painter().rect_filled(body, CornerRadius::ZERO, LIST_HEADER);
                let mut child = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
                child.set_clip_rect(body);
                child.spacing_mut().item_spacing.y = 0.0;
                let total = self.lib.songs.len();
                let favs = self.lib.songs.iter().filter(|s| s.favorite).count();
                let mut pick: Option<(usize, Option<usize>)> = None;
                let mut recent = false;
                let mut random = false;
                ScrollArea::vertical().id_salt("browse").auto_shrink([false, false]).show(&mut child, |ui| {
                    list_header(ui, tr("Coleções"));
                    if browse_row(ui, tr("Todas as músicas"), Some(total), self.songs_tab == 0).clicked() {
                        pick = Some((0, None));
                    }
                    if browse_row(ui, tr("Favoritas"), Some(favs), self.songs_tab == 2).clicked() {
                        pick = Some((2, None));
                    }
                    if browse_row(ui, tr("Recentes"), None, self.lib_filter == Some(LibFilter::Recent)).clicked() {
                        recent = true;
                    }
                    if browse_row(ui, tr("Etiquetas, estrelas, artistas, tons"), None, self.songs_tab == 4).clicked() {
                        pick = Some((4, None));
                    }
                    list_header(ui, tr("Pastas (bandas)"));
                    for i in self.lib.set_order(true) {
                        let set = &self.lib.sets[i];
                        let sel = self.set_view == Some(i);
                        if browse_row(ui, &set.name, Some(set.songs.len()), sel).clicked() {
                            pick = Some((3, Some(i)));
                        }
                    }
                    if browse_row(ui, tr("+ Nova pasta"), None, self.songs_tab == 3 && self.set_view.is_none()).clicked() {
                        pick = Some((3, None));
                    }
                    list_header(ui, tr("Alinhamentos"));
                    for i in self.lib.set_order(false) {
                        let set = &self.lib.sets[i];
                        if set.parent.is_some() {
                            continue;
                        }
                        let sel = self.set_view == Some(i);
                        if browse_row(ui, &set.name, Some(set.songs.len()), sel).clicked() {
                            pick = Some((1, Some(i)));
                        }
                    }
                    if browse_row(ui, tr("Todos os alinhamentos"), None, self.songs_tab == 1 && self.set_view.is_none()).clicked() {
                        pick = Some((1, None));
                    }
                    list_header(ui, tr("Ferramentas"));
                    if browse_row(ui, tr("Histórico de atuações"), None, false).clicked() {
                        self.panel = Some(Panel::History);
                    }
                    if browse_row(ui, tr("Reciclagem"), Some(self.lib.trash.len()), false).clicked() {
                        self.panel = Some(Panel::Trash);
                    }
                    if browse_row(ui, tr("Importar da internet"), None, false).clicked() {
                        self.panel = Some(Panel::WebImport);
                    }
                    if browse_row(ui, tr("Mais tocadas (relatório CCLI)"), None, false).clicked() {
                        self.panel = Some(Panel::Usage);
                    }
                    if browse_row(ui, tr("Procurar e substituir"), None, false).clicked() {
                        self.panel = Some(Panel::Replace);
                    }
                    if browse_row(ui, tr("Música ao calhas"), None, false).clicked() {
                        random = true;
                    }
                });
                if recent {
                    pick = Some((0, None));
                }
                if random {
                    self.random_song(now);
                }
                if let Some((tab, view)) = pick {
                    self.songs_tab = tab;
                    self.set_view = view;
                    self.set_pick = false;
                    self.set_search.clear();
                    self.lib_filter = if recent { Some(LibFilter::Recent) } else { None };
                }
                ui.painter().line_segment([pos2(l.right(), l.top()), pos2(l.right(), l.bottom())], Stroke::new(1.0_f32, MENU_DARK_STROKE));
            }

            // ---- right pane (whole sheet on a phone)
            let hr = Rect::from_min_size(right.min, vec2(right.width(), head_h));
            ui.painter().rect_filled(hr, CornerRadius { nw: if wide { 0 } else { cr }, ne: cr, sw: 0, se: 0 }, PANE_HEADER_BG);
            let title = match (self.songs_tab, self.set_view) {
                (1 | 3, Some(i)) => self.lib.sets.get(i).map(|s| s.name.clone()).unwrap_or_default(),
                (1, None) => tr("Alinhamentos").to_string(),
                (3, None) => tr("Pastas").to_string(),
                (2, _) => tr("Favoritas").to_string(),
                (4, _) => tr("Grupos").to_string(),
                (0, _) if self.lib_filter.is_some() => self.lib_filter.as_ref().map(|f| f.title()).unwrap_or_default(),
                _ => if wide { tr("Todas as músicas").to_string() } else { tr("Músicas").to_string() },
            };
            let tg = ui.painter().layout_no_wrap(title.clone(), FontId::proportional(19.0), Color32::WHITE);
            let tw = tg.size().x.min(hr.width() - 180.0);
            let tclip = Rect::from_center_size(hr.center(), vec2(tw + 4.0, head_h));
            bold_text(&ui.painter().with_clip_rect(tclip), pos2(hr.center().x - tw / 2.0, hr.center().y), Align2::LEFT_CENTER, &title, 19.0, Color32::WHITE);
            let done = Rect::from_min_size(pos2(hr.right() - 84.0, hr.top()), vec2(80.0, head_h));
            if text_button(ui, done, "OK", APP_COLOR, Id::new("songs_done")).clicked() {
                close = true;
            }
            if !wide {
                let addr = Rect::from_min_size(pos2(hr.left() + 4.0, hr.top()), vec2(50.0, head_h));
                if icon_text_button(ui, addr, "+", 28.0, Id::new("songs_add")).clicked() {
                    self.panel = Some(Panel::Import);
                    self.import_text.clear();
                    close = true;
                }
            }
            let fr = Rect::from_min_max(pos2(right.left(), right.bottom() - foot_h), right.max);
            if wide {
                ui.painter().rect_filled(fr, CornerRadius { nw: 0, ne: 0, sw: 0, se: cr }, PANE_HEADER_BG);
                let count = match (self.songs_tab, self.set_view) {
                    (1 | 3, Some(i)) => self.lib.sets.get(i).map(|s| s.songs.len()).unwrap_or(0),
                    (1, None) => self.lib.sets.iter().filter(|s| !s.folder).count(),
                    (3, None) => self.lib.sets.iter().filter(|s| s.folder).count(),
                    (2, _) => self.lib.songs.iter().filter(|s| s.favorite).count(),
                    (4, _) => self.lib.groups().artists.len(),
                    _ => self.lib.songs.len(),
                };
                let what = match (self.songs_tab, self.set_view) {
                    (1, None) => tr("alinhamentos"),
                    (3, None) => tr("pastas"),
                    (4, _) => tr("artistas"),
                    _ => tr("músicas"),
                };
                ui.painter().text(fr.center(), Align2::CENTER_CENTER, format!("{count} {what}"), FontId::proportional(16.0), Color32::WHITE);
                let add = Rect::from_min_size(pos2(fr.right() - 56.0, fr.top()), vec2(56.0, foot_h));
                if icon_text_button(ui, add, "+", 28.0, Id::new("songs_add")).on_hover_text(tr("Nova música")).clicked() {
                    self.panel = Some(Panel::Import);
                    self.import_text.clear();
                }
            }
            let body = Rect::from_min_max(pos2(right.left(), hr.bottom()), pos2(right.right(), fr.top()));
            let mut child = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
            child.set_clip_rect(body);
            let ui = &mut child;
            if !wide {
                ui.add_space(8.0);
                // tabs: Todas, Favoritas, Pastas, Alinhamentos, Grupos
                let mut tab = match self.songs_tab {
                    1 => 3,
                    2 => 1,
                    3 => 2,
                    4 => 4,
                    _ => 0,
                };
                let inner = body.shrink2(vec2(12.0, 0.0));
                let mut seg = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
                segmented(&mut seg, &[tr("Todas"), tr("Favor."), tr("Pastas"), tr("Alinh."), tr("Grupos")], &mut tab, inner.width());
                let used = seg.min_rect().height();
                ui.add_space(used + 6.0);
                let t = [0, 2, 3, 1, 4][tab.min(4)];
                if t != self.songs_tab {
                    self.songs_tab = t;
                    self.set_view = None;
                    self.lib_filter = None;
                }
            }
            if self.songs_tab == 1 || self.songs_tab == 3 {
                ui.add_space(8.0);
                let r = ui.available_rect_before_wrap().shrink2(vec2(10.0, 0.0));
                let mut inner = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
                let folders = self.songs_tab == 3;
                self.sets_list(&mut inner, now, wide, &mut close, folders);
            } else if self.songs_tab == 4 {
                self.groups_list(ui);
            } else {
                let fav_only = self.songs_tab == 2;
                self.library_list(ui, now, wide, &mut close, fav_only);
            }
        });
        anim::pop(ctx, menu.response.layer_id, if wide { vec2(0.0, -12.0) } else { vec2(0.0, 40.0) });
        if close {
            self.songs_open = false;
        }
    }

    /// Library grouped by artist, key, tag and stars; a tap shows only
    /// those songs (MobileSheets library tabs, SongbookPro tags).
    fn groups_list(&mut self, ui: &mut Ui) {
        let g = self.lib.groups();
        let mut pick: Option<LibFilter> = None;
        ui.add_space(8.0);
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;
        let empty = |ui: &mut Ui, msg: &str| {
            Frame::NONE.inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| ui.label(RichText::new(msg).color(LIST_SUB)));
        };
        ScrollArea::vertical().id_salt("groups").auto_shrink([false, false]).show(ui, |ui| {
            list_header(ui, tr("Etiquetas"));
            for (t, n) in &g.tags {
                if browse_row(ui, t, Some(*n), false).clicked() {
                    pick = Some(LibFilter::Tag(t.clone()));
                }
            }
            if g.untagged > 0 && browse_row(ui, tr("Sem etiquetas"), Some(g.untagged), false).clicked() {
                pick = Some(LibFilter::NoTags);
            }
            if g.tags.is_empty() {
                empty(ui, tr("Dê etiquetas às músicas no botão da estrela (ex.: Louvor, Casamento, Lenta)."));
            }
            list_header(ui, tr("Classificação"));
            for n in (1..=5u8).rev() {
                if g.stars[n as usize] > 0 && browse_row(ui, &crate::tf!("{} ou mais", "★".repeat(n as usize)), Some(g.stars[n as usize]), false).clicked() {
                    pick = Some(LibFilter::Stars(n));
                }
            }
            if g.stars[1] == 0 {
                empty(ui, tr("Ainda nenhuma música tem estrelas."));
            }
            list_header(ui, tr("Artistas"));
            for (a, n) in &g.artists {
                if browse_row(ui, a, Some(*n), false).clicked() {
                    pick = Some(LibFilter::Artist(a.clone()));
                }
            }
            if g.artists.is_empty() {
                empty(ui, tr("Nenhuma música tem artista."));
            }
            list_header(ui, tr("Tons"));
            for (k, n) in &g.keys {
                if browse_row(ui, &crate::tf!("Tom de {k}"), Some(*n), false).clicked() {
                    pick = Some(LibFilter::Key(k.clone()));
                }
            }
            if g.keys.is_empty() {
                empty(ui, tr("Nenhuma música tem tom."));
            }
            ui.add_space(20.0);
        });
        if let Some(f) = pick {
            self.lib_filter = Some(f);
            self.songs_tab = 0;
            self.search.clear();
        }
    }

    /// Songs that pass the current group filter, in list order.
    fn filtered_ids(&self, filter: &Option<LibFilter>, items: Vec<(u64, Meta, bool)>) -> Vec<(u64, Meta, bool)> {
        let rating = |id: u64| self.lib.song(id).map(|s| s.rating).unwrap_or(0);
        let recent: Vec<u64> = {
            let mut v = Vec::new();
            for h in self.lib.history.iter().rev() {
                if !v.contains(&h.song) {
                    v.push(h.song);
                }
                if v.len() >= 30 {
                    break;
                }
            }
            v
        };
        let mut out: Vec<(u64, Meta, bool)> = items
            .into_iter()
            .filter(|(id, m, _)| match filter {
                Some(LibFilter::Artist(a)) => m.artist.trim().to_lowercase() == a.to_lowercase(),
                Some(LibFilter::Key(k)) => m.key.as_deref().map(str::trim) == Some(k.as_str()),
                Some(LibFilter::Tag(t)) => m.tags.iter().any(|x| x.eq_ignore_ascii_case(t)),
                Some(LibFilter::NoTags) => m.tags.is_empty(),
                Some(LibFilter::Stars(n)) => rating(*id) >= *n,
                Some(LibFilter::Recent) => recent.contains(id),
                None => true,
            })
            .collect();
        if matches!(filter, Some(LibFilter::Recent)) {
            out.sort_by_key(|(id, _, _)| recent.iter().position(|x| x == id).unwrap_or(usize::MAX));
        }
        out
    }

    fn library_list(&mut self, ui: &mut Ui, now: f64, wide: bool, close: &mut bool, fav_only: bool) {
        ui.add_space(8.0);
        if let Some(f) = self.lib_filter.clone() {
            let what = f.label();
            let mut back = false;
            let mut make_set = false;
            Frame::NONE.inner_margin(Margin::symmetric(10, 0)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    back = ui.button(tr("‹ Grupos")).clicked();
                    ui.label(RichText::new(what).color(DARK_LABEL));
                    if ui.button(tr("× Ver todas")).clicked() {
                        self.lib_filter = None;
                    }
                    // MobileSheets "Create Setlist from Songs"
                    make_set = ui.button(tr("+ Alinhamento com estas")).clicked();
                });
            });
            if back {
                self.lib_filter = None;
                self.songs_tab = 4;
                return;
            }
            if make_set {
                let ids: Vec<u64> = self.filtered_ids(&Some(f.clone()), self.sorted_ids()).into_iter().map(|x| x.0).collect();
                let mut set = SongSet::new(f.title());
                set.songs = ids;
                self.lib.sets.push(set);
                self.songs_tab = 1;
                self.set_view = Some(self.lib.sets.len() - 1);
                self.lib_filter = None;
                self.dirty = true;
                self.toast(tr("Alinhamento criado — arraste para mudar a ordem"), now);
                return;
            }
            ui.add_space(6.0);
        }
        let filter = self.lib_filter.clone();
        let sr = ui.available_rect_before_wrap().shrink2(vec2(10.0, 0.0));
        let mut sui = ui.new_child(UiBuilder::new().max_rect(sr).layout(Layout::top_down(Align::Min)));
        search_field(&mut sui, &mut self.search, tr("Pesquisar músicas"));
        sui.label(RichText::new(more_options_hint()).size(12.0).color(DARK_LABEL));
        let sh = sui.min_rect().height();
        ui.add_space(sh + 8.0);
        let q = self.search.trim().to_lowercase();
        let texts: std::collections::HashMap<u64, String> = if q.is_empty() { Default::default() } else { self.lib.songs.iter().map(|s| (s.id, s.text.to_lowercase())).collect() };
        let items: Vec<(u64, Meta, bool)> = self
            .filtered_ids(&filter, self.sorted_ids())
            .into_iter()
            .filter(|(_, _, fav)| !fav_only || *fav)
            .filter(|(id, m, _)| {
                q.is_empty() || m.title.to_lowercase().contains(&q) || m.artist.to_lowercase().contains(&q) || texts.get(id).map(|t| t.contains(&q)).unwrap_or(false)
            })
            .collect();
        let list_bg = ui.available_rect_before_wrap();
        ui.painter().rect_filled(list_bg, CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;
        let show_index = items.len() >= self.s().min_rows_for_index && self.s().sort_by == SortBy::Title;
        let mut open: Option<u64> = None;
        let mut action: Option<(u64, u8, usize)> = None;
        let set_names: Vec<(String, bool)> = self.lib.sets.iter().map(|s| (s.name.clone(), s.folder)).collect();
        ScrollArea::vertical().id_salt("lib_list").auto_shrink([false, false]).show(ui, |ui| {
            let mut last_letter = None;
            for (id, m, fav) in &items {
                if show_index {
                    let l = self.lib.sort_title(&m.title).chars().next().map(|c| c.to_uppercase().next().unwrap_or(c));
                    if l != last_letter {
                        last_letter = l;
                        list_header(ui, &l.map(|c| c.to_string()).unwrap_or_default());
                    }
                }
                let sel = self.current == Some(*id);
                let resp = song_row(ui, &m.title, &m.artist, m.key.as_deref(), *fav, sel, None);
                if resp.clicked() {
                    open = Some(*id);
                }
                resp.context_menu(|ui| {
                    if ui.button(tr("Editar")).clicked() {
                        action = Some((*id, 0, 0));
                        ui.close_menu();
                    }
                    if ui.button(if *fav { tr("Remover dos favoritos") } else { tr("Adicionar aos favoritos") }).clicked() {
                        action = Some((*id, 1, 0));
                        ui.close_menu();
                    }
                    for (label, want_folder) in [(tr("Adicionar à pasta"), true), (tr("Adicionar ao alinhamento"), false)] {
                        ui.menu_button(label, |ui| {
                            let mut any = false;
                            for (si, (name, folder)) in set_names.iter().enumerate() {
                                if *folder == want_folder {
                                    any = true;
                                    if ui.button(name).clicked() {
                                        action = Some((*id, 2, si));
                                        ui.close_menu();
                                    }
                                }
                            }
                            if !any {
                                ui.label(if want_folder { tr("Ainda não há pastas") } else { tr("Ainda não há alinhamentos") });
                            }
                        });
                    }
                    if ui.button(tr("Duplicar")).clicked() {
                        action = Some((*id, 4, 0));
                        ui.close_menu();
                    }
                    if ui.button(RichText::new(tr("Apagar")).color(Color32::from_rgb(0xFF, 0x5A, 0x50))).clicked() {
                        action = Some((*id, 3, 0));
                        ui.close_menu();
                    }
                });
            }
            if items.is_empty() {
                ui.add_space(30.0);
                let msg = if fav_only { tr("Ainda não há favoritas") } else { tr("Sem resultados") };
                ui.vertical_centered(|ui| ui.label(RichText::new(msg).color(LIST_SUB)));
            }
            ui.add_space(14.0);
            Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| {
                ui.label(RichText::new(tr("Toque sem largar (ou clique com o botão direito) numa música para editar, marcar como favorita, pôr numa pasta ou alinhamento, ou apagar.")).size(12.0).color(LIST_SUB));
            });
            ui.add_space(20.0);
        });
        if let Some(id) = open {
            self.pause_set();
            self.open_song(id, now);
            if !wide {
                *close = true;
            }
        }
        if let Some((id, a, si)) = action {
            match a {
                0 => {
                    self.begin_edit(Some(id));
                    *close = !wide;
                }
                1 => {
                    if let Some(s) = self.lib.song_mut(id) {
                        s.favorite = !s.favorite;
                    }
                    self.dirty = true;
                }
                2 => {
                    if let Some(set) = self.lib.sets.get_mut(si) {
                        if set.folder && set.songs.contains(&id) {
                            let n = set.name.clone();
                            self.toast(crate::tf!("Já está em \"{n}\""), now);
                            return;
                        }
                        set.songs.push(id);
                        let n = set.name.clone();
                        self.dirty = true;
                        self.toast(crate::tf!("Adicionada a \"{n}\""), now);
                    }
                }
                4 => {
                    if self.lib.duplicate_song(id).is_some() {
                        self.dirty = true;
                        self.toast(tr("Cópia criada"), now);
                    }
                }
                _ => self.panel = Some(Panel::ConfirmDelete(id)),
            }
        }
    }

    /// Sets (folders = false) or folders (true): the list, or one of them open.
    fn sets_list(&mut self, ui: &mut Ui, now: f64, wide: bool, close: &mut bool, folders: bool) {
        if let Some(si) = self.set_view {
            if si >= self.lib.sets.len() {
                self.set_view = None;
                return;
            }
            self.set_detail(ui, si, now, wide, close);
            return;
        }
        ui.horizontal(|ui| {
            let hint = if folders { tr("Nova pasta (ex.: nome da banda)") } else { tr("Nome do novo alinhamento") };
            ui.add(egui::TextEdit::singleline(&mut self.new_set_name).hint_text(hint).desired_width(ui.available_width() - 80.0));
            if ui.button(tr("Criar")).clicked() {
                let n = self.lib.sets.iter().filter(|s| s.folder == folders).count() + 1;
                let name = if self.new_set_name.trim().is_empty() {
                    if folders { crate::tf!("Pasta {n}") } else { crate::tf!("Alinhamento {n}") }
                } else {
                    self.new_set_name.trim().to_string()
                };
                self.lib.sets.push(if folders { SongSet::new_folder(name) } else { SongSet::new(name) });
                self.set_view = Some(self.lib.sets.len() - 1);
                self.set_pick = folders;
                self.set_search.clear();
                self.new_set_name.clear();
                self.dirty = true;
            }
        });
        ui.add_space(4.0);
        let mut view = None;
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().id_salt(if folders { "folders" } else { "sets" }).auto_shrink([false, false]).show(ui, |ui| {
            let mut any = false;
            for i in self.lib.set_order(folders) {
                let set = &self.lib.sets[i];
                any = true;
                let active = self.active_set == Some(i);
                let (secs, _) = self.lib.set_duration(i);
                let mut sub = String::new();
                if set.pinned {
                    sub += tr("Fixado · ");
                }
                if !set.date.trim().is_empty() {
                    sub += &format!("{} · ", set.date.trim());
                }
                if let Some(p) = &set.parent {
                    sub += &format!("{p} · ");
                }
                sub += &crate::tf!("{} músicas", set.songs.len());
                if secs > 0 {
                    sub += &format!(" · {}", song::format_duration(secs));
                }
                if song_row(ui, &set.name, &sub, None, false, active, None).clicked() {
                    view = Some(i);
                }
            }
            if !any {
                ui.add_space(20.0);
                let msg = if folders {
                    tr("Ainda não há pastas. Crie uma por banda: junte as músicas dela pela ordem que quiser e toque-as logo como alinhamento.")
                } else {
                    tr("Ainda não há alinhamentos.")
                };
                Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| ui.label(RichText::new(msg).color(LIST_SUB)));
            }
        });
        if view.is_some() {
            self.set_view = view;
            self.set_pick = false;
            self.set_search.clear();
        }
    }

    /// Pin, date, notes, copy and share of a set (SongbookPro "Pin set",
    /// set date, "Set Notes", "Share Set"; MobileSheets group "Copy").
    fn set_extras(&mut self, ui: &mut Ui, si: usize, now: f64) {
        let folder = self.lib.sets[si].folder;
        let mut dup = false;
        let mut copy = false;
        let mut save = false;
        let mut pack = false;
        // closed by default so the songs stay in view; a summary shows date and notes
        let (date, notes) = (self.lib.sets[si].date.trim().to_string(), self.lib.sets[si].notes.trim().replace('\n', " "));
        let mut head = if folder { tr("Notas e partilha").to_string() } else { tr("Data, notas e partilha").to_string() };
        if !date.is_empty() || !notes.is_empty() {
            let short: String = notes.chars().take(40).collect();
            let more = if notes.chars().count() > 40 { "…" } else { "" };
            head = [date, format!("{short}{more}")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        }
        egui::CollapsingHeader::new(RichText::new(head).size(13.0)).id_salt(("set_extras", si)).default_open(false).show(ui, |ui| {
            let set = &mut self.lib.sets[si];
            let mut changed = ui.checkbox(&mut set.pinned, tr("Fixar no topo da lista")).changed();
            if !folder {
                ui.horizontal(|ui| {
                    ui.label(tr("Data"));
                    changed |= ui.add(egui::TextEdit::singleline(&mut set.date).hint_text(tr("AAAA-MM-DD")).desired_width(110.0)).changed();
                    if ui.button(tr("Hoje")).clicked() {
                        let (y, m, d, _, _) = library::civil(library::unix_now());
                        set.date = format!("{y:04}-{m:02}-{d:02}");
                        changed = true;
                    }
                    if !set.date.is_empty() && ui.button("×").clicked() {
                        set.date.clear();
                        changed = true;
                    }
                });
            }
            changed |= ui
                .add(egui::TextEdit::multiline(&mut set.notes).hint_text(tr("Notas (ex.: hora de chegada, quem leva o quê)")).desired_rows(2).desired_width(f32::INFINITY))
                .changed();
            if changed {
                self.dirty = true;
            }
            ui.horizontal_wrapped(|ui| {
                copy = ui.button(tr("Copiar lista")).clicked();
                save = ui.button(tr("Guardar lista (.txt)")).clicked();
                pack = ui.button(tr("Enviar pacote (com as músicas)")).on_hover_text(tr("Um ficheiro .palco com o alinhamento e as letras, para abrir noutro aparelho")).clicked();
                dup = ui.button(if folder { tr("Duplicar pasta") } else { tr("Duplicar alinhamento") }).clicked();
            });
        });
        if copy {
            ui.ctx().copy_text(self.lib.set_overview(si));
            self.toast(tr("Lista copiada — cole numa mensagem"), now);
        }
        if save {
            let text = self.lib.set_overview(si);
            let name = format!("{}.txt", library::safe_file_name(&self.lib.sets[si].name));
            self.save_text_as(&name, &text, "text/plain", now);
        }
        if pack {
            self.save_bundle(si, now);
        }
        if dup {
            if let Some(i) = self.lib.duplicate_set(si) {
                self.set_view = Some(i);
                self.dirty = true;
                self.toast(tr("Cópia criada"), now);
            }
        }
    }

    /// One set or folder: play it, add songs (only from its folder for a
    /// band's set), search in it, drag rows into a new order.
    fn set_detail(&mut self, ui: &mut Ui, si: usize, now: f64, wide: bool, close: &mut bool) {
        let set = self.lib.sets[si].clone();
        let what = if set.folder { tr("pasta") } else { tr("alinhamento") };
        let parent_idx = set.parent.as_ref().and_then(|p| self.lib.sets.iter().position(|s| s.folder && &s.name == p));
        let back = match (&set.parent, set.folder) {
            (Some(p), _) if parent_idx.is_some() => format!("‹ {p}"),
            (_, true) => tr("‹ Pastas").to_string(),
            _ => tr("‹ Alinhamentos").to_string(),
        };
        if ui.button(back).clicked() {
            if let Some(pi) = parent_idx {
                self.songs_tab = 3;
                self.set_view = Some(pi);
            } else {
                self.set_view = None;
            }
            self.set_pick = false;
            self.set_search.clear();
            return;
        }
        let mut name = set.name.clone();
        if ui.add(egui::TextEdit::singleline(&mut name).font(FontId::proportional(18.0)).desired_width(f32::INFINITY)).changed() {
            self.lib.rename_set(si, name);
            self.dirty = true;
        }
        if !self.set_pick {
            self.set_extras(ui, si, now);
        }
        let set = self.lib.sets[si].clone();
        let pool_name = set.parent.clone().filter(|_| parent_idx.is_some());
        ui.horizontal_wrapped(|ui| {
            let play = if set.folder { tr("▶ Tocar por esta ordem") } else { tr("▶ Usar alinhamento") };
            if ui.add(egui::Button::new(RichText::new(play).color(Color32::BLACK)).fill(APP_COLOR)).clicked() && !set.songs.is_empty() {
                self.active_set = Some(si);
                self.paused_set = None;
                self.set_pos = 0;
                self.open_song(set.songs[0], now);
                if !wide {
                    *close = true;
                }
            }
            let add = if self.set_pick { tr("Concluído") } else { tr("+ Adicionar músicas") };
            if ui.button(add).clicked() {
                self.set_pick = !self.set_pick;
                self.set_search.clear();
            }
            if set.folder && ui.button(tr("+ Alinhamento desta pasta")).clicked() {
                let n = self.lib.sets.iter().filter(|s| s.parent.as_deref() == Some(set.name.as_str())).count() + 1;
                let mut ns = SongSet::new(format!("{} {}", set.name, n));
                ns.parent = Some(set.name.clone());
                self.lib.sets.push(ns);
                self.set_view = Some(self.lib.sets.len() - 1);
                self.songs_tab = 1;
                self.set_pick = true;
                self.set_search.clear();
                self.dirty = true;
            }
        });
        if !self.set_pick {
            // MobileSheets-style extras: sort/shuffle (undoable) and placeholders
            let mut sort: Option<library::SetSort> = None;
            let mut undo = false;
            let mut place = false;
            ui.horizontal_wrapped(|ui| {
                if set.songs.len() > 1 {
                    ui.menu_button(tr("Ordenar…"), |ui| {
                        for (label, how) in [
                            (tr("Por título (A-Z)"), library::SetSort::Title),
                            (tr("Por artista"), library::SetSort::Artist),
                            (tr("Por tom"), library::SetSort::Key),
                            (tr("Baralhar"), library::SetSort::Shuffle),
                        ] {
                            if ui.button(label).clicked() {
                                sort = Some(how);
                                ui.close_menu();
                            }
                        }
                    });
                }
                if matches!(&self.set_undo, Some((i, _)) if *i == si) && ui.button(tr("Desfazer ordem")).clicked() {
                    undo = true;
                }
                ui.menu_button(tr("+ Por arranjar"), |ui| {
                    ui.label(RichText::new(tr("Música que ainda não tem (fica só o nome):")).size(12.5));
                    let r = ui.add(egui::TextEdit::singleline(&mut self.placeholder_name).hint_text(tr("Nome da música")).desired_width(220.0));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button(tr("Adicionar")).clicked() || enter) && !self.placeholder_name.trim().is_empty() {
                        place = true;
                        ui.close_menu();
                    }
                });
            });
            if let Some(how) = sort {
                if let Some(old) = self.lib.sort_set(si, how, (now * 1000.0) as u64 ^ 0x9E37_79B9_7F4A_7C15) {
                    self.follow_set_pos(si, &old);
                    self.set_undo = Some((si, old));
                    self.dirty = true;
                    self.toast(if how == library::SetSort::Shuffle { tr("Baralhado") } else { tr("Ordenado") }, now);
                }
            }
            if undo {
                if let Some((_, old)) = self.set_undo.take() {
                    let cur = self.lib.sets[si].songs.clone();
                    let mut back = old;
                    // keep songs added or removed since then
                    back.retain(|id| cur.contains(id));
                    back.extend(cur.iter().filter(|id| !back.contains(id)).copied().collect::<Vec<_>>());
                    self.lib.sets[si].songs = back;
                    self.follow_set_pos(si, &cur);
                    self.dirty = true;
                }
            }
            if place {
                let name = std::mem::take(&mut self.placeholder_name);
                if self.lib.add_placeholder(si, &name).is_some() {
                    self.dirty = true;
                    self.toast(crate::tf!("\"{}\" ficou no fim, por arranjar", name.trim()), now);
                    return;
                }
            }
        }
        // the order may have changed just above
        let set = self.lib.sets[si].clone();
        let info = if self.set_pick {
            match &pool_name {
                Some(p) => crate::tf!("Toque nas músicas da pasta \"{p}\" pela ordem que quer. Toque outra vez para tirar."),
                None => tr("Toque nas músicas pela ordem que quer. Toque outra vez para tirar.").to_string(),
            }
        } else {
            let (secs, missing) = self.lib.set_duration(si);
            let time = match (secs, missing) {
                (0, _) => String::new(),
                (t, 0) => format!(" · {}", song::format_duration(t)),
                (t, m) => crate::tf!(" · {} (+{m} sem duração)", song::format_duration(t)),
            };
            crate::tf!("{} músicas{time} · arraste as riscas à direita para mudar a ordem", self.lib.sets[si].songs.len())
        };
        ui.label(RichText::new(info).size(12.5).color(DARK_LABEL));
        let hint = if self.set_pick {
            match &pool_name {
                Some(p) => crate::tf!("Pesquisar em \"{p}\""),
                None => tr("Pesquisar na biblioteca").to_string(),
            }
        } else {
            if set.folder { tr("Pesquisar nesta pasta").to_string() } else { tr("Pesquisar neste alinhamento").to_string() }
        };
        search_field(ui, &mut self.set_search, &hint);
        if !self.set_pick {
            ui.label(RichText::new(more_options_hint()).size(12.0).color(DARK_LABEL));
        }
        ui.add_space(6.0);
        let q = self.set_search.trim().to_lowercase();
        let matches = |lib: &Library, id: u64| -> bool {
            q.is_empty() || lib.song(id).map(|s| s.text.to_lowercase().contains(&q)).unwrap_or(false)
        };
        let row_for = |lib: &Library, id: u64, selected: bool, number: Option<usize>| -> Option<Row> {
            let s = lib.song(id)?;
            let m = song::parse(&s.text).meta;
            // key as played in this set (its own key, else the song's transposition)
            let shift = set.keys.get(&id).copied().unwrap_or(s.transpose);
            let key = m.key.as_deref().map(|k| song::transpose_key(k, shift, lib.settings.enharmonic));
            Some(Row { title: m.title, sub: m.artist, key, fav: s.favorite, selected, number })
        };
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;

        if self.set_pick {
            // songs kept in folders: pick from one folder at a time
            let folders: Vec<String> = if pool_name.is_none() && !set.folder {
                self.lib.sets.iter().filter(|s| s.folder && !s.songs.is_empty()).map(|s| s.name.clone()).collect()
            } else {
                Vec::new()
            };
            if self.pick_folder.as_ref().is_some_and(|f| !folders.contains(f)) {
                self.pick_folder = None;
            }
            if !folders.is_empty() {
                Frame::NONE.inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Pasta:")).color(LIST_SUB));
                        // light chips on the light list
                        let chip = |ui: &mut Ui, on: bool, text: &str| {
                            ui.add(egui::Button::new(RichText::new(text).color(if on { Color32::WHITE } else { Color32::from_gray(40) })).fill(if on { Color32::from_rgb(0x00, 0x8C, 0x7E) } else { Color32::from_gray(0xE2) }).min_size(vec2(0.0, 30.0))).clicked()
                        };
                        if chip(ui, self.pick_folder.is_none(), tr("Todas as músicas")) {
                            self.pick_folder = None;
                        }
                        for f in &folders {
                            if chip(ui, self.pick_folder.as_deref() == Some(f.as_str()), f) {
                                self.pick_folder = Some(f.clone());
                            }
                        }
                    });
                });
            }
            let in_folder: Option<Vec<u64>> = self.pick_folder.as_ref().and_then(|f| self.lib.sets.iter().find(|s| s.folder && &s.name == f)).map(|s| s.songs.clone());
            // picker: tap to add at the end, tap again to take out
            let pool: Vec<u64> = match in_folder {
                Some(ids) => ids.into_iter().filter(|id| matches(&self.lib, *id)).collect(),
                None => self.lib.pick_pool(si).into_iter().filter(|id| matches(&self.lib, *id)).collect(),
            };
            let mut toggle: Option<u64> = None;
            ScrollArea::vertical().id_salt("set_pick").auto_shrink([false, false]).show(ui, |ui| {
                for id in &pool {
                    let pos = set.songs.iter().position(|x| x == id);
                    if let Some(r) = row_for(&self.lib, *id, pos.is_some(), pos.map(|p| p + 1)) {
                        if song_row(ui, &r.title, &r.sub, r.key.as_deref(), r.fav, r.selected, r.number).clicked() {
                            toggle = Some(*id);
                        }
                    }
                }
                if pool.is_empty() {
                    ui.add_space(20.0);
                    let msg = if pool_name.is_some() { tr("Não há músicas nesta pasta (ou nenhuma corresponde à pesquisa).") } else { tr("Sem resultados") };
                    Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| ui.label(RichText::new(msg).color(LIST_SUB)));
                }
            });
            if let Some(id) = toggle {
                let list = &mut self.lib.sets[si].songs;
                if let Some(p) = list.iter().position(|x| *x == id) {
                    list.remove(p);
                } else {
                    list.push(id);
                    let n = list.len();
                    self.toast(crate::tf!("Adicionada como n.º {n}"), now);
                }
                self.dirty = true;
            }
            return;
        }

        let numbers = self.s().set_show_numbers || set.folder;
        let mut open: Option<usize> = None;
        let mut action: Option<(usize, u8)> = None;
        // other sets and folders a song here can be added to: (index, name)
        let other_sets: Vec<(usize, String)> = self.lib.sets.iter().enumerate().filter(|(j, s)| !s.folder && *j != si).map(|(j, s)| (j, s.name.clone())).collect();
        let other_folders: Vec<(usize, String)> = self.lib.sets.iter().enumerate().filter(|(j, s)| s.folder && *j != si).map(|(j, s)| (j, s.name.clone())).collect();
        let mut add_to: Option<(u64, usize)> = None;
        // edit, or mark as favourite, a song of this list
        let mut edit_id: Option<u64> = None;
        let mut fav_id: Option<u64> = None;
        let mut moved = None;
        let mut child_open: Option<usize> = None;
        let children: Vec<(usize, String, usize)> = if set.folder {
            self.lib.sets.iter().enumerate().filter(|(_, s)| s.parent.as_deref() == Some(set.name.as_str())).map(|(i, s)| (i, s.name.clone(), s.songs.len())).collect()
        } else {
            Vec::new()
        };
        let dragging = reorder_active(ui.ctx(), Id::new(("reorder", si)));
        ScrollArea::vertical().id_salt(("set_songs", si)).drag_to_scroll(!dragging).auto_shrink([false, false]).show(ui, |ui| {
            let positions: Vec<usize> = (0..set.songs.len()).filter(|i| matches(&self.lib, set.songs[*i])).collect();
            let rows: Vec<Row> = positions
                .iter()
                .filter_map(|i| row_for(&self.lib, set.songs[*i], self.active_set == Some(si) && self.set_pos == *i, if numbers { Some(i + 1) } else { None }))
                .collect();
            let responses = if q.is_empty() && rows.len() == set.songs.len() {
                let (resp, mv) = reorder_list(ui, Id::new(("reorder", si)), &rows);
                moved = mv;
                resp
            } else {
                rows.iter().map(|r| song_row(ui, &r.title, &r.sub, r.key.as_deref(), r.fav, r.selected, r.number)).collect()
            };
            for (k, resp) in responses.into_iter().enumerate() {
                let i = positions[k];
                if resp.clicked() {
                    open = Some(i);
                }
                resp.context_menu(|ui| {
                    if ui.button(tr("Editar")).clicked() {
                        edit_id = Some(set.songs[i]);
                        ui.close_menu();
                    }
                    let fav = self.lib.song(set.songs[i]).is_some_and(|s| s.favorite);
                    if ui.button(if fav { tr("Remover dos favoritos") } else { tr("Adicionar aos favoritos") }).clicked() {
                        fav_id = Some(set.songs[i]);
                        ui.close_menu();
                    }
                    if !set.folder {
                        let own = set.keys.contains_key(&set.songs[i]);
                        ui.menu_button(if own { tr("Tom neste alinhamento (próprio)") } else { tr("Tom neste alinhamento") }, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button(tr("− meio-tom")).clicked() {
                                    action = Some((i, 3));
                                }
                                if ui.button(tr("+ meio-tom")).clicked() {
                                    action = Some((i, 4));
                                }
                            });
                            if own && ui.button(tr("Usar o tom da música")).clicked() {
                                action = Some((i, 5));
                                ui.close_menu();
                            }
                        });
                    }
                    ui.menu_button(tr("Adicionar ao alinhamento"), |ui| {
                        for (j, name) in &other_sets {
                            if ui.button(name).clicked() {
                                add_to = Some((set.songs[i], *j));
                                ui.close_menu();
                            }
                        }
                        if other_sets.is_empty() {
                            ui.label(tr("Ainda não há alinhamentos"));
                        }
                    });
                    ui.menu_button(tr("Adicionar à pasta"), |ui| {
                        for (j, name) in &other_folders {
                            if ui.button(name).clicked() {
                                add_to = Some((set.songs[i], *j));
                                ui.close_menu();
                            }
                        }
                        if other_folders.is_empty() {
                            ui.label(tr("Ainda não há pastas"));
                        }
                    });
                    if ui.button(tr("Para o início")).clicked() {
                        action = Some((i, 1));
                        ui.close_menu();
                    }
                    if ui.button(tr("Para o fim")).clicked() {
                        action = Some((i, 2));
                        ui.close_menu();
                    }
                    if ui.button(RichText::new(if set.folder { tr("Remover da pasta") } else { tr("Remover do alinhamento") }).color(Color32::from_rgb(0xFF, 0x5A, 0x50))).clicked() {
                        action = Some((i, 0));
                        ui.close_menu();
                    }
                });
            }
            if set.songs.is_empty() {
                ui.add_space(20.0);
                Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| {
                    ui.label(RichText::new(if set.folder { tr("Pasta vazia. Toque em \"+ Adicionar músicas\".") } else { tr("Alinhamento vazio. Toque em \"+ Adicionar músicas\".") }).color(LIST_SUB))
                });
            }
            if set.folder {
                ui.add_space(12.0);
                list_header(ui, &crate::tf!("Alinhamentos de {}", set.name));
                for (ci, cname, count) in &children {
                    if browse_row(ui, cname, Some(*count), false).clicked() {
                        child_open = Some(*ci);
                    }
                }
                if children.is_empty() {
                    Frame::NONE.inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.label(RichText::new(tr("Use \"+ Alinhamento desta pasta\" para escolher músicas só desta banda.")).size(12.5).color(LIST_SUB))
                    });
                }
            }
            ui.add_space(16.0);
            Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| {
                if ui.button(RichText::new(crate::tf!("Apagar {what}")).color(Color32::from_rgb(0xFF, 0x5A, 0x50))).clicked() {
                    action = Some((usize::MAX, 0));
                }
            });
            ui.add_space(20.0);
        });
        if let Some((f, t)) = moved {
            library::move_item(&mut self.lib.sets[si].songs, f, t);
            if self.active_set == Some(si) {
                // keep the song being played selected
                if self.set_pos == f {
                    self.set_pos = t;
                } else if f < self.set_pos && t >= self.set_pos {
                    self.set_pos -= 1;
                } else if f > self.set_pos && t <= self.set_pos {
                    self.set_pos += 1;
                }
            }
            self.dirty = true;
        }
        if let Some(ci) = child_open {
            self.songs_tab = 1;
            self.set_view = Some(ci);
            self.set_search.clear();
        }
        if let Some(i) = open {
            self.active_set = Some(si);
            self.paused_set = None;
            self.set_pos = i;
            self.open_song(set.songs[i], now);
            if !wide {
                *close = true;
            }
        }
        if let Some(id) = edit_id {
            self.begin_edit(Some(id));
            if safe_rect(ui.ctx()).width() < WIDE {
                self.songs_open = false;
            }
            return;
        }
        if let Some(id) = fav_id {
            if let Some(s) = self.lib.song_mut(id) {
                s.favorite = !s.favorite;
            }
            self.dirty = true;
        }
        if let Some((id, j)) = add_to {
            let name = self.lib.sets[j].name.clone();
            if self.lib.sets[j].songs.contains(&id) {
                self.toast(crate::tf!("Já está em \"{name}\""), now);
            } else {
                self.lib.sets[j].songs.push(id);
                self.dirty = true;
                let n = self.lib.sets[j].songs.len();
                self.toast(crate::tf!("Adicionada a \"{name}\" como n.º {n}"), now);
            }
        }
        if let Some((i, a)) = action {
            if i == usize::MAX {
                self.lib.remove_set(si);
                self.active_set = match self.active_set {
                    Some(x) if x == si => None,
                    Some(x) if x > si => Some(x - 1),
                    other => other,
                };
                self.paused_set = match self.paused_set {
                    Some((x, _)) if x == si => None,
                    Some((x, p)) if x > si => Some((x - 1, p)),
                    other => other,
                };
                self.set_undo = None;
                self.set_view = None;
            } else {
                let id = self.lib.sets[si].songs[i];
                let base = self.lib.song(id).map(|s| s.transpose).unwrap_or(0);
                let set = &mut self.lib.sets[si];
                let list = &mut set.songs;
                match a {
                    3 | 4 => {
                        let t = set.keys.get(&id).copied().unwrap_or(base) + if a == 3 { -1 } else { 1 };
                        set.keys.insert(id, if t.abs() > 11 { 0 } else { t });
                    }
                    5 => {
                        set.keys.remove(&id);
                    }
                    0 => {
                        list.remove(i);
                        if !list.contains(&id) {
                            set.keys.remove(&id);
                        }
                    }
                    1 => library::move_item(list, i, 0),
                    _ => {
                        let last = list.len() - 1;
                        library::move_item(list, i, last)
                    }
                }
            }
            self.dirty = true;
        }
    }

    // ------------------------------------------------------------ overlays

    fn overlays(&mut self, ctx: &egui::Context, now: f64) {
        if let Some((msg, until)) = self.flash.clone() {
            if now > until {
                self.flash = None;
            } else {
                let screen = safe_rect(ctx);
                let area = egui::Area::new(Id::new("flash")).order(Order::Foreground).fixed_pos(screen.min).interactable(false).show(ctx, |ui| {
                    let g = ui.painter().layout(msg, FontId::proportional(40.0), Color32::WHITE, screen.width() - 80.0);
                    let r = Rect::from_center_size(screen.center(), g.size() + vec2(48.0, 32.0));
                    ui.painter().rect_filled(r, CornerRadius::same(16), Color32::from_rgba_unmultiplied(0x20, 0x20, 0x20, 225));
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
                    ui.painter().rect_filled(r, CornerRadius::same(18), Color32::from_rgba_unmultiplied(0x30, 0x30, 0x30, 240));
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
                ui.painter().rect_filled(r, CornerRadius::same(8), Color32::from_rgba_unmultiplied(0x24, 0x24, 0x24, 200));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "×", FontId::proportional(16.0), Color32::WHITE);
                if resp.clicked() {
                    self.full_screen = false;
                }
            });
        }
    }

    /// The phone's Back button: closes what is on top, one thing for each
    /// press. False when only the song is on screen.
    fn back(&mut self, ctx: &egui::Context, now: f64) -> bool {
        if self.ime_on {
            // the keyboard goes away first
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
                return true;
            }
        }
        if ctx.memory(|m| m.any_popup_open()) {
            ctx.memory_mut(|m| m.close_popup());
        } else if self.alert.is_some() {
            self.alert = None;
        } else if self.key_pick.is_some() {
            self.key_pick = None;
        } else if self.view_menu.is_some() || self.zoom_menu.is_some() {
            self.view_menu = None;
            self.zoom_menu = None;
        } else if let Some(panel) = self.panel {
            if panel == Panel::Editor {
                self.save_editor(now);
            }
            self.panel = None;
        } else if self.set_pick {
            self.set_pick = false;
        } else if self.songs_open && self.set_view.is_some() {
            self.set_view = None;
        } else if self.songs_open {
            self.songs_open = false;
        } else if self.drawing {
            self.drawing = false;
        } else if self.full_screen {
            self.full_screen = false;
        } else {
            return false;
        }
        true
    }

    fn keyboard(&mut self, ctx: &egui::Context, now: f64) {
        // F11: the song fills the whole screen; again, Esc or × goes back
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.full_screen = !(self.full_screen && self.window_full);
            if self.full_screen {
                self.window_full = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            }
        }
        if ctx.wants_keyboard_input() || self.panel.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.panel = None;
            }
            return;
        }
        let page = self.view_h * self.s().scroll_percentage;
        let (down, up, next, prev, home, end, m, a, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::PageDown) || i.key_pressed(Key::Space) || i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::PageUp) || i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::End),
                i.key_pressed(Key::M),
                i.key_pressed(Key::A),
                i.key_pressed(Key::Escape),
            )
        });
        if self.page_mode_on() {
            // pedals and keys turn pages; past the ends they change song
            if down || next {
                self.turn_page(1, now);
            }
            if up || prev {
                self.turn_page(-1, now);
            }
            if home {
                self.page = 0;
            }
            if end {
                self.page = self.page_count.saturating_sub(1);
            }
            if m {
                self.toggle_metronome(now);
            }
            if esc {
                self.songs_open = false;
                self.full_screen = false;
            }
            return;
        }
        if down {
            let max = (self.content_h - self.view_h).max(0.0);
            if self.scroll_to.unwrap_or(self.scroll_offset) >= max - 1.0 {
                self.step_song(1, now);
            } else {
                self.glide_by(page);
            }
        }
        if up {
            self.glide_by(-page);
        }
        if next {
            self.step_song(1, now);
        }
        if prev {
            self.step_song(-1, now);
        }
        if home {
            self.glide_to(0.0);
        }
        if end {
            self.glide_to(self.content_h);
        }
        if m {
            self.toggle_metronome(now);
        }
        if a {
            if self.auto.running {
                self.auto.running = false;
            } else {
                self.start_autoscroll(now, 0.0);
            }
        }
        if esc {
            self.songs_open = false;
            self.full_screen = false;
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

    /// Screenshot checks only: PALCO_SHOT_DRAG="x1,y1,x2,y2" (points) drags the
    /// mouse from one place to the other before the picture is taken.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.screenshot.is_none() {
            return;
        }
        // PALCO_SHOT_WHEEL="x,y,dy": a turn of the mouse wheel there first
        if let Some(v) = std::env::var("PALCO_SHOT_WHEEL").ok().map(|s| s.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect::<Vec<f32>>()).filter(|v| v.len() == 3) {
            match self.frame_no {
                40 => raw.events.push(Event::PointerMoved(pos2(v[0], v[1]))),
                41 => raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, v[2]), modifiers: Default::default() }),
                _ => {}
            }
        }
        // PALCO_SHOT_CLICKS="x,y;x,y…": clicks at frames 84, 94, 104…
        if let Ok(list) = std::env::var("PALCO_SHOT_CLICKS") {
            for (n, c) in list.split(';').enumerate() {
                let v: Vec<f32> = c.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if v.len() != 2 {
                    continue;
                }
                let (p, f0) = (pos2(v[0], v[1]), 84 + 10 * n as u64);
                let button = |pressed| Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                if self.frame_no == f0 {
                    raw.events.push(Event::PointerMoved(p));
                    raw.events.push(button(true));
                } else if self.frame_no == f0 + 1 {
                    raw.events.push(button(false));
                }
            }
        }
        // PALCO_SHOT_CTRL="Z": Ctrl (⌘) and that key at frame 100; PALCO_SHOT_KEY: a key alone
        for (var, modifiers) in [("PALCO_SHOT_CTRL", egui::Modifiers::COMMAND), ("PALCO_SHOT_KEY", egui::Modifiers::NONE)] {
            if let Some(k) = std::env::var(var).ok().and_then(|k| egui::Key::from_name(&k)) {
                if self.frame_no == 100 {
                    for pressed in [true, false] {
                        raw.events.push(Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers });
                    }
                }
            }
        }
        // PALCO_SHOT_TEXT="Em|x": typed at frame 90, after the first click ("|" is
        // Enter); PALCO_SHOT_TEXT_AT=frame for another moment
        if let Ok(t) = std::env::var("PALCO_SHOT_TEXT") {
            let at = std::env::var("PALCO_SHOT_TEXT_AT").ok().and_then(|f| f.parse().ok()).unwrap_or(90);
            if self.frame_no == at {
                for (i, part) in t.split('|').enumerate() {
                    if i > 0 {
                        for pressed in [true, false] {
                            raw.events.push(Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
                        }
                    }
                    if !part.is_empty() {
                        raw.events.push(Event::Text(part.to_string()));
                    }
                }
            }
        }
        let Some(v) = std::env::var("PALCO_SHOT_DRAG").ok().map(|s| s.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect::<Vec<f32>>()) else { return };
        if v.len() != 4 {
            return;
        }
        let (a, b) = (pos2(v[0], v[1]), pos2(v[2], v[3]));
        let f = self.frame_no;
        let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        match f {
            60 => raw.events.push(Event::PointerMoved(a)),
            61 => raw.events.push(button(a, true)),
            62..=80 => raw.events.push(Event::PointerMoved(a + (b - a) * ((f - 61) as f32 / 19.0))),
            81 => raw.events.push(button(b, false)),
            _ => {}
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        crate::i18n::set_language(self.lib.settings.language);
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
        self.keyboard(ctx, now);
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
        if !self.full_screen {
            self.menubar(ctx, now);
            self.view_menu_popup(ctx);
            self.zoom_menu_popup(ctx);
        }
        // the screen must not go dark in the middle of a song or of the Studio's work
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let working = self.studio.job.is_some();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let working = false;
        let awake = !self.shot_mode && (self.current.is_some() || working);
        if awake != self.awake {
            self.awake = awake;
            crate::ime::keep_awake(awake);
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        self.open_files(ctx, now);
        // Estúdio IA takes the whole window (computer)
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if self.studio.open {
            self.studio_view(ctx, now);
            self.panels(ctx, now);
            self.overlays(ctx, now);
            self.save_if_dirty();
            self.handle_screenshot(ctx);
            return;
        }
        // an audio file dropped on the window opens it in the Studio
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
            self.bring_in(&dropped, now);
        }
        // pinch with two fingers (or Ctrl + wheel) on the song: text size
        if self.current.is_some() && self.panel.is_none() && !self.songs_open && !self.drawing {
            let z = ctx.input(|i| i.zoom_delta());
            if (z - 1.0).abs() > 0.001 {
                let now_scale = self.current_song().and_then(|s| s.zoom).unwrap_or(self.lib.settings.font_scale);
                self.set_song_zoom(now_scale * z);
            }
        }
        if self.live_bar_visible() {
            self.live_bar(ctx, now);
        }
        self.poll_files(ctx, now);
        self.conn_tick(ctx, now);
        self.present_tick(ctx);
        self.viewer(ctx, now);
        self.floating_buttons(ctx, now);
        self.track_bar(ctx, now);
        self.present_bar(ctx);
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
        // the very first start: which language
        if self.ask_language {
            egui::Modal::new(egui::Id::new("palco-language")).show(ctx, |ui| {
                ui.set_width(340.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Palco").size(26.0).strong().color(APP_COLOR));
                    ui.add_space(4.0);
                    for t in ["Choose your language", "Escolha a língua", "Choisissez la langue", "Elija el idioma"] {
                        ui.label(RichText::new(t).size(14.0).color(DARK_LABEL));
                    }
                    ui.add_space(10.0);
                    for (i, name) in crate::i18n::LANGUAGES.iter().enumerate() {
                        let b = egui::Button::new(RichText::new(*name).size(18.0)).min_size(vec2(260.0, 46.0));
                        if ui.add(b).clicked() {
                            self.lib.settings.language = i;
                            self.lib.settings.language_chosen = true;
                            crate::i18n::set_language(i);
                            self.ask_language = false;
                            self.dirty = true;
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        }
        if let Some(msg) = self.alert.clone() {
            egui::Modal::new(egui::Id::new("palco-alert")).show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(RichText::new(tr("Atenção")).size(18.0).strong());
                ui.add_space(6.0);
                ui.label(msg);
                ui.add_space(10.0);
                if ui.button(tr("Percebi")).clicked() {
                    self.alert = None;
                }
            });
        }
        self.key_popup(ctx);
        self.save_if_dirty();
        self.handle_screenshot(ctx);
    }
}

/// Background tint for a section (OpenSong "Chorus background", "Bridge background",
/// "Prechorus background"); None for verses and the rest.
fn section_tint(name: &str, low: bool) -> Option<Color32> {
    let n = name.trim().to_lowercase();
    let c = if n.starts_with("pre") || n.starts_with("pré") {
        (0x8C, 0xDC, 0x8C)
    } else if n.starts_with("chorus") || n.starts_with("refr") || n.starts_with("coro") || n.starts_with("estribillo") {
        (0xFF, 0xD8, 0x50)
    } else if n.starts_with("bridge") || n.starts_with("pont") || n.starts_with("puente") {
        (0x8C, 0xBC, 0xFF)
    } else {
        return None;
    };
    Some(if low { Color32::from_rgba_unmultiplied(c.0, c.1, c.2, 34) } else { Color32::from_rgba_unmultiplied(c.0, c.1, c.2, 110) })
}

/// How many bytes of a word too long for one line go on it: up to the last
/// "-" or "/" in its second half when there is one, or else as many letters
/// as fit (always one at least).
fn fit_chars(word: &str, width: f32, measure: impl Fn(&str) -> f32) -> usize {
    let ends: Vec<usize> = word.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
    let n = ends.partition_point(|e| measure(&word[..*e]) <= width).max(1);
    let fit = ends.get(n - 1).copied().unwrap_or(word.len());
    if fit == word.len() {
        return fit;
    }
    match word[..fit].rfind(['-', '/']) {
        Some(p) if p + 1 > fit / 2 => p + 1,
        _ => fit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_words_are_broken_to_fit() {
        let m = |s: &str| s.chars().count() as f32;
        assert_eq!(fit_chars("curta", 10.0, m), 5);
        assert_eq!(fit_chars("coração", 6.0, m), "coraçã".len());
        assert_eq!(fit_chars("hallelu-u-u-u", 10.0, m), "hallelu-u-".len());
        assert_eq!(fit_chars("a-bcdefghijkl", 10.0, m), 10); // too near the start to break there
        assert_eq!(fit_chars("çç", 0.5, m), 2); // never stuck on nothing
    }

    #[test]
    fn autoscroll_turns_pages_in_time() {
        let mut a = Autoscroll { running: true, start: 10.0, from: 0.0, duration: 100, delay: 5.0, page: None, long: false, progress: 0.0 };
        // the first page waits for the delay and then for its share (25 s)
        assert!(!a.page_due(0, 0.25, 10.0));
        assert!(!a.page_due(0, 0.25, 39.9));
        assert!(a.page_due(0, 0.25, 40.0));
        // the next one counts from when it came up
        assert!(!a.page_due(2, 0.5, 40.1));
        assert!(!a.page_due(2, 0.5, 90.0));
        assert!(a.page_due(2, 0.5, 90.2));
        // turned back by hand: a full share again
        assert!(!a.page_due(0, 0.25, 95.0));
        assert!(!a.page_due(0, 0.25, 119.9));
        assert!(a.page_due(0, 0.25, 120.0));
    }
    #[test]
    fn an_unreadable_library_is_kept_and_recovered() {
        let dir = std::env::temp_dir().join(format!("palco-recover-{}", std::process::id()));
        let backups = dir.join("Palco");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&backups).unwrap();
        let path = dir.join("library.json");
        std::fs::write(&path, "{ \"songs\": [ broken").unwrap();
        assert!(matches!(Library::load_checked(&path), library::Loaded::Unreadable(_)));
        assert!(matches!(Library::load_checked(&dir.join("none.json")), library::Loaded::Missing));
        // no copy anywhere: the examples, nothing recovered, the file kept aside
        let (_, msg, ok) = recover_library(&path, Some(&backups), "x");
        assert!(!ok, "{msg}");
        let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("library-ilegivel-")).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), "{ \"songs\": [ broken");
        // a weekly backup: taken back
        let mut good = Library::default();
        good.add_song("Minha\n\n[C]Lá\n".into());
        good.save(&backups.join("palco-copia-de-seguranca.json")).unwrap();
        let (l, msg, ok) = recover_library(&path, Some(&backups), "x");
        assert!(ok, "{msg}");
        assert_eq!(l.songs.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The small line under the song lists: where the other options are.
fn more_options_hint() -> &'static str {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        tr("Mantenha o dedo numa música para mais opções (editar, favorita, pasta, alinhamento…).")
    } else {
        tr("Clique com o botão direito numa música para mais opções (editar, favorita, pasta, alinhamento…).")
    }
}
