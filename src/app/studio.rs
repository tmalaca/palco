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
    job: Option<Receiver<Msg>>,
    step: &'static str,
    progress: f32,
    cancel: Option<Arc<AtomicBool>>,
    started: f64,
    pub result: Option<Analysis>,
    band_file: Option<PathBuf>,
    error: Option<String>,
    // the review
    chorus_answered: bool,
    drag_from: Option<f32>,
    selection: Option<(f32, f32)>,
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
    /// the chart being checked before it is created: the person drags the
    /// chords onto the right syllables
    placing: Option<String>,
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
    a.words = if lyrics.trim().is_empty() { heard.to_vec() } else { studio::fit_lyrics(heard, lyrics) };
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
        st.result = None;
        st.placing = None;
        st.error = None;
        st.selection = None;
        st.chorus_answered = false;
        // lyrics found in an earlier video belong to that video
        if st.lyrics_from_video {
            st.lyrics.clear();
            st.lyrics_from_video = false;
        }
    }

    fn studio_start(&mut self, now: f64) {
        let Some(path) = self.studio.path.clone() else { return };
        let cancel = Arc::new(AtomicBool::new(false));
        let band_out = self.studio.keep_band.then(|| std::env::temp_dir().join(format!("palco-sem-voz-{}.wav", library::unix_now())));
        let lang = LANGS[self.studio.lang].0;
        let opts = engine::Options { models: models_dir(), language: (!lang.is_empty()).then(|| lang.to_string()), band_out: band_out.clone(), lyrics_known: !self.studio.lyrics.trim().is_empty() };
        self.studio.band_file = band_out;
        self.studio.job = Some(engine::start(path, opts, cancel.clone()));
        self.studio.cancel = Some(cancel);
        self.studio.started = now;
        self.studio.progress = 0.0;
        self.studio.step = "A preparar…";
        self.studio.error = None;
    }

    /// The finished analysis shown for review (also used by checks).
    pub(super) fn studio_show(&mut self, mut a: Analysis) {
        self.studio.placing = None;
        self.studio.heard = a.words.clone();
        self.studio.lyrics_used = false;
        if !self.studio.lyrics.trim().is_empty() {
            use_lyrics(&mut a, &self.studio.heard, &self.studio.lyrics);
            self.studio.lyrics_used = true;
        }
        self.studio.chorus_answered = !a.chorus_found;
        self.studio.result = Some(a);
        self.studio.selection = None;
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
            if self.studio.job.is_none() {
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
        if let Some(band) = self.studio.band_file.take() {
            let _ = std::fs::remove_file(band); // the engine's own temporary file
        }
        self.dirty = true;
        self.studio_stop_sound();
        self.studio = StudioState::default();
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
                ui.label(RichText::new(tr("de uma gravação a uma música com letra e acordes")).size(14.0).color(DARK_LABEL));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(tr("Fechar")).size(15.0)).min_size(vec2(90.0, 34.0))).clicked() {
                        if let Some(c) = &self.studio.cancel {
                            c.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        self.studio_stop_sound();
                        self.studio.open = false;
                    }
                });
            });
            ui.add_space(10.0);
            if self.studio.result.is_some() {
                self.studio_review(ui, now);
            } else if self.studio.job.is_some() {
                self.studio_running(ui, now);
            } else {
                self.studio_start_screen(ui, now);
            }
        });
    }

    fn studio_start_screen(&mut self, ui: &mut Ui, now: f64) {
        let missing = engine::missing_models(&models_dir());
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.set_max_width(720.0);
            // the recording
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(720.0), 150.0), Sense::click());
            let hover = resp.hovered() || ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            ui.painter().rect(r, CornerRadius::same(12), if hover { Color32::from_rgb(0x1F, 0x33, 0x31) } else { Color32::from_rgb(0x22, 0x22, 0x24) }, Stroke::new(2.0_f32, if hover { APP_COLOR } else { MENU_DARK_STROKE }), egui::StrokeKind::Inside);
            let (line1, line2) = match &self.studio.path {
                Some(p) => (p.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string(), tr("Clique para escolher outro ficheiro").to_string()),
                None => (tr("Largue aqui um MP3 ou WAV").to_string(), tr("ou clique para escolher um ficheiro").to_string()),
            };
            ui.painter().text(r.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, line1, FontId::proportional(20.0), Color32::WHITE);
            ui.painter().text(r.center() + vec2(0.0, 16.0), Align2::CENTER_CENTER, line2, FontId::proportional(14.0), DARK_LABEL);
            if resp.clicked() && self.studio.picker.is_none() {
                self.studio_pick_file();
            }
            ui.add_space(8.0);
            // or a link
            if self.studio.link_job.is_some() {
                ui.label(RichText::new(&self.studio.link_step).color(Color32::WHITE));
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(self.studio.link_progress).desired_width(420.0).show_percentage());
                    if ui.button(tr("Cancelar")).clicked() {
                        if let Some(c) = &self.studio.link_cancel {
                            c.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    let edit = ui.add(egui::TextEdit::singleline(&mut self.studio.link).hint_text(tr("ou cole um link (YouTube ou outro site)")).desired_width(470.0));
                    let go = ui.add_enabled(engine::is_link(&self.studio.link), egui::Button::new(tr("Buscar o áudio"))).clicked()
                        || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && engine::is_link(&self.studio.link));
                    if go {
                        let c = Arc::new(AtomicBool::new(false));
                        let out = dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("com.tmalaca.palco").join("gravacoes");
                        self.studio.link_job = Some(engine::fetch_link(self.studio.link.clone(), out, c.clone()));
                        self.studio.link_cancel = Some(c);
                        self.studio.link_step = tr("A preparar…").into();
                        self.studio.link_progress = 0.0;
                        self.studio.error = None;
                    }
                });
                ui.label(RichText::new(tr("Use só gravações que tem o direito de usar (as regras do YouTube não permitem descarregar sem autorização).")).size(12.0).color(DARK_LABEL));
            }
            ui.add_space(12.0);
            if self.studio.path.is_some() {
                egui::Grid::new("studio_names").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label(tr("Título"));
                    ui.add(egui::TextEdit::singleline(&mut self.studio.title).desired_width(420.0));
                    ui.end_row();
                    ui.label(tr("Artista"));
                    ui.add(egui::TextEdit::singleline(&mut self.studio.artist).desired_width(420.0));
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
                } else {
                    ui.label(tr("Letra (opcional)"));
                }
                ui.add(egui::TextEdit::multiline(&mut self.studio.lyrics).hint_text(tr("Se tiver a letra certa, cole-a aqui: uma linha por verso e uma linha em branco entre as partes. A app encaixa-a na gravação e põe os acordes por cima.")).desired_rows(5).desired_width(620.0));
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
                            if let Some(c) = &self.studio.dl_cancel {
                                c.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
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

    fn studio_running(&mut self, ui: &mut Ui, now: f64) {
        ui.set_max_width(720.0);
        card(ui, |ui| {
            ui.label(RichText::new(tr(self.studio.step)).size(18.0).color(Color32::WHITE));
            ui.add(egui::ProgressBar::new(self.studio.progress).show_percentage().animate(true));
            let el = now - self.studio.started;
            if self.studio.progress > 0.05 {
                let left = el / self.studio.progress as f64 * (1.0 - self.studio.progress as f64);
                ui.label(RichText::new(crate::tf!("Falta cerca de {t}", t = mmss(left as f32))).color(DARK_LABEL));
            }
            if ui.button(tr("Cancelar")).clicked() {
                if let Some(c) = &self.studio.cancel {
                    c.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        });
    }

    /// Before the song is made: the chart with each chord in a box to drag
    /// (finger or mouse) onto the syllable where it really changes.
    fn studio_placing(&mut self, ui: &mut Ui, now: f64) {
        let Some(mut text) = self.studio.placing.take() else { return };
        Frame::default().fill(Color32::from_rgb(0x2B, 0x26, 0x18)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr("Confira onde ficou cada acorde: arraste-o com o rato para a sílaba onde muda. Pode ouvir a gravação enquanto acerta.")).size(15.0).color(Color32::from_rgb(0xFF, 0xE0, 0xA0)));
        });
        ui.add_space(6.0);
        let mut done = false;
        let mut back = false;
        ui.horizontal(|ui| {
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
        });
        ui.add_space(6.0);
        egui::ScrollArea::both().id_salt("studio_placing").auto_shrink([false, false]).show(ui, |ui| {
            Frame::default().fill(Color32::from_rgb(0xF4, 0xF4, 0xF4)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                super::chordmove::editor(ui, "studio", &mut text, false);
            });
        });
        if done {
            self.studio_create(now, text);
        } else if !back {
            self.studio.placing = Some(text);
        }
    }

    fn studio_review(&mut self, ui: &mut Ui, now: f64) {
        if self.studio.placing.is_some() {
            self.studio_placing(ui, now);
            return;
        }
        let Some(mut a) = self.studio.result.take() else { return };
        let dur = a.duration.max(0.1);
        // facts and names
        ui.horizontal(|ui| {
            ui.label(tr("Título"));
            ui.add(egui::TextEdit::singleline(&mut self.studio.title).desired_width(260.0));
            ui.label(tr("Artista"));
            ui.add(egui::TextEdit::singleline(&mut self.studio.artist).desired_width(200.0));
            ui.add_space(12.0);
            ui.label(RichText::new(crate::tf!("Tom {k}  ·  {t} BPM  ·  {m}/4", k = studio::key_name(a.key), t = a.tempo.round() as i32, m = a.meter)).size(15.0).color(APP_COLOR));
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
        if !self.studio.chorus_answered && !chorus.is_empty() {
            let times: Vec<String> = chorus.iter().map(|s| format!("{}–{}", mmss(s.start), mmss(s.end))).collect();
            banner(ui, &crate::tf!("Acho que o refrão é a parte a laranja ({t}). Está certo?", t = times.join(", ")));
            ui.horizontal(|ui| {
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
        } else if chorus.is_empty() && !self.studio.chorus_answered {
            banner(ui, tr("Não encontrei um refrão que se repita. Se houver, arraste com o rato sobre a onda nesse sítio e carregue em «Refrão»."));
        } else {
            banner(ui, self.studio.note.as_deref().unwrap_or(tr("Arraste com o rato sobre a onda para escolher um trecho e diga que parte é. Clique numa parte (na faixa colorida) para a escolher inteira.")));
        }
        ui.add_space(8.0);

        // the timeline
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 210.0), Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(0x1B, 0x1B, 0x1D));
        let band = Rect::from_min_size(r.min, vec2(w, 30.0));
        let chord_row = Rect::from_min_size(pos2(r.left(), band.bottom()), vec2(w, 22.0));
        let wave = Rect::from_min_max(pos2(r.left(), chord_row.bottom() + 4.0), pos2(r.right(), r.bottom() - 18.0));
        let x_of = |t: f32| r.left() + t / dur * w;
        let t_of = |x: f32| ((x - r.left()) / w * dur).clamp(0.0, dur);
        // parts
        let titles = studio::section_titles(&a.sections, |p| tr(p.name()).to_string());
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
        let cols = w as usize;
        for xi in 0..cols {
            let (t0, t1) = (xi as f32 / w * dur, (xi + 1) as f32 / w * dur);
            let (i0, i1) = ((t0 / studio::PEAK_DT) as usize, ((t1 / studio::PEAK_DT) as usize + 1));
            let pk = a.peaks.get(i0..i1.min(a.peaks.len())).map(|s| s.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
            let vc = a.voice.get(i0..i1.min(a.voice.len())).map(|s| s.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
            let x = r.left() + xi as f32 + 0.5;
            p.line_segment([pos2(x, mid - pk * h), pos2(x, mid + pk * h)], Stroke::new(1.0_f32, Color32::from_gray(110)));
            if vc > 0.05 {
                p.line_segment([pos2(x, mid - vc * h * 0.8), pos2(x, mid + vc * h * 0.8)], Stroke::new(1.0_f32, APP_COLOR.gamma_multiply(0.75)));
            }
        }
        // time marks
        let step = if dur > 300.0 { 30.0 } else if dur > 120.0 { 15.0 } else { 10.0 };
        let mut t = 0.0;
        while t < dur {
            let x = x_of(t);
            p.text(pos2(x + 2.0, r.bottom() - 9.0), Align2::LEFT_CENTER, mmss(t), FontId::proportional(11.0), DARK_LABEL);
            p.line_segment([pos2(x, r.bottom() - 18.0), pos2(x, r.bottom() - 12.0)], Stroke::new(1.0_f32, DARK_LABEL));
            t += step;
        }
        // selection
        if let Some((s, e)) = self.studio.selection {
            let sr = Rect::from_min_max(pos2(x_of(s), band.top()), pos2(x_of(e), r.bottom() - 18.0));
            p.rect_filled(sr, CornerRadius::same(3), Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 34));
            p.rect_stroke(sr, CornerRadius::same(3), Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Inside);
        }
        // playhead
        let pos = self.studio.player.as_ref().filter(|pl| pl.loaded.is_some()).map(|pl| pl.position().0);
        if let Some(pt) = pos {
            let x = x_of(pt);
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(0xFF, 0x50, 0x50)));
        }
        // mouse: drag = choose a stretch; click on the coloured band = that part; click below = play from there
        if resp.drag_started() {
            if let Some(pp) = resp.interact_pointer_pos() {
                self.studio.drag_from = Some(t_of(pp.x));
            }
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
                let snap = |t: f32| a.beats.iter().copied().min_by(|x, y| (x - t).abs().partial_cmp(&(y - t).abs()).unwrap_or(std::cmp::Ordering::Equal)).filter(|b| (b - t).abs() < 0.6).unwrap_or(t);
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
        // transport
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let playing = self.studio.player.as_ref().is_some_and(|p| p.playing());
            if ui.add(egui::Button::new(RichText::new(if playing { tr("⏸ Pausa") } else { tr("▶ Ouvir") }).size(15.0)).min_size(vec2(100.0, 32.0))).clicked() {
                self.studio_play(None);
            }
            if let Some(pt) = pos {
                ui.label(RichText::new(format!("{} / {}", mmss(pt), mmss(dur))).color(DARK_LABEL));
            }
            ui.label(RichText::new(tr("Clique na onda para ouvir a partir daí.")).size(12.0).color(DARK_LABEL));
        });
        // what is the chosen stretch?
        if let Some((s, e)) = self.studio.selection {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(crate::tf!("Trecho {a}–{b}: é", a = mmss(s), b = mmss(e))).size(15.0).color(Color32::WHITE));
                for part in Part::ALL {
                    let b = egui::Button::new(RichText::new(tr(part.name())).size(14.0).color(Color32::BLACK)).fill(part_color(part)).min_size(vec2(70.0, 30.0));
                    if ui.add(b).clicked() {
                        studio::set_part(&mut a.sections, s, e, part);
                        let mut msg = None;
                        if matches!(part, Part::Chorus | Part::PreChorus) {
                            // the same part where it comes back
                            let others = similar_ranges(&a, s, e);
                            for (os, oe) in &others {
                                studio::set_part(&mut a.sections, *os, *oe, part);
                            }
                            if !others.is_empty() {
                                msg = Some(crate::tf!("Marquei também as outras {n} vezes em que esta parte volta. Se não estiver certo, marque por cima.", n = others.len()));
                            }
                        }
                        if part == Part::Chorus {
                            self.studio.chorus_answered = true;
                        }
                        self.studio.note = msg;
                        self.studio.selection = None;
                    }
                }
                if ui.button(tr("Ouvir o trecho")).clicked() {
                    self.studio_play(Some(s));
                }
            });
        }
        ui.add_space(8.0);
        // the right lyrics
        egui::CollapsingHeader::new(if self.studio.lyrics_used && self.studio.lyrics_from_video { tr("Letra (da descrição do vídeo)") } else if self.studio.lyrics_used { tr("Letra (a sua)") } else { tr("Tem a letra certa? Cole-a aqui") }).id_salt("studio_lyrics").default_open(false).show(ui, |ui| {
            ui.label(RichText::new(tr("Uma linha por verso e uma linha em branco entre as partes (pode escrever o nome da parte por cima, ex.: «Refrão:»). Cada palavra é encaixada no sítio onde foi cantada.")).size(12.0).color(DARK_LABEL));
            egui::ScrollArea::vertical().id_salt("studio_lyrics_text").max_height(160.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.studio.lyrics).desired_rows(6).desired_width(f32::INFINITY));
            });
            ui.horizontal(|ui| {
                if primary_button(ui, tr("Usar esta letra"), APP_COLOR) && !self.studio.lyrics.trim().is_empty() {
                    use_lyrics(&mut a, &self.studio.heard, &self.studio.lyrics);
                    self.studio.lyrics_used = true;
                    self.studio.chorus_answered = !a.chorus_found;
                    self.studio.note = None;
                    self.studio.selection = None;
                }
                if self.studio.lyrics_used && ui.button(tr("Voltar à letra que ouvi")).clicked() {
                    use_lyrics(&mut a, &self.studio.heard, "");
                    self.studio.lyrics_used = false;
                    self.studio.chorus_answered = !a.chorus_found;
                    self.studio.note = None;
                    self.studio.selection = None;
                }
            });
        });
        ui.add_space(6.0);
        // the chart as it will be
        let text = studio::chart(&a, &self.studio.title, &self.studio.artist, |p| tr(p.name()).to_string());
        let mut keep = true;
        ui.horizontal(|ui| {
            if primary_button(ui, tr("Criar a música"), APP_COLOR) {
                // with chords: first the check of where they fall
                if a.chords.is_empty() {
                    self.studio_create(now, text.clone());
                    keep = false;
                } else {
                    self.studio_stop_sound();
                    self.studio.placing = Some(text.clone());
                }
            }
            if ui.add(egui::Button::new(tr("Analisar outra gravação")).min_size(vec2(170.0, 34.0))).clicked() {
                self.studio_stop_sound();
                self.studio.path = None;
                keep = false;
            }
            ui.label(RichText::new(tr("Depois pode corrigir a letra e os acordes no editor, como em qualquer música.")).size(12.0).color(DARK_LABEL));
        });
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("studio_chart").show(ui, |ui| {
            Frame::default().fill(Color32::from_rgb(0xEE, 0xEE, 0xEE)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(&text).font(FontId::monospace(14.0)).color(Color32::from_gray(25)));
            });
        });
        if keep {
            self.studio.result = Some(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_titles_lose_their_tags() {
        assert_eq!(names_from_file(Path::new("Artista_Exemplo_-_Cancao_Nova_Official_Video.m4a")), ("Cancao Nova".into(), "Artista Exemplo".into()));
        assert_eq!(names_from_file(Path::new("Artista - Canção (Videoclip Oficial).m4a")), ("Canção".into(), "Artista".into()));
        assert_eq!(names_from_file(Path::new("Banda - Tema [Lyric Video] (Ao Vivo).mp3")), ("Tema (Ao Vivo)".into(), "Banda".into()));
        assert_eq!(names_from_file(Path::new("Video Killed the Radio Star.mp3")).0, "Video Killed the Radio Star");
    }
}
