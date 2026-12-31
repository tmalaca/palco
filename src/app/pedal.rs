//! The page-turn pedal: a plain drawing of the one in use, with the switches
//! that do something lit, and what each of them does.

use super::connect::trigger_name;
use super::*;
use serde::{Deserialize, Serialize};

/// What a switch of the pedal does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Act {
    #[default]
    Nothing,
    Prev,
    Next,
    PrevSong,
    NextSong,
    Start,
    Metronome,
    Autoscroll,
    FullScreen,
}

impl Act {
    const ALL: [Act; 9] =
        [Act::Prev, Act::Next, Act::PrevSong, Act::NextSong, Act::Start, Act::Metronome, Act::Autoscroll, Act::FullScreen, Act::Nothing];

    fn name(self) -> &'static str {
        match self {
            Act::Nothing => tr("Nada"),
            Act::Prev => tr("Recuar página"),
            Act::Next => tr("Avançar página"),
            Act::PrevSong => tr("Música anterior"),
            Act::NextSong => tr("Música seguinte"),
            Act::Start => tr("Ir ao início"),
            Act::Metronome => tr("Metrónomo"),
            Act::Autoscroll => tr("Rolagem automática"),
            Act::FullScreen => tr("Ecrã inteiro"),
        }
    }
}

/// One switch: what it sends (a key, a MIDI note or controller) and what it does.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Switch {
    pub key: String,
    pub midi: Option<u8>,
    pub act: Act,
}

impl Switch {
    /// It has something to do and a way to be told.
    pub fn is_set(&self) -> bool {
        self.act != Act::Nothing && (self.midi.is_some() || !self.key.is_empty())
    }

    fn signal(&self) -> String {
        match (self.key.is_empty(), self.midi) {
            (true, None) => "—".to_string(),
            (false, None) => key_name(&self.key),
            (true, Some(t)) => trigger_name(t),
            (false, Some(t)) => format!("{} · {}", key_name(&self.key), trigger_name(t)),
        }
    }
}

fn key_name(k: &str) -> String {
    match k {
        "PageUp" => "Page Up".into(),
        "PageDown" => "Page Down".into(),
        "Space" => tr("Espaço").into(),
        "Up" => "↑".into(),
        "Down" => "↓".into(),
        "Left" => "←".into(),
        "Right" => "→".into(),
        _ => k.to_string(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// two or more wide plates to press with the foot
    Pads,
    /// round metal buttons
    Buttons,
    /// plates that tilt, higher at the back
    Plates,
}

struct Model {
    id: &'static str,
    name: &'static str,
    n: usize,
    shape: Shape,
    /// any of these in the name the pedal gives itself
    words: &'static [&'static str],
}

const fn model(id: &'static str, name: &'static str, n: usize, shape: Shape, words: &'static [&'static str]) -> Model {
    Model { id, name, n, shape, words }
}

/// The pedals known by name; the larger ones first, as some share a word.
const MODELS: [Model; 16] = [
    model("airturn-quad", "AirTurn QUAD", 4, Shape::Pads, &["quad 200", "quad 500", "airturn quad"]),
    model("airturn-s6", "AirTurn BT500S-6", 6, Shape::Buttons, &["bt500s-6", "bt500s6"]),
    model("airturn-s4", "AirTurn BT500S-4", 4, Shape::Buttons, &["bt500s-4", "bt500s4"]),
    model("airturn-s2", "AirTurn BT500S-2", 2, Shape::Buttons, &["bt500s"]),
    model("airturn", "AirTurn DUO / PED", 2, Shape::Pads, &["airturn", "duo 200", "duo 500"]),
    model("dragonfly", "PageFlip Dragonfly", 4, Shape::Plates, &["dragonfly"]),
    model("pageflip", "PageFlip Firefly / Butterfly", 2, Shape::Plates, &["pageflip", "firefly", "butterfly"]),
    model("mvave", "M-VAVE Cube Turner", 2, Shape::Pads, &["cube turner", "cubeturner", "m-vave", "mvave"]),
    model("donner", "Donner", 2, Shape::Pads, &["donner"]),
    model("lekato", "LEKATO", 2, Shape::Pads, &["lekato"]),
    model("blueboard", "iRig BlueBoard", 4, Shape::Pads, &["blueboard"]),
    model("blueturn", "iRig BlueTurn", 2, Shape::Buttons, &["blueturn"]),
    model("airstep", "XSONIC AIRSTEP", 5, Shape::Buttons, &["airstep"]),
    model("g2", "", 2, Shape::Pads, &["page turner", "pageturner", "turner", "pedal", "footswitch", "foot switch"]),
    model("g4", "", 4, Shape::Buttons, &[]),
    model("g1", "", 1, Shape::Buttons, &[]),
];

