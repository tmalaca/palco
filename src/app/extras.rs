//! Extra tools: chord diagrams, tone generator, recycle bin, history, section order (Flow),
//! freehand drawing and backup restore / folder import.

use super::*;
use crate::chords::{self, ChordInfo};
use crate::library::{format_date, format_date_time, HistoryEntry};
use crate::song::PenStroke;
use super::panels::primary_button;
use eframe::egui::{Pos2, Vec2};

pub(crate) const PEN_COLORS: [(&str, [u8; 4]); 5] = [
    ("Preto", [0x10, 0x10, 0x10, 255]),
    ("Vermelho", [0xD0, 0x20, 0x20, 255]),
    ("Azul", [0x10, 0x50, 0xD0, 255]),
    ("Verde", [0x10, 0x90, 0x40, 255]),
    ("Marcador", [0xFF, 0xD6, 0x00, 110]),
];
pub(crate) const PEN_WIDTHS: [f32; 3] = [2.0, 4.0, 9.0];
const INSTRUMENTS: [&str; 5] = ["Guitarra", "Ukulele", "Piano", "Cavaquinho", "Bandolim"];
// "" and "xml": OpenSong songs (no extension); "palco": set packages
pub(super) const IMPORT_EXT: [&str; 17] = ["onsong", "chordpro", "cho", "chopro", "pro", "crd", "txt", "xml", "palco", "sbp", "sbpbackup", "zip", "osb", "backup", "pdf", "palcobackup", ""];

