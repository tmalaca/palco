//! Small drawing helpers and dark-menu widgets shared by the screens.

use crate::anim;
use crate::theme::*;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Songs,
    Share,
    Video,
    Playback,
    Pedals,
    Settings,
    Sliders,
    Annotate,
    Attach,
    Tag,
    Message,
    /// view modes: one long page that scrolls, pages side by side, one section at a time
    ViewScroll,
    ViewPages,
    ViewStage,
    /// sheet music (PDF or image) shown instead of the chart
    ViewSheet,
    /// magnifier: text size
    Zoom,
    ZoomOut,
    Undo,
    Redo,
    /// a wrench: edit the song
    Edit,
    // the choices of the utilities
    Plus,
    Metronome,
    Link,
    Books,
    Order,
    Copy,
    Bin,
    Lines,
    Paste,
    Globe,
    Import,
    Wave,
    Fork,
    Speaker,
    Fretboard,
    Devices,
    People,
    Person,
    Keys,
    Save,
    Cloud,
    Clock,
    Chart,
    Info,
}

#[derive(Clone)]
pub enum Op {
    Text { pos: Pos2, text: String, font: FontId, color: Color32, bold: bool, italic: bool },
    Galley { pos: Pos2, galley: std::sync::Arc<egui::Galley>, color: Color32, bold: bool },
    Rect { rect: Rect, color: Color32, round: u8 },
}

impl Op {
    pub fn text(pos: Pos2, t: &str, font: FontId, color: Color32) -> Op {
        Op::Text { pos, text: t.to_string(), font, color, bold: false, italic: false }
    }

    /// Top and bottom (generous for text), to skip what is off the screen.
    pub fn span(&self) -> (f32, f32) {
        match self {
            Op::Text { pos, font, .. } => (pos.y, pos.y + font.size * 2.0),
            Op::Galley { pos, galley, .. } => (pos.y, pos.y + galley.size().y),
            Op::Rect { rect, .. } => (rect.top(), rect.bottom()),
        }
    }

    pub fn paint(self, painter: &egui::Painter, off: egui::Vec2) {
        match self {
            Op::Rect { rect, color, round } => {
                painter.rect_filled(rect.translate(off), CornerRadius::same(round), color);
            }
            Op::Galley { pos, galley, color, bold } => {
                if bold {
                    painter.galley(pos + off + bold_step(painter), galley.clone(), color);
                }
                painter.galley(pos + off, galley, color);
            }
            Op::Text { pos, text, font, color, bold, italic } => {
                let mut job = egui::text::LayoutJob::default();
                job.append(&text, 0.0, egui::TextFormat { font_id: font, color, italics: italic, ..Default::default() });
                let g = painter.layout_job(job);
                if bold {
                    painter.galley(pos + off + bold_step(painter), g.clone(), color);
                }
                painter.galley(pos + off, g, color);
            }
        }
    }
}

/// How far the second copy of bold text goes: whole pixels of the screen, as
/// letters are placed on whole pixels and a fraction could round to nothing.
fn bold_step(p: &egui::Painter) -> egui::Vec2 {
    let ppp = p.ctx().pixels_per_point();
    vec2((0.7 * ppp).round().max(1.0) / ppp, 0.0)
}

