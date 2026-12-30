impl PalcoApp {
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
        self.set_name(ui, si);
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
                let i = self.lib.push_set(&format!("{} {n}", set.name), false, Vec::new());
                self.lib.sets[i].parent = Some(set.name.clone());
                self.set_view = Some(i);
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
                    self.lib.undo_sort(si, old);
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
                let SongSet { songs: list, keys, .. } = &mut self.lib.sets[si];
                if let Some(p) = list.iter().position(|x| *x == id) {
                    list.remove(p);
                    if !list.contains(&id) {
                        keys.remove(&id);
                    }
                    self.follow_set_move(si, p, None);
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
                let red = |ui: &mut Ui, t: &str| ui.button(RichText::new(t).color(Color32::from_rgb(0xFF, 0x5A, 0x50)));
                // a set does not go to the recycle bin
                if asks_first(ui, Id::new(("delete-set", &set.uid)), &crate::tf!("Apagar {what}"), tr("Tem a certeza? Apagar"), red) {
                    action = Some((usize::MAX, 0));
                }
            });
            ui.add_space(20.0);
        });
        if let Some((f, t)) = moved {
            library::move_item(&mut self.lib.sets[si].songs, f, t);
            self.follow_set_move(si, f, Some(t));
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
                let last = list.len() - 1;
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
                    _ => library::move_item(list, i, last),
                }
                match a {
                    3..=5 => {}
                    0 => self.follow_set_move(si, i, None),
                    1 => self.follow_set_move(si, i, Some(0)),
                    _ => self.follow_set_move(si, i, Some(last)),
                }
            }
            self.dirty = true;
        }
    }

    // ------------------------------------------------------------ overlays
}
