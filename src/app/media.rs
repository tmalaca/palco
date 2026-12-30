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

}
include!("media_part2.rs");
