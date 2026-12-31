//! The manual: what Palco does, in chapters, read inside the app.
//!
//! The words live in `i18n/manual.<language>.txt`: `# id Title` opens a chapter and the line
//! under it says what it is about; `## Title` opens an entry (`## (pc) Title`: only on the
//! computer); a line starting with `- ` is a bullet and any other line a paragraph.
//! `[Músicas]` is the name of a button, always in Portuguese and shown through `tr`, so that
//! the manual says what is written on the screen.

use super::*;
use crate::concert::fold;
use egui::text::{LayoutJob, TextFormat};
use std::sync::OnceLock;

struct Entry {
    title: &'static str,
    pc_only: bool,
    /// a bullet? and the words
    lines: Vec<(bool, &'static str)>,
}

struct Chapter {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    entries: Vec<Entry>,
}

/// Where the person is in it.
#[derive(Default)]
pub(crate) struct ManualPage {
    chapter: Option<usize>,
    pub(super) search: String,
    /// another page of it: start at the top
    top: bool,
}

/// In the order of `i18n::LANGUAGES`.
const TEXTS: [&str; 4] = [
    include_str!("../i18n/manual.en.txt"),
    include_str!("../i18n/manual.pt.txt"),
    include_str!("../i18n/manual.fr.txt"),
    include_str!("../i18n/manual.es.txt"),
];

const SIZE: f32 = 16.0;

fn parse(text: &'static str) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(t) = line.strip_prefix("# ") {
            let (id, title) = t.split_once(' ').unwrap_or((t, t));
            out.push(Chapter { id, title, about: "", entries: Vec::new() });
            continue;
        }
        let Some(c) = out.last_mut() else { continue };
        if let Some(t) = line.strip_prefix("## ") {
            let pc = t.strip_prefix("(pc) ");
            c.entries.push(Entry { title: pc.unwrap_or(t), pc_only: pc.is_some(), lines: Vec::new() });
        } else if let Some(e) = c.entries.last_mut() {
            let bullet = line.strip_prefix("- ");
            e.lines.push((bullet.is_some(), bullet.unwrap_or(line)));
        } else {
            c.about = line;
        }
    }
    out
}

fn chapters_in(language: usize) -> &'static [Chapter] {
    static BOOKS: [OnceLock<Vec<Chapter>>; 4] = [const { OnceLock::new() }; 4];
    let l = language.min(TEXTS.len() - 1);
    BOOKS[l].get_or_init(|| parse(TEXTS[l]))
}

/// The manual in the language of the screens.
fn chapters() -> &'static [Chapter] {
    chapters_in(crate::i18n::language())
}

/// Cut a line into plain text and the names of buttons (true).
fn spans(line: &'static str) -> Vec<(bool, &'static str)> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('[') {
        let Some((key, tail)) = after.split_once(']') else { break };
        if !before.is_empty() {
            out.push((false, before));
        }
        out.push((true, tr(key)));
        rest = tail;
    }
    if !rest.is_empty() {
        out.push((false, rest));
    }
    out
}

fn plain(line: &'static str) -> String {
    spans(line).into_iter().map(|s| s.1).collect()
}

/// The entries (chapter, entry) that have every word of the search, titles first.
fn find(query: &str) -> Vec<(usize, usize)> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let has = |text: &str| words.iter().all(|w| text.contains(w));
    let (mut by_title, mut by_text) = (Vec::new(), Vec::new());
    for (c, ch) in chapters().iter().enumerate() {
        for (e, entry) in ch.entries.iter().enumerate() {
            let title = fold(entry.title);
            if has(&title) {
                by_title.push((c, e));
            } else if has(&entry.lines.iter().fold(title, |all, l| all + " " + &fold(&plain(l.1)))) {
                by_text.push((c, e));
            }
        }
    }
    by_title.extend(by_text);
    by_title
}

fn text_line(ui: &mut Ui, bullet: bool, line: &'static str) {
    let indent = if bullet { 18.0 } else { 0.0 };
    let w = ui.available_width();
    let mut job = LayoutJob::default();
    job.wrap.max_width = w - indent;
    for (key, s) in spans(line) {
        let (font, color) = if key { (bold(SIZE), LIST_TEXT) } else { (FontId::proportional(SIZE), LIST_SUB) };
        job.append(s, 0.0, TextFormat { font_id: font, color, line_height: Some(SIZE * 1.4), ..Default::default() });
    }
    let g = ui.fonts(|f| f.layout_job(job));
    let (r, resp) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, plain(line)));
    if bullet {
        ui.painter().circle_filled(pos2(r.left() + 6.0, r.top() + SIZE * 0.7), 2.5, APP_COLOR);
    }
    ui.painter().galley(pos2(r.left() + indent, r.top()), g, LIST_SUB);
}

fn entry_text(ui: &mut Ui, entry: &Entry) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(entry.title).font(bold(18.0)).color(LIST_TEXT));
        if entry.pc_only {
            ui.label(RichText::new(tr("Só no computador")).size(13.0).color(APP_COLOR));
        }
    });
    ui.add_space(2.0);
    for (bullet, line) in &entry.lines {
        text_line(ui, *bullet, line);
    }
}

impl PalcoApp {
    /// Open the manual at its list of chapters.
    pub(super) fn open_manual(&mut self) {
        self.manual = ManualPage { top: true, ..Default::default() };
        self.panel = Some(Panel::Manual);
    }

    /// Open it at a chapter, by the name it has in every language.
    pub(super) fn open_manual_at(&mut self, id: &str) {
        self.open_manual();
        self.manual.chapter = chapters().iter().position(|c| c.id == id);
    }

    fn read_chapter(&mut self, c: Option<usize>) {
        self.manual.chapter = c;
        self.manual.top = true;
    }

