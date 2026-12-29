//! Estúdio IA (computer): a recording in, a chord chart out. The person
//! drops or chooses an MP3/WAV; the engine separates the voice, writes the
//! words, finds tempo, key, chords and a guess at the parts. Then the app
//! asks about the chorus and the person marks the parts by dragging over the
//! waveform with the mouse. "Criar a música" adds the chart (and the
//! recording as its backing track) to the library.

use super::panels::primary_button;
use super::*;
use crate::studio::{self, Analysis, Part, Section};
use crate::studio_engine::{self as engine, Msg};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

/// Languages offered for the words: (code for the model, name key).
const LANGS: [(&str, &str); 5] = [("", "Detetar"), ("pt", "Português"), ("en", "Inglês"), ("es", "Espanhol"), ("fr", "Francês")];

#[derive(Default)]
pub(crate) struct StudioState {
    pub open: bool,
    path: Option<PathBuf>,
    title: String,
    artist: String,
    lang: usize,
    keep_band: bool,
    // models
    download: Option<Receiver<Result<(f32, String), String>>>,
    dl_progress: f32,
    dl_cancel: Option<Arc<AtomicBool>>,
    // the analysis running
    pub(super) job: Option<Receiver<Msg>>,
    step: &'static str,
    /// what the analysis runs on, once known: a graphics card's name, or None = the processor
    card: Option<Option<String>>,
    progress: f32,
    cancel: Option<Arc<AtomicBool>>,
    started: f64,
    pub result: Option<Analysis>,
    band_file: Option<PathBuf>,
    error: Option<String>,
    // the review
    chorus_answered: bool,
    drag_from: Option<f32>,
    /// a part being dragged in the coloured band: what is held, where the
    /// drag began (seconds) and the parts as they were then
    part_drag: Option<(studio::PartGrab, f32, Vec<Section>)>,
    /// after marking a chorus: the other places it seems to come back, offered (not done)
    offer: Option<(Part, Vec<(f32, f32)>)>,
    /// undo/redo of the parts (and the lyrics laid on them), and of the chord check
    parts_hist: super::history::History<(Vec<Section>, Vec<studio::Word>, bool)>,
    place_hist: super::history::History<String>,
    /// timeline zoom (1 = the whole song) and the first second shown
    zoom: f32,
    view_t0: f32,
    /// where the parts were drawn, for the tests to drag them
    #[cfg(test)]
    band_at: Option<Rect>,
    /// tests have no sound: what `studio_play` was asked instead
    #[cfg(test)]
    asked_play: Vec<Option<f32>>,
    selection: Option<(f32, f32)>,
    /// the name being typed for a new kind of part
    new_part: String,
    note: Option<String>,
    player: Option<crate::player::Player>,
    picker: Option<Receiver<Option<PathBuf>>>,
    // a web link (YouTube…) being fetched
    link: String,
    link_job: Option<Receiver<engine::LinkMsg>>,
    link_step: String,
    link_progress: f32,
    link_cancel: Option<Arc<AtomicBool>>,
    // the right lyrics, if the person has them, and the words as heard
    lyrics: String,
    heard: Vec<studio::Word>,
    lyrics_used: bool,
    /// the lyrics came from the video's description
    lyrics_from_video: bool,
    /// the lyrics put in from the internet, as they came
    lyrics_web: Option<String>,
    /// the online search for the lyrics
    lyr: super::lyrics_only::LyricSearch,
    /// the chart being checked before it is created: the person drags the
    /// chords onto the right syllables
    placing: Option<String>,
    /// the check left with "Voltar": the chart it began with, and as the person left it
    placed: Option<(String, String)>,
    /// the recording being analysed is cut short: said above the result
    cut: Option<String>,
}

