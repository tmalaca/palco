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

/// Mirror string diagrams for left-handed players (SongbookPro "Left handed
/// chord charts"); set from the settings every frame.
pub(crate) static LEFT_HANDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn hand(mut f: chords::Fingering) -> chords::Fingering {
    if LEFT_HANDED.load(std::sync::atomic::Ordering::Relaxed) {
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
    if !c.exact {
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
        ui.add(crate::theme::field(&mut self.chord_lookup).hint_text(tr("Ex.: F#m7, Bb, Dsus4")).desired_width(f32::INFINITY));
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
            }
        });
        ui.add(egui::Slider::new(&mut self.tone_gain, 0.0..=1.0).text(tr("Volume")).show_value(false));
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
        }
        if self.tone_on && self.tone.is_none() && self.tone_error.is_none() && !self.shot_mode {
            match crate::audio::ToneOut::open() {
                Ok(t) => self.tone = Some(t),
                Err(e) => self.tone_error = Some(e),
            }
        }
        if let Some(t) = &self.tone {
            t.set(self.tone_on, crate::audio::note_hz(self.tone_midi, self.lib.settings.reference_hz), self.tone_gain);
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
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&m.title).size(16.0).strong());
                        ui.label(RichText::new(crate::tf!("Apagada em {}", format_date_time(item.deleted))).size(12.0).color(DARK_LABEL));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr("Apagar de vez")).clicked() {
                            purge = Some(i);
                        }
                        if ui.add(egui::Button::new(RichText::new(tr("Restaurar")).color(Color32::BLACK)).fill(APP_COLOR)).clicked() {
                            restore = Some(i);
                        }
                    });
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
        if ui.add(egui::Button::new(RichText::new(tr("Esvaziar reciclagem")).color(Color32::WHITE)).fill(Color32::from_rgb(0xD0, 0x30, 0x30))).clicked() {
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
                let extra = h.set.as_deref().map(|s| format!("{time} · {s}")).unwrap_or(time);
                if menu_row(ui, &h.title, &extra).clicked() {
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
            let label = if self.confirm_clear_history { tr("Tem a certeza? Apagar") } else { tr("Limpar histórico") };
            if ui.button(label).clicked() {
                if self.confirm_clear_history {
                    self.lib.history.clear();
                    self.dirty = true;
                }
                self.confirm_clear_history = !self.confirm_clear_history;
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
        if self.flow_song != Some(song.id) {
            self.flow_song = Some(song.id);
            self.flow_text = song::flow_of(&parsed).unwrap_or_default();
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
                let short = abbreviate_section(s);
                if ui.add(egui::Button::new(RichText::new(format!("{short} · {s}")).size(14.0)).min_size(vec2(0.0, 36.0))).clicked() {
                    if !self.flow_text.trim().is_empty() {
                        self.flow_text.push(' ');
                    }
                    self.flow_text += &short;
                }
            }
        });
        group_label(ui, tr("Ordem"));
        ui.add(crate::theme::field(&mut self.flow_text).font(FontId::proportional(18.0)).desired_width(f32::INFINITY).hint_text(tr("Ex.: V1 R V2 R P R")));
        ui.horizontal(|ui| {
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

    pub(super) fn drawing_toolbar(&mut self, ctx: &egui::Context) {
        if !self.drawing {
            return;
        }
        let screen = ctx.available_rect();
        let top = screen.top() + 8.0;
        egui::Area::new(Id::new("draw_bar")).order(Order::Foreground).fixed_pos(pos2(screen.left() + 8.0, top)).show(ctx, |ui| {
            Frame::default().fill(CAPSULE_BG).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(screen.width() - 32.0);
                    for (i, (name, c)) in PEN_COLORS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                        ui.painter().circle_filled(r.center(), 11.0, pen_color([c[0], c[1], c[2], 255]));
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

    pub(super) fn paint_strokes(&self, painter: &egui::Painter, song: &Song, origin: Pos2) {
        let all = song.drawings.iter().chain(self.pen_stroke.iter());
        for s in all {
            let pts: Vec<Pos2> = s.points.iter().map(|p| pos2(origin.x + p[0], origin.y + p[1])).collect();
            if pts.len() >= 2 {
                painter.add(Shape::line(pts, Stroke::new(s.width, pen_color(s.color))));
            }
        }
    }

    // ------------------------------------------------------------ backup restore / folder import

    fn backup_file(&self) -> Option<PathBuf> {
        self.export_dir.as_ref().map(|d| d.join("palco-copia-de-seguranca.json"))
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
                // "zip": older versions on Android saved the backup as ".palcobackup.zip"
                if let Some(p) = rfd::FileDialog::new().set_directory(start).add_filter("Palco", &[super::backup::BACKUP_EXT, "zip"]).pick_file() {
                    if !self.offer_restore(&p) {
                        self.toast(tr("Não foi possível ler a cópia"), now);
                    }
                }
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            self.start_pick(super::media::PickFor::NewSongs);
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
                    ui.label(crate::tf!("{} músicas · {} alinhamentos", b.songs.len(), b.sets.iter().filter(|s| !s.folder).count()));
                });
                ui.label(
                    RichText::new(tr("Restaurar troca a biblioteca atual pela da cópia. A biblioteca atual é guardada antes, como palco-antes-de-restaurar.json."))
                        .size(12.0)
                        .color(DARK_LABEL),
                );
                if primary_button(ui, tr("Restaurar esta cópia"), SECONDARY) {
                    if let Some(dir) = &self.export_dir {
                        let _ = std::fs::write(dir.join("palco-antes-de-restaurar.json"), serde_json::to_string_pretty(&self.lib).unwrap_or_default());
                    }
                    self.lib = b.clone();
                    self.dirty = true;
                    self.active_set = None;
                    if let Some(id) = self.lib.songs.first().map(|s| s.id) {
                        self.open_song(id, now);
                    } else {
                        self.current = None;
                    }
                    self.panel = None;
                    self.toast(tr("Cópia restaurada"), now);
                }
            }
        }
        group_label(ui, tr("Importar ficheiros"));
        // on a phone or tablet nobody can put files in the app's own folder: open the picker
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if menu_row(ui, tr("Importar ficheiros (PDF, SongbookPro, ChordPro, OpenSong, OnSong)"), "›").clicked() {
            self.start_pick(super::media::PickFor::NewSongs);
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
                        let (ids, n) = self.import_file(&p, false, &mut errs, &mut info);
                        songs.extend(ids);
                        sets += n;
                    }
                }
                if sets > 0 || !songs.is_empty() {
                    self.dirty = true;
                    self.active_set = None;
                }
                if found == 0 {
                    self.toast(tr("Nenhum ficheiro encontrado na pasta"), now);
                } else {
                    self.after_import(&songs, sets, sets_from, None, errs, info, now);
                }
            }
        }
    }
}

