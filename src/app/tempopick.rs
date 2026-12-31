//! The tempo in the song's header: touch it and a box with the BPM and the time signature
//! opens. What is changed there is written in the song.

use super::*;

/// The box, while it is open: where, and the tempo the song has.
#[derive(Clone, Copy)]
pub(crate) struct TempoPick {
    at: egui::Pos2,
    saved: f32,
}

const TIMES: [(u32, u32); 10] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 4), (3, 8), (6, 8), (7, 8), (9, 8), (12, 8)];
/// As far as a tempo goes here: a song may be outside what the metronome's slider offers.
const SLOWEST: f32 = 20.0;
const FASTEST: f32 = 400.0;

impl PalcoApp {
    /// A box opened from the header is up: a touch outside it only closes it.
    pub(super) fn header_box(&self) -> bool {
        self.key_pick.is_some() || self.tempo_pick.is_some()
    }

    /// On stage and while drawing the header is only read.
    pub(super) fn tempo_hotspot(&mut self, ui: &mut Ui, tempo: Rect) {
        if self.drawing || self.performance() {
            return;
        }
        let resp = ui.interact(tempo.expand2(vec2(8.0, 4.0)), Id::new("song-tempo"), Sense::click()).on_hover_text(tr("Mudar o tempo e o compasso")).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            let open = self.tempo_pick.take().is_none();
            if open {
                self.open_tempo(pos2(tempo.right(), tempo.bottom() + 6.0));
            }
        }
    }

    pub(super) fn open_tempo(&mut self, at: egui::Pos2) {
        let Some(tempo) = self.current_song().map(|s| self.meta_of(&s).tempo) else { return };
        if let Some(t) = tempo {
            self.metro.bpm = t;
        }
        self.metro.taps.clear();
        self.key_pick = None;
        self.tempo_pick = Some(TempoPick { at, saved: self.metro.bpm });
    }

    pub(super) fn tempo_popup(&mut self, ctx: &egui::Context, now: f64) {
        let Some(pick) = self.tempo_pick else { return };
        let reading = self.desk.mode == desk::Mode::Read && self.panel.is_none() && !self.songs_open && !self.drawing;
        let song = self.current_song().filter(|_| reading && !ctx.input(|i| i.key_pressed(Key::Escape)));
        let Some(song) = song else {
            self.tempo_pick = None;
            return;
        };
        let time = self.meta_of(&song).time;
        let mut chosen = time;
        let mut more = false;
        let safe = safe_rect(ctx);
        let w = 300.0_f32.min(safe.width() - 16.0);
        let area = egui::Area::new(Id::new("song-tempo-box")).order(egui::Order::Foreground).fixed_pos(pos2(pick.at.x - w, pick.at.y)).constrain_to(safe).show(ctx, |ui| {
            Frame::popup(ui.style()).fill(MENU_DARK_BG).inner_margin(egui::Margin::same(12)).corner_radius(CornerRadius::same(10)).show(ui, |ui| {
                ui.set_width(w - 24.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("BPM").size(16.0).strong().color(Color32::WHITE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr("Fechar")).clicked() {
                            self.tempo_pick = None;
                        }
                    });
                });
                self.tempo_choice(ui, now);
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Compasso")).size(16.0).strong().color(Color32::WHITE));
                time_choice(ui, &mut chosen);
                ui.add_space(6.0);
                more = ui.button(tr("Mais opções do metrónomo")).clicked();
                ui.label(RichText::new(tr("Fica guardado na música.")).size(12.0).color(DARK_LABEL));
            });
        });
        anim::pop(ctx, area.response.layer_id, vec2(0.0, -8.0));
        if let Some((a, b)) = chosen.filter(|_| chosen != time) {
            self.edit_meta("Time", &format!("{a}/{b}"));
            self.metro.beats_per_bar = a.clamp(1, 16);
        }
        // written when the finger is lifted, not at each step of the way
        if self.metro.bpm != pick.saved && !ctx.input(|i| i.pointer.any_down()) {
            self.metro.bpm = self.metro.bpm.round();
            self.edit_meta("Tempo", &format!("{:.0}", self.metro.bpm));
            if let Some(p) = &mut self.tempo_pick {
                p.saved = self.metro.bpm;
            }
        }
        // the tempo itself opens and closes the box: its touch is not "elsewhere"
        let on_tempo = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| ctx.read_response(Id::new("song-tempo")).is_some_and(|r| r.rect.contains(p)));
        if more || area.response.clicked_elsewhere() && !on_tempo {
            self.tempo_pick = None;
        }
        if more {
            self.panel = Some(Panel::Playback);
        }
    }

    fn tempo_choice(&mut self, ui: &mut Ui, now: f64) {
        let step = |t: &str| egui::Button::new(RichText::new(t).size(22.0)).min_size(vec2(54.0, 46.0));
        ui.horizontal(|ui| {
            if ui.add(step("−")).clicked() {
                self.metro.bpm = (self.metro.bpm.round() - 1.0).max(SLOWEST);
            }
            // a tap on the number lets it be typed
            ui.scope(|ui| {
                ui.style_mut().override_font_id = Some(bold(28.0));
                ui.visuals_mut().override_text_color = Some(APP_COLOR);
                let number = egui::DragValue::new(&mut self.metro.bpm).range(SLOWEST..=FASTEST).clamp_existing_to_range(false).update_while_editing(false).fixed_decimals(0).speed(0.4);
                ui.add_sized(vec2(ui.available_width() - 62.0, 46.0), number);
            });
            if ui.add(step("+")).clicked() {
                self.metro.bpm = (self.metro.bpm.round() + 1.0).min(FASTEST);
            }
        });
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            if ui.add(egui::Button::new(tr("Marcar o ritmo")).min_size(vec2(half, 42.0))).clicked() {
                self.tap_tempo(now);
            }
            let on = self.metro.running;
            let label = RichText::new(if on { tr("■ Parar") } else { tr("▶ Iniciar") }).color(Color32::BLACK);
            if ui.add(egui::Button::new(label).fill(if on { SECONDARY } else { APP_COLOR }).min_size(vec2(half, 42.0))).clicked() {
                self.toggle_metronome(now);
            }
        });
    }
}

