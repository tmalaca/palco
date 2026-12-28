//! The bars around the song: top bar and its menus, live bar and floating buttons.

use super::*;

impl PalcoApp {
    pub(super) fn menubar(&mut self, ctx: &egui::Context, now: f64) {
        let wide = safe_rect(ctx).width() >= WIDE;
        let mut bg = MENUBAR_BG;
        if let Some((beat, on)) = self.metro_state(now) {
            if on {
                let c = if beat == 0 { APP_COLOR } else { GRAY };
                bg = lerp_color(MENUBAR_BG, c, 0.4);
            }
        }
        egui::TopBottomPanel::top("menubar")
            .exact_height(MENUBAR_H)
            .frame(Frame::default().fill(bg))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let mut x = full.left() + 4.0;
                let home=Rect::from_min_size(pos2(x,full.top()),vec2(40.,MENUBAR_H));
                desk::mark(ui,home.shrink2(vec2(5.,6.)));
                if ui.interact(home, Id::new("home"), Sense::click()).on_hover_text(tr("Início")).clicked(){self.go_home();}
                x+=40.;
                // Leading: Songs (with its label), Share, Video, Playback, Pedals
                // room for the label in every language ("Songs", "Canciones"…)
                let label_w = ui.fonts(|f| f.layout_no_wrap(tr("Músicas").to_string(), bold(16.0), Color32::WHITE).size().x);
                let songs_w = label_w + 36.0;
                let r = Rect::from_min_size(pos2(x, full.top()), vec2(songs_w, MENUBAR_H));
                let resp = ui.interact(r, Id::new("mb_songs"), Sense::click());
                let col = if self.songs_open { APP_COLOR } else { MENUBAR_FG };
                let pill = r.shrink2(vec2(4.0, 9.0));
                ui.painter().rect_filled(pill, CornerRadius::same(12), SEGMENTED_TRACK);
                button_light(ui, pill, &resp, self.songs_open);
                bold_text(ui.painter(), pill.center(), Align2::CENTER_CENTER, tr("Músicas"), 16.0, col);
                if resp.clicked() {
                    self.songs_open = !self.songs_open;
                    self.panel = None;
                }
                x += songs_w + 4.0;
                // view mode (scroll / pages / stage / sheet): its icon shows the mode in use
                {
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    let resp = ui.interact(r, Id::new("mb_view"), Sense::click()).on_hover_text(tr("Modo de visualização"));
                    if self.view_menu == Some(Rect::NOTHING) {
                        self.view_menu = Some(r);
                    }
                    let open = self.view_menu.is_some();
                    button_light(ui, r.shrink2(vec2(3.0, 8.0)), &resp, open);
                    draw_icon(ui.painter(), self.view_icon(), r.center(), if open { APP_COLOR } else { MENUBAR_FG });
                    if resp.clicked() {
                        self.view_menu = if open { None } else { Some(r) };
                        self.zoom_menu = None;
                        self.panel = None;
                    }
                    x += 44.0;
                }
                // text size (magnifier): − / + and a slider, also pinch on the song
                {
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    let resp = ui.interact(r, Id::new("mb_zoom"), Sense::click()).on_hover_text(tr("Tamanho do texto"));
                    if self.zoom_menu == Some(Rect::NOTHING) {
                        self.zoom_menu = Some(r);
                    }
                    let open = self.zoom_menu.is_some();
                    button_light(ui, r.shrink2(vec2(3.0, 8.0)), &resp, open);
                    draw_icon(ui.painter(), Icon::Zoom, r.center(), if open { APP_COLOR } else { MENUBAR_FG });
                    if resp.clicked() {
                        self.zoom_menu = if open { None } else { Some(r) };
                        self.view_menu = None;
                        self.panel = None;
                    }
                    x += 44.0;
                }
                // the clock keeps its place, before the buttons that are also in Utilities
                let clock = |t: String, col: Color32| ui.painter().layout_no_wrap(t, FontId::proportional(if wide { 15.0 } else { 13.0 }), col);
                let hour = chrono::Local::now().format("%H:%M").to_string();
                let clock_w = if self.lib.settings.show_clock { clock(hour.clone(), MENUBAR_FG).size().x + 12.0 } else { 0.0 };
                let mut leading = vec![(Icon::Share, Panel::Share), (Icon::Playback, Panel::Playback)];
                if !wide { leading.remove(0); }
                if wide {
                    leading.insert(1, (Icon::Video, Panel::Video));
                }
                // on a phone Pedals stays in Utilities, leaving room for Style
                if wide || full.width() >= 480.0 {
                    leading.push((Icon::Pedals, Panel::Pedals));
                }
                for (icon, panel) in leading {
                    if x + 96.0 + clock_w > full.right() { break; }
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    self.menubar_button(ui, r, icon, panel);
                    x += 44.0;
                }
                // Trailing, right to left: Settings, Style, Annotations, Attachments, Organizer, Messages
                let mut trailing = vec![(Icon::Settings, Panel::Utilities), (Icon::Sliders, Panel::Style)];
                if self.current.is_some() {
                    trailing.push((Icon::Edit, Panel::Editor));
                }
                if wide {
                    trailing.push((Icon::Annotate, Panel::Annotations));
                    trailing.push((Icon::Attach, Panel::Attachments));
                }
                trailing.push((Icon::Star, Panel::Organizer));
                trailing.push((Icon::Message, Panel::Messages));
                let mut rx = full.right() - 4.0;
                for (icon, panel) in trailing {
                    if rx - 44.0 < x + clock_w && panel != Panel::Utilities {
                        break;
                    }
                    let r = Rect::from_min_size(pos2(rx - 44.0, full.top()), vec2(44.0, MENUBAR_H));
                    self.menubar_button(ui, r, icon, panel);
                    rx -= 44.0;
                }
                // Clock and battery at the right of the middle (OpenSong action bar)
                if self.lib.settings.show_clock {
                    if self.battery_at.is_none_or(|t| t.elapsed().as_secs() > 60) {
                        self.battery = crate::ime::battery();
                        self.battery_at = Some(std::time::Instant::now());
                    }
                    let col = if self.battery.is_some_and(|b| b <= 15) { Color32::from_rgb(0xFF, 0x70, 0x60) } else { MENUBAR_FG };
                    let clock = |t: String| ui.painter().layout_no_wrap(t, FontId::proportional(if wide { 15.0 } else { 13.0 }), col);
                    let full_text = self.battery.map(|b| clock(format!("{hour}  {b}%"))).filter(|g| g.size().x + 12.0 <= rx - x);
                    let g = full_text.unwrap_or_else(|| clock(hour));
                    let w = g.size().x;
                    ui.painter().galley(pos2(rx - 6.0 - w, full.center().y - g.size().y / 2.0), g, col);
                    rx -= w + 12.0;
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
                }
                // Middle: current song title when there is room
                // (centred on the whole bar, bold white, like the original)
                if rx - x > 140.0 {
                    if let Some(song) = self.current_song() {
                        let t = song::parse(&song.text).meta.title;
                        let mid = Rect::from_min_max(pos2(x + 8.0, full.top()), pos2(rx - 8.0, full.bottom()));
                        let size = if wide { 17.0 } else { 16.0 };
                        let tw = ui.painter().layout_no_wrap(t.clone(), bold(size), Color32::WHITE).size().x;
                        let cx = (full.center().x - tw / 2.0).clamp(mid.left(), (mid.right() - tw).max(mid.left()));
                        bold_text(&ui.painter().with_clip_rect(mid), pos2(cx, mid.center().y), Align2::LEFT_CENTER, &t, size, MENUBAR_FG);
                    }
                }
            });
    }

    /// Which view is in use: the sheet music of this song, one section at a time
    /// (stage), pages, or one long page that scrolls.
    pub(super) fn view_icon(&self) -> Icon {
        if self.current_song().map(|s| Self::has_sheet(&s)).unwrap_or(false) {
            Icon::ViewSheet
        } else if self.s().stage_mode {
            Icon::ViewStage
        } else if self.s().page_mode {
            Icon::ViewPages
        } else {
            Icon::ViewScroll
        }
    }

    /// The small menu under the view button: scroll, pages, stage and (for a song with a
    /// PDF or image) sheet music.
    pub(super) fn view_menu_popup(&mut self, ctx: &egui::Context) {
        let Some(btn) = self.view_menu else { return };
        let song = self.current_song();
        let has_sheet = song.as_ref().map(|s| s.files.iter().any(|f| matches!(f.kind, crate::sheet::FileKind::Pdf | crate::sheet::FileKind::Image))).unwrap_or(false);
        let current = self.view_icon();
        let mut choice = None;
        let area = egui::Area::new(Id::new("view_menu")).order(egui::Order::Foreground).fixed_pos(pos2(btn.left().min(safe_rect(ctx).right() - 360.0).max(safe_rect(ctx).left() + 4.0), btn.bottom() + 2.0)).show(ctx, |ui| {
            Frame::default().fill(RAISED_BG).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(6)).stroke(Stroke::new(1.0_f32, MENU_DARK_STROKE)).show(ui, |ui| {
                ui.set_width(340.0);
                ui.label(RichText::new(tr("Modo de visualização")).size(13.0).color(DARK_LABEL));
                let mut rows = vec![
                    (Icon::ViewScroll, tr("Rolar"), tr("A música numa página contínua")),
                    (Icon::ViewPages, tr("Páginas"), tr("Secções inteiras em páginas; deslize para virar")),
                    (Icon::ViewStage, tr("Palco"), tr("Uma secção de cada vez, em grande")),
                ];
                if has_sheet {
                    rows.push((Icon::ViewSheet, tr("Partitura"), tr("O PDF ou imagem desta música")));
                }
                for (icon, name, hint) in rows {
                    let (r, resp) = ui.allocate_exact_size(vec2(340.0, 52.0), Sense::click());
                    let sel = icon == current;
                    if sel || resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(10), if sel { LIST_SELECTED } else { Color32::from_white_alpha(12) });
                    }
                    let col = if sel { APP_COLOR } else { Color32::WHITE };
                    draw_icon(ui.painter(), icon, pos2(r.left() + 24.0, r.center().y), col);
                    ui.painter().text(pos2(r.left() + 50.0, r.center().y - 9.0), Align2::LEFT_CENTER, name, FontId::proportional(17.0), col);
                    ui.painter().text(pos2(r.left() + 50.0, r.center().y + 11.0), Align2::LEFT_CENTER, hint, FontId::proportional(13.0), DARK_LABEL);
                    if resp.clicked() {
                        choice = Some(icon);
                    }
                }
            });
        });
        anim::pop(ctx, area.response.layer_id, vec2(0.0, -8.0));
        if let Some(icon) = choice {
            let id = self.current;
            let sheet = |app: &mut Self, on: bool| {
                if let Some(s) = id.and_then(|id| app.lib.song_mut(id)) {
                    s.sheet = on;
                }
            };
            match icon {
                Icon::ViewSheet => sheet(self, true),
                other => {
                    sheet(self, false);
                    let st = &mut self.lib.settings;
                    st.stage_mode = other == Icon::ViewStage;
                    if other != Icon::ViewStage {
                        st.page_mode = other == Icon::ViewPages;
                    }
                }
            }
            self.page = 0;
            self.dirty = true;
            self.view_menu = None;
        } else if area.response.clicked_elsewhere() && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| btn.contains(p))) {
            self.view_menu = None;
        }
    }

    /// The small menu under the magnifier: text size − / + with a slider and
    /// back to 100 %. The same setting as Style ▸ Text ▸ size.
    pub(super) fn zoom_menu_popup(&mut self, ctx: &egui::Context) {
        let Some(btn) = self.zoom_menu else { return };
        // the open song's own size, else the general one
        let general = self.lib.settings.font_scale;
        let before = self.current_song().and_then(|s| s.zoom).unwrap_or(general);
        let mut scale = before;
        let area = egui::Area::new(Id::new("zoom_menu")).order(egui::Order::Foreground).fixed_pos(pos2(btn.left().min(safe_rect(ctx).right() - 320.0).max(safe_rect(ctx).left() + 4.0), btn.bottom() + 2.0)).show(ctx, |ui| {
            Frame::default().fill(RAISED_BG).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(10)).stroke(Stroke::new(1.0_f32, MENU_DARK_STROKE)).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(tr("Tamanho do texto")).size(13.0).color(DARK_LABEL));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let b = |t: &str| egui::Button::new(RichText::new(t).size(24.0).color(Color32::WHITE)).fill(SEGMENTED_TRACK).min_size(vec2(56.0, 44.0));
                    if ui.add(b("A−")).clicked() {
                        scale = ((scale * 10.0).round() / 10.0 - 0.1).max(0.6);
                    }
                    ui.add_sized(vec2(160.0, 44.0), egui::Label::new(RichText::new(format!("{:.0}%", scale * 100.0)).size(22.0).color(APP_COLOR)));
                    if ui.add(b("A+")).clicked() {
                        scale = ((scale * 10.0).round() / 10.0 + 0.1).min(2.0);
                    }
                });
                ui.add_space(4.0);
                ui.spacing_mut().slider_width = 284.0;
                ui.add(egui::Slider::new(&mut scale, 0.6..=2.0).show_value(false));
                ui.add_space(4.0);
                if ui.add(egui::Button::new(RichText::new(tr("Repor 100%")).size(15.0).color(Color32::WHITE)).fill(SEGMENTED_TRACK).min_size(vec2(300.0, 36.0))).clicked() {
                    scale = 1.0;
                }
                ui.label(RichText::new(tr("Fica guardado só para esta música. Também pode juntar ou afastar dois dedos sobre ela.")).size(12.0).color(DARK_LABEL));
            });
        });
        anim::pop(ctx, area.response.layer_id, vec2(0.0, -8.0));
        if scale != before {
            self.set_song_zoom(scale);
        }
        if area.response.clicked_elsewhere() && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| btn.contains(p))) {
            self.zoom_menu = None;
        }
    }

    /// Keep a text size for the open song (saved with it); the general size
    /// stays for the other songs. Back at the general size, the song follows it again.
    pub(super) fn set_song_zoom(&mut self, scale: f32) {
        let general = self.lib.settings.font_scale;
        let scale = scale.clamp(0.6, 2.0);
        if let Some(s) = self.current.and_then(|id| self.lib.song_mut(id)) {
            s.zoom = if (scale - general).abs() < 0.005 { None } else { Some(scale) };
            self.dirty = true;
        }
    }

    /// The same, a little at a time: a slow pinch counts too.
    pub(super) fn pinch_song_zoom(&mut self, scale: f32) {
        if let Some(s) = self.current.and_then(|id| self.lib.song_mut(id)) {
            s.zoom = Some(scale.clamp(0.6, 2.0));
            self.dirty = true;
        }
    }

    /// The middle of the page touched. On stage there is nothing more to hide.
    pub(super) fn toggle_full_screen(&mut self) {
        self.full_screen = !self.full_screen && !self.performance();
    }

    /// The × that leaves full screen. It goes away when nothing is touched for a while: it
    /// stands over the song's key.
    pub(super) fn full_screen_exit(&mut self, ctx: &egui::Context) {
        const SHOWN: f32 = 3.0;
        let still = ctx.input(|i| i.pointer.time_since_last_movement().min(i.pointer.time_since_last_click()));
        if !self.full_screen || still >= SHOWN {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(SHOWN - still));
        let screen = safe_rect(ctx);
        egui::Area::new(Id::new("fs_exit")).order(Order::Foreground).fixed_pos(pos2(screen.right() - 52.0, screen.top() + 8.0)).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 32.0), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::same(8), RAISED_BG);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "×", FontId::proportional(16.0), Color32::WHITE);
            if resp.clicked() {
                self.full_screen = false;
            }
        });
    }

    pub(super) fn menubar_button(&mut self, ui: &mut Ui, r: Rect, icon: Icon, panel: Panel) {
        let mut resp = ui.interact(r, Id::new(("mb", icon as u8)), Sense::click());
        if panel == Panel::Editor {
            resp = resp.on_hover_text(tr("Editar música"));
        }
        let active = self.panel == Some(panel);
        button_light(ui, r.shrink2(vec2(3.0, 8.0)), &resp, active);
        draw_icon(ui.painter(), icon, r.center(), if active { APP_COLOR } else { MENUBAR_FG });
        if resp.clicked() {
            if panel == Panel::Editor && !active {
                // with the open song's text
                self.begin_edit(self.current);
            } else {
                self.panel = if active { None } else { Some(panel) };
            }
            if safe_rect(ui.ctx()).width() < WIDE {
                self.songs_open = false;
            }
        }
    }

    // ------------------------------------------------------------ live bar

    pub(super) fn live_bar(&mut self, ctx: &egui::Context, now: f64) {
        egui::TopBottomPanel::bottom("livebar")
            .exact_height(LIVEBAR_H)
            .frame(Frame::default().fill(MENUBAR_BG))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.painter().line_segment([full.left_top(), full.right_top()], Stroke::new(1.0_f32, LIST_LINE));
                // left: previous / position / next
                let mut x = full.left() + 4.0;
                let prev = Rect::from_min_size(pos2(x, full.top()), vec2(40.0, LIVEBAR_H));
                if icon_text_button(ui, prev, "‹", 28.0, Id::new("lb_prev")).clicked() {
                    self.step_song(-1, now);
                }
                x += 40.0;
                match self.active_set.and_then(|i| self.lib.sets.get(i).map(|s| (i, s))) {
                    Some((si, set)) => {
                        // the set in use, by name, and the place in it; tap to see the set
                        let pos = format!("{}/{}", (self.set_pos + 1).min(set.songs.len()), set.songs.len());
                        let name = set.name.clone();
                        let pg = ui.painter().layout_no_wrap(pos, FontId::proportional(14.0), DARK_LABEL);
                        let max_w = (full.width() * 0.3).clamp(90.0, 260.0).min((full.width()-300.0).max(64.0));
                        // cut with "…" when it does not fit
                        let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), bold(14.0), APP_COLOR);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w - pg.size().x - 14.0);
                        let ng = ui.painter().layout_job(job);
                        let w = ng.size().x + pg.size().x + 14.0;
                        let r = Rect::from_min_size(pos2(x, full.top()), vec2(w, LIVEBAR_H));
                        let resp = ui.interact(r, Id::new("lb_set"), Sense::click()).on_hover_text(crate::tf!("Alinhamento em uso: {name}"));
                        if resp.hovered() {
                            ui.painter().rect_filled(r.shrink2(vec2(0.0, 6.0)), CornerRadius::same(6), Color32::from_white_alpha(14));
                        }
                        let cy = full.center().y;
                        let px = x + 4.0 + ng.size().x + 6.0;
                        ui.painter().galley(pos2(x + 4.0, cy - ng.size().y / 2.0), ng, APP_COLOR);
                        ui.painter().galley(pos2(px, cy - pg.size().y / 2.0), pg, DARK_LABEL);
                        if resp.clicked() {
                            self.songs_open = true;
                            self.songs_tab = 1;
                            self.set_view = Some(si);
                            self.panel = None;
                        }
                        x += w;
                    }
                    None => {
                        ui.painter().text(pos2(x + 22.0, full.center().y), Align2::CENTER_CENTER, tr("Bibl."), FontId::proportional(14.0), DARK_LABEL);
                        x += 44.0;
                    }
                }
                let next = Rect::from_min_size(pos2(x, full.top()), vec2(40.0, LIVEBAR_H));
                if icon_text_button(ui, next, "›", 28.0, Id::new("lb_next")).clicked() {
                    self.step_song(1, now);
                }
                x += 44.0;

                // right: next page or autoscroll, metronome and, with room, the band
                let wide = full.width() >= WIDE;
                let mut rx = full.right() - 6.0;
                for t in [Transport::Next, Transport::Metronome, Transport::Band] {
                    if t == Transport::Band && !wide {
                        continue;
                    }
                    let w = if t == Transport::Metronome && wide { 104.0 } else { 50.0 };
                    self.transport_button(ui, Rect::from_min_size(pos2(rx - w, full.top()), vec2(w, LIVEBAR_H)), t, now);
                    rx -= w;
                }
                rx -= 6.0;

                // next song of the set (SongbookPro "Next song (Compact)"); tap to go
                if self.s().show_next_song && rx - x > 300.0 {
                    let next = self.active_set.and_then(|i| self.lib.sets.get(i)).and_then(|set| {
                        let id = *set.songs.get(self.set_pos + 1)?;
                        let s = self.lib.song(id)?;
                        let m = song::parse(&s.text).meta;
                        let shift = set.keys.get(&id).copied().unwrap_or(s.transpose);
                        let key = m.key.as_deref().map(|k| song::transpose_key(k, shift, self.lib.settings.enharmonic));
                        Some(match key {
                            Some(k) => format!("{} ({k})", m.title),
                            None => m.title,
                        })
                    });
                    let text = match next {
                        Some(t) => crate::tf!("A seguir: {t}"),
                        None if self.active_set.is_some() => tr("Última música").to_string(),
                        None => String::new(),
                    };
                    if !text.is_empty() {
                        let w = ((rx - x) * 0.4).min(260.0);
                        let r = Rect::from_min_max(pos2(rx - w, full.top()), pos2(rx - 6.0, full.bottom()));
                        let g = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(14.0), DARK_LABEL);
                        let clip = ui.painter().with_clip_rect(r);
                        clip.galley(pos2((r.right() - g.size().x).max(r.left()), r.center().y - g.size().y / 2.0), g, DARK_LABEL);
                        if ui.interact(r, Id::new("lb_next_song"), Sense::click()).on_hover_text(text).clicked() {
                            self.step_song(1, now);
                        }
                        rx -= w;
                    }
                }

                // middle: section shortcuts
                let mid = Rect::from_min_max(pos2(x + 4.0, full.top() + 8.0), pos2(rx - 4.0, full.bottom() - 8.0));
                if mid.width() > 40.0 {
                    let mut child = ui.new_child(UiBuilder::new().max_rect(mid).layout(Layout::left_to_right(Align::Center)));
                    let paused = self.paused_set.filter(|_| self.active_set.is_none()).and_then(|(si, pos)| self.lib.sets.get(si).map(|s| (s.name.clone(), pos)));
                    let mut resume = false;
                    ScrollArea::horizontal().id_salt("lb_sections").show(&mut child, |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some((name, pos)) = &paused {
                            let b = egui::Button::new(RichText::new(crate::tf!("‹ Voltar a {name} (n.º {})", pos + 1)).size(13.0).color(Color32::BLACK))
                                .fill(APP_COLOR)
                                .min_size(vec2(44.0, 38.0));
                            resume = ui.add(b).clicked();
                        }
                        let secs = self.sections_y.clone();
                        for (i, (name, y, _)) in secs.iter().enumerate() {
                            let short = abbreviate_section(name);
                            let sel = self.selected_section == Some(i);
                            let b = egui::Button::new(RichText::new(short).font(bold(14.0)).color(if sel { Color32::BLACK } else { MENUBAR_FG }))
                                .fill(if sel { APP_COLOR } else { SEGMENTED_TRACK })
                                .min_size(vec2(44.0, 38.0));
                            if ui.add(b).on_hover_text(name).clicked() {
                                self.selected_section = Some(i);
                                if !self.s().stage_mode {
                                    self.present_follow_section(i, 0);
                                }
                                // page view: show the page this section is on
                                if let Some(p) = self.page_starts.iter().rposition(|s| *s <= *y) {
                                    self.page = p;
                                }
                                self.glide_to(*y - 8.0);
                                self.auto.running = false;
                            }
                        }
                    });
                    if resume {
                        self.resume_set(now);
                    }
                }
            });
    }

    // ------------------------------------------------------------ band, playback, metronome, next

    /// Without the bottom bar, its buttons float in a pill at the bottom right. The page
    /// keeps that strip free (`pill_visible`), so they never cover a word.
    pub(super) fn floating_buttons(&mut self, ctx: &egui::Context, now: f64) {
        if !self.pill_visible() || self.songs_open {
            return;
        }
        let screen = safe_rect(ctx);
        let pill = Rect::from_min_size(pos2(screen.right() - PILL_W - 14.0, screen.bottom() - PILL_H - 7.0), vec2(PILL_W, PILL_H));
        egui::Area::new(Id::new("fab")).order(Order::Middle).fixed_pos(pill.min).show(ctx, |ui| {
            ui.painter().rect_filled(pill, CornerRadius::same(PILL_H as u8 / 2), MENUBAR_BG);
            ui.painter().rect_stroke(pill, CornerRadius::same(PILL_H as u8 / 2), Stroke::new(1.0_f32, MENU_DARK_STROKE), egui::StrokeKind::Inside);
            let w = (PILL_W - 12.0) / 4.0;
            for (i, t) in [Transport::Band, Transport::Playback, Transport::Metronome, Transport::Next].into_iter().enumerate() {
                self.transport_button(ui, Rect::from_min_size(pos2(pill.left() + 6.0 + i as f32 * w, pill.top()), vec2(w, PILL_H)), t, now);
            }
        });
    }

    fn transport_button(&mut self, ui: &mut Ui, r: Rect, which: Transport, now: f64) {
        let resp = ui.interact(r, Id::new(("transport", which as u8)), Sense::click());
        let paged = self.page_mode_on();
        let (tip, active) = match which {
            Transport::Band => (tr("Ligar à banda"), self.conn.role != 0 || self.panel == Some(Panel::Band)),
            Transport::Playback => (tr("Faixas de acompanhamento"), self.panel == Some(Panel::Playback)),
            Transport::Metronome => (tr("Metrónomo"), self.metro.running),
            Transport::Next if self.s().stage_mode && paged => (tr("Secção seguinte"), false),
            Transport::Next if paged => (tr("Página seguinte"), false),
            Transport::Next => (tr("Rolagem automática"), self.auto.running),
        };
        button_light(ui, r.shrink2(vec2(2.0, 7.0)), &resp, active);
        let (p, c) = (ui.painter(), r.center());
        let col = if active { APP_COLOR } else { MENUBAR_FG };
        let st = Stroke::new(2.0_f32, col);
        match which {
            Transport::Band => {
                // radio waves
                p.circle_filled(pos2(c.x, c.y + 7.0), 2.4, col);
                for rad in [8.0_f32, 15.0] {
                    let arc = (0..=14).map(|t| {
                        let a = std::f32::consts::PI * (1.25 + 0.5 * t as f32 / 14.0);
                        pos2(c.x + rad * a.cos(), c.y + 7.0 + rad * a.sin())
                    });
                    p.add(Shape::line(arc.collect(), st));
                }
            }
            Transport::Playback => {
                p.add(Shape::convex_polygon(vec![pos2(c.x - 5.0, c.y - 8.0), pos2(c.x + 8.0, c.y), pos2(c.x - 5.0, c.y + 8.0)], col, Stroke::NONE));
            }
            Transport::Metronome => self.metronome_lamps(p, r, now),
            Transport::Next if paged => {
                p.add(Shape::line(vec![pos2(c.x - 4.0, c.y - 9.0), pos2(c.x + 5.0, c.y), pos2(c.x - 4.0, c.y + 9.0)], Stroke::new(2.4_f32, col)));
            }
            Transport::Next => {
                p.line_segment([pos2(c.x, c.y - 9.0), pos2(c.x, c.y + 8.0)], st);
                p.add(Shape::line(vec![pos2(c.x - 6.0, c.y + 2.0), pos2(c.x, c.y + 8.0), pos2(c.x + 6.0, c.y + 2.0)], st));
                if self.auto.running {
                    let done = self.auto.progress.clamp(0.0, 1.0);
                    let bar = Rect::from_min_size(pos2(c.x - 15.0, r.bottom() - 10.0), vec2(30.0, 3.0));
                    p.rect_filled(bar, CornerRadius::same(1), PRESSED);
                    p.rect_filled(Rect::from_min_size(bar.min, vec2(30.0 * done, 3.0)), CornerRadius::same(1), APP_COLOR);
                }
            }
        }
        if resp.on_hover_text(tip).clicked() {
            match which {
                Transport::Band => self.toggle_panel(Panel::Band),
                Transport::Playback => self.toggle_panel(Panel::Playback),
                Transport::Metronome => self.toggle_metronome(now),
                Transport::Next if paged => self.turn_page(1, now),
                Transport::Next if self.auto.running => self.auto.running = false,
                Transport::Next => self.start_autoscroll(now, 0.0),
            }
        }
    }

    fn toggle_panel(&mut self, panel: Panel) {
        self.panel = if self.panel == Some(panel) { None } else { Some(panel) };
    }

    /// The tempo under a lamp for every beat of the bar (one lamp when there is little room).
    fn metronome_lamps(&self, p: &egui::Painter, r: Rect, now: f64) {
        let beats = self.metro.beats_per_bar.max(1);
        let lamps = if r.width() > 90.0 && beats <= 8 { beats } else { 1 };
        let now_on = self.metro_phase(now);
        for i in 0..lamps {
            let c = pos2(r.center().x + (i as f32 - (lamps - 1) as f32 / 2.0) * 11.0, r.center().y - 9.0);
            let lit = match now_on {
                Some((beat, phase)) if lamps == 1 || beat == i => (1.0 - phase * 0.8) * if lamps == 1 && beat > 0 { 0.55 } else { 1.0 },
                _ => 0.0,
            };
            let rad = if i == 0 { 4.5 } else { 3.5 };
            p.circle_filled(c, rad * (1.0 + lit), APP_COLOR.gamma_multiply(lit * 0.3));
            p.circle_filled(c, rad, lerp_color(PRESSED, APP_COLOR, lit));
        }
        let col = if self.metro.running { MENUBAR_FG } else { DARK_LABEL };
        bold_text(p, pos2(r.center().x, r.center().y + 9.0), Align2::CENTER_CENTER, &format!("{:.0}", self.metro.bpm), 14.0, col);
    }

    /// The bottom bar (set position, section shortcuts) only shows while a
    /// set is being played or the user turned it on.
    pub(super) fn live_bar_visible(&self) -> bool {
        !self.full_screen && (self.active_set.is_some() || self.paused_set.is_some() || self.s().show_live_bar)
    }

    pub(super) fn pill_visible(&self) -> bool {
        !self.performance() && !self.full_screen && !self.live_bar_visible() && !self.drawing
    }
}

/// Narrower than this, the bottom bar may have no room for the next song.
pub(super) const NEXT_SONG_W: f32 = 860.0;

/// The pill of floating buttons.
pub(super) const PILL_W: f32 = 204.0;
pub(super) const PILL_H: f32 = 52.0;

#[derive(Clone, Copy, PartialEq)]
enum Transport {
    Band,
    Playback,
    Metronome,
    /// next page or section; on the scrolling page, start or stop autoscroll
    Next,
}
