//! Projector: the song's lyrics as slides for a TV, projector or second
//! screen (OpenSong "Presenter mode", "Black screen", "Lines per slide",
//! "Connected display"; OnSong "External video"). Any browser on the same
//! WiFi opens the page this device serves; on a computer a second window can
//! be dragged to the projector.

use super::panels::primary_button;
use super::*;
use serde::Serialize;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

pub const PRESENT_PORT: u16 = 48732;

/// One slide: a section name (not shown on the screen) and up to N lyric lines.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Slide {
    pub label: String,
    pub lines: Vec<String>,
    /// Which section it comes from: 1 = first section, 0 = title / lines
    /// before any section (so stage mode can send its section to the screen).
    #[serde(skip)]
    pub sec: usize,
}

/// Slides for a song: a title slide, then each section cut into slides of at most
/// `max_lines` lines (a blank line inside a section also starts a new slide).
pub fn song_slides(text: &str, follow_flow: bool, max_lines: usize) -> Vec<Slide> {
    let mut parsed = song::parse(text);
    if follow_flow {
        if let Some(f) = crate::flow::apply_flow(&parsed) {
            parsed = f;
        }
    }
    let max = max_lines.max(1);
    let mut out = vec![Slide {
        label: tr("Título").into(),
        lines: [parsed.meta.title.clone(), parsed.meta.artist.clone()].into_iter().filter(|s| !s.trim().is_empty()).collect(),
        sec: 0,
    }];
    let mut label = String::new();
    let mut sec = 0;
    let mut cur: Vec<String> = Vec::new();
    let flush = |out: &mut Vec<Slide>, cur: &mut Vec<String>, label: &str, sec: usize| {
        if !cur.is_empty() {
            out.push(Slide { label: label.to_string(), lines: std::mem::take(cur), sec });
        }
    };
    for b in &parsed.blocks {
        match b {
            Block::Section(s) => {
                flush(&mut out, &mut cur, &label, sec);
                label = s.clone();
                sec += 1;
            }
            Block::Blank => flush(&mut out, &mut cur, &label, sec),
            Block::Comment(_) | Block::Tab(_) => {}
            Block::Line(l) => {
                if l.fmt.instruction || l.only_marks() {
                    continue;
                }
                let t: String = l.segs.iter().map(|(_, t)| t.as_str()).collect();
                let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
                // no words, or only how often the chords are played ("x4")
                if crate::formats::only_counts(&t) {
                    continue;
                }
                if cur.len() >= max {
                    flush(&mut out, &mut cur, &label, sec);
                }
                cur.push(t);
            }
        }
    }
    flush(&mut out, &mut cur, &label, sec);
    out
}

/// First slide of section `t` (1 = first section, 0 = lines before any
/// section); a song without sections falls back to its first lyric slide.
pub fn slide_for_section(slides: &[Slide], t: usize) -> Option<usize> {
    let find = |t: usize| slides.iter().enumerate().skip(1).find(|(_, s)| s.sec == t).map(|(i, _)| i);
    find(t).or_else(|| if t <= 1 { find(0) } else { None })
}

/// The slide of `new` with the first line of slide `idx` of `old`: another number of lines
/// per slide does not move the words being sung away.
fn same_place(old: &[Slide], idx: usize, new: &[Slide]) -> usize {
    let line: usize = old.iter().take(idx).skip(1).map(|s| s.lines.len()).sum();
    let mut before = 0;
    if idx == 0 {
        return 0;
    }
    for (i, s) in new.iter().enumerate().skip(1) {
        before += s.lines.len();
        if line < before {
            return i;
        }
    }
    new.len().saturating_sub(1)
}

/// What the projector page shows (sent as JSON).
#[derive(Clone, Serialize, PartialEq, Default)]
pub struct Screen {
    /// "letra", "titulo" or "preto"
    mode: &'static str,
    pub title: String,
    pub lines: Vec<String>,
    v: u64,
}