// ------------------------------------------------------------ import from the internet

impl PalcoApp {
    pub(super) fn web_tick(&mut self, ctx: &egui::Context, now: f64) {
        use crate::webimport::JobResult;
        self.web_resume();
        let Some(job) = &self.web_job else { return };
        match job.poll() {
            None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Some(JobResult::Search(r)) => {
                self.web_job = None;
                match r {
                    Ok(h) => {
                        self.web_status = if h.is_empty() { tr("Nenhum resultado.").into() } else { crate::tf!("{} resultado(s). Toque num para o guardar.", h.len()) };
                        self.web_hits = h;
                    }
                    Err(e) => {
                        self.web_status = crate::tf!("Não foi possível pesquisar: {e}");
                        self.web_failed = true;
                    }
                }
            }
            Some(JobResult::Song(r)) => {
                self.web_job = None;
                match r {
                    // a tapped result goes straight to the library
                    Ok(t) if self.web_one_tap => self.web_save(&t, now),
                    Ok(t) => {
                        self.web_preview = t;
                        self.web_status = tr("Confira o resultado e carregue em Adicionar.").into();
                    }
                    // Android would not start the browser: a new start of the app does
                    Err(_) if self.web_reopen() => {}
                    Err(e) => {
                        self.web_status = crate::tf!("Não foi possível importar: {e}");
                        self.web_failed = true;
                    }
                }
            }
        }
    }

    /// The import waiting for the app to open again.
    fn web_waiting(&self) -> Option<PathBuf> {
        Some(self.data_file.as_ref()?.parent()?.join("importar-a-seguir"))
    }

    /// The browser engine is refused: note the import, close the app and open
    /// it again to go on. Only once for each import.
    fn web_reopen(&mut self) -> bool {
        let dead = crate::webimport::ENGINE_DEAD.swap(false, std::sync::atomic::Ordering::Relaxed);
        if !dead || self.web_resumed {
            return false;
        }
        let (Some(file), Some((url, title, artist))) = (self.web_waiting(), self.web_page.clone()) else { return false };
        self.save_if_dirty();
        let note = [url.as_str(), &title, &artist, if self.web_one_tap { "1" } else { "0" }].map(|s| s.replace('\n', " ")).join("\n");
        if std::fs::write(file, note).is_err() {
            return false;
        }
        self.web_status = tr("A abrir a app outra vez para continuar…").into();
        crate::ime::reopen();
        true
    }

