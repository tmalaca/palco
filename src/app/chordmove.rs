//! Moving chords with a finger or the mouse: the chart is shown as lyrics
//! with each chord in a box above the letter it sits on; dragging a box onto
//! another letter (of any lyric line) moves the chord there. Touching a
//! letter offers to put a chord there; touching a chord offers to delete it
//! or change it.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use egui::text::CCursor;

/// One line of the chart: its words, and each chord with the letter
/// (character index) it stands before. Other lines are shown as they are.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Lyric { words: String, chords: Vec<(usize, String)> },
    Other(String),
}

/// Section names, "Key: G" and the like, directives, the title block.
fn is_other(l: &str, in_header: bool) -> bool {
    let t = l.trim();
    if in_header || t.is_empty() || t.starts_with('{') || t.starts_with('#') || t.ends_with(':') {
        return true;
    }
    // "Key: G", "Tempo: 90"…
    if let Some((k, _)) = t.split_once(':') {
        let k = k.trim();
        if !k.is_empty() && k.len() <= 12 && k.chars().all(|c| c.is_alphabetic() || c == ' ') && !k.contains('[') {
            return true;
        }
    }
    false
}

/// The chart cut into lines; the title block (up to the first empty line) is kept as it is.
pub(crate) fn split(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let body = crate::formats::body_start(text);
    for (i, l) in text.split('\n').enumerate() {
        if is_other(l, i < body) {
            out.push(Line::Other(l.to_string()));
            continue;
        }
        let mut words = String::new();
        let mut chords = Vec::new();
        let mut n = 0usize;
        let mut rest = l;
        while let Some(a) = rest.find('[') {
            let Some(b) = rest[a..].find(']') else { break };
            let before = &rest[..a];
            words += before;
            n += before.chars().count();
            chords.push((n, rest[a + 1..a + b].to_string()));
            rest = &rest[a + b + 1..];
        }
        words += rest;
        // a line of chords only (an instrumental part, maybe "… x4") stays as written
        if crate::formats::only_counts(&words) && !chords.is_empty() {
            out.push(Line::Other(l.to_string()));
        } else {
            out.push(Line::Lyric { words, chords });
        }
    }
    out
}

/// The lines back into chart text, each chord before its letter.
pub(crate) fn join(lines: &[Line]) -> String {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for l in lines {
        match l {
            Line::Other(t) => out.push(t.clone()),
            Line::Lyric { words, chords } => {
                let mut s = String::new();
                let mut k = 0;
                for (i, c) in words.chars().enumerate() {
                    while k < chords.len() && chords[k].0 <= i {
                        s += &format!("[{}]", chords[k].1);
                        k += 1;
                    }
                    s.push(c);
                }
                for (_, c) in &chords[k..] {
                    s += &format!("[{c}]");
                }
                out.push(s);
            }
        }
    }
    out.join("\n")
}

/// Move chord `k` of line `from` to letter `at` of line `to`.
pub(crate) fn move_chord(lines: &mut [Line], from: usize, k: usize, to: usize, at: usize) {
    // only onto a line of words; anywhere else it stays where it was
    if !matches!(lines.get(to), Some(Line::Lyric { .. })) {
        return;
    }
    let Some(Line::Lyric { chords, .. }) = lines.get_mut(from) else { return };
    if k >= chords.len() {
        return;
    }
    let (_, name) = chords.remove(k);
    if let Some(Line::Lyric { words, chords }) = lines.get_mut(to) {
        let at = at.min(words.chars().count());
        let pos = chords.iter().position(|c| c.0 > at).unwrap_or(chords.len());
        chords.insert(pos, (at, name));
    }
}

const CHORD_BG: Color32 = Color32::from_rgb(0x1E, 0x9E, 0x8F);

