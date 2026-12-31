//! Colours, letters and sizes of the interface.

use eframe::egui::{self, Color32};

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Stage light on midnight blue. What is chosen or can be pressed first is
/// amber with dark ink on it.
pub const APP_COLOR: Color32 = rgb(0xF5B041);
/// Text and icons drawn on the amber.
pub const ON_ACCENT: Color32 = rgb(0x1A1626);
pub const SECONDARY: Color32 = rgb(0x8FB4FF);
pub const ACTIVE_TINT: Color32 = rgb(0xF9D79A);
pub const MENUBAR_BG: Color32 = rgb(0x1B1D2E);
pub const MENUBAR_FG: Color32 = rgb(0xF1F2FA);
pub const MENU_DARK_BG: Color32 = rgb(0x151726);
pub const MENU_DARK_INSET: Color32 = rgb(0x0E1019);
pub const MENU_DARK_STROKE: Color32 = rgb(0x313552);
pub const SEGMENTED_TRACK: Color32 = rgb(0x2A2E48);
pub const WINDOW_BG: Color32 = rgb(0x131522);
pub const DESK_BG: Color32 = rgb(0x2A2E48);
pub const PANE_HEADER_BG: Color32 = rgb(0x1B1D2E);
pub const SEARCH_BG: Color32 = rgb(0x262A42);
pub const SEARCH_FG: Color32 = rgb(0xA7ACC8);
pub const STAR_ON: Color32 = rgb(0xF5B041);
pub const STAR_OFF: Color32 = rgb(0x4A5074);
pub const DARK_LABEL: Color32 = rgb(0x969CBC);
pub const EMPTY_TEXT: Color32 = rgb(0x8A8FA8);
/// what erases something
pub const DANGER: Color32 = rgb(0xFF8A80);
/// Page behind the chart.
pub const PAGE_BG: Color32 = rgb(0xFBF7EF);
/// Text on the paper, and its quieter shade.
pub const PAGE_INK: Color32 = rgb(0x23202C);
pub const PAGE_SUB: Color32 = rgb(0x7A7268);
/// Chords on the paper, and in low light.
pub const CHORD_INK: Color32 = rgb(0xC2410C);
pub const CHORD_LOW: Color32 = APP_COLOR;
/// The band with the song's name, a step lighter than the menu above it.
pub const BAND_BG: Color32 = rgb(0x262B4A);
pub const BAND_LOW: Color32 = rgb(0x1B1D2E);
pub const BAND_SUB: Color32 = rgb(0xBFC4E0);
/// Lists: flat rows on the window, parted by hairlines.
pub const LIST_HEADER: Color32 = WINDOW_BG;
pub const LIST_ROW: Color32 = rgb(0x1F2236);
pub const LIST_SELECTED: Color32 = rgb(0x4A3B24);
pub const LIST_TEXT: Color32 = rgb(0xF1F2FA);
pub const LIST_SUB: Color32 = rgb(0x969CBC);
pub const LIST_HEADER_TEXT: Color32 = APP_COLOR;
/// The controls floating over the chart.
pub const CAPSULE_BG: Color32 = rgb(0x1B1D2E);
pub const GRAY: Color32 = rgb(0x80849C);
/// Selected and pressed things that keep white text.
pub const ACCENT_DEEP: Color32 = rgb(0x7A5A1E);

pub fn row_divider() -> Color32 {
    Color32::from_rgba_unmultiplied(0x9A, 0xA2, 0xD8, 20)
}

pub fn secondary_dim() -> Color32 {
    rgb(0x27304A)
}

pub fn section_color() -> Color32 {
    Color32::from_rgba_unmultiplied(0xF5, 0xB0, 0x41, 0x66)
}

/// The left rail, on wide screens.
pub const RAIL_W: f32 = 88.0;
/// The tabs at the bottom, on phones.
pub const TABS_H: f32 = 60.0;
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
        "teal" | "onsong" => Color32::from_rgb(0x12, 0x8C, 0x9A),
        hex if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        }
        _ => return None,
    };
    Some(c)
}