    /// Go on with the import noted before the app opened again.
    fn web_resume(&mut self) {
        if self.web_looked || self.shot_mode {
            return;
        }
        self.web_looked = true;
        let Some(file) = self.web_waiting() else { return };
        let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < 60);
        let note = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        let lines: Vec<&str> = note.split('\n').collect();
        if let ([url, title, artist, one], true) = (&lines[..], fresh) {
            self.web_resumed = true;
            self.panel = Some(Panel::WebImport);
            self.web_fetch(url.to_string(), title.to_string(), artist.to_string(), *one == "1");
        }
    }

    /// Put an imported song in the library and open it. The same chart brought
    /// again opens the one already there.
    fn web_save(&mut self, text: &str, now: f64) {
        let text = text.trim().to_string() + "\n";
        let have = self.lib.songs.iter().find(|s| s.text.trim() == text.trim()).map(|s| s.id);
        let (id, said) = match have {
            Some(id) => (id, tr("Esta música já estava na biblioteca")),
            None => {
                self.dirty = true;
                (self.lib.add_song(text), tr("Música importada"))
            }
        };
        self.web_preview.clear();
        self.web_status.clear();
        self.active_set = None;
        self.open_song(id, now);
        self.panel = None;
        self.songs_open = false;
        self.toast(said, now);
    }

    /// Start importing a page; the address stays known in case it fails.
    /// `one_tap`: save it at once instead of showing it first.
    fn web_fetch(&mut self, url: String, title: String, artist: String, one_tap: bool) {
        self.web_one_tap = one_tap;
        self.web_status = tr("A descarregar…").into();
        self.web_failed = false;
        self.web_paste.clear();
        self.web_job = Some(crate::webimport::Job::song(url.clone()));
        self.web_page = Some((url, title, artist));
    }

    /// Some sites refuse programs. The person can still open the page, copy the
    /// chart and paste it here.
    fn web_by_hand(&mut self, ui: &mut Ui) {
        let Some((url, title, artist)) = self.web_page.clone() else { return };
        ui.add_space(4.0);
        ui.label(RichText::new(tr("Pode abrir a página no navegador, copiar a cifra e colá-la aqui:")).size(14.0));
        if primary_button(ui, tr("Abrir a página"), APP_COLOR) {
            let full = if url.contains("://") { url } else { format!("https://{}", url.trim()) };
            if !crate::ime::open_url(&full) && !self.shot_mode {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&full));
            }
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.web_paste)
                .hint_text(tr("Cole aqui a cifra copiada"))
                .font(FontId::monospace(13.0))
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        );
        if !self.web_paste.trim().is_empty() && primary_button(ui, tr("Ver a música"), APP_COLOR) {
            self.web_preview = crate::webimport::pasted_to_song(&self.web_paste, &title, &artist);
            self.web_paste.clear();
            self.web_failed = false;
            self.web_status.clear();
        }
    }

    pub(super) fn web_panel(&mut self, ui: &mut Ui, now: f64) {
        use crate::webimport::Job;
        let busy = self.web_job.is_some();
        if !self.web_preview.is_empty() {
            group_label(ui, tr("Pré-visualização (pode corrigir antes de adicionar)"));
            ui.horizontal(|ui| {
                if primary_button(ui, tr("Adicionar à biblioteca"), APP_COLOR) {
                    let text = std::mem::take(&mut self.web_preview);
                    self.web_save(&text, now);
                    return;
                }
                if ui.button(tr("Voltar aos resultados")).clicked() {
                    self.web_preview.clear();
                }
            });
            ui.add(egui::TextEdit::multiline(&mut self.web_preview).font(FontId::monospace(13.0)).desired_rows(16).desired_width(f32::INFINITY));
            return;
        }
        group_label(ui, tr("Procurar cifras"));
        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(crate::theme::field(&mut self.web_query).hint_text(tr("Título da música (e artista)")).margin(egui::Margin::symmetric(8, 8)).desired_width(ui.available_width() - 124.0));
            // On a computer the panel opens ready to type.
            let untouched = self.web_query.is_empty() && self.web_url.is_empty() && self.web_hits.is_empty() && !busy;
            if untouched && !cfg!(any(target_os = "android", target_os = "ios")) && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            go = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            // The last search stays written; the cross clears it for the next one.
            if !self.web_query.is_empty() {
                let c = Rect::from_center_size(pos2(r.rect.right() - 16.0, r.rect.center().y), vec2(32.0, r.rect.height()));
                let x = ui.interact(c, r.id.with("clear"), Sense::click());
                ui.painter().rect_filled(c.shrink(1.0), CornerRadius::same(4), ui.visuals().extreme_bg_color);
                let ink = Stroke::new(1.6_f32, if x.hovered() { Color32::WHITE } else { DARK_LABEL });
                let m = c.center();
                ui.painter().line_segment([m + vec2(-5.0, -5.0), m + vec2(5.0, 5.0)], ink);
                ui.painter().line_segment([m + vec2(-5.0, 5.0), m + vec2(5.0, -5.0)], ink);
                if x.clicked() {
                    self.web_query.clear();
                    r.request_focus();
                }
            }
            go |= ui.add_enabled(!busy, egui::Button::new(tr("Procurar")).min_size(vec2(100.0, 36.0))).clicked();
        });
        if go && !self.web_query.trim().is_empty() && !busy {
            self.web_hits.clear();
            self.web_page = None;
            self.web_failed = false;
            self.web_status = tr("A procurar…").into();
            self.web_job = Some(Job::search(self.web_query.clone()));
        }
        group_label(ui, tr("Ou cole o endereço de uma página"));
        ui.horizontal(|ui| {
            ui.add(crate::theme::field(&mut self.web_url).hint_text("https://…").margin(egui::Margin::symmetric(8, 8)).desired_width(ui.available_width() - 124.0));
            if ui.add_enabled(!busy && !self.web_url.trim().is_empty(), egui::Button::new(tr("Importar")).min_size(vec2(100.0, 36.0))).clicked() {
                self.web_fetch(self.web_url.trim().to_string(), String::new(), String::new(), false);
            }
        });
        if !self.web_status.is_empty() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if busy {
                    ui.spinner();
                }
                ui.add(egui::Label::new(RichText::new(&self.web_status).color(if self.web_failed { SECONDARY } else { DARK_LABEL })).wrap());
            });
        }
        if self.web_failed && !busy {
            self.web_by_hand(ui);
        }
        let mut pick = None;
        for (i, h) in self.web_hits.iter().enumerate().take(40) {
            let kind = match h.kind.as_str() {
                "Chords" => tr("Cifra"),
                "Ukulele Chords" => "Ukulele",
                "Tabs" => tr("Tablatura"),
                k => k,
            };
            let stars = h.rating.filter(|_| h.votes > 0).map(|r| crate::tf!(" · {:.1}★ ({} votos)", r, h.votes)).unwrap_or_default();
            // Each result says where it comes from (the site's address).
            let source = crate::webimport::source_of(&h.url);
            let w = ui.available_width();
            let (r, resp) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), Color32::from_white_alpha(10));
            }
            let pc = ui.painter().with_clip_rect(r.shrink2(vec2(8.0, 0.0)));
            let title = if h.artist.is_empty() { h.title.clone() } else { format!("{} — {}", h.title, h.artist) };
            pc.text(pos2(r.left() + 10.0, r.top() + 8.0), Align2::LEFT_TOP, title, FontId::proportional(16.0), Color32::WHITE);
            let g = pc.layout_no_wrap(crate::tf!("Fonte: {source}"), FontId::proportional(13.0), APP_COLOR);
            let sw = g.size().x;
            pc.galley(pos2(r.left() + 10.0, r.top() + 33.0), g, APP_COLOR);
            pc.text(pos2(r.left() + 10.0 + sw, r.top() + 33.0), Align2::LEFT_TOP, format!(" · {kind}{stars}"), FontId::proportional(13.0), DARK_LABEL);
            ui.painter().line_segment([pos2(r.left() + 8.0, r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, row_divider()));
            if resp.on_hover_text(&h.url).clicked() && !busy {
                pick = Some(i);
            }
        }
        if let Some(i) = pick {
            let h = self.web_hits[i].clone();
            self.web_fetch(h.url, h.title, h.artist, true);
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(tr("A música é descarregada e convertida: secções, acordes por cima da letra passam a [acordes] na letra, e o tom é lido quando o site o indica. Use apenas para músicas que pode usar."))
                .size(12.0)
                .color(DARK_LABEL),
        );
    }
}

