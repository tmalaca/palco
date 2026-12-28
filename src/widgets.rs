//! Small drawing helpers and dark-menu widgets shared by the screens.

use crate::anim;
use crate::i18n::tr;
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
    Star,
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
}

#[derive(Clone)]
pub enum Op {
    Text { pos: Pos2, text: String, font: FontId, color: Color32, bold: bool, italic: bool },
    Galley { pos: Pos2, galley: std::sync::Arc<egui::Galley>, color: Color32, bold: bool },
    Rect { rect: Rect, color: Color32 },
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
            Op::Rect { rect, color } => {
                painter.rect_filled(rect.translate(off), CornerRadius::same(6), color);
            }
            Op::Galley { pos, galley, color, bold } => {
                if bold && galley.job.sections.first().is_some_and(|s| needs_double(&s.format.font_id)) {
                    painter.galley(pos + off + vec2(0.7, 0.0), galley.clone(), color);
                }
                painter.galley(pos + off, galley, color);
            }
            Op::Text { pos, text, font, color, bold, italic } => {
                let double = bold && needs_double(&font);
                let mut job = egui::text::LayoutJob::default();
                job.append(&text, 0.0, egui::TextFormat { font_id: font, color, italics: italic, ..Default::default() });
                let g = painter.layout_job(job);
                if double {
                    painter.galley(pos + off + vec2(0.7, 0.0), g.clone(), color);
                }
                painter.galley(pos + off, g, color);
            }
        }
    }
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
            p.rect_stroke(Rect::from_center_size(pos2(c.x - 3.0, c.y), vec2(14.0, 11.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle);
            p.add(Shape::convex_polygon(
                vec![pos2(c.x + 5.0, c.y - 1.5), pos2(c.x + 10.0, c.y - 5.0), pos2(c.x + 10.0, c.y + 5.0), pos2(c.x + 5.0, c.y + 1.5)],
                col,
                Stroke::NONE,
            ));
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
            p.line_segment([pos2(c.x - 7.0, c.y + 7.0), pos2(c.x + 6.0, c.y - 6.0)], Stroke::new(4.0_f32, col));
            p.add(Shape::convex_polygon(vec![pos2(c.x - 9.5, c.y + 9.5), pos2(c.x - 8.5, c.y + 4.5), pos2(c.x - 4.5, c.y + 8.5)], col, Stroke::NONE));
            p.line_segment([pos2(c.x + 3.0, c.y + 9.5), pos2(c.x + 10.0, c.y + 9.5)], Stroke::new(1.6_f32, col));
        }
        Icon::Attach => {
            p.rect_stroke(Rect::from_center_size(c, vec2(9.0, 20.0)), CornerRadius::same(4), st, egui::StrokeKind::Middle);
            p.line_segment([pos2(c.x, c.y - 5.0), pos2(c.x, c.y + 6.0)], st);
        }
        Icon::Star => draw_star(p, c, 10.5, col, false),
        Icon::Edit => {
            // a wrench: a handle, and an open ring at its top-right end
            p.line_segment([pos2(c.x - 8.5, c.y + 8.5), pos2(c.x + 1.5, c.y - 1.5)], Stroke::new(4.2_f32, col));
            p.circle_filled(pos2(c.x - 8.5, c.y + 8.5), 2.1, col);
            let head = pos2(c.x + 4.5, c.y - 4.5);
            let gap = -std::f32::consts::FRAC_PI_4; // the jaw opens towards the top-right
            let pts: Vec<Pos2> = (0..=24)
                .map(|k| {
                    let a = gap + 0.55 + k as f32 / 24.0 * (std::f32::consts::TAU - 1.1);
                    pos2(head.x + 5.2 * a.cos(), head.y + 5.2 * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(3.4_f32, col)));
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
    }
}

/// Bold text (drawn twice, a hair apart, in the typeface that has no bold).
pub fn bold_text(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, col: Color32) -> Rect {
    if needs_double(&bold(size)) {
        p.text(pos + vec2(0.7, 0.0), align, text, bold(size), col);
    }
    p.text(pos, align, text, bold(size), col)
}

/// The song's key on a tile lit in the key's colour (a note, unlit, when there is none).
pub fn key_tile(p: &egui::Painter, r: Rect, key: Option<&str>, lit: bool) {
    let light = rgb(crate::light::gel(key));
    let k = key.map(str::trim).filter(|k| !k.is_empty());
    p.rect_filled(r, CornerRadius::same(10), if lit { light } else { lerp_color(MENU_DARK_BG, light, 0.2) });
    let col = if lit { Color32::BLACK } else { light };
    match k {
        Some(k) => {
            let size = [16.0, 16.0, 14.0, 12.5][k.chars().count().min(4).saturating_sub(1)];
            bold_text(&p.with_clip_rect(r.intersect(p.clip_rect())), r.center(), Align2::CENTER_CENTER, k, size, col);
        }
        None => draw_icon(p, Icon::Songs, r.center(), col),
    }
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
    bold_text(ui.painter(), r.center(), Align2::CENTER_CENTER, label, 16.0, if resp.hovered() { Color32::WHITE } else { col });
    resp
}

pub fn icon_text_button(ui: &mut Ui, r: Rect, label: &str, size: f32, id: Id) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    button_light(ui, r.shrink(5.0), &resp, false);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(size), MENUBAR_FG);
    resp
}

