//! The song on screen: scrolling view, pages, swipes and the chart's layout.

use super::glow::cue_bars;
use super::media::TRACK_H;
use super::turning::{arriving, fit_chars};
use super::*;

/// A song laid out as one long column (content coordinates from the top).
pub(super) struct SongLayout {
    pub(super) ops: Vec<Op>,
    pub(super) height: f32,
    /// (name, top, bottom) of every section
    pub(super) sections: Vec<(String, f32, f32)>,
    pub(super) diagrams: Vec<(Rect, String)>,
    /// where the key is written in the header (touch it to change it)
    pub(super) key_rect: Option<Rect>,
    /// and the tempo, or the place to set it
    pub(super) tempo_rect: Option<Rect>,
    /// top of every line (where a page may be cut)
    pub(super) rows: Vec<f32>,
    /// where every blank line (a break between stanzas) starts
    pub(super) breaks: Vec<f32>,
    /// lines with a word broken for being wider than the page
    pub(super) torn: Vec<f32>,
}

/// Between the columns of a page.
const COLUMN_GAP: f32 = 40.0;

impl PalcoApp {
    /// Swipe left/right on the page to go to the next/previous song.
    pub(super) fn swipe(&mut self, ctx: &egui::Context, page: Rect, now: f64) {
        if self.drawing || self.songs_open || self.panel.is_some() || self.header_box() {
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
        let page_bg = if low { PAGE_DARK } else { PAGE_BG };
        if self.pill_visible() {
            // the pill has its own strip, in every view
            let track = if self.track_above(ctx) { TRACK_H + 6.0 } else { 0.0 };
            egui::TopBottomPanel::bottom("pill_strip").exact_height(PILL_H + 14.0 + track).show_separator_line(false).frame(Frame::default().fill(page_bg)).show(ctx, |_| {});
        }
        if self.drawing {
            // the pens have theirs, or the first words could not be written on
            let bar = ctx.memory(|m| m.area_rect(Id::new("draw_bar"))).map_or(46.0, |r| r.height());
            egui::TopBottomPanel::top("draw_strip").exact_height(bar + 14.0).show_separator_line(false).frame(Frame::default().fill(page_bg)).show(ctx, |_| {});
        }
        if self.present_bar_visible() {
            // the projector control has its own strip, so it does not cover the title
            egui::TopBottomPanel::top("present_strip").exact_height(48.0).show_separator_line(false).frame(Frame::default().fill(page_bg)).show(ctx, |_| {});
        }
        egui::CentralPanel::default().frame(Frame::default().fill(page_bg)).show(ctx, |ui| {
            let Some(song) = self.current_song() else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(tr("Nenhuma música selecionada\nToque em \"Músicas\" para escolher")).color(EMPTY_TEXT).size(18.0));
                });
                return;
            };
            self.sheet.active = false;
            if Self::has_sheet(&song) && !self.drawing {
                self.sections_y.clear();
                self.page_starts.clear();
                self.sheet_view(ui, &song, now);
                return;
            }
            let parsed = song::parse(&song.text);
            let parsed = if self.s().follow_flow { crate::flow::apply_flow(&parsed).unwrap_or(parsed) } else { parsed };
            let light = self.song_light(&song, &parsed.meta);
            self.paint_light(ui.painter(), ui.max_rect(), light, now);
            if (self.performance() || self.s().stage_mode) && !self.drawing {
                self.stage_view(ui, &song, &parsed, now);
                return;
            }
            if self.page_mode_on() {
                self.page_view(ui, &song, &parsed, now);
                return;
            }
            self.page_starts.clear();
            // drawn on in the width its pages have, or the strokes would miss their words there
            let as_page = (self.drawing && self.s().page_mode).then(|| {
                let (_, _, width) = self.page_frame(ui.max_rect());
                (width, self.fit_cache.filter(|_| self.s().fit_page).map_or(1.0, |c| c.1))
            });
            let (opacity, slide) = self.page_entrance(ctx);
            let mut sa = ScrollArea::vertical().id_salt("viewer").auto_shrink([false, false]).drag_to_scroll(!self.drawing);
            if let Some(target) = self.scroll_to {
                // a finger or the wheel takes over
                let taken = ctx.input(|i| i.smooth_scroll_delta.y != 0.0 || i.pointer.is_decidedly_dragging());
                if taken {
                    self.scroll_to = None;
                } else {
                    if self.set_scroll.is_none() {
                        let target = target.clamp(0.0, (self.content_h - self.view_h).max(0.0));
                        let y = anim::approach(self.scroll_offset, target, ctx.input(|i| i.stable_dt), anim::SCROLL_RATE);
                        self.set_scroll = Some(y);
                        if y == target {
                            self.scroll_to = None;
                        }
                    }
                    ctx.request_repaint();
                }
            }
            let asked = self.set_scroll.take().map(|y| y.clamp(0.0, (self.content_h - self.view_h).max(0.0)));
            if let Some(y) = asked {
                sa = sa.vertical_scroll_offset(y);
            }
            let out = sa.show(ui, |ui| {
                let avail = ui.available_width();
                let wide = avail >= WIDE;
                let margin = if wide { 36.0 } else { 18.0 };
                let (content_w, mul) = as_page.unwrap_or(((avail - margin * 2.0).min(900.0), 1.0));
                let left = ui.max_rect().left() + (avail - content_w) / 2.0;
                let top = ui.max_rect().top();
                let SongLayout { ops, height, sections, diagrams, key_rect, tempo_rect, .. } = self.layout_song(ui, &song, &parsed, content_w, mul);
                let sense = if self.drawing { Sense::click_and_drag() } else { Sense::click() };
                // the pen writes down to the end of the screen, below the last line too
                let least = if self.drawing { ui.clip_rect().height() } else { 0.0 };
                let (rect, resp) = ui.allocate_exact_size(vec2(avail, (height + 80.0).max(least)), sense);
                let mut painter = ui.painter_at(rect);
                painter.multiply_opacity(opacity);
                let origin = pos2(left + slide, top);
                if let Some(i) = self.selected_section {
                    if let Some((_, y0, y1)) = sections.get(i) {
                        let bar = Rect::from_min_max(pos2(left - 12.0, origin.y + y0), pos2(left - 7.0, origin.y + y1));
                        painter.rect_filled(bar, CornerRadius::same(2), rgb(light));
                    }
                }
                let seen = painter.clip_rect();
                for op in ops {
                    let (y0, y1) = op.span();
                    if origin.y + y0 <= seen.bottom() && origin.y + y1 >= seen.top() {
                        op.paint(&painter, origin.to_vec2());
                    }
                }
                let fg = if low { Color32::from_gray(225) } else { Color32::from_gray(30) };
                let inst = self.s().diagram_instrument;
                for (r, n) in &diagrams {
                    extras::draw_diagram(&painter, r.translate(origin.to_vec2()), n, inst, fg, APP_COLOR);
                }
                self.paint_strokes(&painter, &song, origin);
                self.handle_pen(&resp, pos2(left, top));
                if let Some(r) = key_rect {
                    self.key_hotspot(ui, r.translate(vec2(left, top)));
                }
                if let Some(r) = tempo_rect {
                    self.tempo_hotspot(ui, r.translate(vec2(left, top)));
                }
                // the touch that closes the box of keys does nothing else
                if resp.clicked() && !self.drawing && !self.header_box() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let ly = p.y - origin.y;
                        let hit = sections.iter().position(|(_, y0, y1)| ly >= *y0 && ly <= *y1);
                        let rel = (ly - self.scroll_offset) / self.view_h.max(1.0);
                        let projecting = self.present.on || self.present.window;
                        if let Some(i) = hit.filter(|_| projecting && p.x < left + content_w * 0.5) {
                            self.selected_section = Some(i);
                            // OpenSong hybrid: a tapped section goes to the projector
                            self.present_follow_section(i, 0);
                        } else if rel < 0.25 {
                            self.glide_by(-self.view_h * self.s().scroll_percentage);
                        } else if rel > 0.75 {
                            self.glide_by(self.view_h * self.s().scroll_percentage);
                        } else {
                            self.toggle_full_screen();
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
            if let Some((section, part)) = self.draw_from.take() {
                let y = match section.and_then(|i| self.sections_y.get(i)) {
                    Some((_, y0, y1)) => y0 + (y1 - y0) * part,
                    None => part,
                };
                self.set_scroll = Some(y - 8.0);
                ctx.request_repaint();
            }

            let by_hand = ctx.input(|i| i.smooth_scroll_delta.y != 0.0 || i.pointer.is_decidedly_dragging());
            self.auto_scroll(ctx, asked, by_hand, now);
        });
    }

