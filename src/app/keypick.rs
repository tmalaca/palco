//! The key in the song's header: touch it and a box with the twelve keys opens.

use super::*;

impl PalcoApp {
    /// On stage and while drawing the header is only read, so a stray touch changes nothing.
    pub(super) fn key_hotspot(&mut self, ui: &mut Ui, key: Rect) {
        if self.drawing || self.performance() {
            return;
        }
        let resp = ui.interact(key.expand(8.0), Id::new("song-key"), Sense::click()).on_hover_text(tr("Mudar o tom")).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            self.tempo_pick = None;
            self.key_pick = if self.key_pick.is_some() { None } else { Some(pos2(key.right(), key.bottom() + 6.0)) };
        }
    }

    pub(super) fn key_popup(&mut self, ctx: &egui::Context) {
        let Some(at) = self.key_pick else { return };
        let reading = self.desk.mode == desk::Mode::Read && self.panel.is_none() && !self.songs_open && !self.drawing;
        if !reading || self.current.is_none() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.key_pick = None;
            return;
        }
        let safe = safe_rect(ctx);
        let w = 300.0_f32.min(safe.width() - 16.0);
        let area = egui::Area::new(Id::new("song-key-box")).order(egui::Order::Foreground).fixed_pos(pos2(at.x - w, at.y)).constrain_to(safe).show(ctx, |ui| {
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
        // the key itself opens and closes the box: its touch is not "elsewhere"
        let on_key = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| ctx.read_response(Id::new("song-key")).is_some_and(|r| r.rect.contains(p)));
        if area.response.clicked_elsewhere() && !on_key {
            self.key_pick = None;
        }
    }
}