/// Split lyric text into words that keep their trailing spaces.
pub fn split_words(t: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_space = false;
    for c in t.chars() {
        if c.is_whitespace() {
            in_space = true;
            cur.push(c);
        } else {
            if in_space && !cur.trim().is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            in_space = false;
            cur.push(c);
        }
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
    out
}

pub fn abbreviate_section(name: &str) -> String {
    let lower = name.to_lowercase();
    let num: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
    let base = if lower.starts_with("verse") || lower.starts_with("verso") || lower.starts_with("couplet") || lower.starts_with("estrofa") {
        "V"
    } else if lower.starts_with("pre") || lower.starts_with("pré") {
        "PR"
    } else if lower.starts_with("chorus") || lower.starts_with("refr") || lower.starts_with("coro") || lower.starts_with("estribillo") {
        "R"
    } else if lower.starts_with("bridge") || lower.starts_with("pont") || lower.starts_with("puente") {
        "P"
    } else if lower.starts_with("intro") {
        "In"
    } else if lower.starts_with("outro") || lower.starts_with("fin") || lower.starts_with("ending") {
        "F"
    } else if lower.starts_with("tag") {
        "T"
    } else if lower.starts_with("interl") {
        "IL"
    } else {
        return name.chars().take(3).collect();
    };
    format!("{base}{num}")
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn draw_star(p: &egui::Painter, c: Pos2, r: f32, col: Color32, filled: bool) {
    let mut pts = Vec::new();
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rr = if i % 2 == 0 { r } else { r * 0.45 };
        pts.push(pos2(c.x + rr * ang.cos(), c.y + rr * ang.sin()));
    }
    if filled {
        for i in 0..10 {
            p.add(Shape::convex_polygon(vec![c, pts[i], pts[(i + 1) % 10]], col, Stroke::NONE));
        }
    } else {
        p.add(Shape::closed_line(pts, Stroke::new(1.6_f32, col)));
    }
}

pub fn draw_icon(p: &egui::Painter, icon: Icon, c: Pos2, col: Color32) {
    let st = Stroke::new(1.8_f32, col);
    match icon {
        Icon::Songs => {
            p.circle_filled(pos2(c.x - 4.0, c.y + 6.0), 4.0, col);
            p.line_segment([pos2(c.x - 0.5, c.y + 6.0), pos2(c.x - 0.5, c.y - 9.0)], Stroke::new(2.0_f32, col));
            p.line_segment([pos2(c.x - 0.5, c.y - 9.0), pos2(c.x + 7.0, c.y - 5.0)], Stroke::new(2.4_f32, col));
        }
        Icon::Share => {
            let pts = vec![
                pos2(c.x - 4.0, c.y - 3.0),
                pos2(c.x - 8.0, c.y - 3.0),
                pos2(c.x - 8.0, c.y + 9.0),
                pos2(c.x + 8.0, c.y + 9.0),
                pos2(c.x + 8.0, c.y - 3.0),
                pos2(c.x + 4.0, c.y - 3.0),
            ];
            p.add(Shape::line(pts, st));
            p.line_segment([pos2(c.x, c.y + 3.0), pos2(c.x, c.y - 11.0)], st);
            p.line_segment([pos2(c.x - 4.5, c.y - 6.5), pos2(c.x, c.y - 11.0)], st);
            p.line_segment([pos2(c.x + 4.5, c.y - 6.5), pos2(c.x, c.y - 11.0)], st);
        }
        Icon::Video => {
            // a hanging screen with words on it
            p.line_segment([pos2(c.x - 11.0, c.y - 8.5), pos2(c.x + 11.0, c.y - 8.5)], Stroke::new(2.6_f32, col));
            p.rect_stroke(Rect::from_min_max(pos2(c.x - 9.0, c.y - 8.0), pos2(c.x + 9.0, c.y + 5.0)), CornerRadius::ZERO, st, egui::StrokeKind::Middle);
            p.line_segment([pos2(c.x - 5.0, c.y - 3.5), pos2(c.x + 5.0, c.y - 3.5)], Stroke::new(1.4_f32, col));
            p.line_segment([pos2(c.x - 3.0, c.y + 0.5), pos2(c.x + 3.0, c.y + 0.5)], Stroke::new(1.4_f32, col));
            p.line_segment([pos2(c.x, c.y + 5.0), pos2(c.x, c.y + 10.0)], st);
        }
        Icon::Playback => {
            p.circle_stroke(c, 10.0, st);
            p.add(Shape::convex_polygon(vec![pos2(c.x - 3.0, c.y - 5.5), pos2(c.x + 6.0, c.y), pos2(c.x - 3.0, c.y + 5.5)], col, Stroke::NONE));
        }
        Icon::Pedals => {
            p.rect_stroke(Rect::from_center_size(c, vec2(20.0, 13.0)), CornerRadius::same(3), st, egui::StrokeKind::Middle);
            p.circle_filled(pos2(c.x - 4.0, c.y), 2.6, col);
            p.circle_filled(pos2(c.x + 4.0, c.y), 2.6, col);
        }
        Icon::Settings => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                let (s, co) = a.sin_cos();
                p.line_segment([pos2(c.x + 6.0 * co, c.y + 6.0 * s), pos2(c.x + 10.0 * co, c.y + 10.0 * s)], Stroke::new(3.2_f32, col));
            }
            p.circle_stroke(c, 6.5, Stroke::new(2.4_f32, col));
            p.circle_filled(c, 2.2, col);
        }
        Icon::Sliders => {
            for (i, k) in [(-6.0, 4.0), (0.0, -4.0), (6.0, 2.0)] {
                p.line_segment([pos2(c.x - 10.0, c.y + i), pos2(c.x + 10.0, c.y + i)], Stroke::new(1.6_f32, col));
                p.circle_filled(pos2(c.x + k, c.y + i), 3.2, col);
            }
        }
        Icon::Annotate => {
            // a freehand stroke and the brush that drew it
            let wave: Vec<Pos2> = (0..=16).map(|k| k as f32 / 16.0).map(|t| pos2(c.x - 10.0 + 13.0 * t, c.y + 7.0 - 3.2 * (t * std::f32::consts::TAU).sin())).collect();
            p.add(Shape::line(wave, Stroke::new(2.2_f32, col)));
            p.line_segment([pos2(c.x + 4.0, c.y + 1.5), pos2(c.x + 9.5, c.y - 9.0)], Stroke::new(3.6_f32, col));
            p.circle_filled(pos2(c.x + 3.4, c.y + 3.6), 2.3, col);
        }
        Icon::Attach => {
            p.rect_stroke(Rect::from_center_size(c, vec2(9.0, 20.0)), CornerRadius::same(4), st, egui::StrokeKind::Middle);
            p.line_segment([pos2(c.x, c.y - 5.0), pos2(c.x, c.y + 6.0)], st);
        }
        Icon::Tag => {
            // a label with its hole
            let pts = vec![pos2(c.x - 9.0, c.y - 8.0), pos2(c.x + 0.5, c.y - 8.0), pos2(c.x + 9.5, c.y + 1.0), pos2(c.x + 1.0, c.y + 9.5), pos2(c.x - 9.0, c.y - 0.5)];
            p.add(Shape::closed_line(pts, st));
            p.circle_filled(pos2(c.x - 4.6, c.y - 3.6), 2.0, col);
        }
        Icon::Edit => {
            // chords over a line of words, and the cursor that writes there
            for (x0, x1, y) in [(-10.0, -5.0, -6.0), (-1.5, 2.5, -6.0), (-10.0, 2.5, 0.0), (-10.0, -1.0, 6.5)] {
                p.line_segment([pos2(c.x + x0, c.y + y), pos2(c.x + x1, c.y + y)], Stroke::new(if y < -1.0 { 2.6_f32 } else { 1.7 }, col));
            }
            p.line_segment([pos2(c.x + 7.5, c.y - 8.5), pos2(c.x + 7.5, c.y + 8.5)], st);
            for y in [-8.5, 8.5] {
                p.line_segment([pos2(c.x + 4.7, c.y + y), pos2(c.x + 10.3, c.y + y)], st);
            }
        }
        Icon::Message => {
            p.rect_stroke(Rect::from_center_size(pos2(c.x, c.y - 2.0), vec2(20.0, 14.0)), CornerRadius::same(5), st, egui::StrokeKind::Middle);
            p.add(Shape::convex_polygon(vec![pos2(c.x - 5.0, c.y + 4.0), pos2(c.x + 1.0, c.y + 4.0), pos2(c.x - 6.0, c.y + 10.0)], col, Stroke::NONE));
        }
        Icon::ViewScroll => {
            // a tall page with lines, and an arrow down
            p.rect_stroke(Rect::from_center_size(pos2(c.x - 3.0, c.y), vec2(14.0, 20.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            for dy in [-5.0, -1.0, 3.0] {
                p.line_segment([pos2(c.x - 7.0, c.y + dy), pos2(c.x + 1.0, c.y + dy)], Stroke::new(1.4_f32, col));
            }
            p.line_segment([pos2(c.x + 8.0, c.y - 8.0), pos2(c.x + 8.0, c.y + 6.0)], Stroke::new(1.8_f32, col));
            p.add(Shape::convex_polygon(vec![pos2(c.x + 4.5, c.y + 4.0), pos2(c.x + 11.5, c.y + 4.0), pos2(c.x + 8.0, c.y + 9.5)], col, Stroke::NONE));
        }
        Icon::ViewPages => {
            // two pages side by side
            for dx in [-5.5, 5.5] {
                p.rect_stroke(Rect::from_center_size(pos2(c.x + dx, c.y), vec2(10.0, 18.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
                for dy in [-4.0, 0.0, 4.0] {
                    p.line_segment([pos2(c.x + dx - 2.5, c.y + dy), pos2(c.x + dx + 2.5, c.y + dy)], Stroke::new(1.3_f32, col));
                }
            }
        }
        Icon::ViewStage => {
            // one big section in a box
            p.rect_stroke(Rect::from_center_size(c, vec2(22.0, 16.0)), CornerRadius::same(3), st, egui::StrokeKind::Middle);
            p.line_segment([pos2(c.x - 6.0, c.y - 2.5), pos2(c.x + 6.0, c.y - 2.5)], Stroke::new(3.0_f32, col));
            p.line_segment([pos2(c.x - 6.0, c.y + 3.0), pos2(c.x + 3.0, c.y + 3.0)], Stroke::new(3.0_f32, col));
        }
        Icon::ViewSheet => {
            // a page with a staff and a note
            p.rect_stroke(Rect::from_center_size(c, vec2(16.0, 20.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            for dy in [-4.0, -1.0, 2.0] {
                p.line_segment([pos2(c.x - 5.0, c.y + dy), pos2(c.x + 5.0, c.y + dy)], Stroke::new(1.0_f32, col));
            }
            p.circle_filled(pos2(c.x - 1.0, c.y + 5.0), 2.2, col);
            p.line_segment([pos2(c.x + 1.0, c.y + 5.0), pos2(c.x + 1.0, c.y - 6.0)], Stroke::new(1.4_f32, col));
        }
        Icon::Zoom => {
            // a magnifying glass with a plus
            let o = pos2(c.x - 2.5, c.y - 2.5);
            p.circle_stroke(o, 7.5, Stroke::new(2.0_f32, col));
            p.line_segment([pos2(c.x + 3.0, c.y + 3.0), pos2(c.x + 9.5, c.y + 9.5)], Stroke::new(3.0_f32, col));
            p.line_segment([pos2(o.x - 3.5, o.y), pos2(o.x + 3.5, o.y)], Stroke::new(1.6_f32, col));
            p.line_segment([pos2(o.x, o.y - 3.5), pos2(o.x, o.y + 3.5)], Stroke::new(1.6_f32, col));
        }
        Icon::Undo | Icon::Redo => {
            // a curved arrow: over the top and back down, the head at the end
            // (left for undo, right for redo)
            let dir = if matches!(icon, Icon::Undo) { 1.0 } else { -1.0 };
            let o = pos2(c.x, c.y + 3.0);
            let pts: Vec<Pos2> = (0..=16)
                .map(|k| {
                    let a = std::f32::consts::PI * (k as f32 / 16.0);
                    pos2(o.x + dir * 7.0 * a.cos(), o.y - 7.0 * a.sin())
                })
                .collect();
            let end = *pts.last().unwrap_or(&o);
            p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, col)));
            p.add(egui::Shape::convex_polygon(vec![pos2(end.x - 4.5, end.y - 1.0), pos2(end.x + 4.5, end.y - 1.0), pos2(end.x, end.y + 5.5)], col, Stroke::NONE));
        }
        Icon::ZoomOut => {
            // a magnifying glass with a minus
            let o = pos2(c.x - 2.5, c.y - 2.5);
            p.circle_stroke(o, 7.5, Stroke::new(2.0_f32, col));
            p.line_segment([pos2(c.x + 3.0, c.y + 3.0), pos2(c.x + 9.5, c.y + 9.5)], Stroke::new(3.0_f32, col));
            p.line_segment([pos2(o.x - 3.5, o.y), pos2(o.x + 3.5, o.y)], Stroke::new(1.6_f32, col));
        }
        Icon::Plus => {
            p.line_segment([pos2(c.x - 8.0, c.y), pos2(c.x + 8.0, c.y)], Stroke::new(2.4_f32, col));
            p.line_segment([pos2(c.x, c.y - 8.0), pos2(c.x, c.y + 8.0)], Stroke::new(2.4_f32, col));
        }
        Icon::Metronome => {
            let body = vec![pos2(c.x - 3.5, c.y - 9.0), pos2(c.x + 3.5, c.y - 9.0), pos2(c.x + 7.5, c.y + 9.0), pos2(c.x - 7.5, c.y + 9.0)];
            p.add(Shape::closed_line(body, st));
            p.line_segment([pos2(c.x - 6.0, c.y + 3.5), pos2(c.x + 6.0, c.y + 3.5)], st);
            p.line_segment([pos2(c.x, c.y + 3.5), pos2(c.x + 7.0, c.y - 7.0)], st);
        }
        Icon::Link => {
            // two aerials facing each other over a point
            p.circle_filled(c, 2.4, col);
            for (r, a) in [(5.8_f32, 0.8_f32), (9.6, 0.8)] {
                for side in [0.0, std::f32::consts::PI] {
                    let pts: Vec<Pos2> = (0..=10)
                        .map(|k| {
                            let t = side - a + 2.0 * a * k as f32 / 10.0;
                            pos2(c.x + r * t.cos(), c.y + r * t.sin())
                        })
                        .collect();
                    p.add(Shape::line(pts, st));
                }
            }
        }
        Icon::Books => {
            for x in [-7.0, -1.5] {
                p.rect_stroke(Rect::from_center_size(pos2(c.x + x, c.y), vec2(4.4, 17.0)), CornerRadius::same(1), st, egui::StrokeKind::Middle);
            }
            let lean = vec![pos2(c.x + 2.8, c.y - 6.6), pos2(c.x + 6.6, c.y - 8.0), pos2(c.x + 10.4, c.y + 7.0), pos2(c.x + 6.6, c.y + 8.4)];
            p.add(Shape::closed_line(lean, st));
        }
        Icon::Order => {
            for (k, len) in [(0, 9.0), (1, 6.0), (2, 9.0)] {
                let y = c.y - 6.5 + 6.5 * k as f32;
                p.circle_filled(pos2(c.x - 7.5, y), 1.9, col);
                p.line_segment([pos2(c.x - 2.5, y), pos2(c.x - 2.5 + len + 2.0, y)], st);
            }
        }
        Icon::Copy => {
            p.rect_stroke(Rect::from_min_max(pos2(c.x - 3.5, c.y - 4.0), pos2(c.x + 8.0, c.y + 9.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            p.add(Shape::line(vec![pos2(c.x - 7.5, c.y + 5.0), pos2(c.x - 7.5, c.y - 8.5), pos2(c.x + 4.0, c.y - 8.5)], st));
        }
        Icon::Bin => {
            p.line_segment([pos2(c.x - 8.0, c.y - 6.0), pos2(c.x + 8.0, c.y - 6.0)], st);
            p.line_segment([pos2(c.x - 2.8, c.y - 9.0), pos2(c.x + 2.8, c.y - 9.0)], st);
            p.add(Shape::line(vec![pos2(c.x - 6.0, c.y - 6.0), pos2(c.x - 5.0, c.y + 9.0), pos2(c.x + 5.0, c.y + 9.0), pos2(c.x + 6.0, c.y - 6.0)], st));
            for x in [-1.8, 1.8] {
                p.line_segment([pos2(c.x + x, c.y - 2.0), pos2(c.x + x, c.y + 5.0)], Stroke::new(1.4_f32, col));
            }
        }
        Icon::Lines => {
            for (y, len) in [(-7.0, 16.0), (-2.3, 11.0), (2.3, 16.0), (7.0, 8.0)] {
                p.line_segment([pos2(c.x - 8.0, c.y + y), pos2(c.x - 8.0 + len, c.y + y)], st);
            }
        }
        Icon::Paste => {
            p.rect_stroke(Rect::from_center_size(pos2(c.x, c.y + 0.8), vec2(14.0, 17.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            p.rect_filled(Rect::from_center_size(pos2(c.x, c.y - 8.0), vec2(7.0, 4.0)), CornerRadius::same(1), col);
            for y in [-1.0, 4.0] {
                p.line_segment([pos2(c.x - 3.5, c.y + y), pos2(c.x + 3.5, c.y + y)], Stroke::new(1.5_f32, col));
            }
        }
        Icon::Globe => {
            p.circle_stroke(c, 9.0, st);
            p.add(egui::epaint::EllipseShape::stroke(c, vec2(4.0, 9.0), Stroke::new(1.5_f32, col)));
            p.line_segment([pos2(c.x - 9.0, c.y), pos2(c.x + 9.0, c.y)], Stroke::new(1.5_f32, col));
        }
        Icon::Import => draw_import(p, c, col),
        Icon::Wave => {
            for (k, h) in [5.0_f32, 12.0, 18.0, 9.0, 14.0, 6.0].into_iter().enumerate() {
                let x = c.x - 8.75 + 3.5 * k as f32;
                p.line_segment([pos2(x, c.y - h / 2.0), pos2(x, c.y + h / 2.0)], Stroke::new(2.0_f32, col));
            }
        }
        Icon::Fork => {
            // a tuning fork
            let mut pts = vec![pos2(c.x - 4.5, c.y - 9.0)];
            pts.extend((0..=10).map(|k| {
                let a = std::f32::consts::PI * (1.0 - k as f32 / 10.0);
                pos2(c.x + 4.5 * a.cos(), c.y - 1.0 + 4.5 * a.sin())
            }));
            pts.push(pos2(c.x + 4.5, c.y - 9.0));
            p.add(Shape::line(pts, Stroke::new(2.0_f32, col)));
            p.line_segment([pos2(c.x, c.y + 3.5), pos2(c.x, c.y + 10.0)], Stroke::new(2.4_f32, col));
        }
        Icon::Speaker => {
            p.rect_filled(Rect::from_min_max(pos2(c.x - 9.0, c.y - 3.0), pos2(c.x - 5.5, c.y + 3.0)), CornerRadius::ZERO, col);
            p.add(Shape::convex_polygon(vec![pos2(c.x - 5.5, c.y - 3.0), pos2(c.x, c.y - 7.5), pos2(c.x, c.y + 7.5), pos2(c.x - 5.5, c.y + 3.0)], col, Stroke::NONE));
            for r in [4.5_f32, 8.5] {
                let pts: Vec<Pos2> = (0..=10)
                    .map(|k| {
                        let t = -0.8 + 1.6 * k as f32 / 10.0;
                        pos2(c.x + 0.5 + r * t.cos(), c.y + r * t.sin())
                    })
                    .collect();
                p.add(Shape::line(pts, st));
            }
        }
        Icon::Fretboard => {
            // a chord diagram: nut, strings, frets and two fingers
            p.line_segment([pos2(c.x - 8.0, c.y - 8.0), pos2(c.x + 8.0, c.y - 8.0)], Stroke::new(3.0_f32, col));
            for k in 0..4 {
                let x = c.x - 7.5 + 5.0 * k as f32;
                p.line_segment([pos2(x, c.y - 8.0), pos2(x, c.y + 9.0)], Stroke::new(1.2_f32, col));
            }
            for y in [0.5, 9.0] {
                p.line_segment([pos2(c.x - 7.5, c.y + y), pos2(c.x + 7.5, c.y + y)], Stroke::new(1.2_f32, col));
            }
            p.circle_filled(pos2(c.x - 2.5, c.y - 3.8), 2.6, col);
            p.circle_filled(pos2(c.x + 2.5, c.y + 4.8), 2.6, col);
        }
        Icon::Devices => {
            p.rect_stroke(Rect::from_min_max(pos2(c.x - 10.0, c.y - 8.0), pos2(c.x + 4.0, c.y + 3.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            p.line_segment([pos2(c.x - 7.0, c.y + 7.5), pos2(c.x, c.y + 7.5)], st);
            p.line_segment([pos2(c.x - 3.5, c.y + 3.0), pos2(c.x - 3.5, c.y + 7.5)], st);
            p.rect_filled(Rect::from_min_max(pos2(c.x + 3.0, c.y - 3.0), pos2(c.x + 10.5, c.y + 9.0)), CornerRadius::same(2), col);
        }
        Icon::People | Icon::Person => {
            let one = |o: Pos2, k: f32| {
                p.circle_filled(pos2(o.x, o.y - 4.5 * k), 3.8 * k, col);
                let mut pts = vec![pos2(o.x - 7.0 * k, o.y + 8.5 * k)];
                pts.extend((0..=10).map(|i| {
                    let a = std::f32::consts::PI * (1.0 - i as f32 / 10.0);
                    pos2(o.x + 7.0 * k * a.cos(), o.y + 8.5 * k - 7.5 * k * a.sin())
                }));
                p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
            };
            if matches!(icon, Icon::Person) {
                one(c, 1.0);
            } else {
                one(pos2(c.x - 5.5, c.y), 0.72);
                one(pos2(c.x + 5.5, c.y), 0.72);
            }
        }
        Icon::Keys => {
            p.rect_stroke(Rect::from_center_size(c, vec2(19.0, 14.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            for x in [-3.2, 3.2] {
                p.line_segment([pos2(c.x + x, c.y), pos2(c.x + x, c.y + 7.0)], Stroke::new(1.4_f32, col));
                p.rect_filled(Rect::from_min_max(pos2(c.x + x - 1.9, c.y - 7.0), pos2(c.x + x + 1.9, c.y + 1.5)), CornerRadius::ZERO, col);
            }
        }
        Icon::Save => {
            // a box with a lid: a copy put away
            p.rect_stroke(Rect::from_min_max(pos2(c.x - 9.0, c.y - 8.0), pos2(c.x + 9.0, c.y - 3.0)), CornerRadius::same(1), st, egui::StrokeKind::Middle);
            p.add(Shape::line(vec![pos2(c.x - 7.5, c.y - 3.0), pos2(c.x - 7.5, c.y + 8.5), pos2(c.x + 7.5, c.y + 8.5), pos2(c.x + 7.5, c.y - 3.0)], st));
            p.line_segment([pos2(c.x - 3.0, c.y + 1.5), pos2(c.x + 3.0, c.y + 1.5)], Stroke::new(2.2_f32, col));
        }
        Icon::Cloud => {
            p.circle_filled(pos2(c.x - 5.0, c.y + 2.5), 4.5, col);
            p.circle_filled(pos2(c.x + 0.5, c.y - 2.0), 6.2, col);
            p.circle_filled(pos2(c.x + 6.0, c.y + 2.8), 4.2, col);
            p.rect_filled(Rect::from_min_max(pos2(c.x - 5.0, c.y + 1.0), pos2(c.x + 6.0, c.y + 7.0)), CornerRadius::ZERO, col);
        }
        Icon::Clock => {
            p.circle_stroke(c, 9.0, st);
            p.add(Shape::line(vec![pos2(c.x, c.y - 5.5), c, pos2(c.x + 4.0, c.y + 2.5)], st));
        }
        Icon::Chart => {
            for (x, h) in [(-6.0, 7.0), (0.0, 16.0), (6.0, 11.0)] {
                p.rect_filled(Rect::from_min_max(pos2(c.x + x - 2.0, c.y + 8.0 - h), pos2(c.x + x + 2.0, c.y + 8.0)), CornerRadius::same(1), col);
            }
        }
        Icon::Info => {
            p.circle_stroke(c, 9.0, st);
            p.circle_filled(pos2(c.x, c.y - 4.3), 1.5, col);
            p.line_segment([pos2(c.x, c.y - 0.8), pos2(c.x, c.y + 5.0)], Stroke::new(2.2_f32, col));
        }
    }
}

/// Text in the heavier letters.
pub fn bold_text(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, col: Color32) {
    p.text(pos, align, text, crate::theme::bold(size), col);
}

/// "Import" glyph: an arrow into a tray.
pub fn draw_import(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.8_f32, col);
    p.line_segment([pos2(c.x, c.y - 10.0), pos2(c.x, c.y + 3.0)], s);
    p.line_segment([pos2(c.x - 5.0, c.y - 2.0), pos2(c.x, c.y + 3.0)], s);
    p.line_segment([pos2(c.x + 5.0, c.y - 2.0), pos2(c.x, c.y + 3.0)], s);
    p.line_segment([pos2(c.x - 9.0, c.y - 3.0), pos2(c.x - 9.0, c.y + 9.0)], s);
    p.line_segment([pos2(c.x - 9.0, c.y + 9.0), pos2(c.x + 9.0, c.y + 9.0)], s);
    p.line_segment([pos2(c.x + 9.0, c.y + 9.0), pos2(c.x + 9.0, c.y - 3.0)], s);
}

pub fn text_button(ui: &mut Ui, r: Rect, label: &str, col: Color32, id: Id) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(17.0), anim::mix(col, Color32::WHITE, anim::hover(ui, &resp)));
    resp
}

pub fn icon_text_button(ui: &mut Ui, r: Rect, label: &str, size: f32, id: Id) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    let lit = anim::hover(ui, &resp);
    if lit > 0.0 {
        ui.painter().rect_filled(r.shrink(5.0), CornerRadius::same(6), anim::white(14.0 * lit));
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(size), Color32::WHITE);
    resp
}

pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str) {
    Frame::default().fill(SEARCH_BG).corner_radius(CornerRadius::same(5)).inner_margin(Margin::symmetric(14, 7)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
            ui.painter().circle_stroke(pos2(r.center().x - 1.0, r.center().y - 1.0), 5.5, Stroke::new(1.6_f32, SEARCH_FG));
            ui.painter().line_segment(
                [pos2(r.center().x + 3.0, r.center().y + 3.0), pos2(r.center().x + 7.0, r.center().y + 7.0)],
                Stroke::new(1.8_f32, SEARCH_FG),
            );
            ui.add(
                crate::theme::field(text)
                    .hint_text(RichText::new(hint).color(SEARCH_FG))
                    .frame(false)
                    .desired_width(ui.available_width() - 26.0)
                    .font(FontId::proportional(16.0)),
            );
            if !text.is_empty() && ui.add(egui::Button::new(RichText::new("×").color(SEARCH_FG)).frame(false)).clicked() {
                text.clear();
            }
        });
    });
}

pub fn segmented(ui: &mut Ui, options: &[&str], selected: &mut usize, width: f32) {
    let h = 32.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(100.0), h), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(5), SEGMENTED_TRACK);
    let n = options.len().max(1) as f32;
    let seg_w = rect.width() / n;
    // one pill that slides to the chosen option
    let at = ui.ctx().animate_value_with_time(ui.id().with(("seg_pill", options, rect.left() as i32)), *selected as f32, anim::MOVE);
    let pill = Rect::from_min_size(pos2(rect.left() + seg_w * at, rect.top()), vec2(seg_w, h)).shrink(2.0);
    ui.painter().rect_filled(pill, CornerRadius::same(4), APP_COLOR);
    for (i, opt) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + seg_w * i as f32, rect.top()), vec2(seg_w, h)).shrink(2.0);
        let resp = ui.interact(r, ui.id().with(("seg", opt, i)), Sense::click());
        let sel = *selected == i;
        let lit = if sel { 1.0 } else { anim::hover(ui, &resp) };
        let size = if seg_w < 70.0 { 12.5 } else { 14.0 };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *opt, FontId::proportional(size), if sel { ON_ACCENT } else { anim::mix(SEARCH_FG, Color32::WHITE, lit) });
        if resp.clicked() {
            *selected = i;
        }
    }
}

/// What lies behind a list row: nothing but a hairline under it, a full-width
/// fill when it is the chosen one.
pub fn row_card(ui: &Ui, r: Rect, resp: &egui::Response, selected: bool) {
    let lit = if selected { 1.0 } else { 0.5 * anim::hover(ui, resp) };
    if lit > 0.0 {
        ui.painter().rect_filled(r, CornerRadius::ZERO, anim::mix(WINDOW_BG, LIST_SELECTED, lit));
    }
    ui.painter().hline(r.left() + 16.0..=r.right(), r.bottom() - 0.5, Stroke::new(1.0_f32, crate::theme::row_divider()));
}

/// A song in a list: the title with the artist under it, and the key in its
/// own column at the left. A favourite has its star beside the title.
pub fn song_row(ui: &mut Ui, title: &str, sub: &str, key: Option<&str>, fav: bool, selected: bool, number: Option<usize>) -> egui::Response {
    let w = ui.available_width();
    let h = 56.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    row_card(ui, r, &resp, selected);
    let p = ui.painter();
    let mut x = r.left() + 16.0;
    if let Some(n) = number {
        p.text(pos2(x + 16.0, r.center().y), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(14.0), LIST_SUB);
        x += 26.0;
    }
    if let Some(k) = key {
        let size = if k.chars().count() > 3 { 14.0 } else { 18.0 };
        bold_text(p, pos2(x, r.center().y), Align2::LEFT_CENTER, k, size, if selected { APP_COLOR } else { SECONDARY });
    }
    x += 46.0;
    let clip = Rect::from_min_max(pos2(x, r.top()), pos2(r.right() - 16.0, r.bottom()));
    let pc = p.with_clip_rect(clip.intersect(p.clip_rect()));
    let (at, align) = if sub.is_empty() { (pos2(x, r.center().y), Align2::LEFT_CENTER) } else { (pos2(x, r.top() + 8.0), Align2::LEFT_TOP) };
    let drawn = pc.text(at, align, title, crate::theme::bold(17.0), LIST_TEXT);
    if fav {
        draw_star(&pc, pos2((drawn.right() + 14.0).min(clip.right() - 10.0), drawn.center().y), 6.5, STAR_ON, true);
    }
    if !sub.is_empty() {
        pc.text(pos2(x, r.top() + 30.0), Align2::LEFT_TOP, sub, FontId::proportional(14.0), LIST_SUB);
    }
    resp
}

/// One row of a list that can be reordered.
pub struct Row {
    pub title: String,
    pub sub: String,
    pub key: Option<String>,
    pub fav: bool,
    pub selected: bool,
    pub number: Option<usize>,
}

/// True while a row of the reorder list `id` is being dragged: the scroll
/// area around it must not scroll with the same finger.
pub fn reorder_active(ctx: &egui::Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp::<usize>(id)).is_some()
}

/// Song rows that can be put in a new order with a finger: drag the handle
/// (three lines) on the right of a row up or down and let go. Returns each
/// row's response (for taps and long-press menus) and the move made, if any,
/// as (from, to).
pub fn reorder_list(ui: &mut Ui, id: Id, rows: &[Row]) -> (Vec<egui::Response>, Option<(usize, usize)>) {
    let from: Option<usize> = ui.data(|d| d.get_temp::<usize>(id)).filter(|f| *f < rows.len());
    let mut responses = Vec::with_capacity(rows.len());
    let mut rects = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let resp = song_row(ui, &r.title, &r.sub, r.key.as_deref(), r.fav, r.selected || from == Some(i), r.number);
        let hr = Rect::from_min_max(pos2(resp.rect.right() - 56.0, resp.rect.top()), resp.rect.max);
        let h = ui.interact(hr, id.with(i), Sense::drag());
        let col = if from == Some(i) { APP_COLOR } else { LIST_SUB };
        let c = hr.center();
        // a grip of six dots
        for dy in [-6.0, 0.0, 6.0] {
            for dx in [-4.0, 4.0] {
                ui.painter().circle_filled(pos2(c.x + dx, c.y + dy), 1.9, col);
            }
        }
        if h.drag_started() {
            ui.data_mut(|d| d.insert_temp(id, i));
        }
        rects.push(resp.rect);
        responses.push(resp);
    }
    let mut moved = None;
    if let Some(f) = from {
        // On a touch screen the finger's position is gone in the frame it
        // lifts, so the last position seen while dragging is kept.
        let last_key = id.with("last_pos");
        let (pos, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.any_down()));
        if let Some(p) = pos {
            ui.data_mut(|d| d.insert_temp(last_key, p));
        }
        let pos = pos.or_else(|| ui.data(|d| d.get_temp::<egui::Pos2>(last_key)));
        if let (Some(p), false) = (pos, rects.is_empty()) {
            // insertion point: before the first row whose middle is below the finger
            let to = rects.iter().filter(|r| r.center().y < p.y).count();
            let y = if to == 0 { rects[0].top() } else { rects[to - 1].bottom() };
            let x0 = rects[0].left();
            let x1 = rects[0].right();
            ui.painter().line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(3.0_f32, APP_COLOR));
            ui.painter().circle_filled(pos2(x0 + 4.0, y), 5.0, APP_COLOR);
            // scroll when the finger nears the top or bottom edge
            let clip = ui.clip_rect();
            // (faster the closer it is, the same on any screen's frame rate)
            let step = 900.0 * ui.input(|i| i.stable_dt).min(0.05);
            let up = ((clip.top() + 40.0 - p.y) / 40.0).clamp(0.0, 1.0);
            let dn = ((p.y - clip.bottom() + 40.0) / 40.0).clamp(0.0, 1.0);
            if up > 0.0 || dn > 0.0 {
                ui.scroll_with_delta(vec2(0.0, step * (up - dn)));
            }
            if !down {
                let dest = if to > f { to - 1 } else { to };
                if dest != f {
                    moved = Some((f, dest));
                }
            }
        }
        if !down {
            ui.data_mut(|d| {
                d.remove::<usize>(id);
                d.remove::<egui::Pos2>(last_key);
            });
        }
        ui.ctx().request_repaint();
    }
    (responses, moved)
}

