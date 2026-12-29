//! Computer and tablet: the same library on both, kept in step over the Wi-Fi (the
//! computer answers, the tablet asks), and one device controlling what the other shows
//! (the band link in `connect.rs`). What is sent and how it is joined: `crate::lan`.

use super::connect::{local_ip, BEACON_PORT};
use super::nets::{self, device_label};
use super::panels::primary_button;
use super::*;
use crate::lan::{self, Base, Door, Hello, Reply};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Files = HashMap<String, PathBuf>;

/// How a visit ended, and the files that arrived.
type Answer = (Result<(String, Reply), String>, Vec<String>);

/// Who comes in has this long to give the code, or the others wait for nothing.
const KNOCK: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });

/// A connection that ends if the code is not there in time, however slowly it comes.
struct Visitor<'a> {
    sock: TcpStream,
    until: &'a std::cell::Cell<Option<Instant>>,
}

impl Read for Visitor<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if self.until.get().is_some_and(|t| Instant::now() > t) {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.sock.read(b)
    }
}

impl Write for Visitor<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.sock.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.sock.flush()
    }
}

/// A tablet that gave the right code, and where the answer goes.
pub(crate) struct Request {
    code: String,
    hello: Hello,
    answer: Sender<(Reply, Files)>,
}

/// The computer while it answers: dropped, it stops.
pub(super) struct Server {
    code: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
    wrong: Arc<AtomicU32>,
    requests: Receiver<Request>,
    /// who is being answered now
    pub(super) line: Arc<Mutex<Option<TcpStream>>>,
    /// a tablet's files have just arrived
    files_in: Arc<AtomicBool>,
    pub(super) gate: nets::Gate,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(s) = self.line.lock().ok().and_then(|mut l| l.take()) {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// A sync asked by this device: the answer, and what had been sent.
pub(super) struct Visit {
    addr: String,
    sent: Base,
    answer: Receiver<Answer>,
}

#[derive(Default)]
pub(crate) struct SyncState {
    started: bool,
    pub(super) server: Option<Server>,
    pub(super) server_error: String,
    pub(super) visit: Option<Visit>,
    /// files that arrived before the line was cut: here, though no song has them yet
    pub(super) came: HashSet<String>,
    pub status: String,
    pub addr_text: String,
    pub code_text: String,
}

/// Name shown to the other devices.
fn device_name(lib: &Library) -> String {
    let n = lib.settings.band_name.trim();
    if !n.is_empty() {
        return n.to_string();
    }
    if cfg!(any(target_os = "android", target_os = "ios")) { tr("Tablet").to_string() } else { tr("Computador").to_string() }
}

fn new_code() -> String {
    let n = u64::from_str_radix(&crate::sync::new_uid()[..15], 16).unwrap_or(123_456);
    format!("{:06}", n % 1_000_000)
}

/// Computer: answer tablets, one at a time, and announce itself every 2 s.
fn start_server(port: u16, device: String, name: String, code: String, ctx: egui::Context, files_dir: PathBuf) -> Result<Server, String> {
    let door = nets::listen(port)?;
    let gate = door.gate.clone();
    let (tx, requests) = channel();
    let (stop, wrong) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
    let (stopped, tries) = (stop.clone(), wrong.clone());
    let code = Arc::new(Mutex::new(code));
    let right = code.clone();
    let files_in = Arc::new(AtomicBool::new(false));
    let arrived = files_in.clone();
    let line = Arc::new(Mutex::new(None));
    let talking = line.clone();
    std::thread::spawn(move || {
        let listener = door.open(&stopped).filter(|l| l.set_nonblocking(true).is_ok());
        ctx.request_repaint(); // it may have failed
        let Some(listener) = listener else { return };
        while !stopped.load(Ordering::Relaxed) && tries.load(Ordering::Relaxed) < lan::MAX_WRONG {
            let Ok((sock, _)) = listener.accept() else {
                std::thread::sleep(nets::LOOK);
                continue;
            };
            let ready = sock.set_nonblocking(false).and_then(|_| sock.set_read_timeout(Some(KNOCK))).and_then(|_| sock.set_write_timeout(Some(Duration::from_secs(20))));
            let Ok(handle) = ready.and_then(|_| sock.try_clone()) else { continue };
            if let Ok(mut l) = talking.lock() {
                *l = sock.try_clone().ok();
            }
            if stopped.load(Ordering::Relaxed) {
                break; // turned off just now
            }
            let until = std::cell::Cell::new(Some(Instant::now() + KNOCK));
            let mut visitor = Visitor { sock, until: &until };
            let given = std::cell::RefCell::new(String::new());
            let ask = |hello: Hello| {
                let (atx, arx) = channel();
                tx.send(Request { code: given.take(), hello, answer: atx }).ok()?;
                ctx.request_repaint();
                arx.recv_timeout(Duration::from_secs(60)).ok()
            };
            let end = lan::serve(&mut visitor, &device, &files_dir, |c| {
                given.replace(c.into());
                let fits = right.lock().is_ok_and(|code| c == *code);
                if fits {
                    until.set(None);
                    let _ = handle.set_read_timeout(Some(Duration::from_secs(20)));
                }
                fits
            }, ask);
            if let Ok(mut l) = talking.lock() {
                *l = None;
            }
            match end {
                Ok(Door::WrongCode) => {
                    tries.fetch_add(1, Ordering::Relaxed);
                    ctx.request_repaint();
                }
                Ok(Door::Open(_)) => {
                    tries.store(0, Ordering::Relaxed);
                    arrived.store(true, Ordering::Relaxed);
                    ctx.request_repaint();
                }
                Ok(Door::OtherVersion) => {}
                Err(e) => eprintln!("sync: {e}"),
            }
        }
    });
    let stopped = stop.clone();
    std::thread::spawn(move || {
        let msg = format!("{} {port} {name}", lan::BEACON);
        while !stopped.load(Ordering::Relaxed) {
            nets::announce(&msg, BEACON_PORT);
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    Ok(Server { code, stop, wrong, requests, line, files_in, gate })
}

/// What went wrong on the way, in the person's words.
fn line_error(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        UnexpectedEof | ConnectionReset | ConnectionAborted | BrokenPipe | NotConnected | TimedOut | WouldBlock => tr("a ligação caiu").into(),
        _ => e.to_string(),
    }
}

/// The names of what is in a folder.
fn listing(dir: &Path) -> HashSet<String> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).collect()
}

/// Tablet: send the library, take the joined one and the missing files. Also says which files
/// arrived, however it ended.
fn start_client(target: String, code: String, hello: Hello, bases: BTreeMap<String, Base>, files: Files, dir: PathBuf, ctx: egui::Context) -> Receiver<Answer> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let run = || -> Result<(String, Reply), String> {
            let mut s = nets::call(&target, Duration::from_secs(5)).map_err(|_| crate::tf!("não foi possível ligar a {target}"))?;
            s.set_read_timeout(Some(Duration::from_secs(90))).map_err(|e| e.to_string())?;
            s.set_write_timeout(Some(Duration::from_secs(90))).map_err(|e| e.to_string())?;
            let _ = s.set_nodelay(true);
            lan::visit(&mut s, &code, hello, &bases, &files, &dir).map_err(|e| match e {
                Ok(Door::OtherVersion) => tr("as duas apps têm versões diferentes; atualize as duas").into(),
                Ok(_) => tr("código errado").into(),
                Err(e) => line_error(&e),
            })
        };
        let before = listing(&dir);
        let r = run();
        let came = listing(&dir).difference(&before).cloned().collect();
        let _ = tx.send((r, came));
        ctx.request_repaint();
    });
    rx
}