impl Model {
    fn title(&self) -> String {
        match (self.name, self.n) {
            ("", 1) => tr("Outro, com 1 gatilho").to_string(),
            ("", n) => crate::tf!("Outro, com {n} gatilhos"),
            (name, _) => name.to_string(),
        }
    }
}

fn by_id(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// The first of the connected things that is a known pedal, and its own name.
fn detect(names: &[String]) -> Option<(&'static Model, String)> {
    MODELS.iter().find_map(|m| {
        let hit = names.iter().find(|n| {
            let low = n.to_lowercase();
            m.words.iter().any(|w| low.contains(w))
        })?;
        let name = hit.split_once(": ").map_or(hit.as_str(), |x| x.1).trim();
        // a tablet lists the pedal as the keyboard it passes for
        Some((m, name.strip_suffix(" Keyboard").unwrap_or(name).to_string()))
    })
}

/// The switches as they are set, one for each the pedal has. Two always turn
/// the pages, as every pedal of this kind sends Page Up and Page Down.
fn switches(s: &crate::library::Settings, n: usize) -> Vec<Switch> {
    let mut out = s.pedal_switches.clone();
    if out.is_empty() {
        let prev = Switch { key: "PageUp".into(), midi: s.midi_prev, act: Act::Prev };
        let next = Switch { key: "PageDown".into(), midi: s.midi_next, act: Act::Next };
        out = if n == 1 { vec![next] } else { vec![prev, next] };
    }
    out.resize(n, Switch::default());
    out
}

/// The switch a new signal belongs to; any other that had it lets go of it.
fn learn(list: &mut [Switch], at: usize, key: Option<&str>, midi: Option<u8>) {
    for (i, s) in list.iter_mut().enumerate() {
        if let Some(k) = key {
            if i == at {
                s.key = k.to_string();
            } else if s.key == k {
                s.key.clear();
            }
        }
        if midi.is_some() {
            if i == at {
                s.midi = midi;
            } else if s.midi == midi {
                s.midi = None;
            }
        }
    }
}

/// Names of the keyboards and pedals this device knows, to tell the model.
fn device_names() -> Vec<String> {
    #[cfg(target_os = "android")]
    return crate::ime::midi::keyboards();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // the Bluetooth things paired with this computer; the names are in hexadecimal
        let out = std::process::Command::new("reg")
            .args(["query", r"HKLM\SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices", "/s", "/v", "Name"])
            .creation_flags(0x0800_0000)
            .output();
        return out.map(|o| registry_names(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
    }
    #[cfg(target_os = "linux")]
    return std::fs::read_to_string("/proc/bus/input/devices")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| Some(l.strip_prefix("N: Name=")?.trim_matches('"').to_string()))
        .collect();
    #[allow(unreachable_code)]
    Vec::new()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn registry_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let hex = l.split_once("REG_BINARY")?.1.trim();
            let bytes: Vec<u8> = hex.as_bytes().chunks(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
            let name = String::from_utf8_lossy(&bytes).trim_matches('\0').trim().to_string();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

impl PalcoApp {
    fn pedal_model(&self) -> (&'static Model, Option<String>) {
        let found = detect(&self.conn.midi_devices).or_else(|| detect(&self.conn.pedal_names));
        match by_id(&self.lib.settings.pedal_model) {
            Some(m) => (m, found.filter(|f| f.0.id == m.id).map(|f| f.1)),
            None => match found {
                Some((m, name)) => (m, Some(name)),
                None => (by_id("g2").unwrap_or(&MODELS[0]), None),
            },
        }
    }

    fn pedal_list(&self) -> Vec<Switch> {
        // the switches kept are the ones of the pedal they were set on
        let n = match self.lib.settings.pedal_switches.len() {
            0 => self.pedal_model().0.n,
            n => n,
        };
        switches(&self.lib.settings, n)
    }

    fn pedal_keep(&mut self, list: Vec<Switch>) {
        // the model stays with the switches, even with the pedal turned off
        self.lib.settings.pedal_model = self.pedal_model().0.id.to_string();
        self.lib.settings.pedal_switches = list;
        self.dirty = true;
    }

    fn pedal_shown(&self) -> bool {
        matches!(self.panel, Some(Panel::Pedals | Panel::Midi))
    }

    /// A MIDI pedal has been set up: listen from the start.
    pub(super) fn pedal_wants_midi(&self) -> bool {
        self.pedal_list().iter().any(|s| s.midi.is_some())
    }

    /// A note or controller came in.
    pub(super) fn pedal_midi(&mut self, t: u8, now: f64) {
        self.conn.midi_last = trigger_name(t);
        let mut list = self.pedal_list();
        if let Some(at) = self.conn.pedal_learn.take().filter(|a| *a < list.len()) {
            learn(&mut list, at, None, Some(t));
            self.pedal_keep(list);
            self.conn.pedal_flash = Some((at, now));
            self.toast(crate::tf!("Gatilho aprendido: {}", trigger_name(t)), now);
        } else if let Some(at) = list.iter().position(|s| s.midi == Some(t)) {
            self.conn.pedal_flash = Some((at, now));
            // on its own page the pedal only lights up, so it can be tried
            if !self.pedal_shown() {
                self.pedal_do(list[at].act, now);
            }
        }
    }

    /// Keys while the pedal's page is open: learn one, or light its switch.
    pub(super) fn pedal_keys_on_page(&mut self, ctx: &egui::Context, now: f64) {
        if !self.pedal_shown() {
            return;
        }
        let learning = self.conn.pedal_learn.is_some();
        if !learning && ctx.wants_keyboard_input() {
            return;
        }
        for k in pressed(ctx) {
            if learning && k == Key::Escape {
                self.conn.pedal_learn = None;
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
                return;
            }
            let mut list = self.pedal_list();
            if let Some(at) = self.conn.pedal_learn.take().filter(|a| *a < list.len()) {
                learn(&mut list, at, Some(k.name()), None);
                self.pedal_keep(list);
                self.conn.pedal_flash = Some((at, now));
                self.toast(crate::tf!("Gatilho aprendido: {}", key_name(k.name())), now);
            } else if let Some(at) = list.iter().position(|s| s.key == k.name()) {
                self.conn.pedal_flash = Some((at, now));
            }
        }
    }

    /// The keys pressed now that belong to the pedal, and what they do.
    pub(super) fn pedal_keys(&mut self, ctx: &egui::Context, now: f64) -> Vec<(Key, Act)> {
        let keys = pressed(ctx);
        if keys.is_empty() {
            return Vec::new();
        }
        let list = self.pedal_list();
        let mut out = Vec::new();
        for k in keys {
            if let Some(at) = list.iter().position(|s| s.key == k.name()) {
                self.conn.pedal_flash = Some((at, now));
                out.push((k, list[at].act));
            }
        }
        out
    }

    pub(super) fn pedal_do(&mut self, act: Act, now: f64) {
        match act {
            Act::Nothing => {}
            Act::Next => self.page_forward(now),
            Act::Prev => self.page_back(now),
            Act::NextSong => self.step_song(1, now),
            Act::PrevSong => self.step_song(-1, now),
            Act::Start => {
                self.page = 0;
                self.glide_to(0.0);
            }
            Act::Metronome => self.toggle_metronome(now),
            Act::Autoscroll if self.auto.running => self.auto.running = false,
            Act::Autoscroll => self.start_autoscroll(now, 0.0),
            Act::FullScreen => self.full_screen = !self.full_screen,
        }
    }

    /// The drawing, and what the switch picked in it does.
    pub(super) fn pedal_section(&mut self, ui: &mut Ui, now: f64) {
        if !self.conn.pedal_looked && !self.shot_mode {
            self.conn.pedal_looked = true;
            self.conn.pedal_names = device_names();
        }
        let (m, connected) = self.pedal_model();
        let mut list = self.pedal_list();
        list.resize(m.n, Switch::default());
        let sel = self.conn.pedal_sel.min(m.n - 1);
        let flash = self.conn.pedal_flash.and_then(|(i, t)| (now - t < 0.4).then_some(i));
        if flash.is_some() || self.conn.pedal_learn.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(m.title()).size(18.0).strong());
            if let Some(name) = &connected {
                ui.label(RichText::new(crate::tf!("detetado: {name}")).size(13.0).color(APP_COLOR));
            }
        });
        if let Some(i) = draw(ui, m, &list, sel, flash, self.conn.pedal_learn, now) {
            self.conn.pedal_sel = i;
            self.conn.pedal_learn = None;
        }
        ui.label(RichText::new(tr("Aceso: configurado. Toque num gatilho do desenho para o mudar, ou carregue no pedal para experimentar.")).size(12.5).color(DARK_LABEL));
        ui.add_space(8.0);

        let sel = self.conn.pedal_sel.min(m.n - 1);
        let title = match (m.n, sel) {
            (1, _) => tr("Gatilho").to_string(),
            (2, 0) => tr("Gatilho esquerdo").to_string(),
            (2, _) => tr("Gatilho direito").to_string(),
            (_, i) => crate::tf!("Gatilho {}", i + 1),
        };
        ui.label(RichText::new(title).size(16.0).strong());
        ui.add_space(2.0);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            for a in Act::ALL {
                if chip(ui, a.name(), list[sel].act == a).clicked() {
                    list[sel].act = a;
                    changed = true;
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(crate::tf!("Sinal: {}", list[sel].signal())).size(15.0));
            let learning = self.conn.pedal_learn == Some(sel);
            if ui.button(if learning { tr("Carregue agora no pedal…") } else { tr("Aprender") }).clicked() {
                self.conn.pedal_learn = if learning { None } else { Some(sel) };
                self.midi_start();
            }
            if (list[sel].midi.is_some() || !list[sel].key.is_empty()) && ui.button(tr("Limpar")).clicked() {
                list[sel] = Switch::default();
                changed = true;
            }
        });
        if changed {
            self.pedal_keep(list.clone());
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(tr("Modelo"));
            let auto = tr("Detetar sozinho").to_string();
            let cur = by_id(&self.lib.settings.pedal_model).map_or(auto.clone(), |m| m.title());
            let mut pick: Option<&str> = None;
            egui::ComboBox::from_id_salt("pedal_model").width(230.0).selected_text(cur).show_ui(ui, |ui| {
                if ui.selectable_label(self.lib.settings.pedal_model.is_empty(), auto).clicked() {
                    pick = Some("");
                }
                for m in &MODELS {
                    if ui.selectable_label(self.lib.settings.pedal_model == m.id, m.title()).clicked() {
                        pick = Some(m.id);
                    }
                }
            });
            if let Some(id) = pick {
                self.lib.settings.pedal_model = id.to_string();
                let n = self.pedal_model().0.n;
                if !self.lib.settings.pedal_switches.is_empty() {
                    list.resize(n, Switch::default());
                    self.lib.settings.pedal_switches = list.clone();
                }
                self.conn.pedal_sel = 0;
                self.conn.pedal_learn = None;
                self.dirty = true;
            }
        });
        if connected.is_none() {
            ui.label(RichText::new(tr("Nenhum pedal conhecido foi detetado: escolha o seu aqui, ou um com o mesmo número de gatilhos.")).size(12.5).color(DARK_LABEL));
        }
    }
}

