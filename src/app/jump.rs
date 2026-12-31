//! Quick jump to any song of the set playing on stage.

use super::*;

#[derive(Default)]
pub(crate) struct JumpState {
    pub open: bool,
    pub query: String,
}

impl PalcoApp {
    pub(super) fn open_jump(&mut self) {
        self.jump.open = true;
        self.jump.query.clear();
    }

    /// The setlist over the stage, with search, so a last-minute change or a
    /// request does not need leaving the show.
    pub(super) fn stage_jump(&mut self, ctx: &egui::Context, now: f64) {
        if !self.jump.open {
            return;
        }
        let Some(si) = self.active_set else {
            self.jump.open = false;
            return;
        };
        if !self.performance() {
            self.jump.open = false;
            return;
        }
        let q = self.jump.query.trim().to_lowercase();
        let mut rows: Vec<(usize, u64, String, String, Option<String>)> = Vec::new();
        if let Some(set) = self.lib.sets.get(si) {
            for (i, &id) in set.songs.iter().enumerate() {
                let Some(song) = self.lib.song(id) else { continue };
                if !crate::concert::matches_song(&song.text, &q) {
                    continue;
                }
                let m = self.meta_of(song);
                let key = m.tone().map(String::from);
                rows.push((i, id, m.title, m.artist, key));
            }
        }
        let screen = safe_rect(ctx);
        let width = (screen.width() - 32.0).clamp(260.0, 560.0);
        let list_h = (screen.height() * 0.65).clamp(160.0, 520.0);
        let current = self.current;
        let mut close = false;
        let mut chosen: Option<(usize, u64)> = None;
        let frame = Frame::default().fill(MENU_DARK_BG).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(14));
        let modal = egui::Modal::new(Id::new("stage_jump")).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Salto rápido")).font(title(22.)).color(LIST_TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(tr("Fechar")).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(6.0);
            search_field(ui, &mut self.jump.query, tr("Título, letra, [Am], #G…"));
            ui.add_space(6.0);
            ScrollArea::vertical().id_salt("stage_jump_list").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, id, t, artist, key) in &rows {
                    let sub = if artist == crate::library::PLACEHOLDER_ARTIST { "" } else { artist.as_str() };
                    let resp = song_row(ui, t, sub, key.as_deref(), false, current == Some(*id), Some(i + 1));
                    if resp.clicked() {
                        chosen = Some((*i, *id));
                    }
                }
                if rows.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new(tr("Sem resultados")).color(LIST_SUB)));
                }
            });
        });
        if chosen.is_some() || close || modal.should_close() {
            self.jump.open = false;
            self.jump.query.clear();
        }
        if let Some((pos, id)) = chosen {
            self.set_pos = pos;
            if self.current != Some(id) {
                self.open_song(id, now);
            }
        }
    }
}
