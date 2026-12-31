//! The page of the page-turn pedal: a plain drawing of the one in use, with the switches
//! that do something lit, and what each of them does. (What they are: `crate::pedal`.)

use super::*;
use crate::motion;
use crate::pedal::{self, Action, Look, Model, Switch};

/// What the page remembers while it is open.
#[derive(Default)]
pub(crate) struct PedalPage {
    /// keyboards and pedals this device knows, once looked for
    names: Option<Vec<String>>,
    selected: usize,
    /// the switch waiting for its signal
    learn: Option<usize>,
    /// the last one pressed, and when
    flash: Option<(usize, f64)>,
}

/// How long (s) a pressed switch stays lit.
const FLASH: f64 = 0.4;

/// The keys pressed just now. One that stays down counts once: a foot left on the pedal
/// must not run past songs.
pub(super) fn pressed(ctx: &egui::Context) -> Vec<Key> {
    let fresh = |e: &Event| match e {
        Event::Key { key, pressed: true, repeat: false, .. } => Some(*key),
        _ => None,
    };
    ctx.input(|i| i.events.iter().filter_map(fresh).collect())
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

fn model_title(m: &Model) -> String {
    match (m.name, m.n) {
        ("", 1) => tr("Outro, com 1 botão").to_string(),
        ("", n) => crate::tf!("Outro, com {n} botões"),
        (name, _) => name.to_string(),
    }
}

/// Names of the keyboards and pedals this device knows, to tell the model.
fn device_names() -> Vec<String> {
    #[cfg(target_os = "android")]
    return crate::ime::midi::keyboards();
    #[cfg(windows)]
    {
        // the Bluetooth things paired with this computer
        let out = crate::webimport::quiet_command("reg").args(["query", r"HKLM\SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices", "/s", "/v", "Name"]).output();
        return out.map(|o| pedal::registry_names(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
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

impl PalcoApp {
    /// The pedal in use, and its own name when it is connected.
    fn pedal_model(&self) -> (&'static Model, Option<String>) {
        let found = pedal::detect(&self.conn.midi_devices).or_else(|| pedal::detect(self.pedal.names.as_deref().unwrap_or_default()));
        match pedal::by_id(&self.s().pedal.model) {
            Some(m) => (m, found.filter(|f| f.0.id == m.id).map(|f| f.1)),
            None => match found {
                Some((m, name)) => (m, Some(name)),
                None => (pedal::by_id("g2").unwrap_or(&pedal::MODELS[0]), None),
            },
        }
    }

    fn pedal_keep(&mut self, list: Vec<Switch>) {
        // the model stays with its switches, even with the pedal turned off
        self.lib.settings.pedal.model = self.pedal_model().0.id.to_string();
        self.lib.settings.pedal.switches = list;
        self.dirty = true;
    }

    /// The keys pressed now that the person gave to the pedal, and what they do.
    pub(super) fn pedal_keys(&self, keys: &[Key]) -> Vec<(Key, Action)> {
        keys.iter().filter_map(|k| Some((*k, self.s().pedal.action_of(k.name())?))).collect()
    }

    /// Keys while the pedal's page is open: learn one, or light its switch. True when the
    /// key was for the page.
    pub(super) fn pedal_page_keys(&mut self, ctx: &egui::Context, now: f64) -> bool {
        if self.panel != Some(Panel::Pedals) {
            self.pedal.learn = None;
            return false;
        }
        let mut list = self.s().pedal.list(self.pedal_model().0.n);
        let mut used = false;
        for k in pressed(ctx) {
            if let Some(at) = self.pedal.learn.take() {
                self.conn.midi_learn = Action::Nothing;
                used = true;
                if k == Key::Escape || at >= list.len() {
                    continue;
                }
                pedal::learn_key(&mut list, at, k.name());
                self.pedal_keep(list.clone());
                self.pedal.flash = Some((at, now));
                self.toast(format!("{}: {}", tr(list[at].act.label()), key_name(k.name())), now);
            } else if let Some(at) = list.iter().position(|s| s.key == k.name()) {
                self.pedal.flash = Some((at, now));
            }
        }
        used
    }

    /// A MIDI pedal pressed on its own page only lights up, so it can be tried.
    pub(super) fn pedal_page_midi(&mut self, action: Action, now: f64) -> bool {
        if self.panel != Some(Panel::Pedals) {
            return false;
        }
        self.pedal.learn = None;
        let list = self.s().pedal.list(self.pedal_model().0.n);
        self.pedal.flash = list.iter().position(|s| s.act == action).map(|at| (at, now));
        true
    }

    /// The drawing, and what the switch picked in it does.
    pub(super) fn pedal_drawing(&mut self, ui: &mut Ui, now: f64) {
        if self.pedal.names.is_none() && !self.shot_mode {
            self.pedal.names = Some(if cfg!(test) { Vec::new() } else { device_names() });
        }
        let (m, connected) = self.pedal_model();
        let mut list = self.s().pedal.list(m.n);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(model_title(m)).font(bold(18.0)).color(MENUBAR_FG));
            if let Some(name) = &connected {
                ui.label(RichText::new(crate::tf!("ligado: {name}")).size(13.0).color(APP_COLOR));
            }
        });
        let sel = self.pedal.selected.min(m.n - 1);
        if let Some(i) = self.draw_pedal(ui, m, &list, sel, now) {
            self.pedal.selected = i;
            self.pedal.learn = None;
            self.conn.midi_learn = Action::Nothing;
        }
        ui.label(RichText::new(tr("Toque num botão do desenho para o mudar, ou carregue no pedal para o experimentar.")).size(12.0).color(DARK_LABEL));
        self.pedal_switch(ui, m, &mut list, now);
        self.pedal_model_choice(ui, list, connected.is_none());
    }

    /// What the switch picked does, and what it sends.
    fn pedal_switch(&mut self, ui: &mut Ui, m: &Model, list: &mut [Switch], now: f64) {
        let sel = self.pedal.selected.min(m.n - 1);
        group_label(ui, &match (m.n, sel) {
            (1, _) => tr("Botão").to_string(),
            (2, 0) => tr("Botão esquerdo").to_string(),
            (2, _) => tr("Botão direito").to_string(),
            (_, i) => crate::tf!("Botão {}", i + 1),
        });
        let mut changed = false;
        card(ui, |ui| {
            let mut act = list[sel].act;
            egui::ComboBox::from_id_salt("pedal_act").width(ui.available_width().min(300.0)).selected_text(tr(act.label())).show_ui(ui, |ui| {
                for a in Action::ALL.into_iter().chain([Action::Nothing]) {
                    ui.selectable_value(&mut act, a, tr(a.label()));
                }
            });
            if act != list[sel].act {
                list[sel].act = act;
                self.pedal.learn = None;
                self.conn.midi_learn = Action::Nothing;
                changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(crate::tf!("Sinal: {}", self.pedal_signal(&list[sel])));
                let learning = self.pedal.learn == Some(sel);
                let ready = act != Action::Nothing;
                if ui.add_enabled(ready, egui::Button::new(if learning { tr("Carregue no pedal ou tecla…") } else { tr("Aprender") })).clicked() {
                    self.pedal.learn = (!learning).then_some(sel);
                    self.conn.midi_learn = if learning { Action::Nothing } else { act };
                    // a key that is learned must not also press what has the focus
                    ui.ctx().memory_mut(|m| m.stop_text_input());
                    self.midi_start(now);
                }
                if list[sel].is_set(self.s()) && ui.button(tr("Limpar")).clicked() {
                    act.set_trigger(&mut self.lib.settings, None);
                    list[sel] = Switch::default();
                    changed = true;
                }
            });
        });
        if changed {
            self.pedal_keep(list.to_vec());
        }
    }

    fn pedal_signal(&self, s: &Switch) -> String {
        let key = (!s.key.is_empty()).then(|| key_name(&s.key));
        let all: Vec<String> = key.into_iter().chain(s.act.trigger(self.s()).map(midi::trigger_name)).collect();
        if all.is_empty() { "—".into() } else { all.join(" · ") }
    }

    fn pedal_model_choice(&mut self, ui: &mut Ui, mut list: Vec<Switch>, unknown: bool) {
        group_label(ui, tr("Modelo"));
        let auto = tr("Descobrir pelo nome");
        let current = pedal::by_id(&self.s().pedal.model).map_or(auto.to_string(), model_title);
        let mut pick = None;
        egui::ComboBox::from_id_salt("pedal_model").width(ui.available_width().min(300.0)).selected_text(current).show_ui(ui, |ui| {
            if ui.selectable_label(self.s().pedal.model.is_empty(), auto).clicked() {
                pick = Some("");
            }
            for m in &pedal::MODELS {
                if ui.selectable_label(self.s().pedal.model == m.id, model_title(m)).clicked() {
                    pick = Some(m.id);
                }
            }
        });
        if unknown {
            ui.label(RichText::new(tr("Se o seu não está na lista, escolha um com o mesmo número de botões.")).size(12.0).color(DARK_LABEL));
        }
        let Some(id) = pick else { return };
        self.lib.settings.pedal.model = id.to_string();
        if !self.s().pedal.switches.is_empty() {
            list.resize(self.pedal_model().0.n, Switch::default());
            self.lib.settings.pedal.switches = list;
        }
        self.pedal.selected = 0;
        self.pedal.learn = None;
        self.conn.midi_learn = Action::Nothing;
        self.dirty = true;
    }

    /// The pedal seen from above. Gives back the switch that was tapped.
    fn draw_pedal(&self, ui: &mut Ui, m: &Model, list: &[Switch], sel: usize, now: f64) -> Option<usize> {
        const TALL: f32 = 76.0;
        const WORDS: f32 = 42.0;
        let width = ui.available_width().min(150.0 + 130.0 * m.n.min(4) as f32);
        let rows = rows(m.n, width);
        let (r, _) = ui.allocate_exact_size(vec2(width, rows.len() as f32 * (TALL + WORDS + 10.0) + 14.0), Sense::hover());
        let p = ui.painter().clone();
        p.rect(r, CornerRadius::same(16), RAISED_BG, Stroke::new(1.0_f32, MENU_DARK_STROKE), egui::StrokeKind::Inside);
        let flash = self.pedal.flash.filter(|f| now - f.1 < FLASH);
        if let Some((_, at)) = flash {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((at + FLASH - now).max(0.0)));
        }
        let (mut hit, mut i) = (None, 0);
        for (row, count) in rows.iter().enumerate() {
            let cell = (r.width() - 20.0) / *count as f32;
            for c in 0..*count {
                let corner = pos2(r.left() + 10.0 + c as f32 * cell, r.top() + 12.0 + row as f32 * (TALL + WORDS + 10.0));
                let at = Rect::from_min_size(corner, vec2(cell, TALL + WORDS)).shrink2(vec2(6.0, 0.0));
                let id = ui.id().with(("pedal", i));
                let resp = ui.interact(at, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let s = &list[i];
                let on = s.is_set(self.s());
                // under the foot it lights up and sinks a little
                let down = motion::follow(ui.ctx(), id.with("down"), if flash.is_some_and(|f| f.0 == i) || self.pedal.learn == Some(i) { 1.0 } else { 0.0 });
                let fill = lerp_color(if on { APP_COLOR } else { SEGMENTED_TRACK }, Color32::from_rgb(0xFF, 0xE2, 0xAE), down);
                let ink = if on || down > 0.5 { Color32::BLACK } else { DARK_LABEL };
                let edge = if i == sel { Stroke::new(2.5_f32, MENUBAR_FG) } else { Stroke::new(1.0_f32, PRESSED) };
                let face = Rect::from_min_size(at.min, vec2(at.width(), TALL)).shrink(3.0 * down);
                let mid = plate(&p, face, m.look, fill, ink, edge);
                glyph(&p, mid, s.act, ink);
                let write = |text: &str, size: f32, col: Color32, y: f32| {
                    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), col);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(at.width() + 8.0);
                    let g = p.layout_job(job);
                    p.galley(pos2(at.center().x - g.size().x / 2.0, y), g, col);
                };
                write(tr(s.act.label()), 13.0, if on { MENUBAR_FG } else { DARK_LABEL }, at.top() + TALL + 5.0);
                write(&self.pedal_signal(s), 11.5, DARK_LABEL, at.top() + TALL + 22.0);
                if resp.clicked() {
                    hit = Some(i);
                }
                i += 1;
            }
        }
        hit
    }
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