fn time_choice(ui: &mut Ui, chosen: &mut Option<(u32, u32)>) {
    let mut all = TIMES.to_vec();
    all.extend(chosen.filter(|t| !TIMES.contains(t)));
    let each = (ui.available_width() - 4.0 * 6.0) / 5.0;
    for row in all.chunks(5) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for t in row {
                let on = *chosen == Some(*t);
                let label = RichText::new(format!("{}/{}", t.0, t.1)).color(if on { Color32::BLACK } else { Color32::WHITE });
                if ui.add(egui::Button::new(label).fill(if on { APP_COLOR } else { SEGMENTED_TRACK }).min_size(vec2(each, 36.0))).clicked() {
                    *chosen = Some(*t);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(text: &str) -> egui_kittest::Harness<'static, PalcoApp> {
        let mut h = crate::app::tests::app();
        let a = h.state_mut();
        a.panel = None;
        a.desk.mode = desk::Mode::Read;
        a.active_set = None;
        let id = a.lib.add_song(text.into());
        a.open_song(id, 0.0);
        h.run_steps(4);
        h
    }

    fn click(h: &mut egui_kittest::Harness<'static, PalcoApp>, p: egui::Pos2) {
        for pressed in [true, false] {
            h.input_mut().events.push(Event::PointerMoved(p));
            h.input_mut().events.push(Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.run_steps(1);
        }
        h.run_steps(2);
    }

    #[test]
    fn the_tempo_in_the_header_opens_a_box_that_writes_in_the_song() {
        let mut h = open("Song\nArtist\nTempo: 230\nTime: 4/4\n\n[G]la\n");
        let spot = h.ctx.read_response(Id::new("song-tempo")).expect("the tempo can be touched").rect.center();
        click(&mut h, spot);
        assert!(h.state().tempo_pick.is_some());
        let text = |h: &egui_kittest::Harness<'static, PalcoApp>| h.state().current_song().unwrap().text;
        assert!(text(&h).contains("Tempo: 230"), "opening it changes nothing, also outside the slider's range");
        h.state_mut().metro.bpm = 96.0;
        h.run_steps(2);
        assert!(text(&h).contains("Tempo: 96"), "{}", text(&h));
        click(&mut h, spot);
        assert!(h.state().tempo_pick.is_none());
    }

    #[test]
    fn a_song_without_tempo_or_key_offers_both() {
        let mut h = open("Song\nArtist\n\n[Am]la [F]la [C]la [G]la\n");
        assert!(h.ctx.read_response(Id::new("song-key")).is_some(), "the key found in the chords");
        let spot = h.ctx.read_response(Id::new("song-tempo")).expect("a place to set the tempo").rect.center();
        click(&mut h, spot);
        h.state_mut().metro.bpm = 72.0;
        h.run_steps(2);
        let text = h.state().current_song().unwrap().text;
        assert!(text.contains("Tempo: 72") && !text.contains("Key"), "a guess is not written: {text}");
        h.state_mut().desk.mode = desk::Mode::Live;
        h.run_steps(2);
        assert!(h.state().tempo_pick.is_none(), "going on stage closes it");
    }
}