/// The typeface (Barlow, SIL Open Font License; see assets/fonts): drawn after
/// road signs, so it stays readable from a music stand's distance. Inter stays
/// behind it for the letters it lacks.
static BARLOW: &[u8] = include_bytes!("../assets/fonts/Barlow-Regular.ttf");
static BARLOW_BOLD: &[u8] = include_bytes!("../assets/fonts/Barlow-SemiBold.ttf");
static INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");

/// The heavier letters, for names and titles.
pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("bold".into()))
}

/// Typeface for the whole app: modern (Barlow) or classic (egui's own). The
/// classic faces stay behind for any letter the modern ones lack (♯ ♭, symbols).
pub fn set_fonts(ctx: &egui::Context, classic: bool) {
    let mut f = egui::FontDefinitions::default();
    for (name, data) in [("barlow", BARLOW), ("barlow-bold", BARLOW_BOLD), ("inter", INTER)] {
        f.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_static(data)));
    }
    let own = f.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    let mut list = own.clone();
    // with the classic faces Inter comes last: it has the arrows they lack
    list.insert(if classic { list.len() } else { 0 }, "inter".into());
    if !classic {
        list.insert(0, "barlow".into());
    }
    let mut heavy = vec!["barlow-bold".to_owned(), "inter".to_owned()];
    heavy.extend(own);
    f.families.insert(egui::FontFamily::Proportional, list);
    f.families.insert(egui::FontFamily::Name("bold".into()), heavy);
    ctx.set_fonts(f);
}

/// A one-line text field with room around the words.
pub fn field(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).margin(egui::Margin::symmetric(10, 6))
}

