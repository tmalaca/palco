//! The song editor: its text, or the chords as boxes to drag (`chordmove.rs`).

use super::panels::primary_button;
use super::*;
use crate::above;

const TOUCH: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// The song's text with the chords above the words, as shown in the text box.
#[derive(Default)]
pub(crate) struct Above {
    text: String,
    units: Vec<above::Unit>,
    /// the song text it was made from
    of: Option<String>,
    /// drawn at least once since the editor was opened
    drawn: bool,
}

/// The editor's text box, whichever way the chords are shown.
fn box_id() -> Id {
    Id::new("editor-text")
}

/// Write `ins` where the cursor is, or at the end when there is none yet. Between brackets,
/// the cursor stays inside them.
fn insert_at_cursor(ctx: &egui::Context, text: &mut String, ins: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::text_edit::TextEditState::load(ctx, box_id()).unwrap_or_default();
    let end = text.chars().count();
    let at = state.cursor.char_range().map_or(end, |r| r.primary.index.max(r.secondary.index).min(end));
    text.insert_str(text.char_indices().nth(at).map_or(text.len(), |c| c.0), ins);
    let inside = usize::from(matches!(ins, "[]" | "()"));
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at + ins.chars().count() - inside))));
    state.store(ctx, box_id());
    ctx.memory_mut(|m| m.request_focus(box_id()));
}

impl Above {
    /// The text box, after writing `ins` in it. The song in `song` keeps its [chords].
    fn show(&mut self, ui: &mut Ui, song: &mut String, ins: Option<&str>) {
        if self.of.as_ref() != Some(song) {
            self.units = above::units(song);
            self.text = above::view_text(&self.units);
            self.of = Some(song.clone());
        }
        let words = ui.visuals().text_color();
        // long lines scroll sideways instead of wrapping, so each chord stays over its letter
        let mut layouter = |ui: &Ui, s: &str, _wrap: f32| {
            let mut job = egui::text::LayoutJob::default();
            for line in s.split_inclusive('\n') {
                let color = if above::is_chord_row(line) { APP_COLOR } else { words };
                job.append(line, 0.0, egui::TextFormat { font_id: FontId::monospace(15.0), color, ..Default::default() });
            }
            job.wrap.max_width = f32::INFINITY;
            ui.fonts(|f| f.layout_job(job))
        };
        let before = self.text.clone();
        if let Some(ins) = ins {
            insert_at_cursor(ui.ctx(), &mut self.text, ins);
        }
        egui::ScrollArea::horizontal().id_salt("editor_above").show(ui, |ui| {
            let width = ui.available_width();
            ui.add(egui::TextEdit::multiline(&mut self.text).id(box_id()).margin(FIELD_MARGIN).font(FontId::monospace(15.0)).desired_width(width).desired_rows(22).code_editor().layouter(&mut layouter));
        });
        if self.text != before {
            above::keep_in_place(&before, &mut self.text);
            above::edit(&mut self.units, &self.text);
            *song = above::song_text(&self.units);
            self.of = Some(song.clone());
        }
    }
}

impl PalcoApp {
    pub(super) fn begin_edit(&mut self, id: Option<u64>) {
        if !self.ready_for_editor() { return; }
        self.editor_song = id.and_then(|i| self.lib.song(i)).map(|s| (s.id, s.uid.clone(), s.text.clone()));
        self.editor_text = match &self.editor_song {
            Some((_, _, text)) => text.clone(),
            None => tr(library::NEW_SONG_TEMPLATE).to_string(),
        };
        self.editor_drag = false;
        self.editor_above = Above::default();
        self.editor_hist.clear();
        self.panel = Some(Panel::Editor);
    }

