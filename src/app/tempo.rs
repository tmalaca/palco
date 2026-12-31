//! The small menu under the speed of the song (name bar): beats per minute and
//! time signature, both changed right there and kept in the song. Also the clock
//! with the battery of the top bar, and the "what comes next" of a set.
use super::*;

/// The time signatures offered with one tap.
pub(super) const TIMES: [(u32, u32); 10] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 4), (3, 8), (6, 8), (7, 8), (9, 8), (12, 8)];

/// What a set plays after the current song.
pub(super) enum ComesNext {
    Song(String),
    End,
}

impl PalcoApp {
    /// One more tap on the beat: the speed is the mean of the last ones.
    pub(super) fn tap_tempo(&mut self, now: f64) {
        let (lo, hi) = (self.lib.settings.min_bpm, self.lib.settings.max_bpm);
        self.metro.taps.retain(|t| now - *t < 2.5);
        self.metro.taps.push(now);
        let n = self.metro.taps.len();
        if n >= 2 {
            let avg = (self.metro.taps[n - 1] - self.metro.taps[0]) / (n - 1) as f64;
            if avg > 0.0 {
                self.metro.bpm = ((60.0 / avg) as f32).round().clamp(lo, hi);
            }
        }
    }

    pub(super) fn open_tempo_menu(&mut self, at: Rect) {
        let Some(song) = self.current_song() else { return };
        let meta = song::parse(&song.text).meta;
        if let Some(t) = meta.tempo {
            self.metro.bpm = t;
        }
        self.metro.taps.clear();
        self.panel = None;
        self.view_menu = None;
        self.zoom_menu = None;
        self.tempo_menu = Some(at);
        self.tempo_seen = self.metro.bpm;
    }

