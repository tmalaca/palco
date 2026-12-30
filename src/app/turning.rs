//! Moving through a song: eased scrolling, pages that turn (by hand or by themselves) and
//! autoscroll.

use super::*;

pub(crate) struct Autoscroll {
    pub(super) running: bool,
    pub(super) start: f64,
    pub(super) from: f32,
    pub(super) duration: u32,
    pub(super) delay: f32,
    /// In page view and stage mode: the page it is on and since when.
    /// `None` until the first page is seen.
    pub(super) page: Option<(usize, f64)>,
    /// It has already moved the long page (changing the view then stops it)
    pub(super) long: bool,
    /// How far it is, 0 to 1, for the small bar next to its button
    pub(super) progress: f32,
}

impl Autoscroll {
    /// Page view: is it time for the next page? `key` is the page on screen
    /// and `share` the part of the song's duration that belongs to it. Turning
    /// a page by hand gives the new page its own full time.
    fn page_due(&mut self, key: usize, share: f32, now: f64) -> bool {
        let since = match self.page {
            Some((k, since)) if k == key => since,
            Some(_) => now,
            None => self.start + self.delay as f64,
        };
        self.page = Some((key, since));
        now - since >= (self.duration.max(1) as f32 * share) as f64
    }
}

impl PalcoApp {
    pub(super) fn start_autoscroll(&mut self, now: f64, delay: f32) {
        if delay <= 0.0 && self.lib.settings.count_in && self.count_in.is_none() {
            if self.auto.duration > 0 {
                self.begin_count_in(now, metronome::CountInAction::Scroll);
            }
            return;
        }
        self.start_autoscroll_now(now, delay);
    }

    pub(super) fn start_autoscroll_now(&mut self, now: f64, delay: f32) {
        if self.auto.duration == 0 {
            return;
        }
        self.scroll_to = None;
        self.auto.running = true;
        self.auto.start = now;
        self.auto.delay = delay;
        self.auto.from = self.scroll_offset;
        self.auto.page = None;
        self.auto.long = false;
        self.auto.progress = 0.0;
    }

    pub(super) fn toggle_autoscroll(&mut self, now: f64) {
        if self.auto.running {
            self.auto.running = false;
        } else if self.count_in.as_ref().is_some_and(|c| c.action == metronome::CountInAction::Scroll) {
            self.cancel_count_in(now);
        } else {
            self.start_autoscroll(now, 0.0);
        }
    }

    /// The long page while it scrolls by itself. `asked` is where it was told to be and
    /// `by_hand` whether a finger or the wheel is moving it: then it goes on from there.
    pub(super) fn auto_scroll(&mut self, ctx: &egui::Context, asked: Option<f32>, by_hand: bool, now: f64) {
        if self.auto.running && self.auto.page.is_some() {
            self.auto.running = false; // it was turning pages: the view changed
        }
        if !self.auto.running {
            return;
        }
        self.auto.long = true;
        let max = (self.content_h - self.view_h).max(0.0);
        let mut t = (now - self.auto.start) as f32 - self.auto.delay;
        self.auto.progress = if max > 0.0 { self.scroll_offset / max } else { 0.0 };
        if t < 0.0 {
            self.auto.from = self.scroll_offset;
        } else if by_hand || self.scroll_to.is_some() || asked.is_some_and(|y| (y - self.scroll_offset).abs() > 2.0) {
            (self.auto.from, self.auto.start, self.auto.delay, t) = (self.scroll_offset, now, 0.0, 0.0);
        }
        if t >= 0.0 && self.scroll_to.is_none() {
            // linear over the song's duration
            let y = self.auto.from + max / self.auto.duration.max(1) as f32 * t;
            self.auto.running = y < max;
            self.set_scroll = (max > 0.0).then_some(y.min(max));
        }
        ctx.request_repaint();
    }

