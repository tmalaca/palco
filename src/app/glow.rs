//! The light on the page: a soft spot in the colour of the song's key, breathing with the
//! metronome, and the way a page comes in.

use super::*;
use crate::light::{gel, ink, Rgb};

impl PalcoApp {
    /// The colour of the song's light, in the key it is played in now.
    pub(super) fn song_light(&self, song: &Song, meta: &Meta) -> Rgb {
        let led = self.conn.lead_key.as_ref().is_some_and(|k| k.0 == song.id);
        let shift = if self.s().perform_transposition || led { self.song_transpose(song) } else { 0 };
        let key = meta.key.as_deref().map(|k| song::transpose_key(k, shift, Enharmonic::Auto));
        gel(key.as_deref())
    }

    /// The same colour for words on the page (section names).
    pub(super) fn light_ink(&self, song: &Song, meta: &Meta) -> Color32 {
        let c = self.song_light(song, meta);
        rgb(if self.s().low_light { c } else { ink(c) })
    }

    /// Light the page from above; on every beat of the metronome it swells.
    pub(super) fn paint_light(&self, p: &egui::Painter, page: Rect, light: Rgb, now: f64) {
        let (bg, mut strength) = if self.s().low_light { (PAGE_DARK, 0.2) } else { (PAGE_BG, 0.2) };
        if let Some((beat, phase)) = self.metro_phase(now) {
            strength *= 1.0 + if beat == 0 { 1.0 } else { 0.45 } * (1.0 - phase).powi(3);
        }
        let center = pos2(page.left() + page.width() * 0.36, page.top() - 30.0);
        spot(&p.with_clip_rect(page), center, vec2(page.width() * 0.75, (page.height() * 0.62).min(520.0)), bg, lerp_color(bg, rgb(light), strength));
    }

    /// Beat of the bar (from 0) and how far into it (0–1), while the metronome runs.
    pub(super) fn metro_phase(&self, now: f64) -> Option<(u32, f32)> {
        if !self.metro.running {
            return None;
        }
        let beats = (now - self.metro.start).max(0.0) * self.metro.bpm.max(1.0) as f64 / 60.0;
        Some(((beats as u64 % self.metro.beats_per_bar.max(1) as u64) as u32, beats.fract() as f32))
    }

    /// How a page just turned (or a song just opened) comes in: opacity, and points to the side.
    pub(super) fn page_entrance(&self, ctx: &egui::Context) -> (f32, f32) {
        if self.drawing {
            return (1.0, 0.0); // the page must not move under the pen
        }
        let place = self.active_set.map(|_| self.set_pos as i64 * 1000).unwrap_or(0) + self.page.min(999) as i64;
        let key = self.current.unwrap_or(0).wrapping_mul(1009).wrapping_add(self.page.min(999) as u64);
        let (t, way) = crate::motion::enter(ctx, Id::new("page_in"), key, place, crate::motion::PAGE);
        // never blank: whoever is playing must be able to read on from the first frame
        (0.35 + 0.65 * t, (1.0 - t) * 16.0 * way)
    }
}

/// An oval of light, fading smoothly to the page at its edge. Opaque: how translucent
/// colours mix is not the same on every graphics system.
fn spot(p: &egui::Painter, center: egui::Pos2, radius: egui::Vec2, page: Color32, color: Color32) {
    const RINGS: u32 = 8;
    const SIDES: u32 = 48;
    let mut m = egui::Mesh::default();
    m.colored_vertex(center, color);
    for ring in 1..=RINGS {
        let r = ring as f32 / RINGS as f32;
        let c = lerp_color(page, color, (1.0 - r * r).powi(2));
        for side in 0..SIDES {
            let (sin, cos) = (side as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            m.colored_vertex(center + vec2(cos * radius.x, sin * radius.y) * r, c);
        }
    }
    for side in 0..SIDES {
        let next = (side + 1) % SIDES;
        m.add_triangle(0, 1 + side, 1 + next);
        for ring in 0..RINGS - 1 {
            let (a, b) = (1 + ring * SIDES, 1 + (ring + 1) * SIDES);
            m.add_triangle(a + side, b + side, b + next);
            m.add_triangle(a + side, b + next, a + next);
        }
    }
    p.add(m);
}

/// Where we are among the pages or sections: a short bar for each, the present one lit;
/// "n / m" when there are too many for `width`.
pub(super) fn cue_bars(p: &egui::Painter, center: egui::Pos2, width: f32, n: usize, at: usize, low: bool) {
    if n < 2 {
        return;
    }
    let gap = 5.0;
    let w = (width / n as f32 - gap).min(18.0);
    if w < 4.0 {
        let col = if low { DARK_LABEL } else { Color32::from_rgb(0x5E, 0x59, 0x6B) };
        p.text(center, Align2::CENTER_CENTER, format!("{} / {n}", at + 1), FontId::proportional(14.0), col);
        return;
    }
    let x0 = center.x - (n as f32 * (w + gap) - gap) / 2.0;
    for i in 0..n {
        let r = Rect::from_min_size(pos2(x0 + i as f32 * (w + gap), center.y - 2.0), vec2(w, 4.0));
        let off = if low { PRESSED } else { Color32::from_rgb(0xC9, 0xC7, 0xD1) };
        p.rect_filled(r, CornerRadius::same(2), if i == at { if low { APP_COLOR } else { Color32::from_rgb(0xD8, 0x86, 0x00) } } else { off });
    }
}