    /// The menu itself. What is changed goes into the song by itself, once the
    /// finger is lifted.
    pub(super) fn tempo_menu_popup(&mut self, ctx: &egui::Context, now: f64) {
        let Some(btn) = self.tempo_menu else { return };
        let Some(song) = self.current_song() else {
            self.tempo_menu = None;
            return;
        };
        let meta = song::parse(&song.text).meta;
        let (lo, hi) = (self.lib.settings.min_bpm, self.lib.settings.max_bpm);
        let mut time = meta.time;
        let mut more = false;
        const W: f32 = 312.0;
        let safe = safe_rect(ctx);
        let x = (btn.right() - W - 22.0).min(safe.right() - W - 30.0).max(safe.left() + 4.0);
        let area = egui::Area::new(Id::new("tempo_menu")).order(egui::Order::Foreground).fixed_pos(pos2(x, btn.bottom() + 2.0)).show(ctx, |ui| {
            Frame::default().fill(MENU_DARK_BG).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(10)).stroke(Stroke::new(1.0_f32, MENU_DARK_STROKE)).show(ui, |ui| {
                ui.set_width(W);
                ui.label(RichText::new(tr("Batidas por minuto")).size(13.0).color(DARK_LABEL));
                ui.add_space(4.0);
                let b = |t: &str, w: f32| egui::Button::new(RichText::new(t).size(22.0).color(Color32::WHITE)).fill(SEGMENTED_TRACK).min_size(vec2(w, 44.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui.add(b("−", 54.0)).clicked() {
                        self.metro.bpm = (self.metro.bpm.round() - 1.0).max(lo);
                    }
                    // a tap on the number lets it be typed
                    ui.scope(|ui| {
                        ui.style_mut().override_font_id = Some(crate::theme::bold(28.0));
                        ui.visuals_mut().override_text_color = Some(APP_COLOR);
                        ui.add_sized(vec2(W - 2.0 * 54.0 - 12.0, 44.0), egui::DragValue::new(&mut self.metro.bpm).range(lo..=hi).fixed_decimals(0).speed(0.4));
                    });
                    if ui.add(b("+", 54.0)).clicked() {
                        self.metro.bpm = (self.metro.bpm.round() + 1.0).min(hi);
                    }
                });
                ui.add_space(4.0);
                ui.spacing_mut().slider_width = W - 8.0;
                ui.add(egui::Slider::new(&mut self.metro.bpm, lo..=hi).step_by(1.0).show_value(false));
                ui.add_space(4.0);
                if ui.add(egui::Button::new(RichText::new(tr("Marcar o ritmo")).size(15.0).color(Color32::WHITE)).fill(SEGMENTED_TRACK).min_size(vec2(W, 42.0))).clicked() {
                    self.tap_tempo(now);
                }
                ui.add_space(10.0);
                ui.label(RichText::new(tr("Compasso")).size(13.0).color(DARK_LABEL));
                ui.add_space(4.0);
                let mut list = TIMES.to_vec();
                if let Some(t) = time.filter(|t| !list.contains(t)) {
                    list.push(t);
                }
                for row in list.chunks(5) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for t in row {
                            let on = time == Some(*t);
                            let text = RichText::new(format!("{}/{}", t.0, t.1)).size(16.0).color(if on { ON_ACCENT } else { Color32::WHITE });
                            let fill = if on { APP_COLOR } else { SEGMENTED_TRACK };
                            if ui.add(egui::Button::new(text).fill(fill).min_size(vec2((W - 20.0) / 5.0, 38.0))).clicked() {
                                time = Some(*t);
                            }
                        }
                    });
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let on = self.metro.running;
                    let text = RichText::new(if on { tr("■ Parar") } else { tr("▶ Iniciar") }).size(15.0).color(ON_ACCENT);
                    if ui.add(egui::Button::new(text).fill(APP_COLOR).min_size(vec2((W - 6.0) / 2.0, 42.0))).clicked() {
                        self.toggle_metronome(now);
                    }
                    let text = RichText::new(tr("Metrónomo")).size(15.0).color(Color32::WHITE);
                    more = ui.add(egui::Button::new(text).fill(SEGMENTED_TRACK).min_size(vec2((W - 6.0) / 2.0, 42.0))).clicked();
                });
                ui.label(RichText::new(tr("Fica guardado na música.")).size(12.0).color(DARK_LABEL));
            });
        });
        anim::pop(ctx, area.response.layer_id, vec2(0.0, -8.0));
        if time != meta.time {
            if let Some((a, b)) = time {
                self.edit_meta("Time", &format!("{a}/{b}"));
                self.metro.beats_per_bar = a.clamp(1, 16);
            }
        }
        // only what the person changed is written, and not at each step of a drag
        let held = ctx.input(|i| i.pointer.any_down());
        let bpm = self.metro.bpm.round();
        if !held && bpm != self.tempo_seen.round() {
            self.tempo_seen = bpm;
            self.edit_meta("Tempo", &format!("{bpm:.0}"));
        }
        let out = area.response.clicked_elsewhere() && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| btn.contains(p)));
        if more {
            self.panel = Some(Panel::Playback);
        }
        if out || more {
            self.tempo_menu = None;
        }
    }

    /// The battery and the time, in the right corner of the top bar: side by
    /// side, or one over the other where there is little room.
    pub(super) fn clock(&mut self, ui: &mut Ui, room: Rect) {
        if self.battery_at.is_none_or(|t| t.elapsed().as_secs() > 60) {
            self.battery = crate::ime::battery();
            self.battery_at = Some(std::time::Instant::now());
        }
        // the minutes go on with nobody touching the screen
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
        // the pictures taken to show the program always carry the same
        let (time, level) = if self.shot_mode { ("21:30".to_string(), Some(80)) } else { (chrono::Local::now().format("%H:%M").to_string(), self.battery) };
        let p = ui.painter().clone();
        let side = room.width() >= CLOCK_WIDE;
        let c = room.center();
        let col = if level.is_some_and(|b| b <= 15) { DANGER } else { MENUBAR_FG };
        // the drawn battery: a box filled as much as the battery is
        let cell = |at: egui::Pos2, b: u8, w: f32, h: f32| {
            let r = Rect::from_min_size(at, vec2(w, h));
            p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.3_f32, col), egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_min_size(pos2(r.right() + 0.5, r.center().y - h * 0.2), vec2(2.0, h * 0.4)), CornerRadius::ZERO, col);
            let inner = r.shrink(2.4);
            p.rect_filled(Rect::from_min_size(inner.min, vec2((inner.width() * b as f32 / 100.0).max(1.0), inner.height())), CornerRadius::ZERO, col);
        };
        // the two numbers in the very same letter
        let font = crate::theme::bold(if side { 17.0 } else { 13.0 });
        let t = p.layout_no_wrap(time, font.clone(), MENUBAR_FG);
        let pct = level.map(|b| (b, p.layout_no_wrap(format!("{b}%"), font, col)));
        if side {
            // battery, then the time in the corner, in line with the key below
            let x = room.right() - 10.0 - t.size().x;
            p.galley(pos2(x, c.y - t.size().y / 2.0), t, MENUBAR_FG);
            if let Some((b, g)) = pct {
                let x = x - 16.0 - g.size().x;
                cell(pos2(x - 29.0, c.y - 6.0), b, 21.0, 12.0);
                p.galley(pos2(x, c.y - g.size().y / 2.0), g, col);
            }
        } else {
            let right = room.right() - 4.0;
            let Some((b, g)) = pct else {
                p.galley(pos2(right - t.size().x, c.y - t.size().y / 2.0), t, MENUBAR_FG);
                return;
            };
            p.galley(pos2(right - t.size().x, c.y - 8.5 - t.size().y / 2.0), t, MENUBAR_FG);
            let x = right - g.size().x;
            cell(pos2(x - 18.0, c.y + 4.5), b, 13.0, 8.0);
            p.galley(pos2(x, c.y + 8.5 - g.size().y / 2.0), g, col);
        }
    }

    /// The song after this one in the set being played; `End` on the last one,
    /// None when no set is being played.
    pub(super) fn comes_next(&self) -> Option<ComesNext> {
        let set = self.lib.sets.get(self.active_set?)?;
        // a song that was deleted meanwhile is passed over
        let next = set.songs.iter().skip(self.set_pos + 1).find_map(|id| self.lib.song(*id).map(|s| (*id, s)));
        let Some((id, s)) = next else { return Some(ComesNext::End) };
        let m = song::parse(&s.text).meta;
        let shift = set.keys.get(&id).copied().unwrap_or(s.transpose);
        Some(ComesNext::Song(match m.tone().map(|k| song::transpose_key(k, shift, self.lib.settings.enharmonic)) {
            Some(k) => format!("{} ({k})", m.title),
            None => m.title,
        }))
    }

    /// Full screen hides the strip of the set: what comes next is then said in
    /// one thin line at the bottom.
    pub(super) fn next_line(&mut self, ctx: &egui::Context, now: f64) {
        if !self.full_screen || !self.s().show_next_song {
            return;
        }
        let Some(next) = self.comes_next() else { return };
        let bg = if self.s().low_light { BAND_LOW } else { BAND_BG };
        egui::TopBottomPanel::bottom("next_line").exact_height(26.0).frame(Frame::default().fill(bg)).show_separator_line(false).show(ctx, |ui| {
            let full = ui.max_rect();
            let (text, col, goes) = match next {
                ComesNext::Song(t) => (crate::tf!("A seguir: {t}"), MENUBAR_FG, true),
                ComesNext::End => (tr("Fim").to_string(), BAND_SUB, false),
            };
            let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(15.0), col);
            job.wrap = egui::text::TextWrapping::truncate_at_width(full.width() - 32.0);
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pos2(full.left() + 16.0, full.center().y - g.size().y / 2.0), g, col);
            if goes && ui.interact(full, Id::new("next_line_tap"), Sense::click()).clicked() {
                self.step_song(1, now);
            }
        });
    }
}

/// From this width on, the time and the battery stand side by side.
pub(super) const CLOCK_WIDE: f32 = 156.0;
/// The room they take one over the other.
pub(super) const CLOCK_SMALL: f32 = 58.0;
