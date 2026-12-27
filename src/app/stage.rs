//! Stage mode (OpenSong "Stage Mode: Display songs split into sections or as a
//! stage monitor"): one section at a time, as large as fits, in a box ("Draw
//! section box … as in stage mode"), with the next section previewed below.
//! With the projector on, the projector follows the section shown (OpenSong
//! "Hybrid mode", "Click on a song section to send it to the connected displays").
//!
//! Sections use the page machinery: `self.page` is the section shown, so taps,
//! swipes, pedals, MIDI and the band link turn sections like pages.

use super::*;

/// Fewest lines in a part made of stanzas without a section name: shorter
/// stanzas join the next one, so a part never shows just one or two lines.
const PART_LINES: usize = 4;

/// How a song is split into stage parts, worked out from its text: which
/// blank lines (counted from the top, as in `SongLayout::breaks`) cut the
/// lines without a section name, and the (name, first line) of every part.
/// Named sections always stay whole.
fn stage_plan(parsed: &Parsed) -> (Vec<usize>, Vec<(String, String)>) {
    let mut cuts: Vec<usize> = Vec::new();
    let mut firsts: Vec<(String, String)> = Vec::new();
    // the part being read: (name, first line, lines)
    let mut cur: Option<(String, String, usize)> = None;
    let mut named = false;
    let mut blank = 0usize;
    let mut region = 0usize; // cuts made since the unnamed lines began
    let close = |cur: &mut Option<(String, String, usize)>, named: bool, region: usize, cuts: &mut Vec<usize>, firsts: &mut Vec<(String, String)>| {
        if let Some(c) = cur.take() {
            if named {
                firsts.push((c.0, c.1));
            } else if c.2 > 0 {
                if c.2 < PART_LINES && region > 0 {
                    cuts.pop(); // too short: join the part before
                } else {
                    firsts.push((c.0, c.1));
                }
            }
        }
    };
    for b in &parsed.blocks {
        match b {
            Block::Section(s) => {
                close(&mut cur, named, region, &mut cuts, &mut firsts);
                named = true;
                cur = Some((s.clone(), String::new(), 0));
            }
            Block::Blank => {
                if !named && cur.as_ref().is_some_and(|c| c.2 >= PART_LINES) {
                    let c = cur.take().unwrap_or_default();
                    firsts.push((c.0, c.1));
                    cuts.push(blank);
                    region += 1;
                }
                blank += 1;
            }
            // (a staff has no words: it is not what names the part)
            Block::Tab(_) => cur.get_or_insert_with(Default::default).2 += 1,
            Block::Line(_) | Block::Comment(_) => {
                let t: String = match b {
                    Block::Line(l) => l.segs.iter().map(|(_, t)| t.as_str()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "),
                    Block::Comment(c) => c.trim().to_string(),
                    _ => String::new(),
                };
                let c = cur.get_or_insert_with(Default::default);
                c.2 += 1;
                if c.1.is_empty() {
                    c.1 = t;
                }
            }
        }
    }
    close(&mut cur, named, region, &mut cuts, &mut firsts);
    (cuts, firsts)
}

/// Parts of a laid-out song as y ranges. Named sections stay whole; lines
/// without a section name (a song with no names at all, or the lines before
/// the first name) are split at the blank lines chosen by `stage_plan`, so
/// every song changes part by part.
pub(super) fn stage_blocks(l: &SongLayout, cuts: &[usize]) -> Vec<(String, f32, f32)> {
    let mut v: Vec<(String, f32, f32)> = Vec::new();
    let stanzas = |v: &mut Vec<(String, f32, f32)>, a: f32, b: f32| {
        let mut start = a;
        let ys = cuts.iter().filter_map(|i| l.breaks.get(*i).copied()).filter(|y| *y > a && *y < b).chain(std::iter::once(b));
        for c in ys {
            if let Some(r) = l.rows.iter().copied().find(|r| *r >= start && *r < c) {
                v.push((String::new(), r - 4.0, c));
            }
            start = c;
        }
    };
    match l.sections.first() {
        None => stanzas(&mut v, f32::MIN, l.height - 20.0),
        Some((_, y0, _)) => {
            stanzas(&mut v, f32::MIN, *y0 - 8.0);
            for (n, a, b) in &l.sections {
                v.push((n.clone(), *a - 4.0, *b));
            }
        }
    }
    v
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
        let (cuts, firsts) = stage_plan(parsed);
        let l1 = self.layout_song(ui, song, parsed, area.width() - 24.0, 1.0);
        let blocks1 = stage_blocks(&l1, &cuts);
        let n = blocks1.len().max(1);
        self.page_count = n;
        self.page = self.page.min(n - 1);
        let sec = self.page;
        // the height at normal size is part of the key: on the very first frame the
        // chart's own font is not loaded yet, and a size measured then is wrong
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (song.text.as_str(), song.zoom.map(f32::to_bits), sec, area.width() as i32, area.height() as i32, l1.height.to_bits(), ui.ctx().pixels_per_point().to_bits(), serde_json::to_string(self.s()).unwrap_or_default()).hash(&mut h);
            h.finish()
        };
        let mul = match self.stage_cache {
            Some((k, m)) if k == key => m,
            _ => {
                // largest size (0.25×–2.6×) at which the whole section fits the box
                let fits = |m: f32| -> bool {
                    let l = self.layout_song(ui, song, parsed, (area.width() - 24.0) / 1.0, m);
                    stage_blocks(&l, &cuts).get(sec).map(|b| b.2 - b.1 <= area.height() - 20.0).unwrap_or(true)
                };
                let (mut lo, mut hi) = (0.25_f32, 2.6_f32);
                if fits(hi) {
                    lo = hi;
                } else {
                    for _ in 0..8 {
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
        let blocks = stage_blocks(&l, &cuts);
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
        // the section slides in when it changes, and follows the finger
        let (dx, alpha) = match self.page_turn_anim(ui.ctx(), full.width(), now) {
            Some((t, dir, _)) => (full.width() * 0.25 * dir * (1.0 - t), t),
            None => (self.page_drag(ui.ctx()), 1.0),
        };
        if let Some((_, y0, y1)) = blocks.get(sec).cloned() {
            let mut painter = painter.clone();
            painter.multiply_opacity(alpha);
            let h = y1 - y0;
            let top = area.top() + ((area.height() - h) / 2.0).max(0.0);
            let boxr = Rect::from_min_size(pos2(area.left() + dx, top - 8.0), vec2(area.width(), h + 16.0));
            painter.rect_stroke(boxr, CornerRadius::same(10), Stroke::new(2.0_f32, APP_COLOR.gamma_multiply(0.8)), egui::StrokeKind::Inside);
            let clip = painter.with_clip_rect(boxr.shrink(2.0));
            let off = vec2(area.left() + dx + 12.0, top - y0);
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
        let next_label = match blocks.get(sec + 1) {
            Some((nm, _, _)) => {
                let line = if firsts.len() == blocks.len() {
                    firsts[sec + 1].1.clone()
                } else {
                    firsts.iter().find(|(s, _)| s == nm && !nm.is_empty()).map(|f| f.1.clone()).unwrap_or_default()
                };
                Some(if line.is_empty() && nm.is_empty() {
                    crate::tf!("A seguir: {t}", t = format!("{} / {n}", sec + 2))
                } else if line.is_empty() {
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
        let pre = blocks.len().saturating_sub(l.sections.len());
        self.selected_section = sec.checked_sub(pre).filter(|_| !l.sections.is_empty());
        self.present_follow_section(sec, pre);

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
        let total: f32 = blocks.iter().map(|b| b.2 - b.1).sum();
        let share = blocks.get(self.page).map_or(1.0, |b| b.2 - b.1) / total.max(1.0);
        self.auto_pages(ui.ctx(), share, now);
    }

    /// Title of the next song in the playing set, if any.
    fn next_in_set_title(&self) -> Option<String> {
        let set = self.lib.sets.get(self.active_set?)?;
        let id = *set.songs.get(self.set_pos + 1)?;
        self.lib.song(id).map(library::song_title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lay(sections: Vec<(String, f32, f32)>, rows: Vec<f32>, breaks: Vec<f32>) -> SongLayout {
        SongLayout { ops: Vec::new(), height: 520.0, sections, diagrams: Vec::new(), rows, breaks, key_rect: None }
    }

    #[test]
    fn a_song_without_names_changes_by_stanza() {
        let p = song::parse("T\n\n1\n2\n3\n4\n\n5\n6\n7\n8\n\n9\n10\n11\n12");
        let (cuts, firsts) = stage_plan(&p);
        assert_eq!(cuts, vec![0, 1]);
        assert_eq!(firsts.iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), vec!["1", "5", "9"]);
        let l = lay(Vec::new(), vec![100.0, 110.0, 120.0, 130.0, 200.0, 210.0, 220.0, 230.0, 300.0], vec![160.0, 260.0]);
        let b = stage_blocks(&l, &cuts);
        assert_eq!(b.len(), 3);
        assert_eq!((b[0].1, b[0].2), (96.0, 160.0));
        assert_eq!((b[2].1, b[2].2), (296.0, 500.0));
    }

    #[test]
    fn short_stanzas_join_so_a_part_is_never_one_or_two_lines() {
        // 2 + 2 + 4 + 1 lines → parts of 4 and 5 lines
        let p = song::parse("T\nA\n\na\nb\n\nc\nd\n\ne\nf\ng\nh\n\ni");
        let (cuts, firsts) = stage_plan(&p);
        assert_eq!(cuts, vec![1]);
        assert_eq!(firsts.iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), vec!["a", "e"]);
    }

    #[test]
    fn named_sections_stay_whole() {
        let p = song::parse("T\nA\n\nVerso 1\na\n\nb\n\nRefrão\nc");
        let (cuts, firsts) = stage_plan(&p);
        assert!(cuts.is_empty());
        assert_eq!(firsts, vec![("Verso 1".to_string(), "a".to_string()), ("Refrão".to_string(), "c".to_string())]);
    }
}
