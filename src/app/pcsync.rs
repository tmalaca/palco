//! Computer and tablet: the same library on both, kept in step over the
//! WiFi (the computer answers, the tablet asks), and one device controlling
//! what the other shows (the band link in `connect.rs`).

use super::panels::primary_button;
use super::*;
use crate::sync::{self, Hello, Reply};
use std::net::{TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

const VERSION: u32 = 1;

/// A tablet asking to sync, and where the answer goes.
pub(crate) struct Request {
    hello: Hello,
    answer: Sender<(Reply, Vec<(String, PathBuf)>)>,
}

#[derive(Default)]
pub(crate) struct SyncState {
    started: bool,
    server_stop: Option<Arc<AtomicBool>>,
    requests: Option<Receiver<Request>>,
    server_error: String,
    client: Option<Receiver<Result<Reply, String>>>,
    client_addr: String,
    pub status: String,
    pub addr_text: String,
    pub pin_text: String,
}

/// Name shown to the other devices.
fn device_name(lib: &Library) -> String {
    let n = lib.settings.band_name.trim();
    if !n.is_empty() {
        return n.to_string();
    }
    if cfg!(any(target_os = "android", target_os = "ios")) { tr("Tablet").to_string() } else { tr("Computador").to_string() }
}

fn new_pin() -> String {
    let n = u64::from_str_radix(&sync::new_uid()[..8], 16).unwrap_or(1234);
    format!("{:04}", n % 10_000)
}

/// Computer: answer tablets and announce itself every 2 s.
fn start_server(name: String, ctx: egui::Context, stop: Arc<AtomicBool>, files_dir: PathBuf) -> Result<Receiver<Request>, String> {
    let port = sync::SYNC_PORT;
    let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| crate::tf!("porta {port} ocupada: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (tx, rx) = channel();
    let s1 = stop.clone();
    std::thread::spawn(move || {
        while !s1.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((sock, _)) => {
                    let (tx, ctx, dir) = (tx.clone(), ctx.clone(), files_dir.clone());
                    std::thread::spawn(move || {
                        let _ = serve_one(sock, tx, ctx, dir);
                    });
                }
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    });
    std::thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return };
        let _ = sock.set_broadcast(true);
        let msg = format!("{} {port} {name}", sync::BEACON);
        while !stop.load(Ordering::Relaxed) {
            let _ = sock.send_to(msg.as_bytes(), ("255.255.255.255", super::connect::BEACON_PORT));
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    Ok(rx)
}

/// One tablet's visit: its library in, the merged one out, then the files.
fn serve_one(mut sock: TcpStream, tx: Sender<Request>, ctx: egui::Context, dir: PathBuf) -> std::io::Result<()> {
    sock.set_nonblocking(false)?;
    sock.set_read_timeout(Some(Duration::from_secs(120)))?;
    let hello: Hello = sync::read_msg(&mut sock)?;
    let (atx, arx) = channel();
    tx.send(Request { hello, answer: atx }).map_err(std::io::Error::other)?;
    ctx.request_repaint();
    let (reply, files) = arx.recv_timeout(Duration::from_secs(60)).map_err(std::io::Error::other)?;
    sync::send_msg(&mut sock, &reply)?;
    if reply.ok {
        sync::send_files(&mut sock, &files)?;
        sync::read_files(&mut sock, &dir, &reply.need)?;
    }
    Ok(())
}

/// Tablet: send the library, take the merged one and the missing files.
fn start_client(addr: String, hello: Hello, files: HashMap<String, PathBuf>, dir: PathBuf, ctx: egui::Context) -> Receiver<Result<Reply, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let run = || -> Result<Reply, String> {
            let target = if addr.contains(':') { addr.clone() } else { format!("{addr}:{}", sync::SYNC_PORT) };
            let a = target.to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or_else(|| tr("endereço inválido").to_string())?;
            let mut s = TcpStream::connect_timeout(&a, Duration::from_secs(5)).map_err(|_| crate::tf!("não foi possível ligar a {target}"))?;
            s.set_read_timeout(Some(Duration::from_secs(180))).map_err(|e| e.to_string())?;
            let _ = s.set_nodelay(true);
            sync::send_msg(&mut s, &hello).map_err(|e| e.to_string())?;
            let reply: Reply = sync::read_msg(&mut s).map_err(|e| e.to_string())?;
            if !reply.ok {
                return Err(reply.error);
            }
            sync::read_files(&mut s, &dir, &reply.sending).map_err(|e| e.to_string())?;
            let send: Vec<(String, PathBuf)> = reply.need.iter().map(|n| (n.clone(), files.get(n).cloned().unwrap_or_default())).collect();
            sync::send_files(&mut s, &send).map_err(|e| e.to_string())?;
            Ok(reply)
        };
        let _ = tx.send(run());
        ctx.request_repaint();
    });
    rx
}

