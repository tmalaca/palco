//! The song on screen: scrolling view, pages, swipes and the chart's layout.

use super::*;

/// A song laid out as one long column (content coordinates from the top).
pub(super) struct SongLayout {
    pub(super) ops: Vec<Op>,
    pub(super) height: f32,
    /// (name, top, bottom) of every section
    pub(super) sections: Vec<(String, f32, f32)>,
    pub(super) diagrams: Vec<(Rect, String)>,
    /// top of every line (where a page may be cut)
    pub(super) rows: Vec<f32>,
    /// where every blank line (a break between stanzas) starts
    pub(super) breaks: Vec<f32>,
}

impl PalcoApp {
    /// Swipe left/right on the page to go to the next/previous song.
    pub(super) fn swipe(&mut self, ctx: &egui::Context, page: Rect, now: f64) {
        if self.drawing || self.songs_open || self.panel.is_some() {
            self.swipe_origin = None;
            return;
        }
        let (pressed, released, origin, pos) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_released(), i.pointer.press_origin(), i.pointer.latest_pos()));
        if pressed {
            self.swipe_origin = origin.filter(|o| page.contains(*o));
            self.swipe_last = self.swipe_origin;
        }
        // On touch the position is already gone in the frame the finger
        // lifts, so keep the last one seen.
        if pos.is_some() && self.swipe_origin.is_some() {
            self.swipe_last = pos;
        }
        if released {
            if let (Some(o), Some(p)) = (self.swipe_origin.take(), pos.or(self.swipe_last.take())) {
                let (dx, dy) = (p.x - o.x, p.y - o.y);
                if dx.abs() > 140.0 && dy.abs() < dx.abs() * 0.4 {
                    if self.page_mode_on() {
                        self.turn_page(if dx < 0.0 { 1 } else { -1 }, now);
                    } else {
                        self.step_song(if dx < 0.0 { 1 } else { -1 }, now);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ viewer

    pub(super) fn viewer(&mut self, ctx: &egui::Context, now: f64) {
        let low = self.s().low_light;
        let page_bg = if low { Color32::BLACK } else { PAGE_BG };
        egui::CentralPanel::default().frame(Frame::default().fill(page_bg)).show(ctx, |ui| {
            let Some(song) = self.current_song() else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(tr("Nenhuma música selecionada\nToque em \"Músicas\" para escolher")).color(EMPTY_TEXT).size(18.0));
                });
                return;
            };
            self.sheet.active = false;
            if Self::has_sheet(&song) && !self.drawing {
                self.sheet_view(ui, &song, now);
                return;
            }
            let parsed = song::parse(&song.text);
            let parsed = if self.s().follow_flow { song::apply_flow(&parsed).unwrap_or(parsed) } else { parsed };
            if self.s().stage_mode && !self.drawing {
                self.stage_view(ui, &song, &parsed, now);
                return;
            }
            if self.page_mode_on() {
                self.page_view(ui, &song, &parsed, now);
                return;
            }
            let mut sa = ScrollArea::vertical().id_salt("viewer").auto_shrink([false, false]).drag_to_scroll(!self.drawing);
            if let Some(y) = self.set_scroll.take() {
                let max = (self.content_h - self.view_h).max(0.0);
                sa = sa.vertical_scroll_offset(y.clamp(0.0, max));
            }
            let out = sa.show(ui, |ui| {
                let avail = ui.available_width();
                let wide = avail >= WIDE;
                let margin = if wide { 36.0 } else { 18.0 };
                let content_w = (avail - margin * 2.0).min(900.0);
                let left = ui.max_rect().left() + (avail - content_w) / 2.0;
                let top = ui.max_rect().top();
                let SongLayout { ops, height, sections, diagrams, .. } = self.layout_song(ui, &song, &parsed, content_w, 1.0);
                let sense = if self.drawing { Sense::click_and_drag() } else { Sense::click() };
                let (rect, resp) = ui.allocate_exact_size(vec2(avail, height + 80.0), sense);
                let painter = ui.painter_at(rect);
                let origin = pos2(left, top);
                if let Some(i) = self.selected_section {
                    if let Some((_, y0, y1)) = sections.get(i) {
                        let bar = Rect::from_min_max(pos2(left - 12.0, origin.y + y0), pos2(left - 7.0, origin.y + y1));
                        painter.rect_filled(bar, CornerRadius::same(2), section_color());
                    }
                }
                for op in ops {
                    op.paint(&painter, origin.to_vec2());
                }
                let fg = if low { Color32::from_gray(225) } else { Color32::from_gray(30) };
                let inst = self.s().diagram_instrument;
                for (r, n) in &diagrams {
                    extras::draw_diagram(&painter, r.translate(origin.to_vec2()), n, inst, fg, APP_COLOR);
                }
                self.paint_strokes(&painter, &song, origin);
                self.handle_pen(&resp, origin);
                if resp.clicked() && !self.drawing {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let ly = p.y - origin.y;
                        let hit = sections.iter().position(|(_, y0, y1)| ly >= *y0 && ly <= *y1);
                        let rel = (ly - self.scroll_offset) / self.view_h.max(1.0);
                        if let Some(i) = hit.filter(|_| p.x < left + content_w * 0.5) {
                            self.selected_section = Some(i);
                            // OpenSong hybrid: a tapped section goes to the projector
                            self.present_follow_section(i, 0);
                        } else if rel < 0.25 {
                            self.set_scroll = Some(self.scroll_offset - self.view_h * self.s().scroll_percentage);
                        } else if rel > 0.75 {
                            self.set_scroll = Some(self.scroll_offset + self.view_h * self.s().scroll_percentage);
                        } else {
                            self.full_screen = !self.full_screen;
                        }
                    }
                }
                sections
            });
            self.sections_y = out.inner;
            self.swipe(ctx, out.inner_rect, now);
            self.scroll_offset = out.state.offset.y;
            self.content_h = out.content_size.y;
            self.view_h = out.inner_rect.height();

            // autoscroll: linear over the song's duration
            if self.auto.running {
                let t = (now - self.auto.start) as f32 - self.auto.delay;
                let max = (self.content_h - self.view_h).max(0.0);
                if t >= 0.0 && max > 0.0 {
                    let speed = max / self.auto.duration.max(1) as f32;
                    let y = self.auto.from + speed * t;
                    if y >= max {
                        self.auto.running = false;
                        self.set_scroll = Some(max);
                    } else {
                        self.set_scroll = Some(y);
                    }
                } else if max <= 0.0 && t >= 0.0 {
                    self.auto.running = false;
                }
                ctx.request_repaint();
            }
        });
    }

    /// Page view (or stage mode, whose pages are sections) is on, and not
    /// while drawing, which needs the long page.
    pub(super) fn page_mode_on(&self) -> bool {
        (self.s().page_mode || self.s().stage_mode) && !self.drawing
    }

    /// Go one page forward or back; past the last/first page, to the
    /// next/previous song.
    pub(super) fn turn_page(&mut self, dir: i32, now: f64) {
        if self.sheet.active {
            self.sheet_turn(dir, now);
            return;
        }
        if dir > 0 {
            if self.page + 1 < self.page_count {
                self.page += 1;
            } else {
                self.step_song(1, now);
            }
        } else if self.page > 0 {
            self.page -= 1;
        } else {
            let before = self.current;
            self.page = usize::MAX;
            self.step_song(-1, now);
            if self.current == before {
                self.page = 0;
            }
        }
    }

    /// SongbookPro-style pages: sections fill columns of the screen's height
    /// (never cut in two unless taller than a column), columns make pages.
    pub(super) fn page_view(&mut self, ui: &mut Ui, song: &Song, parsed: &Parsed, now: f64) {
        let full = ui.max_rect();
        let wide = full.width() >= WIDE;
        let margin = if wide { 36.0 } else { 16.0 };
        let gap = 40.0;
        let footer = 30.0;
        let area = Rect::from_min_max(pos2(full.left() + margin, full.top() + 8.0), pos2(full.right() - margin, full.bottom() - footer));
        let ncols = crate::pages::column_count(self.s().page_columns, area.width(), area.height());
        let col_w = ((area.width() - gap * (ncols as f32 - 1.0)) / ncols as f32).min(900.0);
        let col_h = area.height();
        // "Fit to one page": the largest text size (down to 45 %) that needs one page
        let mut mul = 1.0;
        if self.s().fit_page {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (song.text.as_str(), song.zoom.map(f32::to_bits), col_w as i32, col_h as i32, ncols, serde_json::to_string(self.s()).unwrap_or_default()).hash(&mut h);
            let key = h.finish();
            mul = match self.fit_cache {
                Some((k, m)) if k == key => m,
                _ => {
                    let pages_at = |m: f32| -> usize {
                        let l = self.layout_song(ui, song, parsed, col_w, m);
                        let starts: Vec<f32> = l.sections.iter().map(|s| s.1 - 4.0).collect();
                        crate::pages::columns(&crate::pages::blocks(&starts, l.height), &l.rows, col_h).len().div_ceil(ncols)
                    };
                    let m = if pages_at(1.0) <= 1 {
                        1.0
                    } else {
                        let (mut lo, mut hi) = (0.45_f32, 1.0_f32);
                        for _ in 0..7 {
                            let mid = (lo + hi) / 2.0;
                            if pages_at(mid) <= 1 {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        lo
                    };
                    self.fit_cache = Some((key, m));
                    m
                }
            };
        }
        let l = self.layout_song(ui, song, parsed, col_w, mul);
        let starts: Vec<f32> = l.sections.iter().map(|s| s.1 - 4.0).collect();
        let cols = crate::pages::columns(&crate::pages::blocks(&starts, l.height), &l.rows, col_h);
        let pages = cols.len().div_ceil(ncols).max(1);
        self.page_count = pages;
        self.page_starts = cols.iter().step_by(ncols).map(|c| c.y0).collect();
        self.page = self.page.min(pages - 1);
        self.sections_y = l.sections.clone();

        let resp = ui.interact(full, Id::new("page_view"), Sense::click());
        let painter = ui.painter_at(full);
        let total_w = col_w * ncols as f32 + gap * (ncols as f32 - 1.0);
        let x0 = area.left() + (area.width() - total_w) / 2.0;
        let low = self.s().low_light;
        let fg = if low { Color32::from_gray(225) } else { Color32::from_gray(30) };
        let inst = self.s().diagram_instrument;
        for (k, col) in cols.iter().skip(self.page * ncols).take(ncols).enumerate() {
            let cx = x0 + k as f32 * (col_w + gap);
            let rect = Rect::from_min_size(pos2(cx, area.top()), vec2(col_w, col.y1 - col.y0));
            // a little room for the bold offset and chord boxes
            let clip = painter.with_clip_rect(rect.expand2(vec2(6.0, 0.0)).intersect(full));
            let off = vec2(cx, area.top() - col.y0);
            for op in &l.ops {
                let y = match op {
                    Op::Text { pos, .. } | Op::Galley { pos, .. } => pos.y,
                    Op::Rect { rect, .. } => rect.top(),
                };
                if y >= col.y0 - 1.0 && y < col.y1 {
                    op.clone().paint(&clip, off);
                }
            }
            for (r, n) in &l.diagrams {
                if r.top() >= col.y0 - 1.0 && r.top() < col.y1 {
                    extras::draw_diagram(&clip, r.translate(off), n, inst, fg, APP_COLOR);
                }
            }
            self.paint_strokes(&clip, song, pos2(off.x, off.y));
            if k > 0 {
                let lx = cx - gap / 2.0;
                painter.line_segment([pos2(lx, area.top() + 10.0), pos2(lx, area.bottom() - 10.0)], Stroke::new(1.0_f32, Color32::from_black_alpha(if low { 0 } else { 30 })));
            }
        }
        // page number and dots
        if pages > 1 {
            let y = full.bottom() - footer / 2.0;
            let col = if low { Color32::from_gray(150) } else { Color32::from_gray(110) };
            painter.text(pos2(full.center().x, y), Align2::CENTER_CENTER, format!("{} / {}", self.page + 1, pages), FontId::proportional(14.0), col);
            let n = pages.min(12);
            for i in 0..n {
                let c = if i == self.page { APP_COLOR } else { col.gamma_multiply(0.5) };
                painter.circle_filled(pos2(full.center().x + 34.0 + i as f32 * 12.0, y), 3.5, c);
            }
        }
        // MobileSheets "Show semi-transparent arrows for page turns"
        if self.s().page_arrows && pages > 1 {
            let c = if low { Color32::from_white_alpha(40) } else { Color32::from_black_alpha(38) };
            let y = full.center().y;
            let st = Stroke::new(5.0_f32, c);
            if self.page > 0 {
                let x = full.left() + 14.0;
                painter.line_segment([pos2(x + 12.0, y - 24.0), pos2(x, y)], st);
                painter.line_segment([pos2(x, y), pos2(x + 12.0, y + 24.0)], st);
            }
            if self.page + 1 < pages {
                let x = full.right() - 14.0;
                painter.line_segment([pos2(x - 12.0, y - 24.0), pos2(x, y)], st);
                painter.line_segment([pos2(x, y), pos2(x - 12.0, y + 24.0)], st);
            }
        }
        // taps: left third back, right third forward, middle full screen
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let rel = (p.x - full.left()) / full.width().max(1.0);
                if rel < 0.3 {
                    self.turn_page(-1, now);
                } else if rel > 0.7 {
                    self.turn_page(1, now);
                } else {
                    self.full_screen = !self.full_screen;
                }
            }
        }
        self.swipe(ui.ctx(), full, now);
        // autoscroll has nothing to scroll in page view
        self.auto.running = false;
    }

    /// Lay the chart out for `width` points: paint operations, total height
    /// and the y-range of every section.
    pub(super) fn layout_song(&self, ui: &Ui, song: &Song, parsed: &Parsed, width: f32, mul: f32) -> SongLayout {
        let s = self.s();
        let low = s.low_light;
        let text_col = if low { Color32::from_rgb(0xF0, 0xF0, 0xF0) } else { Color32::from_rgb(0x10, 0x10, 0x10) };
        let sub_col = if low { Color32::from_gray(170) } else { Color32::from_gray(95) };
        // Default look (as in the original): bold black chord on a teal box.
        let chord_box = s.chord_color == 0 && !low;
        let chord_col = if chord_box {
            Color32::BLACK
        } else if low && s.chord_color == 0 {
            APP_COLOR
        } else {
            CHORD_COLORS[s.chord_color.min(5)].1
        };
        let fam = if s.monospace { FontFamily::Monospace } else { FontFamily::Proportional };
        let sc = song.zoom.unwrap_or(s.font_scale) * mul;
        let mut rows_y: Vec<f32> = Vec::new();
        let lyric_f = FontId::new(21.0 * sc, fam.clone());
        let chord_f = FontId::new(20.0 * sc, fam.clone());
        let label_f = FontId::new(21.0 * sc, fam.clone());
        let opts = self.chord_opts(song, &parsed.meta);
        let (shift, capo_used) = self.display_shift(song, &parsed.meta);
        let measure = |t: &str, f: &FontId| -> f32 { ui.fonts(|fs| fs.layout_no_wrap(t.to_string(), f.clone(), Color32::WHITE).size().x) };
        let lyric_h = ui.fonts(|fs| fs.row_height(&lyric_f));
        let chord_h = ui.fonts(|fs| fs.row_height(&chord_f)) + if chord_box { 6.0 } else { 0.0 };
        let mut ops: Vec<Op> = Vec::new();
        let mut y = 20.0;

        // Header: title and artist on the left; key and tempo/time on the
        // right ("Key of F" / "135 BPM in 4/4" in the original).
        let m = &parsed.meta;
        let mut right: Vec<String> = Vec::new();
        let mut parts: Vec<String> = Vec::new();
        if s.show_metadata {
            if let Some(k) = &m.key {
                let sounding = song::transpose_key(k, shift + if s.capo_modulates_down { capo_used } else { -capo_used }, s.enharmonic);
                let sounding = if s.chord_style == song::ChordStyle::Solfege { song::solfege(&sounding) } else { sounding };
                right.push(crate::tf!("Tom de {sounding}"));
            }
            if capo_used > 0 {
                match &m.key {
                    Some(k) => right.push(crate::tf!("Capo {capo_used} (formas em {})", song::transpose_key(k, shift, s.enharmonic))),
                    None => right.push(crate::tf!("Capo {capo_used}")),
                }
            } else if let Some(c) = m.capo.filter(|c| *c > 0) {
                right.push(crate::tf!("Capo {c}"));
            }
            match (m.tempo, m.time) {
                (Some(t), Some((a, b))) => right.push(crate::tf!("{t:.0} BPM em {a}/{b}")),
                (Some(t), None) => right.push(format!("{t:.0} BPM")),
                (None, Some((a, b))) => right.push(format!("{a}/{b}")),
                _ => {}
            }
            if let Some(d) = m.duration {
                parts.push(crate::tf!("Duração {}", song::format_duration(d)));
            }
        }
        let meta_f = FontId::new(21.0 * sc, fam.clone());
        let meta_h = ui.fonts(|fs| fs.row_height(&meta_f));
        let mut right_w: f32 = 0.0;
        for (i, line) in right.iter().enumerate() {
            let w = measure(line, &meta_f);
            right_w = right_w.max(w);
            ops.push(Op::text(pos2(width - w, y + 4.0 + i as f32 * meta_h), line, meta_f.clone(), text_col));
        }
        let right_bottom = y + 4.0 + right.len() as f32 * meta_h;
        let title_w = if right.is_empty() { width } else { (width - right_w - 24.0).max(width * 0.45) };
        let title_f = FontId::new(34.0 * sc, fam.clone());
        let g = ui.fonts(|fs| fs.layout(m.title.clone(), title_f.clone(), text_col, title_w));
        let th = g.size().y;
        ops.push(Op::Galley { pos: pos2(0.0, y), galley: g, color: text_col, bold: true });
        y += th + 2.0;
        if !m.artist.is_empty() {
            let f = FontId::new(21.0 * sc, fam.clone());
            let g = ui.fonts(|fs| fs.layout(m.artist.clone(), f.clone(), text_col, title_w));
            let h = g.size().y;
            ops.push(Op::Galley { pos: pos2(0.0, y), galley: g, color: text_col, bold: false });
            y += h + 2.0;
        }
        if !parts.is_empty() {
            let f = FontId::new(15.0 * sc, fam.clone());
            let g = ui.fonts(|fs| fs.layout(parts.join("   ·   "), f.clone(), sub_col, title_w));
            let h = g.size().y;
            ops.push(Op::Galley { pos: pos2(0.0, y), galley: g, color: sub_col, bold: false });
            y += h;
        }
        y = y.max(right_bottom);
        y += 10.0;
        y += 14.0;
        if s.show_notes && !song.notes.trim().is_empty() {
            let f = FontId::new(16.0 * sc, FontFamily::Proportional);
            let note_w = width.min(420.0);
            let g = ui.fonts(|fs| fs.layout(song.notes.clone(), f, Color32::from_rgb(0x3A, 0x32, 0x00), note_w - 24.0));
            let h = g.size().y + 20.0;
            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(0.0, y), vec2(note_w, h)), color: Color32::from_rgb(0xFF, 0xF1, 0x76) });
            ops.push(Op::Galley { pos: pos2(12.0, y + 10.0), galley: g, color: Color32::BLACK, bold: false });
            y += h + 16.0;
        }
        // chord diagrams strip
        let mut diagrams: Vec<(Rect, String)> = Vec::new();
        if s.show_diagrams_bar {
            let size = extras::diagram_size(s.diagram_instrument);
            let (mut x, mut row_y) = (0.0, y);
            for n in self.display_chords(song, parsed) {
                if x > 0.0 && x + size.x > width {
                    x = 0.0;
                    row_y += size.y + 12.0;
                }
                diagrams.push((Rect::from_min_size(pos2(x, row_y), size), n));
                x += size.x + 14.0;
            }
            if !diagrams.is_empty() {
                y = row_y + size.y + 18.0;
            }
        }

        let mut sections: Vec<(String, f32, f32)> = Vec::new();
        let mut breaks: Vec<f32> = Vec::new();
        let gap = 0.3 * chord_f.size;
        let inline = s.chord_position == ChordPosition::Inline;
        let (lyrics_only, chords_only) = (s.show_mode == 1, s.show_mode == 2);
        // open section tint: (index in ops, top, colour)
        let mut tint: Option<(usize, f32, Color32)> = None;
        let close_tint = |ops: &mut Vec<Op>, tint: &mut Option<(usize, f32, Color32)>, bottom: f32| {
            if let Some((i, top, c)) = tint.take() {
                if bottom > top {
                    ops.insert(i, Op::Rect { rect: Rect::from_min_max(pos2(-10.0, top - 4.0), pos2(width + 6.0, bottom)), color: c });
                }
            }
        };
        for block in &parsed.blocks {
            match block {
                Block::Blank => {
                    breaks.push(y);
                    y += lyric_h * 0.6
                }
                Block::Section(name) => {
                    if let Some(last) = sections.last_mut() {
                        last.2 = y - 4.0;
                    }
                    close_tint(&mut ops, &mut tint, y - 2.0);
                    if s.section_colors {
                        if let Some(c) = section_tint(name, low) {
                            tint = Some((ops.len(), y + 4.0, c));
                        }
                    }
                    y += 4.0;
                    sections.push((name.clone(), y, y));
                    let shown = if name.ends_with(':') { name.clone() } else { format!("{name}:") };
                    ops.push(Op::Text { pos: pos2(0.0, y), text: shown, font: label_f.clone(), color: text_col, bold: true, italic: false });
                    y += ui.fonts(|fs| fs.row_height(&label_f)) + 4.0;
                }
                Block::Comment(c) => {
                    rows_y.push(y);
                    ops.push(Op::Text { pos: pos2(0.0, y), text: c.clone(), font: lyric_f.clone(), color: sub_col, bold: false, italic: true });
                    y += lyric_h * s.line_spacing;
                }
                Block::Line(line) if chords_only => {
                    // chords only: the line's chords side by side, no words
                    let chords: Vec<String> = line.segs.iter().filter_map(|(c, _)| c.as_ref().map(|c| song::render_chord(c, &opts))).collect();
                    if chords.is_empty() {
                        continue;
                    }
                    rows_y.push(y);
                    let mut x = 0.0;
                    for c in chords {
                        let cw = measure(&c, &chord_f);
                        if x > 0.0 && x + cw > width {
                            x = 0.0;
                            y += chord_h + 6.0;
                        }
                        if chord_box {
                            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(x - 3.0, y), vec2(cw + 6.0, chord_h - 2.0)), color: CHORD_BOX });
                        }
                        ops.push(Op::Text { pos: pos2(x, if chord_box { y + 2.0 } else { y }), text: c, font: chord_f.clone(), color: chord_col, bold: true, italic: false });
                        x += cw + chord_f.size * 1.4;
                    }
                    y += chord_h + 8.0;
                }
                Block::Line(line) => {
                    let fmt = &line.fmt;
                    let lcol = if fmt.instruction { sub_col } else { fmt.color.as_deref().and_then(named_color).unwrap_or(text_col) };
                    // unbreakable tokens (a word, even when a chord sits inside it)
                    let mut tokens: Vec<Vec<(Option<String>, String)>> = Vec::new();
                    for (chord, text) in &line.segs {
                        let chord_txt = if lyrics_only { None } else { chord.as_ref().map(|c| song::render_chord(c, &opts)) };
                        let pieces = split_words(text);
                        for (pi, piece) in pieces.iter().enumerate() {
                            let ch = if pi == 0 { chord_txt.clone() } else { None };
                            let start_new = match tokens.last().and_then(|t| t.last()) {
                                None => true,
                                Some((_, t)) => t.ends_with(char::is_whitespace),
                            };
                            if start_new || piece.starts_with(char::is_whitespace) {
                                tokens.push(vec![(ch, piece.clone())]);
                            } else {
                                tokens.last_mut().unwrap().push((ch, piece.clone()));
                            }
                        }
                    }
                    // flow into rows
                    #[allow(clippy::type_complexity)] // x, chord, words, width
                    let mut rows: Vec<Vec<(f32, Option<String>, String, f32)>> = vec![Vec::new()];
                    let mut x = 0.0;
                    for tok in tokens {
                        let mut parts = Vec::new();
                        let mut w = 0.0;
                        for (ch, t) in tok {
                            let tw = measure(&t, &lyric_f);
                            let cw = ch.as_ref().map(|c| measure(c, &chord_f)).unwrap_or(0.0);
                            let adv = if ch.is_none() {
                                tw
                            } else if inline {
                                cw + 6.0 + tw
                            } else {
                                tw.max(cw + gap + if chord_box { 6.0 } else { 0.0 })
                            };
                            parts.push((w, ch, t, adv));
                            w += adv;
                        }
                        if x > 0.0 && x + w > width {
                            rows.push(Vec::new());
                            x = 0.0;
                        }
                        for (dx, ch, t, adv) in parts {
                            rows.last_mut().unwrap().push((x + dx, ch, t, adv));
                        }
                        x += w;
                    }
                    for row in rows {
                        if row.is_empty() {
                            continue;
                        }
                        rows_y.push(y);
                        let has_chord = !inline && row.iter().any(|p| p.1.is_some());
                        let has_text = row.iter().any(|p| !p.2.trim().is_empty());
                        let ly = y + if has_chord { chord_h } else { 0.0 };
                        if let Some(hl) = fmt.highlight.as_deref().and_then(named_color) {
                            let end = row.last().map(|p| p.0 + p.3).unwrap_or(0.0);
                            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(-4.0, ly - 1.0), vec2(end + 8.0, lyric_h + 2.0)), color: hl.gamma_multiply(0.55) });
                        }
                        for (px, ch, t, _) in &row {
                            let mut tx = *px;
                            if let Some(c) = ch {
                                let cw = measure(c, &chord_f);
                                let cy = if inline { ly + (lyric_h - chord_h) * 0.5 } else { y };
                                if chord_box {
                                    ops.push(Op::Rect { rect: Rect::from_min_size(pos2(*px - 3.0, cy), vec2(cw + 6.0, chord_h - 2.0)), color: CHORD_BOX });
                                }
                                let ty = if chord_box { cy + 2.0 } else { cy };
                                ops.push(Op::Text { pos: pos2(*px, ty), text: c.clone(), font: chord_f.clone(), color: chord_col, bold: true, italic: false });
                                if inline {
                                    tx += cw + 6.0;
                                }
                            }
                            if !t.is_empty() {
                                ops.push(Op::Text { pos: pos2(tx, ly), text: t.clone(), font: lyric_f.clone(), color: lcol, bold: fmt.bold, italic: fmt.italic || fmt.instruction });
                            }
                        }
                        let body_h = if has_text || inline { lyric_h * s.line_spacing } else { 2.0 };
                        y = ly + body_h + 2.0;
                    }
                }
            }
        }
        if let Some(last) = sections.last_mut() {
            last.2 = y;
        }
        close_tint(&mut ops, &mut tint, y);
        SongLayout { ops, height: y + 20.0, sections, diagrams, rows: rows_y, breaks }
    }

    // ------------------------------------------------------------ songs menu
}

/// Background tint for a section (OpenSong "Chorus background", "Bridge background",
/// "Prechorus background"); None for verses and the rest.
fn section_tint(name: &str, low: bool) -> Option<Color32> {
    let n = name.trim().to_lowercase();
    let c = if n.starts_with("pre") || n.starts_with("pré") {
        (0x8C, 0xDC, 0x8C)
    } else if n.starts_with("chorus") || n.starts_with("refr") || n.starts_with("coro") || n.starts_with("estribillo") {
        (0xFF, 0xD8, 0x50)
    } else if n.starts_with("bridge") || n.starts_with("pont") || n.starts_with("puente") {
        (0x8C, 0xBC, 0xFF)
    } else {
        return None;
    };
    Some(if low { Color32::from_rgba_unmultiplied(c.0, c.1, c.2, 34) } else { Color32::from_rgba_unmultiplied(c.0, c.1, c.2, 110) })
}