/// The name of a group in a list, written as it is, over its line.
pub fn list_header(ui: &mut Ui, text: &str) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::ZERO, LIST_HEADER);
    bold_text(ui.painter(), pos2(r.left() + 16.0, r.bottom() - 6.0), Align2::LEFT_BOTTOM, text, 14.5, LIST_HEADER_TEXT);
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, MENU_DARK_STROKE));
}

/// A row that opens something: its name and, on the right, how many things it
/// holds.
pub fn browse_row(ui: &mut Ui, label: &str, count: Option<usize>, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 50.0), Sense::click());
    row_card(ui, r, &resp, selected);
    let p = ui.painter();
    p.text(pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(17.0), LIST_TEXT);
    if let Some(n) = count {
        p.text(pos2(r.right() - 18.0, r.center().y), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(15.0), LIST_SUB);
    }
    resp
}

pub fn group_label(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(text).font(crate::theme::bold(16.0)).color(LIST_TEXT));
}

/// The label of a row, on as many lines as it needs in `width`, with the
/// height the row then takes (44 when it fits on one line).
fn row_label(ui: &Ui, label: &str, width: f32) -> (std::sync::Arc<egui::Galley>, f32) {
    let g = ui.fonts(|f| f.layout(label.to_owned(), FontId::proportional(16.0), Color32::WHITE, width.max(80.0)));
    let h = (g.size().y + 16.0).max(44.0);
    (g, h)
}

