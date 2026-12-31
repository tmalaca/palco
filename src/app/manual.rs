//! The manual: everything Palco does, in chapters, read inside the app.
//!
//! The words live in `i18n/manual.<language>.txt`:
//! `# id Title` opens a chapter and the line under it says what it is about;
//! `## Title` opens an entry (`## (pc) Title`: only on the computer); a line
//! starting with `- ` is a bullet and any other line a paragraph. `[Músicas]`
//! is the name of a button, always in Portuguese and shown through `tr`, so
//! that the manual says what is written on the screen.

use super::panels::primary_button;
use super::*;
use eframe::egui::text::{LayoutJob, TextFormat};
use std::sync::OnceLock;

struct Entry {
    title: &'static str,
    pc_only: bool,
    lines: Vec<(bool, &'static str)>,
}

struct Chapter {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    entries: Vec<Entry>,
}

/// In the order of `i18n::LANGUAGES`.
const TEXTS: [&str; 4] = [
    include_str!("../i18n/manual.en.txt"),
    include_str!("../i18n/manual.pt.txt"),
    include_str!("../i18n/manual.fr.txt"),
    include_str!("../i18n/manual.es.txt"),
];

const TEXT_SIZE: f32 = 16.0;

fn parse(text: &'static str) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(t) = line.strip_prefix("## ") {
            let (pc_only, title) = match t.strip_prefix("(pc) ") {
                Some(t) => (true, t),
                None => (false, t),
            };
            if let Some(c) = out.last_mut() {
                c.entries.push(Entry { title, pc_only, lines: Vec::new() });
            }
        } else if let Some(t) = line.strip_prefix("# ") {
            let (id, title) = t.split_once(' ').unwrap_or((t, t));
            out.push(Chapter { id, title, about: "", entries: Vec::new() });
        } else if let Some(c) = out.last_mut() {
            match c.entries.last_mut() {
                None => c.about = line,
                Some(e) => e.lines.push(match line.strip_prefix("- ") {
                    Some(t) => (true, t),
                    None => (false, line),
                }),
            }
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

fn icon_of(id: &str) -> Icon {
    match id {
        "biblioteca" => Icon::Songs,
        "adicionar" => Icon::Plus,
        "editor" => Icon::Edit,
        "tocar" => Icon::ViewScroll,
        "estilo" => Icon::Sliders,
        "alinhamentos" => Icon::Order,
        "faixas" => Icon::Metronome,
        "partituras" => Icon::Attach,
        "ferramentas" => Icon::Fretboard,
        "pedais" => Icon::Pedals,
        "banda" => Icon::People,
        "sincronizar" => Icon::Devices,
        "estudio" => Icon::Wave,
        "partilhar" => Icon::Share,
        "copias" => Icon::Save,
        "definicoes" => Icon::Settings,
        "atalhos" => Icon::Keys,
        _ => Icon::Info,
    }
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

/// A line with the names of buttons in the reader's language, without marks.
fn plain(line: &'static str) -> String {
    spans(line).into_iter().map(|(_, s)| s).collect()
}

/// The entries that have every word of the search, titles first.
fn find(query: &str) -> Vec<(usize, usize)> {
    let query = crate::pdftext::fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let has = |text: &str| words.iter().all(|w| text.contains(w));
    let (mut by_title, mut by_text) = (Vec::new(), Vec::new());
    for (c, ch) in chapters().iter().enumerate() {
        for (e, entry) in ch.entries.iter().enumerate() {
            let title = crate::pdftext::fold(entry.title);
            if has(&title) {
                by_title.push((c, e));
                continue;
            }
            let mut all = title;
            for (_, line) in &entry.lines {
                all.push(' ');
                for (_, s) in spans(line) {
                    all.push_str(&crate::pdftext::fold(s));
                }
            }
            if has(&all) {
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
        let (font, color) = if key { (crate::theme::bold(TEXT_SIZE), LIST_TEXT) } else { (FontId::proportional(TEXT_SIZE), LIST_SUB) };
        job.append(s, 0.0, TextFormat { font_id: font, color, line_height: Some(TEXT_SIZE * 1.4), ..Default::default() });
    }
    let g = ui.fonts(|f| f.layout_job(job));
    let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
    if bullet {
        ui.painter().circle_filled(pos2(r.left() + 6.0, r.top() + TEXT_SIZE * 0.7), 2.5, APP_COLOR);
    }
    ui.painter().galley(pos2(r.left() + indent, r.top()), g, LIST_SUB);
}

fn entry_text(ui: &mut Ui, entry: &Entry) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(entry.title).font(crate::theme::bold(18.0)).color(LIST_TEXT));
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
        self.manual_chapter = None;
        self.manual_search.clear();
        self.panel = Some(Panel::Manual);
    }

    pub(super) fn manual_title(&self) -> &'static str {
        self.manual_chapter.and_then(|c| chapters().get(c)).map_or(tr("Manual"), |c| c.title)
    }

    fn read_chapter(&mut self, c: usize) {
        self.manual_chapter = Some(c);
        self.manual_top = true;
    }

    /// One step back inside the manual; false at the list of chapters.
    pub(super) fn manual_back(&mut self) -> bool {
        if self.panel != Some(Panel::Manual) {
            return false;
        }
        if self.manual_chapter.take().is_some() {
            return true;
        }
        let searching = !self.manual_search.trim().is_empty();
        self.manual_search.clear();
        searching
    }

    pub(super) fn manual_panel(&mut self, ui: &mut Ui) {
        if std::mem::take(&mut self.manual_top) {
            ui.scroll_to_cursor_animation(Some(Align::TOP), egui::style::ScrollAnimation::none());
        }
        let book = chapters();
        if let Some(ch) = self.manual_chapter.and_then(|c| book.get(c)) {
            self.manual_chapter_text(ui, ch);
            return;
        }
        search_field(ui, &mut self.manual_search, tr("Pesquisar no manual"));
        ui.add_space(4.0);
        if self.manual_search.trim().is_empty() {
            let mut open = None;
            card(ui, |ui| {
                for (k, ch) in book.iter().enumerate() {
                    if option_row(ui, icon_of(ch.id), SECONDARY, ch.title, &plain(ch.about), "›").clicked() {
                        open = Some(k);
                    }
                }
            });
            if let Some(k) = open {
                self.read_chapter(k);
            }
            return;
        }
        let hits = find(&self.manual_search);
        if hits.is_empty() {
            ui.add_space(12.0);
            ui.label(RichText::new(tr("Sem resultados")).size(TEXT_SIZE).color(DARK_LABEL));
        }
        for (c, e) in hits.into_iter().take(20) {
            ui.add_space(12.0);
            let ch = &book[c];
            let name = RichText::new(format!("{} ›", ch.title)).size(14.0).color(APP_COLOR);
            if ui.add(egui::Label::new(name).sense(Sense::click())).clicked() {
                self.read_chapter(c);
            }
            entry_text(ui, &ch.entries[e]);
        }
    }

    fn manual_chapter_text(&mut self, ui: &mut Ui, ch: &'static Chapter) {
        if chip(ui, tr("‹ Capítulos"), false).clicked() {
            self.manual_chapter = None;
        }
        ui.add_space(6.0);
        text_line(ui, false, ch.about);
        for entry in &ch.entries {
            ui.add_space(16.0);
            entry_text(ui, entry);
        }
        let book = chapters();
        let next = book.iter().position(|c| std::ptr::eq(c, ch)).map_or(book.len(), |k| k + 1);
        if let Some(n) = book.get(next) {
            ui.add_space(22.0);
            let mut go = false;
            card(ui, |ui| go = option_row(ui, icon_of(n.id), APP_COLOR, n.title, tr("Capítulo seguinte"), "›").clicked());
            if go && self.manual_chapter.is_some() {
                self.read_chapter(next);
            }
        }
    }

    /// Right after the first choice of language: read the manual now?
    pub(super) fn ask_manual_question(&mut self, ctx: &egui::Context) {
        let mut answer = None;
        egui::Modal::new(egui::Id::new("palco-manual")).show(ctx, |ui| {
            ui.set_width(340.0_f32.min(ctx.screen_rect().width() - 40.0));
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(tr("Quer ler o manual?")).font(crate::theme::bold(22.0)).color(LIST_TEXT));
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Mostra tudo o que o Palco faz, por capítulos e com pesquisa.")).size(TEXT_SIZE).color(LIST_SUB));
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Fica sempre em Mais › Definições › Manual.")).size(14.0).color(DARK_LABEL));
                ui.add_space(14.0);
                if primary_button(ui, tr("Ler o manual"), APP_COLOR) {
                    answer = Some(true);
                }
                ui.add_space(6.0);
                if ui.add(egui::Button::new(RichText::new(tr("Agora não")).size(17.0)).min_size(vec2(120.0, 40.0))).clicked() {
                    answer = Some(false);
                }
                ui.add_space(8.0);
            });
        });
        if let Some(read) = answer {
            self.manual_answered();
            if read {
                self.open_manual();
            }
        }
    }

    pub(super) fn manual_answered(&mut self) {
        self.ask_manual = false;
        self.lib.settings.ask_manual = false;
        self.dirty = true;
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
        let pt = chapters_in(crate::i18n::PORTUGUESE);
        assert_eq!(pt.len(), 18);
        let mut wrong = Vec::new();
        for (l, name) in crate::i18n::LANGUAGES.iter().enumerate() {
            let book = chapters_in(l);
            assert_eq!(book.iter().map(|c| c.id).collect::<Vec<_>>(), pt.iter().map(|c| c.id).collect::<Vec<_>>(), "{name}");
            for (a, b) in pt.iter().zip(book) {
                assert!(!b.about.is_empty() && !b.about.starts_with("- "), "{name} {}", b.id);
                if a.entries.len() != b.entries.len() {
                    wrong.push(format!("{name} {}: {} entries, not {}", a.id, b.entries.len(), a.entries.len()));
                    continue;
                }
                for (x, y) in a.entries.iter().zip(&b.entries) {
                    let shape = |e: &Entry| e.lines.iter().map(|l| l.0).collect::<Vec<_>>();
                    let names = |e: &Entry| {
                        let mut k: Vec<&str> = e.lines.iter().flat_map(|l| keys(l.1)).collect();
                        k.sort();
                        k.dedup();
                        k
                    };
                    if y.lines.is_empty() || x.pc_only != y.pc_only || shape(x) != shape(y) {
                        wrong.push(format!("{name} {}: \"{}\" is not made like \"{}\" ({} / {} lines)", a.id, y.title, x.title, y.lines.len(), x.lines.len()));
                    }
                    let (kx, ky) = (names(x), names(y));
                    if kx != ky {
                        let only = |a: &[&str], b: &[&str]| a.iter().filter(|k| !b.contains(k)).map(|k| k.to_string()).collect::<Vec<_>>();
                        wrong.push(format!("{name} {}: \"{}\" lacks {:?}, has {:?} too many", a.id, y.title, only(&kx, &ky), only(&ky, &kx)));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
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
    fn every_chapter_has_its_own_icon() {
        for c in chapters_in(0) {
            assert!(c.id == "inicio" || icon_of(c.id) != Icon::Info, "{}", c.id);
        }
    }

    #[test]
    fn the_search_finds_what_is_written_with_or_without_accents() {
        for l in 0..TEXTS.len() {
            crate::i18n::set_language(l);
            for (c, ch) in chapters().iter().enumerate() {
                for (e, entry) in ch.entries.iter().enumerate() {
                    assert!(find(entry.title).contains(&(c, e)), "{}", entry.title);
                    assert!(find(&entry.title.to_uppercase()).contains(&(c, e)), "{}", entry.title);
                }
            }
            assert!(find("zzyzx").is_empty() && find("  ").is_empty());
        }
        crate::i18n::set_language(crate::i18n::PORTUGUESE);
        assert!(!find("metronomo").is_empty() && find("metronomo") == find("Metrónomo"));
    }

    #[test]
    fn button_names_follow_the_language() {
        crate::i18n::set_language(crate::i18n::ENGLISH);
        assert_eq!(spans("Em [Mais] › [Definições]."), [(false, "Em "), (true, "More"), (false, " › "), (true, "Settings"), (false, ".")]);
    }
}
