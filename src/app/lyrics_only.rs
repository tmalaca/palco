//! A song with only its words ("Adicionar músicas" → "Só a letra"), and the
//! online lyrics search that panel shares with Estúdio IA.

use super::panels::primary_button;
use super::*;
use crate::lyrics::{self, Answer, Found};
use std::sync::mpsc::Receiver;

/// A search for lyrics and what it found.
#[derive(Default)]
pub(crate) struct LyricSearch {
    job: Option<Receiver<Answer>>,
    pub found: Vec<Found>,
    note: String,
    failed: bool,
}

impl LyricSearch {
    pub fn start(&mut self, title: &str, artist: &str) {
        self.clear();
        self.note = tr("A procurar a letra na internet…").into();
        self.job = Some(lyrics::find(title, artist));
    }

    /// Forget everything (a late answer too).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Take the answer if it came. True = the search has just ended.
    pub fn tick(&mut self, ctx: &egui::Context) -> bool {
        let Some(rx) = &self.job else { return false };
        let r = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return false;
            }
            Err(_) => Ok(Vec::new()),
        };
        self.job = None;
        self.show(r);
        true
    }

    pub fn show(&mut self, r: Answer) {
        self.failed = !matches!(&r, Ok(l) if !l.is_empty());
        self.note = match &r {
            Ok(l) if l.is_empty() => tr("Não encontrei a letra desta música na internet. Corrija o título e o artista e procure outra vez, ou cole a letra.").into(),
            Ok(_) => tr("Escolha a música certa para usar a letra dela:").into(),
            Err(e) => crate::tf!("Não foi possível procurar a letra: {e}"),
        };
        self.found = r.unwrap_or_default();
    }

    /// The search button, and how the search is going. True = pressed.
    pub fn bar(&mut self, ui: &mut Ui, ready: bool) -> bool {
        let busy = self.job.is_some();
        let mut go = false;
        ui.horizontal(|ui| {
            go = ui.add_enabled(ready && !busy, egui::Button::new(tr("Procurar letra online")).min_size(vec2(180.0, 36.0))).clicked();
            if busy {
                ui.spinner();
            }
        });
        go
    }

    /// What was found, but for the text already in use. Some = one was chosen.
    pub fn rows(&self, ui: &mut Ui, in_use: &str) -> Option<Found> {
        let others: Vec<&Found> = self.found.iter().filter(|f| f.text.trim() != in_use.trim()).collect();
        let using = others.len() < self.found.len();
        let note = if using { tr("Outras letras encontradas:") } else { &self.note };
        if !note.is_empty() && !(using && others.is_empty()) {
            ui.add(egui::Label::new(RichText::new(note).color(if self.failed { SECONDARY } else { DARK_LABEL })).wrap());
        }
        let mut pick = None;
        for f in others.iter().take(if using { 4 } else { 8 }) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(700.0), 58.0), Sense::click());
            if !ui.is_rect_visible(r) {
                continue;
            }
            if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), Color32::from_white_alpha(10));
            }
            let pc = ui.painter().with_clip_rect(r.shrink2(vec2(8.0, 0.0)).intersect(ui.clip_rect()));
            let title = if f.artist.is_empty() { f.title.clone() } else { format!("{} — {}", f.title, f.artist) };
            pc.text(pos2(r.left() + 10.0, r.top() + 8.0), Align2::LEFT_TOP, title, FontId::proportional(16.0), Color32::WHITE);
            let first = f.text.lines().find(|l| !l.is_empty() && !l.ends_with(':')).unwrap_or("");
            let mut under = format!("«{first}»");
            if f.seconds >= 1.0 {
                under = format!("{}:{:02} · {under}", f.seconds as u32 / 60, f.seconds as u32 % 60);
            }
            if !f.album.is_empty() {
                under = format!("{under} · {}", f.album);
            }
            if !f.source.is_empty() {
                under = format!("{} · {under}", f.source);
            }
            pc.text(pos2(r.left() + 10.0, r.top() + 33.0), Align2::LEFT_TOP, under, FontId::proportional(13.0), DARK_LABEL);
            ui.painter().line_segment([pos2(r.left() + 8.0, r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, MENU_DARK_STROKE));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                pick = Some((*f).clone());
            }
        }
        pick
    }
}

/// What is being written in the "Só a letra" panel, kept beside the library so that closing
/// the panel or the app before the song is added does not lose it.
#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct WordsDraft {
    title: String,
    artist: String,
    text: String,
}

/// The song being written in the "Só a letra" panel.
#[derive(Default)]
pub(crate) struct LyricsDraft {
    pub title: String,
    pub artist: String,
    pub text: String,
    pub search: LyricSearch,
    /// what is already on the disk as a draft
    kept: Option<WordsDraft>,
    failed: bool,
}

