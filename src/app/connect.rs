//! Connections: band devices following a leader on the same WiFi
//! (MobileSheets "Device Groups", "Let leader device load songs and
//! setlists"; SongbookPro "Quick Connect", "Active devices"), MIDI (both apps:
//! "MIDI Events", "Fired on song load", pedals) and the WebDAV copy of the
//! library (SongbookPro "Backup & Sync", "Sync.WebDav").

use super::leader::Leader;
use super::nets::{device_label, Found, Net};
use super::panels::primary_button;
use super::*;
use crate::cloud::{self, Dav};
use crate::sync::{self, file_name};
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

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
    pub(super) ports: super::nets::Ports,
    // band
    pub role: u8, // 0 off, 1 leader, 2 follower
    pub leader: Option<Leader>,
    pub last_sent: Option<BandState>,
    pub inbox: Option<Receiver<BandState>>,
    pub follower_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// the connection to the leader is there, and what it said has been shown
    pub(super) leader_up: Arc<std::sync::atomic::AtomicBool>,
    pub(super) joined: bool,
    pub(super) leader_addr: String,
    pub leaders: Found,
    /// computers offering to sync
    pub computers: Found,
    pub(super) beacon_listen: bool,
    /// this device's networks and when they were looked up
    pub(super) nets: Option<(std::time::Instant, Vec<Net>)>,
    pub ip_text: String,
    pub take_songs: bool,
    /// how much came since following began (`MAX_TAKEN`)
    pub taken: usize,
    pub status: String,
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
    /// what would have gone out
    #[cfg(test)]
    pub midi_sent: Vec<Vec<u8>>,
    pub midi_devices: Vec<String>,
    pub midi_learn: u8, // 0 no, 1 next, 2 previous
    pub midi_last: String,
    // cloud
    pub(super) cloud_rx: Option<Receiver<Result<CloudDone, String>>>,
    pub cloud_status: String,
    /// what the person should know about the last sync (changes made on two devices)
    pub cloud_note: String,
    /// address of the sync under way
    cloud_server: String,
    /// the send that ends a sync is being started
    joining: bool,
    cloud_started: bool,
    /// the login could not be saved yet
    pub login_pending: bool,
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