#[derive(Default)]
pub(crate) struct PresentState {
    pub on: bool,
    shared: Option<Arc<Mutex<String>>>,
    stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub(super) gate: super::nets::Gate,
    song: Option<(u64, u64)>,
    pub slides: Vec<Slide>,
    pub idx: usize,
    /// 0 lyrics, 1 title only, 2 black
    pub mode: usize,
    pub last: Screen,
    pub window: bool,
    pub error: String,
    /// last (song, section) sent by stage mode / a section tap
    followed: Option<(u64, usize)>,
}

const PAGE: &str = r#"<!doctype html><html lang="{lang}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<style>
html,body{margin:0;height:100%;background:#000;color:#fff;font-family:Ubuntu,"Segoe UI",Roboto,Helvetica,Arial,sans-serif;overflow:hidden;cursor:none}
#s{position:absolute;inset:4vh 5vw;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;line-height:1.25;transition:opacity .25s}
#s div{white-space:nowrap}
#s .t{font-weight:bold}
#h{position:fixed;bottom:8px;width:100%;text-align:center;color:#555;font-size:14px}
</style></head><body>
<div id="s"></div><div id="h">{hint}</div>
<script>
var v=-1,s=document.getElementById('s');
document.body.onclick=function(){var e=document.documentElement;(e.requestFullscreen||e.webkitRequestFullscreen||function(){}).call(e);document.getElementById('h').style.display='none'};
function fit(){var f=Math.min(innerHeight/5,innerWidth/10);s.style.fontSize=f+'px';
 while(f>10&&(s.scrollHeight>s.clientHeight+1||Array.prototype.some.call(s.children,function(c){return c.scrollWidth>s.clientWidth+1}))){f*=0.93;s.style.fontSize=f+'px'}}
function show(d){s.innerHTML='';var L=d.mode=='preto'?[]:d.mode=='titulo'?[d.title]:d.lines;
 L.forEach(function(t,i){var e=document.createElement('div');e.textContent=t;if(d.mode=='titulo'||(d.lines.length&&i==0&&d.title==t))e.className='t';s.appendChild(e)});fit()}
function poll(){fetch('/estado',{cache:'no-store'}).then(function(r){return r.json()}).then(function(d){if(d.v!=v){v=d.v;s.style.opacity=0;setTimeout(function(){show(d);s.style.opacity=1},200)}}).catch(function(){}).then(function(){setTimeout(poll,400)})}
onresize=fit;poll();
</script></body></html>"#;

/// The page in the person's language: who reads it is at the television.
fn page() -> String {
    let lang = ["en", "pt", "fr", "es"].get(crate::i18n::language()).unwrap_or(&"en");
    PAGE.replace("{lang}", lang).replace("{title}", tr("Projetor")).replace("{hint}", tr("Toque ou clique para ecrã inteiro"))
}

type Open = Arc<Mutex<Vec<std::net::IpAddr>>>;

/// One connection being answered. Too many, or too many of one device, are not: each holds
/// an open file, and the library needs one to be saved.
struct Visit(Open, std::net::IpAddr);

impl Visit {
    fn begin(open: &Open, ip: std::net::IpAddr) -> Option<Self> {
        let mut all = open.lock().ok()?;
        if all.len() >= 48 || all.iter().filter(|x| **x == ip).count() >= 12 {
            return None;
        }
        all.push(ip);
        Some(Visit(open.clone(), ip))
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        if let Ok(mut all) = self.0.lock() {
            if let Some(i) = all.iter().position(|x| *x == self.1) {
                all.swap_remove(i);
            }
        }
    }
}

fn serve(door: super::nets::Port, page: String, shared: Arc<Mutex<String>>, stop: Arc<std::sync::atomic::AtomicBool>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let listener = door.open(&stop);
        ctx.request_repaint(); // it may have failed
        let Some(listener) = listener else { return };
        let open = Open::default();
        for conn in listener.incoming() {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let Ok(mut c) = conn else {
                std::thread::sleep(super::nets::LOOK); // no more can be open: not at full speed
                continue;
            };
            let Some(visit) = c.peer_addr().ok().and_then(|a| Visit::begin(&open, a.ip())) else { continue };
            let (shared, page) = (shared.clone(), page.clone());
            std::thread::spawn(move || {
                let _visit = visit;
                let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let _ = c.set_write_timeout(Some(std::time::Duration::from_secs(3)));
                let mut buf = [0u8; 2048];
                let n = c.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or("/");
                let (ctype, body) = if path.starts_with("/estado") {
                    ("application/json", shared.lock().map(|s| s.clone()).unwrap_or_default())
                } else {
                    ("text/html; charset=utf-8", page)
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = c.write_all(head.as_bytes());
                let _ = c.write_all(body.as_bytes());
            });
        }
    });
}

