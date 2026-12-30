impl PalcoApp {
    pub(super) fn web_tick(&mut self, ctx: &egui::Context, now: f64) {
        use crate::webimport::JobResult;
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
                    Err(e) => {
                        self.web_status = crate::tf!("Não foi possível importar: {e}");
                        self.web_failed = true;
                    }
                }
            }
        }
    }

    /// Put an imported song in the library and open it. The same chart brought
    /// again opens the one already there.
    pub(super) fn web_save(&mut self, text: &str, now: f64) {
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
        self.toast(said, now);
        // the page may arrive late: whoever went on to something else (writing,
        // on stage) stays there
        if self.panel == Some(Panel::WebImport) && !self.performance() {
            self.active_set = None;
            self.open_song(id, now);
            self.panel = None;
            self.songs_open = false;
        }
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
            self.open_link(ui.ctx(), &full);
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
            ui.add(egui::TextEdit::multiline(&mut self.web_preview).margin(FIELD_MARGIN).font(FontId::monospace(13.0)).desired_rows(16).desired_width(f32::INFINITY));
            return;
        }
        group_label(ui, tr("Procurar cifras"));
        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.web_query).hint_text(tr("Título da música (e artista)")).margin(egui::Margin::symmetric(8, 8)).desired_width(ui.available_width() - 132.0));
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
            ui.add(egui::TextEdit::singleline(&mut self.web_url).hint_text("https://…").margin(egui::Margin::symmetric(8, 8)).desired_width(ui.available_width() - 132.0));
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
            ui.painter().line_segment([pos2(r.left() + 8.0, r.bottom()), pos2(r.right(), r.bottom())], Stroke::new(1.0_f32, LIST_LINE));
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
            ui.painter().rect_filled(bar, CornerRadius::ZERO, RAISED_BG);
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
                    PRESSED
                } else {
                    SEGMENTED_TRACK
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
            self.toast(tr("Barra de acentos desligada. Volta a ligar em Utilitários."), now);
        }
    }
}
