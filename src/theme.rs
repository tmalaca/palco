//! Colours and sizes of the interface.

use eframe::egui::{self, Color32, FontFamily, FontId};
use std::cell::Cell;

/// Stage light: whatever is on, chosen or playing. Text over it is black.
pub const APP_COLOR: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x40);
/// Stop, out of tune, attention.
pub const SECONDARY: Color32 = Color32::from_rgb(0xFF, 0x82, 0x66);
// Backstage: the darker, the further back.
pub const WINDOW_BG: Color32 = Color32::from_rgb(0x0B, 0x0A, 0x0E);
pub const MENUBAR_BG: Color32 = Color32::from_rgb(0x12, 0x11, 0x16);
pub const MENUBAR_FG: Color32 = Color32::from_rgb(0xF5, 0xF2, 0xEC);
pub const MENU_DARK_BG: Color32 = Color32::from_rgb(0x17, 0x16, 0x1C);
pub const PANE_HEADER_BG: Color32 = Color32::from_rgb(0x1B, 0x1A, 0x21);
/// Cards and menus that float over the rest.
pub const RAISED_BG: Color32 = Color32::from_rgb(0x21, 0x1F, 0x28);
pub const MENU_DARK_STROKE: Color32 = Color32::from_rgb(0x32, 0x2F, 0x3C);
/// Buttons, search field, the track of a switch.
pub const SEGMENTED_TRACK: Color32 = Color32::from_rgb(0x2C, 0x2A, 0x35);
pub const SEARCH_BG: Color32 = Color32::from_rgb(0x26, 0x24, 0x2E);
pub const SEARCH_FG: Color32 = Color32::from_rgb(0xA2, 0x9D, 0xB0);
pub const PRESSED: Color32 = Color32::from_rgb(0x4A, 0x46, 0x56);
pub const STAR_ON: Color32 = Color32::from_rgb(0xFF, 0xCC, 0x4D);
pub const STAR_OFF: Color32 = Color32::from_rgb(0x6E, 0x69, 0x7C);
pub const DARK_LABEL: Color32 = Color32::from_rgb(0xA2, 0x9D, 0xB0);
pub const EMPTY_TEXT: Color32 = Color32::from_rgb(0x9A, 0x95, 0xA8);
/// The page: paper in daylight, or a dark stage ("low light").
pub const PAGE_BG: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF7);
pub const PAGE_DARK: Color32 = Color32::from_rgb(0x0A, 0x09, 0x0C);
/// Box behind every chord on the light page.
pub const CHORD_BOX: Color32 = Color32::from_rgb(0xFF, 0xD0, 0x80);
/// Lists: row, row under the pointer, selected row, text.
pub const LIST_ROW: Color32 = MENU_DARK_BG;
pub const LIST_HOVER: Color32 = RAISED_BG;
pub const LIST_SELECTED: Color32 = Color32::from_rgb(0x35, 0x2B, 0x1D);
pub const LIST_LINE: Color32 = Color32::from_rgb(0x24, 0x22, 0x2B);
pub const LIST_TEXT: Color32 = MENUBAR_FG;
pub const LIST_SUB: Color32 = DARK_LABEL;
pub const GRAY: Color32 = Color32::from_rgb(0x80, 0x7B, 0x8E);

/// Room around what is written in a text field.
pub const FIELD_MARGIN: egui::Margin = egui::Margin { left: 10, right: 10, top: 8, bottom: 8 };

pub const MODAL_W: f32 = 540.0;
pub const MODAL_H: f32 = 750.0;
pub const MENUBAR_H: f32 = 54.0;
pub const LIVEBAR_H: f32 = 56.0;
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
        "teal" | "onsong" => Color32::from_rgb(0x00, 0xC6, 0xB3),
        hex if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        }
        _ => return None,
    };
    Some(c)
}

