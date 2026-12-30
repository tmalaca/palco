//! Sheet music (PDF/images) shown as pages, attached files, backing tracks
//! and pads, and sharing.

use super::files::PickFor;
use super::panels::primary_button;
use super::printing::Use;
use super::*;
use crate::player::Player;
use crate::sheet::{self, FileKind};
use eframe::egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};

type Key = (String, usize, u32, bool, bool);

/// Pages being drawn in the background and the ones ready to show.
pub(crate) struct SheetState {
    tex: HashMap<Key, TextureHandle>,
    pending: HashSet<Key>,
    errors: HashMap<Key, String>,
    jobs: Sender<Key>,
    done: Receiver<(Key, Result<ColorImage, String>)>,
    counts: HashMap<String, usize>,
    /// showing the next page's top half over this page's bottom half
    pub half: bool,
    /// laid out two pages side by side last frame
    pub two_up: bool,
    /// the viewer is showing sheet music (page turns go here)
    pub active: bool,
    /// adding a link: first spot chosen (page, x, y)
    pub link_first: Option<(usize, [f32; 2])>,
    pub link_mode: bool,
    song: Option<u64>,
}

impl Default for SheetState {
    fn default() -> Self {
        let (jobs, rx) = channel::<Key>();
        let (tx, done) = channel();
        std::thread::spawn(move || {
            while let Ok(k) = rx.recv() {
                let r = sheet::render(Path::new(&k.0), k.1, k.2, k.3, k.4);
                if tx.send((k, r)).is_err() {
                    return;
                }
            }
        });
        Self {
            tex: HashMap::new(),
            pending: HashSet::new(),
            errors: HashMap::new(),
            jobs,
            done,
            counts: HashMap::new(),
            half: false,
            two_up: false,
            active: false,
            link_first: None,
            link_mode: false,
            song: None,
        }
    }
}

impl SheetState {
    /// The files behind the pages may have changed (sync, restore, cloud):
    /// read them again.
    pub fn forget(&mut self) {
        self.tex.clear();
        self.errors.clear();
        self.counts.clear();
    }

    /// Pages still being drawn.
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Pages kept ready.
    #[cfg(test)]
    pub fn shown(&self) -> usize {
        self.tex.len()
    }
}

const SHEET_BG: Color32 = WINDOW_BG;

/// Height of the backing track's bar.
pub(super) const TRACK_H: f32 = 44.0;

/// A microphone that gives nothing at all.
pub(super) const DEAF: &str = "O microfone não dá som nenhum: autorize o Palco nas definições de privacidade do sistema";

/// `n` pages left the song's sheet music at `first`: its bookmarks and links go with them,
/// and those of the pages after keep to their page.
fn drop_pages(s: &mut Song, first: usize, n: usize) {
    let moved = |p: usize| match p {
        p if p < first => Some(p),
        p if p < first + n => None,
        p => Some(p - n),
    };
    s.bookmarks.retain_mut(|b| moved(b.page).map(|p| b.page = p).is_some());
    s.links.retain_mut(|l| match (moved(l.a_page), moved(l.b_page)) {
        (Some(a), Some(b)) => {
            (l.a_page, l.b_page) = (a, b);
            true
        }
        _ => false,
    });
}

impl PalcoApp {
    /// Pages of a song's sheet music: (file, page) in order.
    pub(super) fn sheet_pages(&mut self, song: &Song) -> Vec<(String, usize)> {
        let mut out = Vec::new();
        for f in &song.files {
            if !matches!(f.kind, FileKind::Pdf | FileKind::Image) {
                continue;
            }
            let n = *self.sheet.counts.entry(f.path.clone()).or_insert_with(|| sheet::page_count(Path::new(&f.path)).max(1)); // one to say what is wrong
            for p in 0..n {
                out.push((f.path.clone(), p));
            }
        }
        out
    }

    pub(super) fn has_sheet(song: &Song) -> bool {
        song.sheet && song.files.iter().any(|f| matches!(f.kind, FileKind::Pdf | FileKind::Image))
    }

    fn page_texture(&mut self, ctx: &egui::Context, key: &Key) -> Option<TextureHandle> {
        while let Ok((k, r)) = self.sheet.done.try_recv() {
            self.sheet.pending.remove(&k);
            // the graphics card's own limit: past it the app would stop
            let most = ctx.input(|i| i.max_texture_side);
            let fits = |img: &egui::ColorImage| img.size.iter().all(|n| (1..=most).contains(n));
            match r.and_then(|img| if fits(&img) { Ok(img) } else { Err(tr("não é uma partitura").into()) }) {
                Ok(img) => {
                    let t = ctx.load_texture(format!("sheet{:?}", k), img, TextureOptions::LINEAR);
                    self.sheet.tex.insert(k, t);
                }
                Err(e) => {
                    self.sheet.errors.insert(k, e);
                }
            }
        }
        if let Some(t) = self.sheet.tex.get(key) {
            return Some(t.clone());
        }
        if self.sheet.errors.contains_key(key) {
            // nothing on the way: do not keep the screen drawing
            return None;
        }
        if !self.sheet.pending.contains(key) {
            self.sheet.pending.insert(key.clone());
            let _ = self.sheet.jobs.send(key.clone());
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(60));
        None
    }

