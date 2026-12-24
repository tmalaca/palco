//! The song editor: its text, or the chords as boxes to drag (`chordmove.rs`).

use super::panels::primary_button;
use super::*;

const TOUCH: bool = cfg!(any(target_os = "android", target_os = "ios"));

impl PalcoApp {
    pub(super) fn begin_edit(&mut self, id: Option<u64>) {
        self.editor_song = id.and_then(|i| self.lib.song(i)).map(|s| (s.id, s.uid.clone(), s.text.clone()));
        self.editor_text = match &self.editor_song {
            Some((_, _, text)) => text.clone(),
            None => tr(library::NEW_SONG_TEMPLATE).to_string(),
        };
        self.editor_drag = false;
        self.editor_hist.clear();
        self.panel = Some(Panel::Editor);
    }

    pub(super) fn editor_panel(&mut self, ui: &mut Ui, now: f64) {
        let start = self.editor_text.clone();
        self.revisions(ui);
        let mut undone = false;
        // with the chords as boxes, the only text box is the one for a chord's name
        let keys = !self.editor_drag || !ui.ctx().wants_keyboard_input();
        ui.horizontal_wrapped(|ui| {
            // before the text box, which would take Ctrl+Z for itself
            undone = self.editor_hist.buttons(ui, &mut self.editor_text, keys);
            ui.add_space(8.0);
            for (label, ins) in [("[ ]", "[]"), (tr("Verso:"), tr("\nVerso:\n")), (tr("Refrão:"), tr("\nRefrão:\n")), (tr("Ponte:"), tr("\nPonte:\n")), ("Key:", "\nKey: "), ("( )", "()")] {
                if ui.button(label).clicked() {
                    self.editor_text.push_str(ins);
                }
            }
            if ui.button(tr("Converter acordes por cima")).on_hover_text(tr("Passa acordes escritos na linha de cima para dentro da letra")).clicked() {
                self.editor_text = song::convert_chords_over_lyrics(&self.editor_text);
            }
            let label = if self.editor_drag { tr("Escrever o texto") } else if TOUCH { tr("Mover acordes com o dedo") } else { tr("Mover acordes com o rato") };
            if ui.button(label).on_hover_text(tr("Arraste cada acorde para a sílaba certa")).clicked() {
                self.editor_drag = !self.editor_drag;
            }
        });
        // typing in one go is one step; buttons, older versions and moved chords are steps of their own
        let typing = !self.editor_drag && self.editor_text == start;
        if self.editor_drag {
            let id = format!("editor{}", self.editor_song.as_ref().map_or(0, |s| s.0));
            egui::ScrollArea::both().id_salt("editor_drag").max_height((ui.ctx().screen_rect().height() - 320.0).max(200.0)).show(ui, |ui| {
                Frame::default().fill(Color32::from_rgb(0xF4, 0xF4, 0xF4)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    super::chordmove::editor(ui, &id, &mut self.editor_text, false);
                });
            });
        } else {
            ui.add(egui::TextEdit::multiline(&mut self.editor_text).margin(FIELD_MARGIN).font(FontId::monospace(15.0)).desired_width(f32::INFINITY).desired_rows(22).code_editor());
        }
        if !undone {
            self.editor_hist.watch(&start, &self.editor_text, now, typing.then_some("typing"));
        }
        ui.label(
            RichText::new(tr("1.ª linha: título · 2.ª linha: artista · \"Key: G\", \"Tempo: 90\", \"Time: 4/4\", \"Capo: 2\", \"Duration: 3:30\" · secções terminam com \":\" · acordes entre [ ] · * negrito, / itálico, &red: cor, >yellow: realce"))
                .size(12.0)
                .color(DARK_LABEL),
        );
        ui.horizontal(|ui| {
            if primary_button(ui, tr("Guardar"), APP_COLOR) {
                self.save_editor(now);
                self.panel = None;
            }
            if ui.button(tr("Cancelar")).clicked() {
                self.panel = None;
            }
        });
    }

    pub(super) fn save_editor(&mut self, now: f64) {
        let text = self.editor_text.clone();
        if text.trim().is_empty() {
            return;
        }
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
        self.toast(tr("Música guardada"), now);
    }
}