pub fn menu_row(ui: &mut Ui, label: &str, value: &str) -> egui::Response {
    let w = ui.available_width();
    let value_w = if value.is_empty() {
        0.0
    } else {
        ui.fonts(|f| f.layout_no_wrap(value.to_owned(), FontId::proportional(15.0), DARK_LABEL).size().x) + 12.0
    };
    let (g, h) = row_label(ui, label, w - 20.0 - value_w);
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    let lit = anim::hover(ui, &resp);
    if lit > 0.0 {
        p.rect_filled(r, CornerRadius::same(6), anim::white(12.0 * lit));
    }
    p.galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    if !value.is_empty() {
        p.text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, value, FontId::proportional(15.0), DARK_LABEL);
    }
    p.line_segment([pos2(r.left() + 10.0, r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, row_divider()));
    resp
}

/// Row with an on/off switch; returns true when it changed.
pub fn toggle_row(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let w = ui.available_width();
    // 57 for the switch at the right, 10 before the label and 10 between them
    let (g, h) = row_label(ui, label, w - 77.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    p.galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    let sw = Rect::from_center_size(pos2(r.right() - 34.0, r.center().y), vec2(46.0, 26.0));
    let t = anim::on(ui, resp.id.with("knob"), *value, anim::MOVE);
    p.rect_filled(sw, CornerRadius::same(13), anim::mix(SEGMENTED_TRACK, APP_COLOR, t));
    let kx = egui::lerp(sw.left() + 13.0..=sw.right() - 13.0, t);
    p.circle_filled(pos2(kx, sw.center().y), 9.0, anim::mix(SEARCH_FG, ON_ACCENT, t));
    p.line_segment([pos2(r.left() + 10.0, r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, row_divider()));
    if resp.clicked() {
        *value = !*value;
        return true;
    }
    false
}

/// What a row of `option_row`/`switch_row` says: the name and, under it, a
/// short grey explanation. Both wrap in `width`.
fn option_text(ui: &Ui, name: &str, about: &str, width: f32) -> (std::sync::Arc<egui::Galley>, Option<std::sync::Arc<egui::Galley>>, f32) {
    let width = width.max(80.0);
    let name = ui.fonts(|f| f.layout(name.to_owned(), FontId::proportional(17.0), LIST_TEXT, width));
    let about = (!about.is_empty()).then(|| ui.fonts(|f| f.layout(about.to_owned(), FontId::proportional(14.0), DARK_LABEL, width)));
    let h = name.size().y + about.as_ref().map(|a| a.size().y + 2.0).unwrap_or(0.0);
    (name, about, h)
}

/// The line between two rows of a card; none above the first one.
fn row_line(ui: &Ui, r: Rect, first: bool, left: f32) {
    if !first {
        let y = r.top() - ui.spacing().item_spacing.y / 2.0;
        ui.painter().line_segment([pos2(left, y), pos2(r.right(), y)], Stroke::new(1.0_f32, row_divider()));
    }
}

/// A choice in a list: icon, name, a short explanation and, at the right, a
/// value or the "›" of something that opens.
pub fn option_row(ui: &mut Ui, icon: Icon, tint: Color32, name: &str, about: &str, value: &str) -> egui::Response {
    let first = ui.min_rect().height() < 1.0;
    let w = ui.available_width();
    let value_w = ui.fonts(|f| f.layout_no_wrap(value.to_owned(), FontId::proportional(16.0), DARK_LABEL).size().x);
    let (g, a, text_h) = option_text(ui, name, about, w - 42.0 - value_w - 14.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, (text_h + 16.0).max(52.0)), Sense::click());
    row_line(ui, r, first, r.left() + 42.0);
    let lit = anim::hover(ui, &resp);
    let p = ui.painter();
    if lit > 0.0 {
        p.rect_filled(r.expand2(vec2(6.0, 0.0)), CornerRadius::same(4), anim::white(12.0 * lit));
    }
    draw_icon(p, icon, pos2(r.left() + 14.0, r.center().y), anim::mix(tint, LIST_TEXT, 0.4 * lit));
    let top = r.center().y - text_h / 2.0;
    let at = pos2(r.left() + 42.0, top);
    let name_h = g.size().y;
    let col = if tint == DANGER { DANGER } else { LIST_TEXT };
    p.galley_with_override_text_color(at, g, col);
    if let Some(a) = a {
        p.galley(pos2(at.x, top + name_h + 2.0), a, DARK_LABEL);
    }
    p.text(pos2(r.right() - 2.0, r.center().y), Align2::RIGHT_CENTER, value, FontId::proportional(16.0), DARK_LABEL);
    resp
}

/// An on/off choice in a card; returns true when it changed.
pub fn switch_row(ui: &mut Ui, name: &str, about: &str, value: &mut bool) -> bool {
    let first = ui.min_rect().height() < 1.0;
    let w = ui.available_width();
    let (g, a, text_h) = option_text(ui, name, about, w - 60.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, (text_h + 16.0).max(46.0)), Sense::click());
    row_line(ui, r, first, r.left());
    let lit = anim::hover(ui, &resp);
    let p = ui.painter();
    if lit > 0.0 {
        p.rect_filled(r.expand2(vec2(6.0, 0.0)), CornerRadius::same(4), anim::white(12.0 * lit));
    }
    let top = r.center().y - text_h / 2.0;
    let name_h = g.size().y;
    p.galley(pos2(r.left(), top), g, LIST_TEXT);
    if let Some(a) = a {
        p.galley(pos2(r.left(), top + name_h + 2.0), a, DARK_LABEL);
    }
    let sw = Rect::from_center_size(pos2(r.right() - 23.0, r.center().y), vec2(46.0, 26.0));
    let t = anim::on(ui, resp.id.with("knob"), *value, anim::MOVE);
    p.rect_filled(sw, CornerRadius::same(13), anim::mix(SEGMENTED_TRACK, APP_COLOR, t));
    p.circle_filled(pos2(egui::lerp(sw.left() + 13.0..=sw.right() - 13.0, t), sw.center().y), 9.0, anim::mix(SEARCH_FG, ON_ACCENT, t));
    if resp.clicked() {
        *value = !*value;
        return true;
    }
    false
}

