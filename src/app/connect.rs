//! Connections: band devices following a leader on the same WiFi
//! (MobileSheets "Device Groups", "Let leader device load songs and
//! setlists"; SongbookPro "Quick Connect", "Active devices"), MIDI (both apps:
//! "MIDI Events", "Fired on song load", pedals) and a WebDAV copy of the
//! library (SongbookPro "Backup & Sync", "Sync.WebDav").

use super::panels::primary_button;
use super::*;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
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
    /// following: the leader's key for this song (not saved into the song)
    pub follow_key: Option<(u64, i32)>,
    leader_clients: Option<Arc<Mutex<Vec<TcpStream>>>>,
    leader_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    last_sent: Option<BandState>,
    inbox: Option<Receiver<BandState>>,
    follower_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub leaders: Found,
    /// computers offering to sync
    pub sync_servers: Found,
    beacon_listen: bool,
    /// this device's networks, looked up at most once a second
    nets: Option<(std::time::Instant, Vec<Net>)>,
    pub ip_text: String,
    pub take_songs: bool,
    pub status: String,
    pub followers: usize,
    /// message the leader is sending, and the last one this follower showed
    pub out_msg: Option<(u64, String)>,
    seen_msg: u64,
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
    cloud_started: bool,
}

pub(crate) enum CloudDone {
    Sent(usize),
    Got(Box<Library>, Vec<(String, Vec<u8>)>, bool),
}

// ------------------------------------------------------------ band link

/// This device's address on the local network (no packet is sent).
pub fn local_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.255.255:9").ok().or_else(|| s.connect("10.255.255.255:9").ok())?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// One network this device is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Net {
    pub ip: Ipv4Addr,
    pub mask: Ipv4Addr,
    /// a tablet sharing its network through the USB cable
    pub usb: bool,
}

impl Net {
    fn broadcast(&self) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.ip) | !u32::from(self.mask))
    }

    /// Whether `addr` ("10.1.2.3:48732") is on this network.
    pub(super) fn reaches(&self, addr: &str) -> bool {
        let mask = u32::from(self.mask);
        addr.split(':').next().and_then(|a| a.parse::<Ipv4Addr>().ok()).is_some_and(|a| u32::from(a) & mask == u32::from(self.ip) & mask)
    }
}

/// Android names the network of the cable rndis0, usb0 or ncm0.
fn usb_name(name: &str) -> bool {
    ["rndis", "usb", "ncm"].iter().any(|p| name.starts_with(p))
}

/// All the networks this device is on now: WiFi, cable, USB…
pub(super) fn networks() -> Vec<Net> {
    let Ok(list) = if_addrs::get_if_addrs() else { return Vec::new() };
    list.iter()
        .filter_map(|i| match &i.addr {
            if_addrs::IfAddr::V4(v) if !v.ip.is_loopback() && !v.ip.is_link_local() && !v.ip.is_unspecified() => Some(Net { ip: v.ip, mask: v.netmask, usb: usb_name(&i.name) }),
            _ => None,
        })
        .collect()
}

