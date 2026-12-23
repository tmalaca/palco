//! Connections: band devices following a leader on the same WiFi
//! (MobileSheets "Device Groups", "Let leader device load songs and
//! setlists"; SongbookPro "Quick Connect", "Active devices"), MIDI (both apps:
//! "MIDI Events", "Fired on song load", pedals) and the WebDAV copy of the
//! library (SongbookPro "Backup & Sync", "Sync.WebDav").

use super::panels::primary_button;
use super::*;
use crate::cloud::{self, Dav};
use crate::sync::{self, file_name};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

pub const BEACON_PORT: u16 = 48730;
pub const LINK_PORT: u16 = 48731;

/// What a leader tells its followers.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
#[serde(default)]
pub struct BandState {
    pub title: String,
    pub artist: String,
    /// the whole song, so a follower without it can still show it
    pub text: String,
    pub page: usize,
    pub half: bool,
    pub scroll: f32,
    pub transpose: i32,
    pub set: Option<String>,
    pub pos: usize,
    pub from: String,
    /// last message for the band (OpenSong "Nearby messages"): unix seconds and text
    pub msg: Option<(u64, String)>,
}

#[derive(Default)]
pub(crate) struct ConnState {
    // band
    pub role: u8, // 0 off, 1 leader, 2 follower
    leader_clients: Option<Arc<Mutex<Vec<TcpStream>>>>,
    leader_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    last_sent: Option<BandState>,
    inbox: Option<Receiver<BandState>>,
    follower_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub leaders: Arc<Mutex<Vec<(String, String, f64)>>>,
    beacon_listen: bool,
    pub ip_text: String,
    pub take_songs: bool,
    pub status: String,
    pub followers: usize,
    /// message the leader is sending, and the last one this follower showed
    pub out_msg: Option<(u64, String)>,
    seen_msg: u64,
    /// follower: the song on show, and the leader's text of it and transposition
    pub lead_key: Option<(u64, String, i32)>,
    // MIDI
    midi_started: bool,
    #[cfg(not(target_os = "android"))]
    midi_in: Vec<midir::MidiInputConnection<()>>,
    #[cfg(not(target_os = "android"))]
    midi_out: Vec<midir::MidiOutputConnection>,
    midi_rx: Option<Receiver<Vec<u8>>>,
    pub midi_devices: Vec<String>,
    pub midi_learn: u8, // 0 no, 1 next, 2 previous
    pub midi_last: String,
    // cloud
    cloud_rx: Option<Receiver<Result<CloudDone, String>>>,
    pub cloud_status: String,
    /// what the person should know about the last sync (changes made on two devices)
    pub cloud_note: String,
    /// the send that ends a sync is being started
    joining: bool,
    cloud_started: bool,
}

pub(crate) enum CloudDone {
    Sent(cloud::Sent),
    /// the cloud's library, the files that did not come, and whether it replaces this one
    Got(Box<Library>, Vec<String>, bool),
}

// ------------------------------------------------------------ band link

/// This device's address on the local network (no packet is sent).
pub fn local_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.255.255:9").ok().or_else(|| s.connect("10.255.255.255:9").ok())?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// More than any band has; keeps a noisy network from filling the lists.
const MAX_FOLLOWERS: usize = 32;
const MAX_LEADERS: usize = 32;

