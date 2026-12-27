//! Colours and sizes of the interface.

use eframe::egui::{self, Color32};

pub const APP_COLOR: Color32 = Color32::from_rgb(0x00, 0xC6, 0xB3); // defaultAppColor
pub const SECONDARY: Color32 = Color32::from_rgb(0xFF, 0xA2, 0x34); // secondary
pub const ACTIVE_TINT: Color32 = Color32::from_rgb(0xB9, 0xEA, 0xE3);
pub const MENUBAR_BG: Color32 = Color32::from_rgb(0x29, 0x29, 0x29); // (41,41,41)
pub const MENUBAR_FG: Color32 = Color32::WHITE;
pub const MENU_DARK_BG: Color32 = Color32::from_rgb(0x15, 0x15, 0x15);
pub const MENU_DARK_INSET: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const MENU_DARK_STROKE: Color32 = Color32::from_rgb(0x3C, 0x3C, 0x3C);
pub const SEGMENTED_TRACK: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3C);
pub const WINDOW_BG: Color32 = Color32::from_rgb(0x17, 0x17, 0x17);
pub const DESK_BG: Color32 = Color32::from_rgb(0x40, 0x40, 0x40);
pub const PANE_HEADER_BG: Color32 = Color32::from_rgb(0x16, 0x16, 0x16);
pub const SEARCH_BG: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3A);
pub const SEARCH_FG: Color32 = Color32::from_rgb(0xAA, 0xAA, 0xAA);
pub const STAR_ON: Color32 = Color32::from_rgb(0xFF, 0xCC, 0x00);
pub const STAR_OFF: Color32 = Color32::from_rgb(0xC7, 0xC7, 0xCC);
pub const DARK_LABEL: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
pub const EMPTY_TEXT: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
/// Page behind the chart (224,224,224).
pub const PAGE_BG: Color32 = Color32::from_rgb(0xE0, 0xE0, 0xE0);
/// Box behind every chord (sampled 112,224,213).
pub const CHORD_BOX: Color32 = Color32::from_rgb(0x70, 0xE0, 0xD5);
/// Light list rows: group header, row, selected row, text (sampled).
pub const LIST_HEADER: Color32 = Color32::from_rgb(0xD4, 0xD4, 0xD4);
pub const LIST_ROW: Color32 = Color32::WHITE;
pub const LIST_SELECTED: Color32 = Color32::from_rgb(0xBF, 0xF1, 0xEC);
pub const LIST_TEXT: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1A);
pub const LIST_SUB: Color32 = Color32::from_rgb(0x6E, 0x6E, 0x6E);
pub const LIST_HEADER_TEXT: Color32 = Color32::from_rgb(0x6A, 0x6A, 0x6A);
/// Round floating buttons at the bottom right (sampled 161,161,161).
pub const ROUND_BTN: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xA1);
pub const GRAY: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);

/// rowDivider = #808080 at 7 % opacity
pub fn row_divider() -> Color32 {
    Color32::from_rgba_unmultiplied(0x80, 0x80, 0x80, (0.07 * 255.0) as u8 + 6)
}

/// secondaryAppColorDim = secondary × 0.24
pub fn secondary_dim() -> Color32 {
    let f = 0.24;
    Color32::from_rgb((0xFF as f32 * f) as u8, (0xA2 as f32 * f) as u8, (0x34 as f32 * f) as u8)
}

/// sectionColor default 00C6B3 at 0x66 alpha
pub fn section_color() -> Color32 {
    Color32::from_rgba_unmultiplied(0x00, 0xC6, 0xB3, 0x66)
}

pub const MODAL_W: f32 = 540.0;
pub const MODAL_H: f32 = 750.0;
pub const MENUBAR_H: f32 = 54.0;
pub const LIVEBAR_H: f32 = 46.0;
pub const WIDE: f32 = 700.0;

pub fn named_color(name: &str) -> Option<Color32> {
    let n = name.trim().trim_start_matches('#').to_lowercase();
    let c = match n.as_str() {
        "red" => Color32::from_rgb(0xFF, 0x00, 0x00),
        "orange" => Color32::from_rgb(0xFF, 0x96, 0x00),
        "yellow" => Color32::from_rgb(0xFF, 0xE6, 0x00),
        "green" => Color32::from_rgb(0x3C, 0xB0, 0x00),
        "blue" => Color32::from_rgb(0x00, 0x66, 0xFF),
        "purple" => Color32::from_rgb(0x99, 0x33, 0xCC),
        "pink" => Color32::from_rgb(0xFF, 0x00, 0xB4),
        "gray" | "grey" => Color32::from_rgb(0x80, 0x80, 0x80),
        "black" => Color32::BLACK,
        "white" => Color32::WHITE,
        "teal" | "onsong" => APP_COLOR,
        hex if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        }
        _ => return None,
    };
    Some(c)
}