/// The keys pressed just now; one that stays down counts only once.
pub(super) fn pressed(ctx: &egui::Context) -> Vec<Key> {
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(*key),
                _ => None,
            })
            .collect()
    })
}

/// Rows the switches stand in, from the back to the front.
fn rows(n: usize, width: f32) -> Vec<usize> {
    match n {
        5 => vec![2, 3],
        6 => vec![3, 3],
        4 if width < 380.0 => vec![2, 2],
        n => vec![n],
    }
}

/// The pedal seen from above. Gives back the switch that was tapped.
fn draw(ui: &mut Ui, m: &Model, list: &[Switch], sel: usize, flash: Option<usize>, learning: Option<usize>, now: f64) -> Option<usize> {
    let width = ui.available_width().min(150.0 + 130.0 * m.n.min(4) as f32);
    let rows = rows(m.n, width);
    let tall = 118.0;
    let (r, _) = ui.allocate_exact_size(vec2(width, rows.len() as f32 * (tall + 10.0) + 34.0), Sense::hover());
    let r = r.shrink2(vec2(1.0, 4.0));
    let p = ui.painter().clone();
    let body = Color32::from_rgb(0x14, 0x17, 0x2A);
    p.rect_filled(r.translate(vec2(0.0, 3.0)), 14, Color32::from_black_alpha(110));
    p.rect(r, 14, body, Stroke::new(1.5_f32, Color32::from_rgb(0x3B, 0x42, 0x68)), egui::StrokeKind::Inside);
    let mut hit = None;
    let mut i = 0;
    for (row, count) in rows.iter().enumerate() {
        let cell = (r.width() - 20.0) / *count as f32;
        for c in 0..*count {
            let at = Rect::from_min_size(pos2(r.left() + 10.0 + c as f32 * cell, r.top() + 13.0 + row as f32 * (tall + 10.0)), vec2(cell, tall)).shrink2(vec2(6.0, 0.0));
            let s = &list[i];
            let on = s.is_set();
            let now_on = flash == Some(i);
            let waiting = learning == Some(i) && (now * 3.0).fract() < 0.5;
            let resp = ui.interact(at, ui.id().with(("pedal", i)), Sense::click());
            let fill = if now_on || waiting {
                Color32::from_rgb(0xFF, 0xDD, 0x9A)
            } else if on {
                APP_COLOR
            } else {
                Color32::from_rgb(0x2A, 0x2F, 0x4C)
            };
            let ink = if on || now_on || waiting { Color32::from_rgb(0x1A, 0x1D, 0x33) } else { DARK_LABEL };
            let edge = if i == sel { Stroke::new(2.5_f32, MENUBAR_FG) } else { Stroke::new(1.0_f32, Color32::from_rgb(0x47, 0x4E, 0x78)) };
            let face = Rect::from_min_max(at.min, pos2(at.right(), at.bottom() - 42.0));
            let mid = match m.shape {
                Shape::Pads => {
                    p.rect(face, 8, fill, edge, egui::StrokeKind::Inside);
                    // the grip at the front of the plate
                    for k in 0..3 {
                        let y = face.bottom() - 9.0 - k as f32 * 6.0;
                        p.line_segment([pos2(face.left() + 12.0, y), pos2(face.right() - 12.0, y)], Stroke::new(1.5_f32, ink.gamma_multiply(0.35)));
                    }
                    pos2(face.center().x, face.top() + 28.0)
                }
                Shape::Plates => {
                    let inset = (face.width() * 0.09).min(12.0);
                    let pts = vec![pos2(face.left() + inset, face.top()), pos2(face.right() - inset, face.top()), face.right_bottom(), face.left_bottom()];
                    p.add(egui::Shape::convex_polygon(pts, fill, edge));
                    p.line_segment([pos2(face.left() + 5.0, face.bottom() - 12.0), pos2(face.right() - 5.0, face.bottom() - 12.0)], Stroke::new(1.5_f32, ink.gamma_multiply(0.4)));
                    pos2(face.center().x, face.top() + 31.0)
                }
                Shape::Buttons => {
                    let c = face.center();
                    let rad = (face.height() / 2.0).min(face.width() / 2.0);
                    p.circle(c, rad, Color32::from_rgb(0x0C, 0x0E, 0x1C), edge);
                    p.circle_filled(c, rad - 6.0, fill);
                    p.circle_stroke(c, rad - 12.0, Stroke::new(1.0_f32, ink.gamma_multiply(0.35)));
                    c
                }
            };
            glyph(&p, mid, s.act, ink);
            // what it does, and what it sends
            let write = |text: &str, size: f32, col: Color32, y: f32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), col);
                job.wrap = egui::text::TextWrapping::truncate_at_width(at.width() + 8.0);
                let g = p.layout_job(job);
                p.galley(pos2(at.center().x - g.size().x / 2.0, y), g, col);
            };
            let does = if s.act == Act::Nothing { tr("Por configurar") } else { s.act.name() };
            write(does, 13.5, if on { MENUBAR_FG } else { DARK_LABEL }, at.bottom() - 37.0);
            let sends = if learning == Some(i) { tr("à espera…").to_string() } else { s.signal() };
            write(&sends, 11.5, BAND_SUB.gamma_multiply(if on { 1.0 } else { 0.6 }), at.bottom() - 19.0);
            if resp.clicked() {
                hit = Some(i);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            i += 1;
        }
    }
    hit
}

