//! Sheet music (PDF/images) shown as pages, attached files, backing tracks
//! and pads, PDF export, printing and sharing.

use super::panels::primary_button;
use super::*;
use crate::player::Player;
use crate::sheet::{self, FileKind};
use eframe::egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};

/// What a file picked in the system's file screen is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum PickFor {
    /// sheet music (PDF/image) for this song
    Attach(u64),
    /// a backing track for this song
    Audio(u64),
    /// each file becomes a new song (PDF/image as sheet, text as chart)
    NewSongs,
}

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
}

const SHEET_BG: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x4A);

impl PalcoApp {
    /// Pages of a song's sheet music: (file, page) in order.
    pub(super) fn sheet_pages(&mut self, song: &Song) -> Vec<(String, usize)> {
        let mut out = Vec::new();
        for f in &song.files {
            if !matches!(f.kind, FileKind::Pdf | FileKind::Image) {
                continue;
            }
            let n = *self.sheet.counts.entry(f.path.clone()).or_insert_with(|| sheet::page_count(Path::new(&f.path)));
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
            match r {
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
            self.page = if self.page >= usize::MAX - 1 { n - 1 } else { n - 1 };
        }
        let footer = 30.0;
        let area = Rect::from_min_max(pos2(full.left() + 6.0, full.top() + 6.0), pos2(full.right() - 6.0, full.bottom() - footer));
        let two = self.s().sheet_two_pages && n > 1 && area.width() > area.height() * 1.15;
        self.sheet.two_up = two;
        if two && self.page % 2 == 1 && self.page + 1 == n {
            // last page alone on the right is fine; keep pairs starting even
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
                    painter.text(slot.center(), Align2::CENTER_CENTER, msg, FontId::proportional(16.0), Color32::from_gray(220));
                }
            }
        }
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
                        let hit = Rect::from_center_size(c, vec2(44.0, 44.0));
                        if ui.interact(hit, Id::new(("link", here, (at[0] * 1000.0) as i32, (at[1] * 1000.0) as i32)), Sense::click()).clicked() {
                            jump = Some(other);
                        }
                    }
                }
            }
        }
        let resp = ui.interact(area, Id::new("sheet_page"), Sense::click());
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
                    self.full_screen = !self.full_screen;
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
        // just right of the page number: the track bar takes the bottom-left corner
        // and the floating buttons the bottom-right
        let menu_rect = Rect::from_min_size(pos2(full.center().x + 50.0, full.bottom() - footer + 2.0), vec2(160.0, footer - 4.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(menu_rect).layout(Layout::left_to_right(Align::Center)));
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
            let before = self.current;
            self.page = usize::MAX;
            self.step_song(-1, now);
            if self.current == before {
                self.page = 0;
            }
        }
    }

    // ------------------------------------------------------------ picking files

    pub(super) fn start_pick(&mut self, purpose: PickFor) {
        let mimes = match purpose {
            PickFor::Attach(_) => sheet::MIME_SHEETS,
            PickFor::Audio(_) => sheet::MIME_AUDIO,
            PickFor::NewSongs => sheet::MIME_SONGS,
        };
        self.next_token += 1;
        let token = self.next_token;
        if crate::ime::pick(token, mimes, !matches!(purpose, PickFor::Audio(_))) {
            self.picks.insert(token, purpose);
            return;
        }
        // computer: the system's window for opening files, in its own thread
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if !self.shot_mode {
            if self.picking.is_some() {
                return; // that window is already open
            }
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let d = rfd::FileDialog::new();
                let all = tr("Todos os ficheiros");
                let paths = match purpose {
                    PickFor::Audio(_) => d.add_filter(tr("Áudio"), &sheet::EXT_AUDIO).pick_file().map(|p| vec![p]),
                    PickFor::Attach(_) => d.add_filter(tr("PDF e imagens"), &sheet::EXT_SHEETS).pick_files(),
                    PickFor::NewSongs => {
                        let ext: Vec<&str> = super::extras::IMPORT_EXT.iter().chain(&sheet::EXT_SHEETS[1..]).copied().filter(|e| !e.is_empty()).collect();
                        // OpenSong files have no ending: "all files" shows them
                        d.add_filter(tr("Músicas, PDF e imagens"), &ext).add_filter(all, &["*"]).pick_files()
                    }
                };
                let _ = tx.send(paths.unwrap_or_default());
            });
            self.picking = Some((purpose, rx));
            return;
        }
        // choose from the import folder or type a path
        self.desktop_pick = Some(purpose);
        self.panel = Some(Panel::FilePick);
    }

    /// Answers from the system's file screens.
    pub(super) fn poll_files(&mut self, ctx: &egui::Context, now: f64) {
        if let Some((purpose, rx)) = self.picking.take() {
            match rx.try_recv() {
                Ok(paths) if !paths.is_empty() => self.handle_picked(purpose, &paths, false, now),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.picking = Some((purpose, rx));
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
                _ => {} // closed without choosing
            }
        }
        if let Some(rx) = self.saving.take() {
            match rx.try_recv() {
                Ok(Some(Ok(dest))) => self.toast(crate::tf!("Guardado em {}", dest.display()), now),
                Ok(Some(Err(e))) => self.toast(crate::tf!("Não foi possível guardar: {e}"), now),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.saving = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
                _ => {} // closed without choosing
            }
        }
        for ev in crate::ime::take_file_events() {
            match ev {
                crate::ime::FileEvent::Picked(token, paths) => {
                    if let Some(p) = self.picks.remove(&token) {
                        if !paths.is_empty() {
                            self.handle_picked(p, &paths, true, now);
                        }
                    }
                }
                crate::ime::FileEvent::Saved(_, ok) => {
                    self.toast(if ok { tr("Ficheiro guardado") } else { tr("Não foi guardado") }, now);
                }
            }
        }
    }

    /// Save a file the app made (`src`) where the person chooses: the system's "save as"
    /// screen on a phone, the usual "save as" window on a computer. Where there is neither,
    /// it goes to the export folder.
    pub(super) fn save_as(&mut self, src: PathBuf, name: &str, mime: &str, now: f64) {
        self.next_token += 1;
        if crate::ime::save(self.next_token, &src.to_string_lossy(), name, mime) {
            return;
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if !self.shot_mode {
            if self.saving.is_some() {
                return; // that window is already open
            }
            let start = self.export_dir.clone().filter(|d| std::fs::create_dir_all(d).is_ok());
            let name = name.to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut d = rfd::FileDialog::new().set_file_name(&name);
                if let Some(s) = start {
                    d = d.set_directory(s);
                }
                let ext = Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_string();
                if !ext.is_empty() {
                    d = d.add_filter(format!(".{ext}"), &[ext.as_str()]);
                }
                let done = d.save_file().map(|dest| std::fs::copy(&src, &dest).map(|_| dest).map_err(|e| e.to_string()));
                // a full backup may be big: our own copy is not kept
                if src.parent().is_some_and(|p| p.ends_with("copias")) {
                    let _ = std::fs::remove_file(&src);
                }
                let _ = tx.send(done);
            });
            self.saving = Some(rx);
            return;
        }
        let msg = match &self.export_dir {
            Some(dir) => {
                let dest = dir.join(name);
                match std::fs::create_dir_all(dir).and_then(|_| std::fs::copy(&src, &dest)) {
                    Ok(_) => crate::tf!("Guardado em {}", dest.display()),
                    Err(e) => crate::tf!("Não foi possível guardar: {e}"),
                }
            }
            None => crate::tf!("Guardado em {}", src.display()),
        };
        self.toast(msg, now);
    }

    /// The same for text (a song, a list, a report).
    pub(super) fn save_text_as(&mut self, name: &str, text: &str, mime: &str, now: f64) {
        let tmp = self.files_dir().join("exportar").join(name);
        if let Err(e) = std::fs::create_dir_all(tmp.parent().unwrap_or(Path::new("."))).and_then(|_| std::fs::write(&tmp, text)) {
            self.toast(crate::tf!("Não foi possível guardar: {e}"), now);
            return;
        }
        self.save_as(tmp, name, mime, now);
    }

    pub(super) fn files_dir(&self) -> PathBuf {
        self.files_dir.clone().unwrap_or_else(|| std::env::temp_dir().join("palco-anexos"))
    }

    /// Bring one file in as new songs: a SongbookPro / OpenSong / OnSong package, a
    /// ChordPro file with one or more songs, an OpenSong set, a Palco package, or a PDF
    /// whose chord charts become songs in order (a PDF without readable chords, and an
    /// image, become a song showing the file). `own`: `src` is our own copy and may be
    /// moved or removed. Returns the new songs and sets; problems go to `errs`.
    pub(super) fn import_file(&mut self, src: &Path, own: bool, errs: &mut Vec<String>, info: &mut Vec<String>) -> (Vec<u64>, usize) {
        let dir = self.files_dir();
        // a file to attach must be ours to move
        let attach_copy = |src: &Path| -> Option<PathBuf> {
            if own {
                return Some(src.to_path_buf());
            }
            let tmp = std::env::temp_dir().join(format!("palco-in-{}", src.file_name().and_then(|n| n.to_str()).unwrap_or("f")));
            std::fs::copy(src, &tmp).ok().map(|_| tmp)
        };
        let as_sheet = |app: &mut Self, errs: &mut Vec<String>| -> (Vec<u64>, usize) {
            match attach_copy(src).map(|p| app.lib.song_from_file(&p, &dir)) {
                Some(Ok(id)) => (vec![id], 0),
                Some(Err(e)) => {
                    errs.push(e);
                    (vec![], 0)
                }
                None => {
                    errs.push(crate::tf!("Não consegui ler {}", src.display()));
                    (vec![], 0)
                }
            }
        };
        if sheet::kind_of(src) == FileKind::Image {
            return as_sheet(self, errs);
        }
        let Ok(bytes) = std::fs::read(src) else {
            errs.push(crate::tf!("Não consegui ler {}", src.display()));
            return (vec![], 0);
        };
        let done = |src: &Path| {
            if own {
                let _ = std::fs::remove_file(src);
            }
        };
        let pdf = crate::importer::is_pdf(&bytes);
        if !pdf && !crate::importer::is_zip(&bytes) {
            let t = crate::importer::decode_text(&bytes);
            if let Some(other) = crate::formats::read_bundle(&t) {
                // a Palco set package: its songs (those missing) and the set
                let n = super::connect::merge_libraries(&mut self.lib, &other, &dir);
                info.push(crate::tf!("Pacote \"{}\": {n} novo(s)", other.sets[0].name));
                if let Some(i) = self.lib.sets.iter().position(|s| s.name == other.sets[0].name) {
                    self.songs_tab = if self.lib.sets[i].folder { 3 } else { 1 };
                    self.set_view = Some(i);
                }
                done(src);
                return (vec![], 1);
            }
            if t.trim().is_empty() || t.contains('\0') {
                errs.push(tr("Ficheiro sem texto legível").into());
                done(src);
                return (vec![], 0);
            }
        }
        let name = src.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let imp = crate::importer::from_bytes(name, &bytes);
        if pdf {
            if imp.songs.is_empty() {
                // a scan or music notation: keep it as sheet music
                return as_sheet(self, errs);
            }
            let n = imp.songs.len();
            let (ids, sets) = self.lib.add_imported(imp);
            if n == 1 {
                // one song: keep the original PDF with it too
                if let Some(p) = attach_copy(src) {
                    let _ = self.lib.attach(ids[0], &p, &dir);
                }
            } else {
                done(src);
            }
            info.push(crate::tf!("{n} música(s) encontrada(s) no PDF"));
            return (ids, sets);
        }
        done(src);
        if imp.is_empty() {
            errs.push(tr("Nenhuma música encontrada no ficheiro").into());
            return (vec![], 0);
        }
        self.lib.add_imported(imp)
    }

    /// The file's own name, without what the phone's file picker put before it
    /// ("1798304788687-concerto.pdf" → "concerto.pdf").
    pub(super) fn picked_name(name: &str) -> &str {
        let name = name.strip_prefix("palco-in-").unwrap_or(name);
        match name.split_once('-') {
            Some((d, rest)) if d.len() >= 12 && !rest.is_empty() && d.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => name,
        }
    }

    /// The set name offered for an import: the file's name ("Concerto_de_Natal.pdf" →
    /// "Concerto de Natal"), or a general name when several files came in.
    fn set_name_for(src: Option<&Path>) -> String {
        let Some(src) = src else { return tr("Alinhamento importado").to_string() };
        let stem = src.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        let stem = stem.strip_prefix("palco-in-").unwrap_or(stem);
        let stem = match stem.split_once('-') {
            Some((d, rest)) if d.len() >= 12 && d.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => stem,
        };
        let name = stem.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            tr("Alinhamento importado").to_string()
        } else {
            name
        }
    }

    /// Files double-clicked, opened "with Palco", or left by a second start of the app.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(super) fn open_files(&mut self, ctx: &egui::Context, now: f64) {
        let mut asked = false;
        if let Some(rx) = &self.handed {
            while let Ok(files) = rx.try_recv() {
                self.to_open.extend(files);
                asked = true;
            }
        }
        if asked {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // the Studio is at work: they wait until it is closed
        if self.to_open.is_empty() || (self.studio.open && self.studio.job.is_some()) {
            return;
        }
        let files = std::mem::take(&mut self.to_open);
        self.studio.open = false;
        // a chart that is already in the library is shown, not brought in twice
        if let [one] = files.as_slice() {
            if let Some(id) = self.already_here(one) {
                self.pause_set();
                self.panel = None;
                self.songs_open = false;
                self.open_song(id, now);
                return;
            }
        }
        self.bring_in(&files, now);
    }

    /// The song in the library with exactly the text this file has.
    fn already_here(&self, file: &Path) -> Option<u64> {
        if matches!(crate::sheet::kind_of(file), FileKind::Audio | FileKind::Image) {
            return None;
        }
        let bytes = std::fs::read(file).ok()?;
        if crate::importer::is_pdf(&bytes) || crate::importer::is_zip(&bytes) {
            return None;
        }
        let imp = crate::importer::from_bytes(file.file_name()?.to_str()?, &bytes);
        let [text] = imp.songs.as_slice() else { return None };
        self.lib.songs.iter().find(|s| s.text.trim() == text.trim()).map(|s| s.id)
    }

    /// Files from outside: a recording opens in the Studio; songs, PDFs, images and
    /// packages come in as from "Importar".
    pub(super) fn bring_in(&mut self, files: &[PathBuf], now: f64) {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(p) = files.iter().find(|p| crate::sheet::kind_of(p) == FileKind::Audio).cloned() {
            self.open_studio(Some(p));
            return;
        }
        if !files.is_empty() {
            self.handle_picked(PickFor::NewSongs, files, false, now);
        }
    }

    /// Use picked files. `moved`: the files are our own copies (Android) and may be moved.
    pub(super) fn handle_picked(&mut self, purpose: PickFor, paths: &[PathBuf], moved: bool, now: f64) {
        let dir = self.files_dir();
        let mut msgs = Vec::new();
        let mut info = Vec::new();
        let mut new_songs: Vec<u64> = Vec::new();
        let mut new_sets = 0;
        let sets_from = self.lib.sets.len();
        for p in paths {
            // on a computer keep the person's file where it is: copy it first
            let src = if moved {
                p.clone()
            } else {
                let tmp = std::env::temp_dir().join(format!("palco-in-{}", p.file_name().and_then(|n| n.to_str()).unwrap_or("f")));
                if std::fs::copy(p, &tmp).is_err() {
                    msgs.push(crate::tf!("Não consegui ler {}", p.display()));
                    continue;
                }
                tmp
            };
            match purpose {
                PickFor::Attach(id) | PickFor::Audio(id) => match self.lib.attach(id, &src, &dir) {
                    Ok(FileKind::Audio) => {
                        msgs.push(tr("Faixa de acompanhamento anexada").into());
                        self.load_track_for(id);
                    }
                    Ok(_) => {
                        if let Some(s) = self.lib.song_mut(id) {
                            s.sheet = true;
                        }
                        msgs.push(tr("Partitura anexada").into());
                    }
                    Err(e) => msgs.push(e),
                },
                PickFor::NewSongs => {
                    // a Palco backup (from Google Drive, Dropbox…): offered for restoring
                    if paths.len() == 1 && self.offer_restore(&src) {
                        if moved {
                            let _ = std::fs::remove_file(&src);
                        }
                        return;
                    }
                    let (ids, sets) = self.import_file(&src, true, &mut msgs, &mut info);
                    new_songs.extend(ids);
                    new_sets += sets;
                }
            }
        }
        self.dirty = true;
        let one = (paths.len() == 1).then(|| paths[0].as_path());
        self.after_import(&new_songs, new_sets, sets_from, one, msgs, info, now);
        if self.panel == Some(Panel::FilePick) {
            self.panel = None;
        }
    }

    /// Open the first imported song, say what came in, and when several songs came in
    /// (from any format, or several files at once) ask whether to make a set of them in
    /// that order, named after the file (`one`: the only file imported).
    /// `sets_from`: where the sets brought in begin in the library's list.
    pub(super) fn after_import(&mut self, songs: &[u64], sets: usize, sets_from: usize, one: Option<&Path>, errs: Vec<String>, info: Vec<String>, now: f64) {
        // sets that came with the file (a SongbookPro, OnSong or OpenSong backup), each
        // with its songs in their order: with several, ask which to keep
        let came: Vec<usize> = (sets_from.min(self.lib.sets.len())..self.lib.sets.len()).filter(|&i| !self.lib.sets[i].folder).collect();
        self.import_sets = if came.len() > 1 { came.iter().map(|&i| (i, true)).collect() } else { Vec::new() };
        // a file that brought its own sets is not offered a set of all its songs
        self.pdf_set = (songs.len() > 1 && came.is_empty()).then(|| (songs.to_vec(), Self::set_name_for(one)));
        if let Some(&id) = songs.first() {
            self.pause_set();
            self.open_song(id, now);
            // show the first imported song
            if matches!(self.panel, Some(Panel::Import) | Some(Panel::FilePick)) {
                self.panel = None;
                self.songs_open = false;
            }
        }
        // several songs: ask whether to make a set of them
        if self.pdf_set.as_ref().map(|(ids, _)| ids.len() > 1).unwrap_or(false) {
            self.panel = Some(Panel::PdfSet);
            self.songs_open = false;
        }
        if !self.import_sets.is_empty() {
            self.panel = Some(Panel::ImportSets);
            self.songs_open = false;
        }
        let mut summary = if songs.is_empty() { String::new() } else { crate::tf!("{} música(s) nova(s)", songs.len()) };
        if sets > 0 && !songs.is_empty() {
            summary += &crate::tf!(" · {n} alinhamento(s) ou pasta(s)", n = sets);
        }
        // a problem first, else what was found ("3 song(s) found in the PDF"), else the count
        let msg = errs.into_iter().next().or_else(|| info.into_iter().next()).or_else(|| (!summary.is_empty()).then_some(summary));
        if let Some(m) = msg {
            self.toast(m, now);
        }
    }

    /// "This file has 5 sets: import them all?", each with a tick to keep it.
    pub(super) fn import_sets_panel(&mut self, ui: &mut Ui, now: f64) {
        self.import_sets.retain(|(i, _)| *i < self.lib.sets.len());
        if self.import_sets.is_empty() {
            self.panel = None;
            return;
        }
        let n = self.import_sets.len();
        ui.label(RichText::new(crate::tf!("Este ficheiro tem {n} alinhamentos. Quer importá-los todos?", n = n)).size(17.0));
        ui.label(RichText::new(tr("Cada um fica com as músicas pela ordem que tinha. As músicas ficam todas na biblioteca, mesmo as dos alinhamentos que não quiser.")).size(13.0).color(DARK_LABEL));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.small_button(tr("Marcar todos")).clicked() {
                self.import_sets.iter_mut().for_each(|x| x.1 = true);
            }
            if ui.small_button(tr("Desmarcar todos")).clicked() {
                self.import_sets.iter_mut().for_each(|x| x.1 = false);
            }
        });
        egui::ScrollArea::vertical().max_height(ui.available_height() - 90.0).show(ui, |ui| {
            for (i, keep) in self.import_sets.iter_mut() {
                let s = &self.lib.sets[*i];
                let first: Vec<String> = s.songs.iter().take(3).filter_map(|id| self.lib.song(*id)).map(crate::library::song_title).collect();
                let more = if s.songs.len() > 3 { ", …" } else { "" };
                ui.checkbox(keep, RichText::new(crate::tf!("{name} · {n} música(s)", name = s.name, n = s.songs.len())).size(16.0));
                if !first.is_empty() {
                    ui.label(RichText::new(format!("      {}{more}", first.join(", "))).size(12.0).color(DARK_LABEL));
                }
            }
        });
        ui.add_space(8.0);
        let kept = self.import_sets.iter().filter(|x| x.1).count();
        let mut drop: Option<Vec<usize>> = None;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, tr("Importar todos"), APP_COLOR) {
                drop = Some(Vec::new());
            }
            if kept < n && kept > 0 && ui.button(crate::tf!("Só os {k} escolhidos", k = kept)).clicked() {
                drop = Some(self.import_sets.iter().filter(|x| !x.1).map(|x| x.0).collect());
            }
            if ui.button(tr("Nenhum alinhamento")).clicked() {
                drop = Some(self.import_sets.iter().map(|x| x.0).collect());
            }
        });
        if let Some(mut gone) = drop {
            gone.sort_unstable();
            for &si in gone.iter().rev() {
                self.lib.remove_set(si);
                let shift = |x: usize| if x > si { Some(x - 1) } else if x == si { None } else { Some(x) };
                self.active_set = self.active_set.and_then(shift);
                self.paused_set = self.paused_set.and_then(|(x, p)| shift(x).map(|x| (x, p)));
                self.set_view = self.set_view.and_then(shift);
            }
            if !gone.is_empty() {
                self.set_undo = None;
            }
            let left = n - gone.len();
            self.import_sets.clear();
            self.dirty = true;
            self.panel = None;
            if left > 0 {
                self.songs_open = true;
                self.songs_tab = 1;
            }
            self.toast(crate::tf!("{k} alinhamento(s) importado(s)", k = left), now);
        }
    }

    /// "Create a set with these songs, in this order?" and its name.
    pub(super) fn pdf_set_panel(&mut self, ui: &mut Ui, now: f64) {
        let Some((ids, mut name)) = self.pdf_set.clone() else {
            self.panel = None;
            return;
        };
        ui.label(RichText::new(crate::tf!("Foram importadas {n} músicas. Criar um alinhamento com elas, por esta ordem?", n = ids.len())).size(17.0));
        ui.add_space(6.0);
        for (k, id) in ids.iter().enumerate().take(12) {
            let t = self.lib.song(*id).map(crate::library::song_title).unwrap_or_default();
            ui.label(RichText::new(format!("{}. {t}", k + 1)).color(DARK_LABEL));
        }
        if ids.len() > 12 {
            ui.label(RichText::new("…").color(DARK_LABEL));
        }
        ui.add_space(8.0);
        ui.label(tr("Nome do alinhamento:"));
        let edit = ui.add(egui::TextEdit::singleline(&mut name).hint_text(tr("Alinhamento importado")).desired_width(f32::INFINITY));
        if edit.changed() {
            self.pdf_set = Some((ids.clone(), name.clone()));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if primary_button(ui, tr("Criar alinhamento"), APP_COLOR) {
                let i = self.lib.push_set(&name, false, ids.clone());
                let made = self.lib.sets[i].name.clone();
                self.dirty = true;
                self.pdf_set = None;
                self.panel = None;
                self.songs_open = true;
                self.songs_tab = 1;
                self.set_view = Some(i);
                self.toast(crate::tf!("Alinhamento \"{made}\" criado"), now);
            }
            if ui.button(tr("Não, obrigado")).clicked() {
                self.pdf_set = None;
                self.panel = None;
            }
        });
    }

    /// Computer: choose a file from the import folder or type its path.
    pub(super) fn file_pick_panel(&mut self, ui: &mut Ui, now: f64) {
        let Some(purpose) = self.desktop_pick else {
            ui.label(tr("Nada para escolher."));
            return;
        };
        let want: &[FileKind] = match purpose {
            PickFor::Attach(_) => &[FileKind::Pdf, FileKind::Image],
            PickFor::Audio(_) => &[FileKind::Audio],
            PickFor::NewSongs => &[FileKind::Pdf, FileKind::Image, FileKind::Other],
        };
        ui.label(tr("Escreva o caminho do ficheiro:"));
        ui.add(egui::TextEdit::singleline(&mut self.pick_path).hint_text("/caminho/para/ficheiro.pdf").desired_width(f32::INFINITY));
        if primary_button(ui, tr("Usar este ficheiro"), APP_COLOR) && !self.pick_path.trim().is_empty() {
            let p = PathBuf::from(self.pick_path.trim());
            self.pick_path.clear();
            self.handle_picked(purpose, &[p], false, now);
            return;
        }
        if let Some(dir) = self.export_dir.as_ref().map(|d| d.join("Importar")) {
            group_label(ui, &crate::tf!("Na pasta {}", dir.display()));
            let _ = std::fs::create_dir_all(&dir);
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
            files.retain(|p| p.is_file() && want.contains(&sheet::kind_of(p)));
            files.sort();
            let mut pick = None;
            for f in &files {
                if menu_row(ui, f.file_name().and_then(|n| n.to_str()).unwrap_or("?"), "›").clicked() {
                    pick = Some(f.clone());
                }
            }
            if files.is_empty() {
                ui.label(RichText::new(tr("Não há ficheiros deste tipo nessa pasta.")).color(DARK_LABEL));
            }
            if let Some(f) = pick {
                self.handle_picked(purpose, &[f], false, now);
            }
        }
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
        let mut remove = None;
        for (i, f) in song.files.iter().enumerate() {
            let kind = match f.kind {
                FileKind::Pdf => "PDF",
                FileKind::Image => tr("Imagem"),
                FileKind::Audio => tr("Áudio"),
                FileKind::Other => tr("Ficheiro"),
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(kind).color(APP_COLOR).strong());
                ui.label(&f.name);
                // recordings don't travel: here it is only a mention of the computer's
                if f.kind == FileKind::Audio && !crate::sync::KEEPS_AUDIO && !Path::new(&f.path).is_file() {
                    ui.label(RichText::new(tr("(fica só no computador)")).color(DARK_LABEL));
                } else if ui.small_button(tr("Tirar")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if song.files.is_empty() {
            ui.label(RichText::new(tr("Sem ficheiros anexados.")).color(DARK_LABEL));
        }
        if let Some(i) = remove {
            if let Some(s) = self.lib.song_mut(song.id) {
                let f = s.files.remove(i);
                let _ = std::fs::remove_file(&f.path);
                if !s.files.iter().any(|f| matches!(f.kind, FileKind::Pdf | FileKind::Image)) {
                    s.sheet = false;
                    s.bookmarks.clear();
                    s.links.clear();
                }
                if f.kind == FileKind::Audio {
                    if let Some(p) = self.player.as_mut() {
                        p.unload();
                    }
                }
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
                    ui.horizontal(|ui| {
                        ui.label(crate::tf!("pág. {}", b.page + 1));
                        changed |= ui.add(egui::TextEdit::singleline(&mut b.name).desired_width(180.0)).changed();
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
                    ui.horizontal(|ui| {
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
        if self.shot_mode || self.player_failed {
            return false;
        }
        match Player::open() {
            Ok(p) => {
                p.set_gain(self.track_gain);
                self.player = Some(p);
                true
            }
            Err(e) => {
                self.player_failed = true;
                self.toast(crate::tf!("Sem som: {e}"), now);
                false
            }
        }
    }

    /// The song's recording, if it is on this device (tablets don't get the computer's).
    fn track_of(song: &Song) -> Option<String> {
        song.files.iter().find(|f| f.kind == FileKind::Audio && Path::new(&f.path).is_file()).map(|f| f.path.clone())
    }

    fn load_track_for(&mut self, id: u64) {
        let Some(path) = self.lib.song(id).and_then(Self::track_of) else { return };
        if let Some(p) = self.player.as_mut() {
            if p.loaded.as_deref() != Some(Path::new(&path)) {
                p.load(Path::new(&path));
            }
        }
    }

    /// A song was opened: its backing track, the pad's key, MIDI messages.
    pub(super) fn on_song_opened(&mut self, id: u64, now: f64) {
        self.sheet.half = false;
        let Some(song) = self.lib.song(id).cloned() else { return };
        let track = Self::track_of(&song);
        match (&track, self.player.is_some()) {
            (Some(_), _) if self.s().track_autoplay && now > 0.0 => {
                if self.ensure_player(now) {
                    self.load_track_for(id);
                    if let Some(p) = &self.player {
                        p.set_playing(true);
                    }
                }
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
        self.midi_song_opened(&song);
    }

    /// Pad on the key the song is played in.
    pub(super) fn update_pad(&mut self, on: bool) {
        let Some(song) = self.current_song() else { return };
        let key = song::parse(&song.text).meta.key.map(|k| song::transpose_key(&k, self.song_transpose(&song), self.lib.settings.enharmonic));
        let (hz, minor) = key.as_deref().and_then(crate::player::pad_root).unwrap_or((196.0, false));
        let g = self.pad_gain;
        if let Some(p) = &self.player {
            p.pad(on, hz, minor, g);
        }
    }

    /// Tempo and groove of the open song for the drum machine.
    pub(super) fn drum_setup(&self) -> (f32, usize) {
        let meta = self.current_song().map(|s| song::parse(&s.text).meta);
        let bpm = meta.as_ref().and_then(|m| m.tempo).unwrap_or(self.lib.settings.metronome_bpm);
        let style = self.drum_style.unwrap_or_else(|| crate::drums::style_for_time(meta.and_then(|m| m.time)));
        (bpm, style)
    }

    pub(super) fn update_drums(&mut self, on: bool) {
        let (bpm, style) = self.drum_setup();
        if let Some(p) = &self.player {
            p.drums(on, bpm, style, self.drum_gain);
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
        let path = std::env::temp_dir().join("palco-gravacoes").join(format!("Ensaio {title} {y}-{m:02}-{d:02} {h:02}h{mi:02}.wav"));
        match crate::audio::Recorder::start(&path) {
            Ok(r) => {
                self.recorder = Some(r);
                self.rec_song = Some(song.id);
            }
            Err(e) => self.toast(crate::tf!("Não foi possível gravar: {e} (o microfone tem de estar autorizado)"), now),
        }
    }

    pub(super) fn rec_stop(&mut self, now: f64) {
        let Some(r) = self.recorder.take() else { return };
        let secs = r.seconds();
        match r.finish() {
            Ok(path) => {
                let dir = self.files_dir();
                match self.rec_song.and_then(|id| self.lib.attach(id, &path, &dir).ok()) {
                    Some(_) => {
                        self.dirty = true;
                        self.toast(crate::tf!("Gravação de {} guardada nos ficheiros da música", song::format_duration(secs as u32)), now);
                    }
                    None => self.toast(crate::tf!("Gravação guardada em {}", path.display()), now),
                }
            }
            Err(e) => self.toast(crate::tf!("A gravação falhou: {e}"), now),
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
        if !crate::ime::open_url(url) && !self.shot_mode {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
    }

    /// Links of the song (YouTube, recordings, sites).
    fn links_editor(&mut self, ui: &mut Ui, song: &Song) {
        group_label(ui, tr("Links (YouTube, gravações, sites)"));
        let (mut open, mut remove) = (None, None);
        for (i, u) in song.urls.iter().enumerate() {
            ui.horizontal(|ui| {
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
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.link_input).hint_text(tr("Colar um endereço (https://…)")).desired_width(300.0));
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

    /// Small bar for the backing track, bottom left of the song.
    pub(super) fn track_bar(&mut self, ctx: &egui::Context, now: f64) {
        if self.drawing || self.songs_open || self.panel.is_some() {
            return;
        }
        let Some(song) = self.current_song() else { return };
        let Some(path) = Self::track_of(&song) else { return };
        let name = song.files.iter().find(|f| f.path == path).map(|f| f.name.clone()).unwrap_or_default();
        let screen = safe_rect(ctx);
        let bottom = screen.bottom() - if self.live_bar_visible() { LIVEBAR_H } else { 0.0 } - 10.0;
        let size = vec2((screen.width() * 0.5).min(380.0), 44.0);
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
        egui::Area::new(Id::new("track_bar")).order(Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(22), Color32::from_rgba_unmultiplied(0x29, 0x29, 0x29, 235));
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
            let t = format!("{} / {}", song::format_duration(pos as u32), if total > 0.0 { song::format_duration(total as u32) } else { "–".into() });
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
                let hit = bar.expand2(vec2(0.0, 10.0));
                let r = ui.interact(hit, Id::new("tb_seek"), Sense::click());
                if r.clicked() {
                    if let Some(pp) = r.interact_pointer_pos() {
                        seek = Some(((pp.x - bar.left()) / tw).clamp(0.0, 1.0) * total);
                    }
                }
            }
        });
        if playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if toggle || restart || seek.is_some() {
            if !self.ensure_player(now) {
                return;
            }
            self.load_track_for(song.id);
            if let Some(p) = &self.player {
                if restart {
                    p.seek(0.0);
                    p.set_playing(true);
                } else if let Some(t) = seek {
                    p.seek(t);
                } else {
                    p.set_playing(!playing);
                }
            }
        }
        if let Some(e) = self.player.as_ref().and_then(|p| p.error.lock().ok().and_then(|mut e| e.take())) {
            self.toast(crate::tf!("Faixa: {e}"), now);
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
            let mut g = self.track_gain;
            if ui.add(egui::Slider::new(&mut g, 0.0..=1.5).text(tr("Volume da faixa")).show_value(false)).changed() {
                self.track_gain = g;
                if let Some(p) = &self.player {
                    p.set_gain(g);
                }
            }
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
            ui.horizontal(|ui| {
                if primary_button(ui, if on { tr("■ Parar pad") } else { tr("▶ Pad") }, if on { SECONDARY } else { APP_COLOR }) && self.ensure_player(now) {
                    self.update_pad(!on);
                }
                ui.label(RichText::new(crate::tf!("Tom de {key}")).size(18.0).strong());
            });
            let mut g = self.pad_gain;
            if ui.add(egui::Slider::new(&mut g, 0.0..=1.0).text(tr("Volume do pad")).show_value(false)).changed() {
                self.pad_gain = g;
                if on {
                    self.update_pad(true);
                }
            }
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
                    ui.horizontal(|ui| {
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
            let (bpm, style) = self.drum_setup();
            ui.horizontal(|ui| {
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
                if on {
                    self.update_drums(true);
                }
            }
            let mut g = self.drum_gain;
            if ui.add(egui::Slider::new(&mut g, 0.0..=1.2).text(tr("Volume da bateria")).show_value(false)).changed() {
                self.drum_gain = g;
                if on {
                    self.update_drums(true);
                }
            }
            ui.label(RichText::new(tr("Segue o tempo (Tempo:) e o compasso da música; muda sozinha ao mudar de música.")).size(12.0).color(DARK_LABEL));
        });
    }

    // ------------------------------------------------------------ PDF, print, share

    /// Songs of the current song or a set, as printed.
    fn print_songs(&self, set: Option<usize>) -> (String, Vec<crate::pdfout::PrintSong>) {
        match set.and_then(|i| self.lib.sets.get(i)) {
            Some(s) => {
                let songs = s
                    .songs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, id)| {
                        let song = self.lib.song(*id)?;
                        Some(crate::pdfout::PrintSong { text: song.text.clone(), shift: s.keys.get(id).copied().unwrap_or(song.transpose), number: Some(i + 1) })
                    })
                    .collect();
                (s.name.clone(), songs)
            }
            None => match self.current_song() {
                Some(s) => {
                    let title = song::parse(&s.text).meta.title;
                    let shift = self.song_transpose(&s);
                    (title, vec![crate::pdfout::PrintSong { text: s.text.clone(), shift, number: None }])
                }
                None => (String::new(), Vec::new()),
            },
        }
    }

    /// Make the PDF; returns its path in the app's folder.
    pub(super) fn make_pdf(&self, set: Option<usize>) -> Option<(String, PathBuf)> {
        let (title, songs) = self.print_songs(set);
        if songs.is_empty() {
            return None;
        }
        let cover = set.map(|i| self.lib.set_overview(i));
        let bytes = crate::pdfout::songs_pdf(&title, &songs, cover.as_deref(), self.lib.settings.enharmonic);
        let dir = self.files_dir().join("pdf");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("{}.pdf", library::safe_file_name(&title)));
        std::fs::write(&path, bytes).ok()?;
        Some((title, path))
    }

    /// "Guardar PDF" (SongbookPro "Print or save this song as a pdf").
    pub(super) fn save_pdf(&mut self, set: Option<usize>, now: f64) {
        let Some((title, path)) = self.make_pdf(set) else { return };
        let name = format!("{}.pdf", library::safe_file_name(&title));
        self.save_as(path, &name, "application/pdf", now);
    }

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

    /// The song as one PNG picture (to send in a message).
    pub(super) fn save_png(&mut self, now: f64) {
        let Some((title, pdf)) = self.make_pdf(None) else { return };
        let name = format!("{}.png", library::safe_file_name(&title));
        let png = pdf.with_extension("png");
        if let Err(e) = sheet::pdf_to_png(&pdf, &png, 1240) {
            self.toast(crate::tf!("Não foi possível criar a imagem: {e}"), now);
            return;
        }
        self.save_as(png, &name, "image/png", now);
    }

    /// "Imprimir": the system print screen (Android); on a computer the PDF opens in the
    /// usual PDF program, ready to print. When that fails it is saved instead.
    pub(super) fn print_pdf(&mut self, set: Option<usize>, now: f64) {
        let Some((title, path)) = self.make_pdf(set) else { return };
        if self.shot_mode {
            return self.save_pdf(set, now);
        }
        // on a computer the PDF program may keep the file busy: a new copy each time
        let shown = if cfg!(target_os = "android") {
            path
        } else {
            self.next_token += 1;
            let copy = path.with_file_name(format!("{} ({}).pdf", library::safe_file_name(&title), self.next_token));
            if std::fs::copy(&path, &copy).is_ok() { copy } else { path }
        };
        if !crate::ime::print(&shown.to_string_lossy(), &title) {
            self.save_pdf(set, now);
        } else if cfg!(not(target_os = "android")) {
            self.toast(tr("O PDF abriu noutro programa: imprima a partir daí"), now);
        }
    }

    /// Share text with another app (Android) or copy it (computer).
    pub(super) fn share_text(&mut self, ui: &Ui, subject: &str, text: String, now: f64) {
        if !crate::ime::share_text(subject, &text) {
            ui.ctx().copy_text(text);
            self.toast(tr("Copiado — cole numa mensagem"), now);
        }
    }

    /// Print, PDF and share buttons for the current song (Share panel).
    pub(super) fn share_extras(&mut self, ui: &mut Ui, now: f64) {
        let Some(song) = self.current_song() else { return };
        group_label(ui, tr("PDF, imprimir e enviar"));
        if menu_row(ui, tr("Guardar como PDF"), "").clicked() {
            self.save_pdf(None, now);
        }
        if menu_row(ui, tr("Imprimir"), "").clicked() {
            self.print_pdf(None, now);
        }
        if menu_row(ui, tr("Guardar como imagem (PNG)"), "").clicked() {
            self.save_png(now);
        }
        if menu_row(ui, tr("Enviar letra e acordes (WhatsApp, e-mail…)"), "").clicked() {
            let shift = self.song_transpose(&song);
            let text = if shift != 0 { song::transpose_text(&song.text, shift, self.lib.settings.enharmonic) } else { song.text.clone() };
            let title = song::parse(&song.text).meta.title;
            self.share_text(ui, &title, song::to_chordpro(&text), now);
        }
        if let Some(si) = self.active_set {
            let name = self.lib.sets.get(si).map(|s| s.name.clone()).unwrap_or_default();
            if menu_row(ui, &crate::tf!("PDF do alinhamento \"{name}\""), "").clicked() {
                self.save_pdf(Some(si), now);
            }
            if menu_row(ui, tr("Imprimir o alinhamento"), "").clicked() {
                self.print_pdf(Some(si), now);
            }
        }
    }
}