use std::collections::HashMap;

impl PalcoApp {
    fn sync_files_dir(&self) -> PathBuf {
        self.files_dir.clone().unwrap_or_else(|| std::env::temp_dir().join("palco-anexos"))
    }

    /// Every frame: start the server once, answer tablets, finish a sync.
    pub(super) fn pcsync_tick(&mut self, ctx: &egui::Context, now: f64) {
        if !self.sync.started {
            self.sync.started = true;
            sync::ensure_uids(&mut self.lib);
            if self.shot_mode {
                return;
            }
            let s = &mut self.lib.settings;
            if s.sync_device.is_empty() {
                s.sync_device = sync::new_uid();
            }
            if s.sync_pin.is_empty() {
                s.sync_pin = new_pin();
            }
            self.dirty = true;
            if self.lib.settings.sync_serve {
                self.sync_serve_start(ctx);
            }
            if self.lib.settings.sync_auto && !self.lib.settings.sync_last.is_empty() {
                let (a, p) = (self.lib.settings.sync_last.clone(), self.lib.settings.sync_last_pin.clone());
                self.sync_now(ctx, a, p);
            }
        }
        let mut reqs = Vec::new();
        if let Some(rx) = &self.sync.requests {
            while let Ok(r) = rx.try_recv() {
                reqs.push(r);
            }
        }
        for r in reqs {
            let answer = self.sync_answer(r.hello, now);
            let _ = r.answer.send(answer);
        }
        let done = match &self.sync.client {
            Some(rx) => match rx.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(tr("a ligação caiu").to_string())),
            },
            None => None,
        };
        if let Some(r) = done {
            self.sync.client = None;
            self.sync_finished(r, now);
        }
        if self.sync.client.is_some() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
    }

    fn sync_serve_start(&mut self, ctx: &egui::Context) {
        if self.sync.server_stop.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        match start_server(device_name(&self.lib), ctx.clone(), stop.clone(), self.sync_files_dir()) {
            Ok(rx) => {
                self.sync.requests = Some(rx);
                self.sync.server_stop = Some(stop);
                self.sync.server_error.clear();
            }
            Err(e) => self.sync.server_error = e,
        }
    }

    fn sync_serve_stop(&mut self) {
        if let Some(s) = self.sync.server_stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        self.sync.requests = None;
    }

    /// Computer side: merge a tablet's library with this one.
    fn sync_answer(&mut self, h: Hello, now: f64) -> (Reply, Vec<(String, PathBuf)>) {
        let name = device_name(&self.lib);
        let refuse = |error: &str| (Reply { ok: false, error: error.to_string(), name: name.clone(), ..Default::default() }, Vec::new());
        if h.version != VERSION {
            return refuse(tr("as duas apps têm versões diferentes; atualize as duas"));
        }
        if h.pin.trim() != self.lib.settings.sync_pin {
            return refuse(tr("código errado"));
        }
        let base = self.lib.sync_bases.get(&h.device).cloned().unwrap_or_default();
        let (merged, new_base, summary) = sync::merge(&sync::to_wire(&self.lib), &h.lib, &base);
        let mine = sync::local_files(&self.lib);
        let theirs: std::collections::HashSet<String> = h.have_files.iter().cloned().collect();
        let mut sending = Vec::new();
        let mut need = Vec::new();
        for f in sync::files_of(&merged) {
            match (mine.get(&f), theirs.contains(&f)) {
                (Some(p), false) => sending.push((f, p.clone())),
                (None, true) => need.push(f),
                _ => {}
            }
        }
        let dir = self.sync_files_dir();
        let _ = std::fs::create_dir_all(&dir);
        self.apply_synced(&merged, &dir, now);
        self.lib.sync_bases.insert(h.device.clone(), new_base);
        let who = if h.name.is_empty() { tr("o tablet").to_string() } else { h.name.clone() };
        let when = library::format_date_time(library::unix_now());
        self.sync.status = crate::tf!("Sincronizado com {who} — {when}");
        self.toast(self.sync.status.clone(), now);
        let reply = Reply { ok: true, error: String::new(), lib: merged, need, sending: sending.iter().map(|f| f.0.clone()).collect(), summary, name };
        (reply, sending)
    }

    /// Put a merged library in place and keep the screen sensible.
    pub(super) fn apply_synced(&mut self, merged: &sync::WireLib, dir: &std::path::Path, now: f64) {
        let set_name = self.active_set.and_then(|i| self.lib.sets.get(i)).map(|s| s.name.clone());
        sync::apply(&mut self.lib, merged, dir);
        self.active_set = set_name.and_then(|n| self.lib.sets.iter().position(|s| s.name == n));
        if self.active_set.is_none() {
            self.paused_set = None;
        }
        if let Some(id) = self.current {
            if self.lib.song(id).is_none() {
                self.current = None;
                if let Some(first) = self.lib.songs.first().map(|s| s.id) {
                    self.open_song(first, now);
                }
            }
        }
        self.dirty = true;
    }

    /// Tablet side: ask the computer at `addr` to sync.
    pub(super) fn sync_now(&mut self, ctx: &egui::Context, addr: String, pin: String) {
        if self.sync.client.is_some() {
            return;
        }
        let files = sync::local_files(&self.lib);
        let hello = Hello {
            version: VERSION,
            device: self.lib.settings.sync_device.clone(),
            name: device_name(&self.lib),
            pin: pin.trim().to_string(),
            lib: sync::to_wire(&self.lib),
            have_files: files.keys().cloned().collect(),
        };
        self.sync.client_addr = addr.clone();
        self.sync.pin_text = pin;
        self.sync.status = crate::tf!("A sincronizar com {addr}…");
        self.sync.client = Some(start_client(addr, hello, files, self.sync_files_dir(), ctx.clone()));
    }

    fn sync_finished(&mut self, r: Result<Reply, String>, now: f64) {
        match r {
            Err(e) => {
                self.sync.status = crate::tf!("Não sincronizou: {e}");
                self.toast(self.sync.status.clone(), now);
            }
            Ok(reply) => {
                let dir = self.sync_files_dir();
                self.apply_synced(&reply.lib, &dir, now);
                self.lib.settings.sync_last = self.sync.client_addr.clone();
                self.lib.settings.sync_last_pin = self.sync.pin_text.trim().to_string();
                let s = &reply.summary;
                let (got, sent, gone, both) = (s.to_tablet, s.to_computer, s.deleted, s.both_changed);
                let who = reply.name;
                self.sync.status = crate::tf!("Sincronizado com {who}: {got} recebida(s), {sent} enviada(s), {gone} apagada(s), {both} alterada(s) nos dois lados");
                self.toast(self.sync.status.clone(), now);
            }
        }
    }

    pub(super) fn sync_panel(&mut self, ui: &mut Ui, now: f64) {
        let ctx = ui.ctx().clone();
        ui.label(RichText::new(tr("O computador e o tablet ficam com as mesmas músicas, alinhamentos e anexos, pela rede WiFi (sem nuvem). O que muda de um lado passa para o outro; o que se apaga vai para a reciclagem.")).color(DARK_LABEL));
        let hint = if cfg!(any(target_os = "android", target_os = "ios")) { tr("Tablet") } else { tr("Computador") };
        ui.horizontal(|ui| {
            ui.label(tr("Nome deste aparelho"));
            if ui.add(egui::TextEdit::singleline(&mut self.lib.settings.band_name).hint_text(hint).desired_width(160.0)).changed() {
                self.dirty = true;
            }
        });
        let ip = super::connect::local_ip().unwrap_or_else(|| tr("sem rede").into());

        group_label(ui, tr("Este aparelho recebe os outros"));
        let mut serve = self.lib.settings.sync_serve;
        if ui.checkbox(&mut serve, tr("Deixar os outros aparelhos sincronizar com este (use no computador)")).changed() {
            self.lib.settings.sync_serve = serve;
            self.dirty = true;
            if serve {
                self.sync_serve_start(&ctx);
            } else {
                self.sync_serve_stop();
            }
        }
        if self.sync.server_stop.is_some() {
            let pin = self.lib.settings.sync_pin.clone();
            card(ui, |ui| {
                ui.label(RichText::new(crate::tf!("Código: {pin}")).size(26.0).strong().color(APP_COLOR));
                ui.label(crate::tf!("Endereço: {ip}"));
                ui.label(RichText::new(tr("No tablet: Utilitários ▸ Computador e tablet, escolha este aparelho e escreva o código.")).size(12.0).color(DARK_LABEL));
            });
            if ui.small_button(tr("Mudar o código")).clicked() {
                self.lib.settings.sync_pin = new_pin();
                self.dirty = true;
            }
        }
        if !self.sync.server_error.is_empty() {
            ui.label(RichText::new(&self.sync.server_error).color(Color32::from_rgb(220, 90, 80)));
        }

        group_label(ui, tr("Sincronizar com um computador"));
        self.listen_for_devices();
        let mine = local_ip().unwrap_or_default();
        let found: Vec<(String, String, f64)> = self.conn.sync_servers.lock().map(|l| l.clone()).unwrap_or_default();
        let found: Vec<_> = found.into_iter().filter(|(_, a, _)| self.sync.server_stop.is_none() || !a.starts_with(&format!("{mine}:"))).collect();
        let busy = self.sync.client.is_some();
        ui.horizontal(|ui| {
            ui.label(tr("Código do computador"));
            ui.add(egui::TextEdit::singleline(&mut self.sync.pin_text).hint_text("0000").desired_width(70.0));
        });
        if self.sync.pin_text.is_empty() && !self.lib.settings.sync_last_pin.is_empty() {
            self.sync.pin_text = self.lib.settings.sync_last_pin.clone();
        }
        let mut pick = None;
        ui.add_enabled_ui(!busy, |ui| {
            for (name, addr, _) in &found {
                if menu_row(ui, &format!("{name}  ({addr})"), tr("Sincronizar")).clicked() {
                    pick = Some(addr.clone());
                }
            }
            if found.is_empty() {
                ui.label(RichText::new(tr("À procura de computadores na rede… (no computador, abra este ecrã ou deixe a opção de cima ligada)")).size(12.0).color(DARK_LABEL));
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.sync.addr_text).hint_text(tr("ou o endereço (ex.: 192.168.1.20)")).desired_width(240.0));
                if ui.button(tr("Sincronizar")).clicked() && !self.sync.addr_text.trim().is_empty() {
                    pick = Some(self.sync.addr_text.trim().to_string());
                }
            });
            let last = self.lib.settings.sync_last.clone();
            if !last.is_empty() && primary_button(ui, &crate::tf!("Sincronizar agora ({last})"), APP_COLOR) {
                pick = Some(last);
            }
        });
        if let Some(addr) = pick {
            let pin = self.sync.pin_text.clone();
            self.sync_now(&ctx, addr, pin);
        }
        if ui.checkbox(&mut self.lib.settings.sync_auto, tr("Sincronizar ao abrir a app")).changed() {
            self.dirty = true;
        }
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&self.sync.status);
            });
        } else if !self.sync.status.is_empty() {
            ui.label(&self.sync.status);
        }

        group_label(ui, tr("Controlar"));
        ui.label(RichText::new(tr("Um aparelho manda e o outro mostra a mesma música, página e posição — por exemplo, mudar de música no computador e o tablet acompanha.")).size(12.0).color(DARK_LABEL));
        match self.conn.role {
            0 => {
                if primary_button(ui, tr("Controlar os outros a partir deste"), APP_COLOR) {
                    self.band_lead(now);
                }
                self.listen_for_devices();
                let leaders = self.conn.leaders.lock().map(|l| l.clone()).unwrap_or_default();
                for (name, addr, _) in leaders {
                    if menu_row(ui, &format!("{name}  ({addr})"), tr("Seguir")).clicked() {
                        self.band_follow(addr);
                    }
                }
            }
            1 => {
                let n = self.conn.followers;
                ui.label(RichText::new(crate::tf!("Este aparelho manda — {n} a seguir")).strong().color(APP_COLOR));
                if primary_button(ui, tr("Parar de controlar"), SECONDARY) {
                    self.band_stop();
                }
            }
            _ => {
                ui.label(RichText::new(&self.conn.status).strong().color(APP_COLOR));
                if primary_button(ui, tr("Deixar de seguir"), SECONDARY) {
                    self.band_stop();
                }
            }
        }
        ui.label(RichText::new(crate::tf!("Este aparelho: {ip}")).size(12.0).color(DARK_LABEL));
    }
}