    /// Page view (or stage mode, whose pages are sections; or sheet music) is on, and not
    /// while drawing, which needs the long page.
    pub(super) fn page_mode_on(&self) -> bool {
        (self.performance() || self.s().page_mode || self.s().stage_mode || self.sheet.active) && !self.drawing
    }

    /// Go one page forward or back; past the last/first page, to the
    /// next/previous song.
    pub(super) fn turn_page(&mut self, dir: i32, now: f64) {
        self.desk.exit = false;
        if self.holding_section() { return; }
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
            let before = (self.current, self.set_pos);
            self.page = usize::MAX;
            self.step_song(-1, now);
            if (self.current, self.set_pos) == before {
                self.page = 0;
            }
        }
    }

    /// The pages (or, on stage, the parts) of the song on the screen now. When they are no
    /// longer the same ones, the page shown is the one with what was being read.
    pub(super) fn keep_place(&mut self, starts: Vec<f32>, sections: Vec<(String, f32, f32)>) {
        let old = (std::mem::take(&mut self.page_starts), std::mem::take(&mut self.sections_y));
        let new = (starts, sections);
        let page = crate::pages::same_place(&old, self.page, &new).min(new.0.len().max(1) - 1);
        if page != self.page {
            self.page = page;
            self.page_shown = None; // it is where it was: nothing turns
        }
        (self.page_starts, self.sections_y) = new;
    }

    /// Where the columns of a page go: their place, how many and how wide.
    fn page_frame(&self, full: Rect) -> (Rect, usize, f32) {
        let margin = if full.width() >= WIDE { 36.0 } else { 16.0 };
        let footer = 34.0;
        let area = Rect::from_min_max(pos2(full.left() + margin, full.top() + 8.0), pos2(full.right() - margin, full.bottom() - footer));
        let ncols = crate::pages::column_count(self.s().page_columns, area.width(), area.height());
        (area, ncols, ((area.width() - COLUMN_GAP * (ncols as f32 - 1.0)) / ncols as f32).min(900.0))
    }

    /// SongbookPro-style pages: sections fill columns of the screen's height
    /// (never cut in two unless taller than a column), columns make pages.
    pub(super) fn page_view(&mut self, ui: &mut Ui, song: &Song, parsed: &Parsed, now: f64) {
        let full = ui.max_rect();
        let gap = COLUMN_GAP;
        let (area, ncols, col_w) = self.page_frame(full);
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
        self.keep_place(cols.iter().step_by(ncols).map(|c| c.y0).collect(), l.sections.clone());

        let resp = ui.interact(full, Id::new("page_view"), Sense::click());
        let painter = ui.painter_at(full);
        let total_w = col_w * ncols as f32 + gap * (ncols as f32 - 1.0);
        let x0 = area.left() + (area.width() - total_w) / 2.0;
        let low = self.s().low_light;
        let fg = if low { Color32::from_gray(225) } else { Color32::from_gray(30) };
        let inst = self.s().diagram_instrument;
        let mut key_spot = None;
        let mut tempo_spot = None;
        // the page, and beside it the one leaving or the one the finger is pulling in
        let w = full.width();
        let mut draws: Vec<(usize, f32, f32)> = Vec::new();
        match self.page_turn_anim(ui.ctx(), w, now) {
            Some((t, dir, Some(from))) => {
                draws.push((self.page, w * dir * (1.0 - t), 1.0));
                draws.push((from, -w * dir * t, 1.0));
            }
            Some((t, dir, None)) => draws.push((self.page, w * 0.25 * dir * (1.0 - t), arriving(t))),
            None => {
                let dx = self.page_drag(ui.ctx());
                draws.push((self.page, dx, 1.0));
                if dx < 0.0 && self.page + 1 < pages {
                    draws.push((self.page + 1, dx + w, 1.0));
                } else if dx > 0.0 && self.page > 0 {
                    draws.push((self.page - 1, dx - w, 1.0));
                }
            }
        }
        for (pg, dx, alpha) in draws {
            for (k, col) in cols.iter().skip(pg * ncols).take(ncols).enumerate() {
                let cx = x0 + dx + k as f32 * (col_w + gap);
                let rect = Rect::from_min_size(pos2(cx, area.top()), vec2(col_w, col.y1 - col.y0));
                // a little room for the bold offset and chord boxes
                let mut clip = painter.with_clip_rect(rect.expand2(vec2(6.0, 0.0)).intersect(full));
                clip.multiply_opacity(alpha);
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
                // (only on a page at rest: it must not be touched on its way)
                let still = |r: &Rect| dx == 0.0 && r.top() >= col.y0 - 1.0 && r.top() < col.y1;
                key_spot = key_spot.or(l.key_rect.filter(still).map(|r| r.translate(off)));
                tempo_spot = tempo_spot.or(l.tempo_rect.filter(still).map(|r| r.translate(off)));
                self.paint_strokes(&clip, song, pos2(off.x, off.y));
                if k > 0 {
                    let lx = cx - gap / 2.0;
                    painter.line_segment([pos2(lx, area.top() + 10.0), pos2(lx, area.bottom() - 10.0)], Stroke::new(1.0_f32, if low { SEGMENTED_TRACK } else { Color32::from_rgb(0xD9, 0xD7, 0xE0) }));
                }
            }
        }
        cue_bars(&painter, pos2(full.center().x, full.bottom() - 17.0), full.width() * 0.8, pages, self.page, low);
        // MobileSheets "Show semi-transparent arrows for page turns"
        if self.s().page_arrows && pages > 1 {
            let c = if low { STAR_OFF } else { Color32::from_rgb(0xA8, 0xA4, 0xB4) };
            let y = full.center().y;
            let st = Stroke::new(2.5_f32, c);
            if self.page > 0 {
                let x = full.left() + 7.0;
                painter.add(Shape::line(vec![pos2(x + 7.0, y - 14.0), pos2(x, y), pos2(x + 7.0, y + 14.0)], st));
            }
            if self.page + 1 < pages {
                let x = full.right() - 7.0;
                painter.add(Shape::line(vec![pos2(x - 7.0, y - 14.0), pos2(x, y), pos2(x - 7.0, y + 14.0)], st));
            }
        }
        if let Some(r) = key_spot {
            self.key_hotspot(ui, r);
        }
        if let Some(r) = tempo_spot {
            self.tempo_hotspot(ui, r);
        }
        // taps: left third back, right third forward, middle full screen
        if resp.clicked() && !self.header_box() {
            if let Some(p) = resp.interact_pointer_pos() {
                let rel = (p.x - full.left()) / full.width().max(1.0);
                if rel < 0.3 {
                    self.turn_page(-1, now);
                } else if rel > 0.7 {
                    self.turn_page(1, now);
                } else {
                    self.toggle_full_screen();
                }
            }
        }
        self.swipe(ui.ctx(), full, now);
        let share = match (self.page_starts.get(self.page), self.page_starts.get(self.page + 1)) {
            (Some(a), Some(b)) => (b - a) / l.height.max(1.0),
            _ => 1.0 / pages as f32,
        };
        self.auto_pages(ui.ctx(), share, now);
    }

    /// Lay the chart out for `width` points: paint operations, total height
    /// and the y-range of every section.
    pub(super) fn layout_song(&self, ui: &Ui, song: &Song, parsed: &Parsed, width: f32, mul: f32) -> SongLayout {
        let s = self.s();
        let low = s.low_light;
        let text_col = if low { Color32::from_rgb(0xF5, 0xF2, 0xEC) } else { Color32::from_rgb(0x14, 0x12, 0x1A) };
        let sub_col = if low { DARK_LABEL } else { Color32::from_rgb(0x5E, 0x59, 0x6B) };
        let label_col = self.light_ink(song, &parsed.meta);
        // Default look (as in the original): bold black chord on a teal box.
        let chord_box = s.chord_color == 0 && !low;
        let chord_col = if chord_box {
            Color32::BLACK
        } else if low && s.chord_color == 0 {
            APP_COLOR
        } else if low {
            on_dark(CHORD_COLORS[s.chord_color.min(5)].1)
        } else {
            CHORD_COLORS[s.chord_color.min(5)].1
        };
        let fam = if s.monospace { FontFamily::Monospace } else { FontFamily::Proportional };
        let sc = song.zoom.unwrap_or(s.font_scale) * mul;
        let mut rows_y: Vec<f32> = Vec::new();
        let lyric_f = FontId::new(21.0 * sc, fam.clone());
        let strong = |size: f32| if s.monospace { FontId::new(size, FontFamily::Monospace) } else { bold(size) };
        let chord_f = strong(20.0 * sc);
        let label_f = strong(18.0 * sc);
        // Drawings are kept in page coordinates. The page may look different, but rows break
        // and words stand where they always did (measured in the plain face, at the sizes of
        // the first versions), or old drawings would slip off their words.
        let plain = |size: f32| FontId::new(size * sc, fam.clone());
        let chord_m = plain(20.0);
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
                    Some(k) => {
                        let shapes = song::transpose_key(k, shift, s.enharmonic);
                        right.push(crate::tf!("Capo {capo_used} (formas em {})", if s.chord_style == song::ChordStyle::Solfege { song::solfege(&shapes) } else { shapes }))
                    }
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
        // the key (first line, when there is one) stands out from the rest
        let meta_f = |i: usize| if i == 0 && m.key.is_some() { strong(20.0 * sc) } else { FontId::new(16.0 * sc, fam.clone()) };
        let right_w = right.iter().map(|line| measure(line, &plain(21.0))).fold(0.0, f32::max);
        let title_w = if right.is_empty() { width } else { (width - right_w - 24.0).max(width * 0.45) };
        let mut right_bottom = y + 4.0;
        let mut key_rect = None;
        let mut tempo_rect = None;
        let has_tempo = s.show_metadata && (m.tempo.is_some() || m.time.is_some());
        for (i, line) in right.iter().enumerate() {
            // written smaller when it would run into the title
            let mut f = meta_f(i);
            f.size *= ((width - title_w - 10.0) / measure(line, &f)).min(1.0);
            let w = measure(line, &f);
            let is_key = i == 0 && m.key.is_some();
            let at = pos2(width - w, right_bottom);
            right_bottom += ui.fonts(|fs| fs.row_height(&FontId::new(21.0 * sc, fam.clone())));
            if is_key {
                let h = ui.fonts(|fs| fs.row_height(&f));
                key_rect = Some(Rect::from_min_size(at, vec2(w, h)));
                ops.push(Op::Rect { rect: Rect::from_min_size(pos2(at.x, at.y + h), vec2(w, 1.5)), color: label_col });
            }
            if has_tempo && i + 1 == right.len() {
                tempo_rect = Some(Rect::from_min_size(at, vec2(w, ui.fonts(|fs| fs.row_height(&f)))));
            }
            ops.push(Op::Text { pos: at, text: line.clone(), font: f, color: if is_key { label_col } else { sub_col }, bold: is_key, italic: false });
        }
        let said_bottom = right_bottom;
        let row = |size: f32| ui.fonts(|fs| fs.row_height(&plain(size)));
        let height = |t: &str, size: f32| ui.fonts(|fs| fs.layout(t.to_string(), plain(size), text_col, title_w)).size().y;
        let lay = |size: f32| ui.fonts(|fs| fs.layout(m.title.clone(), title(size * sc), text_col, title_w));
        let th = height(&m.title, 34.0);
        // as large as fits the place of the plain title; one line may rise a little above it
        let room = if th < row(34.0) * 1.5 { th + 11.0 * sc } else { th + 1.0 };
        // (no word of it broken in two)
        let longest = m.title.split_whitespace().map(|w| measure(w, &title(sc * 22.0))).fold(1.0, f32::max) / 22.0;
        let whole = title_w / longest;
        let g = [42.0, 38.0, 34.0, 30.0, 26.0].into_iter().filter(|s| *s <= whole).map(lay).find(|g| g.size().y <= room).unwrap_or_else(|| lay(whole.clamp(10.0, 22.0)));
        // a title that now needs fewer lines leaves the room below the artist, not above
        let spare = if th - g.size().y > row(34.0) * 0.5 { th - g.size().y } else { 0.0 };
        ops.push(Op::Galley { pos: pos2(0.0, y + th - spare - g.size().y), galley: g, color: text_col, bold: true });
        y += th + 2.0;
        if !m.artist.is_empty() {
            let f = FontId::new(18.0 * sc, fam.clone());
            let g = ui.fonts(|fs| fs.layout(m.artist.clone(), f, sub_col, title_w));
            let h = height(&m.artist, 21.0);
            ops.push(Op::Galley { pos: pos2(0.0, y + 2.0 - spare), galley: g, color: sub_col, bold: false });
            y += h + 2.0;
        }
        if !parts.is_empty() {
            let f = FontId::new(15.0 * sc, fam.clone());
            let g = ui.fonts(|fs| fs.layout(parts.join("   ·   "), f.clone(), sub_col, title_w));
            let h = g.size().y;
            ops.push(Op::Galley { pos: pos2(0.0, y - spare), galley: g, color: sub_col, bold: false });
            y += h;
        }
        // What the song does not say goes in the room that is left beside its name, and never
        // makes the header taller: the words below stay where they are.
        if s.show_metadata {
            let guess = m.guess.as_deref().map(|k| {
                let k = song::transpose_key(k, shift + if s.capo_modulates_down { capo_used } else { -capo_used }, s.enharmonic);
                crate::tf!("Tom provável: {k}", k = if s.chord_style == song::ChordStyle::Solfege { song::solfege(&k) } else { k })
            });
            let no_tempo = (!has_tempo && !self.performance()).then(|| tr("Definir BPM").to_string());
            let names = ops.iter().filter_map(|o| if let Op::Galley { galley, .. } = o { Some(galley.size().x) } else { None }).fold(0.0, f32::max);
            for (line, spot) in [(guess, &mut key_rect), (no_tempo, &mut tempo_rect)] {
                let Some(line) = line else { continue };
                let f = FontId::new(16.0 * sc, fam.clone());
                let (w, h) = (measure(&line, &f), ui.fonts(|fs| fs.row_height(&f)));
                if spot.is_some() || right_bottom + h > y || names + 24.0 + w > width {
                    continue;
                }
                let at = pos2(width - w, right_bottom);
                *spot = Some(Rect::from_min_size(at, vec2(w, h)));
                ops.push(Op::Text { pos: at, text: line, font: f, color: sub_col, bold: false, italic: false });
                right_bottom += h + 4.0;
            }
        }
        y = y.max(said_bottom);
        y += 10.0;
        y += 14.0;
        if s.show_notes && !song.notes.trim().is_empty() {
            let f = FontId::new(16.0 * sc, FontFamily::Proportional);
            let note_w = width.min(420.0);
            let (paper, pen) = if low { (Color32::from_rgb(0x2E, 0x27, 0x18), Color32::from_rgb(0xFF, 0xE0, 0xA8)) } else { (Color32::from_rgb(0xFF, 0xEC, 0xB3), Color32::from_rgb(0x3A, 0x2C, 0x00)) };
            let g = ui.fonts(|fs| fs.layout(song.notes.clone(), f, pen, note_w - 24.0));
            let h = g.size().y + 20.0;
            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(0.0, y), vec2(note_w, h)), color: paper });
            ops.push(Op::Galley { pos: pos2(12.0, y + 10.0), galley: g, color: pen, bold: false });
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
        let mut torn: Vec<f32> = Vec::new();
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
                    let shown = name.trim_end_matches(':').to_string();
                    let mut f = label_f.clone();
                    f.size *= (width / measure(&shown, &f)).min(1.0);
                    ops.push(Op::Text { pos: pos2(0.0, y), text: shown, font: f, color: label_col, bold: true, italic: false });
                    y += row(21.0) + 4.0;
                }
                Block::Comment(c) => {
                    rows_y.push(y);
                    let mut job = egui::text::LayoutJob::default();
                    job.append(c, 0.0, egui::TextFormat { font_id: lyric_f.clone(), color: sub_col, italics: true, ..Default::default() });
                    job.wrap.max_width = width;
                    let g = ui.fonts(|fs| fs.layout_job(job));
                    y += (g.size().y - lyric_h).max(0.0) + lyric_h * s.line_spacing;
                    ops.push(Op::Galley { pos: pos2(0.0, rows_y[rows_y.len() - 1]), galley: g, color: sub_col, bold: false });
                }
                Block::Tab(_) if lyrics_only => {}
                Block::Tab(tab) if s.show_tabs && !chords_only => {
                    // each piece stays whole when the page turns
                    let letter = |size: f32| measure("----------", &FontId::monospace(size)) / 10.0;
                    let fits = (width / letter(16.0 * sc) * 16.0 * sc / tab.columns().max(1) as f32).min(16.0 * sc);
                    let size = fits.max(11.5 * sc);
                    let (f, col_w) = (FontId::monospace(size), letter(size));
                    let row_h = ui.fonts(|fs| fs.row_height(&f));
                    if shift != 0 {
                        // (the frets are the ones of the chart as it was written)
                        let f = FontId::new(13.0 * sc, fam.clone());
                        let h = ui.fonts(|fs| fs.row_height(&f));
                        ops.push(Op::Text { pos: pos2(0.0, y), text: tr("Tablatura no tom original").into(), font: f, color: sub_col, bold: false, italic: true });
                        y += h + 2.0;
                    }
                    for piece in tab.pieces((width / col_w) as usize) {
                        rows_y.push(y);
                        let mut end = f32::MIN;
                        for (at, c) in &piece.chords {
                            let c = song::render_chord(c, &opts);
                            let cw = measure(&c, &chord_f);
                            let x = (*at as f32 * col_w).max(end);
                            if chord_box {
                                ops.push(Op::Rect { rect: Rect::from_min_size(pos2(x - 3.0, y), vec2(cw + 6.0, chord_h - 2.0)), color: CHORD_BOX });
                            }
                            ops.push(Op::Text { pos: pos2(x, if chord_box { y + 2.0 } else { y }), text: c, font: chord_f.clone(), color: chord_col, bold: true, italic: false });
                            end = x + cw + gap + 6.0;
                        }
                        if !piece.chords.is_empty() {
                            y += chord_h + 2.0;
                        }
                        for l in &piece.lines {
                            ops.push(Op::Text { pos: pos2(0.0, y), text: l.clone(), font: f.clone(), color: text_col, bold: false, italic: false });
                            y += row_h;
                        }
                        y += lyric_h * 0.35;
                    }
                }
                Block::Line(_) | Block::Tab(_) if chords_only || matches!(block, Block::Tab(_)) => {
                    // chords only: the line's chords side by side, no words
                    // (repeat counts and bar lines stay beside them)
                    let chord = |c: &String| (song::render_chord(c, &opts), true);
                    let chords: Vec<(String, bool)> = match block {
                        Block::Line(l) => {
                            let marks = l.only_marks();
                            l.segs.iter().flat_map(|(c, t)| c.as_ref().map(chord).into_iter().chain(t.split_whitespace().filter(move |_| marks).map(|w| (w.to_string(), false)))).collect()
                        }
                        Block::Tab(t) => t.chords.iter().map(|(_, c)| chord(c)).collect(),
                        _ => Vec::new(),
                    };
                    if chords.is_empty() {
                        continue;
                    }
                    rows_y.push(y);
                    let mut x = 0.0;
                    for (c, is_chord) in chords {
                        let chord_box = chord_box && is_chord;
                        let cw = measure(&c, &chord_f);
                        let place = measure(&c, &chord_m);
                        if x > 0.0 && x + place > width {
                            x = 0.0;
                            y += chord_h + 6.0;
                        }
                        if chord_box {
                            ops.push(Op::Rect { rect: Rect::from_min_size(pos2(x - 3.0, y), vec2(cw + 6.0, chord_h - 2.0)), color: CHORD_BOX });
                        }
                        ops.push(Op::Text { pos: pos2(x, if chord_box { y + 2.0 } else { y }), text: c, font: chord_f.clone(), color: if is_chord { chord_col } else { sub_col }, bold: is_chord, italic: false });
                        x += place + chord_f.size * 1.4;
                    }
                    y += chord_h + 8.0;
                }
                Block::Line(line) if lyrics_only && line.only_marks() => {}
                Block::Line(line) => {
                    // "x2" and bar lines sit beside the chords, not under them
                    let marks = line.only_marks();
                    let inline = inline || marks;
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
                    let mut broken = false;
                    let mut x = 0.0;
                    for tok in tokens {
                        let mut parts = Vec::new();
                        let mut w = 0.0;
                        for (ch, t) in tok {
                            let tw = measure(&t, &lyric_f);
                            let cw = ch.as_ref().map(|c| measure(c, &chord_m)).unwrap_or(0.0);
                            let adv = if ch.is_none() {
                                tw
                            } else if inline && !(marks && t.trim().is_empty()) {
                                cw + 6.0 + tw + if marks { gap } else { 0.0 }
                            } else {
                                tw.max(cw + gap + if chord_box { 6.0 } else { 0.0 })
                            };
                            parts.push((w, ch, t, adv));
                            w += adv;
                        }
                        // the space after a word may hang over the edge
                        let tail = |t: &str| measure(t, &lyric_f) - measure(t.trim_end(), &lyric_f);
                        if w > width && w - parts.last().map_or(0.0, |p| tail(&p.2)) > width {
                            // one word wider than the screen (a link, "hallelu-u-u-u…"):
                            // broken between its chords, and inside when that is not enough
                            broken = true;
                            for (_, mut ch, t, mut adv) in parts {
                                let mut rest = t.as_str();
                                loop {
                                    let over = adv - tail(rest) > width;
                                    let cut = if over { fit_chars(rest, width, |s| measure(s, &lyric_f)) } else { rest.len() };
                                    let (part, next) = rest.split_at(cut);
                                    let a = if next.is_empty() { adv } else { measure(part, &lyric_f) };
                                    if x > 0.0 && x + a - tail(part) > width {
                                        rows.push(Vec::new());
                                        x = 0.0;
                                    }
                                    rows.last_mut().unwrap().push((x, ch.take(), part.to_string(), a));
                                    x += a;
                                    if next.is_empty() {
                                        break;
                                    }
                                    rest = next;
                                    adv = measure(rest, &lyric_f);
                                }
                            }
                            continue;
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
                    if broken {
                        torn.push(y);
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
                                    tx += measure(c, &chord_m) + 6.0;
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
                Block::Tab(_) => {}
            }
        }
        if let Some(last) = sections.last_mut() {
            last.2 = y;
        }
        close_tint(&mut ops, &mut tint, y);
        SongLayout { ops, height: y + 20.0, sections, diagrams, key_rect, tempo_rect, rows: rows_y, breaks, torn }
    }

    // ------------------------------------------------------------ songs menu
}

/// A colour chosen for the light page, made light enough for the dark one.
pub(super) fn on_dark(c: Color32) -> Color32 {
    lerp_color(c, Color32::WHITE, if c.r().max(c.g()).max(c.b()) < 0x40 { 0.95 } else { 0.45 })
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
    Some(if low { Color32::from_rgba_unmultiplied(c.0, c.1, c.2, 30) } else { Color32::from_rgba_unmultiplied(c.0, c.1, c.2, 76) })
}