    /// Sheet music view: whole pages fitted to the screen, two side by side
    /// on a wide screen, half-page turns, link points and bookmarks.
    pub(super) fn sheet_view(&mut self, ui: &mut Ui, song: &Song, now: f64) {
        self.sheet.active = true;
        if self.performance() { self.sheet.link_mode = false; self.sheet.link_first = None; }
        if self.sheet.song != Some(song.id) {
            // another song: free the old pages
            self.sheet.song = Some(song.id);
            self.sheet.tex.clear();
            self.sheet.errors.clear();
            self.sheet.half = false;
            self.sheet.link_first = None;
            self.sheet.link_mode = false;
        }
        let full = ui.max_rect();
        let low = self.s().low_light;
        ui.painter().rect_filled(full, CornerRadius::ZERO, if low { Color32::BLACK } else { SHEET_BG });
        let pages = self.sheet_pages(song);
        let n = pages.len();
        self.page_count = n.max(1);
        if n == 0 {
            ui.painter().text(full.center(), Align2::CENTER_CENTER, tr("Não foi possível abrir a partitura"), FontId::proportional(18.0), Color32::WHITE);
            return;
        }
        if self.page >= n {
            self.page = n - 1;
        }
        let footer = 30.0;
        let area = Rect::from_min_max(pos2(full.left() + 6.0, full.top() + 6.0), pos2(full.right() - 6.0, full.bottom() - footer));
        let two = self.s().sheet_two_pages && n > 1 && area.width() > area.height() * 1.15;
        self.sheet.two_up = two;
        if two {
            self.page -= self.page % 2; // pairs start on the left
            self.sheet.half = false;
        }
        let slots: Vec<(Rect, usize)> = if two {
            let w = (area.width() - 8.0) / 2.0;
            let mut v = vec![(Rect::from_min_size(area.min, vec2(w, area.height())), self.page)];
            if self.page + 1 < n {
                v.push((Rect::from_min_size(pos2(area.left() + w + 8.0, area.top()), vec2(w, area.height())), self.page + 1));
            }
            v
        } else {
            vec![(area, self.page)]
        };
        let crop = self.s().sheet_crop;
        let invert = low && self.s().sheet_invert;
        let ppp = ui.ctx().pixels_per_point();
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        // whole-page turns slide; half-page turns stay put
        let turn = self.page_turn_anim(&ctx, full.width(), now).filter(|_| !self.s().half_page);
        let dx = match turn {
            Some((t, dir, _)) => full.width() * dir * (1.0 - t),
            None => self.page_drag(&ctx),
        };
        if let Some((t, dir, Some(from))) = turn.filter(|(_, _, f)| !two && f.is_some_and(|f| f < n)) {
            let wpx = (((area.width() * ppp) / 128.0).ceil() * 128.0) as u32;
            let key: Key = (pages[from].0.clone(), pages[from].1, wpx, crop, invert);
            if let Some(tex) = self.page_texture(&ctx, &key) {
                let sz = tex.size_vec2();
                let s = (area.width() / sz.x).min(area.height() / sz.y);
                let r = Rect::from_center_size(area.center() - vec2(full.width() * dir * t, 0.0), sz * s);
                painter.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
        let slots: Vec<(Rect, usize)> = slots.into_iter().map(|(r, p)| (r.translate(vec2(dx, 0.0)), p)).collect();
        let mut fitted: Vec<(Rect, usize)> = Vec::new();
        for (slot, pg) in &slots {
            // render width bucketed to 128 px so small layout changes reuse pages
            let wpx = (((slot.width() * ppp) / 128.0).ceil() * 128.0) as u32;
            let key: Key = (pages[*pg].0.clone(), pages[*pg].1, wpx, crop, invert);
            let half_next = !two && self.sheet.half && pg + 1 < n;
            match self.page_texture(&ctx, &key) {
                Some(t) => {
                    let sz = t.size_vec2();
                    let s = (slot.width() / sz.x).min(slot.height() / sz.y);
                    let mut r = Rect::from_center_size(slot.center(), sz * s);
                    if two {
                        // two pages sit side by side in the middle, like an open book
                        let dx = if slots.len() == 1 || *pg == self.page { slot.right() - r.right() } else { slot.left() - r.left() };
                        if slots.len() > 1 {
                            r = r.translate(vec2(dx, 0.0));
                        }
                    }
                    if half_next {
                        // bottom half: this page; top half: the next page
                        let mid = slot.center().y;
                        painter.with_clip_rect(Rect::from_min_max(pos2(slot.left(), mid), slot.max)).image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        let nkey: Key = (pages[pg + 1].0.clone(), pages[pg + 1].1, wpx, crop, invert);
                        if let Some(nt) = self.page_texture(&ctx, &nkey) {
                            let nsz = nt.size_vec2();
                            let ns = (slot.width() / nsz.x).min(slot.height() / nsz.y);
                            let nr = Rect::from_center_size(slot.center(), nsz * ns);
                            painter.with_clip_rect(Rect::from_min_max(slot.min, pos2(slot.right(), mid))).image(nt.id(), nr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        painter.line_segment([pos2(r.left(), mid), pos2(r.right(), mid)], Stroke::new(3.0_f32, APP_COLOR));
                    } else {
                        painter.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    fitted.push((r, *pg));
                }
                None => {
                    let msg = match self.sheet.errors.get(&key) {
                        Some(_) if !Path::new(&pages[*pg].0).is_file() => tr("O ficheiro desta partitura não está neste aparelho").to_string(),
                        Some(e) => crate::tf!("Página {} ilegível: {e}", pg + 1),
                        None => tr("A preparar a página…").to_string(),
                    };
                    let g = painter.layout(msg, FontId::proportional(16.0), Color32::from_gray(220), slot.width() - 24.0);
                    painter.galley(slot.center() - g.size() / 2.0, g, Color32::WHITE);
                }
            }
        }
        // a long book: only the pages around this one stay in memory
        let from = turn.and_then(|(_, _, from)| from);
        self.sheet.tex.retain(|k, _| (k.3, k.4) == (crop, invert) && pages.iter().enumerate().any(|(i, p)| (i.abs_diff(self.page) <= 3 || from == Some(i)) && p.0 == k.0 && p.1 == k.1));
        // the page takes the touches that its links, over it, do not
        let resp = ui.interact(area, Id::new("sheet_page"), Sense::click());
        // link points: small teal rings; a tap jumps to the other end
        let mut jump: Option<usize> = None;
        let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
        for (r, pg) in &fitted {
            for l in &song.links {
                for (here, at, other) in [(l.a_page, l.a, l.b_page), (l.b_page, l.b, l.a_page)] {
                    if here == *pg {
                        let c = pos2(r.left() + at[0] * r.width(), r.top() + at[1] * r.height());
                        painter.circle_stroke(c, 14.0, Stroke::new(3.0_f32, APP_COLOR.gamma_multiply(0.8)));
                        painter.text(c, Align2::CENTER_CENTER, format!("{}", other + 1), FontId::proportional(11.0), APP_COLOR);
                        // while a link is being made they are paper like the rest
                        if self.sheet.link_mode {
                            continue;
                        }
                        let hit = Rect::from_center_size(c, vec2(44.0, 44.0));
                        if ui.interact(hit, Id::new(("link", here, (at[0] * 1000.0) as i32, (at[1] * 1000.0) as i32)), Sense::click()).clicked() {
                            jump = Some(other);
                        }
                    }
                }
            }
        }
        if let Some(p) = jump {
            self.page = if two { p - p % 2 } else { p };
            self.sheet.half = false;
        } else if resp.clicked() {
            let p = resp.interact_pointer_pos().or(pointer).unwrap_or(area.center());
            if self.sheet.link_mode {
                // where on which page
                if let Some((r, pg)) = fitted.iter().find(|(r, _)| r.contains(p)) {
                    let at = [((p.x - r.left()) / r.width()).clamp(0.0, 1.0), ((p.y - r.top()) / r.height()).clamp(0.0, 1.0)];
                    match self.sheet.link_first.take() {
                        None => {
                            self.sheet.link_first = Some((*pg, at));
                            self.toast(tr("Agora vire para a página de destino e toque no sítio para onde salta"), now);
                        }
                        Some((a_page, a)) => {
                            if let Some(s) = self.lib.song_mut(song.id) {
                                s.links.push(crate::song::LinkPoint { a_page, a, b_page: *pg, b: at });
                            }
                            self.sheet.link_mode = false;
                            self.dirty = true;
                            self.toast(tr("Ligação criada: toque num dos círculos para saltar"), now);
                        }
                    }
                }
            } else {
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
        // footer: page number, bookmarks and links
        let y = full.bottom() - footer / 2.0;
        let label = if two && self.page + 1 < n {
            format!("{}–{} / {n}", self.page + 1, self.page + 2)
        } else if self.sheet.half && self.page + 1 < n {
            format!("{} ½ / {n}", self.page + 1)
        } else {
            format!("{} / {n}", self.page + 1)
        };
        painter.text(pos2(full.center().x, y), Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::from_gray(210));
        if self.s().page_arrows {
            let c = Color32::from_white_alpha(45);
            let st = Stroke::new(5.0_f32, c);
            let my = area.center().y;
            if self.page > 0 || self.sheet.half {
                let x = full.left() + 14.0;
                painter.line_segment([pos2(x + 12.0, my - 24.0), pos2(x, my)], st);
                painter.line_segment([pos2(x, my), pos2(x + 12.0, my + 24.0)], st);
            }
            if self.page + if two { 2 } else { 1 } < n {
                let x = full.right() - 14.0;
                painter.line_segment([pos2(x - 12.0, my - 24.0), pos2(x, my)], st);
                painter.line_segment([pos2(x, my), pos2(x - 12.0, my + 24.0)], st);
            }
        }
        if self.sheet.link_mode {
            let msg = if self.sheet.link_first.is_none() { tr("Toque no sítio de onde salta (ex.: sinal de repetição)") } else { tr("Toque no sítio para onde salta") };
            let r = Rect::from_center_size(pos2(full.center().x, full.top() + 26.0), vec2(460.0_f32.min(full.width() - 20.0), 34.0));
            painter.rect_filled(r, CornerRadius::same(8), Color32::from_black_alpha(200));
            painter.text(r.center(), Align2::CENTER_CENTER, msg, FontId::proportional(14.0), APP_COLOR);
        }
        if self.performance() { self.swipe(ui.ctx(), full, now); self.auto.running = false; return; }
        // just right of the page number: the track bar takes the bottom-left corner
        // and the floating buttons the bottom-right
        let menu_rect = Rect::from_min_size(pos2(full.center().x + 50.0, full.bottom() - footer + 2.0), vec2(160.0, footer - 4.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(menu_rect).layout(Layout::left_to_right(Align::Center)));
        child.spacing_mut().button_padding.y = 2.0;
        child.spacing_mut().interact_size.y = footer - 6.0;
        let (mut add_mark, mut goto, mut link, mut chart) = (false, None, false, false);
        child.menu_button(RichText::new(tr("Marcadores…")).size(13.0).color(Color32::WHITE), |ui| {
            for b in &song.bookmarks {
                if ui.button(crate::tf!("{} — pág. {}", b.name, b.page + 1)).clicked() {
                    goto = Some(b.page);
                    ui.close_menu();
                }
            }
            if song.bookmarks.is_empty() {
                ui.label(RichText::new(tr("Ainda sem marcadores")).color(DARK_LABEL));
            }
            ui.separator();
            if ui.button(tr("Marcar esta página")).clicked() {
                add_mark = true;
                ui.close_menu();
            }
            if ui.button(if self.sheet.link_mode { tr("Cancelar ligação") } else { tr("Ligar dois sítios (repetições)") }).clicked() {
                link = true;
                ui.close_menu();
            }
            if ui.button(tr("Ver a cifra em vez da partitura")).clicked() {
                chart = true;
                ui.close_menu();
            }
        });
        if let Some(p) = goto {
            self.page = if two { p - p % 2 } else { p };
            self.sheet.half = false;
        }
        if add_mark {
            let page = self.page;
            if let Some(s) = self.lib.song_mut(song.id) {
                if !s.bookmarks.iter().any(|b| b.page == page) {
                    s.bookmarks.push(crate::song::Bookmark { name: crate::tf!("Página {}", page + 1), page });
                    s.bookmarks.sort_by_key(|b| b.page);
                }
            }
            self.dirty = true;
            self.toast(tr("Página marcada (mude o nome em Anexos)"), now);
        }
        if link {
            self.sheet.link_mode = !self.sheet.link_mode;
            self.sheet.link_first = None;
        }
        if chart {
            if let Some(s) = self.lib.song_mut(song.id) {
                s.sheet = false;
            }
            self.dirty = true;
        }
        self.swipe(ui.ctx(), full, now);
        let step = if self.sheet.two_up { 2.0 } else { 1.0 };
        let halves = if self.s().half_page && !self.sheet.two_up { 2.0 } else { 1.0 };
        self.auto_pages(ui.ctx(), step / halves / n as f32, now);
    }

    /// Turn sheet pages: whole pages, two at a time side by side, or half a
    /// page first (MobileSheets "half page turns").
    pub(super) fn sheet_turn(&mut self, dir: i32, now: f64) {
        let n = self.page_count;
        let step = if self.sheet.two_up { 2 } else { 1 };
        let half = self.s().half_page && !self.sheet.two_up;
        if dir > 0 {
            if half && !self.sheet.half && self.page + 1 < n {
                self.sheet.half = true;
            } else if self.page + step < n {
                self.page += step;
                self.sheet.half = false;
            } else {
                self.sheet.half = false;
                self.step_song(1, now);
            }
        } else if self.sheet.half {
            self.sheet.half = false;
        } else if self.page > 0 {
            self.page = self.page.saturating_sub(step);
        } else {
            let before = (self.current, self.set_pos);
            self.page = usize::MAX;
            self.step_song(-1, now);
            if (self.current, self.set_pos) == before {
                self.page = 0;
            }
        }
    }

    pub(super) fn files_dir(&self) -> PathBuf {
        self.files_dir.clone().unwrap_or_else(|| std::env::temp_dir().join("palco-anexos"))
    }

    /// Bring one file in as new songs: a SongbookPro / OpenSong / OnSong package, a
    /// ChordPro file with one or more songs, an OpenSong set, a Palco package, or a PDF
    /// whose chord charts become songs in order (a PDF without readable chords, and an
    /// image, become a song showing the file). `own`: `src` is our own copy, removed once
    /// read; else it is a file of the import folder, which stays there: of one that came in
    /// before only what is new is taken. Returns the new songs and sets; problems go to `errs`.
    pub(super) fn import_file(&mut self, src: &Path, own: bool, errs: &mut Vec<String>, info: &mut Vec<String>) -> (Vec<u64>, usize) {
        let dir = self.files_dir();
        let read = std::fs::read(src);
        if own {
            let _ = std::fs::remove_file(src);
        }
        let Ok(bytes) = read else {
            errs.push(crate::tf!("Não consegui ler {}", src.display()));
            return (vec![], 0);
        };
        // an untitled song takes the file's own name, not our copy's
        let name = Self::picked_name(src.file_name().and_then(|n| n.to_str()).unwrap_or(""));
        // sheet music: a song for each file
        let as_sheets = |app: &mut Self, mut sheets: Vec<(String, Vec<u8>)>, errs: &mut Vec<String>| -> Vec<u64> {
            sheets.retain(|(_, data)| own || !app.lib.has_file(data));
            let mut ids = Vec::new();
            for (name, data) in sheets {
                match app.lib.song_from_bytes(&name, &data, &dir) {
                    Ok(id) => ids.push(id),
                    Err(e) => errs.push(e),
                }
            }
            ids
        };
        if sheet::kind_of(src) == FileKind::Image {
            return (as_sheets(self, vec![(name.to_string(), bytes)], errs), 0);
        }
        let pdf = crate::importer::is_pdf(&bytes);
        let zip = crate::importer::is_zip(&bytes);
        if !pdf && !zip {
            let t = crate::importer::decode_text(&bytes);
            if let Some(mut other) = crate::formats::read_bundle(&t) {
                // a Palco set package: its songs (those missing) and the set. One of the same
                // name with other songs or keys (last week's "Domingo") stays, beside the new
                let name = &other.sets[0].name;
                let here = |s: &&crate::library::SongSet| s.folder == other.sets[0].folder && (s.name == *name || s.name.starts_with(&format!("{name} (")));
                let same = self.lib.sets.iter().filter(here).find(|s| crate::formats::same_set(&self.lib, s, &other, &other.sets[0]));
                other.sets[0].name = same.map_or_else(|| self.lib.free_set_name(name, None), |s| s.name.clone());
                let n = super::connect::merge_libraries(&mut self.lib, &other, &dir);
                info.push(crate::tf!("Pacote \"{}\": {n} novo(s)", other.sets[0].name));
                if let Some(i) = self.lib.sets.iter().position(|s| s.name == other.sets[0].name) {
                    self.songs_tab = if self.lib.sets[i].folder { 3 } else { 1 };
                    self.set_view = Some(i);
                    self.songs_open = true;
                    self.panel = None;
                }
                return (vec![], 1);
            }
            if t.trim().is_empty() || t.contains('\0') {
                errs.push(tr("Ficheiro sem texto legível").into());
                return (vec![], 0);
            }
        }
        let mut imp = crate::importer::from_bytes(name, &bytes);
        // (one alone was offered for restoring; the copies Palco keeps by itself are JSON)
        if imp.backup || (!pdf && !zip && super::backup::read_backup(&bytes).is_some()) {
            errs.push(crate::tf!("{name} é uma cópia de segurança do Palco. Para a trazer de volta: Restaurar › de um ficheiro."));
            if !imp.backup {
                return (vec![], 0);
            }
        } else if pdf && imp.songs.is_empty() {
            // a scan or music notation: keep it as sheet music
            return (as_sheets(self, vec![(name.to_string(), bytes)], errs), 0);
        } else if imp.is_empty() {
            errs.push(tr("Nenhuma música encontrada no ficheiro").into());
        }
        if imp.left_out > 0 {
            errs.push(crate::tf!("{n} ficheiro(s) do pacote ficaram por ler: são demasiado grandes", n = imp.left_out));
        }
        if imp.cut {
            errs.push(tr("O ficheiro não foi lido até ao fim: confirme as músicas e os alinhamentos").into());
        }
        let found = imp.songs.len();
        // scans in a package: each a song with its sheet music, as when picked by themselves
        let sheets = std::mem::take(&mut imp.sheets);
        let (mut ids, sets) = if own {
            self.lib.add_imported(imp)
        } else {
            let added = self.lib.add_missing(imp);
            if added.notes > 0 && added.songs.is_empty() && added.sets == 0 {
                info.push(crate::tf!("Notas novas em {n} música(s)", n = added.notes));
            }
            (added.songs, added.sets)
        };
        if pdf && !ids.is_empty() {
            if found == 1 {
                // one song: keep the original PDF with it too
                errs.extend(self.lib.attach_bytes(ids[0], name, &bytes, &dir).err());
            }
            info.push(crate::tf!("{n} música(s) encontrada(s) no PDF", n = found));
        }
        ids.extend(as_sheets(self, sheets, errs));
        (ids, sets)
    }

    // ------------------------------------------------------------ attachments panel

    pub(super) fn attachments_panel(&mut self, ui: &mut Ui, now: f64) {
        let Some(song) = self.current_song() else {
            ui.label(RichText::new(tr("Abra uma música para lhe juntar ficheiros.")).color(EMPTY_TEXT));
            if primary_button(ui, tr("Importar PDFs ou imagens como músicas novas"), APP_COLOR) {
                self.start_pick(PickFor::NewSongs);
            }
            return;
        };
        let title = song::parse(&song.text).meta.title;
        group_label(ui, &title);
        let (mut remove, mut take) = (None, None);
        let track = Self::track_of(&song);
        for (i, f) in song.files.iter().enumerate() {
            let kind = match f.kind {
                FileKind::Pdf => "PDF",
                FileKind::Image => tr("Imagem"),
                FileKind::Audio => tr("Áudio"),
                FileKind::Other => tr("Ficheiro"),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(kind).color(APP_COLOR).strong());
                ui.label(&f.name);
                // recordings don't travel: here it is only a mention of the computer's
                if f.kind == FileKind::Audio && !crate::sync::KEEPS_AUDIO && !Path::new(&f.path).is_file() {
                    ui.label(RichText::new(tr("(fica só no computador)")).color(DARK_LABEL));
                } else if asks_first(ui, Id::new(("take-off", song.id, &f.path)), tr("Tirar"), tr("Apagar?"), |ui, t| ui.small_button(t)) {
                    remove = Some(i);
                }
                // the round bar plays one recording: this one instead
                if f.kind == FileKind::Audio && track.as_ref().is_some_and(|t| *t != f.path) && Path::new(&f.path).is_file() && ui.small_button(tr("Usar")).clicked() {
                    take = Some(i);
                }
            });
        }
        if let Some(i) = take {
            if let (Some(t), Some(s)) = (song.files.iter().position(|f| Some(&f.path) == track.as_ref()), self.lib.song_mut(song.id)) {
                s.files.swap(t, i);
            }
            self.dirty = true;
            self.load_track_for(song.id);
        }
        if song.files.is_empty() {
            ui.label(RichText::new(tr("Sem ficheiros anexados.")).color(DARK_LABEL));
        }
        if let Some(i) = remove {
            let first = self.sheet_pages(&Song { files: song.files[..i].to_vec(), ..song.clone() }).len();
            let pages = self.sheet_pages(&Song { files: vec![song.files[i].clone()], ..song.clone() }).len();
            let gone = self.lib.song_mut(song.id).map(|s| s.files.remove(i));
            if let (Some(f), Some(s)) = (gone, self.lib.song_mut(song.id)) {
                drop_pages(s, first, pages);
                if !s.files.iter().any(|f| matches!(f.kind, FileKind::Pdf | FileKind::Image)) {
                    s.sheet = false;
                    s.bookmarks.clear();
                    s.links.clear();
                }
                if f.kind == FileKind::Audio {
                    if let Some(p) = self.player.as_mut().filter(|p| p.loaded.as_deref() == Some(Path::new(&f.path))) {
                        p.unload();
                    }
                }
            }
            // a duplicate of the song may share it, and so does the library on the disk if this
            // one is not saved
            if let Some(f) = song.files.get(i).filter(|f| !self.look_only && !self.lib.uses_file(&f.path)) {
                let _ = std::fs::remove_file(&f.path);
            }
            self.sheet.counts.clear();
            self.dirty = true;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("+ Partitura (PDF ou imagem)")).clicked() {
                self.start_pick(PickFor::Attach(song.id));
            }
            if ui.button(tr("+ Faixa de acompanhamento (áudio)")).clicked() {
                self.start_pick(PickFor::Audio(song.id));
            }
        });
        let has_sheet = song.files.iter().any(|f| matches!(f.kind, FileKind::Pdf | FileKind::Image));
        if has_sheet {
            let mut on = song.sheet;
            if toggle_row(ui, tr("Mostrar a partitura em vez da cifra"), &mut on) {
                if let Some(s) = self.lib.song_mut(song.id) {
                    s.sheet = on;
                }
                self.dirty = true;
            }
            group_label(ui, tr("Marcadores"));
            let mut changed = false;
            let mut del = None;
            if let Some(s) = self.lib.song_mut(song.id) {
                for (i, b) in s.bookmarks.iter_mut().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::tf!("pág. {}", b.page + 1));
                        changed |= ui.add(egui::TextEdit::singleline(&mut b.name).margin(FIELD_MARGIN).desired_width(180.0)).changed();
                        if ui.small_button("×").clicked() {
                            del = Some(i);
                        }
                    });
                }
                if let Some(i) = del {
                    s.bookmarks.remove(i);
                    changed = true;
                }
                if s.bookmarks.is_empty() {
                    ui.label(RichText::new(tr("Na partitura, use \"Marcadores…\" > \"Marcar esta página\".")).size(12.0).color(DARK_LABEL));
                }
                if !s.links.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::tf!("{} ligação(ões) entre sítios da partitura", s.links.len()));
                        if ui.small_button(tr("Apagar ligações")).clicked() {
                            s.links.clear();
                            changed = true;
                        }
                    });
                }
            }
            if changed {
                self.dirty = true;
            }
        }
        self.links_editor(ui, &song);
        group_label(ui, tr("Biblioteca"));
        if ui.button(tr("Importar PDFs, imagens ou textos como músicas novas")).clicked() {
            self.start_pick(PickFor::NewSongs);
        }
        let _ = now;
    }

    // ------------------------------------------------------------ backing tracks and pads

    fn ensure_player(&mut self, now: f64) -> bool {
        if self.player.is_some() {
            return true;
        }
        if self.shot_mode {
            return false;
        }
        match Player::open() {
            Ok(p) => {
                p.set_gain(self.s().levels.track);
                self.player = Some(p);
                true
            }
            Err(e) => {
                self.toast(crate::tf!("Sem som: {e}"), now);
                false
            }
        }
    }

    /// The song's recording, if it is on this device (tablets don't get the computer's).
    fn track_of(song: &Song) -> Option<String> {
        song.files.iter().find(|f| f.kind == FileKind::Audio && Path::new(&f.path).is_file()).map(|f| f.path.clone())
    }

    pub(super) fn load_track_for(&mut self, id: u64) {
        let Some(path) = self.lib.song(id).and_then(Self::track_of) else { return };
        let switching = self.player.as_ref().is_some_and(|p| p.loaded.as_deref() != Some(Path::new(&path)));
        if switching {
            self.track_loop.clear();
        }
        if let Some(p) = self.player.as_mut() {
            // (again, if it could not be played: it may be there now)
            if p.loaded.as_deref() != Some(Path::new(&path)) || p.failed() {
                p.load(Path::new(&path));
            }
        }
    }

    /// Play or pause the current song's backing track (a pedal can do this).
    pub(super) fn toggle_track_playback(&mut self, now: f64) {
        let Some(song) = self.current_song() else { return };
        if Self::track_of(&song).is_none() {
            self.toast(tr("Esta música não tem faixa."), now);
            return;
        }
        if self.player.as_ref().is_some_and(|p| p.playing()) {
            if let Some(p) = &self.player {
                p.set_playing(false);
            }
            return;
        }
        self.start_track(now, false);
    }

    /// Starts the current song's backing track, with a count-in bar when enabled.
    pub(super) fn start_track(&mut self, now: f64, from_start: bool) {
        let Some(song) = self.current_song() else { return };
        if !self.ensure_player(now) {
            return;
        }
        self.load_track_for(song.id);
        if self.lib.settings.count_in {
            self.begin_count_in(now, metronome::CountInAction::Track { from_start });
        } else {
            self.play_track_now(now, from_start);
        }
    }

    /// Starts the track now, without any count-in.
    pub(super) fn play_track_now(&mut self, now: f64, from_start: bool) {
        let Some(song) = self.current_song() else { return };
        if !self.ensure_player(now) {
            return;
        }
        self.load_track_for(song.id);
        if let Some(p) = &self.player {
            if from_start {
                p.seek(0.0);
            }
            p.set_playing(true);
        }
    }

    /// One pedal for the A–B loop: first marks A, then B, then clears it.
    pub(super) fn toggle_track_loop(&mut self, now: f64) {
        let Some(song) = self.current_song() else { return };
        let Some(path) = Self::track_of(&song) else {
            self.toast(tr("Esta música não tem faixa."), now);
            return;
        };
        let pos = self
            .player
            .as_ref()
            .filter(|p| p.loaded.as_deref() == Some(Path::new(&path)))
            .map(|p| p.position().0)
            .unwrap_or(0.0);
        if self.track_loop.region(&path).is_some() {
            self.track_loop.clear_points();
            self.toast(tr("Loop A–B limpo"), now);
        } else if self.track_loop.a(&path).is_none() {
            self.track_loop.mark_a(&path, pos);
            self.toast(crate::tf!("Loop A em {t}", t = song::format_duration(pos as u32)), now);
        } else if self.track_loop.mark_b(&path, pos) {
            self.toast(tr("Loop A–B ligado"), now);
        } else {
            self.toast(tr("O fim do loop tem de ficar depois do início"), now);
        }
    }

    /// A song was opened: its backing track, the pad's key, MIDI messages.
    pub(super) fn on_song_opened(&mut self, id: u64, now: f64) {
        self.sheet.half = false;
        self.track_loop.clear();
        self.cancel_count_in(now);
        let Some(song) = self.lib.song(id).cloned() else { return };
        let track = Self::track_of(&song);
        match (&track, self.player.is_some()) {
            (Some(_), _) if self.s().track_autoplay && now > 0.0 => {
                self.start_track(now, true);
            }
            (Some(_), true) => self.load_track_for(id),
            (None, true) => {
                if let Some(p) = self.player.as_mut() {
                    if p.loaded.is_some() {
                        p.unload();
                    }
                }
            }
            _ => {}
        }
        if self.player.as_ref().map(|p| p.pad_on()).unwrap_or(false) {
            self.update_pad(true);
        }
        if self.player.as_ref().map(|p| p.drums_on()).unwrap_or(false) {
            self.update_drums(true);
        }
        self.midi_song_opened(&song, now);
    }

    /// Pad on the key the song is played in.
    pub(super) fn update_pad(&mut self, on: bool) {
        let Some(song) = self.current_song() else { return };
        let key = self.meta_of(&song).key.map(|k| song::transpose_key(&k, self.song_transpose(&song), self.lib.settings.enharmonic));
        let (hz, minor) = key.as_deref().and_then(crate::player::pad_root).unwrap_or((196.0, false));
        let g = self.s().levels.pad;
        if let Some(p) = &self.player {
            p.pad(on, hz, minor, g);
        }
    }

    /// Tempo and groove of the open song for the drum machine.
    pub(super) fn drum_setup(&self) -> (f32, usize) {
        let time = self.current_song().and_then(|s| self.meta_of(&s).time);
        let style = self.drum_style.unwrap_or_else(|| crate::drums::style_for_time(time));
        // in 6/8 the tempo counts quavers, as the metronome does; the groove counts groups of three
        let bpm = self.song_tempo() / if crate::drums::in_threes(time) { 3.0 } else { 1.0 };
        (bpm, style)
    }

    fn song_tempo(&self) -> f32 {
        self.current_song().and_then(|s| self.meta_of(&s).tempo).unwrap_or(self.lib.settings.metronome_bpm)
    }

    pub(super) fn update_drums(&mut self, on: bool) {
        let (bpm, style) = self.drum_setup();
        if let Some(p) = &self.player {
            p.drums(on, bpm, style, self.s().levels.drums);
        }
    }

    pub(super) fn rec_start(&mut self, now: f64) {
        if self.shot_mode {
            return;
        }
        let Some(song) = self.current_song() else { return };
        if !crate::ime::ask_mic() {
            self.toast(tr("Autorize o microfone e toque outra vez em Gravar"), now);
            return;
        }
        let t = library::unix_now();
        let (y, m, d, h, mi) = library::civil(t);
        let title = library::safe_file_name(&song::parse(&song.text).meta.title);
        // (one that could not be attached may still be there)
        let name = |n: u32| {
            let again = if n > 1 { format!(" ({n})") } else { String::new() };
            self.files_dir().with_file_name("gravacoes").join(format!("Ensaio {title} {y}-{m:02}-{d:02} {h:02}h{mi:02}{again}.wav"))
        };
        let path = (1..100).map(name).find(|p| !p.exists()).unwrap_or_else(|| name(100));
        match crate::audio::Recorder::start(&path) {
            Ok(r) => {
                self.recorder = Some(r);
                self.rec_song = Some(song.uid);
            }
            Err(e) => self.toast(crate::tf!("Não foi possível gravar: {e} (o microfone tem de estar autorizado)"), now),
        }
    }

    pub(super) fn rec_stop(&mut self, now: f64) {
        let Some(r) = self.recorder.take() else { return };
        let secs = r.seconds();
        match r.finish() {
            Ok((path, cut)) => {
                let dir = self.files_dir();
                // the same song may have another id by now, and the id another song
                let uid = self.rec_song.take().map(|uid| crate::names::current(&self.lib.renamed, &uid).to_string());
                let id = self.lib.songs.iter().find(|s| Some(&s.uid) == uid.as_ref()).map(|s| s.id);
                let kept = match id {
                    // no song would name it at the next start: it stays where it can be found
                    _ if self.look_only => None,
                    Some(id) => Some(self.lib.attach(id, &path, &dir)),
                    // deleted meanwhile: it comes back with the song
                    None => uid.and_then(|uid| self.lib.attach_deleted(&uid, &path, &dir)),
                };
                self.dirty = true;
                match (kept, cut) {
                    (Some(Ok(_)), Some(e)) => self.toast(crate::tf!("A gravação parou ({e}); guardei {} nos ficheiros da música", song::format_duration(secs as u32)), now),
                    (Some(Ok(_)), None) => {
                        self.toast(crate::tf!("Gravação de {} guardada nos ficheiros da música", song::format_duration(secs as u32)), now);
                    }
                    (_, Some(e)) => self.toast(crate::tf!("A gravação parou ({e}); o que há está em {}", path.display()), now),
                    _ => self.toast(crate::tf!("Gravação guardada em {}", path.display()), now),
                }
            }
            Err(e) => self.toast(crate::tf!("A gravação falhou: {e}"), now),
        }
    }

    /// Each frame: the sounds follow the song as it is now, and what went wrong is said.
    pub(super) fn sound_tick(&mut self, ctx: &egui::Context, now: f64) {
        if self.player.as_ref().is_some_and(|p| p.lost()) {
            self.player = None;
            self.toast(crate::tf!("Sem som: {e}", e = tr("a saída de som desligou-se")), now);
        }
        let now_song = self.current_song();
        let track_now = now_song.as_ref().and_then(Self::track_of);
        if let (Some(p), Some(path)) = (&self.player, &track_now) {
            if p.playing() && p.loaded.as_deref() == Some(Path::new(path)) {
                let (pos, _) = p.position();
                if let Some(to) = self.track_loop.wrap_to(path, pos, now) {
                    p.seek(to);
                }
            }
        }
        if let Some(p) = &self.player {
            p.set_gain(self.s().levels.track);
            let (pad, drums, error) = (p.pad_on(), p.drums_on(), p.error.lock().ok().and_then(|mut e| e.take()));
            if pad {
                self.update_pad(true);
            }
            if drums {
                self.update_drums(true);
            }
            if let Some(e) = error {
                self.toast(crate::tf!("Faixa: {e}"), now);
            }
        }
        if let Some(r) = &self.recorder {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            if r.failed() {
                self.rec_stop(now);
            } else if r.deaf() {
                self.toast(tr(DEAF), now);
            }
        }
    }

    /// Red pill under the toolbar while recording; tap to stop.
    pub(super) fn rec_bar(&mut self, ctx: &egui::Context, now: f64) {
        let Some(r) = &self.recorder else { return };
        if self.panel.is_some() || self.songs_open || self.drawing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        let label = crate::tf!("A gravar {}  ·  parar", song::format_duration(r.seconds() as u32));
        let screen = safe_rect(ctx);
        let top = screen.top() + if self.full_screen { 6.0 } else { MENUBAR_H + 6.0 } + if self.present.on || self.present.window { 42.0 } else { 0.0 };
        let rect = Rect::from_center_size(pos2(screen.center().x, top + 16.0), vec2(190.0, 32.0));
        let mut stop = false;
        egui::Area::new(Id::new("rec_bar")).order(Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            ui.painter().rect_filled(rect, CornerRadius::same(16), Color32::from_rgb(0xB0, 0x20, 0x20));
            ui.painter().circle_filled(pos2(rect.left() + 16.0, rect.center().y), 5.0, Color32::WHITE);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::WHITE);
            stop = ui.interact(rect, Id::new("rec_bar_btn"), Sense::click()).clicked();
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        if stop {
            self.rec_stop(now);
        }
    }

    /// Open a web address: the phone's app on Android, the browser on a computer.
    pub(super) fn open_link(&self, ctx: &egui::Context, url: &str) {
        if self.shot_mode || !crate::webimport::is_web(url) {
            return;
        }
        if !crate::ime::open_url(url) {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
    }

    /// Links of the song (YouTube, recordings, sites).
    fn links_editor(&mut self, ui: &mut Ui, song: &Song) {
        group_label(ui, tr("Links (YouTube, gravações, sites)"));
        let (mut open, mut remove) = (None, None);
        for (i, u) in song.urls.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let short: String = u.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").chars().take(48).collect();
                if ui.link(short).clicked() {
                    open = Some(u.clone());
                }
                if ui.small_button(tr("Tirar")).clicked() {
                    remove = Some(i);
                }
            });
        }
        let mut add = None;
        ui.horizontal_wrapped(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.link_input).margin(FIELD_MARGIN).hint_text(tr("Colar um endereço (https://…)")).desired_width(300.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button(tr("Juntar")).clicked() || enter) && !self.link_input.trim().is_empty() {
                let mut u = self.link_input.trim().to_string();
                if !u.contains("://") {
                    u = format!("https://{u}");
                }
                add = Some(u);
            }
        });
        let meta = song::parse(&song.text).meta;
        let q: String = format!("{} {}", meta.title, meta.artist).split_whitespace().collect::<Vec<_>>().join("+");
        if ui.button(tr("Procurar esta música no YouTube")).clicked() {
            open = Some(format!("https://www.youtube.com/results?search_query={}", crate::webimport::url_encode(&q.replace('+', " ")).replace("%20", "+")));
        }
        let id = song.id;
        if let Some(u) = open {
            self.open_link(ui.ctx(), &u);
        }
        if let Some(s) = self.lib.song_mut(id) {
            if let Some(i) = remove {
                if i < s.urls.len() {
                    s.urls.remove(i);
                    self.dirty = true;
                }
            }
            if let Some(u) = add {
                if !s.urls.contains(&u) {
                    s.urls.push(u);
                    self.dirty = true;
                }
                self.link_input.clear();
            }
        }
    }

    /// On a phone the bar of the backing track does not fit beside the pill: it goes over it.
    pub(super) fn track_above(&self, ctx: &egui::Context) -> bool {
        self.pill_visible() && safe_rect(ctx).width() < PILL_W + 36.0 + 220.0 && self.current.and_then(|id| self.lib.song(id)).and_then(Self::track_of).is_some()
    }

    /// Small bar for the backing track, bottom left of the song.
    pub(super) fn track_bar(&mut self, ctx: &egui::Context, now: f64, bottom: f32) {
        if self.drawing || self.songs_open || self.panel.is_some() {
            return;
        }
        let Some(song) = self.current_song() else { return };
        let Some(path) = Self::track_of(&song) else { return };
        let name = song.files.iter().find(|f| f.path == path).map(|f| f.name.clone()).unwrap_or_default();
        let screen = safe_rect(ctx);
        let above = self.track_above(ctx);
        let bottom = bottom.min(screen.bottom()) - if above { PILL_H + 12.0 } else { 10.0 };
        let beside = if self.pill_visible() && !above { PILL_W + 36.0 } else { 20.0 };
        let size = vec2((screen.width() * 0.5).clamp(300.0, 380.0).min(screen.width() - beside), TRACK_H);
        let rect = Rect::from_min_size(pos2(screen.left() + 10.0, bottom - size.y), size);
        let (playing, pos, total) = match &self.player {
            Some(p) if p.loaded.as_deref() == Some(Path::new(&path)) => {
                let (a, b) = p.position();
                (p.playing(), a, b)
            }
            _ => (false, 0.0, 0.0),
        };
        let mut toggle = false;
        let mut restart = false;
        let mut seek: Option<f32> = None;
        let region = self.track_loop.region(&path);
        let a_set = self.track_loop.a(&path);
        let mut mark_a = false;
        let mut mark_b = false;
        let mut clear_loop = false;
        egui::Area::new(Id::new("track_bar")).order(Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(22), RAISED_BG);
            // play / pause
            let b = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(36.0, 36.0));
            p.circle_filled(b.center(), 17.0, APP_COLOR);
            if playing {
                p.rect_filled(Rect::from_center_size(b.center() - vec2(5.0, 0.0), vec2(4.0, 14.0)), CornerRadius::ZERO, Color32::BLACK);
                p.rect_filled(Rect::from_center_size(b.center() + vec2(5.0, 0.0), vec2(4.0, 14.0)), CornerRadius::ZERO, Color32::BLACK);
            } else {
                let c = b.center();
                p.add(Shape::convex_polygon(vec![pos2(c.x - 5.0, c.y - 8.0), pos2(c.x + 8.0, c.y), pos2(c.x - 5.0, c.y + 8.0)], Color32::BLACK, Stroke::NONE));
            }
            toggle = ui.interact(b, Id::new("tb_play"), Sense::click()).clicked();
            // back to the start
            let r2 = Rect::from_center_size(pos2(rect.left() + 64.0, rect.center().y), vec2(32.0, 32.0));
            let c = r2.center();
            p.rect_filled(Rect::from_center_size(c - vec2(7.0, 0.0), vec2(3.0, 14.0)), CornerRadius::ZERO, Color32::WHITE);
            p.add(Shape::convex_polygon(vec![pos2(c.x + 7.0, c.y - 7.0), pos2(c.x + 7.0, c.y + 7.0), pos2(c.x - 4.0, c.y)], Color32::WHITE, Stroke::NONE));
            restart = ui.interact(r2, Id::new("tb_restart"), Sense::click()).clicked();
            // name and time, with a bar to jump
            let tx = rect.left() + 88.0;
            let tw = rect.right() - 16.0 - tx;
            let counting = self.count_in.as_ref().is_some_and(|c| matches!(c.action, metronome::CountInAction::Track { .. }));
            let t = if counting {
                tr("A contar…").to_string()
            } else {
                format!("{} / {}", song::format_duration(pos as u32), if total > 0.0 { song::format_duration(total as u32) } else { "–".into() })
            };
            let time = p.text(pos2(rect.right() - 16.0, rect.top() + 6.0), Align2::RIGHT_TOP, t, FontId::proportional(12.0), Color32::from_gray(190));
            // a long name ends in "…" before the time instead of running over it
            let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), FontId::proportional(12.5), Color32::WHITE);
            job.wrap = egui::text::TextWrapping::truncate_at_width((time.left() - 10.0 - tx).max(0.0));
            let line = p.layout_job(job);
            p.galley(pos2(tx, rect.top() + 6.0), line, Color32::WHITE);
            let bar = Rect::from_min_size(pos2(tx, rect.bottom() - 13.0), vec2(tw, 4.0));
            p.rect_filled(bar, CornerRadius::same(2), Color32::from_gray(80));
            if total > 0.0 {
                p.rect_filled(Rect::from_min_size(bar.min, vec2(tw * (pos / total).clamp(0.0, 1.0), 4.0)), CornerRadius::same(2), APP_COLOR);
                if let Some((a, b)) = region {
                    let x1 = bar.left() + tw * (a / total).clamp(0.0, 1.0);
                    let x2 = bar.left() + tw * (b / total).clamp(0.0, 1.0);
                    if x2 > x1 + 1.0 {
                        p.rect_filled(Rect::from_min_size(pos2(x1, bar.top()), vec2(x2 - x1, 4.0)), CornerRadius::same(2), Color32::from_rgb(0xFF, 0xE0, 0xA0));
                        for x in [x1, x2] {
                            p.line_segment([pos2(x, bar.top() - 3.0), pos2(x, bar.bottom() + 3.0)], Stroke::new(1.5_f32, Color32::WHITE));
                        }
                    }
                }
                let hit = bar.expand2(vec2(0.0, 10.0));
                let r = ui.interact(hit, Id::new("tb_seek"), Sense::click());
                if r.clicked() {
                    if let Some(pp) = r.interact_pointer_pos() {
                        seek = Some(((pp.x - bar.left()) / tw).clamp(0.0, 1.0) * total);
                    }
                }
            }
        });
        let strip = Rect::from_min_size(pos2(rect.left(), rect.top() - 38.0), vec2(size.x, 34.0));
        egui::Area::new(Id::new("track_loop")).order(Order::Foreground).fixed_pos(strip.min).show(ctx, |ui| {
            Frame::default().fill(RAISED_BG).corner_radius(CornerRadius::same(17)).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
                ui.set_width(size.x - 16.0);
                ui.horizontal(|ui| {
                    let a_label = match a_set {
                        Some(a) => format!("A {}", song::format_duration(a as u32)),
                        None => "A".into(),
                    };
                    let a_color = if a_set.is_some() { APP_COLOR } else { MENUBAR_FG };
                    if ui
                        .add(egui::Button::new(RichText::new(a_label).size(12.0).color(a_color)).small())
                        .on_hover_text(tr("Marcar o início do loop (A) aqui"))
                        .clicked()
                    {
                        mark_a = true;
                    }
                    let b_label = match region {
                        Some((_, b)) => format!("B {}", song::format_duration(b as u32)),
                        None => "B".into(),
                    };
                    let b_color = if region.is_some() { APP_COLOR } else { MENUBAR_FG };
                    if ui
                        .add_enabled_ui(a_set.is_some(), |ui| {
                            ui.add(egui::Button::new(RichText::new(b_label).size(12.0).color(b_color)).small())
                                .on_hover_text(tr("Marcar o fim do loop (B) aqui"))
                        })
                        .inner
                        .clicked()
                    {
                        mark_b = true;
                    }
                    if (a_set.is_some() || region.is_some()) && ui.small_button("×").on_hover_text(tr("Limpar o loop A–B")).clicked() {
                        clear_loop = true;
                    }
                    if let Some((a, b)) = region {
                        ui.label(RichText::new(crate::tf!("Loop A–B · {t}", t = song::format_duration((b - a) as u32))).size(12.0).color(APP_COLOR));
                    }
                });
            });
        });
        if mark_a {
            self.track_loop.mark_a(&path, pos);
        }
        if mark_b && !self.track_loop.mark_b(&path, pos) {
            self.toast(tr("O fim do loop tem de ficar depois do início"), now);
        }
        if clear_loop {
            self.track_loop.clear_points();
        }
        if playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if toggle || restart || seek.is_some() {
            if toggle && self.count_in.is_some() {
                self.cancel_count_in(now);
            } else if toggle && playing {
                if let Some(p) = &self.player {
                    p.set_playing(false);
                }
            } else if toggle {
                self.start_track(now, false);
            } else if restart {
                self.start_track(now, true);
            } else if let Some(t) = seek {
                if !self.ensure_player(now) {
                    return;
                }
                self.load_track_for(song.id);
                if let Some(p) = &self.player {
                    p.seek(t);
                }
            }
        }
    }

    /// Backing track and pad controls (Playback panel).
    pub(super) fn audio_controls(&mut self, ui: &mut Ui, now: f64) {
        group_label(ui, tr("Faixa de acompanhamento"));
        card(ui, |ui| {
            let song = self.current_song();
            match song.as_ref().and_then(Self::track_of) {
                Some(_) => {
                    ui.label(RichText::new(tr("Use a barra redonda em baixo, à esquerda, para tocar, voltar ao início ou saltar.")).size(12.0).color(DARK_LABEL));
                    ui.label(RichText::new(tr("Marque A e B na barra da faixa para repetir esse troço.")).size(12.0).color(DARK_LABEL));
                }
                None => {
                    ui.label(RichText::new(tr("Esta música não tem faixa.")).color(DARK_LABEL));
                    if let Some(s) = &song {
                        if ui.button(tr("+ Juntar faixa de áudio")).clicked() {
                            let id = s.id;
                            self.start_pick(PickFor::Audio(id));
                        }
                    }
                }
            }
            self.dirty |= ui.add(egui::Slider::new(&mut self.lib.settings.levels.track, 0.0..=1.5).text(tr("Volume da faixa")).show_value(false)).changed();
            if toggle_row(ui, tr("Tocar a faixa logo ao abrir a música"), &mut self.lib.settings.track_autoplay) {
                self.dirty = true;
            }
        });
        group_label(ui, tr("Pad (fundo no tom da música)"));
        card(ui, |ui| {
            let on = self.player.as_ref().map(|p| p.pad_on()).unwrap_or(false);
            let key = self
                .current_song()
                .and_then(|s| song::parse(&s.text).meta.key.map(|k| song::transpose_key(&k, self.song_transpose(&s), self.lib.settings.enharmonic)))
                .unwrap_or_else(|| "G".into());
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, if on { tr("■ Parar pad") } else { tr("▶ Pad") }, if on { SECONDARY } else { APP_COLOR }) && self.ensure_player(now) {
                    self.update_pad(!on);
                }
                ui.label(RichText::new(crate::tf!("Tom de {key}")).size(18.0).strong());
            });
            self.dirty |= ui.add(egui::Slider::new(&mut self.lib.settings.levels.pad, 0.0..=1.0).text(tr("Volume do pad")).show_value(false)).changed();
            ui.label(RichText::new(tr("Acorde suave e contínuo que acompanha o tom da música (muda sozinho ao mudar de música; entra e sai devagar).")).size(12.0).color(DARK_LABEL));
        });
        group_label(ui, tr("Gravar o ensaio"));
        card(ui, |ui| {
            match &self.recorder {
                None => {
                    if primary_button(ui, tr("Gravar"), Color32::from_rgb(0xD0, 0x30, 0x30)) {
                        self.rec_start(now);
                    }
                    ui.label(RichText::new(tr("Grava pelo microfone. Ao parar, a gravação fica nos ficheiros da música (Anexos) e pode ouvi-la na barra da faixa.")).size(12.0).color(DARK_LABEL));
                }
                Some(r) => {
                    let (secs, level) = (r.seconds(), r.level());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(crate::tf!("A gravar {}", song::format_duration(secs as u32))).size(18.0).strong().color(Color32::from_rgb(0xE0, 0x40, 0x40)));
                        let (bar, _) = ui.allocate_exact_size(vec2(160.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(bar, CornerRadius::same(5), Color32::from_gray(60));
                        let lw = bar.width() * level.clamp(0.0, 1.0).sqrt();
                        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(lw, bar.height())), CornerRadius::same(5), if level > 0.9 { Color32::from_rgb(0xE0, 0x40, 0x40) } else { APP_COLOR });
                    });
                    if primary_button(ui, tr("■ Parar e guardar"), SECONDARY) {
                        self.rec_stop(now);
                    }
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        });
        group_label(ui, tr("Bateria"));
        card(ui, |ui| {
            let on = self.player.as_ref().map(|p| p.drums_on()).unwrap_or(false);
            let (bpm, style) = (self.song_tempo(), self.drum_setup().1);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, if on { tr("■ Parar bateria") } else { tr("▶ Bateria") }, if on { SECONDARY } else { APP_COLOR }) && self.ensure_player(now) {
                    self.update_drums(!on);
                }
                if ui.add_enabled(on, egui::Button::new(tr("Virada"))).on_hover_text(tr("Uma virada no compasso seguinte, depois prato")).clicked() {
                    if let Some(p) = &self.player {
                        p.drum_fill();
                    }
                }
                ui.label(RichText::new(format!("{} BPM", bpm.round())).size(18.0).strong());
            });
            let names: Vec<&str> = crate::drums::STYLES.iter().map(|s| tr(s.name)).collect();
            let mut pick = None;
            ui.horizontal_wrapped(|ui| {
                let auto = self.drum_style.is_none();
                if ui.selectable_label(auto, tr("Automático")).on_hover_text(tr("Escolhe pelo compasso da música (3/4 valsa, 6/8…)")).clicked() {
                    pick = Some(None);
                }
                for (i, n) in names.iter().enumerate() {
                    if ui.selectable_label(!auto && style == i, *n).clicked() {
                        pick = Some(Some(i));
                    }
                }
            });
            if let Some(p) = pick {
                self.drum_style = p;
            }
            self.dirty |= ui.add(egui::Slider::new(&mut self.lib.settings.levels.drums, 0.0..=1.2).text(tr("Volume da bateria")).show_value(false)).changed();
            ui.label(RichText::new(tr("Segue o tempo (Tempo:) e o compasso da música; muda sozinha ao mudar de música.")).size(12.0).color(DARK_LABEL));
        });
    }

    // ------------------------------------------------------------ PDF, print, share

    /// Set package: the set and its songs in one .palco file (OpenSong "Set bundle").
    pub(super) fn save_bundle(&mut self, si: usize, now: f64) {
        let Some(text) = crate::formats::make_bundle(&self.lib, si) else { return };
        let name = format!("{}.{}", library::safe_file_name(&self.lib.sets[si].name), crate::formats::BUNDLE_EXT);
        let tmp = self.files_dir().join("pacotes").join(&name);
        if let Err(e) = std::fs::create_dir_all(tmp.parent().unwrap_or(Path::new("."))).and_then(|_| std::fs::write(&tmp, &text)) {
            self.toast(crate::tf!("Não foi possível criar o pacote: {e}"), now);
            return;
        }
        self.save_as(tmp, &name, "application/octet-stream", now);
    }

    /// Share text with another app (Android) or copy it (computer).
    pub(super) fn share_text(&mut self, ui: &Ui, subject: &str, text: String, now: f64) {
        if !crate::ime::share_text(subject, &text) {
            ui.ctx().copy_text(text);
            self.toast(tr("Copiado — cole numa mensagem"), now);
        }
    }

    /// The song's text to send or save, in the key it is on the screen.
    pub(super) fn shared_text(&self, song: &Song) -> String {
        match self.shown_transpose(song) {
            0 => song.text.clone(),
            shift => song::transpose_text(&song.text, shift, self.lib.settings.enharmonic),
        }
    }

    /// Print, PDF and share buttons for the current song (Share panel).
    pub(super) fn share_extras(&mut self, ui: &mut Ui, now: f64) {
        let Some(song) = self.current_song() else { return };
        group_label(ui, tr("PDF, imprimir e enviar"));
        if menu_row(ui, tr("Guardar como PDF"), "").clicked() {
            self.print(None, Use::Save, now);
        }
        if menu_row(ui, tr("Imprimir"), "").clicked() {
            self.print(None, Use::Print, now);
        }
        if menu_row(ui, tr("Guardar como imagem (PNG)"), "").clicked() {
            self.print(None, Use::Picture, now);
        }
        if menu_row(ui, tr("Enviar letra e acordes (WhatsApp, e-mail…)"), "").clicked() {
            let text = self.shared_text(&song);
            let title = song::parse(&song.text).meta.title;
            self.share_text(ui, &title, song::to_chordpro(&text), now);
        }
        if let Some(si) = self.active_set {
            let name = self.lib.sets.get(si).map(|s| s.name.clone()).unwrap_or_default();
            if menu_row(ui, &crate::tf!("PDF do alinhamento \"{name}\""), "").clicked() {
                self.print(Some(si), Use::Save, now);
            }
            if menu_row(ui, tr("Imprimir o alinhamento"), "").clicked() {
                self.print(Some(si), Use::Print, now);
            }
        }
    }
}