/// For singing along: each word of the chart's lyric lines with when it is
/// sung, found by walking the chart's words and the heard words together
/// (a word not found a few words ahead gets no time).
/// Gives (line, first letter, letter after the word, start, end).
#[cfg(any(feature = "studio", test))]
pub(crate) fn word_times(text: &str, heard: &[(String, f32, f32)]) -> Vec<(usize, usize, usize, f32, f32)> {
    let clean = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect::<String>();
    let heard: Vec<(String, f32, f32)> = heard.iter().map(|(w, a, b)| (clean(w), *a, *b)).collect();
    let mut out = Vec::new();
    let mut j = 0;
    for (li, line) in split(text).iter().enumerate() {
        let Line::Lyric { words, .. } = line else { continue };
        let chars: Vec<char> = words.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i].is_whitespace() {
                i += 1;
                continue;
            }
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            let w = clean(&chars[start..i].iter().collect::<String>());
            if w.is_empty() {
                continue;
            }
            if let Some(k) = (j..(j + 6).min(heard.len())).find(|k| heard[*k].0 == w) {
                out.push((li, start, i, heard[k].1, heard[k].2));
                j = k + 1;
            }
        }
    }
    out
}

/// The chord touched in the editor `id` since the last call: (line, letter).
#[cfg(feature = "studio")]
pub(crate) fn take_picked(ui: &Ui, id: &str) -> Option<(usize, usize)> {
    let key = Id::new(("chordmove", id)).with("picked");
    ui.data_mut(|d| d.remove_temp::<(usize, usize)>(key))
}

/// When the letter `at` of line `line` is sung: inside its word, by how far
/// into the word it is; a letter before the line's first timed word, that word's start.
#[cfg(any(feature = "studio", test))]
pub(crate) fn time_of_letter(times: &[(usize, usize, usize, f32, f32)], line: usize, at: usize) -> Option<f32> {
    let on_line: Vec<&(usize, usize, usize, f32, f32)> = times.iter().filter(|w| w.0 == line).collect();
    let w = on_line.iter().find(|w| at >= w.1 && at < w.2.max(w.1 + 1)).or_else(|| on_line.iter().find(|w| w.1 >= at)).or(on_line.last())?;
    let frac = if at > w.1 { ((at - w.1) as f32 / (w.2 - w.1).max(1) as f32).min(1.0) } else { 0.0 };
    Some(w.3 + frac * (w.4 - w.3))
}

/// The word being sung at `t`: the last one started, while it lasts or until
/// the next one if that comes soon.
#[cfg(any(feature = "studio", test))]
pub(crate) fn sung_at(times: &[(usize, usize, usize, f32, f32)], t: f32) -> Option<(usize, usize, usize)> {
    let k = times.iter().rposition(|w| w.3 <= t + 0.05)?;
    let w = times[k];
    let next = times.get(k + 1).map(|n| n.3).unwrap_or(f32::MAX);
    (t < w.4 + 0.3 || next - t < 1.5).then_some((w.0, w.1, w.2))
}

/// The chart with draggable chords. Returns true when a chord was moved,
/// added, changed or deleted (then `text` holds the new chart).
pub(crate) fn editor(ui: &mut Ui, id: &str, text: &mut String, dark: bool) -> bool {
    editor_singing(ui, id, text, dark, None)
}

