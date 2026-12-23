//! The bars around the song: top bar and its menus, live bar and floating buttons.

use super::*;

impl PalcoApp {
    pub(super) fn menubar(&mut self, ctx: &egui::Context, now: f64) {
        let wide = safe_rect(ctx).width() >= WIDE;
        let mut bg = MENUBAR_BG;
        if let Some((beat, on)) = self.metro_state(now) {
            if on {
                let c = if beat == 0 { APP_COLOR } else { GRAY };
                bg = lerp_color(MENUBAR_BG, c, 0.55);
            }
        }
        egui::TopBottomPanel::top("menubar")
            .exact_height(MENUBAR_H)
            .frame(Frame::default().fill(bg))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let mut x = full.left() + 4.0;
                // Leading: Songs (with its label), Share, Video, Playback, Pedals
                // room for the label in every language ("Songs", "Canciones"…)
                let label_w = ui.fonts(|f| f.layout_no_wrap(tr("Músicas").to_string(), FontId::proportional(19.0), Color32::WHITE).size().x);
                let songs_w = (label_w + 40.0).max(100.0);
                let r = Rect::from_min_size(pos2(x, full.top()), vec2(songs_w, MENUBAR_H));
                let resp = ui.interact(r, Id::new("mb_songs"), Sense::click());
                let col = if self.songs_open { APP_COLOR } else { MENUBAR_FG };
                if resp.hovered() {
                    ui.painter().rect_filled(r.shrink(4.0), CornerRadius::same(6), Color32::from_white_alpha(14));
                }
                ui.painter().text(pos2(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, tr("Músicas"), FontId::proportional(19.0), col);
                if resp.clicked() {
                    self.songs_open = !self.songs_open;
                    self.panel = None;
                }
                x += songs_w - 16.0;
                // view mode (scroll / pages / stage / sheet): its icon shows the mode in use
                {
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    let resp = ui.interact(r, Id::new("mb_view"), Sense::click()).on_hover_text(tr("Modo de visualização"));
                    if self.view_menu == Some(Rect::NOTHING) {
                        self.view_menu = Some(r);
                    }
                    let open = self.view_menu.is_some();
                    if resp.hovered() || open {
                        ui.painter().rect_filled(r.shrink(5.0), CornerRadius::same(6), Color32::from_white_alpha(if open { 26 } else { 14 }));
                    }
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
                    if resp.hovered() || open {
                        ui.painter().rect_filled(r.shrink(5.0), CornerRadius::same(6), Color32::from_white_alpha(if open { 26 } else { 14 }));
                    }
                    draw_icon(ui.painter(), Icon::Zoom, r.center(), if open { APP_COLOR } else { MENUBAR_FG });
                    if resp.clicked() {
                        self.zoom_menu = if open { None } else { Some(r) };
                        self.view_menu = None;
                        self.panel = None;
                    }
                    x += 44.0;
                }
                let mut leading = vec![(Icon::Share, Panel::Share), (Icon::Playback, Panel::Playback)];
                if wide {
                    leading.insert(1, (Icon::Video, Panel::Video));
                }
                // on a phone Pedals stays in Utilities, leaving room for Style
                if wide || full.width() >= 480.0 {
                    leading.push((Icon::Pedals, Panel::Pedals));
                }
                for (icon, panel) in leading {
                    let r = Rect::from_min_size(pos2(x, full.top()), vec2(44.0, MENUBAR_H));
                    self.menubar_button(ui, r, icon, panel);
                    x += 44.0;
                }
                // Trailing, right to left: Settings, Style, Annotations, Attachments, Organizer, Messages
                let mut trailing = vec![(Icon::Settings, Panel::Utilities), (Icon::Sliders, Panel::Style)];
                if wide {
                    trailing.push((Icon::Annotate, Panel::Annotations));
                    trailing.push((Icon::Attach, Panel::Attachments));
                }
                trailing.push((Icon::Star, Panel::Organizer));
                trailing.push((Icon::Message, Panel::Messages));
                let mut rx = full.right() - 4.0;
                for (icon, panel) in trailing {
                    if rx - 44.0 < x {
                        break;
                    }
                    let r = Rect::from_min_size(pos2(rx - 44.0, full.top()), vec2(44.0, MENUBAR_H));
                    self.menubar_button(ui, r, icon, panel);
                    rx -= 44.0;
                }
                // Clock and battery at the right of the middle (OpenSong action bar)
                if self.lib.settings.show_clock && rx - x > 260.0 {
                    let now_t = chrono::Local::now();
                    if self.battery_at.is_none_or(|t| t.elapsed().as_secs() > 60) {
                        self.battery = crate::ime::battery();
                        self.battery_at = Some(std::time::Instant::now());
                    }
                    let mut t = now_t.format("%H:%M").to_string();
                    if let Some(b) = self.battery {
                        t += &format!("  {b}%");
                    }
                    let col = if self.battery.is_some_and(|b| b <= 15) { Color32::from_rgb(0xFF, 0x70, 0x60) } else { MENUBAR_FG };
                    let g = ui.painter().layout_no_wrap(t, FontId::proportional(15.0), col);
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
                        let size = if wide { 23.0 } else { 18.0 };
                        let tw = ui.painter().layout_no_wrap(t.clone(), FontId::proportional(size), Color32::WHITE).size().x;
                        let cx = (full.center().x - tw / 2.0).clamp(mid.left(), (mid.right() - tw).max(mid.left()));
                        bold_text(&ui.painter().with_clip_rect(mid), pos2(cx, mid.center().y), Align2::LEFT_CENTER, &t, size, Color32::WHITE);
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
            Frame::default().fill(Color32::from_rgb(0x24, 0x24, 0x24)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(6)).stroke(Stroke::new(1.0_f32, MENU_DARK_STROKE)).show(ui, |ui| {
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
                        ui.painter().rect_filled(r, CornerRadius::same(6), if sel { Color32::from_rgba_unmultiplied(0x2D, 0xC6, 0xB4, 40) } else { Color32::from_white_alpha(12) });
                    }
                    let col = if sel { APP_COLOR } else { Color32::WHITE };
                    draw_icon(ui.painter(), icon, pos2(r.left() + 24.0, r.center().y), col);
                    ui.painter().text(pos2(r.left() + 50.0, r.center().y - 9.0), Align2::LEFT_CENTER, name, FontId::proportional(17.0), col);
                    ui.painter().text(pos2(r.left() + 50.0, r.center().y + 11.0), Align2::LEFT_CENTER, hint, FontId::proportional(12.0), DARK_LABEL);
                    if resp.clicked() {
                        choice = Some(icon);
                    }
                }
            });
        });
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
            Frame::default().fill(Color32::from_rgb(0x24, 0x24, 0x24)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).stroke(Stroke::new(1.0_f32, MENU_DARK_STROKE)).show(ui, |ui| {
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

    pub(super) fn menubar_button(&mut self, ui: &mut Ui, r: Rect, icon: Icon, panel: Panel) {
        let resp = ui.interact(r, Id::new(("mb", icon as u8)), Sense::click());
        let active = self.panel == Some(panel);
        if resp.hovered() || active {
            ui.painter().rect_filled(r.shrink(5.0), CornerRadius::same(6), Color32::from_white_alpha(if active { 26 } else { 14 }));
        }
        draw_icon(ui.painter(), icon, r.center(), if active { APP_COLOR } else { MENUBAR_FG });
        if resp.clicked() {
            self.panel = if active { None } else { Some(panel) };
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
                ui.painter().line_segment([full.left_top(), full.right_top()], Stroke::new(1.0_f32, MENU_DARK_STROKE));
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
                        let ng = ui.painter().layout_no_wrap(name.clone(), FontId::proportional(14.0), APP_COLOR);
                        let max_w = (full.width() * 0.3).clamp(90.0, 260.0);
                        let w = (ng.size().x + 8.0 + pg.size().x + 12.0).clamp(44.0, max_w);
                        let r = Rect::from_min_size(pos2(x, full.top()), vec2(w, LIVEBAR_H));
                        let resp = ui.interact(r, Id::new("lb_set"), Sense::click()).on_hover_text(crate::tf!("Alinhamento em uso: {name}"));
                        if resp.hovered() {
                            ui.painter().rect_filled(r.shrink2(vec2(0.0, 6.0)), CornerRadius::same(6), Color32::from_white_alpha(14));
                        }
                        let name_room = (w - pg.size().x - 14.0).max(0.0);
                        let clip = ui.painter().with_clip_rect(Rect::from_min_size(pos2(x + 4.0, full.top()), vec2(name_room, LIVEBAR_H)));
                        let cy = full.center().y;
                        clip.galley(pos2(x + 4.0, cy - ng.size().y / 2.0), ng.clone(), APP_COLOR);
                        if ng.size().x > name_room {
                            // fade the cut end of a long name
                            let fade = Rect::from_min_max(pos2(x + 4.0 + name_room - 14.0, full.top()), pos2(x + 4.0 + name_room, full.bottom()));
                            ui.painter().rect_filled(fade, CornerRadius::ZERO, MENUBAR_BG.gamma_multiply(0.85));
                        }
                        let px = (x + 4.0 + ng.size().x.min(name_room) + 6.0).min(r.right() - pg.size().x - 4.0);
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

                // right: metronome and autoscroll
                let mut rx = full.right() - 6.0;
                let mr = Rect::from_min_size(pos2(rx - 46.0, full.top()), vec2(46.0, LIVEBAR_H));
                let mresp = ui.interact(mr, Id::new("lb_metro"), Sense::click());
                let (beat, on) = self.metro_state(now).unwrap_or((0, false));
                let dot = if on {
                    if beat == 0 {
                        APP_COLOR
                    } else {
                        GRAY
                    }
                } else {
                    Color32::from_rgb(0x55, 0x55, 0x55)
                };
                ui.painter().circle_filled(pos2(mr.center().x, mr.center().y - 6.0), 6.0, dot);
                ui.painter().text(
                    pos2(mr.center().x, mr.center().y + 10.0),
                    Align2::CENTER_CENTER,
                    format!("{:.0}", self.metro.bpm),
                    FontId::proportional(11.0),
                    if self.metro.running { Color32::WHITE } else { DARK_LABEL },
                );
                if mresp.clicked() {
                    self.toggle_metronome(now);
                }
                rx -= 50.0;
                let ar = Rect::from_min_size(pos2(rx - 46.0, full.top()), vec2(46.0, LIVEBAR_H));
                let aresp = ui.interact(ar, Id::new("lb_auto"), Sense::click());
                let ac = if self.auto.running { APP_COLOR } else { Color32::WHITE };
                let c = ar.center();
                ui.painter().line_segment([pos2(c.x, c.y - 11.0), pos2(c.x, c.y + 3.0)], Stroke::new(2.0_f32, ac));
                ui.painter().add(Shape::convex_polygon(vec![pos2(c.x - 6.0, c.y + 1.0), pos2(c.x + 6.0, c.y + 1.0), pos2(c.x, c.y + 9.0)], ac, Stroke::NONE));
                if self.auto.running && self.content_h > self.view_h {
                    let p = (self.scroll_offset / (self.content_h - self.view_h)).clamp(0.0, 1.0);
                    let bar = Rect::from_min_size(pos2(ar.left() + 8.0, ar.bottom() - 7.0), vec2(30.0, 3.0));
                    ui.painter().rect_filled(bar, CornerRadius::same(1), Color32::from_gray(70));
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(30.0 * p, 3.0)), CornerRadius::same(1), APP_COLOR);
                }
                if aresp.clicked() {
                    if self.auto.running {
                        self.auto.running = false;
                    } else {
                        self.start_autoscroll(now, 0.0);
                    }
                }
                rx -= 50.0;

                // next song of the set (SongbookPro "Next song (Compact)"); tap to go
                if self.s().show_next_song && rx - x > 420.0 {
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
                        let g = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(13.0), Color32::from_gray(190));
                        let clip = ui.painter().with_clip_rect(r);
                        clip.galley(pos2((r.right() - g.size().x).max(r.left()), r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                        if ui.interact(r, Id::new("lb_next_song"), Sense::click()).on_hover_text(text).clicked() {
                            self.step_song(1, now);
                        }
                        rx -= w;
                    }
                }

                // middle: section shortcuts
                let mid = Rect::from_min_max(pos2(x + 4.0, full.top() + 6.0), pos2(rx - 4.0, full.bottom() - 6.0));
                if mid.width() > 40.0 {
                    let mut child = ui.new_child(UiBuilder::new().max_rect(mid).layout(Layout::left_to_right(Align::Center)));
                    let paused = self.paused_set.filter(|_| self.active_set.is_none()).and_then(|(si, pos)| self.lib.sets.get(si).map(|s| (s.name.clone(), pos)));
                    let mut resume = false;
                    ScrollArea::horizontal().id_salt("lb_sections").show(&mut child, |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some((name, pos)) = &paused {
                            let b = egui::Button::new(RichText::new(crate::tf!("‹ Voltar a {name} (n.º {})", pos + 1)).size(13.0).color(Color32::BLACK))
                                .fill(APP_COLOR)
                                .min_size(vec2(34.0, 28.0));
                            resume = ui.add(b).clicked();
                        }
                        let secs = self.sections_y.clone();
                        for (i, (name, y, _)) in secs.iter().enumerate() {
                            let short = abbreviate_section(name);
                            let sel = self.selected_section == Some(i);
                            let b = egui::Button::new(RichText::new(short).size(13.0).color(if sel { Color32::BLACK } else { Color32::WHITE }))
                                .fill(if sel { APP_COLOR } else { SEGMENTED_TRACK })
                                .min_size(vec2(34.0, 28.0));
                            if ui.add(b).on_hover_text(name).clicked() {
                                self.selected_section = Some(i);
                                if !self.s().stage_mode {
                                    self.present_follow_section(i, 0);
                                }
                                // page view: show the page this section is on
                                if let Some(p) = self.page_starts.iter().rposition(|s| *s <= *y) {
                                    self.page = p;
                                }
                                self.set_scroll = Some((*y - 8.0).max(0.0));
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

    // ------------------------------------------------------------ floating buttons

    /// The four round buttons at the bottom right of the original's song
    /// view: connect, playback, metronome, autoscroll.
    pub(super) fn floating_buttons(&mut self, ctx: &egui::Context, now: f64) {
        if self.drawing || self.songs_open {
            return;
        }
        let screen = safe_rect(ctx);
        let wide = screen.width() >= WIDE;
        let d = if wide { 60.0 } else { 50.0 };
        let gap = if wide { 12.0 } else { 10.0 };
        let bottom = screen.bottom() - if self.live_bar_visible() { LIVEBAR_H } else { 0.0 } - 20.0;
        let right = screen.right() - 20.0;
        let origin = pos2(right - 2.0 * d - gap, bottom - 2.0 * d - gap);
        let (beat, on) = self.metro_state(now).unwrap_or((0, false));
        egui::Area::new(Id::new("fab")).order(Order::Middle).fixed_pos(origin).show(ctx, |ui| {
            let cells = [(0, 0, 0u8), (1, 0, 1), (0, 1, 2), (1, 1, 3)];
            for (cx, cy, which) in cells {
                let c = pos2(origin.x + d / 2.0 + cx as f32 * (d + gap), origin.y + d / 2.0 + cy as f32 * (d + gap));
                let r = Rect::from_center_size(c, vec2(d, d));
                let resp = ui.interact(r, Id::new(("fab", which)), Sense::click());
                let active = match which {
                    1 => self.panel == Some(Panel::Playback),
                    2 => self.metro.running,
                    3 => self.auto.running,
                    _ => self.panel == Some(Panel::Share),
                };
                let mut fill = if active { APP_COLOR } else { ROUND_BTN };
                if which == 2 && on {
                    fill = if beat == 0 { APP_COLOR } else { lerp_color(ROUND_BTN, APP_COLOR, 0.5) };
                }
                let alpha = if resp.hovered() { 245 } else { 215 };
                let fill = Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), alpha);
                let p = ui.painter();
                p.circle_filled(c, d / 2.0, fill);
                let fg = Color32::from_rgb(0xE6, 0xE6, 0xE6);
                let k = d / 60.0;
                match which {
                    0 => {
                        // connect (wifi waves)
                        p.circle_filled(pos2(c.x, c.y + 11.0 * k), 4.0 * k, fg);
                        for (i, rad) in [9.0_f32, 17.0, 25.0].iter().enumerate() {
                            if i == 0 {
                                continue;
                            }
                            let pts: Vec<egui::Pos2> = (0..=16)
                                .map(|t| {
                                    let a = std::f32::consts::PI * (1.25 + 0.5 * t as f32 / 16.0);
                                    pos2(c.x + rad * k * a.cos(), c.y + 11.0 * k + rad * k * a.sin())
                                })
                                .collect();
                            p.add(Shape::line(pts, Stroke::new(4.5 * k, fg)));
                        }
                    }
                    1 => {
                        let pts = vec![pos2(c.x - 7.0 * k, c.y - 13.0 * k), pos2(c.x + 12.0 * k, c.y), pos2(c.x - 7.0 * k, c.y + 13.0 * k)];
                        p.add(Shape::convex_polygon(pts, fg, Stroke::NONE));
                    }
                    2 => {
                        let st = Stroke::new(3.5 * k, fg);
                        let (t, bl, br) = (pos2(c.x, c.y - 16.0 * k), pos2(c.x - 13.0 * k, c.y + 14.0 * k), pos2(c.x + 13.0 * k, c.y + 14.0 * k));
                        p.line_segment([t, bl], st);
                        p.line_segment([t, br], st);
                        p.line_segment([bl, br], st);
                        p.line_segment([pos2(c.x - 3.0 * k, c.y + 9.0 * k), pos2(c.x + 10.0 * k, c.y - 10.0 * k)], st);
                    }
                    _ => {
                        let st = Stroke::new(6.0 * k, fg);
                        p.line_segment([pos2(c.x, c.y - 16.0 * k), pos2(c.x, c.y + 12.0 * k)], st);
                        p.line_segment([pos2(c.x - 13.0 * k, c.y), pos2(c.x, c.y + 14.0 * k)], st);
                        p.line_segment([pos2(c.x + 13.0 * k, c.y), pos2(c.x, c.y + 14.0 * k)], st);
                    }
                }
                let tip = [tr("Ligar à banda / partilhar"), tr("Faixas de acompanhamento"), tr("Metrónomo"), if self.s().stage_mode && !self.drawing { tr("Secção seguinte") } else if self.page_mode_on() { tr("Página seguinte") } else { tr("Rolagem automática") }][which as usize];
                if resp.on_hover_text(tip).clicked() {
                    match which {
                        0 => self.panel = if self.panel == Some(Panel::Share) { None } else { Some(Panel::Share) },
                        1 => self.panel = if self.panel == Some(Panel::Playback) { None } else { Some(Panel::Playback) },
                        2 => self.toggle_metronome(now),
                        _ if self.page_mode_on() => self.turn_page(1, now),
                        _ => {
                            if self.auto.running {
                                self.auto.running = false;
                            } else {
                                self.start_autoscroll(now, 0.0);
                            }
                        }
                    }
                }
            }
        });
    }

    /// The bottom bar (set position, section shortcuts) only shows while a
    /// set is being played or the user turned it on.
    pub(super) fn live_bar_visible(&self) -> bool {
        !self.full_screen && (self.active_set.is_some() || self.paused_set.is_some() || self.s().show_live_bar)
    }
}