/// New songs taken from a leader before asking again: 5 MB, or 300 songs.
const MAX_TAKEN: usize = 5 << 20;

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
                    // a system exclusive message (F0) takes its own end (F7)
                    let end = b == 0xF7 && msg.first() == Some(&0xF0);
                    if b >= 0x80 && !msg.is_empty() && !end {
                        break;
                    }
                    msg.push(b);
                    i += 1;
                    if end {
                        break;
                    }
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
        self.band_check(now);
        // leader: send the state when it changes
        if self.conn.role == 1 {
            if let Some(song) = self.current_song() {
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
                if let Some(leader) = self.conn.leader.as_ref().filter(|_| self.conn.last_sent.as_ref() != Some(&st)) {
                    leader.send(st.clone());
                    self.conn.last_sent = Some(st);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        // follower: show what the leader shows
        if self.conn.role == 2 {
            // what fits in the channel, and no more: a flood must not hold the screen
            let last = self.conn.inbox.as_ref().and_then(|rx| rx.try_iter().take(32).last());
            if let Some(st) = last {
                self.follow(st, now);
            } else if self.conn.joined && !self.conn.leader_up.load(std::sync::atomic::Ordering::Relaxed) {
                self.conn.joined = false;
                self.conn.status = crate::tf!("O líder deixou de responder. A ligar outra vez a {}…", self.conn.leader_addr);
                self.toast(self.conn.status.clone(), now);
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
        let done = self.conn.cloud_rx.as_ref().and_then(|rx| match rx.try_recv() {
            Err(TryRecvError::Disconnected) => Some(Err(tr("a sincronização parou a meio").into())),
            r => r.ok(),
        });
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
                if self.lib.may_sync_alone() {
                    self.cloud_start(2);
                } else {
                    self.toast(tr("Para sincronizar ao abrir, carregue primeiro uma vez em \"Sincronizar\", nas definições da nuvem."), now);
                }
            }
            let channel = self.lib.settings.midi_channel;
            if self.lib.settings.midi_next.is_some() || self.lib.settings.midi_prev.is_some() || self.lib.songs.iter().any(|s| !midi_messages(&s.text, channel).is_empty()) {
                self.midi_start();
            }
            if let Some(song) = self.current_song() {
                self.midi_song_opened(&song);
            }
        }
    }

    pub(super) fn follow(&mut self, st: BandState, now: f64) {
        let following = crate::tf!("A seguir {}", if st.from.is_empty() { tr("o líder") } else { &st.from });
        let before = std::mem::replace(&mut self.conn.status, following);
        // the clocks of two devices may not agree: the time only tells an old message on joining
        let joined = std::mem::replace(&mut self.conn.joined, true);
        if let Some((at, m)) = &st.msg {
            // show each message once, and not an old one found on joining
            if *at != self.conn.seen_msg {
                self.conn.seen_msg = *at;
                if joined || library::unix_now().abs_diff(*at) < 60 {
                    self.show_flash(m.chars().take(200).collect(), now);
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
                    let m = self.meta_of(s); // kept: this runs at each step of a scroll
                    m.title.eq_ignore_ascii_case(&st.title) && m.artist.eq_ignore_ascii_case(&st.artist)
                })
            })
            .map(|s| s.id);
        // Charge at least one of the 300 slots, and check the whole song before adding it.
        let cost = st.text.len().max(MAX_TAKEN / 300);
        let id = match found {
            Some(id) => id,
            None if self.conn.take_songs && self.conn.taken + cost > MAX_TAKEN => {
                self.conn.status = tr("O líder já enviou muitas músicas novas. Para receber mais, deixe de seguir e volte a seguir.").into();
                self.not_shown(&before, now);
                return;
            }
            None if self.conn.take_songs => {
                self.conn.taken += cost;
                self.dirty = true;
                self.lib.add_song(st.text.clone())
            }
            None => {
                self.conn.status = crate::tf!("O líder está em \"{}\", que não existe neste aparelho", st.title);
                self.not_shown(&before, now);
                return;
            }
        };
        if self.current != Some(id) {
            self.pause_set();
            self.open_song(id, now);
        }
        self.conn.lead_key = Some((id, st.text, st.transpose));
        // numbers from the network: no song has this many pages
        self.page = st.page.min(9_999);
        self.sheet.half = st.half;
        if (self.scroll_offset - st.scroll).abs() > 5.0 {
            self.scroll_to = Some(st.scroll);
        }
    }

    /// The leader's song is not on screen: said once over the page, where the player looks.
    fn not_shown(&mut self, before: &str, now: f64) {
        if self.conn.status != before {
            self.toast(self.conn.status.clone(), now);
        }
    }

    pub(super) fn band_panel(&mut self, ui: &mut Ui, now: f64) {
        ui.label(RichText::new(tr("Os aparelhos da banda, na mesma rede WiFi, mostram a mesma música e a mesma página que o líder.")).color(DARK_LABEL));
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Nome deste aparelho"));
            if ui.add(egui::TextEdit::singleline(&mut self.lib.settings.band_name).margin(FIELD_MARGIN).hint_text(tr("ex.: Teclas")).desired_width(160.0)).changed() {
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
                let leaders = self.conn.leaders_near();
                let mut pick = None;
                for (name, addr, usb) in &leaders {
                    if menu_row(ui, &device_label(name, addr, *usb), tr("Seguir")).clicked() {
                        pick = Some(addr.clone());
                    }
                }
                if leaders.is_empty() {
                    ui.label(RichText::new(tr("À procura de líderes na rede…")).size(12.0).color(DARK_LABEL));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.conn.ip_text).margin(FIELD_MARGIN).hint_text(tr("ou o endereço do líder (ex.: 192.168.1.20)")).desired_width(260.0));
                    if ui.button(tr("Seguir")).clicked() && !self.conn.ip_text.trim().is_empty() {
                        let value=self.conn.ip_text.trim();
                        pick=Some(crate::invite::address(value).map(|a|a.to_string()).unwrap_or_else(||value.to_string()));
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
                    if let Ok(addr) = ip.parse::<std::net::Ipv4Addr>() {
                        if addr.is_private() {
                            let (area,_) = ui.allocate_exact_size(vec2(198.,198.),Sense::hover());
                            let p=ui.painter();
                            p.rect_filled(area,0,Color32::WHITE);
                            for (y,row) in crate::invite::matrix(addr).iter().enumerate(){
                                for (x,on) in row.iter().enumerate(){
                                    if *on {
                                        let pos=area.min+vec2((4+x) as f32,(4+y) as f32)*6.;
                                        p.rect_filled(Rect::from_min_size(pos,vec2(6.,6.)),0,Color32::BLACK);
                                    }
                                }
                            }
                            ui.label(tr("Leia o QR com a câmara e confirme em Seguir."));
                        }
                    }
                    ui.label(crate::tf!("{} aparelho(s) a seguir", self.conn.leader.as_ref().map(Leader::followers).unwrap_or(0)));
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
        if self.conn.midi_started || self.shot_mode {
            return;
        }
        self.conn.midi_started = true;
        if cfg!(test) {
            return; // no real device in a test
        }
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
        #[cfg(test)]
        self.conn.midi_sent.push(msg.to_vec());
        #[cfg(target_os = "android")]
        crate::ime::midi::send(msg);
        #[cfg(not(target_os = "android"))]
        for c in &mut self.conn.midi_out {
            let _ = c.send(msg);
        }
    }

    /// A song opened: send its "MIDI:" messages (program changes...).
    pub(super) fn midi_song_opened(&mut self, song: &Song) {
        let msgs = midi_messages(&song.text, self.lib.settings.midi_channel);
        // not while the app is still being made
        if !msgs.is_empty() && self.conn.cloud_started {
            self.midi_start();
        }
        if self.conn.midi_started {
            msgs.iter().for_each(|m| self.midi_send(m));
        }
    }

    pub(super) fn on_midi(&mut self, msg: &[u8], now: f64) {
        let Some(t) = midi_trigger(msg) else { return };
        self.conn.midi_last = trigger_name(t);
        match self.conn.midi_learn {
            1 => {
                self.lib.settings.midi_next = Some(t);
                // one pedal does one thing
                self.lib.settings.midi_prev = self.lib.settings.midi_prev.filter(|p| *p != t);
                self.conn.midi_learn = 0;
                self.dirty = true;
                self.toast(crate::tf!("Avançar: {}", trigger_name(t)), now);
            }
            2 => {
                self.lib.settings.midi_prev = Some(t);
                self.lib.settings.midi_next = self.lib.settings.midi_next.filter(|p| *p != t);
                self.conn.midi_learn = 0;
                self.dirty = true;
                self.toast(crate::tf!("Recuar: {}", trigger_name(t)), now);
            }
            // The song behind the home screen is not being read.
            _ if self.desk.mode == desk::Mode::Home => {}
            _ => {
                if Some(t) == self.lib.settings.midi_next {
                    self.turn_or_scroll(1, now);
                } else if Some(t) == self.lib.settings.midi_prev {
                    self.turn_or_scroll(-1, now);
                }
            }
        }
    }

    /// Like a page-turn pedal: pages in page/sheet view, else down (or up) the song, and at
    /// its end the next (or previous) one.
    fn turn_or_scroll(&mut self, dir: i32, now: f64) {
        if self.sheet.active || self.page_mode_on() {
            self.turn_page(dir, now);
        } else if dir > 0 {
            self.scroll_on(now);
        } else if self.scroll_to.unwrap_or(self.scroll_offset) > 1.0 {
            self.glide_by(-self.view_h * self.s().scroll_percentage);
        } else {
            self.step_song(-1, now);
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
                ui.horizontal_wrapped(|ui| {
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
            ui.horizontal_wrapped(|ui| {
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
        if crate::login::unclear(&s.cloud_url) {
            self.conn.cloud_status = tr("Escreva o utilizador e a palavra-passe nos campos próprios, e não dentro do endereço.").into();
            return;
        }
        if !self.lib.settings.password_fits() {
            self.dirty = true;
            self.conn.cloud_status = tr("O endereço mudou de servidor: escreva outra vez a palavra-passe.").into();
            return;
        }
        let s = &self.lib.settings;
        let dav = Dav::new(&s.cloud_url, &s.cloud_user, &s.cloud_pass);
        // here only once it answers: a mistyped address must not make this device forget
        self.conn.cloud_server = s.cloud_url.clone();
        let mut lib = self.lib.clone();
        lib.use_server(&self.conn.cloud_server);
        let dir = self.files_dir();
        let (tx, rx) = channel();
        self.conn.cloud_rx = Some(rx);
        self.conn.cloud_status = tr("A sincronizar…").into();
        std::thread::spawn(move || {
            let r = match what {
                1 => cloud::send(&dav, &lib).map(CloudDone::Sent),
                _ => cloud::get(&dav, &dir).and_then(|got| match got {
                    Some((l, failed)) => Ok(CloudDone::Got(Box::new(l), failed, what == 3)),
                    // the first sync of all: nothing to join, and ours goes there. What was seen
                    // on the last server is forgotten only if it gets there: the address may be wrong
                    None if what == 2 => cloud::send(&dav, &lib).map(CloudDone::Sent),
                    None => Err(tr("ainda não há biblioteca na nuvem").into()),
                }),
            };
            let _ = tx.send(r);
        });
    }

    fn files_failed(&mut self, names: &[String]) {
        if !names.is_empty() {
            self.add_cloud_note(crate::tf!("Ficheiros que não passaram (demasiado grandes ou sem espaço?): {}", names.join(", ")));
        }
    }

    pub(super) fn add_cloud_note(&mut self, text: String) {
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
                self.lib.use_server(&self.conn.cloud_server);
                sync::mark_synced(&mut self.lib, &sent.versions);
                self.files_failed(&sent.failed);
                if sent.made_folder {
                    self.add_cloud_note(tr("A pasta não existia no servidor e foi criada.").into());
                }
                self.dirty = true;
                self.conn.cloud_status = crate::tf!("Enviado ({} ficheiro(s) novo(s)) — {}", n, library::format_date_time(library::unix_now()));
                self.toast(tr("Biblioteca enviada para a nuvem"), now);
            }
            Ok(CloudDone::Got(other, failed, replace)) => {
                let dir = self.files_dir();
                self.files_failed(&failed);
                let mut l;
                if replace {
                    if let Err(e) = self.keep_copy("palco-antes-da-nuvem.json") {
                        self.conn.cloud_status = crate::tf!("Nada foi trocado: não consegui guardar antes a biblioteca atual ({e})");
                        return;
                    }
                    l = *other;
                    for f in l.songs.iter_mut().chain(l.trash.iter_mut().map(|t| &mut t.song)).flat_map(|s| &mut s.files) {
                        f.path = dir.join(file_name(&f.path)).to_string_lossy().into_owned();
                    }
                    l.settings = self.lib.settings.clone();
                    crate::names::align(&mut self.lib, &mut l, false);
                    l.lan_bases = self.lib.lan_bases.clone();
                    l.take_local_history(&mut self.lib);
                    l.synced_with.clear();
                    l.use_server(&self.conn.cloud_server);
                    let held = sync::versions(&l);
                    sync::mark_synced(&mut l, &held);
                    self.conn.cloud_status = tr("Biblioteca trazida da nuvem").into();
                } else {
                    let mut joined = self.lib.clone();
                    joined.use_server(&self.conn.cloud_server);
                    let o = sync::merge(&mut joined, &other, &dir);
                    if o.updated + o.removed > 0 {
                        // what changes or goes stays in a copy
                        if let Err(e) = self.keep_copy("palco-antes-da-nuvem.json") {
                            self.conn.cloud_status = crate::tf!("Nada foi trocado: não consegui guardar antes a biblioteca atual ({e})");
                            return;
                        }
                    }
                    l = joined;
                    self.conn.cloud_status = crate::tf!("Da nuvem: {} novo(s), {} atualizado(s), {} apagado(s)", o.added, o.updated, o.removed);
                    if o.conflicts > 0 {
                        self.add_cloud_note(crate::tf!("{} mudado(s) aqui e noutro aparelho: ficou a versão deste. A outra está na Reciclagem (músicas) ou num alinhamento com \"(2)\" no nome.", o.conflicts));
                    }
                }
                self.replace_joined(l, now);
                // on disk before anything is sent: once the cloud has our version, the other
                // one of a conflict is only in this library's Trash
                if let Err(e) = self.save_now() {
                    self.conn.cloud_status = crate::tf!("Não consegui guardar a biblioteca: {e}");
                    self.toast(self.conn.cloud_status.clone(), now);
                    return;
                }
                // and send back what only this device has, unless the address was edited meanwhile
                if !replace && self.lib.settings.cloud_url == self.conn.cloud_server {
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
        ch |= ui.add(egui::TextEdit::singleline(&mut s.cloud_url).margin(FIELD_MARGIN).hint_text("https://servidor/remote.php/dav/files/utilizador/Palco/").desired_width(f32::INFINITY)).changed();
        ui.horizontal(|ui| {
            ch |= ui.add(egui::TextEdit::singleline(&mut s.cloud_user).margin(FIELD_MARGIN).hint_text(tr("utilizador")).desired_width(160.0)).changed();
            if ui.add(egui::TextEdit::singleline(&mut s.cloud_pass).margin(FIELD_MARGIN).hint_text(tr("palavra-passe de aplicação")).password(true).desired_width(180.0)).changed() {
                s.password_typed();
                ch = true;
            }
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
    use super::super::follower::start_follower;
    use std::io::Write;
    use std::net::TcpListener;

    /// A state that arrives in two pieces, 1.5 s apart, is still read whole.
    #[test]
    fn a_band_message_in_pieces_is_not_lost() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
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
        let rx = start_follower(addr, stop.clone(), Default::default());
        let got = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("the message");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!((got.title.as_str(), got.transpose), ("Uma", 3));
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
    fn another_server_never_gets_the_password() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let mut h = crate::app::tests::app();
        let app = h.state_mut();
        let s = &mut app.lib.settings;
        (s.cloud_url, s.cloud_pass, s.cloud_auto) = ("https://nuvem.pt/".into(), "SEGREDO".into(), true);
        s.password_typed();
        app.lib.use_server("https://nuvem.pt/");
        app.lib.settings.cloud_url = format!("http://{}/", l.local_addr().unwrap());
        assert!(!app.lib.may_sync_alone());
        app.cloud_start(2);
        assert!(app.conn.cloud_rx.is_none() && app.lib.settings.cloud_pass.is_empty());
        assert!(l.accept().is_err(), "nobody was called");
    }

    #[test]
    fn a_leader_cannot_fill_the_library() {
        let mut h = crate::app::tests::app();
        let app = h.state_mut();
        app.follow(BandState { msg: Some((library::unix_now(), "a ".repeat(500_000))), ..Default::default() }, 0.0);
        assert!(app.flash.as_ref().is_some_and(|f| f.0.len() == 200 && f.1 < 60.0));
        app.conn.take_songs = true;
        let before = app.lib.songs.len();
        for n in 0..299 {
            app.follow(BandState { title: format!("N{n}"), text: format!("N{n}\n"), ..Default::default() }, 0.0);
        }
        app.follow(BandState { title: "Long".into(), text: "Long\n".repeat(5000), ..Default::default() }, 0.0);
        assert_eq!(app.lib.songs.len() - before, 299);
        for title in ["Last", "Extra"] {
            app.follow(BandState { title: title.into(), text: format!("{title}\n"), ..Default::default() }, 0.0);
        }
        assert_eq!(app.lib.songs.len() - before, 300);
    }

    #[test]
    fn a_mistyped_address_changes_nothing() {
        let mut h = crate::app::tests::app();
        let app = h.state_mut();
        app.lib.use_server("https://nuvem.pt/");
        app.lib.songs[0].synced = Some(7);
        app.lib.settings.cloud_url = "http://127.0.0.1:9/engano".into();
        app.cloud_start(2);
        app.cloud_finished(Err("não responde".into()), 0.0);
        assert_eq!((app.lib.songs[0].synced, app.lib.synced_with.as_str()), (Some(7), "https://nuvem.pt"));
        // another folder that does answer is another story
        app.cloud_finished(Ok(CloudDone::Got(Box::default(), Vec::new(), false)), 0.0);
        assert_eq!((app.lib.songs[0].synced, app.lib.synced_with.as_str()), (None, "http://127.0.0.1:9/engano"));
    }

    #[test]
    fn nothing_is_sent_before_what_came_is_saved() {
        let not_a_folder = std::env::temp_dir().join(format!("palco-test-{}", sync::new_uid()));
        std::fs::write(&not_a_folder, "").unwrap();
        for (file, sent) in [(not_a_folder.join("library.json"), false), (not_a_folder.with_extension("json"), true)] {
            let mut h = crate::app::tests::app();
            let app = h.state_mut();
            app.data_file = Some(file);
            app.lib.settings.cloud_url = "http://127.0.0.1:9/".into();
            app.conn.cloud_server = app.lib.settings.cloud_url.clone();
            app.cloud_finished(Ok(CloudDone::Got(Box::default(), Vec::new(), false)), 0.0);
            assert_eq!(app.conn.cloud_rx.is_some(), sent);
        }
    }

    #[test]
    fn an_address_edited_during_a_sync_gets_nothing() {
        let mut h = crate::app::tests::app();
        let app = h.state_mut();
        app.conn.cloud_server = "https://nuvem.pt/".into();
        app.lib.settings.cloud_url = "http://ana:CHAVE@127.0.0.1:9/".into();
        app.cloud_finished(Ok(CloudDone::Got(Box::default(), Vec::new(), false)), 0.0);
        assert!(app.conn.cloud_rx.is_none());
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