// ------------------------------------------------------------ accent bar

/// Letters the Android keyboard cannot send to this kind of app (it only
/// passes plain keys through), offered as a row of buttons while typing.
const ACCENTS: [&str; 15] = ["ç", "ã", "õ", "á", "à", "â", "é", "ê", "í", "ó", "ô", "ú", "ü", "º", "ª"];

/// The bar is always on for Android; on a computer the keyboard already
/// types these, but PALCO_ACCENTS=1 turns it on for testing.
fn accent_bar_enabled() -> bool {
    cfg!(target_os = "android") || std::env::var_os("PALCO_ACCENTS").is_some()
}

impl PalcoApp {
    /// Type the letter picked on the accent bar into the field that had
    /// the cursor (runs before any widget, so the field sees it this frame).
    pub(super) fn inject_pending_text(&mut self, ctx: &egui::Context) {
        let Some(t) = self.pending_text.take() else { return };
        let Some(id) = self.text_focus else { return };
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.input_mut(|i| i.events.push(Event::Text(t)));
        ctx.request_repaint();
    }

    pub(super) fn accent_bar(&mut self, ctx: &egui::Context, now: f64) {
        // A text field that is being edited asks for the keyboard (IME).
        let typing = ctx.output(|o| o.ime.is_some());
        if typing {
            if let Some(id) = ctx.memory(|m| m.focused()) {
                self.text_focus = Some(id);
            }
            self.accent_seen = now;
        }
        // Not needed when the system keyboard types every letter itself.
        if crate::ime::available() || !accent_bar_enabled() || !self.s().accent_bar || self.text_focus.is_none() || now - self.accent_seen > 0.4 {
            return;
        }
        let screen = safe_rect(ctx);
        let h = 48.0;
        let bar = Rect::from_min_max(pos2(screen.left(), screen.top()), pos2(screen.right(), screen.top() + h));
        let keys: Vec<String> = ACCENTS.iter().map(|a| if self.accent_caps { a.to_uppercase() } else { a.to_string() }).collect();
        let mut picked: Option<String> = None;
        let mut caps = false;
        let mut hide = false;
        egui::Area::new(Id::new("accent_bar")).order(Order::Tooltip).fixed_pos(bar.min).show(ctx, |ui| {
            ui.painter().rect_filled(bar, CornerRadius::ZERO, Color32::from_rgb(0x23, 0x26, 0x3C));
            ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0_f32, MENU_DARK_STROKE));
            let n = keys.len() as f32 + 2.0;
            // A label says what the row is for, when there is room for it.
            let label_w = if bar.width() >= 700.0 { 150.0 } else { 0.0 };
            let w = ((bar.width() - label_w) / n).min(60.0);
            let mut x = bar.left() + label_w + (bar.width() - label_w - w * n) / 2.0;
            if label_w > 0.0 {
                ui.painter().text(pos2(bar.left() + 12.0, bar.center().y), Align2::LEFT_CENTER, tr("Letras com acento:"), FontId::proportional(14.0), DARK_LABEL);
            }
            let key = |ui: &mut Ui, label: &str, id: &str, on: bool, x: f32| -> bool {
                let r = Rect::from_min_size(pos2(x + 3.0, bar.top() + 5.0), vec2(w - 6.0, h - 10.0));
                let resp = ui.interact(r, Id::new(("acc", id)), Sense::click());
                let fill = if on {
                    APP_COLOR
                } else if resp.is_pointer_button_down_on() {
                    Color32::from_rgb(0x5A, 0x60, 0x8C)
                } else {
                    Color32::from_rgb(0x3A, 0x3F, 0x60)
                };
                ui.painter().rect_filled(r, CornerRadius::same(6), fill);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(20.0), if on { Color32::BLACK } else { Color32::WHITE });
                resp.clicked()
            };
            if key(ui, "Aa", "caps", self.accent_caps, x) {
                caps = true;
            }
            x += w;
            for k in &keys {
                if key(ui, k, k, false, x) {
                    picked = Some(k.clone());
                }
                x += w;
            }
            if key(ui, "×", "hide", false, x) {
                hide = true;
            }
        });
        if caps {
            self.accent_caps = !self.accent_caps;
        }
        if let Some(t) = picked {
            self.pending_text = Some(t);
            self.accent_seen = now;
            ctx.request_repaint();
        }
        if caps {
            self.accent_seen = now;
            if let Some(id) = self.text_focus {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
        if hide {
            // Turned off for good; it comes back from Utilities.
            self.text_focus = None;
            self.lib.settings.accent_bar = false;
            self.dirty = true;
            self.toast(tr("Barra de acentos desligada. Volta a ligar em Utilitários › Definições."), now);
        }
    }
}