/// The parts of a panel, three in a row in one joined grid, to choose which
/// of them shows.
pub fn section_tiles(ui: &mut Ui, tiles: &[(Icon, &str)], chosen: &mut usize) {
    const GAP: f32 = 1.0;
    const H: f32 = 62.0;
    let w = ui.available_width();
    let tw = (w - 2.0 * GAP) / 3.0;
    let rows = tiles.len().div_ceil(3) as f32;
    let (all, _) = ui.allocate_exact_size(vec2(w, rows * H + (rows - 1.0) * GAP), Sense::hover());
    ui.painter().rect_filled(all.expand(1.0), CornerRadius::same(5), MENU_DARK_STROKE);
    for (k, (icon, name)) in tiles.iter().enumerate() {
        let min = all.min + vec2((k % 3) as f32 * (tw + GAP), (k / 3) as f32 * (H + GAP));
        let r = Rect::from_min_size(min, vec2(tw, H));
        let resp = ui.interact(r, ui.id().with(("section_tile", k)), Sense::click());
        if resp.clicked() {
            *chosen = k;
        }
        let lit = anim::hover(ui, &resp);
        let on = anim::on(ui, resp.id.with("on"), *chosen == k, anim::MOVE);
        let p = ui.painter();
        // only the outer corners of the grid are rounded
        let round = |at: bool| if at { 4 } else { 0 };
        let last = tiles.len() - 1;
        let corners = CornerRadius { nw: round(k == 0), ne: round(k == 2), sw: round(k == last - last % 3), se: round(k == last) };
        p.rect_filled(r, corners, anim::mix(anim::mix(MENU_DARK_BG, SEGMENTED_TRACK, lit), APP_COLOR, on));
        let col = anim::mix(LIST_TEXT, ON_ACCENT, on);
        draw_icon(p, *icon, pos2(r.center().x, r.top() + 22.0), anim::mix(SEARCH_FG, ON_ACCENT, on));
        // smaller when a long name would touch the edges
        let mut size = 15.0;
        while size > 10.0 && ui.fonts(|f| f.layout_no_wrap((*name).to_owned(), crate::theme::bold(size), col).size().x) > tw - 10.0 {
            size -= 0.5;
        }
        bold_text(p, pos2(r.center().x, r.bottom() - 14.0), Align2::CENTER_CENTER, name, size, col);
    }
}

