//! Keyboard, pedals and the phone's Back button.

use super::*;

impl PalcoApp {
    /// The screen stays on while a song is open or the Studio is working.
    pub(super) fn keep_awake(&mut self) {
        #[cfg(feature = "studio")]
        let working = self.studio.job.is_some();
        #[cfg(not(feature = "studio"))]
        let working = false;
        let reading = self.current.is_some() && self.desk.mode != desk::Mode::Home;
        let awake = !self.shot_mode && (reading || working);
        if awake != self.awake {
            self.awake = awake;
            crate::ime::keep_awake(awake);
        }
    }

    /// The phone's Back button: closes what is on top, one thing for each
    /// press. False on the Home screen, where nothing is left to close.
    pub(super) fn back(&mut self, ctx: &egui::Context, now: f64) -> bool {
        if self.ime_on {
            // the keyboard goes away first
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
                return true;
            }
        }
        if self.jump.open {
            self.jump.open = false;
            self.jump.query.clear();
            return true;
        }
        if ctx.memory(|m| m.any_popup_open()) {
            ctx.memory_mut(|m| m.close_popup());
        } else if self.notice.is_some() {
            self.notice = None;
        } else if self.header_box() {
            self.key_pick = None;
            self.tempo_pick = None;
        } else if self.view_menu.is_some() || self.zoom_menu.is_some() {
            self.view_menu = None;
            self.zoom_menu = None;
        } else if self.panel == Some(Panel::Manual) && self.manual_back() {
            // one step back inside it
        } else if let Some(panel) = self.panel {
            if panel == Panel::Editor && !self.keep_draft(now) {
                return true;
            }
            self.panel = None;
        } else if self.set_pick {
            self.set_pick = false;
        } else if self.songs_open && self.set_view.is_some() {
            self.set_view = None;
        } else if self.songs_open {
            self.songs_open = false;
        } else if self.drawing {
            self.drawing = false;
        } else if self.desk.inspection.is_some() {
            self.desk.inspection = None;
        } else if self.performance() {
            // on stage a slip of the finger must not leave: it asks first
            self.desk.exit = !self.desk.exit;
        } else if self.full_screen {
            self.full_screen = false;
        } else if self.desk.mode == desk::Mode::Read {
            self.go_home();
        } else {
            return false;
        }
        true
    }

    /// Down the song, and at its end the next one.
    pub(super) fn scroll_on(&mut self, now: f64) {
        let max = (self.content_h - self.view_h).max(0.0);
        if self.scroll_to.unwrap_or(self.scroll_offset) >= max - 1.0 {
            self.step_song(1, now);
        } else {
            self.glide_by(self.view_h * self.s().scroll_percentage);
        }
    }

    pub(super) fn keyboard(&mut self, ctx: &egui::Context, now: f64) {
        if self.jump.open {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.jump.open = false;
                self.jump.query.clear();
            }
            return;
        }
        // F11: the song fills the whole screen; again, Esc or × goes back
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.full_screen = !(self.full_screen && self.window_full);
            if self.full_screen {
                self.window_full = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            }
        }
        if self.pedal_page_keys(ctx, now) {
            return;
        }
        if ctx.wants_keyboard_input() || self.panel.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) && self.keep_draft(now) {
                self.panel = None;
            }
            return;
        }
        let page = self.view_h * self.s().scroll_percentage;
        let mut fresh = pedals::pressed(ctx);
        // the keys the person gave to the pedal do that, instead of what they did
        for (key, action) in self.pedal_keys(&fresh) {
            fresh.retain(|k| *k != key);
            self.pedal_do(action, now);
        }
        let hit = |k: Key| fresh.contains(&k);
        let down = hit(Key::PageDown) || hit(Key::Space) || hit(Key::ArrowDown);
        let up = hit(Key::PageUp) || hit(Key::ArrowUp);
        let (next, prev, home, end) = (hit(Key::ArrowRight), hit(Key::ArrowLeft), hit(Key::Home), hit(Key::End));
        let (m, a, esc) = (hit(Key::M), hit(Key::A), hit(Key::Escape));
        if self.page_mode_on() {
            // pedals and keys turn pages; past the ends they change song
            if down || next {
                self.turn_page(1, now);
            }
            if up || prev {
                self.turn_page(-1, now);
            }
            if home && !self.holding_section() {
                self.page = 0;
            }
            if end && !self.holding_section() {
                self.page = self.page_count.saturating_sub(1);
            }
            if m {
                self.toggle_metronome(now);
            }
            if a {
                self.toggle_autoscroll(now);
            }
            if esc && self.performance() { self.desk.exit = !self.desk.exit; return; }
            if esc {
                self.songs_open = false;
                self.full_screen = false;
            }
            return;
        }
        if down {
            self.scroll_on(now);
        }
        if up {
            self.glide_by(-page);
        }
        if next {
            self.step_song(1, now);
        }
        if prev {
            self.step_song(-1, now);
        }
        if home {
            self.glide_to(0.0);
        }
        if end {
            self.glide_to(self.content_h);
        }
        if m {
            self.toggle_metronome(now);
        }
        if a {
            self.toggle_autoscroll(now);
        }
        if esc {
            self.songs_open = false;
            self.full_screen = false;
        }
    }
}