/// The same, with the word being sung lit up (line, letters) like a karaoke;
/// the view follows it to each new line.
pub(crate) fn editor_singing(ui: &mut Ui, id: &str, text: &mut String, dark: bool, sung: Option<(usize, usize, usize)>) -> bool {
    let mut lines = split(text);
    let font = FontId::proportional(19.0);
    let chord_font = FontId::proportional(16.0);
    let ink = if dark { Color32::from_gray(230) } else { Color32::from_gray(25) };
    let faint = if dark { Color32::from_gray(150) } else { Color32::from_gray(110) };
    let drag_id = Id::new(("chordmove", id));
    let mut dragging: Option<(usize, usize, egui::Vec2)> = ui.data(|d| d.get_temp(drag_id));
    // where each lyric line was drawn: (line, row rect, words origin, galley)
    let mut placed: Vec<(usize, Rect, Pos2, std::sync::Arc<egui::Galley>)> = Vec::new();
    let mut drop: Option<(usize, usize, Pos2)> = None;
    let pointer = ui.ctx().pointer_latest_pos();
    // what was touched: (line, chord number) or (line, letter)
    let sel_id = drag_id.with("sel");
    let name_id = drag_id.with("name");
    let mut sel: Option<(usize, usize, bool)> = ui.data(|d| d.get_temp(sel_id));
    let mut name: String = ui.data(|d| d.get_temp(name_id)).unwrap_or_default();
    let mut changed = false;
    // where the options for what was touched are shown: just under it
    let mut anchor: Option<Pos2> = None;
    if let Some((li, i, is_chord)) = sel {
        let valid = match lines.get(li) {
            Some(Line::Lyric { words, chords }) => if is_chord { i < chords.len() } else { i <= words.chars().count() },
            _ => false,
        };
        if !valid {
            sel = None;
        }
    }
    // the chords this song already uses, to pick from
    let mut used: Vec<String> = Vec::new();
    for l in &lines {
        if let Line::Lyric { chords, .. } = l {
            for (_, c) in chords {
                if !used.contains(c) {
                    used.push(c.clone());
                }
            }
        }
    }
    let typed = |n: &str| {
        let n = n.trim().replace(['[', ']'], "");
        (!n.is_empty()).then_some(n)
    };
    egui::Frame::default().fill(Color32::from_rgb(0xE2, 0xF4, 0xF1)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        match sel {
            None => {
                // the computer is used with the mouse, phones and tablets with a finger
                let hint = if cfg!(any(target_os = "android", target_os = "ios")) {
                    "Arraste um acorde para o mudar de sítio. Toque numa letra para pôr um acorde, ou num acorde para o apagar ou trocar."
                } else {
                    "Arraste um acorde com o rato para o mudar de sítio. Clique numa letra para pôr um acorde, ou num acorde para o apagar ou trocar."
                };
                ui.label(egui::RichText::new(crate::i18n::tr(hint)).size(14.0).color(Color32::from_gray(40)));
            }
            Some(_) => {
                ui.label(egui::RichText::new(crate::i18n::tr("As opções estão junto ao acorde ou à letra escolhida.")).size(14.0).color(Color32::from_gray(40)));
            }
        }
    });
    ui.add_space(6.0);
    for (li, line) in lines.iter().enumerate() {
        match line {
            Line::Other(t) => {
                let heading = t.trim().ends_with(':');
                ui.label(egui::RichText::new(if t.is_empty() { " " } else { t.as_str() }).size(if heading { 17.0 } else { 15.0 }).color(if heading { ink } else { faint }).strong());
            }
            Line::Lyric { words, chords } => {
                let galley = ui.painter().layout_no_wrap(if words.is_empty() { " ".into() } else { words.clone() }, font.clone(), ink);
                let chord_h = 28.0;
                let w = (galley.size().x + 60.0).max(ui.available_width());
                let (rect, _) = ui.allocate_exact_size(vec2(w, chord_h + galley.size().y + 6.0), Sense::hover());
                let origin = pos2(rect.left() + 4.0, rect.top() + chord_h);
                // touching the words picks the letter for a new chord
                let words_rect = Rect::from_min_max(pos2(rect.left(), origin.y), rect.max);
                let wr = ui.interact(words_rect, drag_id.with(("words", li)), Sense::click());
                if wr.clicked() {
                    if let Some(p) = wr.interact_pointer_pos() {
                        sel = Some((li, galley.cursor_from_pos(p - origin).ccursor.index, false));
                        name.clear();
                    }
                }
                if let Some((sl, si, false)) = sel {
                    if sl == li {
                        let x = origin.x + galley.pos_from_ccursor(CCursor::new(si)).min.x;
                        anchor = Some(pos2(x - 10.0, rect.bottom() + 2.0));
                        ui.painter().line_segment([pos2(x, rect.top() + 4.0), pos2(x, origin.y + galley.size().y)], Stroke::new(2.5_f32, Color32::from_rgb(0xF0, 0x8A, 0x24)));
                    }
                }
                if let Some((_, a, b)) = sung.filter(|s| s.0 == li) {
                    let (xa, xb) = (galley.pos_from_ccursor(CCursor::new(a)).min.x, galley.pos_from_ccursor(CCursor::new(b)).min.x);
                    let hl = Rect::from_min_max(pos2(origin.x + xa - 3.0, origin.y - 1.0), pos2(origin.x + xb + 3.0, origin.y + galley.size().y + 2.0));
                    ui.painter().rect_filled(hl, CornerRadius::same(5), Color32::from_rgb(0xFF, 0xD8, 0x4A));
                    // a new line: bring it into view
                    let seen_id = drag_id.with("sung-line");
                    if ui.data(|d| d.get_temp::<usize>(seen_id)) != Some(li) {
                        ui.data_mut(|d| d.insert_temp(seen_id, li));
                        ui.scroll_to_rect(rect, Some(egui::Align::Center));
                    }
                }
                ui.painter().galley(origin, galley.clone(), ink);
                let mut next_free = f32::MIN;
                for (k, (at, cname)) in chords.iter().enumerate() {
                    let x = origin.x + galley.pos_from_ccursor(CCursor::new(*at)).min.x;
                    let tw = ui.painter().layout_no_wrap(cname.clone(), chord_font.clone(), Color32::WHITE).size().x;
                    let left = x.max(next_free);
                    let chip = Rect::from_min_size(pos2(left, rect.top() + 1.0), vec2(tw + 14.0, 25.0));
                    next_free = chip.right() + 3.0;
                    #[cfg(test)]
                    ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<(usize, usize, Rect)>>(Id::new("test-chips")).push((li, k, chip)));
                    let resp = ui.interact(chip, drag_id.with((li, k)), Sense::click_and_drag());
                    if resp.drag_started() {
                        // measured from where the button went down (the drag only
                        // starts after the mouse has moved a little)
                        let from = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
                        let grab = from.map(|p| chip.min - p).unwrap_or_default();
                        dragging = Some((li, k, grab));
                    }
                    if resp.clicked() {
                        sel = Some((li, k, true));
                        name.clear();
                        // for whoever shows the editor: which letter's chord was touched
                        ui.data_mut(|d| d.insert_temp(drag_id.with("picked"), (li, *at)));
                    }
                    let held = dragging.is_some_and(|d| d.0 == li && d.1 == k);
                    if held && resp.drag_stopped() {
                        if let (Some(p), Some(d)) = (resp.interact_pointer_pos().or(pointer), dragging) {
                            drop = Some((li, k, p + d.2));
                        }
                        dragging = None;
                    }
                    if resp.hovered() || held {
                        ui.ctx().set_cursor_icon(if held { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                    }
                    // the letter it is on, and the box
                    ui.painter().line_segment([pos2(x, chip.bottom()), pos2(x, origin.y + 3.0)], Stroke::new(1.5_f32, CHORD_BG.gamma_multiply(if held { 0.3 } else { 0.8 })));
                    ui.painter().rect_filled(chip, CornerRadius::same(6), if held { CHORD_BG.gamma_multiply(0.3) } else { CHORD_BG });
                    if sel == Some((li, k, true)) {
                        anchor = Some(pos2(chip.left() - 10.0, rect.bottom() + 2.0));
                        ui.painter().rect_stroke(chip.expand(2.0), CornerRadius::same(7), Stroke::new(2.5_f32, Color32::from_rgb(0xF0, 0x8A, 0x24)), StrokeKind::Outside);
                    }
                    ui.painter().text(chip.center(), Align2::CENTER_CENTER, cname, chord_font.clone(), Color32::WHITE);
                }
                #[cfg(test)]
                {
                    let xs: Vec<f32> = (0..=words.chars().count()).map(|i| origin.x + galley.pos_from_ccursor(CCursor::new(i)).min.x).collect();
                    ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<(usize, f32, Vec<f32>)>>(Id::new("test-letters")).push((li, origin.y, xs)));
                }
                placed.push((li, rect, origin, galley));
            }
        }
    }
    // the options, floating just under the chord or letter touched
    if let (Some((li, i, is_chord)), Some(at)) = (sel, anchor) {
        egui::Area::new(drag_id.with("options")).order(egui::Order::Foreground).fixed_pos(at).constrain(true).show(ui.ctx(), |ui| {
            egui::Frame::default()
                .fill(Color32::from_rgb(0xE2, 0xF4, 0xF1))
                .stroke(Stroke::new(1.5_f32, CHORD_BG))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(8))
                .shadow(egui::epaint::Shadow { offset: [0, 3], blur: 10, spread: 0, color: Color32::from_black_alpha(60) })
                .show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.horizontal_wrapped(|ui| {
                    if is_chord {
                        let current = match &lines[li] { Line::Lyric { chords, .. } => chords[i].1.clone(), _ => String::new() };
                        ui.label(egui::RichText::new(crate::tf!("Acorde {c}:", c = current)).size(15.0).strong().color(Color32::from_gray(30)));
                        if ui.add(egui::Button::new(egui::RichText::new(crate::i18n::tr("Apagar")).color(Color32::WHITE)).fill(Color32::from_rgb(0xC0, 0x39, 0x2B)).min_size(vec2(80.0, 30.0))).clicked() {
                            if let Line::Lyric { chords, .. } = &mut lines[li] {
                                chords.remove(i);
                            }
                            changed = true;
                            sel = None;
                        }
                        ui.label(egui::RichText::new(crate::i18n::tr("ou trocar por:")).color(Color32::from_gray(40)));
                    } else {
                        ui.label(egui::RichText::new(crate::i18n::tr("Pôr um acorde aqui:")).size(15.0).strong().color(Color32::from_gray(30)));
                    }
                    let mut pick: Option<String> = None;
                    for c in &used {
                        if ui.add(egui::Button::new(egui::RichText::new(c).color(Color32::WHITE)).fill(CHORD_BG).min_size(vec2(44.0, 30.0))).clicked() {
                            pick = Some(c.clone());
                        }
                    }
                    let field = ui.add(egui::TextEdit::singleline(&mut name).hint_text(crate::i18n::tr("outro, ex.: Bm7")).desired_width(110.0));
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.add(egui::Button::new("OK").min_size(vec2(44.0, 30.0))).clicked() || enter) && pick.is_none() {
                        pick = typed(&name);
                    }
                    if let Some(c) = pick.filter(|_| sel.is_some()) {
                        if let Line::Lyric { chords, .. } = &mut lines[li] {
                            if is_chord {
                                chords[i].1 = c;
                            } else {
                                let pos = chords.iter().position(|x| x.0 > i).unwrap_or(chords.len());
                                chords.insert(pos, (i, c));
                            }
                        }
                        name.clear();
                        changed = true;
                        sel = None;
                    }
                    if ui.button(crate::i18n::tr("Fechar")).clicked() {
                        sel = None;
                    }
                                    });
                });
        });
    }
    // the box being dragged follows the finger, and shows where it will land
    if let (Some((li, k, grab)), Some(p)) = (dragging, pointer) {
        if let Some(Line::Lyric { chords, .. }) = lines.get(li) {
            if let Some((_, name)) = chords.get(k) {
                let anchor = p + grab;
                if let Some((_, _, origin, galley)) = target(&placed, anchor) {
                    let c = galley.cursor_from_pos(vec2(anchor.x - origin.x, galley.size().y / 2.0));
                    let x = origin.x + galley.pos_from_cursor(&c).min.x;
                    ui.painter().line_segment([pos2(x, origin.y - 2.0), pos2(x, origin.y + galley.size().y)], Stroke::new(2.5_f32, Color32::from_rgb(0xF0, 0x8A, 0x24)));
                }
                let layer = egui::LayerId::new(egui::Order::Tooltip, drag_id);
                let painter = ui.ctx().layer_painter(layer);
                let tw = painter.layout_no_wrap(name.clone(), chord_font.clone(), Color32::WHITE).size().x;
                let chip = Rect::from_min_size(anchor, vec2(tw + 14.0, 25.0));
                painter.rect_filled(chip.expand(2.0), CornerRadius::same(7), Color32::from_black_alpha(90));
                painter.rect_filled(chip, CornerRadius::same(6), CHORD_BG);
                painter.rect_stroke(chip, CornerRadius::same(6), Stroke::new(1.5_f32, Color32::WHITE), StrokeKind::Inside);
                painter.text(chip.center(), Align2::CENTER_CENTER, name, chord_font.clone(), Color32::WHITE);
                ui.ctx().request_repaint();
            }
        }
    }
    // a drag that ended outside the box (the finger lifted elsewhere)
    if dragging.is_some() && !ui.ctx().input(|i| i.pointer.any_down()) {
        if let (Some((li, k, grab)), Some(p)) = (dragging, pointer) {
            drop = Some((li, k, p + grab));
        }
        dragging = None;
    }
    if let Some((li, k, anchor)) = drop {
        if let Some((to, _, origin, galley)) = target(&placed, anchor) {
            let at = galley.cursor_from_pos(vec2(anchor.x - origin.x, galley.size().y / 2.0)).ccursor.index;
            move_chord(&mut lines, li, k, to, at);
            changed = true;
            sel = None;
        }
    }
    ui.data_mut(|d| {
        match dragging {
            Some(v) => d.insert_temp(drag_id, v),
            None => d.remove::<(usize, usize, egui::Vec2)>(drag_id),
        }
        match sel {
            Some(v) => d.insert_temp(sel_id, v),
            None => d.remove::<(usize, usize, bool)>(sel_id),
        }
        d.insert_temp(name_id, name);
    });
    if changed {
        let new = join(&lines);
        if new != *text {
            *text = new;
            return true;
        }
    }
    false
}