/// A group of rows that belong together, parted by hairlines and nothing else.
pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::default()
        .inner_margin(Margin::symmetric(4, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

pub fn info_panel(ui: &mut Ui, what: &str, status: &str) {
    ui.add_space(20.0);
    ui.label(RichText::new(what).size(17.0));
    ui.add_space(8.0);
    ui.label(RichText::new(status).color(SECONDARY));
}

/// A "×" that closes what it stands in.
pub fn close_button(ui: &mut Ui, c: Pos2, id: Id) -> egui::Response {
    let resp = ui.interact(Rect::from_center_size(c, vec2(46.0, 46.0)), id, Sense::click());
    ui.painter().rect_filled(Rect::from_center_size(c, vec2(34.0, 34.0)), CornerRadius::same(5), anim::white(22.0 * anim::hover(ui, &resp)));
    let s = Stroke::new(2.0_f32, MENUBAR_FG);
    ui.painter().line_segment([pos2(c.x - 6.5, c.y - 6.5), pos2(c.x + 6.5, c.y + 6.5)], s);
    ui.painter().line_segment([pos2(c.x + 6.5, c.y - 6.5), pos2(c.x - 6.5, c.y + 6.5)], s);
    resp
}

/// The screen minus the system bars (see `crate::system_insets_px`).
pub fn safe_rect(ctx: &egui::Context) -> Rect {
    let s = ctx.screen_rect();
    let ppp = ctx.pixels_per_point().max(0.1);
    let [l, t, r, b] = crate::system_insets_px().map(|v| v / ppp);
    let rect = Rect::from_min_max(pos2(s.left() + l, s.top() + t), pos2(s.right() - r, s.bottom() - b));
    if rect.width() > 100.0 && rect.height() > 100.0 {
        rect
    } else {
        s
    }
}

/// A menu panel: full screen on phones, a 540×750 sheet on wide screens.
/// Returns true when "×" (or the backdrop) was tapped.
pub fn modal_frame(ctx: &egui::Context, title: &str, content: impl FnOnce(&mut Ui)) -> bool {
    let screen = safe_rect(ctx);
    let wide = screen.width() >= WIDE;
    let rect = if wide {
        Rect::from_center_size(screen.center(), vec2(MODAL_W, MODAL_H.min(screen.height() - 40.0)))
    } else {
        screen
    };
    let mut done = false;
    if wide {
        let back = egui::Area::new(Id::new("modal_backdrop")).order(Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0x08, 0x09, 0x12, 170));
            if resp.clicked() {
                done = true;
            }
        });
        anim::pop(ctx, back.response.layer_id, egui::Vec2::ZERO);
    }
    let sheet = egui::Area::new(Id::new("modal")).order(Order::Foreground).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
        ui.set_clip_rect(rect);
        let cr = if wide { 8 } else { 0 };
        ui.painter().rect_filled(rect, CornerRadius::same(cr), MENU_DARK_BG);
        if wide {
            ui.painter().rect_stroke(rect, CornerRadius::same(cr), Stroke::new(1.0_f32, MENU_DARK_STROKE), egui::StrokeKind::Inside);
        }
        // the title on the left, a "×" on the right, no bar behind them
        let hr = Rect::from_min_size(rect.min, vec2(rect.width(), 58.0));
        bold_text(&ui.painter().with_clip_rect(Rect::from_min_max(hr.min, pos2(hr.right() - 60.0, hr.bottom()))), pos2(hr.left() + 22.0, hr.center().y + 2.0), Align2::LEFT_CENTER, title, 23.0, MENUBAR_FG);
        if close_button(ui, pos2(hr.right() - 32.0, hr.center().y + 2.0), Id::new("modal_ok")).clicked() {
            done = true;
        }        let body = Rect::from_min_max(pos2(rect.left() + 14.0, hr.bottom() + 6.0), pos2(rect.right() - 14.0, rect.bottom() - 6.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
        ScrollArea::vertical().id_salt(("modal_scroll", title)).auto_shrink([false, false]).show(&mut child, |ui| {
            ui.set_width(body.width() - 8.0);
            content(ui);
            ui.add_space(30.0);
        });
        ui.allocate_rect(rect, Sense::hover());
    });
    // a sheet rises a little on a wide screen, more on a phone
    anim::pop(ctx, sheet.response.layer_id, vec2(0.0, if wide { 18.0 } else { 48.0 }));
    done
}