fn text_hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Draw a slide (lyrics centred, shrunk to fit) inside `rect`.
fn draw_slide(p: &egui::Painter, rect: Rect, mode: usize, slide: Option<&Slide>, title: &str) {
    p.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
    let lines: Vec<String> = match mode {
        2 => vec![],
        1 => vec![title.to_string()],
        _ => slide.map(|s| s.lines.clone()).unwrap_or_default(),
    };
    if lines.is_empty() {
        return;
    }
    let inner = rect.shrink2(vec2(rect.width() * 0.05, rect.height() * 0.04));
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
    // proportional text is about 0.5 em per character
    let size = (inner.height() / (lines.len() as f32 * 1.25)).min(inner.width() / (longest * 0.5)).min(rect.height() / 5.0).max(6.0);
    let total = size * 1.25 * lines.len() as f32;
    let mut y = inner.center().y - total / 2.0 + size * 0.625;
    for l in &lines {
        p.text(pos2(inner.center().x, y), Align2::CENTER_CENTER, l, FontId::proportional(size), Color32::WHITE);
        y += size * 1.25;
    }
}

impl PalcoApp {
    pub(super) fn present_start(&mut self, ctx: &egui::Context) {
        match super::nets::listen(self.conn.ports.screen) {
            Ok(l) => {
                let shared = Arc::new(Mutex::new(String::from("{\"mode\":\"preto\",\"title\":\"\",\"lines\":[],\"v\":0}")));
                let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
                self.present.gate = l.gate.clone();
                serve(l, page(), shared.clone(), stop.clone(), ctx.clone());
                self.present.shared = Some(shared);
                self.present.stop = Some(stop);
                self.present.on = true;
                self.present.error.clear();
                self.present.song = None;
                // a page left open on the television only draws a number it has not seen
                let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                self.present.last = Screen { v: time.max(self.present.last.v), ..Default::default() };
            }
            Err(e) => self.present.error = e,
        }
    }

    pub(super) fn present_stop(&mut self) {
        if let Some(s) = self.present.stop.take() {
            s.store(true, std::sync::atomic::Ordering::Relaxed);
            // wake the accept loop so it sees the stop flag
            let _ = std::net::TcpStream::connect(("127.0.0.1", self.conn.ports.screen));
        }
        self.present.shared = None;
        self.present.on = false;
    }

    /// OpenSong "Hybrid mode": the section shown in stage mode (or tapped in
    /// the chart) goes to the projector. `block` counts the lines before the
    /// first section as a section when `has_preamble`.
    /// `pre` = stage blocks before the first named section (unnamed stanzas).
    pub(super) fn present_follow_section(&mut self, block: usize, pre: usize) {
        if !self.present.on && !self.present.window {
            return;
        }
        let Some(id) = self.current_song().map(|s| s.id) else { return };
        if self.present.followed == Some((id, block)) {
            return;
        }
        // slides are rebuilt for a new song in present_tick; wait for them
        if self.present.song.map(|k| k.0) != Some(id) {
            return;
        }
        self.present.followed = Some((id, block));
        let found = if block < pre {
            // the block-th stanza before any section name
            let un: Vec<usize> = self.present.slides.iter().enumerate().skip(1).filter(|(_, s)| s.sec == 0).map(|(i, _)| i).collect();
            un.get(block).or(un.last()).copied()
        } else {
            slide_for_section(&self.present.slides, block - pre + 1)
        };
        if let Some(i) = found {
            self.present.idx = i;
            self.present.mode = 0;
        }
    }