/// The lyric line under (or nearest above/below) a point.
fn target(placed: &[(usize, Rect, Pos2, std::sync::Arc<egui::Galley>)], p: Pos2) -> Option<(usize, Rect, Pos2, std::sync::Arc<egui::Galley>)> {
    // the chord box sits above the words: aim with its bottom part
    let y = p.y + 20.0;
    placed
        .iter()
        .min_by(|a, b| {
            let d = |r: &Rect| if y < r.top() { r.top() - y } else if y > r.bottom() { y - r.bottom() } else { 0.0 };
            d(&a.1).total_cmp(&d(&b.1))
        })
        .filter(|x| {
            let r = x.1;
            y > r.top() - 60.0 && y < r.bottom() + 60.0
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The editor in a window-less frame, with the mouse events given.
    fn frame(ctx: &egui::Context, text: &mut String, t: f64, events: Vec<egui::Event>) -> bool {
        ctx.data_mut(|d| {
            d.remove::<Vec<(usize, usize, Rect)>>(Id::new("test-chips"));
            d.remove::<Vec<(usize, f32, Vec<f32>)>>(Id::new("test-letters"));
        });
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))), time: Some(t), events, ..Default::default() };
        let mut changed = false;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                changed |= editor(ui, "t", text, false);
            });
        });
        changed
    }

    fn press(p: Pos2, down: bool) -> egui::Event {
        egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }
    }

    #[test]
    fn a_chord_is_dragged_with_the_mouse_to_another_syllable() {
        let ctx = egui::Context::default();
        let mut text = "Song\n\nVerse:\n[C]Hello my [G]friend\nGoodbye now".to_string();
        frame(&ctx, &mut text, 0.0, vec![]);
        frame(&ctx, &mut text, 0.1, vec![]);
        let chips: Vec<(usize, usize, Rect)> = ctx.data(|d| d.get_temp(Id::new("test-chips"))).unwrap();
        let letters: Vec<(usize, f32, Vec<f32>)> = ctx.data(|d| d.get_temp(Id::new("test-letters"))).unwrap();
        let g = chips.iter().find(|c| c.0 == 3 && c.1 == 1).expect("the G box").2;
        let next = letters.iter().find(|l| l.0 == 4).expect("the next line");
        // grab G by its middle, drop its left edge on the "b" of "Goodbye"
        let grab = g.center();
        let to = pos2(next.2[4] + (grab.x - g.left()), next.1 - 28.0 + (grab.y - g.top()));
        let mut t = 0.2;
        frame(&ctx, &mut text, t, vec![egui::Event::PointerMoved(grab)]);
        t += 0.05;
        frame(&ctx, &mut text, t, vec![press(grab, true)]);
        for k in 1..=10 {
            t += 0.03;
            let p = grab + (to - grab) * (k as f32 / 10.0);
            frame(&ctx, &mut text, t, vec![egui::Event::PointerMoved(p)]);
        }
        t += 0.05;
        let changed = frame(&ctx, &mut text, t, vec![press(to, false)]);
        assert!(changed, "{text}");
        assert_eq!(text, "Song\n\nVerse:\n[C]Hello my friend\nGood[G]bye now");
        // a click on a letter, then on the song's C, puts a C there
        frame(&ctx, &mut text, t + 0.5, vec![]);
        let letters: Vec<(usize, f32, Vec<f32>)> = ctx.data(|d| d.get_temp(Id::new("test-letters"))).unwrap();
        let line = letters.iter().find(|l| l.0 == 3).unwrap();
        let at = pos2((line.2[6] + line.2[7]) / 2.0 - 3.0, line.1 + 10.0);
        t += 1.0;
        frame(&ctx, &mut text, t, vec![egui::Event::PointerMoved(at), press(at, true)]);
        frame(&ctx, &mut text, t + 0.05, vec![press(at, false)]);
        let sel: Option<(usize, usize, bool)> = ctx.data(|d| d.get_temp(Id::new(("chordmove", "t")).with("sel")));
        assert_eq!(sel, Some((3, 6, false)), "the letter 'm' is picked");
    }

    #[test]
    fn the_first_verse_moves_even_without_an_empty_line_before_it() {
        let lines = split("{title: Song}\n{key: G}\n[G]Hello\n[D]World\n\n[C]Second");
        assert_eq!(lines.iter().filter(|l| matches!(l, Line::Lyric { .. })).count(), 3);
    }

    #[test]
    fn a_chord_on_a_letter_has_the_time_that_letter_is_sung() {
        // line 3: "Um dia eu vou" — "dia" (letters 3..6) sung 1.4–1.9 s
        let t = vec![(3, 0, 2, 1.0, 1.4), (3, 3, 6, 1.4, 1.9), (3, 7, 9, 2.0, 2.2)];
        assert_eq!(time_of_letter(&t, 3, 3), Some(1.4));
        let mid = time_of_letter(&t, 3, 4).unwrap();
        assert!(mid > 1.5 && mid < 1.6, "{mid}");
        // on a space before "eu": that word
        assert_eq!(time_of_letter(&t, 3, 6), Some(2.0));
        assert_eq!(time_of_letter(&t, 9, 0), None);
    }

    #[test]
    fn a_repeated_chord_line_stays_as_it_is() {
        let l = split("Song\n\nIntro:\n[Am] [F] [Dm] [G] x4\n[C]Xis");
        assert_eq!(l[3], Line::Other("[Am] [F] [Dm] [G] x4".into()));
        assert!(matches!(&l[4], Line::Lyric { .. }));
    }

    #[test]
    fn the_word_being_sung_is_found_in_the_chart() {
        let text = "Song\n\nVerse:\n[G]Um dia eu [D]vou\n[C]Outro dia";
        let heard: Vec<(String, f32, f32)> = [("Um", 1.0, 1.4), ("dia", 1.4, 1.9), ("eu", 2.0, 2.2), ("vou,", 2.2, 3.0), ("Outro", 6.0, 6.5), ("dia", 6.5, 7.0)].iter().map(|(w, a, b)| (w.to_string(), *a, *b)).collect();
        let t = word_times(text, &heard);
        assert_eq!(t.len(), 6);
        // "vou" on line 3, letters 10..13 (the chords are not letters)
        assert_eq!(sung_at(&t, 2.5), Some((3, 10, 13)));
        // a long rest after "vou": nothing lit until "Outro"
        assert_eq!(sung_at(&t, 4.5), None);
        assert_eq!(sung_at(&t, 6.1), Some((4, 0, 5)));
    }

    #[test]
    fn chords_move_to_another_letter_and_line() {
        let text = "Song\nArtist\nKey: C\n\nVerse:\n[C]Hello my [G]friend\nGood[Am]bye now\n[F] [G]";
        let mut lines = split(text);
        assert_eq!(join(&lines), text, "nothing moved, nothing changes");
        assert!(matches!(&lines[5], Line::Lyric { words, chords } if words == "Hello my friend" && chords == &vec![(0, "C".to_string()), (9, "G".to_string())]));
        assert!(matches!(&lines[4], Line::Other(_)) && matches!(&lines[7], Line::Other(_)));
        // G one syllable later ("frie[G]nd" → "fr[G]iend"), Am to the start of its line
        move_chord(&mut lines, 5, 1, 5, 11);
        move_chord(&mut lines, 6, 0, 6, 0);
        assert_eq!(join(&lines), "Song\nArtist\nKey: C\n\nVerse:\n[C]Hello my fr[G]iend\n[Am]Goodbye now\n[F] [G]");
        // C onto the next line, past its end
        move_chord(&mut lines, 5, 0, 6, 99);
        assert_eq!(join(&lines), "Song\nArtist\nKey: C\n\nVerse:\nHello my fr[G]iend\n[Am]Goodbye now[C]\n[F] [G]");
    }
}