    /// Autoscroll where there are pages instead of one long page: each page
    /// stays for its share of the song's duration, then turns by itself. It
    /// stops at the last page and never goes on to the next song.
    pub(super) fn auto_pages(&mut self, ctx: &egui::Context, share: f32, now: f64) {
        if !self.auto.running {
            return;
        }
        let step = if self.sheet.active && self.sheet.two_up { 2 } else { 1 };
        if self.auto.long || self.page + step >= self.page_count {
            self.auto.running = false;
            return;
        }
        let key = self.page * 2 + (self.sheet.active && self.sheet.half) as usize;
        if self.holding_section() {
            // the section repeats: its time starts again when it is let go
            self.auto.page = Some((key, now));
        } else if self.auto.page_due(key, share, now) {
            // only a turn by hand answers "leave the stage?"
            let exit = self.desk.exit;
            self.turn_page(1, now);
            self.desk.exit = exit;
        }
        self.auto.progress = self.page as f32 / (self.page_count - 1) as f32;
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// Scroll to `y`, easing.
    pub(super) fn glide_to(&mut self, y: f32) {
        self.scroll_to = Some(y.clamp(0.0, (self.content_h - self.view_h).max(0.0)));
    }

    /// Scroll by `dy`, counting from where a scroll under way is heading.
    pub(super) fn glide_by(&mut self, dy: f32) {
        self.glide_to(self.scroll_to.unwrap_or(self.scroll_offset) + dy);
    }

    /// A page turn under way: how far along (0..1, eased), its direction and
    /// the page leaving, when it is of the same song.
    pub(super) fn page_turn_anim(&mut self, ctx: &egui::Context, width: f32, now: f64) -> Option<(f32, f32, Option<usize>)> {
        let pass = ctx.cumulative_pass_nr();
        let id = self.current.unwrap_or(0);
        if let Some((sid, page, p)) = self.page_shown {
            if p + 1 >= pass && (sid, page) != (id, self.page) {
                let same = sid == id;
                let dir = if !same {
                    self.page_dir
                } else if self.page > page {
                    1.0
                } else {
                    -1.0
                };
                let done = if self.drag_x * dir < 0.0 { (self.drag_x.abs() / width.max(1.0)).min(0.9) } else { 0.0 };
                self.drag_x = 0.0;
                self.page_slide = Some((now, dir, same.then_some(page), done));
            } else if p + 1 < pass {
                self.page_slide = None;
            }
        }
        self.page_shown = Some((id, self.page, pass));
        let (start, dir, from, done) = self.page_slide?;
        let t = (now - start) as f32 / anim::PAGE;
        if t >= 1.0 || crate::motion::reduced() {
            self.page_slide = None;
            return None;
        }
        ctx.request_repaint();
        Some((done + (1.0 - done) * anim::ease_out(t), dir, from))
    }

    /// Stage mode: how a section comes in when it changes, and how it follows the finger.
    /// Points to the side, and opacity.
    pub(super) fn section_motion(&mut self, ctx: &egui::Context, width: f32, now: f64) -> (f32, f32) {
        match self.page_turn_anim(ctx, width, now) {
            Some((t, dir, _)) => (width * 0.25 * dir * (1.0 - t), arriving(t)),
            None => (self.page_drag(ctx), 1.0),
        }
    }

    /// How far the page is pulled sideways by the finger; it eases back when let go.
    pub(super) fn page_drag(&mut self, ctx: &egui::Context) -> f32 {
        let pull = match (self.swipe_origin, self.swipe_last) {
            (Some(o), Some(p)) if (p.x - o.x).abs() > 12.0 && (p.y - o.y).abs() < (p.x - o.x).abs() * 0.4 => Some(p.x - o.x),
            _ => None,
        };
        match pull {
            Some(x) => self.drag_x = x,
            None if self.drag_x != 0.0 => {
                self.drag_x = anim::approach(self.drag_x, 0.0, ctx.input(|i| i.stable_dt), anim::SCROLL_RATE);
                ctx.request_repaint();
            }
            None => {}
        }
        self.drag_x
    }
}

/// Opacity of a page on its way in. Never blank: whoever is playing must be able to read
/// on from the first frame.
pub(super) fn arriving(t: f32) -> f32 {
    0.35 + 0.65 * t
}

/// How many bytes of a word too long for the screen fit in `width`; after a hyphen or a
/// slash when there is one not too near the start.
pub(super) fn fit_chars(word: &str, width: f32, measure: impl Fn(&str) -> f32) -> usize {
    let ends: Vec<usize> = word.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
    let n = ends.partition_point(|e| measure(&word[..*e]) <= width).max(1);
    let fit = ends.get(n - 1).copied().unwrap_or(word.len());
    if fit == word.len() {
        return fit;
    }
    match word[..fit].rfind(['-', '/']) {
        Some(p) if p + 1 > fit / 2 => p + 1,
        _ => fit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_words_are_broken_to_fit() {
        let m = |s: &str| s.chars().count() as f32;
        assert_eq!(fit_chars("curta", 10.0, m), 5);
        assert_eq!(fit_chars("coração", 6.0, m), "coraçã".len());
        assert_eq!(fit_chars("hallelu-u-u-u", 10.0, m), "hallelu-u-".len());
        assert_eq!(fit_chars("a-bcdefghijkl", 10.0, m), 10); // too near the start to break there
        assert_eq!(fit_chars("çç", 0.5, m), 2); // never stuck on nothing
    }

    #[test]
    fn autoscroll_turns_pages_in_time() {
        let mut a = Autoscroll { running: true, start: 10.0, from: 0.0, duration: 100, delay: 5.0, page: None, long: false, progress: 0.0 };
        // the first page waits for the delay and then for its share (25 s)
        assert!(!a.page_due(0, 0.25, 10.0));
        assert!(!a.page_due(0, 0.25, 39.9));
        assert!(a.page_due(0, 0.25, 40.0));
        // the next one counts from when it came up
        assert!(!a.page_due(2, 0.5, 40.1));
        assert!(!a.page_due(2, 0.5, 90.0));
        assert!(a.page_due(2, 0.5, 90.2));
        // turned back by hand: a full share again
        assert!(!a.page_due(0, 0.25, 95.0));
        assert!(!a.page_due(0, 0.25, 119.9));
        assert!(a.page_due(0, 0.25, 120.0));
    }
}