/// One switch, and where its mark goes.
fn plate(p: &egui::Painter, face: Rect, look: Look, fill: Color32, ink: Color32, edge: Stroke) -> egui::Pos2 {
    let soft = Stroke::new(1.5_f32, lerp_color(fill, ink, 0.35));
    match look {
        Look::Pads => {
            p.rect(face, CornerRadius::same(10), fill, edge, egui::StrokeKind::Inside);
            // the grip at the front of the plate
            for k in 0..3 {
                let y = face.bottom() - 9.0 - k as f32 * 6.0;
                p.line_segment([pos2(face.left() + 12.0, y), pos2(face.right() - 12.0, y)], soft);
            }
            pos2(face.center().x, face.top() + 28.0)
        }
        Look::Plates => {
            let inset = (face.width() * 0.09).min(12.0);
            let corners = vec![pos2(face.left() + inset, face.top()), pos2(face.right() - inset, face.top()), face.right_bottom(), face.left_bottom()];
            p.add(Shape::convex_polygon(corners, fill, edge));
            p.line_segment([pos2(face.left() + 5.0, face.bottom() - 12.0), pos2(face.right() - 5.0, face.bottom() - 12.0)], soft);
            pos2(face.center().x, face.top() + 31.0)
        }
        Look::Buttons => {
            let (c, radius) = (face.center(), face.height().min(face.width()) / 2.0);
            p.circle(c, radius, WINDOW_BG, edge);
            p.circle_filled(c, radius - 6.0, fill);
            p.circle_stroke(c, radius - 11.0, soft);
            c
        }
    }
}