/// The modern typeface (Inter, SIL Open Font License; see assets/fonts).
static INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");

/// Typeface for the whole app: modern (Inter) or classic (egui's own). The
/// classic faces stay behind Inter for any letter it lacks (♯ ♭, symbols).
pub fn set_fonts(ctx: &egui::Context, classic: bool) {
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("inter".into(), std::sync::Arc::new(egui::FontData::from_static(INTER)));
    if let Some(list) = f.families.get_mut(&egui::FontFamily::Proportional) {
        // with the classic faces Inter comes last: it has the arrows they lack
        let at = if classic { list.len() } else { 0 };
        list.insert(at, "inter".into());
    }
    ctx.set_fonts(f);
}

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = WINDOW_BG;
    v.window_fill = MENU_DARK_BG;
    v.extreme_bg_color = SEARCH_BG;
    v.faint_bg_color = Color32::from_rgb(0x1E, 0x1E, 0x1E);
    v.selection.bg_fill = Color32::from_rgb(0x00, 0x8A, 0x7D);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = APP_COLOR;
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x2C, 0x2C, 0x2E);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2C, 0x2C, 0x2E);
    v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x3A, 0x3A, 0x3C);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x3A, 0x3A, 0x3C);
    v.widgets.active.bg_fill = Color32::from_rgb(0x00, 0x8A, 0x7D);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x00, 0x8A, 0x7D);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(0xE6, 0xE6, 0xE6));
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, MENU_DARK_STROKE);
    style.visuals = v;
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.interact_size.y = 34.0;
    style.spacing.slider_width = 200.0;
    // egui's own fades (menus, folding sections, scroll bars, tooltips)
    style.animation_time = 0.15;
    // thin scroll bars that widen under the mouse and leave no gutter
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    crate::anim::install(ctx);
    use egui::{FontFamily, FontId, TextStyle};
    style.text_styles = [
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(16.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(16.0, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(15.0, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style(style);
}

/// The app's icon, drawn here (no image file): a white eighth note on a
/// rounded square in the app colour. RGBA, `n`×`n`.
pub fn app_icon(n: u32) -> Vec<u8> {
    fn seg(p: (f32, f32), a: (f32, f32), b: (f32, f32), r: f32) -> f32 {
        let (pa, ba) = ((p.0 - a.0, p.1 - a.1), (b.0 - a.0, b.1 - a.1));
        let h = ((pa.0 * ba.0 + pa.1 * ba.1) / (ba.0 * ba.0 + ba.1 * ba.1)).clamp(0.0, 1.0);
        ((pa.0 - ba.0 * h).powi(2) + (pa.1 - ba.1 * h).powi(2)).sqrt() - r
    }
    let s = n as f32 / 256.0;
    let mut px = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let p = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            // rounded square
            let (qx, qy) = ((p.0 - 128.0).abs() - 120.0 + 52.0, (p.1 - 128.0).abs() - 120.0 + 52.0);
            let bg = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - 52.0;
            // note head: a tilted ellipse
            let (dx, dy) = (p.0 - 104.0, p.1 - 186.0);
            let (c, si) = ((-0.4f32).cos(), (-0.4f32).sin());
            let (ex, ey) = ((dx * c + dy * si) / 40.0, (-dx * si + dy * c) / 28.0);
            let head = ((ex * ex + ey * ey).sqrt() - 1.0) * 28.0;
            let stem = seg(p, (137.0, 186.0), (137.0, 44.0), 8.0);
            let flag = seg(p, (137.0, 46.0), (184.0, 92.0), 9.0).min(seg(p, (184.0, 92.0), (176.0, 138.0), 9.0));
            let note = head.min(stem).min(flag);
            let cover = |d: f32| (0.5 - d * s).clamp(0.0, 1.0);
            let (a_bg, a_note) = (cover(bg), cover(note));
            // a soft light from the top
            let t = p.1 / 256.0;
            let base = [APP_COLOR.r() as f32 * (1.08 - 0.25 * t), APP_COLOR.g() as f32 * (1.08 - 0.25 * t), APP_COLOR.b() as f32 * (1.08 - 0.25 * t)];
            let i = ((y * n + x) * 4) as usize;
            for k in 0..3 {
                px[i + k] = (base[k].min(255.0) * (1.0 - a_note) + 255.0 * a_note) as u8;
            }
            px[i + 3] = (a_bg * 255.0) as u8;
        }
    }
    px
}