pub fn apply(ctx: &egui::Context) {
    // there from the very first picture: the titles ask for the bold face
    set_fonts(ctx, false);
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = WINDOW_BG;
    v.window_fill = MENU_DARK_BG;
    v.extreme_bg_color = SEARCH_BG;
    v.faint_bg_color = LIST_ROW;
    v.selection.bg_fill = ACCENT_DEEP;
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = APP_COLOR;
    v.widgets.inactive.bg_fill = rgb(0x4A5074);
    v.widgets.inactive.weak_bg_fill = rgb(0x2A2E48);
    v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.hovered.bg_fill = rgb(0x363B5C);
    v.widgets.hovered.weak_bg_fill = rgb(0x363B5C);
    v.widgets.active.bg_fill = ACCENT_DEEP;
    v.widgets.active.weak_bg_fill = ACCENT_DEEP;
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, rgb(0xE4E6F4));
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, MENU_DARK_STROKE);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = egui::CornerRadius::same(5);
    }
    v.window_corner_radius = egui::CornerRadius::same(8);
    v.menu_corner_radius = egui::CornerRadius::same(6);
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
        (TextStyle::Heading, bold(20.0)),
        (TextStyle::Monospace, FontId::new(15.0, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style(style);
}

/// The app's icon, drawn here (no image file): a tablet with music notes on
/// its lit screen and two more leaving it. RGBA, `n`×`n`.
pub fn app_icon(n: u32) -> Vec<u8> {
    icon(n, 256.0, true)
}

/// Only the tablet and its notes, on nothing, in the middle of a picture that
/// shows `span` of the icon's 256 units: the front layer of the Android icon
/// (404, the edge is for the launcher to cut) and the mark in the side bar.
pub fn icon_art(n: u32, span: f32) -> Vec<u8> {
    icon(n, span, false)
}

fn icon(n: u32, span: f32, tile: bool) -> Vec<u8> {
    const TOP: [f32; 3] = [44.0, 48.0, 92.0];
    const BOTTOM: [f32; 3] = [19.0, 21.0, 38.0];
    const INK: [f32; 3] = [27.0, 30.0, 58.0];
    const FRAME: [f32; 3] = [241.0, 242.0, 250.0];
    const GLOW: [f32; 3] = [255.0, 208.0, 122.0];
    const AMBER: [f32; 3] = [245.0, 168.0, 52.0];
    let s = n as f32 / span;
    let cover = |d: f32| (0.5 - d * s).clamp(0.0, 1.0);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let rounded = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        let (qx, qy) = (x.abs() - w + r, y.abs() - h + r);
        (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
    };
    // a note's head: an egg leaning to the right
    let head = |x: f32, y: f32, r: f32| {
        let (sin, cos) = (-0.38f32).sin_cos();
        let (u, v) = (x * cos + y * sin, y * cos - x * sin);
        ((u / r).powi(2) + (v / (r * 0.74)).powi(2)).sqrt() * (r * 0.74) - r * 0.74
    };
    // an eighth note with its head at the origin, `k` times its size
    let eighth = |x: f32, y: f32, k: f32| {
        let (x, y) = (x / k, y / k);
        let mut d = head(x, y, 14.0).min(rounded(x - 10.5, y + 28.0, 3.4, 29.0, 2.0));
        // the flag, a stroke that thins as it falls
        for i in 0..=24 {
            let t = i as f32 / 24.0;
            let o = 1.0 - t;
            let at = |a: f32, b: f32, c: f32, e: f32| o * o * o * a + 3.0 * o * o * t * b + 3.0 * o * t * t * c + t * t * t * e;
            let (bx, by) = (at(11.5, 13.0, 36.0, 25.0), at(-52.0, -36.0, -36.0, -12.0));
            d = d.min(((x - bx).powi(2) + (y - by).powi(2)).sqrt() - (5.0 - 2.8 * t));
        }
        d * k
    };
    let mut px = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let (cx, cy) = ((x as f32 + 0.5) / s - span / 2.0, (y as f32 + 0.5) / s - span / 2.0);
            let (mut c, mut alpha) = (mix(TOP, BOTTOM, (cy + 128.0) / 256.0), 0.0f32);
            if tile {
                alpha = cover(rounded(cx, cy, 120.0, 120.0, 60.0));
            }
            let mut paint = |col: [f32; 3], d: f32| {
                let a = cover(d);
                if a > 0.0 {
                    if tile {
                        c = mix(c, col, a);
                    } else {
                        let whole = a + alpha * (1.0 - a);
                        c = mix(c, col, a / whole);
                        alpha = whole;
                    }
                }
            };
            // the tablet, leaning a little to the left
            let (sin, cos) = (-0.17f32).sin_cos();
            let (dx, dy) = (cx + 23.0, cy - 5.0);
            let (u, v) = (dx * cos + dy * sin, dy * cos - dx * sin);
            paint(FRAME, rounded(u, v, 64.0, 90.0, 17.0));
            paint(INK, (u * u + (v + 82.0).powi(2)).sqrt() - 2.8);
            paint(mix(GLOW, AMBER, ((v + 76.0) / 152.0).clamp(0.0, 1.0)), rounded(u, v, 55.0, 74.0, 6.0));
            // two notes tied together on its screen
            let (l, r) = ((-25.0, 38.0), (20.0, 28.0));
            let stems = rounded(u - l.0 - 12.0, v - l.1 + 33.0, 4.2, 34.0, 1.0).min(rounded(u - r.0 - 12.0, v - r.1 + 33.0, 4.2, 34.0, 1.0));
            let beam = ((u - 9.5).abs() - 26.7).max((v + 26.0 + (u - 9.5) * 0.222).abs() - 8.6);
            paint(INK, head(u - l.0, v - l.1, 16.5).min(head(u - r.0, v - r.1, 16.5)).min(stems).min(beam));
            // and two on their way out
            paint(GLOW, eighth(cx - 69.0, cy + 26.0, 0.98));
            paint(AMBER, eighth(cx - 73.0, cy - 62.0, 0.66));
            let i = ((y * n + x) * 4) as usize;
            for k in 0..3 {
                px[i + k] = c[k].clamp(0.0, 255.0) as u8;
            }
            px[i + 3] = (alpha * 255.0) as u8;
        }
    }
    px
}
/// Width of the library beside the rail.
pub const LIBRARY_W: f32 = 430.0;

/// Room a wide page leaves at its right, so the play strip covers no text.
pub const STRIP_ROOM: f32 = 66.0;
