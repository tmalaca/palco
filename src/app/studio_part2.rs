impl PalcoApp {
    /// The song's timeline: parts, chords, the wave with the voice, time
    /// marks, the chosen stretch and where the playing is; zoomed as set.
    fn paint_timeline(&self, ui: &mut Ui, a: &Analysis, pos: Option<f32>) -> (View, egui::Response) {
        let dur = a.duration.max(0.1);
        let w = ui.available_width();
        let zoom = self.studio.zoom.clamp(1.0, MAX_ZOOM);
        let vd = dur / zoom;
        let t0 = self.studio.view_t0.clamp(0.0, (dur - vd).max(0.0));
        let (r, resp) = ui.allocate_exact_size(vec2(w, 210.0), Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(0x1B, 0x1B, 0x1D));
        let band = Rect::from_min_size(r.min, vec2(w, 30.0));
        let chord_row = Rect::from_min_size(pos2(r.left(), band.bottom()), vec2(w, 22.0));
        let wave = Rect::from_min_max(pos2(r.left(), chord_row.bottom() + 4.0), pos2(r.right(), r.bottom() - 18.0));
        let v = View { r, band, t0, vd, dur, zoom };
        let x_of = |t: f32| v.x_of(t);
        let t_of = |x: f32| v.t_of(x);
        // parts
        let titles = studio::section_titles(&a.sections, |p| p.title(&a.part_names, |n| tr(n).to_string()));
        for (i, s) in a.sections.iter().enumerate() {
            let rr = Rect::from_min_max(pos2(x_of(s.start), band.top()), pos2(x_of(s.end), band.bottom()));
            p.rect_filled(rr.shrink2(vec2(1.0, 2.0)), CornerRadius::same(5), part_color(s.part));
            p.with_clip_rect(rr.shrink(3.0)).text(pos2(rr.left() + 6.0, rr.center().y), Align2::LEFT_CENTER, &titles[i], FontId::proportional(13.0), Color32::BLACK);
            p.rect_filled(Rect::from_min_max(pos2(rr.left(), wave.top()), pos2(rr.right(), wave.bottom())), CornerRadius::ZERO, part_color(s.part).gamma_multiply(0.12));
        }
        // chords
        let mut last_x = f32::MIN;
        for c in &a.chords {
            let x = x_of(c.start);
            p.line_segment([pos2(x, chord_row.top() + 2.0), pos2(x, wave.bottom())], Stroke::new(1.0_f32, Color32::from_white_alpha(18)));
            if x - last_x > 26.0 {
                p.text(pos2(x + 2.0, chord_row.center().y), Align2::LEFT_CENTER, studio::chord_name(c, a.key), FontId::proportional(12.0), Color32::from_rgb(0x9F, 0xE8, 0xDF));
                last_x = x;
            }
        }
        // waveform and voice
        let mid = wave.center().y;
        let h = wave.height() / 2.0;
        for xi in 0..w as usize {
            let (ta, tb) = (t_of(r.left() + xi as f32), t_of(r.left() + xi as f32 + 1.0));
            let (i0, i1) = ((ta / studio::PEAK_DT) as usize, ((tb / studio::PEAK_DT) as usize + 1));
            let pk = a.peaks.get(i0..i1.min(a.peaks.len())).map(|s| s.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
            let vc = a.voice.get(i0..i1.min(a.voice.len())).map(|s| s.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
            let x = r.left() + xi as f32 + 0.5;
            p.line_segment([pos2(x, mid - pk * h), pos2(x, mid + pk * h)], Stroke::new(1.0_f32, Color32::from_gray(110)));
            if vc > 0.05 {
                p.line_segment([pos2(x, mid - vc * h * 0.8), pos2(x, mid + vc * h * 0.8)], Stroke::new(1.0_f32, APP_COLOR.gamma_multiply(0.75)));
            }
        }
        // time marks, about one per 90 px
        let step = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0].into_iter().find(|s| s / vd * w >= 90.0).unwrap_or(60.0);
        let mut t = (t0 / step).floor() * step;
        while t < (t0 + vd).min(dur) {
            let x = x_of(t);
            p.text(pos2(x + 2.0, r.bottom() - 9.0), Align2::LEFT_CENTER, mmss(t), FontId::proportional(11.0), DARK_LABEL);
            p.line_segment([pos2(x, r.bottom() - 18.0), pos2(x, r.bottom() - 12.0)], Stroke::new(1.0_f32, DARK_LABEL));
            t += step;
        }
        // selection
        if let Some((s, e)) = self.studio.selection.filter(|_| self.studio.placing.is_none()) {
            let sr = Rect::from_min_max(pos2(x_of(s), band.top()), pos2(x_of(e), r.bottom() - 18.0));
            p.rect_filled(sr, CornerRadius::same(3), Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 34));
            p.rect_stroke(sr, CornerRadius::same(3), Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Inside);
        }
        // playhead
        if let Some(pt) = pos {
            let x = x_of(pt);
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(0xFF, 0x50, 0x50)));
        }
        (v, resp)
    }

    /// The mouse wheel over the timeline zooms around the pointer, sideways (or
    /// with Shift) it moves along; while playing the view follows; when zoomed,
    /// a thin bar shows the whole song and the part shown (drag or click it).
    /// Gives the zoom and first second wanted.
    fn timeline_wheel(&self, ui: &mut Ui, resp: &egui::Response, v: &View, a: &Analysis, pos: Option<f32>) -> (f32, f32) {
        let (r, w, dur) = (v.r, v.r.width(), v.dur);
        let mut new_zoom = v.zoom;
        let mut new_t0 = v.t0;
        if let Some(hp) = resp.hover_pos() {
            let (d, zd, shift) = ui.input_mut(|i| {
                let d = i.smooth_scroll_delta;
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                (d, i.zoom_delta(), i.modifiers.shift)
            });
            let (dx, dy) = if shift { (d.x + d.y, 0.0) } else { (d.x, d.y) };
            let factor = (dy / 200.0).exp() * zd;
            if (factor - 1.0).abs() > 1e-4 {
                let at = v.t_of(hp.x);
                new_zoom = (v.zoom * factor).clamp(1.0, MAX_ZOOM);
                new_t0 = at - (hp.x - r.left()) / w * (dur / new_zoom);
            }
            if dx != 0.0 {
                new_t0 -= dx / w * (dur / new_zoom);
            }
        }
        if let Some(pt) = pos.filter(|_| self.studio.player.as_ref().is_some_and(|p| p.playing()) && self.studio.part_drag.is_none()) {
            if pt > v.t0 + v.vd * 0.95 || pt < v.t0 {
                new_t0 = pt - v.vd * 0.1;
            }
        }
        if v.zoom > 1.0 {
            let (orr, oresp) = ui.allocate_exact_size(vec2(w, 14.0), Sense::click_and_drag());
            let op = ui.painter_at(orr);
            let ox = |t: f32| orr.left() + t / dur * w;
            for sct in &a.sections {
                op.rect_filled(Rect::from_min_max(pos2(ox(sct.start), orr.top() + 3.0), pos2(ox(sct.end), orr.bottom() - 3.0)), CornerRadius::ZERO, part_color(sct.part).gamma_multiply(0.6));
            }
            let win = Rect::from_min_max(pos2(ox(v.t0), orr.top()), pos2(ox(v.t0 + v.vd), orr.bottom()));
            op.rect_stroke(win, CornerRadius::same(3), Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Inside);
            if let Some(pp) = oresp.interact_pointer_pos().filter(|_| oresp.dragged() || oresp.clicked()) {
                new_t0 = (pp.x - orr.left()) / w * dur - v.vd / 2.0;
            }
            if oresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        (new_zoom, new_t0)
    }

    fn set_view(&mut self, ui: &Ui, v: &View, zoom: f32, t0: f32) {
        if zoom != v.zoom || t0 != v.t0 {
            self.studio.zoom = zoom;
            self.studio.view_t0 = t0.clamp(0.0, (v.dur - v.dur / zoom).max(0.0));
            ui.ctx().request_repaint();
        }
    }

    /// Before the song is made: the chart with each chord in a box to drag
    /// (finger or mouse) onto the syllable where it really changes.
    fn studio_placing(&mut self, ui: &mut Ui, now: f64) {
        let Some(mut text) = self.studio.placing.take() else { return };
        Frame::default().fill(Color32::from_rgb(0x2B, 0x26, 0x18)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr("Confira os acordes: arraste-os para a sílaba onde mudam, clique por cima de uma sílaba para adicionar um e no × para remover. Pode ouvir a gravação enquanto acerta.")).size(15.0).color(Color32::from_rgb(0xFF, 0xE0, 0xA0)));
        });
        ui.add_space(6.0);
        let mut done = false;
        let mut back = false;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, tr("Está certo, criar a música"), APP_COLOR) {
                done = true;
            }
            if ui.add(egui::Button::new(tr("Voltar")).min_size(vec2(110.0, 34.0))).clicked() {
                back = true;
            }
            let playing = self.studio.player.as_ref().is_some_and(|p| p.playing());
            if ui.add(egui::Button::new(if playing { tr("Parar") } else { tr("Ouvir") }).min_size(vec2(110.0, 34.0))).clicked() {
                self.studio_play(None);
            }
            ui.add_space(12.0);
            let keys = !ui.ctx().wants_keyboard_input();
            self.studio.place_hist.buttons(ui, &mut text, keys);
        });
        ui.add_space(6.0);
        // the recording: where it is playing (click to play from there), zoom
        let pos = self.studio.player.as_ref().filter(|pl| pl.loaded.is_some()).map(|pl| pl.position().0);
        let mut sung = None;
        if let Some(a) = self.studio.result.take() {
            let (v, resp) = self.paint_timeline(ui, &a, pos);
            let (mut zoom, mut t0) = self.timeline_wheel(ui, &resp, &v, &a, pos);
            if resp.clicked() {
                if let Some(pp) = resp.interact_pointer_pos() {
                    self.studio_play(Some(v.t_of(pp.x)));
                }
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(pt) = pos {
                    ui.label(RichText::new(format!("{} / {}", mmss(pt), mmss(v.dur))).color(DARK_LABEL));
                }
                ui.label(RichText::new(tr("Clique na onda para ouvir a partir daí; a palavra cantada fica marcada a amarelo.")).size(12.0).color(DARK_LABEL));
                ui.add_space(12.0);
                zoom_buttons(ui, &v, &mut zoom, &mut t0);
            });
            self.set_view(ui, &v, zoom, t0);
            // the word being sung, while playing
            if let Some(pt) = pos.filter(|_| self.studio.player.as_ref().is_some_and(|p| p.playing())) {
                let heard: Vec<(String, f32, f32)> = a.words.iter().map(|w| (w.text.clone(), w.start, w.end)).collect();
                sung = super::chordmove::sung_at(&super::chordmove::word_times(&text, &heard), pt);
                ui.ctx().request_repaint();
            }
            self.studio.result = Some(a);
            ui.add_space(6.0);
        }
        egui::ScrollArea::both().id_salt("studio_placing").auto_shrink([false, false]).min_scrolled_height(300.0).show(ui, |ui| {
            Frame::default().fill(Color32::from_rgb(0xF4, 0xF4, 0xF4)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let before = text.clone();
                if super::chordmove::editor_singing(ui, "studio", &mut text, false, sung) {
                    self.studio.place_hist.changed(before, now, None);
                }
                // a chord touched: the recording plays from a moment before it
                if let Some((line, at)) = super::chordmove::take_picked(ui, "studio") {
                    let t = self.studio.result.as_ref().and_then(|a| {
                        let heard: Vec<(String, f32, f32)> = a.words.iter().map(|w| (w.text.clone(), w.start, w.end)).collect();
                        super::chordmove::time_of_letter(&super::chordmove::word_times(&text, &heard), line, at)
                    });
                    if let Some(t) = t {
                        self.studio_play(Some((t - 1.0).max(0.0)));
                    }
                }
            });
        });
        if done {
            self.studio_create(now, text);
        } else if back {
            if let Some(p) = &mut self.studio.placed {
                p.1 = text;
            }
        } else {
            self.studio.placing = Some(text);
        }
    }

    fn studio_review(&mut self, ui: &mut Ui, now: f64) {
        // the space bar plays and pauses (unless a text box is being typed in)
        if !ui.ctx().wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space)) {
            self.studio_play(None);
        }
        if self.studio.placing.is_some() {
            self.studio_placing(ui, now);
            return;
        }
        let Some(mut a) = self.studio.result.take() else { return };
        let dur = a.duration.max(0.1);
        // for undo: the parts and words as the frame began
        let start = (a.sections.clone(), a.words.clone(), self.studio.lyrics_used);
        // a whole drag is one step, kept when it ends
        let mut dragged = None;
        let mut undone = false;
        // facts and names
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Título"));
            ui.add(egui::TextEdit::singleline(&mut self.studio.title).desired_width(260.0));
            ui.label(tr("Artista"));
            ui.add(egui::TextEdit::singleline(&mut self.studio.artist).desired_width(200.0));
            ui.add_space(12.0);
            ui.label(RichText::new(crate::tf!("Tom {k}  ·  {t} BPM  ·  {m}/4", k = studio::key_name(a.key), t = a.tempo.round() as i32, m = a.meter)).size(15.0).color(APP_COLOR));
            ui.add_space(8.0);
            ui.label(tr("Tom"));
            if ui.small_button("−").on_hover_text(tr("Um semitom abaixo")).clicked() {
                studio::transpose(&mut a, -1);
            }
            if ui.small_button("+").on_hover_text(tr("Um semitom acima")).clicked() {
                studio::transpose(&mut a, 1);
            }
            if ui.small_button(tr("Relativa")).on_hover_text(tr("Trocar entre maior e relativa menor")).clicked() {
                studio::relative_key(&mut a);
            }
            ui.add_space(6.0);
            ui.label("BPM");
            if ui.small_button("½").on_hover_text(tr("Meio tempo")).clicked() {
                studio::halve_tempo(&mut a);
            }
            if ui.small_button("×2").on_hover_text(tr("Dobro do tempo")).clicked() {
                studio::double_tempo(&mut a);
            }
            if ui.small_button("−1").on_hover_text(tr("Diminuir um BPM")).clicked() {
                studio::nudge_tempo(&mut a, -1.0);
            }
            if ui.small_button("+1").on_hover_text(tr("Aumentar um BPM")).clicked() {
                studio::nudge_tempo(&mut a, 1.0);
            }
            ui.add_space(6.0);
            ui.label(tr("Compasso"));
            for m in [3usize, 4] {
                if ui.selectable_label(a.meter == m, format!("{m}/4")).clicked() {
                    studio::set_meter(&mut a, m);
                }
            }
        });
        ui.add_space(6.0);
        // the question
        let chorus: Vec<Section> = a.sections.iter().filter(|s| s.part == Part::Chorus).cloned().collect();
        let banner = |ui: &mut Ui, text: &str| {
            Frame::default().fill(Color32::from_rgb(0x2B, 0x26, 0x18)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(text).size(15.0).color(Color32::from_rgb(0xFF, 0xE0, 0xA0)));
            });
        };
        if let Some(c) = &self.studio.cut {
            banner(ui, c);
        }
        if !self.studio.chorus_answered && !chorus.is_empty() {
            let times: Vec<String> = chorus.iter().map(|s| format!("{}–{}", mmss(s.start), mmss(s.end))).collect();
            banner(ui, &crate::tf!("Acho que o refrão é a parte a laranja ({t}). Está certo?", t = times.join(", ")));
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, tr("Sim, é o refrão"), APP_COLOR) {
                    self.studio.chorus_answered = true;
                }
                if ui.add(egui::Button::new(tr("Ouvir")).min_size(vec2(80.0, 32.0))).clicked() {
                    let t = chorus[0].start;
                    self.studio_play(Some(t));
                }
                if ui.add(egui::Button::new(tr("Não, vou marcá-lo eu")).min_size(vec2(160.0, 32.0))).clicked() {
                    for s in a.sections.iter_mut().filter(|s| s.part == Part::Chorus) {
                        s.part = Part::Verse;
                    }
                    self.studio.chorus_answered = true;
                    self.studio.note = Some(tr("Arraste com o rato sobre a onda, no sítio do refrão, e carregue em «Refrão».").into());
                }
            });
        } else if chorus.is_empty() && !a.chorus_found && !a.words.is_empty() && self.studio.note.is_none() {
            banner(ui, tr("Não encontrei um refrão que se repita. Se houver, arraste com o rato sobre a onda nesse sítio e carregue em «Refrão»."));
        } else {
            banner(ui, self.studio.note.as_deref().unwrap_or(tr("Na faixa colorida, arraste uma parte ou a sua borda para a mudar de sítio ou de tamanho: as do lado encolhem ou crescem com ela. Clique numa parte para a escolher inteira, ou arraste sobre a onda para escolher um trecho e dizer que parte é.")));
        }
        ui.add_space(8.0);

        // the timeline (zoomed: `vd` seconds shown from `t0`)
        let pos = self.studio.player.as_ref().filter(|pl| pl.loaded.is_some()).map(|pl| pl.position().0);
        let (v, resp) = self.paint_timeline(ui, &a, pos);
        let band = v.band;
        #[cfg(test)]
        {
            self.studio.band_at = Some(band);
        }
        let x_of = |t: f32| v.x_of(t);
        let t_of = |x: f32| v.t_of(x);
        // mouse: in the coloured band, drag a part or its edge (the parts next
        // to it follow); below it, drag = choose a stretch; click on the band =
        // that part; click below = play from there
        let snap = |t: f32| a.beats.iter().copied().min_by(|x, y| (x - t).abs().partial_cmp(&(y - t).abs()).unwrap_or(std::cmp::Ordering::Equal)).filter(|b| (b - t).abs() < 0.6).unwrap_or(t);
        let grab_at = |pp: egui::Pos2| -> Option<studio::PartGrab> {
            if !band.contains(pp) {
                return None;
            }
            // an edge within 6 px; where two parts touch, the left one's end
            let near = |t: f32| (x_of(t) - pp.x).abs() <= 6.0;
            for (i, s) in a.sections.iter().enumerate() {
                if near(s.end) {
                    return Some(studio::PartGrab::End(i));
                }
                if near(s.start) && !(i > 0 && (a.sections[i - 1].end - s.start).abs() < 0.05) {
                    return Some(studio::PartGrab::Start(i));
                }
            }
            let t = t_of(pp.x);
            a.sections.iter().position(|s| t >= s.start && t < s.end).map(studio::PartGrab::Move)
        };
        if let Some(hp) = resp.hover_pos() {
            match (self.studio.part_drag.as_ref().map(|d| d.0), grab_at(hp)) {
                (Some(studio::PartGrab::Move(_)), _) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing),
                (Some(_), _) | (None, Some(studio::PartGrab::Start(_) | studio::PartGrab::End(_))) => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal),
                (None, Some(studio::PartGrab::Move(_))) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                _ => {}
            }
        }
        if resp.drag_started() {
            // where the button went down, not where the drag was noticed
            if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                match grab_at(pp) {
                    Some(g) => {
                        self.studio.part_drag = Some((g, t_of(pp.x), a.sections.clone()));
                        self.studio.offer = None;
                    }
                    None => self.studio.drag_from = Some(t_of(pp.x)),
                }
            }
        }
        if let (Some((g, from, orig)), Some(pp)) = (&self.studio.part_drag, resp.interact_pointer_pos()) {
            if resp.dragged() || resp.drag_stopped() {
                a.sections = studio::drag_part(orig, *g, t_of(pp.x) - from, dur, snap);
                self.studio.selection = None;
            }
        }
        if let Some((_, _, orig)) = self.studio.part_drag.take_if(|_| resp.drag_stopped()) {
            dragged = Some(orig);
            self.studio.note = Some(tr("Pode continuar a arrastar as partes e as bordas; as do lado acompanham.").into());
        }
        if let (Some(from), Some(pp)) = (self.studio.drag_from, resp.interact_pointer_pos()) {
            if resp.dragged() {
                let to = t_of(pp.x);
                self.studio.selection = Some((from.min(to), from.max(to)));
            }
        }
        if resp.drag_stopped() {
            self.studio.drag_from = None;
            // edges on the nearest beat
            if let Some((s, e)) = self.studio.selection {
                let (s, e) = (snap(s), snap(e));
                self.studio.selection = if e - s > 0.4 { Some((s, e)) } else { None };
            }
        }
        if resp.clicked() {
            if let Some(pp) = resp.interact_pointer_pos() {
                let t = t_of(pp.x);
                if band.contains(pp) {
                    self.studio.selection = a.sections.iter().find(|s| t >= s.start && t < s.end).map(|s| (s.start, s.end));
                } else {
                    self.studio_play(Some(t));
                }
            }
        }
        let (mut new_zoom, mut new_t0) = self.timeline_wheel(ui, &resp, &v, &a, pos);
        // transport
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let playing = self.studio.player.as_ref().is_some_and(|p| p.playing());
            if ui.add(egui::Button::new(RichText::new(if playing { tr("⏸ Pausa") } else { tr("▶ Ouvir") }).size(15.0)).min_size(vec2(100.0, 32.0))).clicked() {
                self.studio_play(None);
            }
            if let Some(pt) = pos {
                ui.label(RichText::new(format!("{} / {}", mmss(pt), mmss(dur))).color(DARK_LABEL));
            }
            ui.label(RichText::new(tr("Clique na onda para ouvir a partir daí.")).size(12.0).color(DARK_LABEL));
            ui.add_space(12.0);
            zoom_buttons(ui, &v, &mut new_zoom, &mut new_t0);
            ui.add_space(12.0);
            // a new part: two bars from where the song is (or what is shown),
            // to say what it is and stretch by dragging its edges
            if ui.button(tr("+ Nova parte")).on_hover_text(tr("Escolhe dois compassos a partir de onde a música vai; diga que parte é (ou dê-lhe um nome) e depois arraste as bordas")).clicked() {
                let bar = if a.tempo > 0.0 { 60.0 / a.tempo * a.meter.max(1) as f32 } else { 2.0 };
                let from = snap(pos.unwrap_or(v.t0 + v.vd * 0.25).clamp(0.0, (dur - bar).max(0.0)));
                let to = snap((from + 2.0 * bar).min(dur));
                self.studio.selection = Some((from, to));
                self.studio.note = Some(tr("Escolhido um trecho de dois compassos: diga em baixo que parte é. Também pode arrastar sobre a onda para escolher outro trecho.").into());
            }
            ui.add_space(8.0);
            let mut cur = (a.sections.clone(), a.words.clone(), self.studio.lyrics_used);
            let keys = !ui.ctx().wants_keyboard_input() && self.studio.part_drag.is_none();
            if self.studio.parts_hist.buttons(ui, &mut cur, keys) {
                (a.sections, a.words, self.studio.lyrics_used) = cur;
                self.studio.note = None;
                undone = true;
                self.studio.selection = None;
                self.studio.offer = None;
            }
        });
        self.set_view(ui, &v, new_zoom, new_t0);
        // what is the chosen stretch?
        if let Some((s, e)) = self.studio.selection {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(crate::tf!("Trecho {a}–{b}: é", a = mmss(s), b = mmss(e))).size(15.0).color(Color32::WHITE));
                // the usual parts, then the ones the person named
                let kinds: Vec<Part> = Part::ALL.iter().copied().chain((0..a.part_names.len()).map(|i| Part::Custom(i as u8))).collect();
                for part in kinds {
                    let label = part.title(&a.part_names, |n| tr(n).to_string());
                    let b = egui::Button::new(RichText::new(label).size(14.0).color(Color32::BLACK)).fill(part_color(part)).min_size(vec2(70.0, 30.0));
                    if ui.add(b).clicked() {
                        // only the stretch chosen changes; the other places where the
                        // part seems to come back are offered, not marked
                        studio::set_part(&mut a.sections, s, e, part);
                        let joined = a.sections.iter().any(|x| x.part == part && x.start <= s + 0.05 && x.end >= e - 0.05 && (x.start < s - 0.05 || x.end > e + 0.05));
                        self.studio.offer = None;
                        if matches!(part, Part::Chorus | Part::PreChorus) && !joined {
                            let others: Vec<(f32, f32)> = similar_ranges(&a, s, e).into_iter().filter(|(os, oe)| !a.sections.iter().any(|x| x.part == part && x.start <= os + 0.5 && x.end >= oe - 0.5)).collect();
                            if !others.is_empty() {
                                self.studio.offer = Some((part, others));
                            }
                        }
                        if part == Part::Chorus {
                            self.studio.chorus_answered = true;
                        }
                        self.studio.note = None;
                        self.studio.selection = None;
                    }
                }
                // a part of a kind not on the list ("Interlúdio", "Rap"…)
                ui.add(egui::TextEdit::singleline(&mut self.studio.new_part).hint_text(tr("Outra parte…")).desired_width(120.0));
                let name = self.studio.new_part.trim().to_string();
                if ui.add_enabled(!name.is_empty() && a.part_names.len() < 40, egui::Button::new(tr("Marcar com este nome"))).clicked() {
                    let i = match a.part_names.iter().position(|n| n.to_lowercase() == name.to_lowercase()) {
                        Some(i) => i,
                        None => {
                            a.part_names.push(name.clone());
                            a.part_names.len() - 1
                        }
                    };
                    studio::set_part(&mut a.sections, s, e, Part::Custom(i as u8));
                    self.studio.new_part.clear();
                    self.studio.offer = None;
                    self.studio.selection = None;
                    self.studio.note = None;
                }
                if ui.button(tr("Ouvir o trecho")).clicked() {
                    self.studio_play(Some(s));
                }
                // a whole part chosen: it can go (the part before takes its place)
                if let Some(i) = a.sections.iter().position(|p| (p.start - s).abs() < 0.05 && (p.end - e).abs() < 0.05).filter(|_| a.sections.len() > 1) {
                    if ui.button(tr("Apagar esta parte")).clicked() {
                        studio::remove_part(&mut a.sections, i);
                        self.studio.offer = None;
                        self.studio.selection = None;
                        self.studio.note = Some(tr("Parte apagada: a parte do lado ocupou o lugar dela.").into());
                    }
                }
            });
        }
        // the other places offered after marking a chorus
        if let Some((part, others)) = self.studio.offer.clone() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let times: Vec<String> = others.iter().map(|(a, b)| format!("{}–{}", mmss(*a), mmss(*b))).collect();
                ui.label(RichText::new(crate::tf!("Parece voltar em {t}.", t = times.join(", "))).color(Color32::WHITE));
                if ui.add(egui::Button::new(RichText::new(crate::tf!("Marcar também como {p}", p = tr(part.name()))).color(Color32::BLACK)).fill(part_color(part))).clicked() {
                    for (os, oe) in &others {
                        studio::set_part(&mut a.sections, *os, *oe, part);
                    }
                    self.studio.offer = None;
                }
                if ui.button(tr("Não")).clicked() {
                    self.studio.offer = None;
                }
            });
        }
        ui.add_space(8.0);
        // the right lyrics
        egui::CollapsingHeader::new(if self.studio.lyrics_used && self.studio.lyrics_from_video { tr("Letra (da descrição do vídeo)") } else if self.studio.lyrics_used && self.studio.lyrics_web.is_some() { tr("Letra (encontrada na internet)") } else if self.studio.lyrics_used { tr("Letra (a sua)") } else if ui.available_width() < 460.0 { tr("Letra (opcional)") } else { tr("Tem a letra certa? Cole-a aqui ou procure-a online") }).id_salt("studio_lyrics").default_open(false).show(ui, |ui| {
            ui.label(RichText::new(tr("Uma linha por verso e uma linha em branco entre as partes (pode escrever o nome da parte por cima, ex.: «Refrão:»). Cada palavra é encaixada no sítio onde foi cantada.")).size(12.0).color(DARK_LABEL));
            egui::ScrollArea::vertical().id_salt("studio_lyrics_text").max_height(160.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.studio.lyrics).desired_rows(6).desired_width(f32::INFINITY));
            });
            let chosen = self.studio_lyrics_search(ui);
            ui.horizontal_wrapped(|ui| {
                if (primary_button(ui, tr("Usar esta letra"), APP_COLOR) || chosen) && !self.studio.lyrics.trim().is_empty() {
                    use_lyrics(&mut a, &self.studio.heard, &self.studio.lyrics);
                    self.studio.lyrics_used = true;
                    self.studio.offer = None;
                    self.studio.chorus_answered = !a.chorus_found;
                    self.studio.note = None;
                    self.studio.selection = None;
                }
                if self.studio.lyrics_used && ui.button(tr("Voltar à letra que ouvi")).clicked() {
                    use_lyrics(&mut a, &self.studio.heard, "");
                    self.studio.lyrics_used = false;
                    self.studio.offer = None;
                    self.studio.chorus_answered = !a.chorus_found;
                    self.studio.note = None;
                    self.studio.selection = None;
                }
            });
        });
        ui.add_space(6.0);
        // the chart as it will be
        let text = studio::chart(&a, &self.studio.title, &self.studio.artist, |p| p.title(&a.part_names, |n| tr(n).to_string()));
        let mut keep = true;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, tr("Criar a música"), APP_COLOR) {
                // first the check of where the chords fall (or to put them by hand)
                if a.chords.is_empty() && a.words.is_empty() {
                    self.studio_create(now, text.clone());
                    keep = false;
                } else {
                    self.studio_stop_sound();
                    // the chords put by hand before are still there, if the chart is the same
                    // (the title may have been corrected meanwhile)
                    let split = |t: &str| {
                        let l: Vec<&str> = t.split('\n').collect();
                        let n = crate::formats::body_start(t);
                        (l[..n].join("\n"), l[n..].join("\n"))
                    };
                    match self.studio.placed.as_ref().filter(|p| split(&p.0).1 == split(&text).1) {
                        Some(p) => {
                            // an undo would bring the old title back
                            if split(&p.0).0 != split(&text).0 {
                                self.studio.place_hist.clear();
                            }
                            self.studio.placing = Some(format!("{}\n{}", split(&text).0, split(&p.1).1));
                        }
                        None => {
                            self.studio.placing = Some(text.clone());
                            self.studio.placed = Some((text.clone(), text.clone()));
                            self.studio.place_hist.clear();
                        }
                    }
                }
            }
            if ui.add(egui::Button::new(tr("Analisar outra gravação")).min_size(vec2(170.0, 34.0))).clicked() {
                self.studio_stop_sound();
                self.studio.drop_band();
                let (lang, keep_band) = (self.studio.lang, self.studio.keep_band);
                self.studio = StudioState { open: true, lang, keep_band, ..Default::default() };
                keep = false;
            }
            ui.label(RichText::new(tr("Depois pode corrigir a letra e os acordes no editor, como em qualquer música.")).size(12.0).color(DARK_LABEL));
        });
        ui.add_space(6.0);
        Frame::default().fill(Color32::from_rgb(0xEE, 0xEE, 0xEE)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&text).font(FontId::monospace(14.0)).color(Color32::from_gray(25)));
        });
        if !undone && self.studio.part_drag.is_none() {
            let start = (dragged.unwrap_or(start.0), start.1, start.2);
            let now_state = (a.sections.clone(), a.words.clone(), self.studio.lyrics_used);
            self.studio.parts_hist.watch(&start, &now_state, now, None);
        }
        if keep {
            self.studio.result = Some(a);
        }
    }
}
