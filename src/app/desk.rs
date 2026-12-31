//! Home, set inspection and temporary performance controls.
use super::*;
use crate::concert::{Loop, Pass, pass_length, rehearse, step_tempo};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Home,
    #[default]
    Read,
    Practice,
    Live,
}
type Inspection = (String, Vec<(String, String)>);
#[derive(Default)]
pub(super) struct Desk {
    pub mode: Mode,
    pub repeat: bool,
    pub selected: Option<String>,
    pub inspection: Option<Inspection>,
    pub exit: bool,
    /// Right edge of the button that asks to leave.
    pub ask_end: f32,
    pub favorite: bool,
    pub looping: Option<Pass>,
    pub bars: u32,
    /// Show clock: when "Em palco" began and when the current song began.
    pub show_start: Option<f64>,
    pub song_start: Option<f64>,
}

fn action(ui: &mut Ui, label: &str, primary: bool) -> bool {
    let (bg, fg) = if primary {
        (APP_COLOR, WINDOW_BG)
    } else {
        (SEGMENTED_TRACK, MENUBAR_FG)
    };
    ui.add(
        egui::Button::new(RichText::new(label).font(bold(15.)).color(fg))
            .fill(bg)
            .corner_radius(12)
            .min_size(vec2(46., 42.)),
    )
    .clicked()
}
pub(super) fn mark(ui: &mut Ui, rect: Rect) {
    let p = ui.painter();
    for (i, h) in [0.46, 0.96, 0.73, 0.36].iter().enumerate() {
        let x = rect.left() + rect.width() * (0.15 + i as f32 * 0.23);
        let y = rect.height() * h * 0.4;
        p.line_segment(
            [pos2(x - 2., rect.center().y + y), pos2(x + 2., rect.center().y - y)],
            Stroke::new(rect.width() * 0.14, APP_COLOR),
        );
    }
}
fn heading(ui: &mut Ui, label: &str) {
    ui.add_space(14.);
    ui.label(RichText::new(label).font(title(23.)).color(MENUBAR_FG));
    ui.add_space(5.);
}
fn wave(p: &egui::Painter, r: Rect, t: f32) {
    for line in 0..28 {
        let k = line as f32 / 27.;
        let points = (0..=96)
            .map(|i| {
                let u = i as f32 / 96.;
                let h = (u * 9. + k * 3. + t).sin() * 0.27 + (u * 5. - k * 2.).cos() * 0.18;
                pos2(r.left() + u * r.width(), r.center().y + (h + k * 0.25 - 0.1) * r.height())
            })
            .collect::<Vec<_>>();
        p.add(Shape::line(
            points,
            Stroke::new(1.1_f32, lerp_color(Color32::from_rgb(70, 34, 41), APP_COLOR, k)),
        ));
    }
}
impl PalcoApp {
    pub(super) fn performance(&self) -> bool {
        matches!(self.desk.mode, Mode::Practice | Mode::Live)
    }
    /// Rehearsing one section: turning pages does nothing until the person stops repeating.
    pub(super) fn holding_section(&self) -> bool {
        self.desk.mode == Mode::Practice && self.desk.repeat
    }
    pub(super) fn go_home(&mut self) {
        self.desk.mode = Mode::Home;
        self.midi_hold();
        self.desk.inspection = None;
        self.sheet.link_mode = false;
        self.sheet.link_first = None;
        self.metro.running = false;
        self.count_in = None;
        self.sync_sound();
        if let Some(player) = &self.player {
            player.set_playing(false);
            self.update_pad(false);
            self.update_drums(false);
        }
        self.desk.exit = false;
        self.desk.repeat = false;
        self.desk.looping = None;
        self.desk.show_start = None;
        self.desk.song_start = None;
        self.panel = None;
        self.songs_open = false;
        self.view_menu = None;
        self.zoom_menu = None;
        self.full_screen = false;
        self.drawing = false;
        self.auto.running = false;
    }
    pub(super) fn featured(&self) -> Option<usize> {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        self.lib.featured_set(self.desk.selected.as_deref(), &today)
    }
    pub(super) fn inspect_set(&mut self, i: usize) {
        let Some(set) = self.lib.sets.get(i) else { return };
        let uid = set.uid.clone();
        let rows = self
            .lib
            .preflight(i, |path| {
                std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0) && std::fs::File::open(path).is_ok()
            })
            .into_iter()
            .map(|row| {
                let Some(row) = row else {
                    return (tr("Música em falta").into(), String::new());
                };
                let mut warnings = Vec::new();
                if row.placeholder {
                    warnings.push(tr("Sem letra").into());
                }
                warnings.push(row.key.unwrap_or_else(|| tr("Sem tom").into()));
                if row.no_duration {
                    warnings.push(tr("Sem duração").into());
                }
                if !row.missing.is_empty() {
                    warnings.push(format!("{} · {}", tr("Ficheiros em falta"), row.missing.join(", ")))
                } else if row.attached {
                    warnings.push(tr("Ficheiros disponíveis").into())
                }
                (row.title, warnings.join("  ·  "))
            })
            .collect();
        self.go_home();
        self.desk.selected = Some(uid.clone());
        self.desk.inspection = Some((uid, rows));
    }
    fn enter_set(&mut self, i: usize, mode: Mode, now: f64) {
        let Some(&id) = self.lib.sets.get(i).and_then(|s| s.songs.first()) else {
            return;
        };
        if self.lib.song(id).is_none() {
            self.toast(tr("Música em falta"), now);
            return;
        }
        self.active_set = Some(i);
        self.set_pos = 0;
        self.paused_set = None;
        self.desk.inspection = None;
        self.desk.mode = mode;
        if mode == Mode::Live {
            self.desk.show_start = Some(now);
            self.desk.song_start = Some(now);
        } else {
            self.desk.show_start = None;
            self.desk.song_start = None;
        }
        self.open_song(id, now);
    }

    /// Time since the show began and what is still to play in the active set.
    pub(crate) fn stage_clock(&self, now: f64) -> Option<crate::concert::StageClock> {
        let si = self.active_set?;
        let set = self.lib.sets.get(si)?;
        let start = self.desk.show_start?;
        if set.songs.is_empty() || self.set_pos >= set.songs.len() {
            return None;
        }
        let song_start = self.desk.song_start.unwrap_or(start);
        let durations: Vec<Option<u32>> = set.songs.iter().map(|id| self.lib.song(*id).and_then(|s| self.meta_of(s).duration)).collect();
        Some(crate::concert::stage_clock(&durations, self.set_pos, (now - song_start).max(0.0), (now - start).max(0.0)))
    }
    pub(super) fn home(&mut self, ctx: &egui::Context, now: f64) {
        let t = crate::motion::enter(ctx, Id::new("home_in"), 0, 0, crate::motion::PANEL).0;
        egui::TopBottomPanel::bottom("home_nav")
            .exact_height(64.)
            .frame(Frame::NONE.fill(MENUBAR_BG))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let w = (ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.;
                    for (i, label) in [tr("Início"), tr("Músicas"), tr("Alinhamentos")].iter().enumerate() {
                        if ui
                            .add_sized(
                                [w, 44.],
                                egui::Button::new(RichText::new(*label).font(bold(15.)).color(if i == 0 { APP_COLOR } else { LIST_TEXT }))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            self.desk.inspection = None;
                            if i > 0 {
                                self.desk.mode = Mode::Read;
                                self.songs_open = true;
                                self.songs_tab = if i == 1 { 0 } else { 1 };
                                self.set_view = None;
                                self.lib_filter = None;
                                self.search.clear();
                            }
                        }
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(WINDOW_BG).inner_margin(Margin::symmetric(18, 8)))
            .show(ctx, |ui| {
                let w = ui.available_width().min(950.);
                ui.vertical_centered(|ui| {
                    ui.set_width(w);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(32., 44.), Sense::hover());
                            mark(ui, r);
                            ui.label(RichText::new("Palco").font(title(29.)).color(LIST_TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if action(ui, tr("Banda"), false) {
                                    self.panel = Some(Panel::Band);
                                }
                            });
                        });
                        ui.add_space(10.);
                        ScrollArea::vertical().id_salt("home_scroll").auto_shrink([false, false]).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if let Some(i) = self.featured() {
                                let set = &self.lib.sets[i];
                                let (secs, unknown) = self.lib.set_duration(i);
                                let date = if set.date.is_empty() {
                                    tr("Alinhamento").to_string()
                                } else {
                                    set.date.clone()
                                };
                                let summary = format!(
                                    "{} · {} {}{}",
                                    date,
                                    set.songs.len(),
                                    tr("músicas"),
                                    if secs > 0 {
                                        format!(" · {}{}", song::format_duration(secs), if unknown > 0 { "+" } else { "" })
                                    } else {
                                        String::new()
                                    }
                                );
                                let name = set.name.clone();
                                let uid = set.uid.clone();
                                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 205.), Sense::hover());
                                let p = ui.painter_at(r);
                                p.rect_filled(r, 20, Color32::from_rgb(40, 26, 29));
                                let mut art = r.shrink(5.);
                                art.set_left(r.left() + r.width() * 0.46);
                                art.set_top(r.top() + 77.);
                                art.set_bottom(r.bottom() - 18.);
                                wave(&p, art, t);
                                p.text(r.min + vec2(18., 23.), Align2::LEFT_CENTER, summary, bold(13.), APP_COLOR);
                                let mut job = egui::text::LayoutJob::simple_singleline(name, title(if w > 500. { 40. } else { 31. }), LIST_TEXT);
                                job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 36.);
                                let g = p.layout_job(job);
                                p.galley(r.min + vec2(18., 42.), g, LIST_TEXT);
                                let mut buttons = ui.new_child(UiBuilder::new().max_rect(r.shrink(16.)).layout(Layout::bottom_up(Align::Min)));
                                let mut choice = 0;
                                buttons.horizontal_wrapped(|ui| {
                                    if action(ui, tr("Entrar em palco"), true) {
                                        choice = 1
                                    }
                                    if action(ui, tr("Preparar"), false) {
                                        choice = 2
                                    }
                                });
                                if self.lib.sets.len() > 1 {
                                    let mut pick = None;
                                    egui::ComboBox::from_id_salt("set_choice")
                                        .selected_text(tr("Mudar alinhamento"))
                                        .width(210.)
                                        .height(260.)
                                        .show_ui(ui, |ui| {
                                            for j in self.lib.set_order(false) {
                                                let s = &self.lib.sets[j];
                                                if !s.songs.is_empty() && ui.selectable_label(i == j, &s.name).clicked() {
                                                    pick = Some(s.uid.clone())
                                                }
                                            }
                                        });
                                    if let Some(k) = pick {
                                        self.desk.selected = Some(k);
                                        self.desk.inspection = None;
                                    }
                                }
                                match choice {
                                    1 => self.enter_set(i, Mode::Live, now),
                                    2 => self.inspect_set(i),
                                    _ => {}
                                }
                                if let Some((_, rows)) = self.desk.inspection.as_ref().filter(|(k, _)| *k == uid) {
                                    heading(ui, tr("Antes do concerto"));
                                    let (secs, missing) = self.lib.set_duration(i);
                                    let total = if secs > 0 { song::format_duration(secs) } else { "—".to_string() };
                                    ui.label(RichText::new(crate::tf!("Duração total {t}", t = total)).size(15.).color(LIST_TEXT));
                                    if let Some(planned) = crate::concert::parse_hhmm(&self.lib.sets[i].start_time) {
                                        ui.label(RichText::new(crate::tf!("Início previsto {t}", t = crate::concert::hhmm(planned))).size(14.).color(DARK_LABEL));
                                    }
                                    if missing > 0 {
                                        ui.label(RichText::new(crate::tf!("{n} música(s) sem duração", n = missing)).size(13.).color(APP_COLOR));
                                        ui.add_space(4.);
                                    }
                                    for (name, notes) in rows {
                                        ui.label(RichText::new(name).font(bold(16.)).color(LIST_TEXT));
                                        ui.label(RichText::new(notes).size(14.).color(APP_COLOR));
                                        ui.add_space(6.);
                                    }
                                    if action(ui, tr("Fechar"), false) {
                                        self.desk.inspection = None;
                                    }
                                }
                            } else {
                                heading(ui, tr("Músicas"));
                                if action(ui, tr("Importar"), true) {
                                    self.panel = Some(Panel::Import)
                                }
                            }
                            if let Some(song) = self.current_song() {
                                let m = song::parse(&song.text).meta;
                                heading(ui, tr("Continuar"));
                                if song_row(ui, &m.title, &m.artist, m.tone(), song.favorite, false, None).clicked() {
                                    self.desk.mode = Mode::Read;
                                }
                                ui.add_space(6.);
                                ui.horizontal_wrapped(|ui| {
                                    if action(ui, tr("Ensaiar"), false) {
                                        self.desk.mode = Mode::Practice;
                                        self.auto.running = false;
                                        self.page = 0;
                                        self.desk.bars = 4;
                                    }
                                    if self.lib.revisions.iter().any(|r| r.uid == song.uid) && action(ui, tr("Versões"), false) {
                                        self.begin_edit(self.current);
                                    }
                                    if action(ui, tr("Abrir"), false) {
                                        self.desk.mode = Mode::Read;
                                    }
                                });
                            }
                            ui.add_space(14.);
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut self.desk.favorite, false, RichText::new(tr("Recentes")).font(bold(16.)));
                                ui.selectable_value(&mut self.desk.favorite, true, RichText::new(tr("Favoritos")).font(bold(16.)));
                            });
                            ui.add_space(4.);
                            let mut ids = Vec::new();
                            if self.desk.favorite {
                                ids.extend(self.lib.songs.iter().filter(|s| s.favorite).map(|s| s.id));
                            } else {
                                for h in self.lib.history.iter().rev() {
                                    if !ids.contains(&h.song) && self.lib.song(h.song).is_some() {
                                        ids.push(h.song)
                                    }
                                    if ids.len() == 6 {
                                        break;
                                    }
                                }
                                if ids.is_empty() {
                                    ids.extend(self.current);
                                }
                            }
                            if ids.is_empty() {
                                ui.label(tr("Sem favoritos"));
                            }
                            for id in ids {
                                let Some(s) = self.lib.song(id) else { continue };
                                let m = song::parse(&s.text).meta;
                                if song_row(ui, &m.title, &m.artist, m.tone(), s.favorite, false, None).clicked() {
                                    self.pause_set();
                                    self.open_song(id, now);
                                }
                            }
                            ui.add_space(14.);
                            self.dirty |= ui.checkbox(&mut self.lib.settings.start_in_song, tr("Abrir na última música")).changed();
                            ui.add_space(8.0);
                            if action(ui, tr("Manual"), false) {
                                self.open_manual();
                            }
                            ui.add_space(12.);
                        });
                    });
                });
            });
    }
    pub(super) fn live_controls(&mut self, ctx: &egui::Context, now: f64) {
        let practice = self.desk.mode == Mode::Practice;
        egui::TopBottomPanel::bottom("onstage")
            .frame(Frame::NONE.fill(MENUBAR_BG).inner_margin(Margin::symmetric(10, 14)))
            .show(ctx, |ui| {
                if !practice {
                    if self.active_set.is_some() && self.desk.show_start.is_none() {
                        self.desk.show_start = Some(now);
                        self.desk.song_start = Some(now);
                    }
                    if let Some(clock) = self.stage_clock(now) {
                        use chrono::Timelike;
                        let now_secs = chrono::Local::now().time().num_seconds_from_midnight();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(crate::tf!("Decorrido {t}", t = song::format_duration(clock.elapsed))).size(13.).color(DARK_LABEL));
                            ui.label(RichText::new("·").size(13.).color(DARK_LABEL));
                            let unknown_only = clock.remaining == 0 && clock.unknown > 0;
                            let left = if unknown_only {
                                crate::tf!("{n} música(s) sem duração", n = clock.unknown)
                            } else if clock.unknown > 0 {
                                crate::tf!("Restam {t} (+{n} sem duração)", t = song::format_duration(clock.remaining), n = clock.unknown)
                            } else {
                                crate::tf!("Restam {t}", t = song::format_duration(clock.remaining))
                            };
                            ui.label(RichText::new(left).size(13.).color(APP_COLOR));
                            ui.label(RichText::new("·").size(13.).color(DARK_LABEL));
                            let end = if unknown_only {
                                "—".to_string()
                            } else {
                                let end = crate::concert::hhmm(crate::concert::ends_at(now_secs, clock.remaining));
                                if clock.unknown > 0 { format!("~{end}") } else { end }
                            };
                            ui.label(RichText::new(crate::tf!("Fim previsto {t}", t = end)).size(13.).color(DARK_LABEL));
                            if let Some(planned) = self.active_set.and_then(|i| self.lib.sets.get(i)).and_then(|s| crate::concert::parse_hhmm(&s.start_time)) {
                                ui.label(RichText::new("·").size(13.).color(DARK_LABEL));
                                ui.label(RichText::new(crate::tf!("Início previsto {t}", t = crate::concert::hhmm(planned))).size(13.).color(DARK_LABEL));
                                ui.label(RichText::new("·").size(13.).color(DARK_LABEL));
                                let off = crate::concert::schedule_offset(planned, now_secs, clock.elapsed);
                                let (text, color) = if off == 0 {
                                    (tr("À hora").to_string(), DARK_LABEL)
                                } else if off < 0 {
                                    (crate::tf!("Adiantado {t}", t = crate::concert::format_span((-off) as u32)), Color32::from_rgb(0x8F, 0xE0, 0xA0))
                                } else {
                                    (crate::tf!("Atrasado {t}", t = crate::concert::format_span(off as u32)), Color32::from_rgb(0xFF, 0x9A, 0x50))
                                };
                                ui.label(RichText::new(text).size(13.).color(color));
                            }
                        });
                        ui.add_space(4.);
                    }
                }
                if practice {
                    ui.horizontal_wrapped(|ui| {
                        if action(ui, if self.metro.running { tr("Parar") } else { tr("Iniciar") }, true) {
                            self.toggle_metronome(now);
                            self.desk.looping = None;
                        }
                        for (label, step) in [("−5", -5.), ("+5", 5.)] {
                            if action(ui, label, false) {
                                self.metro.bpm = step_tempo(self.metro.bpm, step);
                                self.desk.looping = None;
                                self.restart_bar(now);
                            }
                            if step < 0. {
                                ui.label(RichText::new(format!("{:.0} BPM", self.metro.bpm)).font(bold(15.)));
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.desk.repeat, tr("Repetir secção"));
                        ui.add(
                            egui::DragValue::new(&mut self.desk.bars)
                                .range(1..=64)
                                .suffix(format!(" {}", tr("compassos"))),
                        );
                    });
                    if self.desk.repeat && self.metro.running {
                        let length = pass_length(self.desk.bars, self.metro.beats_per_bar, self.metro.bpm);
                        let pass = match rehearse(self.desk.looping, self.page, now, length) {
                            Loop::Begin(pass) => {
                                self.set_scroll = Some(0.);
                                self.restart_bar(now);
                                pass
                            }
                            Loop::Again(pass) => {
                                self.set_scroll = Some(0.);
                                pass
                            }
                            Loop::Playing(pass) => pass,
                        };
                        self.desk.looping = Some(pass);
                        ui.add(egui::ProgressBar::new(((now - pass.start) / length).clamp(0., 1.) as f32));
                    } else {
                        self.desk.looping = None;
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    let asking = self.desk.exit;
                    if asking {
                        if action(ui, tr("Cancelar"), false) {
                            self.desk.exit = false;
                        }
                        // Beyond the button that asked, with room for a tap that lands beside it: a double tap must not leave.
                        ui.add_space((self.desk.ask_end + 16. - ui.cursor().left()).max(0.));
                        if action(ui, tr("Sair"), true) {
                            if practice && self.metro.running {
                                self.toggle_metronome(now)
                            }
                            self.go_home();
                        }
                    } else {
                        if action(ui, if practice { tr("Fim") } else { tr("Em palco") }, false) {
                            self.desk.exit = true;
                        }
                        self.desk.ask_end = ui.min_rect().right();
                    }
                    // The page buttons never move: a tap meant for them must not leave either.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if action(ui, "›", true) {
                            self.desk.repeat = false;
                            self.turn_page(1, now);
                        }
                        if action(ui, "‹", false) {
                            self.desk.repeat = false;
                            self.turn_page(-1, now);
                        }
                        if let Some(s) = self.active_set.and_then(|i| self.lib.sets.get(i)).filter(|_| !asking) {
                            let label = format!("{} / {} · {}", (self.set_pos + 1).min(s.songs.len()), s.songs.len(), tr("Ir para"));
                            let resp = ui
                                .add(
                                    egui::Button::new(RichText::new(label).font(bold(15.)).color(MENUBAR_FG))
                                        .fill(SEGMENTED_TRACK)
                                        .corner_radius(12)
                                        .min_size(vec2(46., 42.)),
                                )
                                .on_hover_text(tr("Ir para outra música do alinhamento"));
                            if resp.clicked() {
                                self.open_jump();
                            }
                        }
                    });
                });
            });
    }
    pub(super) fn revisions(&mut self, ui: &mut Ui) {
        if let Some((_, uid, _)) = &self.editor_song {
            let versions = self.lib.revisions.iter().filter(|v| &v.uid == uid).collect::<Vec<_>>();
            if !versions.is_empty() && self.editor_song.as_ref().is_some_and(|(_, _, base)| base == &self.editor_text) {
                ui.collapsing(tr("Versões"), |ui| {
                    for v in versions {
                        let name = format!(
                            "{} · {}",
                            library::format_date_time(v.at),
                            v.text.lines().next().unwrap_or_default().chars().take(32).collect::<String>()
                        );
                        if ui.button(name).clicked() {
                            self.editor_text = v.text.clone();
                        }
                    }
                });
            }
        }
    }
}