#[cfg(test)]
mod reorder_tests {
    use super::*;
    use eframe::egui::{Event, PointerButton, RawInput};

    fn rows() -> Vec<Row> {
        (0..4).map(|i| Row { title: format!("S{i}"), sub: String::new(), key: None, fav: false, selected: false, number: Some(i + 1) }).collect()
    }

    /// Press on a row's handle, move the finger up past the first row, let go:
    /// the row moves to the top, also inside a scroll area that scrolls by dragging.
    #[test]
    fn drag_handle_moves_row() {
        let ctx = egui::Context::default();
        crate::theme::set_fonts(&ctx, false);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 800.0));
        let mut moved = None;
        let frame = |events: Vec<Event>, moved: &mut Option<(usize, usize)>| {
            let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let busy = reorder_active(ctx, Id::new("t"));
                    ScrollArea::vertical().max_height(150.0).drag_to_scroll(!busy).auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let (_, m) = reorder_list(ui, Id::new("t"), &rows());
                        if m.is_some() {
                            *moved = m;
                        }
                    });
                });
            });
        };
        frame(vec![], &mut moved);
        // rows are 56 tall from y≈8 in a 150-tall scroll area; row 1's handle at x≈570
        let start = pos2(570.0, 8.0 + 56.0 + 28.0);
        frame(vec![Event::PointerMoved(start), Event::PointerButton { pos: start, button: PointerButton::Primary, pressed: true, modifiers: Default::default() }], &mut moved);
        for y in [85.0, 70.0, 50.0, 30.0, 20.0, 12.0] {
            frame(vec![Event::PointerMoved(pos2(570.0, y))], &mut moved);
        }
        // a finger lifting: button up and the pointer gone in the same frame
        frame(vec![Event::PointerButton { pos: pos2(570.0, 12.0), button: PointerButton::Primary, pressed: false, modifiers: Default::default() }, Event::PointerGone], &mut moved);
        frame(vec![], &mut moved);
        assert_eq!(moved, Some((1, 0)));
    }
}

