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

}

#[cfg(test)]
#[path = "tests_studio.rs"]
mod tests_studio;

#[cfg(test)]
#[path = "studio_tests.rs"]
mod tests;
include!("studio_part2.rs");
