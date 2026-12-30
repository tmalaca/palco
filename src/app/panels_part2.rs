impl PalcoApp {
    fn annotations_panel(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        let Some(id) = self.current else {
            ui.label(RichText::new(tr("Abra uma música para lhe juntar notas.")).color(EMPTY_TEXT));
            return;
        };
        group_label(ui, tr("Nota autocolante desta música"));
        let mut changed = false;
        if let Some(s) = self.lib.song_mut(id) {
            changed = ui
                .add(
                    egui::TextEdit::multiline(&mut s.notes).margin(FIELD_MARGIN)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .hint_text(tr("Ex.: entrada só com piano, baixar no 2.º refrão…")),
                )
                .changed();
        }
        if changed {
            self.dirty = true;
        }
        if toggle_row(ui, tr("Mostrar notas na página"), &mut self.lib.settings.show_notes) {
            self.dirty = true;
        }
        group_label(ui, tr("Desenho à mão"));
        let n = self.lib.song(id).map(|s| s.drawings.len()).unwrap_or(0);
        if primary_button(ui, tr("Desenhar sobre a página"), APP_COLOR) {
            self.start_drawing(now);
        }
        ui.label(RichText::new(crate::tf!("{n} traço(s) nesta música. Os desenhos acompanham a página quando ela rola.")).size(12.0).color(DARK_LABEL));
    }

    fn organizer_panel(&mut self, ui: &mut Ui, now: f64) {
        if let Some(song) = self.current_song() {
            let m = song::parse(&song.text).meta;
            let mut toggle = false;
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                    draw_star(ui.painter(), r.center(), 16.0, if song.favorite { STAR_ON } else { STAR_OFF }, song.favorite);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&m.title).size(18.0).strong());
                        ui.label(
                            RichText::new(if song.favorite { tr("Nos favoritos") } else { tr("Toque na estrela para marcar como favorita") })
                                .size(12.0)
                                .color(DARK_LABEL),
                        );
                    });
                    toggle = resp.clicked();
                });
            });
            if toggle {
                if let Some(s) = self.lib.song_mut(song.id) {
                    s.favorite = !s.favorite;
                }
                self.dirty = true;
            }
            // MobileSheets "Rating"
            group_label(ui, tr("Classificação"));
            let mut stars = song.rating;
            ui.horizontal(|ui| {
                for n in 1..=5u8 {
                    let (r, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                    let on = n <= stars;
                    draw_star(ui.painter(), r.center(), 14.0, if on { STAR_ON } else { STAR_OFF }, on);
                    if resp.clicked() {
                        stars = if stars == n { n - 1 } else { n };
                    }
                }
                ui.label(RichText::new(if stars == 0 { tr("Sem estrelas").to_string() } else { crate::tf!("{stars} de 5") }).color(DARK_LABEL));
            });
            if stars != song.rating {
                if let Some(s) = self.lib.song_mut(song.id) {
                    s.rating = stars;
                }
                self.dirty = true;
            }
            // SongbookPro "Edit Tags" (kept in the song's Keywords line)
            group_label(ui, tr("Etiquetas"));
            let mut tags = m.tags.clone();
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                let mut remove = None;
                for (i, t) in tags.iter().enumerate() {
                    let b = egui::Button::new(RichText::new(format!("{t}  ×")).color(Color32::BLACK)).fill(APP_COLOR);
                    if ui.add(b).on_hover_text(tr("Tirar esta etiqueta")).clicked() {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    tags.remove(i);
                    changed = true;
                }
                let r = ui.add(egui::TextEdit::singleline(&mut self.tag_input).margin(FIELD_MARGIN).hint_text(tr("Nova etiqueta")).desired_width(140.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("+").clicked() || enter) && !self.tag_input.trim().is_empty() {
                    for t in self.tag_input.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                        if !tags.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                            tags.push(t.to_string());
                        }
                    }
                    self.tag_input.clear();
                    changed = true;
                }
            });
            // other tags already used in the library, one tap to add
            let others: Vec<String> = self.groups().tags.into_iter().map(|t| t.0).filter(|t| !tags.iter().any(|x| x.to_lowercase() == t.to_lowercase())).collect();
            if !others.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Usadas:")).size(12.0).color(DARK_LABEL));
                    for t in others {
                        if ui.small_button(format!("+ {t}")).clicked() {
                            tags.push(t);
                            changed = true;
                        }
                    }
                });
            }
            if changed {
                self.edit_meta("Keywords", &tags.join(", "));
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Duplicar esta música")).clicked() {
                    if let Some(nid) = self.lib.duplicate_song(song.id) {
                        self.dirty = true;
                        self.pause_set();
                        self.open_song(nid, now);
                        self.toast(tr("Cópia criada e aberta"), now);
                    }
                }
            });
        }
        group_label(ui, tr("Favoritos"));
        let favs: Vec<(u64, Meta)> = self.sorted_ids().into_iter().filter(|a| a.2).map(|a| (a.0, a.1)).collect();
        let mut open = None;
        for (id, m) in &favs {
            if song_row(ui, &m.title, &m.artist, m.key.as_deref(), true, self.current == Some(*id), None).clicked() {
                open = Some(*id);
            }
        }
        if favs.is_empty() {
            ui.label(RichText::new(tr("Ainda não há favoritos.")).color(EMPTY_TEXT));
        }
        if let Some(id) = open {
            self.pause_set();
            self.open_song(id, now);
            self.panel = None;
        }
        group_label(ui, tr("Músicas por tom"));
        let mut by_key: std::collections::BTreeMap<String, Vec<(u64, String)>> = Default::default();
        for s in &self.lib.songs {
            let m = self.meta_of(s);
            by_key.entry(m.key.unwrap_or_else(|| "—".into())).or_default().push((s.id, m.title));
        }
        let mut open = None;
        for (k, list) in by_key {
            ui.collapsing(format!("{k}  ({})", list.len()), |ui| {
                for (id, t) in list {
                    if menu_row(ui, &t, "").clicked() {
                        open = Some(id);
                    }
                }
            });
        }
        if let Some(id) = open {
            self.pause_set();
            self.open_song(id, now);
            self.panel = None;
        }
    }

    fn messages_panel(&mut self, ui: &mut Ui, now: f64) {
        ui.label(tr("Escreva uma mensagem para aparecer em grande por cima da música (por exemplo, para a banda)."));
        if self.conn.role == 1 {
            ui.label(RichText::new(tr("Este aparelho é o líder da banda: a mensagem aparece também nos aparelhos que o seguem.")).size(12.0).color(APP_COLOR));
        } else {
            ui.label(RichText::new(tr("Para a mensagem aparecer nos aparelhos da banda, ligue este como líder em \"Ligar à banda\".")).size(12.0).color(DARK_LABEL));
        }
        ui.add_space(4.0);
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.message_text).margin(FIELD_MARGIN)
                .hint_text(tr("Ex.: Repetir o refrão"))
                .desired_width(f32::INFINITY)
                .font(FontId::proportional(18.0)),
        );
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let send = primary_button(ui, tr("Enviar"), APP_COLOR);
        if (send || enter) && !self.message_text.trim().is_empty() {
            let m = self.message_text.trim().to_string();
            self.show_flash(m.clone(), now);
            self.recent_messages.retain(|x| x != &m);
            self.recent_messages.insert(0, m);
            self.recent_messages.truncate(8);
            self.message_text.clear();
            self.panel = None;
        }
        group_label(ui, tr("Rápidas"));
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            for q in [tr("Repetir o refrão"), tr("Mais uma vez"), tr("Final"), tr("Mais devagar"), tr("Mais rápido"), tr("Só voz")] {
                if ui.button(q).clicked() {
                    pick = Some(q.to_string());
                }
            }
        });
        if !self.recent_messages.is_empty() {
            group_label(ui, tr("Recentes"));
            for m in self.recent_messages.clone() {
                if menu_row(ui, &m, "").clicked() {
                    pick = Some(m);
                }
            }
        }
        if let Some(m) = pick {
            self.show_flash(m, now);
            self.panel = None;
        }
    }

    pub(super) fn show_flash(&mut self, msg: String, now: f64) {
        if self.conn.role == 1 {
            // leader of the band: the followers show it too
            // (they tell one message from another by its second)
            let last = self.conn.out_msg.as_ref().map_or(0, |m| m.0);
            self.conn.out_msg = Some((library::unix_now().max(last + 1), msg.clone()));
        }
        let words = msg.split_whitespace().count().max(1) as f32;
        let dur = (words * self.lib.settings.flash_per_word).max(2.5);
        self.flash = Some((msg, now + dur as f64));
    }

    fn import_panel(&mut self, ui: &mut Ui, now: f64) {
        if menu_row(ui, tr("Nova música em branco"), "›").clicked() {
            self.begin_edit(None);
            return;
        }
        if menu_row(ui, tr("Só a letra (sem acordes)"), "›").clicked() {
            self.panel = Some(Panel::LyricsOnly);
            return;
        }
        if menu_row(ui, tr("Importar da internet"), "›").clicked() {
            self.panel = Some(Panel::WebImport);
            return;
        }
        if menu_row(ui, tr("Importar ficheiros (PDF, SongbookPro, ChordPro, OpenSong, OnSong)"), "›").clicked() {
            self.start_pick(super::files::PickFor::NewSongs);
            return;
        }
        #[cfg(feature = "studio")]
        if self.studio_row(ui) {
            return;
        }
        group_label(ui, tr("Colar texto"));
        ui.label(
            RichText::new(tr("Cole uma cifra (formato OnSong, ChordPro ou acordes por cima da letra). Várias músicas podem ser separadas por uma linha com ---."))
                .size(13.0)
                .color(DARK_LABEL),
        );
        ui.add(egui::TextEdit::multiline(&mut self.import_text).margin(FIELD_MARGIN).font(FontId::monospace(14.0)).desired_rows(14).desired_width(f32::INFINITY));
        ui.checkbox(&mut self.import_convert, tr("Converter acordes escritos por cima da letra"));
        if primary_button(ui, tr("Adicionar à biblioteca"), APP_COLOR) {
            let mut ids = Vec::new();
            for t in crate::importer::pasted_songs(&self.import_text, self.import_convert) {
                ids.extend(self.lib.add_imported(t).0);
            }
            if let Some(&id) = ids.last() {
                self.dirty = true;
                self.active_set = None;
                self.open_song(id, now);
                self.import_text.clear();
                self.panel = None;
                self.toast(crate::tf!("{n} música(s) adicionada(s)", n = ids.len()), now);
            }
        }
    }

    fn confirm_delete(&mut self, ui: &mut Ui, id: u64, now: f64) {
        let title = self.lib.song(id).map(library::song_title).unwrap_or_default();
        ui.label(RichText::new(crate::tf!("Apagar \"{title}\"?")).size(18.0));
        ui.label(RichText::new(tr("A música sai de todos os alinhamentos e vai para a reciclagem, de onde pode ser restaurada.")).color(DARK_LABEL));
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(RichText::new(tr("Apagar")).color(Color32::WHITE)).fill(Color32::from_rgb(0xD0, 0x30, 0x30)).min_size(vec2(110.0, 38.0)))
                .clicked()
            {
                self.remove_song(id, now);
                self.dirty = true;
                self.panel = None;
                self.toast(tr("Música enviada para a reciclagem"), now);
            }
            if ui.button(tr("Cancelar")).clicked() {
                self.panel = None;
            }
        });
    }

    /// Start the tuner while its panel is open, stop it when closed, and poll it every 33 ms
    /// (TunerController.start / stop / invokeSuspend).
    pub(super) fn tuner_tick(&mut self, ctx: &egui::Context, now: f64) {
        use crate::audio::{TunerIn, TUNER_POLL_MS};
        if self.panel != Some(Panel::Tuner) {
            if self.tuner.is_some() {
                self.tuner = None;
                self.tuner_smooth = Default::default();
            }
            self.tuner_error = None;
            return;
        }
        if self.tuner.is_none() && self.tuner_error.is_none() {
            if self.shot_mode {
                // Screenshots run without a microphone: feed a slightly flat G string.
                self.tuner = Some(TunerIn::demo(195.2));
            } else if !crate::ime::ask_mic() {
                self.tuner_error = Some(tr("Autorize o microfone (pedido no ecrã) e volte a abrir o afinador.").into());
            } else {
                match TunerIn::open() {
                    Ok(t) => self.tuner = Some(t),
                    Err(e) => self.tuner_error = Some(e),
                }
            }
        }
        if self.tuner.as_ref().is_some_and(|t| t.lost()) {
            self.tuner = None;
            self.tuner_smooth = Default::default();
            self.tuner_error = Some(tr("sem microfone").into());
        }
        if let Some(t) = &self.tuner {
            if now - self.tuner_last_poll >= TUNER_POLL_MS as f64 / 1000.0 {
                self.tuner_last_poll = now;
                let p = t.poll();
                self.tuner_smooth.push(p);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(TUNER_POLL_MS));
        }
    }

    fn tuner_panel(&mut self, ui: &mut Ui) {
        use crate::audio::{note_info, TUNER_CENTS_LIMIT};
        if let Some(e) = &self.tuner_error {
            ui.label(RichText::new(crate::tf!("Não foi possível usar o microfone: {e}")).color(SECONDARY));
            if ui.button(tr("Tentar outra vez")).clicked() {
                self.tuner_error = None;
            }
            return;
        }
        let shown = self.tuner_smooth.shown;
        let w = ui.available_width();
        let inst = self.lib.settings.tuner_instrument.min(crate::audio::TUNINGS.len() - 1);
        ui.horizontal(|ui| {
            ui.label(tr("Instrumento"));
            let mut v = inst;
            egui::ComboBox::from_id_salt("tuner_inst").selected_text(tr(crate::audio::TUNINGS[inst].0)).show_ui(ui, |ui| {
                for (i, (name, _)) in crate::audio::TUNINGS.iter().enumerate() {
                    ui.selectable_value(&mut v, i, tr(name));
                }
            });
            if v != inst {
                self.lib.settings.tuner_instrument = v;
                self.dirty = true;
            }
        });
        let strings = crate::audio::TUNINGS[inst].1;
        let reference = self.lib.settings.reference_hz;
        let target = shown.and_then(|(hz, _)| crate::audio::nearest_string(hz, reference, strings));
        if !strings.is_empty() {
            // string buttons, the nearest one lit
            ui.horizontal_wrapped(|ui| {
                let n = strings.len();
                for (i, m) in strings.iter().enumerate() {
                    let ni = note_info(crate::audio::note_hz(*m, reference), reference, self.tuner_flats);
                    let lit = target.map(|t| t.0) == Some(i);
                    let txt = RichText::new(format!("{}  {}{}", n - i, ni.name, ni.octave)).size(16.0).color(if lit { Color32::BLACK } else { Color32::WHITE });
                    let _ = ui.selectable_label(lit, txt);
                }
            });
        }
        let (rect, _) = ui.allocate_exact_size(vec2(w, 330.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(12), Color32::from_gray(24));
        let center = pos2(rect.center().x, rect.top() + 250.0);
        let radius = (w * 0.42).min(150.0);
        // scale: -50..+50 cents across a 120° arc
        for c in (-TUNER_CENTS_LIMIT..=TUNER_CENTS_LIMIT).step_by(10) {
            let a = (c as f32 / TUNER_CENTS_LIMIT as f32) * 60f32.to_radians();
            let dir = vec2(a.sin(), -a.cos());
            let len = if c == 0 { 22.0 } else { 12.0 };
            let col = if c == 0 { APP_COLOR } else { Color32::from_gray(110) };
            p.line_segment([center + dir * (radius - len), center + dir * radius], Stroke::new(if c == 0 { 3.0_f32 } else { 1.5_f32 }, col));
        }
        match shown {
            Some((hz, clarity)) => {
                let mut n = note_info(hz, self.lib.settings.reference_hz, self.tuner_flats);
                let mut hint = "";
                if let Some((i, c)) = target {
                    // the needle shows the distance to the nearest string
                    let goal = note_info(crate::audio::note_hz(strings[i], reference), reference, self.tuner_flats);
                    n = crate::audio::NoteInfo { name: goal.name, octave: goal.octave, cents: (c.round() as i32).clamp(-TUNER_CENTS_LIMIT, TUNER_CENTS_LIMIT) };
                    hint = if c < -5.0 { tr("Apertar (subir)") } else if c > 5.0 { tr("Desapertar (descer)") } else { tr("Afinada") };
                }
                let in_tune = n.cents.abs() <= 5;
                let col = if in_tune { APP_COLOR } else { SECONDARY };
                let a = (n.cents as f32 / TUNER_CENTS_LIMIT as f32) * 60f32.to_radians();
                let dir = vec2(a.sin(), -a.cos());
                p.line_segment([center, center + dir * (radius - 6.0)], Stroke::new(3.0_f32, col));
                p.circle_filled(center, 7.0, col);
                p.text(pos2(center.x, rect.top() + 8.0), Align2::CENTER_TOP, n.name, FontId::proportional(64.0), Color32::WHITE);
                p.text(pos2(center.x + 44.0, rect.top() + 60.0), Align2::LEFT_BOTTOM, n.octave.to_string(), FontId::proportional(20.0), DARK_LABEL);
                let label = if n.cents == 0 { "0 cents".to_string() } else { format!("{:+} cents", n.cents) };
                p.text(pos2(center.x, center.y + 16.0), Align2::CENTER_TOP, label, FontId::proportional(18.0), col);
                p.text(pos2(center.x, center.y + 42.0), Align2::CENTER_TOP, crate::tf!("{hz:.1} Hz · clareza {:.0}%", clarity * 100.0), FontId::proportional(14.0), DARK_LABEL);
                if !hint.is_empty() {
                    p.text(pos2(rect.left() + 14.0, rect.top() + 14.0), Align2::LEFT_TOP, hint, FontId::proportional(16.0), col);
                }
            }
            None => {
                p.text(pos2(center.x, rect.top() + 8.0), Align2::CENTER_TOP, "—", FontId::proportional(64.0), Color32::from_gray(90));
                p.text(pos2(center.x, center.y + 20.0), Align2::CENTER_TOP, tr("Toque uma nota"), FontId::proportional(18.0), DARK_LABEL);
            }
        }
        if self.tuner.as_ref().is_some_and(|t| t.deaf()) {
            ui.label(RichText::new(tr(media::DEAF)).color(SECONDARY));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(tr("Nomes"));
            if ui.selectable_label(!self.tuner_flats, tr("Sustenidos (#)")).clicked() {
                self.tuner_flats = false;
            }
            if ui.selectable_label(self.tuner_flats, tr("Bemóis (b)")).clicked() {
                self.tuner_flats = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Lá de referência"));
            if ui.button("−").clicked() {
                self.lib.settings.reference_hz = (self.lib.settings.reference_hz - 1.0).max(415.0);
                self.dirty = true;
            }
            ui.label(RichText::new(format!("{:.0} Hz", self.lib.settings.reference_hz)).strong());
            if ui.button("+").clicked() {
                self.lib.settings.reference_hz = (self.lib.settings.reference_hz + 1.0).min(466.0);
                self.dirty = true;
            }
        });
        ui.label(
            RichText::new(tr("Deteta notas entre 30 e 1500 Hz. A agulha mostra a distância à nota mais próxima, até 50 cents."))
                .size(12.0)
                .color(DARK_LABEL),
        );
    }
}