/// The modern typefaces (SIL Open Font License; see assets/fonts): Inter to read, its
/// semibold for chords and labels, and Bricolage Grotesque for titles.
static INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
static INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
static TITLES: &[u8] = include_bytes!("../assets/fonts/BricolageGrotesque-ExtraBold.ttf");

thread_local! {
    /// The classic typeface (egui's own) is in use: it has no bold. (All the drawing is done
    /// in one thread.)
    static CLASSIC: Cell<bool> = const { Cell::new(false) };
}

/// How long egui's own fades take.
pub const FADES: f32 = 0.15;

/// Typeface for the whole app: modern or classic. The classic faces stay behind the
/// modern ones for any letter they lack (♯ ♭, symbols).
pub fn set_fonts(ctx: &egui::Context, classic: bool) {
    let mut f = egui::FontDefinitions::default();
    let base = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut families: [(FontFamily, &[&str]); 3] = [
        (FontFamily::Proportional, &["inter"]),
        (FontFamily::Name("bold".into()), &["inter-bold", "inter"]),
        (FontFamily::Name("title".into()), &["titles", "inter-bold", "inter"]),
    ];
    for (name, data) in [("inter", INTER), ("inter-bold", INTER_BOLD), ("titles", TITLES)] {
        f.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_static(data)));
    }
    for (family, own) in &mut families {
        let own = own.iter().map(|s| s.to_string());
        // each stands in for the letters the other lacks (the classic faces have no arrows)
        let faces = if classic { base.iter().cloned().chain(own).collect() } else { own.chain(base.iter().cloned()).collect() };
        f.families.insert(family.clone(), faces);
    }
    CLASSIC.set(classic);
    ctx.set_fonts(f);
}

/// Bold text. The classic typeface has none: there it is drawn twice (see `needs_double`).
pub fn bold(size: f32) -> FontId {
    face("bold", size)
}

/// Song titles and other large headings.
pub fn title(size: f32) -> FontId {
    face("title", size)
}

fn face(name: &str, size: f32) -> FontId {
    let family = if CLASSIC.get() { FontFamily::Proportional } else { FontFamily::Name(name.into()) };
    FontId::new(size, family)
}

/// Bold text in this font has to be drawn twice, a hair apart, to look bold.
pub fn needs_double(font: &FontId) -> bool {
    !matches!(font.family, FontFamily::Name(_))
}

pub fn rgb(c: crate::light::Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = WINDOW_BG;
    v.window_fill = MENU_DARK_BG;
    v.extreme_bg_color = SEARCH_BG;
    v.faint_bg_color = PANE_HEADER_BG;
    v.selection.bg_fill = Color32::from_rgb(0x7A, 0x52, 0x14);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = APP_COLOR;
    v.widgets.inactive.bg_fill = PRESSED; // checkboxes and sliders
    v.widgets.inactive.weak_bg_fill = SEGMENTED_TRACK;
    v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.widgets.hovered.bg_fill = MENU_DARK_STROKE;
    v.widgets.hovered.weak_bg_fill = MENU_DARK_STROKE;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = egui::CornerRadius::same(8);
    }
    v.slider_trailing_fill = true;
    v.widgets.active.bg_fill = PRESSED;
    v.widgets.active.weak_bg_fill = PRESSED;
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, MENUBAR_FG);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, MENU_DARK_STROKE);
    style.visuals = v;
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.interact_size.y = 34.0;
    style.spacing.slider_width = 200.0;
    style.spacing.icon_width = 22.0;
    style.spacing.icon_width_inner = 14.0;
    use egui::TextStyle;
    // egui's own fades (menus, folding sections, scroll bars, tooltips)
    style.animation_time = FADES;
    // thin scroll bars that widen under the mouse and leave no gutter
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    crate::anim::install(ctx);
    style.text_styles = [
        (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(16.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(15.5, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(15.0, FontFamily::Monospace)),
    ]
    .into();
    ctx.set_style(style);
}