use super::connect::local_ip;

#[cfg(test)]
mod tests {
    use super::*;

    /// A tablet and a computer over a real socket: songs and a file each way.
    #[test]
    fn tablet_and_computer_sync_over_the_network() {
        let root = std::env::temp_dir().join(format!("palco-pcsync-{}", sync::new_uid()));
        let (pc_dir, tab_dir) = (root.join("pc"), root.join("tab"));
        std::fs::create_dir_all(&pc_dir).unwrap();
        std::fs::create_dir_all(&tab_dir).unwrap();
        std::fs::write(pc_dir.join("pc.pdf"), b"from pc").unwrap();
        std::fs::write(tab_dir.join("tab.mp3"), b"from tablet").unwrap();
        let attach = |l: &mut Library, id: u64, path: PathBuf| {
            l.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "f".into(), path: path.to_string_lossy().into_owned(), kind: crate::sheet::kind_of(&path) });
        };
        let mut pc = Library::default();
        let a = pc.add_song("A\nfrom the computer".into());
        attach(&mut pc, a, pc_dir.join("pc.pdf"));
        let mut tab = Library::default();
        let b = tab.add_song("B\nfrom the tablet".into());
        attach(&mut tab, b, tab_dir.join("tab.mp3"));

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let (tx, rx) = channel();
        let ctx = egui::Context::default();
        let (c2, d2) = (ctx.clone(), pc_dir.clone());
        let server = std::thread::spawn(move || {
            let (sock, _) = listener.accept().unwrap();
            serve_one(sock, tx, c2, d2).unwrap();
        });
        let files = sync::local_files(&tab);
        let hello = Hello { version: VERSION, device: "t1".into(), name: "Tablet".into(), pin: "1234".into(), lib: sync::to_wire(&tab), have_files: files.keys().cloned().collect() };
        let done = start_client(addr, hello, files, tab_dir.clone(), ctx);
        // the computer's side of sync_answer
        let req: Request = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let (merged, _, summary) = sync::merge(&sync::to_wire(&pc), &req.hello.lib, &Default::default());
        let mine = sync::local_files(&pc);
        let sending: Vec<(String, PathBuf)> = mine.iter().filter(|(n, _)| !req.hello.have_files.contains(n)).map(|(n, p)| (n.clone(), p.clone())).collect();
        let need: Vec<String> = req.hello.have_files.iter().filter(|n| !mine.contains_key(*n)).cloned().collect();
        sync::apply(&mut pc, &merged, &pc_dir);
        let reply = Reply { ok: true, lib: merged, need, sending: sending.iter().map(|s| s.0.clone()).collect(), summary, ..Default::default() };
        req.answer.send((reply, sending)).unwrap();
        let got = done.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
        server.join().unwrap();
        sync::apply(&mut tab, &got.lib, &tab_dir);
        assert_eq!(pc.songs.len(), 2);
        assert_eq!(tab.songs.len(), 2);
        assert_eq!(std::fs::read(tab_dir.join("pc.pdf")).unwrap(), b"from pc");
        assert_eq!(std::fs::read(pc_dir.join("tab.mp3")).unwrap(), b"from tablet");
        let b_on_pc = pc.songs.iter().find(|s| s.text.starts_with('B')).unwrap();
        assert_eq!(b_on_pc.files[0].path, pc_dir.join("tab.mp3").to_string_lossy());
        let _ = std::fs::remove_dir_all(&root);
    }
}