/// Leader: accept followers and announce itself every 2 s.
fn start_leader(name: String, stop: Arc<std::sync::atomic::AtomicBool>, clients: Arc<Mutex<Vec<TcpStream>>>) -> Result<(), String> {
    let listener = TcpListener::bind(("0.0.0.0", LINK_PORT)).map_err(|e| crate::tf!("porta {LINK_PORT} ocupada: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (s1, c1) = (stop.clone(), clients.clone());
    std::thread::spawn(move || {
        while !s1.load(std::sync::atomic::Ordering::Relaxed) {
            match listener.accept() {
                Ok((sock, _)) => {
                    let _ = sock.set_nodelay(true);
                    // on some systems it inherits "non-blocking" from the listener; and a
                    // follower that stopped reading must not hold the leader's screen
                    let _ = sock.set_nonblocking(false);
                    let _ = sock.set_write_timeout(Some(std::time::Duration::from_millis(300)));
                    if let Ok(mut c) = c1.lock().map_err(|_| ()).and_then(|c| if c.len() < MAX_FOLLOWERS { Ok(c) } else { Err(()) }) {
                        c.push(sock);
                    }
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
            }
        }
    });
    std::thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return };
        let _ = sock.set_broadcast(true);
        let msg = format!("PALCO1 {LINK_PORT} {name}");
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = sock.send_to(msg.as_bytes(), ("255.255.255.255", BEACON_PORT));
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
    Ok(())
}

/// Send one state to every follower; drop the ones that left.
pub fn send_state(clients: &Mutex<Vec<TcpStream>>, st: &BandState) -> usize {
    let line = serde_json::to_string(st).unwrap_or_default() + "\n";
    let Ok(mut c) = clients.lock() else { return 0 };
    c.retain_mut(|s| s.write_all(line.as_bytes()).is_ok());
    c.len()
}

/// Longest message accepted from a leader.
const MAX_LINE: usize = 1 << 20;

/// Puts together the lines of a connection, whatever pieces they arrive in.
#[derive(Default)]
struct Lines {
    pending: Vec<u8>,
}

impl Lines {
    /// Add what arrived; returns the lines now complete. `Err`: a line too long to be ours.
    fn push(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, ()> {
        let mut done = Vec::new();
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            if self.pending.len() + part.len() > MAX_LINE {
                return Err(());
            }
            self.pending.extend_from_slice(part);
            if part.ends_with(b"\n") {
                done.push(std::mem::take(&mut self.pending));
            }
        }
        Ok(done)
    }
}

/// Follower: read states from the leader at `addr`.
fn start_follower(addr: String, stop: Arc<std::sync::atomic::AtomicBool>) -> Receiver<BandState> {
    // a leader that sends faster than the screen reads has to wait
    let (tx, rx) = std::sync::mpsc::sync_channel(32);
    std::thread::spawn(move || {
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            let target = if addr.contains(':') { addr.clone() } else { format!("{addr}:{LINK_PORT}") };
            let conn = target.parse().ok().and_then(|a| TcpStream::connect_timeout(&a, std::time::Duration::from_secs(3)).ok());
            if let Some(mut s) = conn {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let mut lines = Lines::default();
                let mut buf = [0u8; 8192];
                loop {
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    let n = match s.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => n,
                        // nothing for a second: keep what came of the line so far
                        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => continue,
                        Err(_) => break,
                    };
                    let Ok(done) = lines.push(&buf[..n]) else { break };
                    for st in done.iter().filter_map(|l| serde_json::from_slice::<BandState>(l).ok()) {
                        if tx.send(st).is_err() {
                            return;
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
    rx
}

/// Transposition that makes `own` (the follower's version of the song) sound in the key
/// the leader is playing. Both versions may be written in different keys.
pub fn follow_transpose(leader: &str, leader_shift: i32, own: &str) -> i32 {
    let leader_shift = leader_shift % 12;
    let root = |t: &str| song::parse(t).meta.key.as_deref().and_then(song::key_root).map(|k| k.0);
    match (root(leader), root(own)) {
        (Some(l), Some(o)) if l != o => (l + leader_shift - o + 6).rem_euclid(12) - 6,
        _ => leader_shift,
    }
}

/// Listen for leaders' announcements.
fn listen_beacons(list: Arc<Mutex<Vec<(String, String, f64)>>>) {
    std::thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", BEACON_PORT)) else { return };
        let start = std::time::Instant::now();
        let mut buf = [0u8; 512];
        while let Ok((n, from)) = sock.recv_from(&mut buf) {
            let msg = String::from_utf8_lossy(&buf[..n]).to_string();
            let mut it = msg.splitn(3, ' ');
            if it.next() != Some("PALCO1") {
                continue;
            }
            let Some(port) = it.next().and_then(|p| p.parse::<u16>().ok()) else { continue };
            let name = it.next().unwrap_or(tr("Líder")).to_string();
            let addr = format!("{}:{port}", from.ip());
            let t = start.elapsed().as_secs_f64();
            if let Ok(mut l) = list.lock() {
                // they announce themselves every 2 s
                l.retain(|x| t - x.2 < 15.0);
                let full = l.len() >= MAX_LEADERS;
                match l.iter_mut().find(|x| x.1 == addr) {
                    Some(x) => {
                        x.0 = name;
                        x.2 = t;
                    }
                    None if full => {}
                    None => l.push((name, addr, t)),
                }
            }
        }
    });
}

// ------------------------------------------------------------ MIDI messages

/// MIDI messages of a song's "MIDI:" lines. Words: `PC5` program change
/// (1-128), `CC7:100` control change, `MSB0` / `LSB1` bank select,
/// `N60` note on+off, `@2` channel for what follows, or raw hex bytes `B0 07 64`.
pub fn midi_messages(text: &str, channel: u8) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut ch = channel.clamp(1, 16) - 1;
    for line in text.lines() {
        let t = line.trim();
        let body = if let Some((k, v)) = t.split_once(':') {
            let k = k.trim().trim_start_matches('{').to_lowercase();
            if k == "midi" { v.trim().trim_end_matches('}') } else { continue }
        } else {
            continue;
        };
        let words: Vec<&str> = body.split([' ', ',', ';']).filter(|w| !w.is_empty()).collect();
        let mut i = 0;
        while i < words.len() {
            let w = words[i].to_uppercase();
            let num = |p: &str| w.strip_prefix(p).and_then(|x| x.parse::<u32>().ok());
            if let Some(c) = w.strip_prefix('@').and_then(|x| x.parse::<u8>().ok()) {
                ch = c.clamp(1, 16) - 1;
            } else if let Some(n) = num("PC") {
                out.push(vec![0xC0 | ch, (n.clamp(1, 128) - 1) as u8]);
            } else if let Some(rest) = w.strip_prefix("CC") {
                if let Some((c, v)) = rest.split_once(':') {
                    if let (Ok(c), Ok(v)) = (c.parse::<u8>(), v.parse::<u8>()) {
                        out.push(vec![0xB0 | ch, c & 0x7F, v & 0x7F]);
                    }
                }
            } else if let Some(n) = num("MSB") {
                out.push(vec![0xB0 | ch, 0, (n & 0x7F) as u8]);
            } else if let Some(n) = num("LSB") {
                out.push(vec![0xB0 | ch, 32, (n & 0x7F) as u8]);
            } else if let Some(n) = num("N") {
                out.push(vec![0x90 | ch, (n & 0x7F) as u8, 100]);
                out.push(vec![0x80 | ch, (n & 0x7F) as u8, 0]);
            } else if w.len() == 2 && u8::from_str_radix(&w, 16).is_ok() {
                // raw bytes: a status byte starts a message
                let mut msg = Vec::new();
                while i < words.len() && words[i].len() == 2 {
                    let Ok(b) = u8::from_str_radix(words[i], 16) else { break };
                    if b >= 0x80 && !msg.is_empty() {
                        break;
                    }
                    msg.push(b);
                    i += 1;
                }
                if !msg.is_empty() {
                    out.push(msg);
                }
                continue;
            }
            i += 1;
        }
    }
    out
}

/// A number for "learn": note-on note, or controller number with value > 0.
pub fn midi_trigger(msg: &[u8]) -> Option<u8> {
    match msg {
        [s, n, v, ..] if s & 0xF0 == 0x90 && *v > 0 => Some(*n),
        [s, c, v, ..] if s & 0xF0 == 0xB0 && *v > 0 => Some(128 + (*c & 0x7F)),
        _ => None,
    }
}

fn trigger_name(t: u8) -> String {
    if t >= 128 { crate::tf!("controlador {}", t - 128) } else { crate::tf!("nota {t}") }
}

/// Add a set package's songs (by text) and sets (by name) that are not here yet, as new
/// ones. Returns how many were added. (Copies of the same library: `crate::sync`.)
pub fn merge_libraries(into: &mut Library, other: &Library, files_dir: &std::path::Path) -> usize {
    let mut n = 0;
    let mut map = std::collections::HashMap::new();
    for s in &other.songs {
        if let Some(mine) = into.songs.iter().find(|m| m.text == s.text) {
            map.insert(s.id, mine.id);
            continue;
        }
        let id = into.add_song(s.text.clone());
        if let Some(m) = into.song_mut(id) {
            let mut c = s.clone();
            c.id = id;
            c.uid = m.uid.clone();
            c.synced = None;
            for f in &mut c.files {
                f.path = files_dir.join(file_name(&f.path)).to_string_lossy().into_owned();
            }
            *m = c;
        }
        map.insert(s.id, id);
        n += 1;
    }
    for set in &other.sets {
        if into.sets.iter().any(|s| s.name == set.name && s.folder == set.folder) {
            continue;
        }
        let mut c = set.clone();
        c.uid = sync::new_uid();
        c.synced = None;
        c.songs = c.songs.iter().filter_map(|id| map.get(id).copied()).collect();
        c.keys = c.keys.iter().filter_map(|(id, k)| map.get(id).map(|m| (*m, *k))).collect();
        into.sets.push(c);
        n += 1;
    }
    n
}

impl PalcoApp {
    /// Every frame: band messages in/out, MIDI in, cloud results.
    pub(super) fn conn_tick(&mut self, ctx: &egui::Context, now: f64) {
        // leader: send the state when it changes
        if self.conn.role == 1 {
            if let (Some(clients), Some(song)) = (self.conn.leader_clients.clone(), self.current_song()) {
                let m = song::parse(&song.text).meta;
                let st = BandState {
                    title: m.title,
                    artist: m.artist,
                    text: song.text.clone(),
                    page: self.page,
                    half: self.sheet.half,
                    scroll: (self.scroll_offset / 10.0).round() * 10.0,
                    transpose: if self.lib.settings.perform_transposition { self.song_transpose(&song) } else { 0 },
                    set: self.active_set.and_then(|i| self.lib.sets.get(i)).map(|s| s.name.clone()),
                    pos: self.set_pos,
                    from: self.lib.settings.band_name.clone(),
                    msg: self.conn.out_msg.clone(),
                };
                let count = clients.lock().map(|c| c.len()).unwrap_or(0);
                if self.conn.last_sent.as_ref() != Some(&st) || count != self.conn.followers {
                    self.conn.followers = send_state(&clients, &st);
                    self.conn.last_sent = Some(st);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        // follower: show what the leader shows
        if self.conn.role == 2 {
            let mut last = None;
            if let Some(rx) = &self.conn.inbox {
                while let Ok(st) = rx.try_recv() {
                    last = Some(st);
                }
            }
            if let Some(st) = last {
                self.follow(st, now);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        // MIDI in
        let mut msgs: Vec<Vec<u8>> = Vec::new();
        #[cfg(target_os = "android")]
        msgs.extend(crate::ime::midi::take());
        if let Some(rx) = &self.conn.midi_rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        for m in msgs {
            self.on_midi(&m, now);
        }
        // cloud
        let done = self.conn.cloud_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(r) = done {
            self.conn.cloud_rx = None;
            self.cloud_finished(r, now);
        }
        if self.conn.cloud_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        if !self.conn.cloud_started && !self.shot_mode {
            self.conn.cloud_started = true;
            if self.lib.settings.cloud_auto && !self.lib.settings.cloud_url.is_empty() {
                self.cloud_start(2);
            }
            if self.lib.settings.midi_next.is_some() || self.lib.settings.midi_prev.is_some() {
                self.midi_start();
            }
        }
    }

    fn follow(&mut self, st: BandState, now: f64) {
        self.conn.status = crate::tf!("A seguir {}", if st.from.is_empty() { tr("o líder") } else { &st.from });
        if let Some((at, m)) = &st.msg {
            // show each message once, and not an old one found on joining
            if *at != self.conn.seen_msg {
                self.conn.seen_msg = *at;
                if library::unix_now().abs_diff(*at) < 60 {
                    self.show_flash(m.clone(), now);
                }
            }
        }
        if st.text.is_empty() {
            return;
        }
        let found = self
            .lib
            .songs
            .iter()
            .find(|s| s.text == st.text)
            .or_else(|| {
                self.lib.songs.iter().find(|s| {
                    let m = song::parse(&s.text).meta;
                    m.title.eq_ignore_ascii_case(&st.title) && m.artist.eq_ignore_ascii_case(&st.artist)
                })
            })
            .map(|s| s.id);
        let id = match found {
            Some(id) => id,
            None if self.conn.take_songs => {
                self.dirty = true;
                self.lib.add_song(st.text.clone())
            }
            None => {
                self.conn.status = crate::tf!("O líder está em \"{}\", que não existe neste aparelho", st.title);
                return;
            }
        };
        if self.current != Some(id) {
            self.pause_set();
            self.open_song(id, now);
        }
        self.conn.lead_key = Some((id, st.text, st.transpose));
        self.page = st.page;
        self.sheet.half = st.half;
        if (self.scroll_offset - st.scroll).abs() > 5.0 {
            self.set_scroll = Some(st.scroll);
        }
    }

    pub(super) fn band_panel(&mut self, ui: &mut Ui, now: f64) {
        ui.label(RichText::new(tr("Os aparelhos da banda, na mesma rede WiFi, mostram a mesma música e a mesma página que o líder.")).color(DARK_LABEL));
        ui.horizontal(|ui| {
            ui.label(tr("Nome deste aparelho"));
            if ui.add(egui::TextEdit::singleline(&mut self.lib.settings.band_name).hint_text(tr("ex.: Teclas")).desired_width(160.0)).changed() {
                self.dirty = true;
            }
        });
        let ip = local_ip().unwrap_or_else(|| tr("sem rede").into());
        match self.conn.role {
            0 => {
                if primary_button(ui, tr("Ser o líder (os outros seguem este)"), APP_COLOR) {
                    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let clients = Arc::new(Mutex::new(Vec::new()));
                    let name = if self.lib.settings.band_name.is_empty() { "Palco".to_string() } else { self.lib.settings.band_name.clone() };
                    match start_leader(name, stop.clone(), clients.clone()) {
                        Ok(()) => {
                            self.conn.role = 1;
                            self.conn.leader_stop = Some(stop);
                            self.conn.leader_clients = Some(clients);
                            self.conn.last_sent = None;
                        }
                        Err(e) => self.toast(e, now),
                    }
                }
                group_label(ui, tr("Seguir um líder"));
                if !self.conn.beacon_listen {
                    self.conn.beacon_listen = true;
                    listen_beacons(self.conn.leaders.clone());
                }
                let leaders = self.conn.leaders.lock().map(|l| l.clone()).unwrap_or_default();
                let mut pick = None;
                for (name, addr, _) in &leaders {
                    if menu_row(ui, &format!("{name}  ({addr})"), tr("Seguir")).clicked() {
                        pick = Some(addr.clone());
                    }
                }
                if leaders.is_empty() {
                    ui.label(RichText::new(tr("À procura de líderes na rede…")).size(12.0).color(DARK_LABEL));
                }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.conn.ip_text).hint_text(tr("ou o endereço do líder (ex.: 192.168.1.20)")).desired_width(260.0));
                    if ui.button(tr("Seguir")).clicked() && !self.conn.ip_text.trim().is_empty() {
                        pick = Some(self.conn.ip_text.trim().to_string());
                    }
                });
                ui.checkbox(&mut self.conn.take_songs, tr("Receber as músicas que este aparelho não tem"));
                if let Some(addr) = pick {
                    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
                    self.conn.inbox = Some(start_follower(addr.clone(), stop.clone()));
                    self.conn.follower_stop = Some(stop);
                    self.conn.role = 2;
                    self.conn.status = crate::tf!("A ligar a {addr}…");
                }
            }
            1 => {
                card(ui, |ui| {
                    ui.label(RichText::new(tr("Este aparelho é o líder")).size(18.0).strong().color(APP_COLOR));
                    ui.label(crate::tf!("Endereço: {ip}"));
                    ui.label(crate::tf!("{} aparelho(s) a seguir", self.conn.followers));
                });
                if primary_button(ui, tr("Parar de liderar"), SECONDARY) {
                    if let Some(s) = self.conn.leader_stop.take() {
                        s.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.conn.leader_clients = None;
                    self.conn.role = 0;
                }
            }
            _ => {
                card(ui, |ui| {
                    ui.label(RichText::new(tr("A seguir o líder")).size(18.0).strong().color(APP_COLOR));
                    ui.label(&self.conn.status);
                });
                if primary_button(ui, tr("Deixar de seguir"), SECONDARY) {
                    if let Some(s) = self.conn.follower_stop.take() {
                        s.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.conn.inbox = None;
                    self.conn.lead_key = None;
                    self.conn.role = 0;
                }
            }
        }
        ui.label(RichText::new(crate::tf!("Este aparelho: {ip}")).size(12.0).color(DARK_LABEL));
        ui.label(RichText::new(tr("Mostra-se a música, a página, a meia página e a posição. As partituras em PDF têm de existir em cada aparelho (ou use a nuvem).")).size(12.0).color(DARK_LABEL));
    }

    // ------------------------------------------------------------ MIDI

    pub(super) fn midi_start(&mut self) {
        if self.conn.midi_started {
            return;
        }
        self.conn.midi_started = true;
        #[cfg(target_os = "android")]
        {
            if crate::ime::midi::start() {
                self.conn.midi_devices = crate::ime::midi::devices();
            } else {
                self.conn.midi_devices = vec![tr("Este aparelho não tem MIDI").into()];
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let (tx, rx) = channel::<Vec<u8>>();
            self.conn.midi_rx = Some(rx);
            let mut names = Vec::new();
            if let Ok(probe) = midir::MidiInput::new("Palco") {
                for p in probe.ports() {
                    let name = probe.port_name(&p).unwrap_or_default();
                    if let Ok(inp) = midir::MidiInput::new("Palco") {
                        let tx = tx.clone();
                        if let Ok(c) = inp.connect(&p, "palco-in", move |_, m, _| {
                            let _ = tx.send(m.to_vec());
                        }, ()) {
                            names.push(crate::tf!("Entrada: {name}"));
                            self.conn.midi_in.push(c);
                        }
                    }
                }
            }
            if let Ok(probe) = midir::MidiOutput::new("Palco") {
                for p in probe.ports() {
                    let name = probe.port_name(&p).unwrap_or_default();
                    if let Ok(out) = midir::MidiOutput::new("Palco") {
                        if let Ok(c) = out.connect(&p, "palco-out") {
                            names.push(crate::tf!("Saída: {name}"));
                            self.conn.midi_out.push(c);
                        }
                    }
                }
            }
            self.conn.midi_devices = names;
        }
    }

    pub(super) fn midi_send(&mut self, msg: &[u8]) {
        #[cfg(target_os = "android")]
        crate::ime::midi::send(msg);
        #[cfg(not(target_os = "android"))]
        for c in &mut self.conn.midi_out {
            let _ = c.send(msg);
        }
    }

    /// A song opened: send its "MIDI:" messages (program changes...).
    pub(super) fn midi_song_opened(&mut self, song: &Song) {
        if !self.conn.midi_started {
            return;
        }
        for m in midi_messages(&song.text, self.lib.settings.midi_channel) {
            self.midi_send(&m);
        }
    }

    fn on_midi(&mut self, msg: &[u8], now: f64) {
        let Some(t) = midi_trigger(msg) else { return };
        self.conn.midi_last = trigger_name(t);
        match self.conn.midi_learn {
            1 => {
                self.lib.settings.midi_next = Some(t);
                self.conn.midi_learn = 0;
                self.dirty = true;
                self.toast(crate::tf!("Avançar: {}", trigger_name(t)), now);
            }
            2 => {
                self.lib.settings.midi_prev = Some(t);
                self.conn.midi_learn = 0;
                self.dirty = true;
                self.toast(crate::tf!("Recuar: {}", trigger_name(t)), now);
            }
            _ => {
                if Some(t) == self.lib.settings.midi_next {
                    self.turn_or_scroll(1, now);
                } else if Some(t) == self.lib.settings.midi_prev {
                    self.turn_or_scroll(-1, now);
                }
            }
        }
    }

    /// Like a page-turn pedal: pages in page/sheet view, else next/previous song.
    fn turn_or_scroll(&mut self, dir: i32, now: f64) {
        if self.sheet.active || self.page_mode_on() {
            self.turn_page(dir, now);
        } else {
            self.step_song(dir, now);
        }
    }

    pub(super) fn midi_panel(&mut self, ui: &mut Ui, now: f64) {
        let _ = now;
        self.midi_start();
        group_label(ui, tr("Aparelhos"));
        if ui.button(tr("Procurar outra vez")).clicked() {
            self.conn.midi_started = false;
            #[cfg(not(target_os = "android"))]
            {
                self.conn.midi_in.clear();
                self.conn.midi_out.clear();
            }
            self.midi_start();
        }
        #[cfg(target_os = "android")]
        if ui.button(tr("Ligar aparelhos MIDI Bluetooth emparelhados")).clicked() {
            crate::ime::midi::bluetooth();
            self.toast(tr("A ligar… (emparelhe primeiro nas definições de Bluetooth)"), now);
        }
        for d in &self.conn.midi_devices {
            ui.label(d);
        }
        if self.conn.midi_devices.is_empty() {
            ui.label(RichText::new(tr("Nenhum aparelho MIDI ligado (USB ou Bluetooth).")).color(DARK_LABEL));
        }
        group_label(ui, tr("Virar páginas com MIDI"));
        card(ui, |ui| {
            for (label, which, val) in [(tr("Avançar"), 1u8, self.lib.settings.midi_next), (tr("Recuar"), 2u8, self.lib.settings.midi_prev)] {
                ui.horizontal(|ui| {
                    ui.label(format!("{label}: {}", val.map(trigger_name).unwrap_or_else(|| "—".into())));
                    let learning = self.conn.midi_learn == which;
                    if ui.button(if learning { tr("Carregue no pedal ou tecla…") } else { tr("Aprender") }).clicked() {
                        self.conn.midi_learn = if learning { 0 } else { which };
                    }
                });
            }
            if !self.conn.midi_last.is_empty() {
                ui.label(RichText::new(crate::tf!("Último recebido: {}", self.conn.midi_last)).size(12.0).color(DARK_LABEL));
            }
        });
        group_label(ui, tr("Mensagens ao abrir a música"));
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Canal"));
                let mut c = self.lib.settings.midi_channel as i32;
                if ui.add(egui::DragValue::new(&mut c).range(1..=16)).changed() {
                    self.lib.settings.midi_channel = c as u8;
                    self.dirty = true;
                }
            });
            ui.label(RichText::new(tr("Escreva na música uma linha \"MIDI:\", por exemplo  MIDI: PC5  (programa 5),  MIDI: MSB0 LSB1 PC12,  MIDI: CC7:100  ou bytes  MIDI: C0 04. \"@2\" muda o canal.")).size(12.0).color(DARK_LABEL));
            if let Some(song) = self.current_song() {
                let msgs = midi_messages(&song.text, self.lib.settings.midi_channel);
                ui.label(crate::tf!("Esta música envia {} mensagem(ns).", msgs.len()));
                if !msgs.is_empty() && ui.button(tr("Enviar agora")).clicked() {
                    for m in msgs {
                        self.midi_send(&m);
                    }
                }
            }
        });
    }

    // ------------------------------------------------------------ cloud

    /// 1 send, 2 get and merge then send, 3 get and replace.
    fn cloud_start(&mut self, what: u8) {
        // sending right after getting is one sync: what it had to say stays
        if self.conn.cloud_rx.is_none() && !self.conn.joining {
            self.conn.cloud_note.clear();
        }
        sync::ensure_identities(&mut self.lib);
        let s = &self.lib.settings;
        if s.cloud_url.trim().is_empty() {
            self.conn.cloud_status = tr("Falta o endereço da pasta").into();
            return;
        }
        let dav = Dav::new(&s.cloud_url, &s.cloud_user, &s.cloud_pass);
        let lib = self.lib.clone();
        let dir = self.files_dir();
        let (tx, rx) = channel();
        self.conn.cloud_rx = Some(rx);
        self.conn.cloud_status = tr("A sincronizar…").into();
        std::thread::spawn(move || {
            let r = match what {
                1 => cloud::send(&dav, &lib).map(CloudDone::Sent),
                _ => cloud::get(&dav, &dir).map(|(l, failed)| CloudDone::Got(Box::new(l), failed, what == 3)),
            };
            let _ = tx.send(r);
        });
    }

    fn files_failed(&mut self, names: &[String]) {
        if !names.is_empty() {
            self.add_cloud_note(crate::tf!("Ficheiros que não passaram (demasiado grandes ou sem espaço?): {}", names.join(", ")));
        }
    }

    fn add_cloud_note(&mut self, text: String) {
        if !self.conn.cloud_note.is_empty() {
            self.conn.cloud_note += "\n";
        }
        self.conn.cloud_note += &text;
    }

    fn cloud_finished(&mut self, r: Result<CloudDone, String>, now: f64) {
        match r {
            Err(e) => {
                self.conn.cloud_status = crate::tf!("Erro: {e}");
                self.toast(crate::tf!("Nuvem: {e}"), now);
            }
            Ok(CloudDone::Sent(sent)) => {
                let n = sent.files;
                sync::mark_synced(&mut self.lib, &sent.versions);
                self.files_failed(&sent.failed);
                self.dirty = true;
                self.conn.cloud_status = crate::tf!("Enviado ({} ficheiro(s) novo(s)) — {}", n, library::format_date_time(library::unix_now()));
                self.toast(tr("Biblioteca enviada para a nuvem"), now);
            }
            Ok(CloudDone::Got(other, failed, replace)) => {
                let dir = self.files_dir();
                self.files_failed(&failed);
                let set_uid = |app: &Self, i: Option<usize>| i.and_then(|i| app.lib.sets.get(i)).map(|s| s.uid.clone());
                let active = set_uid(self, self.active_set);
                if replace {
                    if let Err(e) = self.keep_copy("palco-antes-da-nuvem.json") {
                        self.conn.cloud_status = crate::tf!("Nada foi trocado: não consegui guardar antes a biblioteca atual ({e})");
                        return;
                    }
                    let mut l = *other;
                    for f in l.songs.iter_mut().chain(l.trash.iter_mut().map(|t| &mut t.song)).flat_map(|s| &mut s.files) {
                        f.path = dir.join(file_name(&f.path)).to_string_lossy().into_owned();
                    }
                    l.settings = self.lib.settings.clone();
                    let held = sync::versions(&l);
                    sync::mark_synced(&mut l, &held);
                    self.lib = l;
                    self.conn.cloud_status = tr("Biblioteca trazida da nuvem").into();
                } else {
                    let mut joined = self.lib.clone();
                    let o = sync::merge(&mut joined, &other, &dir);
                    if o.updated + o.removed > 0 {
                        // what changes or goes stays in a copy
                        if let Err(e) = self.keep_copy("palco-antes-da-nuvem.json") {
                            self.conn.cloud_status = crate::tf!("Nada foi trocado: não consegui guardar antes a biblioteca atual ({e})");
                            return;
                        }
                    }
                    self.lib = joined;
                    self.conn.cloud_status = crate::tf!("Da nuvem: {} novo(s), {} atualizado(s), {} apagado(s)", o.added, o.updated, o.removed);
                    if o.conflicts > 0 {
                        self.add_cloud_note(crate::tf!("{} mudado(s) aqui e noutro aparelho: ficou a versão deste. A outra está na Reciclagem (músicas) ou num alinhamento com \"(2)\" no nome.", o.conflicts));
                    }
                }
                // sets may have come, gone or changed places
                self.paused_set = None;
                self.set_view = None;
                self.active_set = active.and_then(|u| self.lib.sets.iter().position(|s| s.uid == u));
                if let Some(set) = self.active_set.and_then(|i| self.lib.sets.get(i)) {
                    match set.songs.iter().position(|id| Some(*id) == self.current) {
                        Some(p) if set.songs.get(self.set_pos).copied() != self.current => self.set_pos = p,
                        Some(_) => {}
                        None => self.active_set = None,
                    }
                }
                if self.current_song().is_none() {
                    self.current = None;
                    if let Some(id) = self.lib.songs.first().map(|s| s.id) {
                        self.open_song(id, now);
                    }
                }
                if !replace {
                    // and send back what only this device has
                    let got = self.conn.cloud_status.clone();
                    self.conn.joining = true;
                    self.cloud_start(1);
                    self.conn.joining = false;
                    self.conn.cloud_status = got;
                }
                self.dirty = true;
                self.toast(self.conn.cloud_status.clone(), now);
            }
        }
    }

    pub(super) fn cloud_panel(&mut self, ui: &mut Ui, now: f64) {
        ui.label(RichText::new(tr("Guarda a biblioteca (músicas, alinhamentos, partituras e faixas) numa pasta WebDAV — por exemplo Nextcloud, ownCloud, Synology, box.com ou 4shared — e junta-a noutros aparelhos.")).color(DARK_LABEL));
        let s = &mut self.lib.settings;
        let mut ch = false;
        ch |= ui.add(egui::TextEdit::singleline(&mut s.cloud_url).hint_text("https://servidor/remote.php/dav/files/utilizador/Palco/").desired_width(f32::INFINITY)).changed();
        ui.horizontal(|ui| {
            ch |= ui.add(egui::TextEdit::singleline(&mut s.cloud_user).hint_text(tr("utilizador")).desired_width(160.0)).changed();
            ch |= ui.add(egui::TextEdit::singleline(&mut s.cloud_pass).hint_text(tr("palavra-passe de aplicação")).password(true).desired_width(180.0)).changed();
        });
        ch |= ui.checkbox(&mut s.cloud_auto, tr("Sincronizar ao abrir a app")).changed();
        if ch {
            self.dirty = true;
        }
        if self.lib.settings.cloud_url.trim_start().to_lowercase().starts_with("http://") {
            ui.label(RichText::new(tr("Este endereço não é seguro: a palavra-passe segue sem proteção. Use https://.")).color(Color32::from_rgb(0xFF, 0x8A, 0x65)));
        }
        let busy = self.conn.cloud_rx.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Sincronizar (juntar e enviar)")).clicked() {
                    self.cloud_start(2);
                }
                if ui.button(tr("Só enviar")).clicked() {
                    self.cloud_start(1);
                }
                if ui.button(tr("Substituir pela da nuvem")).clicked() {
                    self.cloud_start(3);
                }
            });
        });
        if !self.conn.cloud_status.is_empty() {
            ui.label(&self.conn.cloud_status);
        }
        if !self.conn.cloud_note.is_empty() {
            ui.label(RichText::new(&self.conn.cloud_note).color(APP_COLOR));
        }
        ui.label(RichText::new(tr("\"Sincronizar\" leva para todos os aparelhos o que foi acrescentado, mudado ou apagado em cada um. O que for apagado fica na Reciclagem. \"Substituir\" guarda antes uma cópia da biblioteca deste aparelho.")).size(12.0).color(DARK_LABEL));
        let _ = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_lines() {
        let t = "Song\nMIDI: PC5 CC7:100\n{midi: @2 MSB0 LSB1 PC12}\nMidi: C0 04 B0 07 64\nVerse:\n";
        let m = midi_messages(t, 1);
        assert_eq!(m[0], vec![0xC0, 4]);
        assert_eq!(m[1], vec![0xB0, 7, 100]);
        assert_eq!(m[2], vec![0xB1, 0, 0]);
        assert_eq!(m[3], vec![0xB1, 32, 1]);
        assert_eq!(m[4], vec![0xC1, 11]);
        assert_eq!(m[5], vec![0xC0, 4]);
        assert_eq!(m[6], vec![0xB0, 7, 100]);
        assert_eq!(m.len(), 7);
        assert_eq!(midi_trigger(&[0x90, 60, 90]), Some(60));
        assert_eq!(midi_trigger(&[0x90, 60, 0]), None);
        assert_eq!(midi_trigger(&[0xB0, 64, 127]), Some(192));
    }

    #[test]
    fn band_state_goes_from_leader_to_follower() {
        // leader side on a free local port
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rx = start_follower(format!("127.0.0.1:{port}"), stop.clone());
        let (sock, _) = listener.accept().unwrap();
        let clients = Mutex::new(vec![sock]);
        let st = BandState { title: "Canção".into(), text: "Canção\n[G]Olá\n".into(), page: 2, half: true, msg: Some((5, "Repetir o refrão".into())), ..Default::default() };
        assert_eq!(send_state(&clients, &st), 1);
        let got = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(got, st);
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn a_message_in_slow_pieces_still_arrives() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rx = start_follower(l.local_addr().unwrap().to_string(), stop.clone());
        let (mut s, _) = l.accept().unwrap();
        let st = BandState { title: "Canção".into(), ..Default::default() };
        let line = serde_json::to_vec(&st).unwrap();
        // cut in the middle of the "ç", with a pause longer than the read timeout
        let cut = line.iter().position(|b| *b >= 0x80).unwrap() + 1;
        s.write_all(&line[..cut]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1300));
        s.write_all(&line[cut..]).unwrap();
        s.write_all(b"\n").unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(4)).unwrap(), st);
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn an_endless_line_is_refused() {
        let mut l = Lines::default();
        assert_eq!(l.push(b"a\nb").unwrap(), vec![b"a\n".to_vec()]);
        assert!(l.push(&vec![b'x'; MAX_LINE]).is_err());
    }

    #[test]
    fn followers_play_in_the_leaders_key() {
        let c = "Um\nKey: C\n[C]Lá\n";
        assert_eq!(follow_transpose(c, 2, c), 2, "same version");
        assert_eq!(follow_transpose(c, 2, "Um\nKey: D\n[D]Lá\n"), 0, "already written in D");
        assert_eq!(follow_transpose(c, 0, "Um\nKey: A\n[A]Lá\n"), 3, "A up to C");
        assert_eq!(follow_transpose(c, -3, "Um\n[C]Lá\n"), -3, "no key to compare");
        for wild in [i32::MIN, i32::MAX] {
            for own in [c, "Um\nKey: D\n", "Um\n"] {
                assert!((-11..=11).contains(&follow_transpose(c, wild, own)));
            }
        }
    }

    #[test]
    fn merging_adds_only_what_is_missing() {
        let mut a = Library::default();
        let x = a.add_song("Um\n".into());
        let mut b = Library::default();
        let y1 = b.add_song("Um\n".into());
        let y2 = b.add_song("Dois\n".into());
        let mut set = SongSet::new("Festa");
        set.songs = vec![y2, y1];
        b.sets.push(set);
        let n = merge_libraries(&mut a, &b, std::path::Path::new("/tmp"));
        assert_eq!(n, 2);
        assert_eq!(a.songs.len(), 2);
        let two = a.songs.iter().find(|s| s.text == "Dois\n").unwrap().id;
        assert_eq!(a.sets[0].songs, vec![two, x]);
        // again: nothing new
        assert_eq!(merge_libraries(&mut a, &b, std::path::Path::new("/tmp")), 0);
    }
}