/// What a bare button shows under its icon: lit while `active`, faint under the pointer.
pub fn button_light(ui: &Ui, r: Rect, resp: &egui::Response, active: bool) {
    let on = crate::motion::follow(ui.ctx(), resp.id.with("light"), if active { 1.0 } else { 0.0 });
    let over = crate::motion::follow(ui.ctx(), resp.id.with("over"), if resp.hovered() { 1.0 } else { 0.0 });
    ui.painter().rect_filled(r, CornerRadius::same(10), MENU_DARK_STROKE.gamma_multiply(over * 0.6));
    ui.painter().rect_filled(r, CornerRadius::same(10), LIST_SELECTED.gamma_multiply(on));
}

pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str) {
    Frame::default().fill(SEARCH_BG).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
            ui.painter().circle_stroke(pos2(r.center().x - 1.0, r.center().y - 1.0), 5.5, Stroke::new(1.6_f32, SEARCH_FG));
            ui.painter().line_segment(
                [pos2(r.center().x + 3.0, r.center().y + 3.0), pos2(r.center().x + 7.0, r.center().y + 7.0)],
                Stroke::new(1.8_f32, SEARCH_FG),
            );
            // room for the "×" while something is written
            let room = ui.available_width() - if text.is_empty() { 0.0 } else { 34.0 };
            ui.add(
                egui::TextEdit::singleline(text)
                    .hint_text(RichText::new(hint).color(SEARCH_FG))
                    .frame(false)
                    .desired_width(room)
                    .font(FontId::proportional(16.0)),
            );
            if !text.is_empty() && ui.add(egui::Button::new(RichText::new("×").color(SEARCH_FG)).frame(false)).clicked() {
                text.clear();
            }
        });
    });
}