/// Tell the others this device is here. A plain broadcast leaves through one network card only,
/// often the wrong one (VirtualBox's, or the WiFi when the tablet is on the USB cable), so it is
/// sent from every address this device has, to that network's own broadcast address.
pub(super) fn announce(msg: &str) {
    let send = |from: Ipv4Addr, to: Ipv4Addr| {
        if let Ok(s) = UdpSocket::bind((from, 0)) {
            let _ = s.set_broadcast(true);
            let _ = s.send_to(msg.as_bytes(), (to, BEACON_PORT));
        }
    };
    send(Ipv4Addr::UNSPECIFIED, Ipv4Addr::BROADCAST);
    for n in networks() {
        send(n.ip, Ipv4Addr::BROADCAST);
        send(n.ip, n.broadcast());
    }
}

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
                    if let Ok(mut c) = c1.lock() {
                        c.push(sock);
                    }
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
            }
        }
    });
    std::thread::spawn(move || {
        let msg = format!("PALCO1 {LINK_PORT} {name}");
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            announce(&msg);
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

/// Follower: read states from the leader at `addr`.
fn start_follower(addr: String, stop: Arc<std::sync::atomic::AtomicBool>) -> Receiver<BandState> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            let target = if addr.contains(':') { addr.clone() } else { format!("{addr}:{LINK_PORT}") };
            let conn = target.parse().ok().and_then(|a| TcpStream::connect_timeout(&a, std::time::Duration::from_secs(3)).ok());
            if let Some(s) = conn {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let mut r = BufReader::new(s);
                // a message that arrives in pieces (a pause longer than the 1 s read
                // timeout) is kept until its line ends
                let mut line = String::new();
                loop {
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    match r.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) if !line.ends_with('\n') => {}
                        Ok(_) => {
                            let got = serde_json::from_str::<BandState>(line.trim());
                            line.clear();
                            if let Ok(st) = got {
                                if tx.send(st).is_err() {
                                    return;
                                }
                            }
                        }
                        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                        Err(_) => break,
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
    rx
}

/// Devices heard on the network: name, address, when last heard.
pub(crate) type Found = Arc<Mutex<Vec<(String, String, std::time::Instant)>>>;

/// Devices announce themselves every 2 s; one silent for this long has gone.
const GONE_AFTER: std::time::Duration = std::time::Duration::from_secs(9);

/// Note an announcement. True when the list on screen changes.
fn heard(list: &mut Vec<(String, String, std::time::Instant)>, name: String, addr: String, now: std::time::Instant) -> bool {
    let before = list.len();
    list.retain(|x| x.1 == addr || now.duration_since(x.2) < GONE_AFTER);
    let gone = list.len() != before;
    match list.iter_mut().find(|x| x.1 == addr) {
        Some(x) => {
            let back = now.duration_since(x.2) >= GONE_AFTER;
            let renamed = x.0 != name;
            x.0 = name;
            x.2 = now;
            gone || renamed || back
        }
        None => {
            list.push((name, addr, now));
            true
        }
    }
}

impl ConnState {
    pub(super) fn nets(&mut self) -> Vec<Net> {
        match &self.nets {
            Some((at, n)) if at.elapsed() < std::time::Duration::from_secs(1) => n.clone(),
            _ => {
                let n = networks();
                self.nets = Some((std::time::Instant::now(), n.clone()));
                n
            }
        }
    }
}

/// The devices to show: not this one (it hears itself on every network), the ones on the
/// USB cable first. True: reached through the cable.
pub(super) fn on_list(found: Vec<(String, String)>, nets: &[Net]) -> Vec<(String, String, bool)> {
    let own = |a: &str| nets.iter().any(|n| a.split(':').next() == Some(n.ip.to_string().as_str()));
    let mut out: Vec<_> = found.into_iter().filter(|(_, a)| !own(a)).map(|(n, a)| { let usb = nets.iter().any(|x| x.usb && x.reaches(&a)); (n, a, usb) }).collect();
    out.sort_by_key(|x| !x.2);
    out
}

pub(super) fn device_label(name: &str, addr: &str, usb: bool) -> String {
    if usb { format!("{name}  ({}, {addr})", tr("cabo USB")) } else { format!("{name}  ({addr})") }
}

/// The devices still announcing themselves: (name, address).
pub(super) fn still_there(found: &Found) -> Vec<(String, String)> {
    let now = std::time::Instant::now();
    found.lock().map(|l| l.iter().filter(|x| now.duration_since(x.2) < GONE_AFTER).map(|x| (x.0.clone(), x.1.clone())).collect()).unwrap_or_default()
}

/// Listen for leaders' and sync computers' announcements.
fn listen_beacons(leaders: Found, syncs: Found, ctx: egui::Context) {
    std::thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", BEACON_PORT)) else { return };
        let mut buf = [0u8; 512];
        while let Ok((n, from)) = sock.recv_from(&mut buf) {
            let msg = String::from_utf8_lossy(&buf[..n]).to_string();
            let mut it = msg.splitn(3, ' ');
            let list = match it.next() {
                Some("PALCO1") => &leaders,
                Some(crate::sync::BEACON) => &syncs,
                _ => continue,
            };
            let port = it.next().unwrap_or("48731");
            let name = it.next().unwrap_or(tr("Líder")).to_string();
            let addr = format!("{}:{port}", from.ip());
            let changed = list.lock().map(|mut l| heard(&mut l, name, addr, std::time::Instant::now())).unwrap_or(false);
            if changed {
                ctx.request_repaint();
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

// ------------------------------------------------------------ WebDAV

fn b64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in input.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

struct Dav {
    base: String,
    auth: String,
}

impl Dav {
    fn new(url: &str, user: &str, pass: &str) -> Self {
        let mut base = url.trim().to_string();
        if !base.ends_with('/') {
            base.push('/');
        }
        Dav { base, auth: format!("Basic {}", b64(format!("{user}:{pass}").as_bytes())) }
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(60)).build()
    }

    fn put(&self, name: &str, body: &[u8]) -> Result<(), String> {
        Self::agent().put(&format!("{}{}", self.base, name)).set("Authorization", &self.auth).send_bytes(body).map(|_| ()).map_err(|e| e.to_string())
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        match Self::agent().get(&format!("{}{}", self.base, name)).set("Authorization", &self.auth).call() {
            Ok(r) => {
                let mut v = Vec::new();
                std::io::Read::read_to_end(&mut r.into_reader(), &mut v).map_err(|e| e.to_string())?;
                Ok(Some(v))
            }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn exists(&self, name: &str) -> bool {
        Self::agent().head(&format!("{}{}", self.base, name)).set("Authorization", &self.auth).call().is_ok()
    }

    fn mkcol(&self, name: &str) {
        let _ = Self::agent().request("MKCOL", &format!("{}{}", self.base, name)).set("Authorization", &self.auth).call();
    }
}

const CLOUD_FILE: &str = "palco-biblioteca.json";

/// No password leaves the device: the cloud's, in the settings and in saved profiles.
pub fn strip_passwords(lib: &mut Library) {
    lib.settings.cloud_pass.clear();
    for (_, p) in &mut lib.profiles {
        p.cloud_pass.clear();
    }
}

use crate::sync::file_name;

/// Upload the library (without the cloud password, in the settings or in any saved
/// profile) and attached files not there yet.
fn cloud_send(dav: &Dav, mut lib: Library) -> Result<usize, String> {
    strip_passwords(&mut lib);
    let json = serde_json::to_vec_pretty(&lib).map_err(|e| e.to_string())?;
    dav.put(CLOUD_FILE, &json)?;
    dav.mkcol("anexos/");
    let mut n = 0;
    for s in &lib.songs {
        for f in &s.files {
            let name = format!("anexos/{}", file_name(&f.path));
            if !dav.exists(&name) {
                if let Ok(b) = std::fs::read(&f.path) {
                    dav.put(&name, &b)?;
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}

/// Download the library and the attached files missing here.
fn cloud_get(dav: &Dav, have: &std::collections::HashSet<String>) -> Result<(Library, Vec<(String, Vec<u8>)>), String> {
    let bytes = dav.get(CLOUD_FILE)?.ok_or(tr("ainda não há biblioteca na nuvem"))?;
    let lib: Library = serde_json::from_slice(&bytes).map_err(|e| crate::tf!("ficheiro da nuvem ilegível: {e}"))?;
    let mut files = Vec::new();
    for s in &lib.songs {
        for f in &s.files {
            let name = file_name(&f.path);
            // a tablet doesn't want the recordings, from the cloud either
            let wanted = crate::sync::KEEPS_AUDIO || !crate::sync::is_audio(&name);
            if wanted && !have.contains(&name) {
                if let Ok(Some(b)) = dav.get(&format!("anexos/{name}")) {
                    files.push((name, b));
                }
            }
        }
    }
    Ok((lib, files))
}

/// Add what the other library has and this one doesn't: songs (by text),
/// sets and folders (by name). Returns how many were added.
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
                    transpose: self.song_transpose(&song),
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

    /// Start hearing the other devices' announcements (once), and keep the
    /// list on screen up to date while a panel shows it.
    pub(super) fn listen_for_devices(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        if !self.conn.beacon_listen {
            self.conn.beacon_listen = true;
            listen_beacons(self.conn.leaders.clone(), self.conn.sync_servers.clone(), ctx.clone());
        }
    }

    /// Become the leader: the other devices show what this one shows.
    pub(super) fn band_lead(&mut self, now: f64) {
        if self.conn.role != 0 {
            return;
        }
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

    /// Follow the leader at `addr`.
    pub(super) fn band_follow(&mut self, addr: String) {
        if self.conn.role != 0 {
            self.band_stop();
        }
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.conn.inbox = Some(start_follower(addr.clone(), stop.clone()));
        self.conn.follower_stop = Some(stop);
        self.conn.role = 2;
        self.conn.status = crate::tf!("A ligar a {addr}…");
    }

    /// Stop leading or following.
    pub(super) fn band_stop(&mut self) {
        for s in [self.conn.leader_stop.take(), self.conn.follower_stop.take()].into_iter().flatten() {
            s.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.conn.leader_clients = None;
        self.conn.inbox = None;
        self.conn.role = 0;
        self.conn.follow_key = None;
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
        self.page = st.page;
        self.sheet.half = st.half;
        if (self.scroll_offset - st.scroll).abs() > 5.0 {
            self.scroll_to = Some(st.scroll);
        }
        // the leader's key, while following (a transposing instrument still adds its own)
        self.conn.follow_key = Some((id, st.transpose));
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
                    self.band_lead(now);
                }
                group_label(ui, tr("Seguir um líder"));
                self.listen_for_devices(ui.ctx());
                let nets = self.conn.nets();
                let leaders = on_list(still_there(&self.conn.leaders), &nets);
                let mut pick = None;
                for (name, addr, usb) in &leaders {
                    if menu_row(ui, &device_label(name, addr, *usb), tr("Seguir")).clicked() {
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
                    self.band_follow(addr);
                }
            }
            1 => {
                card(ui, |ui| {
                    ui.label(RichText::new(tr("Este aparelho é o líder")).size(18.0).strong().color(APP_COLOR));
                    ui.label(crate::tf!("Endereço: {ip}"));
                    ui.label(crate::tf!("{} aparelho(s) a seguir", self.conn.followers));
                });
                if primary_button(ui, tr("Parar de liderar"), SECONDARY) {
                    self.band_stop();
                }
            }
            _ => {
                card(ui, |ui| {
                    ui.label(RichText::new(tr("A seguir o líder")).size(18.0).strong().color(APP_COLOR));
                    ui.label(&self.conn.status);
                });
                if primary_button(ui, tr("Deixar de seguir"), SECONDARY) {
                    self.band_stop();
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
        let s = &self.lib.settings;
        if s.cloud_url.trim().is_empty() {
            self.conn.cloud_status = tr("Falta o endereço da pasta").into();
            return;
        }
        let dav = Dav::new(&s.cloud_url, &s.cloud_user, &s.cloud_pass);
        let lib = self.lib.clone();
        let have: std::collections::HashSet<String> = self.lib.songs.iter().flat_map(|s| s.files.iter().map(|f| file_name(&f.path))).collect();
        let (tx, rx) = channel();
        self.conn.cloud_rx = Some(rx);
        self.conn.cloud_status = tr("A sincronizar…").into();
        std::thread::spawn(move || {
            let r = match what {
                1 => cloud_send(&dav, lib).map(CloudDone::Sent),
                _ => cloud_get(&dav, &have).map(|(l, f)| CloudDone::Got(Box::new(l), f, what == 3)),
            };
            let _ = tx.send(r);
        });
    }

    fn cloud_finished(&mut self, r: Result<CloudDone, String>, now: f64) {
        match r {
            Err(e) => {
                self.conn.cloud_status = crate::tf!("Erro: {e}");
                self.toast(crate::tf!("Nuvem: {e}"), now);
            }
            Ok(CloudDone::Sent(n)) => {
                self.conn.cloud_status = crate::tf!("Enviado ({} ficheiro(s) novo(s)) — {}", n, library::format_date_time(library::unix_now()));
                self.toast(tr("Biblioteca enviada para a nuvem"), now);
            }
            Ok(CloudDone::Got(other, files, replace)) => {
                let dir = self.files_dir.clone().unwrap_or_else(|| std::env::temp_dir().join("palco-anexos"));
                let _ = std::fs::create_dir_all(&dir);
                for (name, bytes) in &files {
                    let _ = std::fs::write(dir.join(name), bytes);
                }
                if replace {
                    if let Some(d) = &self.export_dir {
                        let _ = std::fs::create_dir_all(d);
                        let _ = std::fs::write(d.join("palco-antes-da-nuvem.json"), serde_json::to_string_pretty(&self.lib).unwrap_or_default());
                    }
                    self.sheet.forget();
                    let keep = self.lib.settings.clone();
                    let mut l = *other;
                    for s in &mut l.songs {
                        for f in &mut s.files {
                            f.path = dir.join(file_name(&f.path)).to_string_lossy().into_owned();
                        }
                    }
                    l.settings = keep;
                    self.lib = l;
                    self.active_set = None;
                    self.paused_set = None;
                    if let Some(id) = self.lib.songs.first().map(|s| s.id) {
                        self.open_song(id, now);
                    }
                    self.conn.cloud_status = tr("Biblioteca trazida da nuvem").into();
                } else {
                    // three-way, like the tablet sync: a song changed on one side is
                    // changed on the other (not doubled), one deleted stays deleted
                    let mut other = *other;
                    crate::sync::ensure_uids(&mut self.lib);
                    crate::sync::ensure_uids(&mut other);
                    let key = format!("cloud:{}", self.lib.settings.cloud_url.trim());
                    let base = self.lib.sync_bases.get(&key).cloned().unwrap_or_default();
                    let (merged, new_base, sum) = crate::sync::merge(&crate::sync::to_wire(&self.lib), &crate::sync::to_wire(&other), &base);
                    self.apply_synced(&merged, &dir, now);
                    self.lib.sync_bases.insert(key, new_base);
                    self.conn.cloud_status = crate::tf!("Da nuvem: {} novo(s) ou mudado(s), {} apagado(s)", sum.to_computer, sum.deleted);
                    // and send the result back
                    self.cloud_start(1);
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
        ui.label(RichText::new(tr("\"Juntar\" acrescenta as músicas e alinhamentos que faltam de cada lado; nada é apagado. \"Substituir\" guarda antes uma cópia da biblioteca deste aparelho.")).size(12.0).color(DARK_LABEL));
        let _ = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The computer hears itself on WiFi, VirtualBox and the cable: none of those is a device to
    /// pick. The one on the tablet's cable is marked and comes first.
    #[test]
    fn the_list_leaves_this_device_out_and_marks_the_cable() {
        let net = |ip: [u8; 4], usb| Net { ip: ip.into(), mask: [255, 255, 255, 0].into(), usb };
        let nets = [net([192, 168, 1, 118], false), net([10, 54, 9, 130], true)];
        assert_eq!(nets[1].broadcast(), Ipv4Addr::new(10, 54, 9, 255));
        let found = ["192.168.1.118:48732", "192.168.1.98:48732", "10.54.9.130:48732", "10.54.9.9:48732"].map(|a| ("PC".to_string(), a.to_string()));
        let list: Vec<_> = on_list(found.to_vec(), &nets).into_iter().map(|(_, a, u)| (a, u)).collect();
        assert_eq!(list, [("10.54.9.9:48732".to_string(), true), ("192.168.1.98:48732".to_string(), false)]);
        assert!(usb_name("rndis0") && usb_name("ncm0") && !usb_name("wlan0"));
    }

    /// A state that arrives in two pieces, 1.5 s apart, is still read whole.
    #[test]
    fn a_device_that_stops_announcing_leaves_the_list() {
        let t0 = std::time::Instant::now();
        let at = |s: u64| t0 + std::time::Duration::from_secs(s);
        let mut l = Vec::new();
        assert!(heard(&mut l, "Teclas".into(), "10.0.0.2:48731".into(), at(0)));
        assert!(!heard(&mut l, "Teclas".into(), "10.0.0.2:48731".into(), at(2)));
        assert!(heard(&mut l, "Piano".into(), "10.0.0.2:48731".into(), at(4)));
        assert!(heard(&mut l, "PC".into(), "10.0.0.3:48731".into(), at(5)));
        assert!(heard(&mut l, "PC".into(), "10.0.0.3:48731".into(), at(14)));
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["PC"]);
    }

    #[test]
    fn a_band_message_in_pieces_is_not_lost() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        let st = BandState { title: "Uma".into(), transpose: 3, ..Default::default() };
        let line = serde_json::to_string(&st).unwrap() + "\n";
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (a, b) = line.split_at(line.len() / 2);
            s.write_all(a.as_bytes()).unwrap();
            s.flush().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1500));
            s.write_all(b.as_bytes()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
        });
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rx = start_follower(addr, stop.clone());
        let got = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("the message");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!((got.title.as_str(), got.transpose), ("Uma", 3));
    }

    #[test]
    fn no_password_goes_to_the_cloud() {
        let mut lib = Library::default();
        lib.settings.cloud_pass = "segredo".into();
        let mut p = lib.settings.clone();
        p.cloud_pass = "outro".into();
        lib.profiles.push(("Banda".into(), p));
        strip_passwords(&mut lib);
        let json = serde_json::to_string(&lib).unwrap();
        assert!(!json.contains("segredo") && !json.contains("outro"));
    }

    /// The cloud merge is the tablet's three-way one: an edit is not a second song,
    /// a song deleted here does not come back from the cloud.
    #[test]
    fn cloud_merge_keeps_edits_and_deletions() {
        let mut here = Library::default();
        let a = here.add_song("Uma\n\n[C]la\n".into());
        here.add_song("Duas\n\n[G]la\n".into());
        crate::sync::ensure_uids(&mut here);
        // first sync: the cloud gets the same
        let (_, base, _) = crate::sync::merge(&crate::sync::to_wire(&here), &crate::sync::to_wire(&here), &Default::default());
        let cloud = here.clone();
        // here: the first is edited, the second deleted
        here.song_mut(a).unwrap().text = "Uma\n\n[D]la\n".into();
        let b = here.songs[1].id;
        here.delete_song(b);
        let (merged, _, _) = crate::sync::merge(&crate::sync::to_wire(&here), &crate::sync::to_wire(&cloud), &base);
        assert_eq!(merged.songs.len(), 1);
        assert!(merged.songs[0].song.text.contains("[D]"));
    }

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
    fn base64() {
        assert_eq!(b64(b"ana:segredo"), "YW5hOnNlZ3JlZG8=");
        assert_eq!(b64(b"a"), "YQ==");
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
