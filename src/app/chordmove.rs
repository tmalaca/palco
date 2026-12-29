//! Moving chords with a finger or the mouse: the chart is shown as lyrics
//! with each chord in a box above the letter it sits on; dragging a box onto
//! another letter (of any lyric line) moves the chord there. Touching a
//! letter, or the empty space above it, offers to put a chord there; the × on
//! a chord's corner removes it, and touching the chord offers to change it.
//! Lines of chords only ("[Am] [F] x4") work the same way.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use egui::text::CCursor;

/// One line of the chart: its words, and each chord with the letter
/// (character index) it stands before. Other lines are shown as they are.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Lyric { words: String, chords: Vec<(usize, String)> },
    /// chords only, as written ("[Am] [F] x4")
    Chords(String),
    Other(String),
}

/// Section names, "Key: G" and the like, directives, the title block.
fn is_other(l: &str, in_header: bool) -> bool {
    let t = l.trim();
    if in_header || crate::tab::is_tab_line(t) || t.is_empty() || t.starts_with('{') || t.starts_with('#') || t.ends_with(':') {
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
            out.push(Line::Chords(l.to_string()));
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
            Line::Other(t) | Line::Chords(t) => out.push(t.clone()),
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
/// A line of chords only, cut into its chords and what is written between them.
enum Bit {
    Text(String),
    Chord(String),
}

fn bits(l: &str) -> Vec<Bit> {
    let mut out = Vec::new();
    let mut rest = l;
    while let Some(a) = rest.find('[') {
        let Some(b) = rest[a..].find(']') else { break };
        if a > 0 {
            out.push(Bit::Text(rest[..a].to_string()));
        }
        out.push(Bit::Chord(rest[a + 1..a + b].to_string()));
        rest = &rest[a + b + 1..];
    }
    if !rest.is_empty() {
        out.push(Bit::Text(rest.to_string()));
    }
    out
}

fn unbits(b: &[Bit]) -> String {
    b.iter()
        .map(|b| match b {
            Bit::Text(t) => t.clone(),
            Bit::Chord(c) => format!("[{c}]"),
        })
        .collect()
}

/// Which piece is chord number `k`.
fn nth_chord(b: &[Bit], k: usize) -> Option<usize> {
    b.iter().enumerate().filter(|(_, x)| matches!(x, Bit::Chord(_))).nth(k).map(|(i, _)| i)
}

/// The line's chords, in order.
fn chord_names(line: &Line) -> Vec<String> {
    match line {
        Line::Lyric { chords, .. } => chords.iter().map(|c| c.1.clone()).collect(),
        Line::Chords(l) => bits(l).into_iter().filter_map(|b| if let Bit::Chord(c) = b { Some(c) } else { None }).collect(),
        Line::Other(_) => Vec::new(),
    }
}

/// Take chord `k` out of the line.
fn take(line: &mut Line, k: usize) -> Option<String> {
    match line {
        Line::Lyric { chords, .. } => (k < chords.len()).then(|| chords.remove(k).1),
        Line::Chords(l) => {
            let mut b = bits(l);
            let i = nth_chord(&b, k)?;
            let Bit::Chord(name) = b.remove(i) else { return None };
            // with the space that separated it
            match b.get_mut(i) {
                Some(Bit::Text(t)) if t.starts_with(' ') => {
                    t.remove(0);
                }
                None => {
                    if let Some(Bit::Text(t)) = b.last_mut() {
                        t.truncate(t.trim_end().len());
                    }
                }
                _ => {}
            }
            *l = unbits(&b);
            Some(name)
        }
        Line::Other(_) => None,
    }
}

/// Put a chord before letter `at`; in a line of chords only, before chord number `at`.
fn put(line: &mut Line, at: usize, name: String) {
    match line {
        Line::Lyric { words, chords } => {
            let at = at.min(words.chars().count());
            let pos = chords.iter().position(|c| c.0 > at).unwrap_or(chords.len());
            chords.insert(pos, (at, name));
        }
        Line::Chords(l) => {
            let mut b = bits(l);
            let space = || Bit::Text(" ".into());
            if let Some(i) = nth_chord(&b, at) {
                b.splice(i..i, [Bit::Chord(name), space()]);
            } else if let Some(last) = b.iter().rposition(|x| matches!(x, Bit::Chord(_))) {
                b.splice(last + 1..last + 1, [space(), Bit::Chord(name)]);
            } else {
                b.insert(0, Bit::Chord(name));
            }
            *l = unbits(&b);
        }
        Line::Other(_) => {}
    }
}

/// Another name for chord `k`.
fn rename(line: &mut Line, k: usize, name: String) {
    match line {
        Line::Lyric { chords, .. } => {
            if let Some(c) = chords.get_mut(k) {
                c.1 = name;
            }
        }
        Line::Chords(l) => {
            let mut b = bits(l);
            if let Some(i) = nth_chord(&b, k) {
                b[i] = Bit::Chord(name);
                *l = unbits(&b);
            }
        }
        Line::Other(_) => {}
    }
}

/// Move chord `k` of line `from` to letter `at` of line `to` (in a line of
/// chords only: before chord number `at`).
pub(crate) fn move_chord(lines: &mut [Line], from: usize, k: usize, to: usize, mut at: usize) {
    // only onto a line that takes chords; anywhere else it stays where it was
    if !matches!(lines.get(to), Some(Line::Lyric { .. } | Line::Chords(_))) {
        return;
    }
    if from == to && matches!(lines[to], Line::Chords(_)) {
        // let go where it already is, or counted without itself
        if at == k || at == k + 1 {
            return;
        }
        if at > k {
            at -= 1;
        }
    }
    if let Some(name) = lines.get_mut(from).and_then(|l| take(l, k)) {
        put(&mut lines[to], at, name);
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

/// What is being touched in the editor, passed from line to line while drawing.
struct Touch {
    /// (line, chord number, from the finger to the box's corner)
    dragging: Option<(usize, usize, egui::Vec2)>,
    /// a chord let go: (line, chord number, the box's corner)
    drop: Option<(usize, usize, Pos2)>,
    /// (line, chord number, true) or (line, letter, false)
    sel: Option<(usize, usize, bool)>,
    /// the chord name being typed
    name: String,
    /// a place was just picked: the name can be typed at once
    focus: bool,
    /// the × of this chord was clicked: (line, chord number)
    remove: Option<(usize, usize)>,
    /// where the options for what was touched are shown: just under it
    anchor: Option<Pos2>,
}

/// Where a line was drawn, to know where a dragged chord lands.
#[derive(Clone)]
enum Spots {
    /// the words' top left corner and their letters
    Words(Pos2, std::sync::Arc<egui::Galley>),
    /// a line of chords only: their boxes
    Boxes(Vec<Rect>),
}

impl Spots {
    /// The place nearest to `x`: its number (letter or chord), and where it is.
    fn at(&self, x: f32) -> (usize, f32) {
        match self {
            Spots::Words(origin, galley) => {
                let i = galley.cursor_from_pos(vec2(x - origin.x, galley.size().y / 2.0)).ccursor.index;
                (i, self.x_of(i))
            }
            Spots::Boxes(b) => {
                let i = b.iter().filter(|r| r.center().x < x).count();
                (i, self.x_of(i))
            }
        }
    }

    fn x_of(&self, i: usize) -> f32 {
        match self {
            Spots::Words(origin, galley) => origin.x + galley.pos_from_ccursor(CCursor::new(i)).min.x,
            Spots::Boxes(b) => match b.get(i) {
                Some(r) => r.left() - BOX_GAP / 2.0,
                None => b.last().map_or(0.0, |r| r.right() + BOX_GAP / 2.0),
            },
        }
    }
}

const PICKED: Color32 = Color32::from_rgb(0xF0, 0x8A, 0x24);
const DELETE: Color32 = Color32::from_rgb(0xC0, 0x39, 0x2B);
/// Between the boxes of a line of chords only.
const BOX_GAP: f32 = 10.0;
/// Phones and tablets are used with a finger, the computer with the mouse.
const FINGER: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// One chord's box: dragged, touched, drawn.
#[allow(clippy::too_many_arguments)]
fn chord_box(ui: &mut Ui, drag_id: Id, (li, k): (usize, usize), chip: Rect, cname: &str, letter: Option<(usize, Pos2)>, under: f32, st: &mut Touch) {
    #[cfg(test)]
    ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<(usize, usize, Rect)>>(Id::new("test-chips")).push((li, k, chip)));
    let resp = ui.interact(chip, drag_id.with((li, k)), Sense::click_and_drag());
    if resp.drag_started() {
        // measured from where the button went down (the drag only
        // starts after the mouse has moved a little)
        let from = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
        st.dragging = Some((li, k, from.map(|p| chip.min - p).unwrap_or_default()));
    }
    if resp.clicked() {
        st.sel = Some((li, k, true));
        st.name.clear();
        if let Some((at, _)) = letter {
            // for whoever shows the editor: which letter's chord was touched
            ui.data_mut(|d| d.insert_temp(drag_id.with("picked"), (li, at)));
        }
    }
    let held = st.dragging.is_some_and(|d| d.0 == li && d.1 == k);
    if held && resp.drag_stopped() {
        if let (Some(p), Some(d)) = (resp.interact_pointer_pos().or(ui.ctx().pointer_latest_pos()), st.dragging) {
            st.drop = Some((li, k, p + d.2));
        }
        st.dragging = None;
    }
    if resp.hovered() || held {
        ui.ctx().set_cursor_icon(if held { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
    // the letter it is on, and the box
    if let Some((_, to)) = letter {
        ui.painter().line_segment([pos2(to.x, chip.bottom()), to], Stroke::new(1.5_f32, CHORD_BG.gamma_multiply(if held { 0.3 } else { 0.8 })));
    }
    ui.painter().rect_filled(chip, CornerRadius::same(6), if held { CHORD_BG.gamma_multiply(0.3) } else { CHORD_BG });
    if st.sel == Some((li, k, true)) {
        st.anchor = Some(pos2(chip.left() - 10.0, under));
        ui.painter().rect_stroke(chip.expand(2.0), CornerRadius::same(7), Stroke::new(2.5_f32, PICKED), StrokeKind::Outside);
    }
    ui.painter().text(chip.center(), Align2::CENTER_CENTER, cname, FontId::proportional(16.0), Color32::WHITE);
}

/// The × that removes a chord, on the corner of its box while the mouse is
/// over it or after it was touched.
fn remove_mark(ui: &mut Ui, drag_id: Id, (li, k): (usize, usize), chip: Rect, st: &mut Touch) {
    let c = pos2(chip.right() - 1.0, chip.top() + 1.0);
    let hit = Rect::from_center_size(c, egui::Vec2::splat(if FINGER { 30.0 } else { 17.0 }));
    let picked = st.sel == Some((li, k, true));
    if st.dragging.is_some() || !(picked || !FINGER && ui.rect_contains_pointer(chip.union(hit))) {
        return;
    }
    let resp = ui.interact(hit, drag_id.with(("remove", li, k)), Sense::click());
    if resp.clicked() {
        st.remove = Some((li, k));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let r = if FINGER { 10.0 } else if resp.hovered() { 8.5 } else { 7.5 };
    ui.painter().circle(c, r, DELETE, Stroke::new(1.5_f32, Color32::WHITE));
    let a = r * 0.38;
    for s in [a, -a] {
        ui.painter().line_segment([c + vec2(-a, -s), c + vec2(a, s)], Stroke::new(1.8_f32, Color32::WHITE));
    }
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
    let (sel_id, name_id, focus_id) = (drag_id.with("sel"), drag_id.with("name"), drag_id.with("focus"));
    let mut st = ui.data(|d| Touch {
        dragging: d.get_temp(drag_id),
        drop: None,
        sel: d.get_temp(sel_id),
        name: d.get_temp(name_id).unwrap_or_default(),
        focus: d.get_temp(focus_id).unwrap_or(false),
        remove: None,
        anchor: None,
    });
    // where each line that takes chords was drawn
    let mut placed: Vec<(usize, Rect, Spots)> = Vec::new();
    let pointer = ui.ctx().pointer_latest_pos();
    let mut changed = false;
    if let Some((li, i, is_chord)) = st.sel {
        let valid = lines.get(li).is_some_and(|l| {
            let n = chord_names(l).len();
            match l {
                _ if is_chord => i < n,
                Line::Lyric { words, .. } => i <= words.chars().count(),
                Line::Chords(_) => i <= n,
                Line::Other(_) => false,
            }
        });
        if !valid {
            st.sel = None;
        }
    }
    // the chords this song already uses, to pick from
    let mut used: Vec<String> = Vec::new();
    for c in lines.iter().flat_map(chord_names) {
        if !used.contains(&c) {
            used.push(c);
        }
    }
    let typed = |n: &str| {
        let n = n.trim().replace(['[', ']'], "");
        (!n.is_empty()).then_some(n)
    };
    egui::Frame::default().fill(Color32::from_rgb(0xE2, 0xF4, 0xF1)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let hints = if FINGER {
            ["Adicionar: toque por cima da sílaba onde quer o acorde.", "Remover: toque no acorde e depois no ×.", "Mudar de sítio: arraste o acorde."]
        } else {
            ["Adicionar: clique por cima da sílaba onde quer o acorde.", "Remover: passe o rato no acorde e clique no ×.", "Mudar de sítio: arraste o acorde."]
        };
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for h in hints {
                ui.label(egui::RichText::new(crate::i18n::tr(h)).size(14.0).color(Color32::from_gray(40)));
            }
        });
    });
    ui.add_space(6.0);
    for (li, line) in lines.iter().enumerate() {
        let (rect, spots) = match line {
            Line::Other(t) => {
                let heading = t.trim().ends_with(':');
                ui.label(egui::RichText::new(if t.is_empty() { " " } else { t.as_str() }).size(if heading { 17.0 } else { 15.0 }).color(if heading { ink } else { faint }).strong());
                continue;
            }
            Line::Lyric { words, .. } => {
                let galley = ui.painter().layout_no_wrap(if words.is_empty() { " ".into() } else { words.clone() }, font.clone(), ink);
                let chord_h = 32.0;
                let w = (galley.size().x + 60.0).max(ui.available_width());
                let (rect, _) = ui.allocate_exact_size(vec2(w, chord_h + galley.size().y + 4.0), Sense::hover());
                (rect, Spots::Words(pos2(rect.left() + 4.0, rect.top() + chord_h), galley))
            }
            Line::Chords(l) => {
                // the boxes side by side, what is written between them as text
                let mut x = 4.0;
                let mut boxes = Vec::new();
                let mut marks = Vec::new();
                for b in bits(l) {
                    let (t, f) = match &b {
                        Bit::Chord(c) => (c.clone(), chord_font.clone()),
                        Bit::Text(t) => (t.trim().to_string(), FontId::proportional(15.0)),
                    };
                    let g = ui.painter().layout_no_wrap(t, f, faint);
                    if matches!(b, Bit::Chord(_)) {
                        boxes.push(Rect::from_min_size(pos2(x, 7.0), vec2(g.size().x + 14.0, 25.0)));
                        x += g.size().x + 14.0 + BOX_GAP;
                    } else if g.size().x > 0.5 {
                        let w = g.size().x;
                        marks.push((x, g));
                        x += w + BOX_GAP;
                    }
                }
                let (rect, _) = ui.allocate_exact_size(vec2((x + 40.0).max(ui.available_width()), 38.0), Sense::hover());
                for (x, g) in marks {
                    ui.painter().galley(pos2(rect.left() + x, rect.top() + 19.5 - g.size().y / 2.0), g, faint);
                }
                (rect, Spots::Boxes(boxes.into_iter().map(|b| b.translate(rect.min.to_vec2())).collect()))
            }
        };
        // touching the line (the words, or the empty space above them) picks
        // where a new chord goes
        let wr = ui.interact(rect, drag_id.with(("words", li)), Sense::click());
        if wr.clicked() {
            if let Some(p) = wr.interact_pointer_pos() {
                st.sel = Some((li, spots.at(p.x).0, false));
                st.name.clear();
                st.focus = !FINGER;
            }
        }
        if let Some((_, si, _)) = st.sel.filter(|s| s.0 == li && !s.2) {
            let x = spots.x_of(si);
            st.anchor = Some(pos2(x - 10.0, rect.bottom() + 2.0));
            ui.painter().line_segment([pos2(x, rect.top() + 4.0), pos2(x, rect.bottom() - 4.0)], Stroke::new(2.5_f32, PICKED));
        } else if let Some(p) = pointer.filter(|_| !FINGER && wr.hovered() && st.dragging.is_none()) {
            // where a click would put a chord
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let x = spots.at(p.x).1;
            let c = if let Spots::Words(origin, _) = &spots {
                let ghost = Rect::from_min_size(pos2(x, rect.top() + 5.0), vec2(26.0, 25.0));
                ui.painter().line_segment([pos2(x, ghost.bottom()), pos2(x, origin.y + 3.0)], Stroke::new(1.5_f32, CHORD_BG));
                ui.painter().rect(ghost, CornerRadius::same(6), Color32::from_rgb(0xD3, 0xEE, 0xEA), Stroke::new(1.5_f32, CHORD_BG), StrokeKind::Inside);
                ghost.center()
            } else {
                let c = pos2(x, rect.top() + 6.0);
                ui.painter().line_segment([c, pos2(x, rect.bottom() - 4.0)], Stroke::new(2.0_f32, CHORD_BG));
                ui.painter().circle(c, 6.5, Color32::from_rgb(0xD3, 0xEE, 0xEA), Stroke::new(1.5_f32, CHORD_BG));
                c
            };
            for d in [vec2(4.0, 0.0), vec2(0.0, 4.0)] {
                ui.painter().line_segment([c - d, c + d], Stroke::new(2.0_f32, CHORD_BG));
            }
        }
        let mut chips: Vec<Rect> = Vec::new();
        match (line, &spots) {
            (Line::Lyric { words, chords }, Spots::Words(origin, galley)) => {
                let origin = *origin;
                if let Some((_, a, b)) = sung.filter(|s| s.0 == li) {
                    let hl = Rect::from_min_max(pos2(spots.x_of(a) - 3.0, origin.y - 1.0), pos2(spots.x_of(b) + 3.0, origin.y + galley.size().y + 2.0));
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
                    let x = spots.x_of(*at);
                    let tw = ui.painter().layout_no_wrap(cname.clone(), chord_font.clone(), Color32::WHITE).size().x;
                    let chip = Rect::from_min_size(pos2(x.max(next_free), rect.top() + 5.0), vec2(tw + 14.0, 25.0));
                    next_free = chip.right() + 3.0;
                    chord_box(ui, drag_id, (li, k), chip, cname, Some((*at, pos2(x, origin.y + 3.0))), rect.bottom() + 2.0, &mut st);
                    chips.push(chip);
                }
                #[cfg(test)]
                {
                    let xs: Vec<f32> = (0..=words.chars().count()).map(|i| spots.x_of(i)).collect();
                    ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<(usize, f32, Vec<f32>)>>(Id::new("test-letters")).push((li, origin.y, xs)));
                }
                #[cfg(not(test))]
                let _ = words;
            }
            (_, Spots::Boxes(boxes)) => {
                for (k, (chip, cname)) in boxes.iter().zip(chord_names(line)).enumerate() {
                    chord_box(ui, drag_id, (li, k), *chip, &cname, None, rect.bottom() + 2.0, &mut st);
                    chips.push(*chip);
                }
            }
            _ => {}
        }
        // over the boxes, so that a neighbour doesn't cover it
        for (k, chip) in chips.iter().enumerate() {
            remove_mark(ui, drag_id, (li, k), *chip, &mut st);
        }
        placed.push((li, rect, spots));
    }
    // the options, floating just under the chord or letter touched
    if let (Some((li, i, is_chord)), Some(at)) = (st.sel, st.anchor) {
        let area_id = drag_id.with("options");
        // the screen without the system bars and the on-screen keyboard
        let room = crate::widgets::safe_rect(ui.ctx()).shrink(6.0);
        let mut at = at;
        if let Some((_, line, _)) = placed.iter().find(|p| p.0 == li) {
            // a line just chosen, or the keyboard opening over it: bring it back into view
            let view_id = drag_id.with("options-view");
            let now = (li, i, is_chord, ui.clip_rect().height().round() as i32);
            if ui.data(|d| d.get_temp::<(usize, usize, bool, i32)>(view_id)) != Some(now) {
                ui.data_mut(|d| d.insert_temp(view_id, now));
                let clip = ui.clip_rect();
                if line.top() < clip.top() || line.bottom() > clip.bottom() {
                    ui.scroll_to_rect(*line, Some(egui::Align::Center));
                }
            }
            // no room under the line: over it, never on top of the words
            let h = ui.memory(|m| m.area_rect(area_id)).map_or(90.0, |r| r.height());
            if at.y + h > room.bottom() {
                at.y = line.top() - h - 2.0;
            }
        }
        egui::Area::new(area_id).order(egui::Order::Foreground).fixed_pos(at).constrain_to(room).show(ui.ctx(), |ui| {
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
                            let current = chord_names(&lines[li]).get(i).cloned().unwrap_or_default();
                            ui.label(egui::RichText::new(crate::tf!("Acorde {c}:", c = current)).size(15.0).strong().color(Color32::from_gray(30)));
                            if ui.add(egui::Button::new(egui::RichText::new(crate::i18n::tr("Apagar")).color(Color32::WHITE)).fill(DELETE).min_size(vec2(80.0, 30.0))).clicked() {
                                st.remove = Some((li, i));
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
                        let field = ui.add(egui::TextEdit::singleline(&mut st.name).hint_text(crate::i18n::tr("outro, ex.: Bm7")).desired_width(135.0));
                        if st.focus {
                            // (asked to the memory: true even with the window behind others)
                            if ui.memory(|m| m.has_focus(field.id)) {
                                st.focus = false;
                            } else {
                                field.request_focus();
                            }
                        }
                        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (ui.add(egui::Button::new("OK").min_size(vec2(44.0, 30.0))).clicked() || enter) && pick.is_none() {
                            pick = typed(&st.name);
                        }
                        if let Some(c) = pick {
                            if is_chord {
                                rename(&mut lines[li], i, c);
                            } else {
                                put(&mut lines[li], i, c);
                            }
                            st.name.clear();
                            changed = true;
                            st.sel = None;
                        }
                        if ui.button(crate::i18n::tr("Fechar")).clicked() {
                            st.sel = None;
                        }
                    });
                });
        });
        // the keyboard removes the chord picked too
        if is_chord && st.sel.is_some() && !ui.ctx().wants_keyboard_input() {
            let key = |i: &mut egui::InputState, k| i.consume_key(egui::Modifiers::NONE, k);
            if ui.input_mut(|i| key(i, egui::Key::Delete) || key(i, egui::Key::Backspace)) {
                st.remove = Some((li, i));
            }
        }
    }
    if let Some((li, k)) = st.remove {
        changed |= take(&mut lines[li], k).is_some();
        st.sel = None;
    }
    // the box being dragged follows the finger, and shows where it will land
    if let (Some((li, k, grab)), Some(p)) = (st.dragging, pointer) {
        if let Some(name) = lines.get(li).and_then(|l| chord_names(l).get(k).cloned()) {
            let anchor = p + grab;
            if let Some((_, rect, spots)) = target(&placed, anchor) {
                let x = spots.at(anchor.x).1;
                let top = if let Spots::Words(origin, _) = spots { origin.y - 2.0 } else { rect.top() + 3.0 };
                ui.painter().line_segment([pos2(x, top), pos2(x, rect.bottom() - 3.0)], Stroke::new(2.5_f32, PICKED));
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
    // a drag that ended outside the box (the finger lifted elsewhere)
    if st.dragging.is_some() && !ui.ctx().input(|i| i.pointer.any_down()) {
        if let (Some((li, k, grab)), Some(p)) = (st.dragging, pointer) {
            st.drop = Some((li, k, p + grab));
        }
        st.dragging = None;
    }
    if let Some((li, k, anchor)) = st.drop {
        if let Some((to, _, spots)) = target(&placed, anchor) {
            move_chord(&mut lines, li, k, *to, spots.at(anchor.x).0);
            changed = true;
            st.sel = None;
        }
    }
    ui.data_mut(|d| {
        match st.dragging {
            Some(v) => d.insert_temp(drag_id, v),
            None => d.remove::<(usize, usize, egui::Vec2)>(drag_id),
        }
        match st.sel {
            Some(v) => d.insert_temp(sel_id, v),
            None => d.remove::<(usize, usize, bool)>(sel_id),
        }
        d.insert_temp(name_id, st.name);
        d.insert_temp(focus_id, st.focus && st.sel.is_some());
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

/// The line under (or nearest above/below) a point.
fn target(placed: &[(usize, Rect, Spots)], p: Pos2) -> Option<&(usize, Rect, Spots)> {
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
    fn the_options_stay_in_view_when_the_keyboard_opens() {
        let ctx = egui::Context::default();
        let mut text = format!("Song\n\nVerse:\n{}", vec!["[C]Hello my friend"; 40].join("\n"));
        let mut t = 0.0;
        let mut show = |height: f32| {
            t += 0.1;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, height))), time: Some(t), ..Default::default() };
            let mut clip = Rect::NOTHING;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                        clip = ui.clip_rect();
                        editor(ui, "k", &mut text, false);
                    });
                });
            });
            clip
        };
        let id = Id::new(("chordmove", "k"));
        show(1000.0);
        // a letter of a line near the bottom of the tall window
        ctx.data_mut(|d| d.insert_temp(id.with("sel"), (12usize, 3usize, false)));
        for height in [1000.0, 420.0] {
            let mut clip = Rect::NOTHING;
            for _ in 0..20 {
                clip = show(height);
            }
            let letters: Vec<(usize, f32, Vec<f32>)> = ctx.data(|d| d.get_temp(Id::new("test-letters"))).unwrap();
            let y = letters.iter().rev().find(|l| l.0 == 12).unwrap().1;
            assert!(y > clip.top() && y < clip.bottom(), "the words at {y} in {clip:?}");
            let options = ctx.memory(|m| m.area_rect(id.with("options"))).unwrap();
            assert!(options.top() >= 0.0 && options.bottom() <= height, "{options:?}");
            assert!(options.top() > y || options.bottom() < y, "over the words: {options:?}, {y}");
        }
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
        assert_eq!(l[3], Line::Chords("[Am] [F] [Dm] [G] x4".into()));
        assert!(matches!(&l[4], Line::Lyric { .. }));
    }

    #[test]
    fn chords_are_added_and_removed_in_a_line_of_chords_only() {
        let row = || Line::Chords("[Am] [F]  [G] x4".into());
        let text = |l: &Line| join(std::slice::from_ref(l));
        for (at, want) in [(0, "[C] [Am] [F]  [G] x4"), (1, "[Am] [C] [F]  [G] x4"), (3, "[Am] [F]  [G] [C] x4")] {
            let mut l = row();
            put(&mut l, at, "C".into());
            assert_eq!(text(&l), want);
        }
        for (k, want) in [(0, "[F]  [G] x4"), (1, "[Am]  [G] x4"), (2, "[Am] [F]  x4")] {
            let mut l = row();
            assert!(take(&mut l, k).is_some());
            assert_eq!(text(&l), want);
        }
        let mut l = Line::Chords("[Am] [F]".into());
        take(&mut l, 1);
        assert_eq!(text(&l), "[Am]");
        rename(&mut l, 0, "Dm7".into());
        assert_eq!(text(&l), "[Dm7]");
        // moved inside the line, let go where it was, and to a line of words
        let mut lines = vec![Line::Chords("[Am] [F] [G]".into()), Line::Lyric { words: "Um dia".into(), chords: vec![] }];
        move_chord(&mut lines, 0, 0, 0, 1);
        assert_eq!(join(&lines), "[Am] [F] [G]\nUm dia");
        move_chord(&mut lines, 0, 0, 0, 2);
        assert_eq!(join(&lines), "[F] [Am] [G]\nUm dia");
        move_chord(&mut lines, 0, 1, 1, 3);
        assert_eq!(join(&lines), "[F] [G]\nUm [Am]dia");
    }

    /// The mouse goes there and clicks.
    fn click(ctx: &egui::Context, text: &mut String, t: &mut f64, p: Pos2) -> bool {
        let mut changed = false;
        for e in [vec![egui::Event::PointerMoved(p)], vec![], vec![press(p, true)], vec![press(p, false)], vec![], vec![]] {
            *t += 0.2;
            changed |= frame(ctx, text, *t, e);
        }
        changed
    }

    #[test]
    fn a_chord_is_typed_above_a_syllable_and_removed_with_its_cross() {
        let ctx = egui::Context::default();
        let mut text = "Song\n\nIntro:\n[Am] [F] x2\nVerse:\n[C]Hello my friend".to_string();
        let mut t = 0.0;
        frame(&ctx, &mut text, t, vec![]);
        frame(&ctx, &mut text, t, vec![]);
        // a click on the empty space above the "m" of "my", then Bm7 and Enter
        let letters: Vec<(usize, f32, Vec<f32>)> = ctx.data(|d| d.get_temp(Id::new("test-letters"))).unwrap();
        let line = letters.iter().find(|l| l.0 == 5).unwrap();
        click(&ctx, &mut text, &mut t, pos2(line.2[6] + 1.0, line.1 - 15.0));
        frame(&ctx, &mut text, t + 0.1, vec![egui::Event::Text("Bm7".into())]);
        let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        assert!(frame(&ctx, &mut text, t + 0.2, vec![enter]));
        assert_eq!(text, "Song\n\nIntro:\n[Am] [F] x2\nVerse:\n[C]Hello [Bm7]my friend");
        t += 1.0;
        frame(&ctx, &mut text, t, vec![]);
        // the × of C, then the × of F in the line of chords only
        for (li, k, want) in [(5, 0, "[Am] [F] x2\nVerse:\nHello [Bm7]my friend"), (3, 1, "[Am] x2\nVerse:\nHello [Bm7]my friend")] {
            let chips: Vec<(usize, usize, Rect)> = ctx.data(|d| d.get_temp(Id::new("test-chips"))).unwrap();
            let chip = chips.iter().find(|c| c.0 == li && c.1 == k).unwrap().2;
            assert!(click(&ctx, &mut text, &mut t, chip.right_top() + vec2(-2.0, 2.0)), "{text}");
            assert!(text.ends_with(want), "{text}");
        }
        // a chord picked, then the Delete key
        let chips: Vec<(usize, usize, Rect)> = ctx.data(|d| d.get_temp(Id::new("test-chips"))).unwrap();
        let chip = chips.iter().find(|c| c.0 == 5).unwrap().2;
        click(&ctx, &mut text, &mut t, chip.left_bottom() + vec2(6.0, -6.0));
        let del = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        assert!(frame(&ctx, &mut text, t + 0.2, vec![del]));
        assert!(text.ends_with("\nHello my friend"), "{text}");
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
        assert!(matches!(&lines[4], Line::Other(_)) && matches!(&lines[7], Line::Chords(_)));
        // G one syllable later ("frie[G]nd" → "fr[G]iend"), Am to the start of its line
        move_chord(&mut lines, 5, 1, 5, 11);
        move_chord(&mut lines, 6, 0, 6, 0);
        assert_eq!(join(&lines), "Song\nArtist\nKey: C\n\nVerse:\n[C]Hello my fr[G]iend\n[Am]Goodbye now\n[F] [G]");
        // C onto the next line, past its end
        move_chord(&mut lines, 5, 0, 6, 99);
        assert_eq!(join(&lines), "Song\nArtist\nKey: C\n\nVerse:\nHello my fr[G]iend\n[Am]Goodbye now[C]\n[F] [G]");
    }
}