impl PalcoApp {
    fn words_draft_file(&self) -> Option<PathBuf> {
        self.data_file.as_ref().map(|p| p.with_file_name("rascunho-letra.json"))
    }

    pub(super) fn recover_words_draft(&mut self) {
        let Some(bytes) = self.words_draft_file().and_then(|f| std::fs::read(f).ok()) else { return };
        let Ok(d) = serde_json::from_slice::<WordsDraft>(&bytes) else { return };
        self.words_new.title = d.title.clone();
        self.words_new.artist = d.artist.clone();
        self.words_new.text = d.text.clone();
        self.words_new.kept = Some(d);
    }

    /// Every frame, and after the last save: keep what is being written, and take the draft
    /// away once the song has it or it was given up.
    pub(super) fn keep_words_draft(&mut self, now: f64) {
        let Some(file) = self.words_draft_file() else { return };
        let cur = WordsDraft { title: self.words_new.title.clone(), artist: self.words_new.artist.clone(), text: self.words_new.text.clone() };
        let empty = cur.title.trim().is_empty() && cur.artist.trim().is_empty() && cur.text.trim().is_empty();
        if empty {
            if self.words_new.kept.is_some() || file.exists() {
                match std::fs::remove_file(&file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        self.toast(crate::tf!("Não consegui remover o rascunho: {e}"), now);
                        return;
                    }
                    _ => self.words_new.kept = None,
                }
            }
            return;
        }
        if self.words_new.kept.as_ref() == Some(&cur) {
            return;
        }
        match crate::storage::write_beside(&cur, &file).and_then(|tmp| std::fs::rename(tmp, &file)) {
            Ok(()) => {
                self.words_new.kept = Some(cur);
                self.words_new.failed = false;
            }
            Err(e) => {
                if !self.words_new.failed {
                    self.toast(crate::tf!("Não consegui guardar o rascunho: {e}"), now);
                }
                self.words_new.failed = true;
            }
        }
    }

    fn retire_words_draft(&mut self) {
        let Some(file) = self.words_draft_file() else { return };
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                let msg = crate::tf!("Não consegui remover o rascunho: {e}");
                self.notice = Some(self.notice.take().map_or(msg.clone(), |n| format!("{n}\n\n{msg}")));
            }
            _ => self.words_new.kept = None,
        }
    }

    pub(super) fn lyrics_only_panel(&mut self, ui: &mut Ui, now: f64) {
        self.words_new.search.tick(ui.ctx());
        let d = &mut self.words_new;
        let field = |ui: &mut Ui, text: &mut String, hint: &str| {
            let r = ui.add(egui::TextEdit::singleline(text).hint_text(hint).margin(Margin::symmetric(8, 8)).desired_width(f32::INFINITY));
            r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
        };
        group_label(ui, tr("Música"));
        field(ui, &mut d.title, tr("Título"));
        ui.add_space(4.0);
        let enter = field(ui, &mut d.artist, tr("Artista (opcional)"));
        ui.add_space(6.0);
        let ready = !d.title.trim().is_empty();
        if d.search.bar(ui, ready) || (enter && ready && d.text.trim().is_empty()) {
            d.search.start(&d.title, &d.artist);
        }
        if let Some(f) = d.search.rows(ui, &d.text) {
            d.title = f.title;
            d.artist = f.artist;
            d.text = f.text;
        }
        group_label(ui, tr("Letra"));
        ui.label(RichText::new(tr("Escreva ou cole só as palavras, sem acordes: uma linha por verso e uma linha em branco entre as partes. Pode pôr o nome da parte por cima, ex.: «Refrão:».")).size(13.0).color(DARK_LABEL));
        ui.add(egui::TextEdit::multiline(&mut d.text).font(FontId::proportional(16.0)).desired_rows(12).desired_width(f32::INFINITY));
        ui.add_space(4.0);
        if primary_button(ui, tr("Adicionar à biblioteca"), APP_COLOR) {
            if d.title.trim().is_empty() {
                self.toast(tr("Escreva o título da música"), now);
            } else if lyrics::words_only(&d.text).trim().is_empty() {
                self.toast(tr("Escreva ou cole a letra"), now);
            } else {
                self.retire_words_draft();
                let d = std::mem::take(&mut self.words_new);
                let id = self.lib.add_song(lyrics::song_text(&d.title, &d.artist, &d.text));
                self.dirty = true;
                self.active_set = None;
                self.open_song(id, now);
                self.panel = None;
                let n = 1;
                self.toast(crate::tf!("{n} música(s) adicionada(s)"), now);
            }
        }
    }
}