pub fn segmented(ui: &mut Ui, options: &[&str], selected: &mut usize, width: f32) {
    let h = 38.0;
    let (rect, track) = ui.allocate_exact_size(vec2(width.max(100.0), h), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), SEARCH_BG);
    let n = options.len().max(1) as f32;
    let seg_w = rect.width() / n;
    let seg = |i: f32| Rect::from_min_size(pos2(rect.left() + seg_w * i, rect.top()), vec2(seg_w, h)).shrink(3.0);
    // the light slides to the option chosen
    let at = crate::motion::follow(ui.ctx(), track.id, *selected as f32);
    ui.painter().rect_filled(seg(at), CornerRadius::same(8), PRESSED);
    // one size for all, so that the longest one fits its own part
    let size = if seg_w < 80.0 { 13.0 } else { 14.0 };
    let widest = options.iter().map(|o| ui.painter().layout_no_wrap(o.to_string(), bold(size), Color32::WHITE).size().x).fold(1.0, f32::max);
    let size = (size * ((seg_w - 12.0) / widest).min(1.0)).max(9.0);
    for (i, opt) in options.iter().enumerate() {
        let r = seg(i as f32);
        let resp = ui.interact(r, ui.id().with(("seg", opt, i)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, *selected == i, *opt));
        if *selected == i {
            bold_text(ui.painter(), r.center(), Align2::CENTER_CENTER, opt, size, Color32::WHITE);
        } else {
            let col = if resp.hovered() { Color32::WHITE } else { DARK_LABEL };
            ui.painter().text(r.center(), Align2::CENTER_CENTER, *opt, FontId::proportional(size), col);
        }
        if resp.clicked() {
            *selected = i;
        }
    }
}

/// A button for what cannot be undone: the first touch asks, with `sure` in the place of the
/// label, and another within five seconds does it. `draw` makes the button with that text.
pub fn asks_first(ui: &mut Ui, id: Id, label: &str, sure: &str, draw: impl FnOnce(&mut Ui, &str) -> egui::Response) -> bool {
    let now = ui.input(|i| i.time);
    let left = ui.data(|d| d.get_temp::<f64>(id)).map_or(0.0, |t| t + 5.0 - now);
    let clicked = draw(ui, if left > 0.0 { sure } else { label }).clicked();
    if left > 0.0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    if clicked {
        ui.data_mut(|d| if left > 0.0 { d.remove::<f64>(id) } else { d.insert_temp(id, now) });
    }
    clicked && left > 0.0
}

/// A song row: its key on a lit tile, title, artist, and a star for favourites.
pub fn song_row(ui: &mut Ui, title: &str, sub: &str, key: Option<&str>, fav: bool, selected: bool, number: Option<usize>) -> egui::Response {
    let w = ui.available_width();
    // kept in the song's text the same in every language
    let sub = if sub == crate::library::PLACEHOLDER_ARTIST { tr("(por arranjar)") } else { sub };
    let h = 56.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    list_row_bg(p, r, &resp, selected);
    let mut x = r.left() + 12.0;
    if let Some(n) = number {
        p.text(pos2(x + 8.0, r.center().y), Align2::CENTER_CENTER, n.to_string(), FontId::proportional(14.0), if selected { APP_COLOR } else { LIST_SUB });
        x += 26.0;
    }
    key_tile(p, Rect::from_center_size(pos2(x + 20.0, r.center().y), vec2(40.0, 40.0)), key, selected);
    x += 54.0;
    let pc = p.with_clip_rect(Rect::from_min_max(pos2(x, r.top()), pos2(r.right() - 10.0, r.bottom())).intersect(p.clip_rect()));
    let y = if sub.is_empty() { r.center().y } else { r.top() + 19.0 };
    let t = bold_text(&pc, pos2(x, y), Align2::LEFT_CENTER, title, 16.5, LIST_TEXT);
    if fav {
        draw_star(&pc, pos2(t.right() + 14.0, y), 6.5, STAR_ON, true);
    }
    if !sub.is_empty() {
        pc.text(pos2(x, r.top() + 38.0), Align2::LEFT_CENTER, sub, FontId::proportional(13.5), LIST_SUB);
    }
    resp
}