    pub(super) fn present_step(&mut self, d: i32) {
        let n = self.present.slides.len();
        if n == 0 {
            return;
        }
        self.present.mode = 0;
        self.present.idx = (self.present.idx as i32 + d).clamp(0, n as i32 - 1) as usize;
    }

    /// The slides of the open song, cut as the person wants them now.
    fn present_cut(&mut self) {
        let lines = self.s().present_lines.max(1);
        let flow = self.s().follow_flow;
        if let Some(song) = self.current_song() {
            let key = (song.id, text_hash(&format!("{lines} {flow} {}", song.text)));
            if self.present.song != Some(key) {
                let same_song = self.present.song.map(|k| k.0) == Some(song.id);
                let new = song_slides(&song.text, flow, lines);
                self.present.idx = if same_song { same_place(&self.present.slides, self.present.idx, &new) } else { 0 };
                self.present.slides = new;
                self.present.song = Some(key);
            }
        }
    }

    /// Keep the slides in step with the open song and publish the screen.
    pub(super) fn present_tick(&mut self, ctx: &egui::Context) {
        if let Some(e) = self.present.gate.trouble().filter(|_| self.present.on) {
            self.present.error = e;
            (self.present.on, self.present.shared, self.present.stop) = (false, None, None);
        }
        if !self.present.on && !self.present.window {
            return;
        }
        self.present_cut();
        let title = self.present.slides.first().and_then(|s| s.lines.first()).cloned().unwrap_or_default();
        // only what is shown leaves this device: anybody on the network can read it
        let mode = self.present.mode.min(2);
        let mut screen = Screen {
            mode: ["letra", "titulo", "preto"][mode],
            title: if mode == 2 { String::new() } else { title },
            lines: self.present.slides.get(self.present.idx).filter(|_| mode == 0).map(|s| s.lines.clone()).unwrap_or_default(),
            v: self.present.last.v,
        };
        if screen != self.present.last {
            screen.v += 1;
            if let Some(sh) = &self.present.shared {
                if let Ok(mut s) = sh.lock() {
                    *s = serde_json::to_string(&screen).unwrap_or_default();
                }
            }
            self.present.last = screen;
        }
        #[cfg(not(target_os = "android"))]
        if self.present.window && !self.shot_mode {
            let (mode, slide, title) = (self.present.mode, self.present.slides.get(self.present.idx).cloned(), self.present.last.title.clone());
            let mut closed = false;
            let mut step = 0;
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("palco-projetor"),
                egui::ViewportBuilder::default().with_title(tr("Palco — projetor")).with_inner_size([960.0, 540.0]),
                |ctx, _| {
                    egui::CentralPanel::default().frame(Frame::NONE.fill(Color32::BLACK)).show(ctx, |ui| {
                        let r = ui.max_rect();
                        draw_slide(ui.painter(), r, mode, slide.as_ref(), &title);
                        let resp = ui.interact(r, Id::new("proj-click"), Sense::click());
                        if resp.double_clicked() {
                            let fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fs));
                        } else if resp.clicked() {
                            step = 1;
                        }
                    });
                    ctx.input(|i| {
                        if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Space) || i.key_pressed(Key::PageDown) {
                            step = 1;
                        }
                        if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp) {
                            step = -1;
                        }
                        if i.key_pressed(Key::Escape) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                        }
                    });
                    if ctx.input(|i| i.viewport().close_requested()) {
                        closed = true;
                    }
                },
            );
            if step != 0 {
                self.present_step(step);
            }
            if closed {
                self.present.window = false;
            }
        }
        #[cfg(target_os = "android")]
        let _ = ctx;
    }

    /// True while the small control under the toolbar is shown.
    pub(super) fn present_bar_visible(&self) -> bool {
        (self.present.on || self.present.window) && !self.present.slides.is_empty() && self.panel.is_none() && !self.songs_open && !self.drawing
    }

    /// Small control under the toolbar while the projector is on.
    pub(super) fn present_bar(&mut self, ctx: &egui::Context) {
        if !self.present_bar_visible() {
            return;
        }
        let screen = safe_rect(ctx);
        let top = screen.top() + if self.full_screen { 6.0 } else { MENUBAR_H + 6.0 };
        let size = vec2(300.0, 36.0);
        let rect = Rect::from_center_size(pos2(screen.center().x, top + size.y / 2.0), size);
        egui::Area::new(Id::new("present_bar")).order(Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(18), RAISED_BG);
            let n = self.present.slides.len();
            let label = match self.present.mode {
                2 => tr("Ecrã preto").to_string(),
                1 => tr("Só o título").to_string(),
                _ => {
                    let l = &self.present.slides[self.present.idx.min(n - 1)].label;
                    format!("{}/{}  {}", self.present.idx + 1, n, if l.is_empty() { "" } else { l.as_str() })
                }
            };
            let mid = Rect::from_min_max(rect.min + vec2(44.0, 0.0), rect.max - vec2(84.0, 0.0));
            p.text(mid.center(), Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::WHITE);
            let btn = |ui: &mut Ui, r: Rect, id: &str| ui.interact(r, Id::new(id), Sense::click()).clicked();
            let prev = Rect::from_min_size(rect.min, vec2(44.0, size.y));
            let next = Rect::from_min_size(pos2(rect.right() - 84.0, rect.top()), vec2(44.0, size.y));
            let black = Rect::from_min_size(pos2(rect.right() - 42.0, rect.top()), vec2(40.0, size.y));
            p.text(prev.center(), Align2::CENTER_CENTER, "‹", FontId::proportional(26.0), Color32::WHITE);
            p.text(next.center(), Align2::CENTER_CENTER, "›", FontId::proportional(26.0), Color32::WHITE);
            let on_black = self.present.mode == 2;
            p.rect_filled(Rect::from_center_size(black.center(), vec2(18.0, 14.0)), CornerRadius::same(2), if on_black { APP_COLOR } else { Color32::BLACK });
            p.rect_stroke(Rect::from_center_size(black.center(), vec2(18.0, 14.0)), CornerRadius::same(2), Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Middle);
            if btn(ui, prev, "pb-prev") {
                self.present_step(-1);
            }
            if btn(ui, next, "pb-next") {
                self.present_step(1);
            }
            if btn(ui, black, "pb-black") {
                self.present.mode = if on_black { 0 } else { 2 };
            }
        });
    }

    pub(super) fn present_panel(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        ui.label(
            RichText::new(tr("Mostra só a letra, em slides, num televisor, projetor ou computador. Abra o endereço abaixo no navegador desse aparelho (na mesma rede WiFi)."))
                .color(DARK_LABEL),
        );
        if !self.present.on {
            if primary_button(ui, tr("Ligar o projetor"), APP_COLOR) {
                self.present_start(ui.ctx());
            }
        } else {
            let ip = super::connect::local_ip().unwrap_or_else(|| tr("sem rede").into());
            card(ui, |ui| {
                ui.label(RichText::new(format!("http://{ip}:{}", self.conn.ports.screen)).size(22.0).strong().color(APP_COLOR));
                ui.label(RichText::new(tr("No outro aparelho: abrir o navegador, escrever este endereço e tocar no ecrã para ecrã inteiro.")).size(12.0).color(DARK_LABEL));
            });
            if primary_button(ui, tr("Desligar o projetor"), SECONDARY) {
                self.present_stop();
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            toggle_row(ui, tr("Janela de projeção neste computador"), &mut self.present.window);
            ui.label(RichText::new(tr("Arraste a janela para o ecrã do projetor; duplo clique = ecrã inteiro; clique ou → = slide seguinte.")).size(12.0).color(DARK_LABEL));
        }
        if !self.present.error.is_empty() {
            ui.label(RichText::new(&self.present.error).color(Color32::from_rgb(0xE0, 0x60, 0x60)));
        }
        group_label(ui, tr("O que se vê"));
        segmented(ui, &[tr("Letra"), tr("Só o título"), tr("Ecrã preto")], &mut self.present.mode, w);
        group_label(ui, tr("Linhas por slide"));
        let opts = [2usize, 3, 4, 6, 8];
        let mut li = opts.iter().position(|x| *x == self.s().present_lines).unwrap_or(2);
        segmented(ui, &["2", "3", "4", "6", "8"], &mut li, w);
        if opts[li] != self.lib.settings.present_lines {
            self.lib.settings.present_lines = opts[li];
            self.dirty = true;
        }
        // preview (16:9) and the slide list
        self.present_cut();
        let title = self.present.slides.first().and_then(|s| s.lines.first()).cloned().unwrap_or_default();
        let pw = w.min(420.0);
        let (r, _) = ui.allocate_exact_size(vec2(pw, pw * 9.0 / 16.0), Sense::hover());
        draw_slide(ui.painter(), r, self.present.mode, self.present.slides.get(self.present.idx), &title);
        ui.horizontal(|ui| {
            if ui.button(tr("‹ Anterior")).clicked() {
                self.present_step(-1);
            }
            if ui.button(tr("Seguinte ›")).clicked() {
                self.present_step(1);
            }
        });
        group_label(ui, tr("Slides desta música"));
        let mut pick = None;
        for (i, s) in self.present.slides.iter().enumerate() {
            let first = s.lines.first().cloned().unwrap_or_default();
            let label = if s.label.is_empty() { first.clone() } else { format!("{} — {}", s.label, first) };
            let resp = menu_row(ui, &label, if i == self.present.idx { tr("no ecrã") } else { "" });
            if resp.clicked() {
                pick = Some(i);
            }
        }
        if let Some(i) = pick {
            self.present.idx = i;
            self.present.mode = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides_follow_sections_and_line_limit() {
        let text = "Canção\nBanda\n\nVerso 1:\n[G]Um [D]dois\nTrês\nQuatro\nCinco\nSeis\n\nRefrão:\n[C] x2 [G]\n[C]Lá lá\n";
        let s = song_slides(text, false, 4);
        assert_eq!(s[0].lines, vec!["Canção", "Banda"]);
        assert_eq!(s[1].label, "Verso 1");
        assert_eq!(s[1].lines, vec!["Um dois", "Três", "Quatro", "Cinco"]);
        assert_eq!(s[2].lines, vec!["Seis"]);
        assert_eq!(s[3].label, "Refrão");
        assert_eq!(s[3].lines, vec!["Lá lá"]);
        // hybrid: the second section starts at slide 3, the first at slide 1
        assert_eq!((s[1].sec, s[2].sec, s[3].sec), (1, 1, 2));
        assert_eq!(slide_for_section(&s, 2), Some(3));
        assert_eq!(slide_for_section(&s, 1), Some(1));
        assert_eq!(slide_for_section(&s, 9), None);
        // no sections: the whole song is "section 1"
        let plain = song_slides("Só\n\nUma linha\n", false, 4);
        assert_eq!(slide_for_section(&plain, 1), Some(1));
    }

    #[test]
    fn projector_page_serves_state() {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let shared = Arc::new(Mutex::new("{\"v\":7}".to_string()));
        serve(nets::Port::of(l), page(), shared, Default::default(), Default::default());
        let get = |p: &str| {
            let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            c.write_all(format!("GET {p} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
            let mut s = String::new();
            c.read_to_string(&mut s).unwrap();
            s
        };
        assert!(get("/").contains("/estado"));
        assert!(get("/estado").ends_with("{\"v\":7}"));
        // idle visitors of one device do not take every file the app may open
        let idle: Vec<_> = (0..40).map(|_| std::net::TcpStream::connect(("127.0.0.1", port)).unwrap()).collect();
        let shut = |mut c: &std::net::TcpStream| {
            let _ = c.set_read_timeout(Some(std::time::Duration::from_millis(500)));
            !matches!(c.read(&mut [0; 1]), Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
        };
        assert!(idle[20..].iter().all(shut));
        drop(idle);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(get("/estado").ends_with("{\"v\":7}"), "the television is answered again");
    }
}
