//! Stage mode (OpenSong "Stage Mode: Display songs split into sections or as a
//! stage monitor"): one section at a time, as large as fits, in a box ("Draw
//! section box … as in stage mode"), with the next section previewed below.
//! With the projector on, the projector follows the section shown (OpenSong
//! "Hybrid mode", "Click on a song section to send it to the connected displays").
//!
//! Sections use the page machinery: `self.page` is the section shown, so taps,
//! swipes, pedals, MIDI and the band link turn sections like pages.

use super::*;

/// Sections of a laid-out song as y ranges: lines before the first section
/// count as one more section; a song without sections is one block.
pub(super) fn stage_blocks(l: &SongLayout) -> Vec<(String, f32, f32)> {
    let mut v: Vec<(String, f32, f32)> = Vec::new();
    let first_row = l.rows.first().copied();
    match l.sections.first() {
        None => {
            if let Some(y) = first_row {
                v.push((String::new(), y - 4.0, l.height - 20.0));
            }
        }
        Some((_, y0, _)) => {
            if let Some(r) = first_row.filter(|r| *r < *y0 - 6.0) {
                v.push((String::new(), r - 4.0, *y0 - 8.0));
            }
            for (n, a, b) in &l.sections {
                v.push((n.clone(), *a - 4.0, *b));
            }
        }
    }
    v
}