fn list_row_bg(p: &egui::Painter, r: Rect, resp: &egui::Response, selected: bool) {
    p.rect_filled(r, CornerRadius::ZERO, LIST_ROW);
    p.line_segment([pos2(r.left() + 14.0, r.bottom() - 0.5), pos2(r.right() - 14.0, r.bottom() - 0.5)], Stroke::new(1.0_f32, LIST_LINE));
    if selected || resp.hovered() {
        p.rect_filled(r.shrink2(vec2(6.0, 2.0)), CornerRadius::same(12), if selected { LIST_SELECTED } else { LIST_HOVER });
    }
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
        let col = if from == Some(i) { APP_COLOR } else { STAR_OFF };
        let c = hr.center();
        for dy in [-6.0, 0.0, 6.0] {
            ui.painter().line_segment([pos2(c.x - 11.0, c.y + dy), pos2(c.x + 11.0, c.y + dy)], Stroke::new(2.0_f32, col));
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

/// Heading of a group of rows ("Collections", "Sets").
pub fn list_header(ui: &mut Ui, text: &str) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::ZERO, LIST_ROW);
    bold_text(ui.painter(), pos2(r.left() + 16.0, r.bottom() - 8.0), Align2::LEFT_BOTTOM, text, 13.0, LIST_SUB);
}

/// One row of the "Browse" list: label, count and a chevron.
pub fn browse_row(ui: &mut Ui, label: &str, count: Option<usize>, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    let p = ui.painter();
    list_row_bg(p, r, &resp, selected);
    let cx = r.right() - 20.0;
    let clip = p.with_clip_rect(Rect::from_min_max(r.min, pos2(cx - 44.0, r.bottom())).intersect(p.clip_rect()));
    let at = pos2(r.left() + 16.0, r.center().y);
    if selected {
        bold_text(&clip, at, Align2::LEFT_CENTER, label, 16.0, APP_COLOR);
    } else {
        clip.text(at, Align2::LEFT_CENTER, label, FontId::proportional(16.0), LIST_TEXT);
    }
    chevron(p, pos2(cx, r.center().y));
    if let Some(n) = count {
        p.text(pos2(cx - 12.0, r.center().y), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(14.0), LIST_SUB);
    }
    resp
}

fn chevron(p: &egui::Painter, c: Pos2) {
    p.add(Shape::line(vec![pos2(c.x - 3.0, c.y - 5.0), pos2(c.x + 2.0, c.y), pos2(c.x - 3.0, c.y + 5.0)], Stroke::new(1.6_f32, STAR_OFF)));
}

pub fn group_label(ui: &mut Ui, text: &str) {
    ui.add_space(16.0);
    ui.label(RichText::new(text).font(bold(13.5)).color(DARK_LABEL));
}