/// A small mark of what the switch does.
fn glyph(p: &egui::Painter, c: egui::Pos2, act: Act, ink: Color32) {
    let arrow = |x: f32, dir: f32| {
        p.add(egui::Shape::convex_polygon(vec![pos2(x - 7.0 * dir, c.y - 10.0), pos2(x + 9.0 * dir, c.y), pos2(x - 7.0 * dir, c.y + 10.0)], ink, Stroke::NONE));
    };
    let bar = |x: f32| {
        p.rect_filled(Rect::from_center_size(pos2(x, c.y), vec2(3.0, 20.0)), 0, ink);
    };
    let thick = Stroke::new(2.5_f32, ink);
    match act {
        Act::Next => arrow(c.x, 1.0),
        Act::Prev => arrow(c.x, -1.0),
        Act::NextSong => {
            arrow(c.x - 2.0, 1.0);
            bar(c.x + 10.0);
        }
        Act::PrevSong => {
            arrow(c.x + 2.0, -1.0);
            bar(c.x - 10.0);
        }
        Act::Start => {
            p.line_segment([pos2(c.x - 9.0, c.y - 9.0), pos2(c.x + 9.0, c.y - 9.0)], thick);
            p.line_segment([pos2(c.x, c.y + 10.0), pos2(c.x, c.y - 4.0)], thick);
            p.add(egui::Shape::line(vec![pos2(c.x - 6.0, c.y + 1.0), pos2(c.x, c.y - 5.0), pos2(c.x + 6.0, c.y + 1.0)], thick));
        }
        Act::Metronome => {
            p.add(egui::Shape::closed_line(vec![pos2(c.x - 4.0, c.y - 10.0), pos2(c.x + 4.0, c.y - 10.0), pos2(c.x + 9.0, c.y + 10.0), pos2(c.x - 9.0, c.y + 10.0)], thick));
            p.line_segment([pos2(c.x, c.y + 5.0), pos2(c.x + 8.0, c.y - 8.0)], thick);
        }
        Act::Autoscroll => {
            for k in [-7.0, 1.0] {
                p.add(egui::Shape::line(vec![pos2(c.x - 7.0, c.y + k), pos2(c.x, c.y + k + 7.0), pos2(c.x + 7.0, c.y + k)], thick));
            }
        }
        Act::FullScreen => {
            p.rect_stroke(Rect::from_center_size(c, vec2(24.0, 18.0)), 2, thick, egui::StrokeKind::Middle);
        }
        Act::Nothing => {
            p.line_segment([pos2(c.x - 6.0, c.y), pos2(c.x + 6.0, c.y)], thick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pedals_are_known_by_their_names() {
        let get = |n: &str| detect(&[n.to_string()]).map(|(m, name)| (m.id, m.n, name));
        assert_eq!(get("Entrada: AirTurn DUO 500"), Some(("airturn", 2, "AirTurn DUO 500".into())));
        assert_eq!(get("AirTurn QUAD 500").unwrap().1, 4);
        assert_eq!(get("AIRTURN BT500S-6 v1").unwrap().1, 6);
        assert_eq!(get("PageFlip Dragonfly").unwrap().1, 4);
        assert_eq!(get("Bluetooth Page Turner").unwrap().0, "g2");
        assert_eq!(get("CubeTurner Keyboard"), Some(("mvave", 2, "CubeTurner".into())));
        assert_eq!(get("Logitech K380"), None);
        // every model can be drawn: its rows hold all its switches
        for m in &MODELS {
            for w in [300.0, 500.0] {
                assert_eq!(rows(m.n, w).iter().sum::<usize>(), m.n);
            }
        }
    }

    #[test]
    fn a_foot_left_on_the_pedal_counts_once() {
        let ctx = egui::Context::default();
        let mut frame = |downs: &[bool]| {
            let key = |&d: &bool| egui::Event::Key { key: Key::PageDown, physical_key: None, pressed: d, repeat: false, modifiers: Default::default() };
            let input = egui::RawInput { events: downs.iter().map(key).collect(), ..Default::default() };
            let mut got = 0;
            let _ = ctx.run(input, |ctx| got = pressed(ctx).len());
            got
        };
        // Android says "down" again and again while the switch is held
        assert_eq!([frame(&[true]), frame(&[true, true]), frame(&[true]), frame(&[false])], [1, 0, 0, 0]);
        // two quick taps are two pages, even in the same frame
        assert_eq!(frame(&[true, false, true, false]), 2);
    }

    #[test]
    fn switches_start_lit_and_learn() {
        let mut s = crate::library::Settings::default();
        s.midi_next = Some(64);
        let mut l = switches(&s, 4);
        // what was learned before this page existed still counts
        assert_eq!((l[0].act, l[1].act, l[1].midi), (Act::Prev, Act::Next, Some(64)));
        assert_eq!(l.iter().map(Switch::is_set).collect::<Vec<_>>(), [true, true, false, false]);
        l[2].act = Act::NextSong;
        assert!(!l[2].is_set());
        learn(&mut l, 2, None, Some(64));
        assert!(l[2].is_set() && l[1].midi.is_none());
        learn(&mut l, 2, Some("PageDown"), None);
        assert!(l[1].key.is_empty() && !l[1].is_set());
        s.pedal_switches = l.clone();
        let back: crate::library::Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.pedal_switches, l);
    }

    #[test]
    fn reads_the_names_windows_keeps() {
        let t = "\r\nHKEY_LOCAL_MACHINE\\X\\aa\r\n    Name    REG_BINARY    4475657420506564616C00\r\n";
        assert_eq!(registry_names(t), ["Duet Pedal"]);
    }
}