/// A small mark of what the switch does.
fn glyph(p: &egui::Painter, c: egui::Pos2, act: Action, ink: Color32) {
    let thick = Stroke::new(2.5_f32, ink);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(points.iter().map(|(x, y)| c + vec2(*x, *y)).collect(), thick));
    };
    let arrow = |x: f32, dir: f32| {
        let tip = [(-7.0, -10.0), (9.0, 0.0), (-7.0, 10.0)].map(|(dx, dy)| pos2(c.x + x + dx * dir, c.y + dy));
        p.add(Shape::convex_polygon(tip.to_vec(), ink, Stroke::NONE));
    };
    let bar = |x: f32| {
        p.rect_filled(Rect::from_center_size(c + vec2(x, 0.0), vec2(3.0, 20.0)), CornerRadius::ZERO, ink);
    };
    match act {
        Action::Next => arrow(0.0, 1.0),
        Action::Prev => arrow(0.0, -1.0),
        Action::NextSong => {
            arrow(-2.0, 1.0);
            bar(10.0);
        }
        Action::PrevSong => {
            arrow(2.0, -1.0);
            bar(-10.0);
        }
        Action::Play => {
            arrow(-6.0, 1.0);
            bar(7.0);
            bar(12.0);
        }
        Action::Start => {
            line(&[(-9.0, -9.0), (9.0, -9.0)]);
            line(&[(0.0, 10.0), (0.0, -4.0)]);
            line(&[(-6.0, 1.0), (0.0, -5.0), (6.0, 1.0)]);
        }
        Action::Metro => {
            line(&[(-9.0, 10.0), (-4.0, -10.0), (4.0, -10.0), (9.0, 10.0), (-9.0, 10.0)]);
            line(&[(0.0, 5.0), (8.0, -8.0)]);
        }
        Action::Loop => {
            p.text(c, Align2::CENTER_CENTER, "A–B", bold(15.0), ink);
        }
        Action::Scroll => {
            line(&[(-7.0, -7.0), (0.0, 0.0), (7.0, -7.0)]);
            line(&[(-7.0, 1.0), (0.0, 8.0), (7.0, 1.0)]);
        }
        Action::FullScreen => {
            p.rect_stroke(Rect::from_center_size(c, vec2(24.0, 18.0)), CornerRadius::same(2), thick, egui::StrokeKind::Middle);
        }
        Action::Nothing => line(&[(-6.0, 0.0), (6.0, 0.0)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, down: bool) -> Event {
        Event::Key { key, physical_key: None, pressed: down, repeat: false, modifiers: Default::default() }
    }

    /// The app reading its first song, in pages.
    fn reading() -> egui_kittest::Harness<'static, PalcoApp> {
        let mut h = crate::app::tests::app();
        let a = h.state_mut();
        a.panel = None;
        a.desk.mode = desk::Mode::Read;
        a.active_set = None;
        a.lib.settings.page_mode = true;
        h.run_steps(3);
        h
    }

    #[test]
    fn a_foot_left_on_the_pedal_turns_one_page() {
        let mut h = reading();
        let songs: Vec<u64> = h.state().sorted_ids().into_iter().map(|s| s.0).collect();
        let a = h.state_mut();
        a.open_song(songs[0], 0.0);
        a.lib.settings.page_mode = false;
        h.run_steps(2);
        // Android says "down" again and again while the switch is held
        for _ in 0..4 {
            h.input_mut().events.push(press(Key::ArrowRight, true));
            h.run_steps(1);
        }
        assert_eq!(h.state().current, Some(songs[1]), "one press, one song");
        h.input_mut().events.push(press(Key::ArrowRight, false));
        h.run_steps(1);
        h.input_mut().events.push(press(Key::ArrowRight, true));
        h.run_steps(1);
        assert_eq!(h.state().current, Some(songs[2]), "and the next press counts");
    }

    #[test]
    fn a_switch_learns_a_key_and_then_does_what_it_says() {
        let mut h = reading();
        let a = h.state_mut();
        a.panel = Some(Panel::Pedals);
        a.lib.settings.pedal.model = "g4".into();
        let mut list = a.lib.settings.pedal.list(4);
        list[2].act = Action::Metro;
        a.pedal_keep(list);
        a.pedal.learn = Some(2);
        a.conn.midi_learn = Action::Metro;
        h.input_mut().events.push(press(Key::ArrowDown, true));
        h.run_steps(1);
        let a = h.state_mut();
        assert_eq!((a.lib.settings.pedal.switches[2].key.as_str(), a.conn.midi_learn), ("Down", Action::Nothing));
        assert!(!a.metro.running, "on its page it only lights up");
        a.panel = None;
        h.input_mut().events.push(press(Key::ArrowDown, false));
        h.run_steps(1);
        h.input_mut().events.push(press(Key::ArrowDown, true));
        h.run_steps(1);
        assert!(h.state().metro.running, "the key now does what the switch says, not what it did");
    }

    #[test]
    fn every_model_fits_its_drawing() {
        for m in &pedal::MODELS {
            for w in [300.0, 500.0] {
                assert_eq!(rows(m.n, w).iter().sum::<usize>(), m.n);
            }
        }
    }
}