/// First lyric line of every section, in order (for the "next" preview).
fn first_lines(parsed: &Parsed) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur: Option<(String, String)> = None;
    for b in &parsed.blocks {
        match b {
            Block::Section(s) => {
                if let Some(c) = cur.take() {
                    out.push(c);
                }
                cur = Some((s.clone(), String::new()));
            }
            Block::Line(l) => {
                let t: String = l.segs.iter().map(|(_, t)| t.as_str()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                if t.is_empty() {
                    continue;
                }
                match &mut cur {
                    Some((_, f)) if f.is_empty() => *f = t,
                    None => cur = Some((String::new(), t)),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if let Some(c) = cur {
        out.push(c);
    }
    out
}

impl PalcoApp {
    pub(super) fn stage_view(&mut self, ui: &mut Ui, song: &Song, parsed: &Parsed, now: f64) {
        let full = ui.max_rect();
        let wide = full.width() >= WIDE;
        let margin = if wide { 30.0 } else { 12.0 };
        let head = 34.0;
        let foot = 52.0;
        let area = Rect::from_min_max(pos2(full.left() + margin, full.top() + head), pos2(full.right() - margin, full.bottom() - foot));
        let low = self.s().low_light;

        // which section, and the text size that makes it fill the area (cached)
        let l1 = self.layout_song(ui, song, parsed, area.width() - 24.0, 1.0);
        let blocks1 = stage_blocks(&l1);
        let n = blocks1.len().max(1);
        self.page_count = n;
        self.page = self.page.min(n - 1);
        let sec = self.page;
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (song.text.as_str(), sec, area.width() as i32, area.height() as i32, serde_json::to_string(self.s()).unwrap_or_default()).hash(&mut h);
            h.finish()
        };
        let mul = match self.stage_cache {
            Some((k, m)) if k == key => m,
            _ => {
                // largest size (0.6×–2.6×) at which this section fits the box
                let fits = |m: f32| -> bool {
                    let l = self.layout_song(ui, song, parsed, (area.width() - 24.0) / 1.0, m);
                    stage_blocks(&l).get(sec).map(|b| b.2 - b.1 <= area.height() - 20.0).unwrap_or(true)
                };
                let (mut lo, mut hi) = (0.6_f32, 2.6_f32);
                if fits(hi) {
                    lo = hi;
                } else {
                    for _ in 0..7 {
                        let mid = (lo + hi) / 2.0;
                        if fits(mid) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                }
                self.stage_cache = Some((key, lo));
                lo
            }
        };
        let l = self.layout_song(ui, song, parsed, area.width() - 24.0, mul);
        let blocks = stage_blocks(&l);
        self.sections_y = l.sections.clone();
        // section buttons in the bottom bar jump to sections here
        self.page_starts = blocks.iter().map(|b| b.1 + 4.0).collect();
        let painter = ui.painter_at(full);
        let fg = if low { Color32::from_gray(225) } else { Color32::from_gray(30) };
        let sub = if low { Color32::from_gray(150) } else { Color32::from_gray(100) };
        let title = &parsed.meta.title;
        let name = blocks.get(sec).map(|b| b.0.clone()).unwrap_or_default();
        painter.text(
            pos2(area.left(), full.top() + head / 2.0),
            Align2::LEFT_CENTER,
            format!("{title}{}", if name.is_empty() { String::new() } else { format!("  ·  {name}") }),
            FontId::proportional(16.0),
            sub,
        );
        painter.text(pos2(area.right(), full.top() + head / 2.0), Align2::RIGHT_CENTER, format!("{} / {}", sec + 1, n), FontId::proportional(16.0), sub);
        if let Some((_, y0, y1)) = blocks.get(sec).cloned() {
            let h = y1 - y0;
            let top = area.top() + ((area.height() - h) / 2.0).max(0.0);
            let boxr = Rect::from_min_size(pos2(area.left(), top - 8.0), vec2(area.width(), h + 16.0));
            painter.rect_stroke(boxr, CornerRadius::same(10), Stroke::new(2.0_f32, APP_COLOR.gamma_multiply(0.8)), egui::StrokeKind::Inside);
            let clip = painter.with_clip_rect(boxr.shrink(2.0));
            let off = vec2(area.left() + 12.0, top - y0);
            for op in &l.ops {
                let y = match op {
                    Op::Text { pos, .. } | Op::Galley { pos, .. } => pos.y,
                    Op::Rect { rect, .. } => rect.top() + 1.0,
                };
                if y >= y0 - 1.0 && y < y1 {
                    op.clone().paint(&clip, off);
                }
            }
            let inst = self.s().diagram_instrument;
            for (r, d) in &l.diagrams {
                if r.top() >= y0 && r.top() < y1 {
                    extras::draw_diagram(&clip, r.translate(off), d, inst, fg, APP_COLOR);
                }
            }
        }
        // next section preview (or the next song of the set)
        let firsts = first_lines(parsed);
        let next_label = match blocks.get(sec + 1) {
            Some((nm, _, _)) => {
                let line = firsts.iter().find(|(s, _)| s == nm).map(|f| f.1.clone()).unwrap_or_default();
                Some(if line.is_empty() {
                    crate::tf!("A seguir: {t}", t = nm)
                } else if nm.is_empty() {
                    crate::tf!("A seguir: {t}", t = line)
                } else {
                    crate::tf!("A seguir: {name} — {line}", name = nm)
                })
            }
            None => self.next_in_set_title().map(|t| crate::tf!("A seguir: {t} (próxima música)")),
        };
        if let Some(t) = next_label {
            let r = Rect::from_min_max(pos2(area.left(), full.bottom() - foot + 8.0), pos2(area.right(), full.bottom() - 8.0));
            painter.rect_filled(r, CornerRadius::same(8), if low { Color32::from_gray(28) } else { Color32::from_black_alpha(18) });
            painter.with_clip_rect(r).text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, t, FontId::proportional(18.0), fg);
        }
        // the projector follows the section (hybrid mode); the bottom bar
        // lights the section shown
        let preamble = blocks.first().map(|b| b.0.is_empty()).unwrap_or(false) && !l.sections.is_empty();
        self.selected_section = if preamble { sec.checked_sub(1) } else if l.sections.is_empty() { None } else { Some(sec) };
        self.present_follow_section(sec, preamble);

        let resp = ui.interact(full, Id::new("stage_view"), Sense::click());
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
        self.auto.running = false;
    }

    /// Title of the next song in the playing set, if any.
    fn next_in_set_title(&self) -> Option<String> {
        let set = self.lib.sets.get(self.active_set?)?;
        let id = *set.songs.get(self.set_pos + 1)?;
        self.lib.song(id).map(library::song_title)
    }
}