    pub(super) fn editor_panel(&mut self, ui: &mut Ui, now: f64) {
        let start = self.editor_text.clone();
        self.revisions(ui);
        if !std::mem::replace(&mut self.editor_above.drawn, true) {
            // the cursor of the song edited before says nothing about this one
            ui.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(box_id()));
        }
        let mut undone = false;
        let mut insert = None;
        let above = self.lib.settings.editor_chords_above;
        // with the chords as boxes, the only text box is the one for a chord's name
        let keys = !self.editor_drag || !ui.ctx().wants_keyboard_input();
        ui.horizontal_wrapped(|ui| {
            // before the text box, which would take Ctrl+Z for itself
            undone = self.editor_hist.buttons(ui, &mut self.editor_text, keys);
            ui.add_space(8.0);
            for (label, ins) in [("[ ]", "[]"), (tr("Verso:"), tr("\nVerso:\n")), (tr("Refrão:"), tr("\nRefrão:\n")), (tr("Ponte:"), tr("\nPonte:\n")), ("Key:", "\nKey: "), ("( )", "()")] {
                if !(above && ins == "[]") && ui.button(label).clicked() {
                    if self.editor_drag {
                        self.editor_text.push_str(ins);
                    } else {
                        insert = Some(ins);
                    }
                }
            }
            if !above && ui.button(tr("Converter acordes por cima")).on_hover_text(tr("Passa acordes escritos na linha de cima para dentro da letra")).clicked() {
                self.editor_text = crate::overlyrics::convert_chords_over_lyrics(&self.editor_text);
            }
            if !self.editor_drag {
                let (label, tip) = if above {
                    (tr("Acordes entre [ ]"), tr("Escrever os acordes dentro da letra, entre parênteses retos"))
                } else {
                    (tr("Acordes por cima"), tr("Escrever os acordes na linha de cima, como numa cifra"))
                };
                if ui.button(label).on_hover_text(tip).clicked() {
                    self.lib.settings.editor_chords_above = !above;
                    self.dirty = true;
                }
            }
            let label = if self.editor_drag { tr("Escrever o texto") } else if TOUCH { tr("Mover acordes com o dedo") } else { tr("Mover acordes com o rato") };
            if ui.button(label).on_hover_text(tr("Arraste cada acorde para a sílaba certa")).clicked() {
                self.editor_drag = !self.editor_drag;
            }
        });
        // typing in one go is one step; buttons, older versions and moved chords are steps of their own
        let typing = !self.editor_drag && insert.is_none() && self.editor_text == start;
        if self.editor_drag {
            let id = format!("editor{}", self.editor_song.as_ref().map_or(0, |s| s.0));
            egui::ScrollArea::both().id_salt("editor_drag").max_height((ui.ctx().screen_rect().height() - 320.0).max(200.0)).show(ui, |ui| {
                Frame::default().fill(Color32::from_rgb(0xF4, 0xF4, 0xF4)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    super::chordmove::editor(ui, &id, &mut self.editor_text, false);
                });
            });
        } else if above {
            self.editor_above.show(ui, &mut self.editor_text, insert);
        } else {
            if let Some(ins) = insert {
                insert_at_cursor(ui.ctx(), &mut self.editor_text, ins);
            }
            ui.add(egui::TextEdit::multiline(&mut self.editor_text).id(box_id()).margin(FIELD_MARGIN).font(FontId::monospace(15.0)).desired_width(f32::INFINITY).desired_rows(22).code_editor());
        }
        if !undone {
            self.editor_hist.watch(&start, &self.editor_text, now, typing.then_some("typing"));
        }
        let help = if above && !self.editor_drag {
            tr("1.ª linha: título · 2.ª linha: artista · \"Key: G\", \"Tempo: 90\", \"Time: 4/4\", \"Capo: 2\", \"Duration: 3:30\" · secções terminam com \":\" · acordes na linha de cima, cada um por cima da sua sílaba · * negrito, / itálico, &red: cor, >yellow: realce")
        } else {
            tr("1.ª linha: título · 2.ª linha: artista · \"Key: G\", \"Tempo: 90\", \"Time: 4/4\", \"Capo: 2\", \"Duration: 3:30\" · secções terminam com \":\" · acordes entre [ ] · * negrito, / itálico, &red: cor, >yellow: realce")
        };
        ui.label(RichText::new(help).size(12.0).color(DARK_LABEL));
        ui.horizontal(|ui| {
            if primary_button(ui, tr("Guardar"), APP_COLOR) && self.save_editor(now) {
                self.panel = None;
            }
            if ui.button(tr("Cancelar")).clicked() {
                self.give_up_draft(now);
                self.panel = None;
            }
        });
    }

    /// The text goes to the library. `false`: there is none, or the disk took neither the
    /// draft nor the library, and the person was told. The library in memory has it, so
    /// leaving without this button works.
    pub(super) fn save_editor(&mut self, now: f64) -> bool {
        let text = self.editor_text.clone();
        if text.trim().is_empty() {
            self.toast(tr("A música está vazia. Para sair sem guardar, toque em \"Cancelar\"."), now);
            return false;
        }
        let kept = self.flush_editor(now);
        let had = self.lib.songs.len();
        let id = match &self.editor_song {
            Some((id, uid, base)) => self.lib.save_edit(*id, uid, base, text),
            None => self.lib.add_song(text),
        };
        self.editor_song = self.lib.song(id).map(|s| (s.id, s.uid.clone(), s.text.clone()));
        if self.lib.songs.len() > had {
            self.active_set = None;
            self.open_song(id, now);
        }
        self.dirty = true;
        self.hand_draft();
        if !kept {
            if let Err(e) = self.save_now() {
                self.notice = Some(crate::tf!("Não consegui guardar no disco: {e}. O texto ainda está na app, que volta a tentar. Liberte espaço antes de a fechar."));
                return false;
            }
        }
        self.toast(tr(if self.look_only { "A alteração só dura até fechar a app: nada está a ser guardado." } else { "Música guardada" }), now);
        true
    }
}