pub(crate) fn pen_color(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// Size of one chord diagram for the chosen instrument.
pub(crate) fn diagram_size(instrument: usize) -> Vec2 {
    match instrument {
        2 => vec2(150.0, 92.0),
        1 | 3 | 4 => vec2(72.0, 104.0),
        _ => vec2(84.0, 104.0),
    }
}

thread_local! {
    /// Mirror string diagrams for left-handed players (SongbookPro "Left handed
    /// chord charts"); set from the settings every frame. (All the drawing is done in one thread.)
    pub(crate) static LEFT_HANDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn hand(mut f: chords::Fingering) -> chords::Fingering {
    if LEFT_HANDED.get() {
        f.frets.reverse();
    }
    f
}

/// Draw one chord diagram (name on top) inside `rect`.
pub(crate) fn draw_diagram(p: &egui::Painter, rect: Rect, name: &str, instrument: usize, fg: Color32, accent: Color32) {
    p.text(pos2(rect.center().x, rect.top()), Align2::CENTER_TOP, name, FontId::proportional(15.0), fg);
    let body = Rect::from_min_max(pos2(rect.left(), rect.top() + 20.0), rect.max);
    let Some(c) = ChordInfo::from_name(name) else {
        p.text(body.center(), Align2::CENTER_CENTER, "?", FontId::proportional(20.0), fg);
        return;
    };
    match instrument {
        2 => chords::draw_piano(p, body.shrink2(vec2(2.0, 4.0)), &c, fg, accent),
        1 => chords::draw_fretboard(p, body, &hand(chords::ukulele(&c)), fg, accent),
        3 => chords::draw_fretboard(p, body, &hand(chords::cavaquinho(&c)), fg, accent),
        4 => chords::draw_fretboard(p, body, &hand(chords::mandolin(&c)), fg, accent),
        _ => chords::draw_fretboard(p, body, &hand(chords::guitar(&c)), fg, accent),
    }
    // the guitar's lowest string plays the root, whatever bass the chord asks for
    let bass = instrument == 0 && c.bass.is_some_and(|b| {
        let low = chords::guitar(&c).frets.iter().zip(chords::GUITAR_TUNING).find(|(f, _)| **f >= 0).map(|(f, t)| (f + t).rem_euclid(12));
        low != Some(b)
    });
    if !c.exact || bass {
        p.text(rect.right_top(), Align2::RIGHT_TOP, "~", FontId::proportional(13.0), fg);
    }
}

impl PalcoApp {
    /// Chord names as shown on the page, in letter style (for diagrams).
    pub(super) fn display_chords(&self, song: &Song, parsed: &Parsed) -> Vec<String> {
        let mut o = self.chord_opts(song, &parsed.meta);
        o.style = song::ChordStyle::Alpha;
        o.lowercase_minor = 0;
        o.decoration = 0;
        let mut out: Vec<String> = Vec::new();
        for c in song::chords_in(parsed) {
            let r = song::render_chord(&c, &o);
            if !out.contains(&r) {
                out.push(r);
            }
        }
        out
    }

    // ------------------------------------------------------------ chord diagrams

    pub(super) fn diagrams_panel(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let mut inst = self.lib.settings.diagram_instrument.min(INSTRUMENTS.len() - 1);
        segmented(ui, &INSTRUMENTS.map(tr), &mut inst, w);
        if inst != self.lib.settings.diagram_instrument {
            self.lib.settings.diagram_instrument = inst;
            self.dirty = true;
        }
        if toggle_row(ui, tr("Mostrar diagramas no topo da música"), &mut self.lib.settings.show_diagrams_bar) {
            self.dirty = true;
        }
        group_label(ui, tr("Procurar um acorde"));
        ui.add(egui::TextEdit::singleline(&mut self.chord_lookup).margin(FIELD_MARGIN).hint_text(tr("Ex.: F#m7, Bb, Dsus4")).desired_width(f32::INFINITY));
        let mut names: Vec<String> = Vec::new();
        let look = self.chord_lookup.trim().to_string();
        if !look.is_empty() {
            names.push(look);
        }
        if let Some(song) = self.current_song() {
            let parsed = song::parse(&song.text);
            group_label(ui, &crate::tf!("Acordes de \"{}\"", parsed.meta.title));
            names.extend(self.display_chords(&song, &parsed));
        }
        if names.is_empty() {
            ui.label(RichText::new(tr("Esta música não tem acordes.")).color(EMPTY_TEXT));
            return;
        }
        let size = diagram_size(inst) + vec2(0.0, 22.0);
        let cols = ((w + 10.0) / (size.x + 14.0)).floor().max(1.0) as usize;
        let flats = self.lib.settings.enharmonic == Enharmonic::Flat;
        for row in names.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for n in row {
                    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                    let d = Rect::from_min_size(r.min, diagram_size(inst));
                    draw_diagram(ui.painter(), d, n, inst, Color32::from_gray(225), APP_COLOR);
                    let tones = ChordInfo::from_name(n).map(|c| chords::tone_names(&c, flats)).unwrap_or_default();
                    ui.painter().text(pos2(r.center().x, r.bottom() - 2.0), Align2::CENTER_BOTTOM, tones, FontId::proportional(11.0), DARK_LABEL);
                }
            });
            ui.add_space(10.0);
        }
        ui.label(
            RichText::new(tr("~ = acorde pouco comum: mostra-se o mais próximo. A guitarra usa formas abertas ou com pestana; o ukulele usa a posição mais baixa."))
                .size(12.0)
                .color(DARK_LABEL),
        );
    }

    // ------------------------------------------------------------ tone generator

    pub(super) fn tones_panel(&mut self, ui: &mut Ui, now: f64) {
        use crate::audio::{note_hz, NOTE_FLATS, NOTE_NAMES};
        let flats = self.lib.settings.enharmonic == Enharmonic::Flat;
        let octave = self.tone_midi.div_euclid(12) - 1;
        let pc = self.tone_midi.rem_euclid(12);
        let reference = self.lib.settings.reference_hz;
        let hz = note_hz(self.tone_midi, reference);
        card(ui, |ui| {
            ui.vertical_centered(|ui| {
                let name = if flats { NOTE_FLATS[pc as usize] } else { NOTE_NAMES[pc as usize] };
                ui.label(RichText::new(format!("{name}{octave}")).size(54.0).strong());
                ui.label(RichText::new(format!("{hz:.1} Hz")).color(DARK_LABEL));
            });
        });
        ui.add_space(6.0);
        let w = ui.available_width();
        let bw = ((w - 5.0 * 6.0) / 6.0).max(40.0);
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for i in 0..6 {
                    let n = row * 6 + i;
                    let label = if flats { NOTE_FLATS[n] } else { NOTE_NAMES[n] };
                    let sel = pc == n as i32;
                    let b = egui::Button::new(RichText::new(label).size(18.0).color(if sel { Color32::BLACK } else { Color32::WHITE }))
                        .fill(if sel { APP_COLOR } else { SEGMENTED_TRACK })
                        .min_size(vec2(bw, 46.0));
                    if ui.add(b).clicked() {
                        self.tone_midi = (octave + 1) * 12 + n as i32;
                        self.tone_on = true;
                        self.tone_error = None;
                    }
                }
            });
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Oitava"));
            if ui.button("−").clicked() && octave > 1 {
                self.tone_midi -= 12;
            }
            ui.label(RichText::new(octave.to_string()).strong());
            if ui.button("+").clicked() && octave < 6 {
                self.tone_midi += 12;
            }
            ui.add_space(12.0);
            let on = self.tone_on;
            if primary_button(ui, if on { tr("■ Parar") } else { tr("▶ Tocar") }, if on { SECONDARY } else { APP_COLOR }) {
                self.tone_on = !on;
                self.tone_error = None;
            }
        });
        self.dirty |= ui.add(egui::Slider::new(&mut self.lib.settings.levels.tone, 0.0..=1.0).text(tr("Volume")).show_value(false)).changed();
        ui.horizontal(|ui| {
            ui.label(tr("Lá de referência"));
            let mut r = self.lib.settings.reference_hz;
            if ui.button("−").clicked() {
                r = (r - 1.0).max(415.0);
            }
            ui.label(RichText::new(format!("{r:.0} Hz")).strong());
            if ui.button("+").clicked() {
                r = (r + 1.0).min(466.0);
            }
            if r != self.lib.settings.reference_hz {
                self.lib.settings.reference_hz = r;
                self.dirty = true;
            }
        });
        if let Some(e) = &self.tone_error {
            ui.label(RichText::new(crate::tf!("Sem som: {e}")).color(SECONDARY));
        }
        ui.label(RichText::new(tr("Toque numa nota para a ouvir; a nota continua até carregar em Parar ou fechar este painel.")).size(12.0).color(DARK_LABEL));
        let _ = now;
    }

    /// Keep the tone generator in step with its panel.
    pub(super) fn tone_tick(&mut self, ctx: &egui::Context, now: f64) {
        let open = self.panel == Some(Panel::Tones);
        if !open {
            self.tone_on = false;
            self.tone_error = None;
        }
        if self.tone.as_ref().is_some_and(|t| t.lost()) {
            self.tone = None;
            self.tone_on = false;
            self.tone_error = Some(tr("a saída de som desligou-se").into());
        }
        if self.tone_on && self.tone.is_none() && !self.shot_mode {
            match crate::audio::ToneOut::open() {
                Ok(t) => self.tone = Some(t),
                Err(e) => {
                    // (touching a note tries again)
                    self.tone_on = false;
                    self.tone_error = Some(e);
                }
            }
        }
        if let Some(t) = &self.tone {
            t.set(self.tone_on, crate::audio::note_hz(self.tone_midi, self.lib.settings.reference_hz), self.s().levels.tone);
        }
        // silent: give the audio device back once the note has faded
        if self.tone_on {
            self.tone_last = now;
        } else if self.tone.is_some() {
            if now - self.tone_last > super::SOUND_TAIL {
                self.tone = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(super::SOUND_TAIL));
            }
        }
    }

    // ------------------------------------------------------------ recycle bin

    pub(super) fn trash_panel(&mut self, ui: &mut Ui, now: f64) {
        if self.lib.trash.is_empty() {
            ui.label(RichText::new(tr("A reciclagem está vazia.")).color(EMPTY_TEXT));
            return;
        }
        ui.label(RichText::new(tr("As músicas apagadas ficam aqui até esvaziar a reciclagem.")).size(13.0).color(DARK_LABEL));
        let mut restore = None;
        let mut purge = None;
        for (i, item) in self.lib.trash.iter().enumerate() {
            let m = song::parse(&item.song.text).meta;
            card(ui, |ui| {
                ui.label(RichText::new(&m.title).size(16.0).strong());
                ui.label(RichText::new(crate::tf!("Apagada em {}", format_date_time(item.deleted))).size(12.0).color(DARK_LABEL));
                ui.horizontal_wrapped(|ui| {
                    if ui.add(egui::Button::new(RichText::new(tr("Restaurar")).color(Color32::BLACK)).fill(APP_COLOR)).clicked() {
                        restore = Some(i);
                    }
                    let id = Id::new(("purge", item.deleted, &item.song.uid));
                    if asks_first(ui, id, tr("Apagar de vez"), tr("Apagar?"), |ui, t| ui.button(t)) {
                        purge = Some(i);
                    }
                });
            });
        }
        if let Some(i) = restore {
            if let Some(id) = self.lib.restore_song(i) {
                self.dirty = true;
                self.toast(tr("Música restaurada"), now);
                self.pause_set();
                self.open_song(id, now);
            }
        }
        if let Some(i) = purge {
            self.lib.trash.remove(i);
            self.dirty = true;
        }
        ui.add_space(8.0);
        let red = |ui: &mut Ui, t: &str| ui.add(egui::Button::new(RichText::new(t).color(Color32::WHITE)).fill(Color32::from_rgb(0xD0, 0x30, 0x30)));
        if asks_first(ui, Id::new("empty-bin"), tr("Esvaziar reciclagem"), tr("Tem a certeza? Apagar"), red) {
            self.lib.trash.clear();
            self.dirty = true;
            self.toast(tr("Reciclagem vazia"), now);
        }
    }

    // ------------------------------------------------------------ history / report

    pub(super) fn history_panel(&mut self, ui: &mut Ui, now: f64) {
        let w = ui.available_width();
        segmented(ui, &[tr("Recentes"), tr("Mais tocadas")], &mut self.history_tab, w);
        ui.add_space(6.0);
        if self.lib.history.is_empty() {
            ui.label(RichText::new(tr("Ainda não há registos. Cada música aberta para tocar fica registada aqui com a data e a hora.")).color(EMPTY_TEXT));
            return;
        }
        let mut open = None;
        if self.history_tab == 0 {
            let mut day = String::new();
            for h in self.lib.history.iter().rev().take(300) {
                let d = format_date(h.at);
                if d != day {
                    group_label(ui, &d);
                    day = d;
                }
                let time = format_date_time(h.at)[11..].to_string();
                let what = h.set.as_deref().map_or(h.title.clone(), |s| format!("{}\n{s}", h.title));
                if menu_row(ui, &what, &time).clicked() {
                    open = Some(h.song);
                }
            }
        } else {
            let mut counts: Vec<(u64, String, usize, u64)> = Vec::new();
            for h in &self.lib.history {
                match counts.iter_mut().find(|c| c.0 == h.song) {
                    Some(c) => {
                        c.2 += 1;
                        c.3 = c.3.max(h.at);
                    }
                    None => counts.push((h.song, h.title.clone(), 1, h.at)),
                }
            }
            counts.sort_by(|a, b| b.2.cmp(&a.2).then(b.3.cmp(&a.3)));
            for (id, title, n, last) in counts {
                if menu_row(ui, &title, &crate::tf!("{n}× · última {}", format_date(last))).clicked() {
                    open = Some(id);
                }
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Copiar relatório")).clicked() {
                let t: String = self.lib.history.iter().map(|h: &HistoryEntry| format!("{}\t{}\t{}\n", format_date_time(h.at), h.title, h.set.clone().unwrap_or_default())).collect();
                ui.ctx().copy_text(t);
                self.toast(tr("Relatório copiado"), now);
            }
            if asks_first(ui, Id::new("clear-history"), tr("Limpar histórico"), tr("Tem a certeza? Apagar"), |ui, t| ui.button(t)) {
                self.lib.history.clear();
                self.dirty = true;
            }
        });
        if let Some(id) = open {
            if self.lib.song(id).is_some() {
                self.pause_set();
                self.open_song(id, now);
                self.panel = None;
            } else {
                self.toast(tr("Esta música já não está na biblioteca"), now);
            }
        }
    }

    // ------------------------------------------------------------ section order (Flow)

    pub(super) fn flow_panel(&mut self, ui: &mut Ui, now: f64) {
        let Some(song) = self.current_song() else {
            ui.label(RichText::new(tr("Abra uma música para definir a ordem das secções.")).color(EMPTY_TEXT));
            return;
        };
        let parsed = song::parse(&song.text);
        let saved = crate::flow::flow_of(&parsed).unwrap_or_default();
        if self.flow_song.as_ref().is_none_or(|(id, flow)| (*id, flow) != (song.id, &saved)) {
            self.flow_text = saved.clone();
            self.flow_song = Some((song.id, saved));
        }
        if toggle_row(ui, tr("Seguir a ordem definida"), &mut self.lib.settings.follow_flow) {
            self.dirty = true;
        }
        ui.label(
            RichText::new(tr("Toque nas secções pela ordem em que são tocadas (pode repetir). A página mostra-as nessa ordem; as que não entram ficam escondidas."))
                .size(12.0)
                .color(DARK_LABEL),
        );
        group_label(ui, tr("Secções da música"));
        let mut uniq: Vec<String> = Vec::new();
        for s in parsed.sections() {
            if !uniq.contains(&s) {
                uniq.push(s);
            }
        }
        if uniq.is_empty() {
            ui.label(RichText::new(tr("Esta música não tem secções (linhas como \"Refrão:\").")).color(EMPTY_TEXT));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for s in &uniq {
                let short = crate::flow::flow_word(&abbreviate_section(s), s, &uniq);
                if ui.add(egui::Button::new(RichText::new(format!("{short} · {s}")).size(14.0)).min_size(vec2(0.0, 36.0))).clicked() {
                    if !self.flow_text.trim().is_empty() {
                        self.flow_text.push(' ');
                    }
                    self.flow_text += &short;
                }
            }
        });
        group_label(ui, tr("Ordem"));
        ui.add(egui::TextEdit::singleline(&mut self.flow_text).margin(FIELD_MARGIN).font(FontId::proportional(18.0)).desired_width(f32::INFINITY).hint_text(tr("Ex.: V1 R V2 R P R")));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Apagar último")).clicked() {
                let mut v: Vec<&str> = self.flow_text.split_whitespace().collect();
                v.pop();
                self.flow_text = v.join(" ");
            }
            if ui.button(tr("Limpar")).clicked() {
                self.flow_text.clear();
            }
            if primary_button(ui, tr("Guardar na música"), APP_COLOR) {
                let v = self.flow_text.trim().to_string();
                self.edit_meta("Flow", &v);
                self.toast(if v.is_empty() { tr("Ordem removida") } else { tr("Ordem guardada") }, now);
            }
        });
    }

    // ------------------------------------------------------------ drawing

    /// Draw on the page being read. The pen needs the long page: it opens at the same place.
    pub(super) fn start_drawing(&mut self, now: f64) {
        self.panel = None;
        if self.sheet.active {
            self.toast(tr("O desenho fica na cifra, não na partitura"), now);
        } else if let Some(y) = self.page_starts.get(self.page).copied().filter(|_| self.page_mode_on()) {
            let section = self.sections_y.iter().rposition(|s| s.1 <= y + 8.0);
            let part = match section {
                Some(i) => (y - self.sections_y[i].1).max(0.0) / (self.sections_y[i].2 - self.sections_y[i].1).max(1.0),
                None => y,
            };
            self.draw_from = Some((section, part));
        }
        self.drawing = true;
    }

    pub(super) fn drawing_toolbar(&mut self, ctx: &egui::Context) {
        if !self.drawing {
            return;
        }
        let screen = safe_rect(ctx);
        let top = screen.top() + if self.full_screen { 8.0 } else { MENUBAR_H + 8.0 };
        egui::Area::new(Id::new("draw_bar")).order(Order::Foreground).fixed_pos(pos2(screen.left() + 8.0, top)).show(ctx, |ui| {
            Frame::default().fill(Color32::from_rgba_unmultiplied(0x24, 0x24, 0x24, 235)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(screen.width() - 32.0);
                    for (i, (name, c)) in PEN_COLORS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                        ui.painter().circle_filled(r.center(), 11.0, self.pen_on_page([c[0], c[1], c[2], 255]));
                        if self.pen_color == i {
                            ui.painter().circle_stroke(r.center(), 14.0, Stroke::new(2.0_f32, Color32::WHITE));
                        }
                        if resp.on_hover_text(tr(name)).clicked() {
                            self.pen_color = i;
                        }
                    }
                    ui.separator();
                    for (i, wdt) in PEN_WIDTHS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                        ui.painter().circle_filled(r.center(), wdt / 2.0 + 1.0, Color32::WHITE);
                        if self.pen_width == i {
                            ui.painter().rect_stroke(r.shrink(3.0), CornerRadius::same(6), Stroke::new(1.5_f32, APP_COLOR), egui::StrokeKind::Inside);
                        }
                        if resp.clicked() {
                            self.pen_width = i;
                        }
                    }
                    ui.separator();
                    let cur = self.current;
                    if ui.button(tr("Desfazer")).clicked() {
                        if let Some(s) = cur.and_then(|id| self.lib.song_mut(id)) {
                            s.drawings.pop();
                            self.dirty = true;
                        }
                    }
                    if ui.button(tr("Apagar tudo")).clicked() {
                        if let Some(s) = cur.and_then(|id| self.lib.song_mut(id)) {
                            s.drawings.clear();
                            self.dirty = true;
                        }
                    }
                    if ui.add(egui::Button::new(RichText::new(tr("Concluído")).color(Color32::BLACK)).fill(APP_COLOR)).clicked() {
                        self.drawing = false;
                    }
                });
            });
        });
    }

    /// Pen input on the chart (`origin` = chart top-left on screen).
    pub(super) fn handle_pen(&mut self, resp: &egui::Response, origin: Pos2) {
        if !self.drawing {
            return;
        }
        if let Some(p) = resp.interact_pointer_pos() {
            if resp.drag_started() || (resp.is_pointer_button_down_on() && self.pen_stroke.is_none()) {
                let (_, c) = PEN_COLORS[self.pen_color.min(PEN_COLORS.len() - 1)];
                let w = PEN_WIDTHS[self.pen_width.min(2)] * if self.pen_color == PEN_COLORS.len() - 1 { 3.0 } else { 1.0 };
                self.pen_stroke = Some(PenStroke { color: c, width: w, points: Vec::new() });
            }
            if let Some(s) = &mut self.pen_stroke {
                let q = [p.x - origin.x, p.y - origin.y];
                if s.points.last().map(|l| (l[0] - q[0]).abs() + (l[1] - q[1]).abs() > 1.5).unwrap_or(true) {
                    s.points.push(q);
                }
            }
        }
        if resp.drag_stopped() || (!resp.is_pointer_button_down_on() && self.pen_stroke.is_some()) {
            if let Some(mut s) = self.pen_stroke.take() {
                if s.points.len() == 1 {
                    let p = s.points[0];
                    s.points.push([p[0] + 0.5, p[1] + 0.5]);
                }
                if let Some(song) = self.current.and_then(|id| self.lib.song_mut(id)) {
                    song.drawings.push(s);
                    self.dirty = true;
                }
            }
        }
    }

    /// The colour of a stroke as shown: dark inks are lit on the dark page.
    fn pen_on_page(&self, c: [u8; 4]) -> Color32 {
        let ink = pen_color(c);
        if self.s().low_light && c[3] == 255 { super::viewer::on_dark(ink) } else { ink }
    }

    pub(super) fn paint_strokes(&self, painter: &egui::Painter, song: &Song, origin: Pos2) {
        let all = song.drawings.iter().chain(self.pen_stroke.iter());
        for s in all {
            let pts: Vec<Pos2> = s.points.iter().map(|p| pos2(origin.x + p[0], origin.y + p[1])).collect();
            if pts.len() >= 2 {
                painter.add(Shape::line(pts, Stroke::new(s.width, self.pen_on_page(s.color))));
            }
        }
    }

    // ------------------------------------------------------------ backup restore / folder import

    fn backup_file(&self) -> Option<PathBuf> {
        self.export_dir.as_ref().map(|d| d.join(BACKUP_FILE))
    }

    pub(super) fn restore_panel(&mut self, ui: &mut Ui, now: f64) {
        // a backup file picked from Google Drive, Dropbox, a folder…
        if let Some(p) = &self.pending_restore {
            let (name, when, songs, sets) = (p.name.clone(), p.when.clone(), p.songs, p.sets);
            card(ui, |ui| {
                ui.label(RichText::new(name).size(16.0).strong());
                if !when.is_empty() {
                    ui.label(RichText::new(when).size(12.0).color(DARK_LABEL));
                }
                ui.label(crate::tf!("{} músicas · {} alinhamentos", songs, sets));
            });
            ui.label(RichText::new(tr("Restaurar troca a biblioteca atual pela da cópia. A biblioteca atual é guardada antes, como palco-antes-de-restaurar.json.")).size(12.0).color(DARK_LABEL));
            ui.horizontal(|ui| {
                if primary_button(ui, tr("Restaurar esta cópia"), SECONDARY) {
                    self.restore_pending(now);
                }
                if ui.button(tr("Cancelar")).clicked() {
                    self.pending_restore = None;
                }
            });
            return;
        }
        if menu_row(ui, tr("Restaurar de um ficheiro (Google Drive, Dropbox…)"), "").clicked() {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let start = self.export_dir.clone().unwrap_or_default();
                // "json": the copies Palco keeps by itself. "zip": older versions on Android saved the backup as ".palcobackup.zip"
                if let Some(p) = rfd::FileDialog::new().set_directory(start).add_filter("Palco", &[super::backup::BACKUP_EXT, "zip", "json"]).pick_file() {
                    if !self.offer_restore(&p) {
                        self.toast(tr("Não foi possível ler a cópia"), now);
                    }
                }
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            self.start_pick(super::files::PickFor::NewSongs);
        }
        let Some(path) = self.backup_file() else {
            ui.label(tr("Sem pasta de cópias neste aparelho."));
            return;
        };
        let backup = Library::load(&path);
        match &backup {
            None => {
                ui.label(RichText::new(tr("Ainda não há nenhuma cópia de segurança.")).color(EMPTY_TEXT));
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                ui.label(RichText::new(crate::tf!("Procurei em {}", path.display())).size(12.0).color(DARK_LABEL));
            }
            Some(b) => {
                let when = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| format_date_time(d.as_secs()))
                    .unwrap_or_default();
                card(ui, |ui| {
                    ui.label(RichText::new(crate::tf!("Cópia de {when}")).size(16.0).strong());
                    ui.label(crate::tf!("{} músicas · {} alinhamentos", b.songs.len(), b.sets.len()));
                });
                ui.label(
                    RichText::new(tr("Restaurar troca a biblioteca atual pela da cópia. A biblioteca atual é guardada antes, como palco-antes-de-restaurar.json."))
                        .size(12.0)
                        .color(DARK_LABEL),
                );
                if primary_button(ui, tr("Restaurar esta cópia"), SECONDARY) {
                    self.restore_library(b.clone(), now);
                }
            }
        }
        group_label(ui, tr("Importar ficheiros"));
        // on a phone or tablet nobody can put files in the app's own folder: open the picker
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if menu_row(ui, tr("Importar ficheiros (PDF, SongbookPro, ChordPro, OpenSong, OnSong)"), "›").clicked() {
            self.start_pick(super::files::PickFor::NewSongs);
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        self.import_folder(ui, now);
    }

    /// The computer's import folder: everything in it comes in with one button.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn import_folder(&mut self, ui: &mut Ui, now: f64) {
        let folder = self.export_dir.as_ref().map(|d| d.join("Importar"));
        if let Some(f) = &folder {
            ui.label(
                RichText::new(crate::tf!("Ponha ficheiros .onsong, .chordpro, .cho, .pro, .txt, .pdf, músicas e alinhamentos do OpenSong, cópias do SongbookPro (.sbp) ou pacotes .palco na pasta {} e carregue em Importar.", f.display()))
                    .size(12.0)
                    .color(DARK_LABEL),
            );
            if ui.button(tr("Importar ficheiros da pasta")).clicked() {
                let _ = std::fs::create_dir_all(f);
                let (mut songs, mut sets, mut errs, mut info) = (Vec::new(), 0, Vec::new(), Vec::new());
                let sets_from = self.lib.sets.len();
                let mut found = 0;
                if let Ok(rd) = std::fs::read_dir(f) {
                    let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
                    files.sort();
                    for p in files {
                        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                        if !IMPORT_EXT.contains(&ext.as_str()) || !p.is_file() {
                            continue;
                        }
                        // files without an extension: OpenSong songs and sets only
                        if ext.is_empty() {
                            let t = std::fs::read(&p).map(|b| crate::importer::decode_text(&b)).unwrap_or_default();
                            if !crate::formats::is_opensong(&t) && crate::importer::opensong_set(&t).is_none() {
                                continue;
                            }
                        }
                        found += 1;
                        // the files stay in the folder: what came in before is not doubled
                        let (ids, n) = self.import_file(&p, false, &mut errs, &mut info);
                        songs.extend(ids);
                        sets += n;
                    }
                }
                // (`info`: new notes too)
                self.dirty |= sets > 0 || !songs.is_empty() || !info.is_empty();
                if sets > 0 || !songs.is_empty() {
                    self.active_set = None;
                }
                if found == 0 {
                    self.toast(tr("Nenhum ficheiro encontrado na pasta"), now);
                } else if songs.is_empty() && sets == 0 && errs.is_empty() && info.is_empty() {
                    self.toast(tr("Tudo o que está na pasta já estava na biblioteca"), now);
                } else {
                    self.after_import(&songs, sets_from, None, errs, info, now);
                }
            }
        }
    }
}

// ------------------------------------------------------------ import from the internet

impl PalcoApp {
}
include!("extras_part2.rs");