impl StudioState {
    /// Stop the analysis. Its answer is not waited for: the engine only looks
    /// between two steps, and may even finish.
    fn stop_job(&mut self) {
        if let Some(c) = self.cancel.take() {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.job = None;
        self.drop_band();
    }

    /// The recording without the voice is a big temporary file of the engine's.
    fn drop_band(&mut self) {
        if let Some(band) = self.band_file.take() {
            let _ = std::fs::remove_file(band);
        }
    }

    fn stop_link(&mut self) {
        if let Some(c) = self.link_cancel.take() {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.link_job = None;
    }
}

/// How far the Studio's timeline zooms in (× the whole song).
const MAX_ZOOM: f32 = 32.0;

/// Where the timeline was drawn and which stretch of the song it shows.
struct View {
    r: Rect,
    band: Rect,
    t0: f32,
    vd: f32,
    dur: f32,
    zoom: f32,
}

impl View {
    fn x_of(&self, t: f32) -> f32 {
        self.r.left() + (t - self.t0) / self.vd * self.r.width()
    }
    fn t_of(&self, x: f32) -> f32 {
        (self.t0 + (x - self.r.left()) / self.r.width() * self.vd).clamp(0.0, self.dur)
    }
}

/// The magnifying glasses: zoom out / in around the middle of what is shown.
fn zoom_buttons(ui: &mut Ui, v: &View, zoom: &mut f32, t0: &mut f32) {
    let mid = v.t0 + v.vd / 2.0;
    let lens = |ui: &mut Ui, icon: crate::widgets::Icon, tip: &str| {
        let b = ui.add(egui::Button::new("").min_size(vec2(40.0, 32.0))).on_hover_text(tip);
        crate::widgets::draw_icon(ui.painter(), icon, b.rect.center(), Color32::WHITE);
        b.clicked()
    };
    if lens(ui, crate::widgets::Icon::ZoomOut, tr("Afastar")) {
        *zoom = (*zoom / 2.0).max(1.0);
        *t0 = mid - v.dur / *zoom / 2.0;
    }
    if lens(ui, crate::widgets::Icon::Zoom, tr("Aproximar")) {
        *zoom = (*zoom * 2.0).min(MAX_ZOOM);
        *t0 = mid - v.dur / *zoom / 2.0;
    }
    if v.zoom > 1.0 && ui.button(tr("Ver a música toda")).clicked() {
        *zoom = 1.0;
        *t0 = 0.0;
    }
    ui.label(RichText::new(tr("Roda do rato sobre a onda: aproximar ou afastar.")).size(12.0).color(DARK_LABEL));
}

fn models_dir() -> PathBuf {
    engine::models_dir(&dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("com.tmalaca.palco"))
}

fn mmss(t: f32) -> String {
    let t = t.max(0.0) as u32;
    format!("{}:{:02}", t / 60, t % 60)
}

fn part_color(p: Part) -> Color32 {
    let c = p.color();
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Title and artist from a file name like "Artist - Title.mp3".
fn names_from_file(p: &Path) -> (String, String) {
    let stem = clean_video_title(&p.file_stem().and_then(|s| s.to_str()).unwrap_or("").replace('_', " "));
    // the track number of a CD: "01 Title", "3. Title", "07 - Artist - Title"
    let digits = stem.chars().take_while(char::is_ascii_digit).count();
    let rest = &stem[digits..];
    let after = rest.trim_start_matches(['.', ')', '-', '–', ' ']);
    let marked = [".", ")", " - ", " – ", "-"].iter().any(|m| rest.starts_with(m)) || (stem.starts_with('0') && rest.starts_with(' '));
    let stem = if (1..=3).contains(&digits) && marked && !after.is_empty() { after } else { stem.as_str() };
    match stem.split_once(" - ").or_else(|| stem.split_once(" – ")) {
        Some((a, t)) => (t.trim().to_string(), a.trim().to_string()),
        None => (stem.trim().to_string(), String::new()),
    }
}

/// A video's title without "(Official Video)", "[Lyric Video]", "Videoclip"…
pub fn clean_video_title(t: &str) -> String {
    const WORDS: [&str; 14] = ["official", "oficial", "video", "vídeo", "videoclip", "videoclipe", "lyric", "lyrics", "letra", "audio", "áudio", "music", "clip", "hd"];
    let is_tag = |inner: &str| {
        let l = inner.to_lowercase();
        l.split(|c: char| !c.is_alphanumeric() && c != 'í' && c != 'á').any(|w| WORDS.contains(&w))
    };
    let mut out = t.to_string();
    // bracketed tags
    for (a, b) in [('(', ')'), ('[', ']'), ('{', '}')] {
        while let (Some(i), Some(j)) = (out.find(a), out.find(b)) {
            if j > i && is_tag(&out[i + 1..j]) {
                out.replace_range(i..=j, "");
            } else {
                break;
            }
        }
    }
    // trailing tag words ("Official Video", "Videoclip Oficial")
    loop {
        let trimmed = out.trim_end().trim_end_matches(['-', '|', '–']).trim_end().to_string();
        let cut = trimmed.rfind(' ');
        let last = cut.map(|i| trimmed[i + 1..].to_lowercase()).unwrap_or_default();
        if let (Some(i), true) = (cut, WORDS.contains(&last.as_str())) {
            out = trimmed[..i].to_string();
        } else {
            out = trimmed;
            break;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lay the right lyrics over the words heard and find the parts again.
fn use_lyrics(a: &mut Analysis, heard: &[studio::Word], lyrics: &str) {
    // the lyrics laid on what was heard, each syllable where the voice sings it
    // (pasted from a chart or a lyrics site: no chords, "[Verse 1: Name]" is a part)
    let lyrics = crate::lyrics::tidy(&crate::lyrics::words_only(lyrics));
    a.words = if lyrics.trim().is_empty() { heard.to_vec() } else { studio::fit_lyrics_on(heard, &lyrics, &a.onsets) };
    studio::settle_on_voice(&mut a.words, &a.onsets);
    let (secs, found) = studio::find_sections(a);
    a.sections = secs;
    a.chorus_found = found;
}

/// Other stretches that are the same part as `start..end`: where the same
/// words come back, or (with no words) where the same music comes back.
pub fn similar_ranges(a: &Analysis, start: f32, end: f32) -> Vec<(f32, f32)> {
    let norm = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect::<String>();
    let inside: Vec<usize> = (0..a.words.len()).filter(|i| a.words[*i].start >= start - 0.2 && a.words[*i].start < end).collect();
    let len = end - start;
    let mut out = Vec::new();
    if inside.len() >= 4 {
        let target: Vec<String> = inside.iter().map(|i| norm(&a.words[*i].text)).collect();
        let n = target.len();
        let mut i = 0;
        while i + n <= a.words.len() {
            let t0 = a.words[i].start;
            if (t0 - start).abs() < len * 0.5 || out.iter().any(|(s, e): &(f32, f32)| t0 >= *s && t0 < *e) {
                i += 1;
                continue;
            }
            let cand: Vec<String> = (i..i + n).map(|k| norm(&a.words[k].text)).collect();
            let same = target.iter().zip(&cand).filter(|(x, y)| x == y).count() as f32 / n as f32;
            if same >= 0.6 {
                // from the first word's beat for as long as the original
                let s = a.beats.iter().copied().rfind(|b| *b <= t0 + 0.05).unwrap_or(t0);
                out.push((s, (s + len).min(a.duration)));
                i += n;
            } else {
                i += 1;
            }
        }
        return out;
    }
    // no words: compare the music beat by beat
    if a.chroma.is_empty() {
        return out;
    }
    let beat_at = |t: f32| a.chroma_t.partition_point(|x| *x <= t).saturating_sub(1);
    let (b0, b1) = (beat_at(start), beat_at(end).max(beat_at(start) + 1));
    let n = b1 - b0;
    let sim = |j: usize| (0..n).map(|q| a.chroma[b0 + q].iter().zip(&a.chroma[(j + q).min(a.chroma.len() - 1)]).map(|(x, y)| x * y).sum::<f32>()).sum::<f32>() / n as f32;
    let mut j = 0;
    while j + n <= a.chroma.len() {
        if j + n > b0 && j < b1 {
            j += 1;
            continue;
        }
        if sim(j) > 0.9 {
            let s = a.chroma_t[j];
            out.push((s, (s + len).min(a.duration)));
            j += n;
        } else {
            j += 1;
        }
    }
    out
}

impl PalcoApp {
    /// The menu's way in; true if it was taken.
    pub(super) fn studio_row(&mut self, ui: &mut Ui) -> bool {
        let taken = menu_row(ui, tr("Estúdio IA: criar a partir de uma gravação (MP3, WAV)"), "›").clicked();
        if taken {
            self.open_studio(None);
        }
        taken
    }

    pub(super) fn open_studio(&mut self, file: Option<PathBuf>) {
        self.studio.open = true;
        self.panel = None;
        self.songs_open = false;
        if let Some(p) = file {
            self.studio_set_file(p);
        }
    }

    fn studio_set_file(&mut self, p: PathBuf) {
        let st = &mut self.studio;
        let (t, a) = names_from_file(&p);
        st.title = t;
        st.artist = a;
        st.path = Some(p);
        st.cut = None;
        st.result = None;
        st.placing = None;
        st.placed = None;
        st.error = None;
        st.note = None;
        st.selection = None;
        st.chorus_answered = false;
        st.drop_band();
        // lyrics found in an earlier video belong to that video
        if st.lyrics_from_video || st.lyrics_web.is_some() {
            st.lyrics.clear();
            st.lyrics_from_video = false;
            st.lyrics_web = None;
        }
        st.lyr.clear();
    }

    /// Lyrics from the internet go into the box.
    fn studio_take_lyrics(&mut self, f: crate::lyrics::Found) {
        let st = &mut self.studio;
        // a video whose name held everything: now it is known which is which
        if st.artist.trim().is_empty() {
            st.title = f.title;
            st.artist = f.artist;
        }
        st.lyrics = f.text.clone();
        st.lyrics_web = Some(f.text);
        st.lyrics_from_video = false;
    }

    /// The online search has just ended: the right song goes into the box,
    /// unless there is something there that the person wrote.
    fn studio_lyrics_found(&mut self) {
        let st = &self.studio;
        let free = st.lyrics.trim().is_empty() || st.lyrics_web.as_ref() == Some(&st.lyrics);
        if let Some(f) = st.lyr.found.first().filter(|f| f.sure && free).cloned() {
            self.studio_take_lyrics(f);
        }
    }

    /// The answer to a lyrics search shown at once (used by checks).
    pub(super) fn studio_lyrics_shown(&mut self, title: &str, artist: &str) {
        self.studio.title = title.into();
        self.studio.artist = artist.into();
        self.studio.lyr.show(crate::lyrics::search(title, artist));
        self.studio_lyrics_found();
    }

    /// The search button and what it found. True = one was chosen from the list.
    fn studio_lyrics_search(&mut self, ui: &mut Ui) -> bool {
        let ready = !self.studio.title.trim().is_empty();
        if self.studio.lyr.bar(ui, ready) {
            self.studio.lyr.start(&self.studio.title, &self.studio.artist);
        }
        let pick = self.studio.lyr.rows(ui, &self.studio.lyrics);
        let chosen = pick.is_some();
        if let Some(f) = pick {
            self.studio_take_lyrics(f);
        }
        chosen
    }

    fn studio_start(&mut self, now: f64) {
        let Some(path) = self.studio.path.clone() else { return };
        // another recording still on its way would take this one's place
        self.studio.stop_link();
        self.studio.picker = None;
        self.studio.drop_band();
        let cancel = Arc::new(AtomicBool::new(false));
        let band_out = self.studio.keep_band.then(|| std::env::temp_dir().join(format!("palco-sem-voz-{}.wav", crate::sync::new_uid())));
        let lang = LANGS[self.studio.lang].0;
        let opts = engine::Options { models: models_dir(), language: (!lang.is_empty()).then(|| lang.to_string()), band_out: band_out.clone(), lyrics_known: !self.studio.lyrics.trim().is_empty() };
        self.studio.band_file = band_out;
        self.studio.job = Some(engine::start(path, opts, cancel.clone()));
        self.studio.cancel = Some(cancel);
        self.studio.started = now;
        self.studio.progress = 0.0;
        self.studio.cut = None;
        self.studio.step = "A preparar…";
        self.studio.error = None;
    }

    /// The finished analysis shown for review (also used by checks).
    pub(super) fn studio_show(&mut self, mut a: Analysis) {
        self.studio.placing = None;
        self.studio.placed = None;
        self.studio.note = None;
        self.studio.heard = a.words.clone();
        self.studio.lyrics_used = false;
        if !self.studio.lyrics.trim().is_empty() {
            use_lyrics(&mut a, &self.studio.heard, &self.studio.lyrics);
            self.studio.lyrics_used = true;
        }
        self.studio.chorus_answered = !a.chorus_found;
        self.studio.result = Some(a);
        self.studio.selection = None;
        self.studio.offer = None;
        self.studio.part_drag = None;
        (self.studio.zoom, self.studio.view_t0) = (1.0, 0.0);
        self.studio.parts_hist.clear();
    }

    /// A made-up analysis, to draw the parts or the chord check without a recording.
    pub(super) fn studio_example(&mut self, chords: bool) {
        let section = |start: f32, end: f32, part| Section { start, end, part };
        let words = "um dia eu vou cantar ao luar outra vez a noite cai devagar".split(' ').enumerate();
        self.open_studio(None);
        self.studio.title = "Exemplo".into();
        self.studio_show(Analysis {
            duration: 40.0,
            tempo: 120.0,
            meter: 4,
            beats: (0..80).map(|i| i as f32 * 0.5).collect(),
            chords: (0..20).map(|i| studio::ChordSpan { start: i as f32 * 2.0, end: i as f32 * 2.0 + 2.0, root: [0, 7, 9, 5][i % 4], minor: i % 4 == 2 }).collect(),
            words: words.map(|(i, w)| studio::Word { text: w.into(), start: 8.0 + i as f32 * 1.5, end: 9.0 + i as f32 * 1.5, brk: u8::from(i % 7 == 0) }).collect(),
            sections: vec![section(0.0, 8.0, Part::Intro), section(8.0, 20.0, Part::Verse), section(20.0, 40.0, Part::Chorus)],
            peaks: (0..800).map(|i| 0.3 + 0.3 * (i as f32 / 9.0).sin().abs()).collect(),
            voice: (0..800).map(|i| if (160..560).contains(&i) { 0.5 } else { 0.0 }).collect(),
            ..Default::default()
        });
        if chords {
            self.studio.placing = self.studio.result.as_ref().map(|a| studio::chart(a, "Exemplo", "", |p| tr(p.name()).to_string()));
        }
    }

    /// Background work: model download, the analysis, the file dialog.
    fn studio_tick(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(rx) = &self.studio.download {
            let mut done = None;
            while let Ok(m) = rx.try_recv() {
                match m {
                    Ok((p, _)) if p >= 1.0 => done = Some(None),
                    Ok((p, _)) => self.studio.dl_progress = p,
                    Err(e) => done = Some(Some(e)),
                }
            }
            if let Some(err) = done {
                self.studio.download = None;
                if let Some(e) = err {
                    self.toast(crate::tf!("Não foi possível descarregar: {e}"), now);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if let Some(rx) = &self.studio.job {
            let mut fin = None;
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Step(s, p) => {
                        self.studio.step = s;
                        self.studio.progress = p;
                    }
                    Msg::Card(c) => self.studio.card = Some(c),
                    Msg::Cut(c) => self.studio.cut = Some(c),
                    Msg::Done(r) => fin = Some(*r),
                }
            }
            if let Some(r) = fin {
                self.studio.job = None;
                self.studio.cancel = None;
                match r {
                    Ok(a) => self.studio_show(a),
                    Err(e) => self.studio.error = Some(e),
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        if let Some(rx) = &self.studio.link_job {
            let mut fin = None;
            while let Ok(m) = rx.try_recv() {
                match m {
                    engine::LinkMsg::Step(s, p) => {
                        self.studio.link_step = s;
                        self.studio.link_progress = p;
                    }
                    engine::LinkMsg::Done(r) => fin = Some(r),
                }
            }
            if let Some(r) = fin {
                self.studio.link_job = None;
                self.studio.link_cancel = None;
                match r {
                    Ok((p, desc)) => {
                        self.studio.link.clear();
                        self.studio_set_file(p);
                        // the video's description often has the lyrics: offer them
                        if let Some(l) = desc.as_deref().and_then(studio::lyrics_from_description) {
                            self.studio.lyrics = l;
                            self.studio.lyrics_from_video = true;
                        }
                    }
                    Err(e) => self.studio.error = Some(e),
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if self.studio.lyr.tick(ctx) {
            self.studio_lyrics_found();
        }
        if let Some(rx) = &self.studio.picker {
            if let Ok(r) = rx.try_recv() {
                self.studio.picker = None;
                if let Some(p) = r {
                    self.studio_set_file(p);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        // a file dropped on the window
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let Some(p) = dropped.into_iter().find(|p| crate::sheet::kind_of(p) == crate::sheet::FileKind::Audio) {
            if self.studio.job.is_some() || self.studio.result.is_some() {
                self.toast(tr("O ficheiro abre quando fechar o Estúdio. Crie antes a música, se a quiser guardar."), now);
                self.to_open.push(p);
            } else {
                self.open_studio(Some(p));
            }
        }
        if self.studio.player.as_ref().is_some_and(|p| p.playing()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn studio_pick_file(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let f = rfd::FileDialog::new().add_filter("Áudio", &["mp3", "wav", "ogg", "flac", "m4a", "aac"]).pick_file();
            let _ = tx.send(f);
        });
        self.studio.picker = Some(rx);
    }

    fn studio_play(&mut self, from: Option<f32>) {
        let Some(path) = self.studio.path.clone() else { return };
        #[cfg(test)]
        self.studio.asked_play.push(from);
        if cfg!(test) {
            return;
        }
        if self.studio.player.is_none() {
            match crate::player::Player::open() {
                Ok(mut p) => {
                    p.load(&path);
                    self.studio.player = Some(p);
                }
                Err(_) => return,
            }
        }
        if let Some(p) = &mut self.studio.player {
            if p.loaded.as_deref() != Some(path.as_path()) {
                p.load(&path);
            }
            match from {
                Some(t) => {
                    p.seek(t);
                    p.set_playing(true);
                }
                None => p.set_playing(!p.playing()),
            }
        }
    }

    fn studio_stop_sound(&mut self) {
        if let Some(p) = &self.studio.player {
            p.set_playing(false);
        }
    }

    /// The finished song: chart text into the library, the recording attached.
    fn studio_create(&mut self, now: f64, text: String) {
        let id = self.lib.add_song(text);
        let dir = self.files_dir();
        let title = if self.studio.title.trim().is_empty() { "Palco" } else { self.studio.title.trim() };
        let whole = self.studio.path.as_ref().map(|p| (p.clone(), p.file_stem().and_then(|n| n.to_str()).unwrap_or(title).to_string()));
        let band = self.studio.band_file.as_ref().map(|p| (p.clone(), format!("{title} {}", tr("sem voz"))));
        let mut problem = None;
        for (src, name) in whole.into_iter().chain(band) {
            problem = self.lib.attach_copy(id, &src, &name, &dir).err().or(problem);
        }
        self.studio.drop_band();
        self.dirty = true;
        self.studio_stop_sound();
        self.studio = StudioState::default();
        self.pause_set();
        self.open_song(id, now);
        match problem {
            Some(e) => self.toast(crate::tf!("Erro: {e}"), now),
            None => self.toast(tr("Música criada a partir da gravação"), now),
        }
    }

    // ------------------------------------------------------------ screen

    pub(super) fn studio_view(&mut self, ctx: &egui::Context, now: f64) {
        self.studio_tick(ctx, now);
        egui::CentralPanel::default().frame(Frame::default().fill(WINDOW_BG).inner_margin(egui::Margin::same(18))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Estúdio IA")).size(24.0).strong().color(Color32::WHITE));
                if ui.available_width() > 480.0 {
                    ui.label(RichText::new(tr("de uma gravação a uma música com letra e acordes")).size(14.0).color(DARK_LABEL));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(tr("Fechar")).size(15.0)).min_size(vec2(90.0, 34.0))).clicked() {
                        if self.studio.job.is_some() {
                            self.studio.stop_job();
                        }
                        self.studio_stop_sound();
                        self.studio.open = false;
                    }
                });
            });
            ui.add_space(10.0);
            if self.studio.result.is_some() {
                // (what does not fit a low window is reached by scrolling)
                egui::ScrollArea::vertical().id_salt("studio_review").auto_shrink([false, false]).show(ui, |ui| self.studio_review(ui, now));
            } else if self.studio.job.is_some() {
                self.studio_running(ui, now);
            } else {
                self.studio_start_screen(ui, now);
            }
            #[cfg(test)]
            {
                let over = ui.min_rect().right() - ui.ctx().screen_rect().right() + 18.0;
                ui.ctx().data_mut(|d| d.insert_temp(Id::new("studio_over"), over));
            }
        });
    }

    fn studio_start_screen(&mut self, ui: &mut Ui, now: f64) {
        let missing = engine::missing_models(&models_dir());
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            // the recording
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(720.0), 150.0), Sense::click());
            let hover = resp.hovered() || ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            ui.painter().rect(r, CornerRadius::same(12), if hover { Color32::from_rgb(0x1F, 0x33, 0x31) } else { Color32::from_rgb(0x22, 0x22, 0x24) }, Stroke::new(2.0_f32, if hover { APP_COLOR } else { MENU_DARK_STROKE }), egui::StrokeKind::Inside);
            let (line1, line2) = match &self.studio.path {
                Some(p) => (p.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string(), tr("Clique para escolher outro ficheiro").to_string()),
                None => (tr("Largue aqui um MP3 ou WAV").to_string(), tr("ou clique para escolher um ficheiro").to_string()),
            };
            // (a long name ends in "…")
            let name = egui::WidgetText::from(RichText::new(line1).color(Color32::WHITE)).into_galley(ui, Some(egui::TextWrapMode::Truncate), r.width() - 24.0, FontId::proportional(20.0));
            ui.painter().galley(r.center() - vec2(0.0, 14.0) - name.size() / 2.0, name, Color32::WHITE);
            ui.painter().text(r.center() + vec2(0.0, 16.0), Align2::CENTER_CENTER, line2, FontId::proportional(14.0), DARK_LABEL);
            if resp.clicked() && self.studio.picker.is_none() {
                self.studio_pick_file();
            }
            ui.add_space(8.0);
            // or a link
            if self.studio.link_job.is_some() {
                ui.label(RichText::new(&self.studio.link_step).color(Color32::WHITE));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::ProgressBar::new(self.studio.link_progress).desired_width(ui.available_width().min(420.0)).show_percentage());
                    if ui.button(tr("Cancelar")).clicked() {
                        self.studio.stop_link();
                    }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    let edit = ui.add(egui::TextEdit::singleline(&mut self.studio.link).hint_text(tr("ou cole um link (YouTube ou outro site)")).desired_width(ui.available_width().min(470.0)));
                    let go = ui.add_enabled(engine::is_link(&self.studio.link), egui::Button::new(tr("Buscar o áudio"))).clicked()
                        || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && engine::is_link(&self.studio.link));
                    if go {
                        self.studio_fetch(self.studio.link.clone());
                    }
                });
                ui.label(RichText::new(tr("Use só gravações que tem o direito de usar (as regras do YouTube não permitem descarregar sem autorização).")).size(12.0).color(DARK_LABEL));
            }
            ui.add_space(12.0);
            if self.studio.path.is_some() {
                let names_w = (ui.available_width() - 140.0).min(420.0);
                egui::Grid::new("studio_names").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(tr("Título"));
                    ui.add(egui::TextEdit::singleline(&mut self.studio.title).desired_width(names_w));
                    ui.end_row();
                    ui.label(tr("Artista"));
                    ui.add(egui::TextEdit::singleline(&mut self.studio.artist).desired_width(names_w));
                    ui.end_row();
                    ui.label(tr("Língua da letra"));
                    egui::ComboBox::from_id_salt("studio_lang").selected_text(tr(LANGS[self.studio.lang].1)).show_ui(ui, |ui| {
                        for (i, (_, n)) in LANGS.iter().enumerate() {
                            ui.selectable_value(&mut self.studio.lang, i, tr(n));
                        }
                    });
                    ui.end_row();
                });
                ui.checkbox(&mut self.studio.keep_band, tr("Guardar também a gravação sem a voz (para acompanhamento)"));
                ui.add_space(4.0);
                if self.studio.lyrics_from_video && !self.studio.lyrics.trim().is_empty() {
                    ui.label(RichText::new(tr("Encontrei a letra na descrição do vídeo. Confira-a; se não estiver certa, apague-a e a app escreve a letra de ouvido.")).color(APP_COLOR));
                } else if self.studio.lyrics_web.is_some() && !self.studio.lyrics.trim().is_empty() {
                    ui.label(RichText::new(tr("Encontrei a letra na internet. Confira-a; se não estiver certa, apague-a e a app escreve a letra de ouvido.")).color(APP_COLOR));
                } else {
                    ui.label(tr("Letra (opcional)"));
                }
                ui.add(egui::TextEdit::multiline(&mut self.studio.lyrics).hint_text(tr("Se tiver a letra certa, cole-a aqui: uma linha por verso e uma linha em branco entre as partes. A app encaixa-a na gravação e põe os acordes por cima.")).desired_rows(5).desired_width(ui.available_width().min(620.0)));
                ui.add_space(4.0);
                self.studio_lyrics_search(ui);
                ui.add_space(8.0);
            }
            if let Some(e) = &self.studio.error {
                ui.label(RichText::new(crate::tf!("Não correu bem: {e}")).color(Color32::from_rgb(0xFF, 0x80, 0x70)));
            }
            if !missing.is_empty() {
                card(ui, |ui| {
                    let mb: u32 = missing.iter().map(|m| m.2).sum();
                    ui.label(RichText::new(tr("Primeiro é preciso descarregar os modelos de IA")).size(16.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new(crate::tf!("Um separa a voz dos instrumentos, outro escreve a letra e outro reconhece os acordes. São cerca de {mb} MB, só uma vez; depois tudo funciona sem internet, neste computador.")).color(DARK_LABEL));
                    if self.studio.download.is_some() {
                        ui.add(egui::ProgressBar::new(self.studio.dl_progress).show_percentage());
                        if ui.button(tr("Cancelar")).clicked() {
                            if let Some(c) = self.studio.dl_cancel.take() {
                                c.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                            self.studio.download = None;
                        }
                    } else if primary_button(ui, &crate::tf!("Descarregar modelos ({mb} MB)"), APP_COLOR) {
                        let c = Arc::new(AtomicBool::new(false));
                        self.studio.download = Some(engine::download_models(models_dir(), c.clone()));
                        self.studio.dl_cancel = Some(c);
                        self.studio.dl_progress = 0.0;
                    }
                });
            } else if self.studio.path.is_some() && primary_button(ui, tr("Analisar a gravação"), APP_COLOR) {
                self.studio_start(now);
            }
            ui.add_space(14.0);
            ui.label(RichText::new(tr("O que acontece: a voz é separada dos instrumentos, a letra é escrita a partir da voz, e o tempo, o tom e os acordes saem dos instrumentos. Depois mostro-lhe as partes que encontrei e pergunto-lhe pelo refrão; com o rato marca as partes que faltarem.")).size(13.0).color(DARK_LABEL));
        });
    }

    /// Fetch the audio of a link, with the yt-dlp the person installed.
    fn studio_fetch(&mut self, link: String) {
        let c = Arc::new(AtomicBool::new(false));
        let out = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("com.tmalaca.palco").join("gravacoes");
        self.studio.link_job = Some(engine::fetch_link(link, out, c.clone()));
        self.studio.link_cancel = Some(c);
        self.studio.link_step = tr("A preparar…").into();
        self.studio.link_progress = 0.0;
        self.studio.error = None;
    }

    fn studio_running(&mut self, ui: &mut Ui, now: f64) {
        ui.set_max_width(ui.available_width().min(720.0));
        card(ui, |ui| {
            ui.label(RichText::new(tr(self.studio.step)).size(18.0).color(Color32::WHITE));
            ui.add(egui::ProgressBar::new(self.studio.progress).show_percentage().animate(true));
            let el = now - self.studio.started;
            if self.studio.progress > 0.05 {
                let left = el / self.studio.progress as f64 * (1.0 - self.studio.progress as f64);
                ui.label(RichText::new(crate::tf!("Falta cerca de {t}", t = mmss(left as f32))).color(DARK_LABEL));
            }
            match &self.studio.card {
                Some(Some(name)) => {
                    ui.label(RichText::new(crate::tf!("A usar a placa gráfica: {name}")).size(13.0).color(DARK_LABEL));
                }
                Some(None) => {
                    ui.label(RichText::new(tr("A usar o processador (sem placa gráfica demora mais)")).size(13.0).color(DARK_LABEL));
                }
                None => {}
            }
            if ui.button(tr("Cancelar")).clicked() {
                self.studio.stop_job();
            }
        });
    }

    /// The song's timeline: parts, chords, the wave with the voice, time
    /// marks, the chosen stretch and where the playing is; zoomed as set.
    fn paint_timeline(&self, ui: &mut Ui, a: &Analysis, pos: Option<f32>) -> (View, egui::Response) {
        let dur = a.duration.max(0.1);
        let w = ui.available_width();
        let zoom = self.studio.zoom.clamp(1.0, MAX_ZOOM);
        let vd = dur / zoom;
        let t0 = self.studio.view_t0.clamp(0.0, (dur - vd).max(0.0));
        let (r, resp) = ui.allocate_exact_size(vec2(w, 210.0), Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(0x1B, 0x1B, 0x1D));
        let band = Rect::from_min_size(r.min, vec2(w, 30.0));
        let chord_row = Rect::from_min_size(pos2(r.left(), band.bottom()), vec2(w, 22.0));
        let wave = Rect::from_min_max(pos2(r.left(), chord_row.bottom() + 4.0), pos2(r.right(), r.bottom() - 18.0));
        let v = View { r, band, t0, vd, dur, zoom };
        let x_of = |t: f32| v.x_of(t);
        let t_of = |x: f32| v.t_of(x);
        // parts
        let titles = studio::section_titles(&a.sections, |p| p.title(&a.part_names, |n| tr(n).to_string()));
        for (i, s) in a.sections.iter().enumerate() {
            let rr = Rect::from_min_max(pos2(x_of(s.start), band.top()), pos2(x_of(s.end), band.bottom()));
            p.rect_filled(rr.shrink2(vec2(1.0, 2.0)), CornerRadius::same(5), part_color(s.part));
            p.with_clip_rect(rr.shrink(3.0)).text(pos2(rr.left() + 6.0, rr.center().y), Align2::LEFT_CENTER, &titles[i], FontId::proportional(13.0), Color32::BLACK);
            p.rect_filled(Rect::from_min_max(pos2(rr.left(), wave.top()), pos2(rr.right(), wave.bottom())), CornerRadius::ZERO, part_color(s.part).gamma_multiply(0.12));
        }
        // chords
        let mut last_x = f32::MIN;
        for c in &a.chords {
            let x = x_of(c.start);
            p.line_segment([pos2(x, chord_row.top() + 2.0), pos2(x, wave.bottom())], Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
            if x - last_x > 26.0 {
                p.text(pos2(x + 2.0, chord_row.center().y), Align2::LEFT_CENTER, studio::chord_name(c, a.key), FontId::proportional(12.0), Color32::from_rgb(0x9F, 0xE8, 0xDF));
                last_x = x;
            }
        }
        // waveform and voice
        let mid = wave.center().y;
        let h = wave.height() / 2.0;
        for xi in 0..w as usize {
            let (ta, tb) = (t_of(r.left() + xi as f32), t_of(r.left() + xi as f32 + 1.0));
            let (i0, i1) = ((ta / studio::PEAK_DT) as usize, ((tb / studio::PEAK_DT) as usize + 1));
            let pk = a.peaks.get(i0..i1.min(a.peaks.len())).map(|s| s.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
            let vc = a.voice.get(i0..i1.min(a.voice.len())).map(|s| s.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
            let x = r.left() + xi as f32 + 0.5;
            p.line_segment([pos2(x, mid - pk * h), pos2(x, mid + pk * h)], Stroke::new(1.0_f32, Color32::from_gray(110)));
            if vc > 0.05 {
                p.line_segment([pos2(x, mid - vc * h * 0.8), pos2(x, mid + vc * h * 0.8)], Stroke::new(1.0_f32, APP_COLOR.gamma_multiply(0.75)));
            }
        }
        // time marks, about one per 90 px
        let step = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0].into_iter().find(|s| s / vd * w >= 90.0).unwrap_or(60.0);
        let mut t = (t0 / step).floor() * step;
        while t < (t0 + vd).min(dur) {
            let x = x_of(t);
            p.text(pos2(x + 2.0, r.bottom() - 9.0), Align2::LEFT_CENTER, mmss(t), FontId::proportional(11.0), DARK_LABEL);
            p.line_segment([pos2(x, r.bottom() - 18.0), pos2(x, r.bottom() - 12.0)], Stroke::new(1.0_f32, DARK_LABEL));
            t += step;
        }
        // selection
        if let Some((s, e)) = self.studio.selection.filter(|_| self.studio.placing.is_none()) {
            let sr = Rect::from_min_max(pos2(x_of(s), band.top()), pos2(x_of(e), r.bottom() - 18.0));
            p.rect_filled(sr, CornerRadius::same(3), Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 34));
            p.rect_stroke(sr, CornerRadius::same(3), Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Inside);
        }
        // playhead
        if let Some(pt) = pos {
            let x = x_of(pt);
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(0xFF, 0x50, 0x50)));
        }
        (v, resp)
    }

    /// The mouse wheel over the timeline zooms around the pointer, sideways (or
    /// with Shift) it moves along; while playing the view follows; when zoomed,
    /// a thin bar shows the whole song and the part shown (drag or click it).
    /// Gives the zoom and first second wanted.
    fn timeline_wheel(&self, ui: &mut Ui, resp: &egui::Response, v: &View, a: &Analysis, pos: Option<f32>) -> (f32, f32) {
        let (r, w, dur) = (v.r, v.r.width(), v.dur);
        let mut new_zoom = v.zoom;
        let mut new_t0 = v.t0;
        if let Some(hp) = resp.hover_pos() {
            let (d, zd, shift) = ui.input_mut(|i| {
                let d = i.smooth_scroll_delta;
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                (d, i.zoom_delta(), i.modifiers.shift)
            });
            let (dx, dy) = if shift { (d.x + d.y, 0.0) } else { (d.x, d.y) };
            let factor = (dy / 200.0).exp() * zd;
            if (factor - 1.0).abs() > 1e-4 {
                let at = v.t_of(hp.x);
                new_zoom = (v.zoom * factor).clamp(1.0, MAX_ZOOM);
                new_t0 = at - (hp.x - r.left()) / w * (dur / new_zoom);
            }
            if dx != 0.0 {
                new_t0 -= dx / w * (dur / new_zoom);
            }
        }
        if let Some(pt) = pos.filter(|_| self.studio.player.as_ref().is_some_and(|p| p.playing()) && self.studio.part_drag.is_none()) {
            if pt > v.t0 + v.vd * 0.95 || pt < v.t0 {
                new_t0 = pt - v.vd * 0.1;
            }
        }
        if v.zoom > 1.0 {
            let (orr, oresp) = ui.allocate_exact_size(vec2(w, 14.0), Sense::click_and_drag());
            let op = ui.painter_at(orr);
            let ox = |t: f32| orr.left() + t / dur * w;
            for sct in &a.sections {
                op.rect_filled(Rect::from_min_max(pos2(ox(sct.start), orr.top() + 3.0), pos2(ox(sct.end), orr.bottom() - 3.0)), CornerRadius::ZERO, part_color(sct.part).gamma_multiply(0.6));
            }
            let win = Rect::from_min_max(pos2(ox(v.t0), orr.top()), pos2(ox(v.t0 + v.vd), orr.bottom()));
            op.rect_stroke(win, CornerRadius::same(3), Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Inside);
            if let Some(pp) = oresp.interact_pointer_pos().filter(|_| oresp.dragged() || oresp.clicked()) {
                new_t0 = (pp.x - orr.left()) / w * dur - v.vd / 2.0;
            }
            if oresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        (new_zoom, new_t0)
    }

    fn set_view(&mut self, ui: &Ui, v: &View, zoom: f32, t0: f32) {
        if zoom != v.zoom || t0 != v.t0 {
            self.studio.zoom = zoom;
            self.studio.view_t0 = t0.clamp(0.0, (v.dur - v.dur / zoom).max(0.0));
            ui.ctx().request_repaint();
        }
    }

    /// Before the song is made: the chart with each chord in a box to drag
    /// (finger or mouse) onto the syllable where it really changes.
    fn studio_placing(&mut self, ui: &mut Ui, now: f64) {
        let Some(mut text) = self.studio.placing.take() else { return };
        Frame::default().fill(Color32::from_rgb(0x2B, 0x26, 0x18)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr("Confira os acordes: arraste-os para a sílaba onde mudam, clique por cima de uma sílaba para adicionar um e no × para remover. Pode ouvir a gravação enquanto acerta.")).size(15.0).color(Color32::from_rgb(0xFF, 0xE0, 0xA0)));
        });
        ui.add_space(6.0);
        let mut done = false;
        let mut back = false;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, tr("Está certo, criar a música"), APP_COLOR) {
                done = true;
            }
            if ui.add(egui::Button::new(tr("Voltar")).min_size(vec2(110.0, 34.0))).clicked() {
                back = true;
            }
            let playing = self.studio.player.as_ref().is_some_and(|p| p.playing());
            if ui.add(egui::Button::new(if playing { tr("Parar") } else { tr("Ouvir") }).min_size(vec2(110.0, 34.0))).clicked() {
                self.studio_play(None);
            }
            ui.add_space(12.0);
            let keys = !ui.ctx().wants_keyboard_input();
            self.studio.place_hist.buttons(ui, &mut text, keys);
        });
        ui.add_space(6.0);
        // the recording: where it is playing (click to play from there), zoom
        let pos = self.studio.player.as_ref().filter(|pl| pl.loaded.is_some()).map(|pl| pl.position().0);
        let mut sung = None;
        if let Some(a) = self.studio.result.take() {
            let (v, resp) = self.paint_timeline(ui, &a, pos);
            let (mut zoom, mut t0) = self.timeline_wheel(ui, &resp, &v, &a, pos);
            if resp.clicked() {
                if let Some(pp) = resp.interact_pointer_pos() {
                    self.studio_play(Some(v.t_of(pp.x)));
                }
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(pt) = pos {
                    ui.label(RichText::new(format!("{} / {}", mmss(pt), mmss(v.dur))).color(DARK_LABEL));
                }
                ui.label(RichText::new(tr("Clique na onda para ouvir a partir daí; a palavra cantada fica marcada a amarelo.")).size(12.0).color(DARK_LABEL));
                ui.add_space(12.0);
                zoom_buttons(ui, &v, &mut zoom, &mut t0);
            });
            self.set_view(ui, &v, zoom, t0);
            // the word being sung, while playing
            if let Some(pt) = pos.filter(|_| self.studio.player.as_ref().is_some_and(|p| p.playing())) {
                let heard: Vec<(String, f32, f32)> = a.words.iter().map(|w| (w.text.clone(), w.start, w.end)).collect();
                sung = super::chordmove::sung_at(&super::chordmove::word_times(&text, &heard), pt);
                ui.ctx().request_repaint();
            }
            self.studio.result = Some(a);
            ui.add_space(6.0);
        }
        egui::ScrollArea::both().id_salt("studio_placing").auto_shrink([false, false]).min_scrolled_height(300.0).show(ui, |ui| {
            Frame::default().fill(Color32::from_rgb(0xF4, 0xF4, 0xF4)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let before = text.clone();
                if super::chordmove::editor_singing(ui, "studio", &mut text, false, sung) {
                    self.studio.place_hist.changed(before, now, None);
                }
                // a chord touched: the recording plays from a moment before it
                if let Some((line, at)) = super::chordmove::take_picked(ui, "studio") {
                    let t = self.studio.result.as_ref().and_then(|a| {
                        let heard: Vec<(String, f32, f32)> = a.words.iter().map(|w| (w.text.clone(), w.start, w.end)).collect();
                        super::chordmove::time_of_letter(&super::chordmove::word_times(&text, &heard), line, at)
                    });
                    if let Some(t) = t {
                        self.studio_play(Some((t - 1.0).max(0.0)));
                    }
                }
            });
        });
        if done {
            self.studio_create(now, text);
        } else if back {
            if let Some(p) = &mut self.studio.placed {
                p.1 = text;
            }
        } else {
            self.studio.placing = Some(text);
        }
    }

    fn studio_review(&mut self, ui: &mut Ui, now: f64) {
        // the space bar plays and pauses (unless a text box is being typed in)
        if !ui.ctx().wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space)) {
            self.studio_play(None);
        }
        if self.studio.placing.is_some() {
            self.studio_placing(ui, now);
            return;
        }
        let Some(mut a) = self.studio.result.take() else { return };
        let dur = a.duration.max(0.1);
        // for undo: the parts and words as the frame began
        let start = (a.sections.clone(), a.words.clone(), self.studio.lyrics_used);
        // a whole drag is one step, kept when it ends
        let mut dragged = None;
        let mut undone = false;
        // facts and names
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Título"));
            ui.add(egui::TextEdit::singleline(&mut self.studio.title).desired_width(260.0));
            ui.label(tr("Artista"));
            ui.add(egui::TextEdit::singleline(&mut self.studio.artist).desired_width(200.0));
            ui.add_space(12.0);
            ui.label(RichText::new(crate::tf!("Tom {k}  ·  {t} BPM  ·  {m}/4", k = studio::key_name(a.key), t = a.tempo.round() as i32, m = a.meter)).size(15.0).color(APP_COLOR));
            ui.add_space(8.0);
            ui.label(tr("Tom"));
            if ui.small_button("−").on_hover_text(tr("Um semitom abaixo")).clicked() {
                studio::transpose(&mut a, -1);
            }
            if ui.small_button("+").on_hover_text(tr("Um semitom acima")).clicked() {
                studio::transpose(&mut a, 1);
            }
            if ui.small_button(tr("Relativa")).on_hover_text(tr("Trocar entre maior e relativa menor")).clicked() {
                studio::relative_key(&mut a);
            }
            ui.add_space(6.0);
            ui.label("BPM");
            if ui.small_button("½").on_hover_text(tr("Meio tempo")).clicked() {
                studio::halve_tempo(&mut a);
            }
            if ui.small_button("×2").on_hover_text(tr("Dobro do tempo")).clicked() {
                studio::double_tempo(&mut a);
            }
            if ui.small_button("−1").on_hover_text(tr("Diminuir um BPM")).clicked() {
                studio::nudge_tempo(&mut a, -1.0);
            }
            if ui.small_button("+1").on_hover_text(tr("Aumentar um BPM")).clicked() {
                studio::nudge_tempo(&mut a, 1.0);
            }
            ui.add_space(6.0);
            ui.label(tr("Compasso"));
            for m in [3usize, 4] {
                if ui.selectable_label(a.meter == m, format!("{m}/4")).clicked() {
                    studio::set_meter(&mut a, m);
                }
            }
        });
        ui.add_space(6.0);
        // the question
        let chorus: Vec<Section> = a.sections.iter().filter(|s| s.part == Part::Chorus).cloned().collect();
        let banner = |ui: &mut Ui, text: &str| {
            Frame::default().fill(Color32::from_rgb(0x2B, 0x26, 0x18)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(text).size(15.0).color(Color32::from_rgb(0xFF, 0xE0, 0xA0)));
            });
        };
        if let Some(c) = &self.studio.cut {
            banner(ui, c);
        }
        if !self.studio.chorus_answered && !chorus.is_empty() {
            let times: Vec<String> = chorus.iter().map(|s| format!("{}–{}", mmss(s.start), mmss(s.end))).collect();
            banner(ui, &crate::tf!("Acho que o refrão é a parte a laranja ({t}). Está certo?", t = times.join(", ")));
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, tr("Sim, é o refrão"), APP_COLOR) {
                    self.studio.chorus_answered = true;
                }
                if ui.add(egui::Button::new(tr("Ouvir")).min_size(vec2(80.0, 32.0))).clicked() {
                    let t = chorus[0].start;
                    self.studio_play(Some(t));
                }
                if ui.add(egui::Button::new(tr("Não, vou marcá-lo eu")).min_size(vec2(160.0, 32.0))).clicked() {
                    for s in a.sections.iter_mut().filter(|s| s.part == Part::Chorus) {
                        s.part = Part::Verse;
                    }
                    self.studio.chorus_answered = true;
                    self.studio.note = Some(tr("Arraste com o rato sobre a onda, no sítio do refrão, e carregue em «Refrão».").into());
                }
            });
        } else if chorus.is_empty() && !a.chorus_found && !a.words.is_empty() && self.studio.note.is_none() {
            banner(ui, tr("Não encontrei um refrão que se repita. Se houver, arraste com o rato sobre a onda nesse sítio e carregue em «Refrão»."));
        } else {
            banner(ui, self.studio.note.as_deref().unwrap_or(tr("Na faixa colorida, arraste uma parte ou a sua borda para a mudar de sítio ou de tamanho: as do lado encolhem ou crescem com ela. Clique numa parte para a escolher inteira, ou arraste sobre a onda para escolher um trecho e dizer que parte é.")));
        }
        ui.add_space(8.0);

        // the timeline (zoomed: `vd` seconds shown from `t0`)
        let pos = self.studio.player.as_ref().filter(|pl| pl.loaded.is_some()).map(|pl| pl.position().0);
        let (v, resp) = self.paint_timeline(ui, &a, pos);
        let band = v.band;
        #[cfg(test)]
        {
            self.studio.band_at = Some(band);
        }
        let x_of = |t: f32| v.x_of(t);
        let t_of = |x: f32| v.t_of(x);
        // mouse: in the coloured band, drag a part or its edge (the parts next
        // to it follow); below it, drag = choose a stretch; click on the band =
        // that part; click below = play from there
        let snap = |t: f32| a.beats.iter().copied().min_by(|x, y| (x - t).abs().partial_cmp(&(y - t).abs()).unwrap_or(std::cmp::Ordering::Equal)).filter(|b| (b - t).abs() < 0.6).unwrap_or(t);
        let grab_at = |pp: egui::Pos2| -> Option<studio::PartGrab> {
            if !band.contains(pp) {
                return None;
            }
            // an edge within 6 px; where two parts touch, the left one's end
            let near = |t: f32| (x_of(t) - pp.x).abs() <= 6.0;
            for (i, s) in a.sections.iter().enumerate() {
                if near(s.end) {
                    return Some(studio::PartGrab::End(i));
                }
                if near(s.start) && !(i > 0 && (a.sections[i - 1].end - s.start).abs() < 0.05) {
                    return Some(studio::PartGrab::Start(i));
                }
            }
            let t = t_of(pp.x);
            a.sections.iter().position(|s| t >= s.start && t < s.end).map(studio::PartGrab::Move)
        };
        if let Some(hp) = resp.hover_pos() {
            match (self.studio.part_drag.as_ref().map(|d| d.0), grab_at(hp)) {
                (Some(studio::PartGrab::Move(_)), _) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing),
                (Some(_), _) | (None, Some(studio::PartGrab::Start(_) | studio::PartGrab::End(_))) => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal),
                (None, Some(studio::PartGrab::Move(_))) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                _ => {}
            }
        }
        if resp.drag_started() {
            // where the button went down, not where the drag was noticed
            if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                match grab_at(pp) {
                    Some(g) => {
                        self.studio.part_drag = Some((g, t_of(pp.x), a.sections.clone()));
                        self.studio.offer = None;
                    }
                    None => self.studio.drag_from = Some(t_of(pp.x)),
                }
            }
        }
        if let (Some((g, from, orig)), Some(pp)) = (&self.studio.part_drag, resp.interact_pointer_pos()) {
            if resp.dragged() || resp.drag_stopped() {
                a.sections = studio::drag_part(orig, *g, t_of(pp.x) - from, dur, snap);
                self.studio.selection = None;
            }
        }
        if let Some((_, _, orig)) = self.studio.part_drag.take_if(|_| resp.drag_stopped()) {
            dragged = Some(orig);
            self.studio.note = Some(tr("Pode continuar a arrastar as partes e as bordas; as do lado acompanham.").into());
        }
        if let (Some(from), Some(pp)) = (self.studio.drag_from, resp.interact_pointer_pos()) {
            if resp.dragged() {
                let to = t_of(pp.x);
                self.studio.selection = Some((from.min(to), from.max(to)));
            }
        }
        if resp.drag_stopped() {
            self.studio.drag_from = None;
            // edges on the nearest beat
            if let Some((s, e)) = self.studio.selection {
                let (s, e) = (snap(s), snap(e));
                self.studio.selection = if e - s > 0.4 { Some((s, e)) } else { None };
            }
        }
        if resp.clicked() {
            if let Some(pp) = resp.interact_pointer_pos() {
                let t = t_of(pp.x);
                if band.contains(pp) {
                    self.studio.selection = a.sections.iter().find(|s| t >= s.start && t < s.end).map(|s| (s.start, s.end));
                } else {
                    self.studio_play(Some(t));
                }
            }
        }
        let (mut new_zoom, mut new_t0) = self.timeline_wheel(ui, &resp, &v, &a, pos);
        // transport
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let playing = self.studio.player.as_ref().is_some_and(|p| p.playing());
            if ui.add(egui::Button::new(RichText::new(if playing { tr("⏸ Pausa") } else { tr("▶ Ouvir") }).size(15.0)).min_size(vec2(100.0, 32.0))).clicked() {
                self.studio_play(None);
            }
            if let Some(pt) = pos {
                ui.label(RichText::new(format!("{} / {}", mmss(pt), mmss(dur))).color(DARK_LABEL));
            }
            ui.label(RichText::new(tr("Clique na onda para ouvir a partir daí.")).size(12.0).color(DARK_LABEL));
            ui.add_space(12.0);
            zoom_buttons(ui, &v, &mut new_zoom, &mut new_t0);
            ui.add_space(12.0);
            // a new part: two bars from where the song is (or what is shown),
            // to say what it is and stretch by dragging its edges
            if ui.button(tr("+ Nova parte")).on_hover_text(tr("Escolhe dois compassos a partir de onde a música vai; diga que parte é (ou dê-lhe um nome) e depois arraste as bordas")).clicked() {
                let bar = if a.tempo > 0.0 { 60.0 / a.tempo * a.meter.max(1) as f32 } else { 2.0 };
                let from = snap(pos.unwrap_or(v.t0 + v.vd * 0.25).clamp(0.0, (dur - bar).max(0.0)));
                let to = snap((from + 2.0 * bar).min(dur));
                self.studio.selection = Some((from, to));
                self.studio.note = Some(tr("Escolhido um trecho de dois compassos: diga em baixo que parte é. Também pode arrastar sobre a onda para escolher outro trecho.").into());
            }
            ui.add_space(8.0);
            let mut cur = (a.sections.clone(), a.words.clone(), self.studio.lyrics_used);
            let keys = !ui.ctx().wants_keyboard_input() && self.studio.part_drag.is_none();
            if self.studio.parts_hist.buttons(ui, &mut cur, keys) {
                (a.sections, a.words, self.studio.lyrics_used) = cur;
                self.studio.note = None;
                undone = true;
                self.studio.selection = None;
                self.studio.offer = None;
            }
        });
        self.set_view(ui, &v, new_zoom, new_t0);
        // what is the chosen stretch?
        if let Some((s, e)) = self.studio.selection {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(crate::tf!("Trecho {a}–{b}: é", a = mmss(s), b = mmss(e))).size(15.0).color(Color32::WHITE));
                // the usual parts, then the ones the person named
                let kinds: Vec<Part> = Part::ALL.iter().copied().chain((0..a.part_names.len()).map(|i| Part::Custom(i as u8))).collect();
                for part in kinds {
                    let label = part.title(&a.part_names, |n| tr(n).to_string());
                    let b = egui::Button::new(RichText::new(label).size(14.0).color(Color32::BLACK)).fill(part_color(part)).min_size(vec2(70.0, 30.0));
                    if ui.add(b).clicked() {
                        // only the stretch chosen changes; the other places where the
                        // part seems to come back are offered, not marked
                        studio::set_part(&mut a.sections, s, e, part);
                        let joined = a.sections.iter().any(|x| x.part == part && x.start <= s + 0.05 && x.end >= e - 0.05 && (x.start < s - 0.05 || x.end > e + 0.05));
                        self.studio.offer = None;
                        if matches!(part, Part::Chorus | Part::PreChorus) && !joined {
                            let others: Vec<(f32, f32)> = similar_ranges(&a, s, e).into_iter().filter(|(os, oe)| !a.sections.iter().any(|x| x.part == part && x.start <= os + 0.5 && x.end >= oe - 0.5)).collect();
                            if !others.is_empty() {
                                self.studio.offer = Some((part, others));
                            }
                        }
                        if part == Part::Chorus {
                            self.studio.chorus_answered = true;
                        }
                        self.studio.note = None;
                        self.studio.selection = None;
                    }
                }
                // a part of a kind not on the list ("Interlúdio", "Rap"…)
                ui.add(egui::TextEdit::singleline(&mut self.studio.new_part).hint_text(tr("Outra parte…")).desired_width(120.0));
                let name = self.studio.new_part.trim().to_string();
                if ui.add_enabled(!name.is_empty() && a.part_names.len() < 40, egui::Button::new(tr("Marcar com este nome"))).clicked() {
                    let i = match a.part_names.iter().position(|n| n.to_lowercase() == name.to_lowercase()) {
                        Some(i) => i,
                        None => {
                            a.part_names.push(name.clone());
                            a.part_names.len() - 1
                        }
                    };
                    studio::set_part(&mut a.sections, s, e, Part::Custom(i as u8));
                    self.studio.new_part.clear();
                    self.studio.offer = None;
                    self.studio.selection = None;
                    self.studio.note = None;
                }
                if ui.button(tr("Ouvir o trecho")).clicked() {
                    self.studio_play(Some(s));
                }
                // a whole part chosen: it can go (the part before takes its place)
                if let Some(i) = a.sections.iter().position(|p| (p.start - s).abs() < 0.05 && (p.end - e).abs() < 0.05).filter(|_| a.sections.len() > 1) {
                    if ui.button(tr("Apagar esta parte")).clicked() {
                        studio::remove_part(&mut a.sections, i);
                        self.studio.offer = None;
                        self.studio.selection = None;
                        self.studio.note = Some(tr("Parte apagada: a parte do lado ocupou o lugar dela.").into());
                    }
                }
            });
        }
        // the other places offered after marking a chorus
        if let Some((part, others)) = self.studio.offer.clone() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let times: Vec<String> = others.iter().map(|(a, b)| format!("{}–{}", mmss(*a), mmss(*b))).collect();
                ui.label(RichText::new(crate::tf!("Parece voltar em {t}.", t = times.join(", "))).color(Color32::WHITE));
                if ui.add(egui::Button::new(RichText::new(crate::tf!("Marcar também como {p}", p = tr(part.name()))).color(Color32::BLACK)).fill(part_color(part))).clicked() {
                    for (os, oe) in &others {
                        studio::set_part(&mut a.sections, *os, *oe, part);
                    }
                    self.studio.offer = None;
                }
                if ui.button(tr("Não")).clicked() {
                    self.studio.offer = None;
                }
            });
        }
        ui.add_space(8.0);
        // the right lyrics
        egui::CollapsingHeader::new(if self.studio.lyrics_used && self.studio.lyrics_from_video { tr("Letra (da descrição do vídeo)") } else if self.studio.lyrics_used && self.studio.lyrics_web.is_some() { tr("Letra (encontrada na internet)") } else if self.studio.lyrics_used { tr("Letra (a sua)") } else if ui.available_width() < 460.0 { tr("Letra (opcional)") } else { tr("Tem a letra certa? Cole-a aqui ou procure-a online") }).id_salt("studio_lyrics").default_open(false).show(ui, |ui| {
            ui.label(RichText::new(tr("Uma linha por verso e uma linha em branco entre as partes (pode escrever o nome da parte por cima, ex.: «Refrão:»). Cada palavra é encaixada no sítio onde foi cantada.")).size(12.0).color(DARK_LABEL));
            egui::ScrollArea::vertical().id_salt("studio_lyrics_text").max_height(160.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.studio.lyrics).desired_rows(6).desired_width(f32::INFINITY));
            });
            let chosen = self.studio_lyrics_search(ui);
            ui.horizontal_wrapped(|ui| {
                if (primary_button(ui, tr("Usar esta letra"), APP_COLOR) || chosen) && !self.studio.lyrics.trim().is_empty() {
                    use_lyrics(&mut a, &self.studio.heard, &self.studio.lyrics);
                    self.studio.lyrics_used = true;
                    self.studio.offer = None;
                    self.studio.chorus_answered = !a.chorus_found;
                    self.studio.note = None;
                    self.studio.selection = None;
                }
                if self.studio.lyrics_used && ui.button(tr("Voltar à letra que ouvi")).clicked() {
                    use_lyrics(&mut a, &self.studio.heard, "");
                    self.studio.lyrics_used = false;
                    self.studio.offer = None;
                    self.studio.chorus_answered = !a.chorus_found;
                    self.studio.note = None;
                    self.studio.selection = None;
                }
            });
        });
        ui.add_space(6.0);
        // the chart as it will be
        let text = studio::chart(&a, &self.studio.title, &self.studio.artist, |p| p.title(&a.part_names, |n| tr(n).to_string()));
        let mut keep = true;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, tr("Criar a música"), APP_COLOR) {
                // first the check of where the chords fall (or to put them by hand)
                if a.chords.is_empty() && a.words.is_empty() {
                    self.studio_create(now, text.clone());
                    keep = false;
                } else {
                    self.studio_stop_sound();
                    // the chords put by hand before are still there, if the chart is the same
                    // (the title may have been corrected meanwhile)
                    let split = |t: &str| {
                        let l: Vec<&str> = t.split('\n').collect();
                        let n = crate::formats::body_start(t);
                        (l[..n].join("\n"), l[n..].join("\n"))
                    };
                    match self.studio.placed.as_ref().filter(|p| split(&p.0).1 == split(&text).1) {
                        Some(p) => {
                            // an undo would bring the old title back
                            if split(&p.0).0 != split(&text).0 {
                                self.studio.place_hist.clear();
                            }
                            self.studio.placing = Some(format!("{}\n{}", split(&text).0, split(&p.1).1));
                        }
                        None => {
                            self.studio.placing = Some(text.clone());
                            self.studio.placed = Some((text.clone(), text.clone()));
                            self.studio.place_hist.clear();
                        }
                    }
                }
            }
            if ui.add(egui::Button::new(tr("Analisar outra gravação")).min_size(vec2(170.0, 34.0))).clicked() {
                self.studio_stop_sound();
                self.studio.drop_band();
                let (lang, keep_band) = (self.studio.lang, self.studio.keep_band);
                self.studio = StudioState { open: true, lang, keep_band, ..Default::default() };
                keep = false;
            }
            ui.label(RichText::new(tr("Depois pode corrigir a letra e os acordes no editor, como em qualquer música.")).size(12.0).color(DARK_LABEL));
        });
        ui.add_space(6.0);
        Frame::default().fill(Color32::from_rgb(0xEE, 0xEE, 0xEE)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&text).font(FontId::monospace(14.0)).color(Color32::from_gray(25)));
        });
        if !undone && self.studio.part_drag.is_none() {
            let start = (dragged.unwrap_or(start.0), start.1, start.2);
            let now_state = (a.sections.clone(), a.words.clone(), self.studio.lyrics_used);
            self.studio.parts_hist.watch(&start, &now_state, now, None);
        }
        if keep {
            self.studio.result = Some(a);
        }
    }
}

