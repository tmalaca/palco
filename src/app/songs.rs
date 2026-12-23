//! The Songs menu: library, groups, sets and folders.

use super::*;

impl PalcoApp {
    pub(super) fn songs_menu(&mut self, ctx: &egui::Context, now: f64) {
        let screen = safe_rect(ctx);
        let wide = screen.width() >= WIDE;
        let rect = if wide {
            let w = (screen.width() - 16.0).min(860.0);
            let below = if self.live_bar_visible() { LIVEBAR_H } else { 0.0 };
            let h = (screen.height() - MENUBAR_H - below - 16.0).min(720.0);
            Rect::from_min_size(pos2(screen.left() + 8.0, screen.top() + MENUBAR_H + 8.0), vec2(w, h))
        } else {
            screen
        };
        // it comes in from the side of its button
        let t = crate::motion::enter(ctx, Id::new("songs_in"), 0, 0, crate::motion::PANEL).0;
        let rect = rect.translate(vec2((t - 1.0) * 16.0, 0.0));
        let mut close = false;
        let head_h = 60.0;
        let foot_h = if wide { 56.0 } else { 0.0 };
        egui::Area::new(Id::new("songs_menu")).order(Order::Foreground).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(rect);
            ui.set_opacity(t);
            let cr = if wide { 18 } else { 0 };
            ui.painter().rect_filled(rect, CornerRadius::same(cr), MENU_DARK_BG);
            if wide {
                ui.painter().rect_stroke(rect, CornerRadius::same(cr), Stroke::new(1.0_f32, MENU_DARK_STROKE), egui::StrokeKind::Outside);
            }
            let (left, right) = if wide {
                let half = (rect.width() / 2.0).round();
                (Some(Rect::from_min_size(rect.min, vec2(half, rect.height()))), Rect::from_min_max(pos2(rect.left() + half, rect.top()), rect.max))
            } else {
                (None, rect)
            };

            // ---- left pane: Browse (collections and sets)
            if let Some(l) = left {
                let hr = Rect::from_min_size(l.min, vec2(l.width(), head_h));
                ui.painter().rect_filled(hr, CornerRadius { nw: cr, ne: 0, sw: 0, se: 0 }, PANE_HEADER_BG);
                ui.painter().text(pos2(hr.left() + 18.0, hr.center().y), Align2::LEFT_CENTER, tr("Explorar"), crate::theme::title(23.0), MENUBAR_FG);
                let fr = Rect::from_min_max(pos2(l.left(), l.bottom() - foot_h), l.max);
                ui.painter().rect_filled(fr, CornerRadius { nw: 0, ne: 0, sw: cr, se: 0 }, PANE_HEADER_BG);
                let gear = Rect::from_min_size(fr.min, vec2(56.0, foot_h));
                if ui.interact(gear, Id::new("browse_gear"), Sense::click()).clicked() {
                    self.panel = Some(Panel::Utilities);
                }
                draw_icon(ui.painter(), Icon::Settings, gear.center(), Color32::WHITE);
                let mid = Rect::from_min_max(pos2(fr.left() + 60.0, fr.top()), pos2(fr.right() - 60.0, fr.bottom()));
                if text_button(ui, mid, tr("Gerir biblioteca"), Color32::WHITE, Id::new("browse_manage")).clicked() {
                    self.panel = Some(Panel::Restore);
                }
                let imp = Rect::from_min_size(pos2(fr.right() - 56.0, fr.top()), vec2(56.0, foot_h));
                draw_import(ui.painter(), imp.center(), Color32::WHITE);
                if ui.interact(imp, Id::new("browse_import"), Sense::click()).on_hover_text(tr("Importar")).clicked() {
                    self.panel = Some(Panel::Import);
                    self.import_text.clear();
                }
                let body = Rect::from_min_max(pos2(l.left(), hr.bottom()), pos2(l.right(), fr.top()));
                ui.painter().rect_filled(body, CornerRadius::ZERO, LIST_ROW);
                let mut child = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
                child.set_clip_rect(body);
                child.spacing_mut().item_spacing.y = 0.0;
                let total = self.lib.songs.len();
                let favs = self.lib.songs.iter().filter(|s| s.favorite).count();
                let mut pick: Option<(usize, Option<usize>)> = None;
                let mut recent = false;
                let mut random = false;
                ScrollArea::vertical().id_salt("browse").auto_shrink([false, false]).show(&mut child, |ui| {
                    list_header(ui, tr("Coleções"));
                    if browse_row(ui, tr("Todas as músicas"), Some(total), self.songs_tab == 0).clicked() {
                        pick = Some((0, None));
                    }
                    if browse_row(ui, tr("Favoritas"), Some(favs), self.songs_tab == 2).clicked() {
                        pick = Some((2, None));
                    }
                    if browse_row(ui, tr("Recentes"), None, self.lib_filter == Some(LibFilter::Recent)).clicked() {
                        recent = true;
                    }
                    if browse_row(ui, tr("Etiquetas, estrelas, artistas, tons"), None, self.songs_tab == 4).clicked() {
                        pick = Some((4, None));
                    }
                    list_header(ui, tr("Pastas (bandas)"));
                    for i in self.lib.set_order(true) {
                        let set = &self.lib.sets[i];
                        let sel = self.set_view == Some(i);
                        if browse_row(ui, &set.name, Some(set.songs.len()), sel).clicked() {
                            pick = Some((3, Some(i)));
                        }
                    }
                    if browse_row(ui, tr("+ Nova pasta"), None, self.songs_tab == 3 && self.set_view.is_none()).clicked() {
                        pick = Some((3, None));
                    }
                    list_header(ui, tr("Alinhamentos"));
                    for i in self.lib.set_order(false) {
                        let set = &self.lib.sets[i];
                        if set.parent.is_some() {
                            continue;
                        }
                        let sel = self.set_view == Some(i);
                        if browse_row(ui, &set.name, Some(set.songs.len()), sel).clicked() {
                            pick = Some((1, Some(i)));
                        }
                    }
                    if browse_row(ui, tr("Todos os alinhamentos"), None, self.songs_tab == 1 && self.set_view.is_none()).clicked() {
                        pick = Some((1, None));
                    }
                    list_header(ui, tr("Ferramentas"));
                    if browse_row(ui, tr("Histórico de atuações"), None, false).clicked() {
                        self.panel = Some(Panel::History);
                    }
                    if browse_row(ui, tr("Reciclagem"), Some(self.lib.trash.len()), false).clicked() {
                        self.panel = Some(Panel::Trash);
                    }
                    if browse_row(ui, tr("Importar da internet"), None, false).clicked() {
                        self.panel = Some(Panel::WebImport);
                    }
                    if browse_row(ui, tr("Mais tocadas (relatório CCLI)"), None, false).clicked() {
                        self.panel = Some(Panel::Usage);
                    }
                    if browse_row(ui, tr("Procurar e substituir"), None, false).clicked() {
                        self.panel = Some(Panel::Replace);
                    }
                    if browse_row(ui, tr("Música ao calhas"), None, false).clicked() {
                        random = true;
                    }
                });
                if recent {
                    pick = Some((0, None));
                }
                if random {
                    self.random_song(now);
                }
                if let Some((tab, view)) = pick {
                    self.songs_tab = tab;
                    self.set_view = view;
                    self.set_pick = false;
                    self.set_search.clear();
                    self.lib_filter = if recent { Some(LibFilter::Recent) } else { None };
                }
                ui.painter().line_segment([pos2(l.right() - 1.0, l.top()), pos2(l.right() - 1.0, l.bottom())], Stroke::new(1.0_f32, MENU_DARK_STROKE));
            }

            // ---- right pane (whole sheet on a phone)
            let hr = Rect::from_min_size(right.min, vec2(right.width(), head_h));
            ui.painter().rect_filled(hr, CornerRadius { nw: if wide { 0 } else { cr }, ne: cr, sw: 0, se: 0 }, PANE_HEADER_BG);
            let title = match (self.songs_tab, self.set_view) {
                (1 | 3, Some(i)) => self.lib.sets.get(i).map(|s| s.name.clone()).unwrap_or_default(),
                (1, None) => tr("Alinhamentos").to_string(),
                (3, None) => tr("Pastas").to_string(),
                (2, _) => tr("Favoritas").to_string(),
                (4, _) => tr("Grupos").to_string(),
                (0, _) if self.lib_filter.is_some() => self.lib_filter.as_ref().map(|f| f.title()).unwrap_or_default(),
                _ => if wide { tr("Todas as músicas").to_string() } else { tr("Músicas").to_string() },
            };
            let tx = hr.left() + if wide { 18.0 } else { 16.0 };
            let tclip = Rect::from_min_max(pos2(tx, hr.top()), pos2(hr.right() - if wide { 90.0 } else { 140.0 }, hr.bottom()));
            ui.painter().with_clip_rect(tclip).text(pos2(tx, hr.center().y), Align2::LEFT_CENTER, &title, crate::theme::title(if wide { 23.0 } else { 28.0 }), MENUBAR_FG);
            let done = Rect::from_min_size(pos2(hr.right() - 84.0, hr.top()), vec2(80.0, head_h));
            if text_button(ui, done, "OK", APP_COLOR, Id::new("songs_done")).clicked() {
                close = true;
            }
            if !wide {
                let addr = Rect::from_min_size(pos2(hr.right() - 134.0, hr.top()), vec2(50.0, head_h));
                if icon_text_button(ui, addr, "+", 28.0, Id::new("songs_add")).clicked() {
                    self.panel = Some(Panel::Import);
                    self.import_text.clear();
                    close = true;
                }
            }
            let fr = Rect::from_min_max(pos2(right.left(), right.bottom() - foot_h), right.max);
            if wide {
                ui.painter().rect_filled(fr, CornerRadius { nw: 0, ne: 0, sw: 0, se: cr }, PANE_HEADER_BG);
                let count = match (self.songs_tab, self.set_view) {
                    (1 | 3, Some(i)) => self.lib.sets.get(i).map(|s| s.songs.len()).unwrap_or(0),
                    (1, None) => self.lib.sets.iter().filter(|s| !s.folder).count(),
                    (3, None) => self.lib.sets.iter().filter(|s| s.folder).count(),
                    (2, _) => self.lib.songs.iter().filter(|s| s.favorite).count(),
                    (4, _) => self.lib.groups().artists.len(),
                    _ => self.lib.songs.len(),
                };
                let what = match (self.songs_tab, self.set_view) {
                    (1, None) => tr("alinhamentos"),
                    (3, None) => tr("pastas"),
                    (4, _) => tr("artistas"),
                    _ => tr("músicas"),
                };
                ui.painter().text(fr.center(), Align2::CENTER_CENTER, format!("{count} {what}"), FontId::proportional(16.0), Color32::WHITE);
                let add = Rect::from_min_size(pos2(fr.right() - 56.0, fr.top()), vec2(56.0, foot_h));
                if icon_text_button(ui, add, "+", 28.0, Id::new("songs_add")).on_hover_text(tr("Nova música")).clicked() {
                    self.panel = Some(Panel::Import);
                    self.import_text.clear();
                }
            }
            let body = Rect::from_min_max(pos2(right.left(), hr.bottom()), pos2(right.right(), fr.top()));
            let mut child = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
            child.set_clip_rect(body);
            let ui = &mut child;
            if !wide {
                ui.add_space(8.0);
                // tabs: Todas, Favoritas, Pastas, Alinhamentos, Grupos
                let mut tab = match self.songs_tab {
                    1 => 3,
                    2 => 1,
                    3 => 2,
                    4 => 4,
                    _ => 0,
                };
                let inner = body.shrink2(vec2(12.0, 0.0)).translate(vec2(0.0, 4.0));
                let mut seg = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
                segmented(&mut seg, &[tr("Todas"), tr("Favor."), tr("Pastas"), tr("Alinh."), tr("Grupos")], &mut tab, inner.width());
                let used = seg.min_rect().height();
                ui.add_space(used + 6.0);
                let t = [0, 2, 3, 1, 4][tab.min(4)];
                if t != self.songs_tab {
                    self.songs_tab = t;
                    self.set_view = None;
                    self.lib_filter = None;
                }
            }
            if self.songs_tab == 1 || self.songs_tab == 3 {
                ui.add_space(8.0);
                let r = ui.available_rect_before_wrap().shrink2(vec2(10.0, 0.0));
                let mut inner = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
                let folders = self.songs_tab == 3;
                self.sets_list(&mut inner, now, wide, &mut close, folders);
            } else if self.songs_tab == 4 {
                self.groups_list(ui);
            } else {
                let fav_only = self.songs_tab == 2;
                self.library_list(ui, now, wide, &mut close, fav_only);
            }
        });
        if close {
            self.songs_open = false;
        }
    }

    /// Library grouped by artist, key, tag and stars; a tap shows only
    /// those songs (MobileSheets library tabs, SongbookPro tags).
    pub(super) fn groups_list(&mut self, ui: &mut Ui) {
        let g = self.lib.groups();
        let mut pick: Option<LibFilter> = None;
        ui.add_space(8.0);
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;
        let empty = |ui: &mut Ui, msg: &str| {
            Frame::NONE.inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| ui.label(RichText::new(msg).color(LIST_SUB)));
        };
        ScrollArea::vertical().id_salt("groups").auto_shrink([false, false]).show(ui, |ui| {
            list_header(ui, tr("Etiquetas"));
            for (t, n) in &g.tags {
                if browse_row(ui, t, Some(*n), false).clicked() {
                    pick = Some(LibFilter::Tag(t.clone()));
                }
            }
            if g.untagged > 0 && browse_row(ui, tr("Sem etiquetas"), Some(g.untagged), false).clicked() {
                pick = Some(LibFilter::NoTags);
            }
            if g.tags.is_empty() {
                empty(ui, tr("Dê etiquetas às músicas no botão da estrela (ex.: Louvor, Casamento, Lenta)."));
            }
            list_header(ui, tr("Classificação"));
            for n in (1..=5u8).rev() {
                if g.stars[n as usize] > 0 && browse_row(ui, &crate::tf!("{} ou mais", "★".repeat(n as usize)), Some(g.stars[n as usize]), false).clicked() {
                    pick = Some(LibFilter::Stars(n));
                }
            }
            if g.stars[1] == 0 {
                empty(ui, tr("Ainda nenhuma música tem estrelas."));
            }
            list_header(ui, tr("Artistas"));
            for (a, n) in &g.artists {
                if browse_row(ui, a, Some(*n), false).clicked() {
                    pick = Some(LibFilter::Artist(a.clone()));
                }
            }
            if g.artists.is_empty() {
                empty(ui, tr("Nenhuma música tem artista."));
            }
            list_header(ui, tr("Tons"));
            for (k, n) in &g.keys {
                if browse_row(ui, &crate::tf!("Tom de {k}"), Some(*n), false).clicked() {
                    pick = Some(LibFilter::Key(k.clone()));
                }
            }
            if g.keys.is_empty() {
                empty(ui, tr("Nenhuma música tem tom."));
            }
            ui.add_space(20.0);
        });
        if let Some(f) = pick {
            self.lib_filter = Some(f);
            self.songs_tab = 0;
            self.search.clear();
        }
    }

    /// Songs that pass the current group filter, in list order.
    pub(super) fn filtered_ids(&self, filter: &Option<LibFilter>, items: Vec<(u64, Meta, bool)>) -> Vec<(u64, Meta, bool)> {
        let rating = |id: u64| self.lib.song(id).map(|s| s.rating).unwrap_or(0);
        let recent: Vec<u64> = {
            let mut v = Vec::new();
            for h in self.lib.history.iter().rev() {
                if !v.contains(&h.song) {
                    v.push(h.song);
                }
                if v.len() >= 30 {
                    break;
                }
            }
            v
        };
        let mut out: Vec<(u64, Meta, bool)> = items
            .into_iter()
            .filter(|(id, m, _)| match filter {
                Some(LibFilter::Artist(a)) => m.artist.trim().to_lowercase() == a.to_lowercase(),
                Some(LibFilter::Key(k)) => m.key.as_deref().map(str::trim) == Some(k.as_str()),
                Some(LibFilter::Tag(t)) => m.tags.iter().any(|x| x.eq_ignore_ascii_case(t)),
                Some(LibFilter::NoTags) => m.tags.is_empty(),
                Some(LibFilter::Stars(n)) => rating(*id) >= *n,
                Some(LibFilter::Recent) => recent.contains(id),
                None => true,
            })
            .collect();
        if matches!(filter, Some(LibFilter::Recent)) {
            out.sort_by_key(|(id, _, _)| recent.iter().position(|x| x == id).unwrap_or(usize::MAX));
        }
        out
    }

    pub(super) fn library_list(&mut self, ui: &mut Ui, now: f64, wide: bool, close: &mut bool, fav_only: bool) {
        ui.add_space(8.0);
        if let Some(f) = self.lib_filter.clone() {
            let what = f.label();
            let mut back = false;
            let mut make_set = false;
            Frame::NONE.inner_margin(Margin::symmetric(10, 0)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    back = ui.button(tr("‹ Grupos")).clicked();
                    ui.label(RichText::new(what).color(DARK_LABEL));
                    if ui.button(tr("× Ver todas")).clicked() {
                        self.lib_filter = None;
                    }
                    // MobileSheets "Create Setlist from Songs"
                    make_set = ui.button(tr("+ Alinhamento com estas")).clicked();
                });
            });
            if back {
                self.lib_filter = None;
                self.songs_tab = 4;
                return;
            }
            if make_set {
                let ids: Vec<u64> = self.filtered_ids(&Some(f.clone()), self.sorted_ids()).into_iter().map(|x| x.0).collect();
                let mut set = SongSet::new(f.title());
                set.songs = ids;
                self.lib.sets.push(set);
                self.songs_tab = 1;
                self.set_view = Some(self.lib.sets.len() - 1);
                self.lib_filter = None;
                self.dirty = true;
                self.toast(tr("Alinhamento criado — arraste para mudar a ordem"), now);
                return;
            }
            ui.add_space(6.0);
        }
        let filter = self.lib_filter.clone();
        let sr = ui.available_rect_before_wrap().shrink2(vec2(10.0, 0.0));
        let mut sui = ui.new_child(UiBuilder::new().max_rect(sr).layout(Layout::top_down(Align::Min)));
        search_field(&mut sui, &mut self.search, tr("Título, letra, [Am], #G…"));
        sui.label(RichText::new(setpick::more_options_hint()).size(12.0).color(DARK_LABEL));
        let sh = sui.min_rect().height();
        ui.add_space(sh + 8.0);
        let q = self.search.trim().to_lowercase();
        let matches: std::collections::HashSet<_> = self.lib.songs.iter().filter(|s| crate::concert::matches_song(&s.text, &q)).map(|s|s.id).collect();
        let items: Vec<_> = self.filtered_ids(&filter,self.sorted_ids()).into_iter()
            .filter(|(id,_,fav)| (!fav_only || *fav) && matches.contains(id)).collect();
        let list_bg = ui.available_rect_before_wrap();
        ui.painter().rect_filled(list_bg, CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;
        let show_index = items.len() >= self.s().min_rows_for_index && self.s().sort_by == SortBy::Title;
        let mut open: Option<u64> = None;
        let mut action: Option<(u64, u8, usize)> = None;
        let set_names: Vec<(String, bool)> = self.lib.sets.iter().map(|s| (s.name.clone(), s.folder)).collect();
        ScrollArea::vertical().id_salt("lib_list").auto_shrink([false, false]).show(ui, |ui| {
            let mut last_letter = None;
            for (id, m, fav) in &items {
                if show_index {
                    let l = self.lib.sort_title(&m.title).chars().next().map(|c| c.to_uppercase().next().unwrap_or(c));
                    if l != last_letter {
                        last_letter = l;
                        list_header(ui, &l.map(|c| c.to_string()).unwrap_or_default());
                    }
                }
                let sel = self.current == Some(*id);
                let resp = song_row(ui, &m.title, &m.artist, m.key.as_deref(), *fav, sel, None);
                if resp.clicked() {
                    open = Some(*id);
                }
                resp.context_menu(|ui| {
                    if ui.button(tr("Editar")).clicked() {
                        action = Some((*id, 0, 0));
                        ui.close_menu();
                    }
                    if ui.button(if *fav { tr("Remover dos favoritos") } else { tr("Adicionar aos favoritos") }).clicked() {
                        action = Some((*id, 1, 0));
                        ui.close_menu();
                    }
                    for (label, want_folder) in [(tr("Adicionar à pasta"), true), (tr("Adicionar ao alinhamento"), false)] {
                        ui.menu_button(label, |ui| {
                            let mut any = false;
                            for (si, (name, folder)) in set_names.iter().enumerate() {
                                if *folder == want_folder {
                                    any = true;
                                    if ui.button(name).clicked() {
                                        action = Some((*id, 2, si));
                                        ui.close_menu();
                                    }
                                }
                            }
                            if !any {
                                ui.label(if want_folder { tr("Ainda não há pastas") } else { tr("Ainda não há alinhamentos") });
                            }
                        });
                    }
                    if ui.button(tr("Duplicar")).clicked() {
                        action = Some((*id, 4, 0));
                        ui.close_menu();
                    }
                    if ui.button(RichText::new(tr("Apagar")).color(Color32::from_rgb(0xFF, 0x5A, 0x50))).clicked() {
                        action = Some((*id, 3, 0));
                        ui.close_menu();
                    }
                });
            }
            if items.is_empty() {
                ui.add_space(30.0);
                let msg = if fav_only { tr("Ainda não há favoritas") } else { tr("Sem resultados") };
                ui.vertical_centered(|ui| ui.label(RichText::new(msg).color(LIST_SUB)));
            }
            ui.add_space(14.0);
            Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| {
                ui.label(RichText::new(tr("Toque sem largar (ou clique com o botão direito) numa música para editar, marcar como favorita, pôr numa pasta ou alinhamento, ou apagar.")).size(12.0).color(LIST_SUB));
            });
            ui.add_space(20.0);
        });
        if let Some(id) = open {
            self.pause_set();
            self.open_song(id, now);
            if !wide {
                *close = true;
            }
        }
        if let Some((id, a, si)) = action {
            match a {
                0 => {
                    self.begin_edit(Some(id));
                    *close = !wide;
                }
                1 => {
                    if let Some(s) = self.lib.song_mut(id) {
                        s.favorite = !s.favorite;
                    }
                    self.dirty = true;
                }
                2 => {
                    if let Some(set) = self.lib.sets.get_mut(si) {
                        if set.folder && set.songs.contains(&id) {
                            let n = set.name.clone();
                            self.toast(crate::tf!("Já está em \"{n}\""), now);
                            return;
                        }
                        set.songs.push(id);
                        let n = set.name.clone();
                        self.dirty = true;
                        self.toast(crate::tf!("Adicionada a \"{n}\""), now);
                    }
                }
                4 => {
                    if self.lib.duplicate_song(id).is_some() {
                        self.dirty = true;
                        self.toast(tr("Cópia criada"), now);
                    }
                }
                _ => self.panel = Some(Panel::ConfirmDelete(id)),
            }
        }
    }

    /// Sets (folders = false) or folders (true): the list, or one of them open.
    pub(super) fn sets_list(&mut self, ui: &mut Ui, now: f64, wide: bool, close: &mut bool, folders: bool) {
        if let Some(si) = self.set_view {
            if si >= self.lib.sets.len() {
                self.set_view = None;
                return;
            }
            self.set_detail(ui, si, now, wide, close);
            return;
        }
        ui.horizontal(|ui| {
            let hint = if folders { tr("Nova pasta (ex.: nome da banda)") } else { tr("Nome do novo alinhamento") };
            ui.add(egui::TextEdit::singleline(&mut self.new_set_name).margin(FIELD_MARGIN).hint_text(hint).desired_width(ui.available_width() - 80.0));
            if ui.button(tr("Criar")).clicked() {
                let n = self.lib.sets.iter().filter(|s| s.folder == folders).count() + 1;
                let name = if self.new_set_name.trim().is_empty() {
                    if folders { crate::tf!("Pasta {n}") } else { crate::tf!("Alinhamento {n}") }
                } else {
                    self.new_set_name.trim().to_string()
                };
                self.lib.sets.push(if folders { SongSet::new_folder(name) } else { SongSet::new(name) });
                self.set_view = Some(self.lib.sets.len() - 1);
                self.set_pick = folders;
                self.set_search.clear();
                self.new_set_name.clear();
                self.dirty = true;
            }
        });
        ui.add_space(4.0);
        let mut view = None;
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical().id_salt(if folders { "folders" } else { "sets" }).auto_shrink([false, false]).show(ui, |ui| {
            let mut any = false;
            for i in self.lib.set_order(folders) {
                let set = &self.lib.sets[i];
                any = true;
                let active = self.active_set == Some(i);
                let (secs, _) = self.lib.set_duration(i);
                let mut sub = String::new();
                if set.pinned {
                    sub += tr("Fixado · ");
                }
                if !set.date.trim().is_empty() {
                    sub += &format!("{} · ", set.date.trim());
                }
                if let Some(p) = &set.parent {
                    sub += &format!("{p} · ");
                }
                sub += &crate::tf!("{} músicas", set.songs.len());
                if secs > 0 {
                    sub += &format!(" · {}", song::format_duration(secs));
                }
                if song_row(ui, &set.name, &sub, None, false, active, None).clicked() {
                    view = Some(i);
                }
            }
            if !any {
                ui.add_space(20.0);
                let msg = if folders {
                    tr("Ainda não há pastas. Crie uma por banda: junte as músicas dela pela ordem que quiser e toque-as logo como alinhamento.")
                } else {
                    tr("Ainda não há alinhamentos.")
                };
                Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| ui.label(RichText::new(msg).color(LIST_SUB)));
            }
        });
        if view.is_some() {
            self.set_view = view;
            self.set_pick = false;
            self.set_search.clear();
        }
    }

    /// Pin, date, notes, copy and share of a set (SongbookPro "Pin set",
    /// set date, "Set Notes", "Share Set"; MobileSheets group "Copy").
    pub(super) fn set_extras(&mut self, ui: &mut Ui, si: usize, now: f64) {
        let folder = self.lib.sets[si].folder;
        let mut dup = false;
        let mut copy = false;
        let mut save = false;
        let mut pack = false;
        // closed by default so the songs stay in view; a summary shows date and notes
        let (date, notes) = (self.lib.sets[si].date.trim().to_string(), self.lib.sets[si].notes.trim().replace('\n', " "));
        let mut head = if folder { tr("Notas e partilha").to_string() } else { tr("Data, notas e partilha").to_string() };
        if !date.is_empty() || !notes.is_empty() {
            let short: String = notes.chars().take(40).collect();
            let more = if notes.chars().count() > 40 { "…" } else { "" };
            head = [date, format!("{short}{more}")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        }
        egui::CollapsingHeader::new(RichText::new(head).size(13.0)).id_salt(("set_extras", si)).default_open(false).show(ui, |ui| {
            let set = &mut self.lib.sets[si];
            let mut changed = ui.checkbox(&mut set.pinned, tr("Fixar no topo da lista")).changed();
            if !folder {
                ui.horizontal(|ui| {
                    ui.label(tr("Data"));
                    changed |= ui.add(egui::TextEdit::singleline(&mut set.date).margin(FIELD_MARGIN).hint_text(tr("AAAA-MM-DD")).desired_width(110.0)).changed();
                    if ui.button(tr("Hoje")).clicked() {
                        let (y, m, d, _, _) = library::civil(library::unix_now());
                        set.date = format!("{y:04}-{m:02}-{d:02}");
                        changed = true;
                    }
                    if !set.date.is_empty() && ui.button("×").clicked() {
                        set.date.clear();
                        changed = true;
                    }
                });
            }
            changed |= ui
                .add(egui::TextEdit::multiline(&mut set.notes).margin(FIELD_MARGIN).hint_text(tr("Notas (ex.: hora de chegada, quem leva o quê)")).desired_rows(2).desired_width(f32::INFINITY))
                .changed();
            if changed {
                self.dirty = true;
            }
            ui.horizontal_wrapped(|ui| {
                copy = ui.button(tr("Copiar lista")).clicked();
                save = ui.button(tr("Guardar lista (.txt)")).clicked();
                pack = ui.button(tr("Enviar pacote (com as músicas)")).on_hover_text(tr("Um ficheiro .palco com o alinhamento e as letras, para abrir noutro aparelho")).clicked();
                dup = ui.button(if folder { tr("Duplicar pasta") } else { tr("Duplicar alinhamento") }).clicked();
            });
        });
        if copy {
            ui.ctx().copy_text(self.lib.set_overview(si));
            self.toast(tr("Lista copiada — cole numa mensagem"), now);
        }
        if save {
            let text = self.lib.set_overview(si);
            let msg = match &self.export_dir {
                Some(dir) => {
                    let path = dir.join(format!("{}.txt", library::safe_file_name(&self.lib.sets[si].name)));
                    match std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, text)) {
                        Ok(_) => crate::tf!("Guardado em {}", path.display()),
                        Err(e) => crate::tf!("Não foi possível guardar: {e}"),
                    }
                }
                None => tr("Sem pasta para guardar").to_string(),
            };
            self.toast(msg, now);
        }
        if pack {
            self.save_bundle(si, now);
        }
        if dup {
            if let Some(i) = self.lib.duplicate_set(si) {
                self.set_view = Some(i);
                self.dirty = true;
                self.toast(tr("Cópia criada"), now);
            }
        }
    }

    /// One set or folder: play it, add songs (only from its folder for a
    /// band's set), search in it, drag rows into a new order.
    pub(super) fn set_detail(&mut self, ui: &mut Ui, si: usize, now: f64, wide: bool, close: &mut bool) {
        let set = self.lib.sets[si].clone();
        let what = if set.folder { tr("pasta") } else { tr("alinhamento") };
        let parent_idx = set.parent.as_ref().and_then(|p| self.lib.sets.iter().position(|s| s.folder && &s.name == p));
        let back = match (&set.parent, set.folder) {
            (Some(p), _) if parent_idx.is_some() => format!("‹ {p}"),
            (_, true) => tr("‹ Pastas").to_string(),
            _ => tr("‹ Alinhamentos").to_string(),
        };
        if ui.button(back).clicked() {
            if let Some(pi) = parent_idx {
                self.songs_tab = 3;
                self.set_view = Some(pi);
            } else {
                self.set_view = None;
            }
            self.set_pick = false;
            self.set_search.clear();
            return;
        }
        let mut name = set.name.clone();
        if ui.add(egui::TextEdit::singleline(&mut name).margin(FIELD_MARGIN).font(FontId::proportional(18.0)).desired_width(f32::INFINITY)).changed() {
            self.lib.rename_set(si, name);
            self.dirty = true;
        }
        if !self.set_pick {
            self.set_extras(ui, si, now);
        }
        let set = self.lib.sets[si].clone();
        let pool_name = set.parent.clone().filter(|_| parent_idx.is_some());
        ui.horizontal_wrapped(|ui| {
            if !set.songs.is_empty() && ui.button(tr("Preparar")).clicked(){self.inspect_set(si);*close=true;}
            let play = if set.folder { tr("▶ Tocar por esta ordem") } else { tr("▶ Usar alinhamento") };
            if ui.add(egui::Button::new(RichText::new(play).color(Color32::BLACK)).fill(APP_COLOR)).clicked() && !set.songs.is_empty() {
                self.active_set = Some(si);
                self.paused_set = None;
                self.set_pos = 0;
                self.open_song(set.songs[0], now);
                if !wide {
                    *close = true;
                }
            }
            let add = if self.set_pick { tr("Concluído") } else { tr("+ Adicionar músicas") };
            if ui.button(add).clicked() {
                self.set_pick = !self.set_pick;
                self.set_search.clear();
            }
            if set.folder && ui.button(tr("+ Alinhamento desta pasta")).clicked() {
                let n = self.lib.sets.iter().filter(|s| s.parent.as_deref() == Some(set.name.as_str())).count() + 1;
                let mut ns = SongSet::new(format!("{} {}", set.name, n));
                ns.parent = Some(set.name.clone());
                self.lib.sets.push(ns);
                self.set_view = Some(self.lib.sets.len() - 1);
                self.songs_tab = 1;
                self.set_pick = true;
                self.set_search.clear();
                self.dirty = true;
            }
        });
        if !self.set_pick {
            // MobileSheets-style extras: sort/shuffle (undoable) and placeholders
            let mut sort: Option<library::SetSort> = None;
            let mut undo = false;
            let mut place = false;
            ui.horizontal_wrapped(|ui| {
                if set.songs.len() > 1 {
                    ui.menu_button(tr("Ordenar…"), |ui| {
                        for (label, how) in [
                            (tr("Por título (A-Z)"), library::SetSort::Title),
                            (tr("Por artista"), library::SetSort::Artist),
                            (tr("Por tom"), library::SetSort::Key),
                            (tr("Baralhar"), library::SetSort::Shuffle),
                        ] {
                            if ui.button(label).clicked() {
                                sort = Some(how);
                                ui.close_menu();
                            }
                        }
                    });
                }
                if matches!(&self.set_undo, Some((i, _)) if *i == si) && ui.button(tr("Desfazer ordem")).clicked() {
                    undo = true;
                }
                ui.menu_button(tr("+ Por arranjar"), |ui| {
                    ui.label(RichText::new(tr("Música que ainda não tem (fica só o nome):")).size(12.5));
                    let r = ui.add(egui::TextEdit::singleline(&mut self.placeholder_name).margin(FIELD_MARGIN).hint_text(tr("Nome da música")).desired_width(220.0));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button(tr("Adicionar")).clicked() || enter) && !self.placeholder_name.trim().is_empty() {
                        place = true;
                        ui.close_menu();
                    }
                });
            });
            if let Some(how) = sort {
                if let Some(old) = self.lib.sort_set(si, how, (now * 1000.0) as u64 ^ 0x9E37_79B9_7F4A_7C15) {
                    self.follow_set_pos(si, &old);
                    self.set_undo = Some((si, old));
                    self.dirty = true;
                    self.toast(if how == library::SetSort::Shuffle { tr("Baralhado") } else { tr("Ordenado") }, now);
                }
            }
            if undo {
                if let Some((_, old)) = self.set_undo.take() {
                    let cur = self.lib.sets[si].songs.clone();
                    let mut back = old;
                    // keep songs added or removed since then
                    back.retain(|id| cur.contains(id));
                    back.extend(cur.iter().filter(|id| !back.contains(id)).copied().collect::<Vec<_>>());
                    self.lib.sets[si].songs = back;
                    self.follow_set_pos(si, &cur);
                    self.dirty = true;
                }
            }
            if place {
                let name = std::mem::take(&mut self.placeholder_name);
                if self.lib.add_placeholder(si, &name).is_some() {
                    self.dirty = true;
                    self.toast(crate::tf!("\"{}\" ficou no fim, por arranjar", name.trim()), now);
                    return;
                }
            }
        }
        // the order may have changed just above
        let set = self.lib.sets[si].clone();
        let info = if self.set_pick {
            match &pool_name {
                Some(p) => crate::tf!("Toque nas músicas da pasta \"{p}\" pela ordem que quer. Toque outra vez para tirar."),
                None => tr("Toque nas músicas pela ordem que quer. Toque outra vez para tirar.").to_string(),
            }
        } else {
            let (secs, missing) = self.lib.set_duration(si);
            let time = match (secs, missing) {
                (0, _) => String::new(),
                (t, 0) => format!(" · {}", song::format_duration(t)),
                (t, m) => crate::tf!(" · {} (+{m} sem duração)", song::format_duration(t)),
            };
            crate::tf!("{} músicas{time} · arraste as riscas à direita para mudar a ordem", self.lib.sets[si].songs.len())
        };
        ui.label(RichText::new(info).size(12.5).color(DARK_LABEL));
        let hint = if self.set_pick {
            match &pool_name {
                Some(p) => crate::tf!("Pesquisar em \"{p}\""),
                None => tr("Pesquisar na biblioteca").to_string(),
            }
        } else {
            if set.folder { tr("Pesquisar nesta pasta").to_string() } else { tr("Pesquisar neste alinhamento").to_string() }
        };
        search_field(ui, &mut self.set_search, &hint);
        if !self.set_pick {
            ui.label(RichText::new(setpick::more_options_hint()).size(12.0).color(DARK_LABEL));
        }
        ui.add_space(6.0);
        let q = self.set_search.trim().to_string();
        let matches = |lib: &Library, id: u64| -> bool {
            q.is_empty() || lib.song(id).is_some_and(|s| crate::concert::matches_song(&s.text, &q))
        };
        let row_for = |lib: &Library, id: u64, selected: bool, number: Option<usize>| -> Option<Row> {
            let s = lib.song(id)?;
            let m = song::parse(&s.text).meta;
            // key as played in this set (its own key, else the song's transposition)
            let shift = set.keys.get(&id).copied().unwrap_or(s.transpose);
            let key = m.key.as_deref().map(|k| song::transpose_key(k, shift, lib.settings.enharmonic));
            Some(Row { title: m.title, sub: m.artist, key, fav: s.favorite, selected, number })
        };
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, LIST_ROW);
        ui.spacing_mut().item_spacing.y = 0.0;

        if self.set_pick {
            // picker: tap to add at the end, tap again to take out
            let pool: Vec<u64> = self.pick_songs(ui, si).into_iter().filter(|id| matches(&self.lib, *id)).collect();
            let mut toggle: Option<u64> = None;
            ScrollArea::vertical().id_salt("set_pick").auto_shrink([false, false]).show(ui, |ui| {
                for id in &pool {
                    let pos = set.songs.iter().position(|x| x == id);
                    if let Some(r) = row_for(&self.lib, *id, pos.is_some(), pos.map(|p| p + 1)) {
                        if song_row(ui, &r.title, &r.sub, r.key.as_deref(), r.fav, r.selected, r.number).clicked() {
                            toggle = Some(*id);
                        }
                    }
                }
                if pool.is_empty() {
                    ui.add_space(20.0);
                    let msg = if pool_name.is_some() { tr("Não há músicas nesta pasta (ou nenhuma corresponde à pesquisa).") } else { tr("Sem resultados") };
                    Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| ui.label(RichText::new(msg).color(LIST_SUB)));
                }
            });
            if let Some(id) = toggle {
                let list = &mut self.lib.sets[si].songs;
                if let Some(p) = list.iter().position(|x| *x == id) {
                    list.remove(p);
                } else {
                    list.push(id);
                    let n = list.len();
                    self.toast(crate::tf!("Adicionada como n.º {n}"), now);
                }
                self.dirty = true;
            }
            return;
        }

        let numbers = self.s().set_show_numbers || set.folder;
        let mut open: Option<usize> = None;
        let mut action: Option<(usize, u8)> = None;
        let mut asked: Option<setpick::Ask> = None;
        let mut moved = None;
        let mut child_open: Option<usize> = None;
        let children: Vec<(usize, String, usize)> = if set.folder {
            self.lib.sets.iter().enumerate().filter(|(_, s)| s.parent.as_deref() == Some(set.name.as_str())).map(|(i, s)| (i, s.name.clone(), s.songs.len())).collect()
        } else {
            Vec::new()
        };
        let dragging = reorder_active(ui.ctx(), Id::new(("reorder", si)));
        ScrollArea::vertical().id_salt(("set_songs", si)).drag_to_scroll(!dragging).auto_shrink([false, false]).show(ui, |ui| {
            let positions: Vec<usize> = (0..set.songs.len()).filter(|i| matches(&self.lib, set.songs[*i])).collect();
            let rows: Vec<Row> = positions
                .iter()
                .filter_map(|i| row_for(&self.lib, set.songs[*i], self.active_set == Some(si) && self.set_pos == *i, if numbers { Some(i + 1) } else { None }))
                .collect();
            let responses = if q.is_empty() && rows.len() == set.songs.len() {
                let (resp, mv) = reorder_list(ui, Id::new(("reorder", si)), &rows);
                moved = mv;
                resp
            } else {
                rows.iter().map(|r| song_row(ui, &r.title, &r.sub, r.key.as_deref(), r.fav, r.selected, r.number)).collect()
            };
            for (k, resp) in responses.into_iter().enumerate() {
                let i = positions[k];
                if resp.clicked() {
                    open = Some(i);
                }
                resp.context_menu(|ui| {
                    setpick::song_menu(ui, &self.lib, si, set.songs[i], &mut asked);
                    if !set.folder {
                        let own = set.keys.contains_key(&set.songs[i]);
                        ui.menu_button(if own { tr("Tom neste alinhamento (próprio)") } else { tr("Tom neste alinhamento") }, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button(tr("− meio-tom")).clicked() {
                                    action = Some((i, 3));
                                }
                                if ui.button(tr("+ meio-tom")).clicked() {
                                    action = Some((i, 4));
                                }
                            });
                            if own && ui.button(tr("Usar o tom da música")).clicked() {
                                action = Some((i, 5));
                                ui.close_menu();
                            }
                        });
                    }
                    if ui.button(tr("Para o início")).clicked() {
                        action = Some((i, 1));
                        ui.close_menu();
                    }
                    if ui.button(tr("Para o fim")).clicked() {
                        action = Some((i, 2));
                        ui.close_menu();
                    }
                    if ui.button(RichText::new(if set.folder { tr("Remover da pasta") } else { tr("Remover do alinhamento") }).color(Color32::from_rgb(0xFF, 0x5A, 0x50))).clicked() {
                        action = Some((i, 0));
                        ui.close_menu();
                    }
                });
            }
            if set.songs.is_empty() {
                ui.add_space(20.0);
                Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| {
                    ui.label(RichText::new(if set.folder { tr("Pasta vazia. Toque em \"+ Adicionar músicas\".") } else { tr("Alinhamento vazio. Toque em \"+ Adicionar músicas\".") }).color(LIST_SUB))
                });
            }
            if set.folder {
                ui.add_space(12.0);
                list_header(ui, &crate::tf!("Alinhamentos de {}", set.name));
                for (ci, cname, count) in &children {
                    if browse_row(ui, cname, Some(*count), false).clicked() {
                        child_open = Some(*ci);
                    }
                }
                if children.is_empty() {
                    Frame::NONE.inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.label(RichText::new(tr("Use \"+ Alinhamento desta pasta\" para escolher músicas só desta banda.")).size(12.5).color(LIST_SUB))
                    });
                }
            }
            ui.add_space(16.0);
            Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| {
                if ui.button(RichText::new(crate::tf!("Apagar {what}")).color(Color32::from_rgb(0xFF, 0x5A, 0x50))).clicked() {
                    action = Some((usize::MAX, 0));
                }
            });
            ui.add_space(20.0);
        });
        if let Some((f, t)) = moved {
            library::move_item(&mut self.lib.sets[si].songs, f, t);
            if self.active_set == Some(si) {
                // keep the song being played selected
                if self.set_pos == f {
                    self.set_pos = t;
                } else if f < self.set_pos && t >= self.set_pos {
                    self.set_pos -= 1;
                } else if f > self.set_pos && t <= self.set_pos {
                    self.set_pos += 1;
                }
            }
            self.dirty = true;
        }
        if let Some(ci) = child_open {
            self.songs_tab = 1;
            self.set_view = Some(ci);
            self.set_search.clear();
        }
        if let Some(i) = open {
            self.active_set = Some(si);
            self.paused_set = None;
            self.set_pos = i;
            self.open_song(set.songs[i], now);
            if !wide {
                *close = true;
            }
        }
        if let Some(ask) = asked {
            if self.song_asked(ui.ctx(), ask, now) {
                return;
            }
        }
        if let Some((i, a)) = action {
            if i == usize::MAX {
                self.lib.remove_set(si);
                self.active_set = match self.active_set {
                    Some(x) if x == si => None,
                    Some(x) if x > si => Some(x - 1),
                    other => other,
                };
                self.paused_set = match self.paused_set {
                    Some((x, _)) if x == si => None,
                    Some((x, p)) if x > si => Some((x - 1, p)),
                    other => other,
                };
                self.set_undo = None;
                self.set_view = None;
            } else {
                let id = self.lib.sets[si].songs[i];
                let base = self.lib.song(id).map(|s| s.transpose).unwrap_or(0);
                let set = &mut self.lib.sets[si];
                let list = &mut set.songs;
                match a {
                    3 | 4 => {
                        let t = set.keys.get(&id).copied().unwrap_or(base) + if a == 3 { -1 } else { 1 };
                        set.keys.insert(id, if t.abs() > 11 { 0 } else { t });
                    }
                    5 => {
                        set.keys.remove(&id);
                    }
                    0 => {
                        list.remove(i);
                        if !list.contains(&id) {
                            set.keys.remove(&id);
                        }
                    }
                    1 => library::move_item(list, i, 0),
                    _ => {
                        let last = list.len() - 1;
                        library::move_item(list, i, last)
                    }
                }
            }
            self.dirty = true;
        }
    }

    // ------------------------------------------------------------ overlays
}
