//! Short, shared animations: hover fades, menus that slide in and fade out,
//! eased scrolling. Every one of them asks for a repaint only while it is
//! moving, so an idle screen costs no battery on the phone.

use eframe::egui::{
    self,
    emath::TSTransform,
    epaint::ClippedShape,
    Color32, Id, LayerId, Response, Ui, Vec2,
};
use std::sync::Arc;

/// Highlight under the mouse or finger.
pub const HOVER: f32 = 0.12;
/// Things that move in place: switch knobs, the pill of a segmented control.
pub const MOVE: f32 = 0.18;
/// Menus and sheets opening.
pub const OPEN: f32 = 0.20;
/// Menus and sheets closing: quicker than opening, it must not feel slow.
pub const CLOSE: f32 = 0.13;
/// A page sliding in.
pub const PAGE: f32 = 0.24;
/// How fast eased scrolling closes in on its target (per second).
pub const SCROLL_RATE: f32 = 13.0;

/// Fast start, soft landing.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// `cur` moved towards `target` for a frame of `dt` seconds. The result is the
/// same at 30, 60 or 144 frames a second.
pub fn approach(cur: f32, target: f32, dt: f32, rate: f32) -> f32 {
    let n = target + (cur - target) * (-rate * dt.clamp(0.0, 0.1)).exp();
    if (target - n).abs() < 0.5 {
        target
    } else {
        n
    }
}

/// 0..1: how lit the widget is by hover, fading in and out.
pub fn hover(ui: &Ui, resp: &Response) -> f32 {
    on(ui, resp.id.with("hover"), resp.hovered(), HOVER)
}

/// 0..1 following `value`, eased.
pub fn on(ui: &Ui, id: Id, value: bool, time: f32) -> f32 {
    ui.ctx().animate_bool_with_time_and_easing(id, value, time, egui::emath::easing::quadratic_out)
}

/// White of a fractional alpha, for highlights that fade.
pub fn white(alpha: f32) -> Color32 {
    Color32::from_white_alpha(alpha.round().clamp(0.0, 255.0) as u8)
}

/// Mix of two colours, transparency included.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// A menu that is, or just was, on the screen.
#[derive(Clone)]
struct Pop {
    layer: LayerId,
    opened: f64,
    /// the last pass it was shown in
    pass: u64,
    closed: Option<f64>,
    from: Vec2,
    /// what it looked like then, to fade out after its code stopped running
    shapes: Arc<Vec<ClippedShape>>,
}

fn pops_id() -> Id {
    Id::new("anim_pops")
}

/// Call right after showing a menu's `Area`: it slides in from `from` when it
/// has just opened, and fades out by itself once it is no longer shown.
/// (egui's `Area` does the fade in.)
pub fn pop(ctx: &egui::Context, layer: LayerId, from: Vec2) {
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let shapes = Arc::new(ctx.graphics(|g| g.get(layer).map(|l| l.all_entries().cloned().collect::<Vec<_>>()).unwrap_or_default()));
    let opened = ctx.data_mut(|d| {
        let pops = d.get_temp_mut_or_default::<Vec<Pop>>(pops_id());
        let i = match pops.iter().position(|p| p.layer == layer) {
            Some(i) => i,
            None => {
                pops.push(Pop { layer, opened: now, pass, closed: None, from, shapes: Arc::default() });
                pops.len() - 1
            }
        };
        let p = &mut pops[i];
        if p.closed.take().is_some() || p.pass + 1 < pass {
            p.opened = now;
        }
        p.pass = pass;
        p.from = from;
        p.shapes = shapes;
        p.opened
    });
    let t = ((now - opened) as f32 / OPEN).clamp(0.0, 1.0);
    let off = if t < 1.0 { from * (1.0 - ease_out(t)) } else { Vec2::ZERO };
    ctx.set_transform_layer(layer, TSTransform::from_translation(off));
    if t < 1.0 {
        ctx.request_repaint();
    }
}

/// Draws the menus that have just closed, fading. Runs at the end of every
/// frame (see `install`).
fn fade_closed(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let closing: Vec<Pop> = ctx.data_mut(|d| {
        let pops = d.get_temp_mut_or_default::<Vec<Pop>>(pops_id());
        for p in pops.iter_mut().filter(|p| p.pass != pass) {
            p.closed.get_or_insert(now);
        }
        pops.retain(|p| p.closed.is_none_or(|c| ((now - c) as f32) < CLOSE));
        pops.iter().filter(|p| p.closed.is_some()).cloned().collect()
    });
    for p in &closing {
        let t = ((now - p.closed.unwrap_or(now)) as f32 / CLOSE).clamp(0.0, 1.0);
        ctx.set_transform_layer(p.layer, TSTransform::from_translation(p.from * ease_out(t) * 0.5));
        let mut painter = ctx.layer_painter(p.layer);
        painter.set_opacity(1.0 - t);
        for s in p.shapes.iter() {
            painter.with_clip_rect(s.clip_rect).add(s.shape.clone());
        }
    }
    if !closing.is_empty() {
        ctx.request_repaint();
    }
}

/// Once, when the program starts.
pub fn install(ctx: &egui::Context) {
    ctx.on_end_pass("palco_fade_closed", Arc::new(fade_closed));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2, Area, Context, Order, RawInput, Rect};

    #[test]
    fn approach_is_the_same_at_any_frame_rate() {
        let run = |fps: usize| (0..fps / 10).fold(0.0, |y, _| approach(y, 600.0, 1.0 / fps as f32, SCROLL_RATE));
        assert!((run(30) - run(120)).abs() < 1.0);
        // and it arrives
        assert_eq!((0..120).fold(0.0, |y, _| approach(y, 600.0, 1.0 / 60.0, SCROLL_RATE)), 600.0);
    }

    /// A menu slides in, rests in place, and after it closes is drawn for a
    /// moment more and then gone.
    #[test]
    fn menu_slides_in_and_fades_out() {
        let ctx = Context::default();
        install(&ctx);
        let layer = LayerId::new(Order::Foreground, Id::new("m"));
        let frame = |time: f64, open: bool| {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0))), time: Some(time), ..Default::default() };
            let out = ctx.run(input, |ctx| {
                if open {
                    let r = Area::new(Id::new("m")).order(Order::Foreground).fixed_pos(pos2(10.0, 50.0)).show(ctx, |ui| {
                        ui.label("menu");
                    });
                    assert_eq!(r.response.layer_id, layer);
                    pop(ctx, layer, vec2(0.0, -10.0));
                }
            });
            let y = ctx.layer_transform_to_global(layer).map_or(0.0, |t| t.translation.y);
            (out.shapes.len(), y)
        };
        assert!(frame(0.0, true).1 < -9.0);
        let mid = frame(0.05, true).1;
        assert!(mid > -10.0 && mid < 0.0);
        assert_eq!(frame(0.5, true).1, 0.0);
        assert!(frame(0.52, false).0 > 0);
        assert!(frame(0.60, false).0 > 0);
        assert_eq!(frame(0.90, false).0, 0);
        // opened again: slides in again
        assert!(frame(1.0, true).1 < -9.0);
    }
}
