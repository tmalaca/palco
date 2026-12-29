//! Movement on screen: short, always explaining a change, and off when the person asks
//! for less. Times and curves follow Kites Motion's "motion foundations".

use eframe::egui::{Context, Id};
use std::cell::Cell;

thread_local! {
    /// Settings ▸ "Reduce motion": everything jumps to its place. (All the drawing is done
    /// in one thread.)
    static REDUCED: Cell<bool> = const { Cell::new(false) };
}

pub const CONTROL: f32 = 0.14;
pub const PAGE: f32 = 0.24;
pub const PANEL: f32 = 0.28;

pub fn set_reduced(on: bool) {
    REDUCED.set(on);
}

/// The person asked for less movement.
pub fn reduced() -> bool {
    REDUCED.get()
}

/// Fast start, soft landing.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// Move towards `target` (a switch's knob, the selected tab).
pub fn follow(ctx: &Context, id: Id, target: f32) -> f32 {
    ctx.animate_value_with_time(id, target, if reduced() { 0.0 } else { CONTROL })
}

#[derive(Clone, Copy)]
struct Seen {
    key: u64,
    place: i64,
    way: f32,
    start: f64,
    pass: u64,
}

/// How far (0–1) something has come in since it appeared or since `key` changed, and from
/// which side: 1 when `place` grew, -1 when it shrank, 0 when it stayed.
pub fn enter(ctx: &Context, id: Id, key: u64, place: i64, seconds: f32) -> (f32, f32) {
    let (now, pass) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let before: Option<Seen> = ctx.data(|d| d.get_temp(id));
    let seen = match before {
        // drawn in the last pass, and still the same
        Some(s) if s.key == key && pass <= s.pass + 1 => Seen { pass, ..s },
        Some(s) if pass <= s.pass + 1 => Seen { key, place, way: (place - s.place).signum() as f32, start: now, pass },
        _ => Seen { key, place, way: 0.0, start: now, pass },
    };
    ctx.data_mut(|d| d.insert_temp(id, seen));
    let t = if reduced() { 1.0 } else { ((now - seen.start) as f32 / seconds).clamp(0.0, 1.0) };
    if t < 1.0 {
        ctx.request_repaint();
    }
    (ease_out(t), seen.way)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    fn at(ctx: &Context, time: f64, key: u64, place: i64) -> (f32, f32) {
        let mut out = (0.0, 0.0);
        let _ = ctx.run(RawInput { time: Some(time), ..Default::default() }, |ctx| out = enter(ctx, Id::new("x"), key, place, 0.2));
        out
    }

    #[test]
    fn a_page_comes_in_from_the_side_it_was_turned_to() {
        let ctx = Context::default();
        assert_eq!(at(&ctx, 0.0, 1, 0), (0.0, 0.0));
        assert_eq!(at(&ctx, 1.0, 1, 0).0, 1.0);
        assert_eq!(at(&ctx, 1.1, 2, 1), (0.0, 1.0), "forward");
        assert_eq!(at(&ctx, 2.0, 2, 1), (1.0, 1.0));
        assert_eq!(at(&ctx, 2.1, 1, 0), (0.0, -1.0), "back");
    }

    #[test]
    fn what_was_closed_comes_in_again() {
        let ctx = Context::default();
        at(&ctx, 0.0, 1, 0);
        assert_eq!(at(&ctx, 1.0, 1, 0).0, 1.0);
        let _ = ctx.run(RawInput { time: Some(1.1), ..Default::default() }, |_| {});
        assert_eq!(at(&ctx, 1.2, 1, 0).0, 0.0);
    }
}