    /// One step back inside the manual; false at the list of chapters.
    pub(super) fn manual_back(&mut self) -> bool {
        if self.manual.chapter.is_some() {
            self.read_chapter(None);
            return true;
        }
        !std::mem::take(&mut self.manual.search).trim().is_empty()
    }

    pub(super) fn manual_panel(&mut self, ui: &mut Ui) {
        if std::mem::take(&mut self.manual.top) {
            ui.scroll_to_cursor_animation(Some(Align::TOP), egui::style::ScrollAnimation::none());
        }
        let book = chapters();
        if let Some((c, ch)) = self.manual.chapter.and_then(|c| Some((c, book.get(c)?))) {
            self.manual_chapter(ui, c, ch);
            return;
        }
        search_field(ui, &mut self.manual.search, tr("Pesquisar no manual"));
        ui.add_space(4.0);
        if self.manual.search.trim().is_empty() {
            for (c, ch) in book.iter().enumerate() {
                if menu_row(ui, ch.title, "›").clicked() {
                    self.read_chapter(Some(c));
                }
            }
            return;
        }
        let hits = find(&self.manual.search);
        if hits.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new(tr("Sem resultados")).size(SIZE).color(DARK_LABEL));
        }
        for (c, e) in hits.into_iter().take(20) {
            ui.add_space(8.0);
            if menu_row(ui, book[c].title, "›").clicked() {
                self.read_chapter(Some(c));
            }
            ui.add_space(8.0);
            entry_text(ui, &book[c].entries[e]);
        }
    }

    fn manual_chapter(&mut self, ui: &mut Ui, c: usize, ch: &'static Chapter) {
        if menu_row(ui, tr("‹ Capítulos"), "").clicked() {
            self.read_chapter(None);
        }
        ui.add_space(12.0);
        ui.label(RichText::new(ch.title).font(crate::theme::title(26.0)).color(LIST_TEXT));
        text_line(ui, false, ch.about);
        for entry in &ch.entries {
            ui.add_space(18.0);
            entry_text(ui, entry);
        }
        if let Some(next) = chapters().get(c + 1) {
            group_label(ui, tr("Capítulo seguinte"));
            if menu_row(ui, next.title, "›").clicked() {
                self.read_chapter(Some(c + 1));
            }
        }
        ui.add_space(12.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(line: &str) -> Vec<&str> {
        line.split('[').skip(1).filter_map(|s| s.split_once(']')).map(|(k, _)| k).collect()
    }

    /// The four languages tell the same things, entry by entry.
    #[test]
    fn the_manual_is_the_same_in_every_language() {
        let shape = |l: usize| -> Vec<String> {
            let mut out = Vec::new();
            for c in chapters_in(l) {
                assert!(!c.about.is_empty() && !c.about.starts_with("- "), "{} {}", crate::i18n::LANGUAGES[l], c.id);
                out.push(c.id.to_string());
                for (n, e) in c.entries.iter().enumerate() {
                    assert!(!e.lines.is_empty(), "{} {}", crate::i18n::LANGUAGES[l], e.title);
                    let lines: Vec<String> = e.lines.iter().map(|(bullet, t)| {
                        let mut k = keys(t);
                        k.sort();
                        format!("{bullet}{k:?}")
                    }).collect();
                    out.push(format!("{} {n} {} {lines:?}", c.id, e.pc_only));
                }
            }
            out
        };
        let pt = shape(crate::i18n::PORTUGUESE);
        assert!(pt.len() > 60, "{}", pt.len());
        for l in 0..TEXTS.len() {
            for (a, b) in pt.iter().zip(shape(l)) {
                assert_eq!(*a, b, "{}", crate::i18n::LANGUAGES[l]);
            }
            assert_eq!(pt.len(), shape(l).len());
        }
    }

    /// A name between brackets is a text of the screens.
    #[test]
    fn every_button_named_in_the_manual_exists() {
        let mut missing: Vec<&str> = TEXTS.iter().flat_map(|t| t.lines()).flat_map(keys).filter(|k| !crate::i18n::known(k)).collect();
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{missing:?}");
        assert!(TEXTS.iter().flat_map(|t| t.lines()).all(|l| l.matches('[').count() == l.matches(']').count()));
    }

    #[test]
    fn the_search_finds_what_is_written_with_or_without_accents() {
        for l in 0..TEXTS.len() {
            crate::i18n::set_language(l);
            for (c, ch) in chapters().iter().enumerate() {
                for (e, entry) in ch.entries.iter().enumerate() {
                    assert!(find(entry.title).contains(&(c, e)), "{}", entry.title);
                }
            }
            assert!(find("zzyzx").is_empty() && find("  ").is_empty());
        }
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        assert!(!find("metronomo").is_empty() && find("metronomo") == find("Metrónomo"));
        crate::i18n::set_language(crate::i18n::ENGLISH);
        assert_eq!(spans("Em [Músicas]."), [(false, "Em "), (true, "Songs"), (false, ".")]);
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
    }

    #[test]
    fn back_goes_one_step_at_a_time() {
        let mut h = super::super::tests::app();
        h.set_size(vec2(360.0, 640.0));
        let ctx = h.ctx.clone();
        h.state_mut().open_manual();
        h.state_mut().manual.search = "pedal".into();
        h.run_steps(3);
        h.state_mut().read_chapter(Some(2));
        h.run_steps(3);
        assert!(h.state_mut().back(&ctx, 1.0) && h.state().manual.chapter.is_none() && h.state().panel == Some(Panel::Manual));
        assert!(h.state_mut().back(&ctx, 1.0) && h.state().manual.search.is_empty() && h.state().panel == Some(Panel::Manual));
        assert!(h.state_mut().back(&ctx, 1.0) && h.state().panel.is_none());
    }
}