pub fn menu_row(ui: &mut Ui, label: &str, value: &str) -> egui::Response {
    let w = ui.available_width();
    let vg = ui.painter().layout_no_wrap(value.to_string(), FontId::proportional(15.0), DARK_LABEL);
    // a long label takes a second line
    let g = ui.painter().layout(label.to_string(), FontId::proportional(16.0), MENUBAR_FG, (w - vg.size().x - 34.0).max(w * 0.4));
    let (r, resp) = ui.allocate_exact_size(vec2(w, (g.size().y + 16.0).max(44.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    button_light(ui, r, &resp, false);
    let p = ui.painter();
    p.galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, MENUBAR_FG);
    if value == "›" {
        chevron(p, pos2(r.right() - 12.0, r.center().y));
    } else if !value.is_empty() {
        p.galley(pos2(r.right() - 10.0 - vg.size().x, r.center().y - vg.size().y / 2.0), vg, DARK_LABEL);
    }
    p.line_segment([pos2(r.left() + 10.0, r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, LIST_LINE));
    resp
}

/// Row with an on/off switch; returns true when it changed.
pub fn toggle_row(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let w = ui.available_width();
    // a long label takes a second line
    let g = ui.painter().layout(label.to_string(), FontId::proportional(16.0), MENUBAR_FG, w - 76.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, (g.size().y + 16.0).max(44.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *value, label));
    let on = crate::motion::follow(ui.ctx(), resp.id.with("knob"), if *value { 1.0 } else { 0.0 });
    let p = ui.painter();
    p.galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, MENUBAR_FG);
    let sw = Rect::from_center_size(pos2(r.right() - 34.0, r.center().y), vec2(46.0, 26.0));
    p.rect_filled(sw, CornerRadius::same(13), lerp_color(PRESSED, APP_COLOR, on));
    let kx = egui::lerp((sw.left() + 13.0)..=(sw.right() - 13.0), on);
    p.circle_filled(pos2(kx, sw.center().y), 10.0, Color32::WHITE);
    p.line_segment([pos2(r.left() + 10.0, r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, LIST_LINE));
    if resp.clicked() {
        *value = !*value;
        return true;
    }
    false
}

pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::default().fill(RAISED_BG).corner_radius(CornerRadius::same(14)).inner_margin(Margin::same(14)).show(ui, |ui| {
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
/// Returns true when "OK" (or the backdrop) was tapped.
pub fn modal_frame(ctx: &egui::Context, title: &str, content: impl FnOnce(&mut Ui)) -> bool {
    let screen = safe_rect(ctx);
    let wide = screen.width() >= WIDE;
    let rect = if wide {
        Rect::from_center_size(screen.center(), vec2(MODAL_W, MODAL_H.min(screen.height() - 40.0)))
    } else {
        screen
    };
    // it rises into place
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    title.hash(&mut h);
    let t = crate::motion::enter(ctx, Id::new("modal_in"), h.finish(), 0, crate::motion::PANEL).0;
    let rect = rect.translate(vec2(0.0, (1.0 - t) * 16.0));
    let mut done = false;
    if wide {
        let shade = crate::motion::enter(ctx, Id::new("modal_shade"), 0, 0, crate::motion::PANEL).0;
        let back = egui::Area::new(Id::new("modal_backdrop")).order(Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha((shade * 165.0) as u8));
            if resp.clicked() {
                done = true;
            }
        });
        anim::pop(ctx, back.response.layer_id, egui::Vec2::ZERO);
    }
    let sheet = egui::Area::new(Id::new("modal")).order(Order::Foreground).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
        ui.set_clip_rect(rect);
        ui.set_opacity(t);
        let cr = if wide { 18 } else { 0 };
        ui.painter().rect_filled(rect, CornerRadius::same(cr), MENU_DARK_BG);
        if wide {
            ui.painter().rect_stroke(rect, CornerRadius::same(cr), Stroke::new(1.0_f32, MENU_DARK_STROKE), egui::StrokeKind::Inside);
        }
        let hr = Rect::from_min_size(rect.min, vec2(rect.width(), 56.0));
        ui.painter().text(pos2(hr.left() + 16.0, hr.center().y + 2.0), Align2::LEFT_CENTER, title, crate::theme::title(22.0), MENUBAR_FG);
        let ok = Rect::from_min_size(pos2(hr.right() - 84.0, hr.top()), vec2(80.0, 56.0));
        if text_button(ui, ok, "OK", APP_COLOR, Id::new("modal_ok")).clicked() {
            done = true;
        }
        let body = Rect::from_min_max(pos2(rect.left() + 14.0, hr.bottom() + 6.0), pos2(rect.right() - 14.0, rect.bottom() - 6.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
        ScrollArea::vertical().id_salt(("modal_scroll", title)).auto_shrink([false, false]).show(&mut child, |ui| {
            ui.set_width(body.width() - 8.0);
            // a slider leaves room for its value and its name
            ui.spacing_mut().slider_width = (body.width() * 0.4).min(200.0);
            content(ui);
            #[cfg(test)]
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("modal_over"), ui.min_rect().right() - body.right()));
            ui.add_space(30.0);
        });
        ui.allocate_rect(rect, Sense::hover());
    });
    // (it comes in above; this is only for the way out)
    anim::pop(ctx, sheet.response.layer_id, egui::Vec2::ZERO);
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
        set_fonts(&ctx, false);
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