/// The places of the app, in the rail or the tabs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NavItem {
    Songs,
    Sets,
    Tracks,
    Studio,
    Link,
    Style,
    More,
}

/// The pictures of the navigation, about 22 points wide.
pub fn draw_nav_icon(p: &egui::Painter, item: NavItem, c: Pos2, col: Color32) {
    let s = Stroke::new(2.2_f32, col);
    let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
    match item {
        NavItem::Songs => {
            // a pair of notes
            p.circle_filled(at(-6.0, 6.5), 3.4, col);
            p.circle_filled(at(6.0, 4.5), 3.4, col);
            p.line_segment([at(-3.4, 6.0), at(-3.4, -7.0)], s);
            p.line_segment([at(8.6, 4.0), at(8.6, -9.0)], s);
            p.line_segment([at(-3.8, -6.6), at(9.0, -8.8)], Stroke::new(3.6_f32, col));
        }
        NavItem::Sets => {
            // numbered lines
            for y in [-7.0, 0.0, 7.0] {
                p.circle_filled(at(-8.5, y), 2.1, col);
                p.line_segment([at(-3.0, y), at(10.0, y)], s);
            }
        }
        NavItem::Tracks => {
            // three faders
            for (x, y) in [(-8.0, 3.0), (0.0, -4.0), (8.0, 1.0)] {
                p.line_segment([at(x, -9.0), at(x, 9.0)], Stroke::new(1.8_f32, col));
                p.rect_filled(Rect::from_center_size(at(x, y), vec2(7.0, 5.0)), CornerRadius::same(2), col);
            }
        }
        NavItem::Studio => {
            // the wave of a sound
            for (i, h) in [3.0, 7.0, 10.0, 5.0, 8.0, 3.0].into_iter().enumerate() {
                let x = -10.0 + i as f32 * 4.0;
                p.line_segment([at(x, -h), at(x, h)], s);
            }
        }
        NavItem::Link => {
            // one device joined to two others
            p.line_segment([at(-6.0, 0.0), at(7.0, -6.5)], s);
            p.line_segment([at(-6.0, 0.0), at(7.0, 6.5)], s);
            p.circle_filled(at(-7.0, 0.0), 4.0, col);
            p.circle_filled(at(7.5, -6.5), 3.4, col);
            p.circle_filled(at(7.5, 6.5), 3.4, col);
        }
        NavItem::Style => {
            // a letter in two sizes
            p.text(at(-4.0, 0.0), Align2::CENTER_CENTER, "A", FontId::proportional(21.0), col);
            p.text(at(7.0, 3.0), Align2::CENTER_CENTER, "a", FontId::proportional(16.0), col);
        }
        NavItem::More => {
            for (x, y) in [(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)] {
                p.rect_filled(Rect::from_center_size(at(x, y), vec2(7.0, 7.0)), CornerRadius::same(2), col);
            }
        }
    }
}

/// The app's mark, the same tablet with notes as its icon.
pub fn draw_mark(p: &egui::Painter, c: Pos2) {
    const SIZE: f32 = 46.0;
    let ctx = p.ctx();
    let n = (SIZE * ctx.pixels_per_point()).round().max(16.0) as usize;
    let id = egui::Id::new("app mark");
    let kept = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).filter(|t| t.size()[0] == n);
    let tex = kept.unwrap_or_else(|| {
        let img = egui::ColorImage::from_rgba_unmultiplied([n, n], &crate::theme::icon_art(n as u32, 220.0));
        let t = ctx.load_texture("app mark", img, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let r = Rect::from_center_size(c, egui::Vec2::splat(n as f32 / ctx.pixels_per_point()));
    p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}
/// A button of the song header, lit behind the picture in use.
pub fn header_button(ui: &Ui, r: Rect, resp: &egui::Response, icon: Icon, active: bool) {
    let lit = anim::on(ui, resp.id.with("open"), active, anim::HOVER);
    let bg = anim::mix(anim::mix(MENUBAR_BG, SEGMENTED_TRACK, anim::hover(ui, resp)), LIST_SELECTED, lit);
    ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(r.width() - 4.0, 38.0)), CornerRadius::same(5), bg);
    draw_icon(ui.painter(), icon, r.center(), if active { APP_COLOR } else { MENUBAR_FG });
}

/// A small choice in a row of them.
pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let col = if selected { ON_ACCENT } else { MENUBAR_FG };
    let g = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(14.0), col);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 32.0), Sense::click());
    let bg = if selected { APP_COLOR } else { anim::mix(LIST_ROW, SEGMENTED_TRACK, anim::hover(ui, &resp)) };
    ui.painter().rect_filled(r, CornerRadius::same(5), bg);
    ui.painter().galley(r.center() - g.size() / 2.0, g, col);
    resp
}