#[cfg(test)]
#[path = "tests_studio.rs"]
mod tests_studio;

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer(h: &mut egui_kittest::Harness<'_, PalcoApp>, p: egui::Pos2, pressed: Option<bool>) {
        h.input_mut().events.push(Event::PointerMoved(p));
        if let Some(pressed) = pressed {
            h.input_mut().events.push(Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(1);
    }

    #[test]
    fn a_dragged_part_and_its_undo() {
        let mut h = crate::app::tests::app();
        h.state_mut().studio_example(false);
        h.run_steps(3);
        let parts = |h: &egui_kittest::Harness<'_, PalcoApp>| h.state().studio.result.as_ref().unwrap().sections.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>();
        let before = parts(&h);
        let band = h.state().studio.band_at.unwrap();
        // the verse's end, a quarter of the song later
        let at = |t: f32| pos2(band.left() + t / 40.0 * band.width(), band.center().y);
        pointer(&mut h, at(20.0), Some(true));
        for t in [22.0, 26.0, 30.0] {
            pointer(&mut h, at(t), None);
            // a pause longer than a step of typing: the harness counts 1/60 s a frame
            h.run_steps(80);
        }
        pointer(&mut h, at(30.0), Some(false));
        h.run_steps(2);
        assert_eq!(parts(&h), vec![(0.0, 8.0), (8.0, 30.0), (30.0, 40.0)]);
        h.input_mut().events.push(Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
        h.run_steps(2);
        assert_eq!(parts(&h), before, "one undo takes the whole drag back");
        assert!(!h.state().studio.parts_hist.can_undo());
    }

    #[test]
    fn a_finished_analysis_waits_for_its_song_before_another_recording() {
        let mut h = crate::app::tests::app();
        h.state_mut().studio_example(false);
        let other = std::env::temp_dir().join("outra.mp3");
        let chart = std::env::temp_dir().join(format!("palco-open-{}.cho", crate::sync::new_uid()));
        std::fs::write(&chart, "{title: Com a gravação}\n\n[C]la\n").unwrap();
        let songs = h.state().lib.songs.len();
        for file in [chart.clone(), other.clone()] {
            h.state_mut().to_open.push(file);
            h.run_steps(3);
        }
        assert!(h.state().studio.result.is_some() && h.state().studio.title == "Exemplo");
        h.state_mut().studio.open = false;
        h.run_steps(3);
        assert!(h.state().to_open.is_empty() && h.state().studio.path == Some(other));
        assert_eq!(h.state().lib.songs.len(), songs + 1, "the chart that waited too");
        std::fs::remove_file(chart).unwrap();
    }

    #[test]
    fn space_in_the_studio_leaves_the_song_behind_it_alone() {
        let mut h = crate::app::tests::app();
        h.state_mut().studio_example(false);
        h.state_mut().studio.path = None;
        h.state_mut().studio.result = None;
        h.run_steps(2);
        let before = h.state().current;
        for _ in 0..6 {
            for pressed in [true, false] {
                h.input_mut().events.push(Event::Key { key: Key::Space, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
                h.run_steps(1);
            }
            h.run_steps(20);
        }
        assert_eq!(h.state().current, before);
    }

    #[test]
    fn video_titles_lose_their_tags() {
        assert_eq!(names_from_file(Path::new("Artista_Exemplo_-_Cancao_Nova_Official_Video.m4a")), ("Cancao Nova".into(), "Artista Exemplo".into()));
        assert_eq!(names_from_file(Path::new("Artista - Canção (Videoclip Oficial).m4a")), ("Canção".into(), "Artista".into()));
        assert_eq!(names_from_file(Path::new("Banda - Tema [Lyric Video] (Ao Vivo).mp3")), ("Tema (Ao Vivo)".into(), "Banda".into()));
        assert_eq!(names_from_file(Path::new("Video Killed the Radio Star.mp3")).0, "Video Killed the Radio Star");
    }

    #[test]
    fn a_track_number_is_not_the_artist() {
        let names = |f: &str| names_from_file(Path::new(f));
        assert_eq!(names("01 - Canção.mp3"), ("Canção".into(), String::new()));
        assert_eq!(names("07 - Banda - Tema.mp3"), ("Tema".into(), "Banda".into()));
        assert_eq!(names("03. Tema.mp3").0, "Tema");
        assert_eq!(names("02 Tema.mp3").0, "Tema");
        // numbers that are the name
        assert_eq!(names("99 Luftballons.mp3").0, "99 Luftballons");
        assert_eq!(names("Banda - 1979.mp3"), ("1979".into(), "Banda".into()));
        assert_eq!(names("1979.mp3").0, "1979");
    }
}