impl PalcoApp {
    /// Every frame: start answering if the person asked for it, answer tablets, finish a sync.
    pub(super) fn pcsync_tick(&mut self, ctx: &egui::Context, now: f64) {
        if !self.sync.started {
            self.sync.started = true;
            if !self.shot_mode && self.lib.settings.lan_serve {
                self.sync_serve_start(ctx);
            }
        }
        if self.sync.server.as_ref().is_some_and(|s| s.files_in.swap(false, Ordering::Relaxed)) {
            self.sheet.forget();
        }
        if let Some(e) = self.sync.server.as_ref().and_then(|s| s.gate.trouble()) {
            self.sync.server = None;
            self.sync.server_error = e;
        }
        let asked: Vec<Request> = self.sync.server.iter().flat_map(|s| s.requests.try_iter()).collect();
        // whoever came in with a code changed meanwhile has to ask again
        for r in asked {
            if r.code != self.lib.settings.lan_code {
                continue;
            }
            match self.sync_answer(r.hello, now) {
                Ok(answer) => drop(r.answer.send(answer)),
                Err(e) => self.sync_failed(e, now),
            }
        }
        if self.sync.server.as_ref().is_some_and(|s| s.wrong.load(Ordering::Relaxed) >= lan::MAX_WRONG) {
            // somebody is guessing: a new code, and the person turns it on again
            self.sync.server = None;
            self.lib.settings.lan_serve = false;
            self.lib.settings.lan_code = new_code();
            self.dirty = true;
            self.sync.server_error = tr("Demasiados códigos errados: a sincronização foi desligada e o código mudou.").into();
            self.toast(self.sync.server_error.clone(), now);
        }
        let done = self.sync.visit.as_ref().and_then(|v| match v.answer.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some((Err(tr("a ligação caiu").to_string()), Vec::new())),
        });
        if let (Some((r, came)), Some(v)) = (done, self.sync.visit.as_ref().map(|v| (v.addr.clone(), v.sent.clone()))) {
            self.sync.visit = None;
            self.sync.came.extend(came);
            match r.and_then(|(device, reply)| self.sync_finish(device, reply, &v.0, &v.1, now)) {
                Ok(()) => {}
                Err(e) => self.sync_failed(e, now),
            }
        }
        if self.sync.visit.is_some() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
    }

    fn sync_failed(&mut self, e: String, now: f64) {
        self.sync.status = crate::tf!("Não sincronizou: {e}");
        self.toast(self.sync.status.clone(), now);
    }

    /// This device's permanent code, made the first time it is needed.
    fn lan_device(&mut self) -> String {
        if self.lib.settings.lan_device.is_empty() {
            self.lib.settings.lan_device = crate::sync::new_uid();
            self.dirty = true;
        }
        self.lib.settings.lan_device.clone()
    }

    /// Why nothing may be joined with another library: the other version of a conflict goes to
    /// the Trash, and here that is never saved.
    pub(super) fn no_sync(&self) -> Option<String> {
        self.look_only.then(|| tr("Nada do que fizer agora é guardado, por isso também não se sincroniza.").into())
    }

    #[cfg(test)]
    pub(super) fn syncing_devices(&self) -> bool {
        self.sync.server.is_some() || self.sync.visit.is_some()
    }

    pub(super) fn sync_serve_start(&mut self, ctx: &egui::Context) {
        if let Some(why) = self.no_sync() {
            self.sync.server_error = why;
            return;
        }
        if self.lib.settings.lan_code.len() != 6 {
            self.lib.settings.lan_code = new_code();
            self.dirty = true;
        }
        let code = self.lib.settings.lan_code.clone();
        self.sync.server_error.clear();
        let device = self.lan_device();
        self.sync.server = match start_server(self.conn.ports.sync, device, device_name(&self.lib), code, ctx.clone(), self.files_dir()) {
            Ok(s) => Some(s),
            Err(e) => {
                self.sync.server_error = e;
                None
            }
        };
    }

    /// Who had the old code has to ask again.
    fn sync_change_code(&mut self) {
        self.lib.settings.lan_code = new_code();
        self.dirty = true;
        if let Some(s) = &self.sync.server {
            s.wrong.store(0, Ordering::Relaxed);
            if let Ok(mut code) = s.code.lock() {
                code.clone_from(&self.lib.settings.lan_code);
            }
        }
    }

    /// Join what another device sent, with a copy kept first if songs change or go. On disk
    /// before anybody is told. `answered`: the computer it came from, and what had been sent.
    fn join_device(&mut self, other: &Library, base: &Base, answered: Option<(String, &Base)>, now: f64) -> Result<crate::sync::Outcome, String> {
        let (mut joined, out, held) = lan::join(&self.lib, other, base, answered.as_ref().map(|a| a.1), &self.files_dir());
        if out.updated + out.removed > 0 {
            self.keep_copy("palco-antes-de-sincronizar.json").map_err(|e| crate::tf!("Nada foi trocado: não consegui guardar antes a biblioteca atual ({e})"))?;
        }
        if let Some((computer, _)) = answered {
            // what the computer holds; what was edited here meanwhile it has not seen
            joined.lan_bases.insert(computer, held);
        }
        self.replace_joined(joined, now);
        self.save_now().map_err(|e| crate::tf!("Não consegui guardar a biblioteca: {e}"))?;
        Ok(out)
    }

    /// Computer side: join a tablet's library with this one.
    fn sync_answer(&mut self, h: Hello, now: f64) -> Result<(Reply, Files), String> {
        self.join_device(&h.lib, &h.base, None, now)?;
        let files = lan::local_files(&self.lib);
        let theirs: HashSet<String> = h.have.into_iter().collect();
        let (sending, need) = lan::plan_files(&lan::file_names(&self.lib), &files, &theirs, h.audio, crate::sync::KEEPS_AUDIO);
        let who = if h.name.is_empty() { tr("o tablet").to_string() } else { h.name.chars().take(40).collect() };
        let when = library::format_date_time(library::unix_now());
        self.sync.status = crate::tf!("Sincronizado com {who} — {when}");
        self.toast(self.sync.status.clone(), now);
        Ok((Reply { name: device_name(&self.lib), lib: lan::outgoing(&self.lib), need, sending }, files))
    }

    /// Tablet side: ask the computer at `addr` to sync.
    pub(super) fn sync_now(&mut self, ctx: &egui::Context, addr: String) {
        if self.sync.visit.is_some() {
            return;
        }
        if let Some(why) = self.no_sync() {
            self.sync.status = why;
            return;
        }
        let files = lan::local_files(&self.lib);
        // what came before a line was cut, too; the rest of the folder is of songs that are gone
        let dir = self.files_dir();
        self.sync.came.retain(|n| dir.join(n).is_file());
        let have = files.keys().chain(&self.sync.came).cloned().collect::<HashSet<_>>().into_iter().collect();
        let hello = Hello { name: device_name(&self.lib), base: Base::default(), lib: lan::outgoing(&self.lib), have, audio: crate::sync::KEEPS_AUDIO };
        self.sync.status = crate::tf!("A sincronizar com {addr}…");
        let answer = start_client(nets::with_port(&addr, self.conn.ports.sync), self.sync.code_text.clone(), hello, self.lib.lan_bases.clone(), files, self.files_dir(), ctx.clone());
        self.sync.visit = Some(Visit { addr, sent: Base::of(&self.lib), answer });
    }

    fn sync_finish(&mut self, computer: String, reply: Reply, addr: &str, sent: &Base, now: f64) -> Result<(), String> {
        let base = self.lib.lan_bases.get(&computer).cloned().unwrap_or_default();
        let o = self.join_device(&reply.lib, &base, Some((computer, sent)), now)?;
        self.sync.came.clear(); // the songs have them now
        // the cable's address changes every time: the Wi-Fi one stays the remembered one
        let cable = self.conn.nets().iter().any(|n| n.usb && n.reaches(addr));
        if !cable || self.lib.settings.lan_last.is_empty() {
            self.lib.settings.lan_last = addr.into();
        }
        self.dirty = true;
        let who: String = reply.name.chars().take(40).collect();
        self.sync.status = crate::tf!("Sincronizado com {who}: {} nova(s), {} atualizada(s), {} apagada(s)", o.added, o.updated, o.removed);
        self.toast(self.sync.status.clone(), now);
        Ok(())
    }

    pub(super) fn sync_panel(&mut self, ui: &mut Ui, now: f64) {
        let ctx = ui.ctx().clone();
        ui.label(RichText::new(tr("O computador e o tablet ficam com as mesmas músicas, alinhamentos e anexos, pela rede WiFi ou pelo cabo USB (sem nuvem). O que muda de um lado passa para o outro; o que se apaga vai para a reciclagem. As gravações de áudio ficam só no computador.")).color(DARK_LABEL));
        ui.label(RichText::new(tr("A ligação não é cifrada: use uma rede Wi-Fi de confiança.")).size(12.0).color(APP_COLOR));
        let hint = if cfg!(any(target_os = "android", target_os = "ios")) { tr("Tablet") } else { tr("Computador") };
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Nome deste aparelho"));
            if ui.add(egui::TextEdit::singleline(&mut self.lib.settings.band_name).hint_text(hint).desired_width(160.0)).changed() {
                self.dirty = true;
            }
        });
        // pictures for the checks show no real address
        let nets = if self.shot_mode { Vec::new() } else { self.conn.nets() };
        // the USB cable has no way out to other networks, so `local_ip` does not see it
        let ip = if self.shot_mode { None } else { local_ip() }.or_else(|| nets.iter().find(|n| n.usb).map(|n| n.ip.to_string())).unwrap_or_else(|| tr("sem rede").into());

        group_label(ui, tr("Este aparelho recebe os outros"));
        let mut serve = self.lib.settings.lan_serve;
        if ui.checkbox(&mut serve, tr("Deixar os outros aparelhos sincronizar com este (use no computador)")).changed() {
            self.lib.settings.lan_serve = serve;
            self.dirty = true;
            self.sync.server = None;
            if serve {
                self.sync_serve_start(&ctx);
            }
        }
        if self.sync.server.is_some() {
            let code = self.lib.settings.lan_code.clone();
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(crate::tf!("Código: {code}")).size(26.0).strong().color(APP_COLOR));
                    if ui.button(tr("Mudar o código")).clicked() {
                        self.sync_change_code();
                    }
                });
                ui.label(RichText::new(tr("Quem tiver o código pode ler, mudar e apagar músicas. Continua ligado quando voltar a abrir a app: desligue noutras redes.")).size(12.0).color(APP_COLOR));
                ui.label(crate::tf!("Endereço: {ip}"));
                ui.label(RichText::new(tr("No tablet: Utilitários › Computador e tablet, escolha este aparelho e escreva o código.")).size(12.0).color(DARK_LABEL));
                ui.label(RichText::new(tr("Por cabo USB: ligue o tablet ao computador e, no mesmo ecrã do tablet, toque em «Ligar o cabo USB».")).size(12.0).color(DARK_LABEL));
            });
        }
        if !self.sync.server_error.is_empty() {
            ui.label(RichText::new(&self.sync.server_error).color(Color32::from_rgb(220, 90, 80)));
        }

        group_label(ui, tr("Sincronizar com um computador"));
        self.listen_for_devices(&ctx);
        let found = self.conn.computers_near();
        if cfg!(target_os = "android") {
            // a cable plugged in while this is open shows by itself
            ctx.request_repaint_after(Duration::from_secs(1));
            card(ui, |ui| {
                if nets.iter().any(|n| n.usb) {
                    ui.label(RichText::new(tr("Cabo USB ligado: escolha o computador marcado «cabo USB».")).strong().color(APP_COLOR));
                } else {
                    ui.label(RichText::new(tr("Sem WiFi? Ligue o cabo USB ao computador, toque no botão e active «Ligação USB» (ou «Tethering USB»). Depois volte aqui.")).size(12.0).color(DARK_LABEL));
                    if ui.button(tr("Ligar o cabo USB")).clicked() {
                        crate::ime::usb_settings();
                    }
                }
            });
        }
        let busy = self.sync.visit.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Código do computador"));
            ui.add(egui::TextEdit::singleline(&mut self.sync.code_text).hint_text("000000").desired_width(80.0));
        });
        let mut pick = None;
        ui.add_enabled_ui(!busy && self.sync.code_text.trim().len() == 6, |ui| {
            for (name, addr, usb) in &found {
                if menu_row(ui, &device_label(name, addr, *usb), tr("Sincronizar")).clicked() {
                    pick = Some(addr.clone());
                }
            }
            if found.is_empty() {
                ui.label(RichText::new(tr("À procura de computadores na rede… (no computador, ligue a opção de cima)")).size(12.0).color(DARK_LABEL));
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.sync.addr_text).hint_text(tr("ou o endereço (ex.: 192.168.1.20)")).desired_width(240.0));
                if ui.button(tr("Sincronizar")).clicked() && !self.sync.addr_text.trim().is_empty() {
                    pick = Some(self.sync.addr_text.trim().to_string());
                }
            });
            // always the remembered computer: the code goes to no other unasked
            // (one on the cable has its own row above)
            let last = self.lib.settings.lan_last.clone();
            if !last.is_empty() && primary_button(ui, &crate::tf!("Sincronizar agora ({last})"), APP_COLOR) {
                pick = Some(last);
            }
        });
        if let Some(addr) = pick {
            self.sync_now(&ctx, addr);
        }
        if busy {
            ui.spinner();
        }
        if !self.sync.status.is_empty() {
            ui.label(&self.sync.status);
        }

        group_label(ui, tr("Controlar"));
        ui.label(RichText::new(tr("Um aparelho manda e o outro mostra a mesma música, página e posição — por exemplo, mudar de música no computador e o tablet acompanha.")).size(12.0).color(DARK_LABEL));
        match self.conn.role {
            0 => {
                if primary_button(ui, tr("Controlar os outros a partir deste"), APP_COLOR) {
                    self.band_lead(now);
                }
                for (name, addr, usb) in self.conn.leaders_near() {
                    if menu_row(ui, &device_label(&name, &addr, usb), tr("Seguir")).clicked() {
                        self.band_follow(addr);
                    }
                }
            }
            1 => {
                let n = self.conn.leader.as_ref().map_or(0, |l| l.followers());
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Two apps over a real socket: songs and a file each way, then a wrong code too many.
    #[test]
    fn tablet_and_computer_sync_over_the_network() {
        let root = std::env::temp_dir().join(format!("palco-pcsync-{}", crate::sync::new_uid()));
        let make = |side: &str, text: &str, file: &str| {
            let dir = root.join(side);
            std::fs::create_dir_all(dir.join("anexos")).unwrap();
            let mut h = super::super::tests::app();
            let a = h.state_mut();
            a.lib = Library::default();
            a.data_file = Some(dir.join("library.json"));
            a.export_dir = Some(dir.join("exports"));
            a.files_dir = Some(dir.join("anexos"));
            let path = dir.join("anexos").join(file);
            std::fs::write(&path, side).unwrap();
            let id = a.lib.add_song(text.into());
            a.lib.song_mut(id).unwrap().files.push(crate::song::Attachment { name: file.into(), path: path.to_string_lossy().into_owned(), kind: crate::sheet::kind_of(&path) });
            h
        };
        let (mut pc, mut tab) = (make("pc", "A\n", "pc.pdf"), make("tab", "B\n", "tab.mp3"));
        let ctx = egui::Context::default();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let files = pc.state().files_dir();
        pc.state_mut().sync.started = true;
        pc.state_mut().lib.settings.lan_code = "123456".into();
        pc.state_mut().sync.server = Some(start_server(port, "pc".into(), "PC".into(), "123456".into(), ctx.clone(), files).unwrap());
        tab.state_mut().sync.started = true;
        tab.state_mut().sync.code_text = "123456".into();
        tab.state_mut().sync_now(&ctx, format!("127.0.0.1:{port}"));
        for _ in 0..200 {
            pc.state_mut().pcsync_tick(&ctx, 0.);
            tab.state_mut().pcsync_tick(&ctx, 0.);
            if tab.state().sync.visit.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        for h in [&pc, &tab] {
            assert_eq!(h.state().lib.songs.len(), 2, "{} / {}", pc.state().sync.status, tab.state().sync.status);
        }
        assert!(pc.state().lib.lan_bases.is_empty() && tab.state().lib.lan_bases.contains_key("pc"));
        assert_eq!(std::fs::read(root.join("tab/anexos/pc.pdf")).unwrap(), b"pc");
        // the tablet's file is still on its way when the tablet has its answer
        let there = root.join("pc/anexos/tab.mp3");
        for _ in 0..200 {
            if there.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(std::fs::read(there).unwrap(), b"tab");
        // the old code opens nothing
        pc.state_mut().sync_change_code();
        tab.state_mut().lib.add_song("Depois\n".into());
        tab.state_mut().sync_now(&ctx, format!("127.0.0.1:{port}"));
        for _ in 0..200 {
            pc.state_mut().pcsync_tick(&ctx, 0.);
            tab.state_mut().pcsync_tick(&ctx, 0.);
            if tab.state().sync.visit.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(tab.state().sync.visit.is_none());
        assert_eq!(pc.state().lib.songs.len(), 2);
        for _ in 0..lan::MAX_WRONG {
            tab.state_mut().sync.code_text = "000000".into();
            tab.state_mut().sync_now(&ctx, format!("127.0.0.1:{port}"));
            for _ in 0..200 {
                tab.state_mut().pcsync_tick(&ctx, 0.);
                if tab.state().sync.visit.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        std::thread::sleep(Duration::from_millis(50));
        pc.state_mut().pcsync_tick(&ctx, 0.);
        assert!(pc.state().sync.server.is_none(), "guessing codes turns it off");
        let _ = std::fs::remove_dir_all(&root);
    }
}
