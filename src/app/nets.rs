//! The networks this device is on (Wi-Fi, cable, a tablet's USB cable), and the devices that
//! announce themselves there.

use super::connect::{ConnState, BEACON_PORT};
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
        host(addr).parse::<Ipv4Addr>().is_ok_and(|a| u32::from(a) & mask == u32::from(self.ip) & mask)
    }
}

/// An address without its port.
pub(super) fn host(addr: &str) -> &str {
    addr.split(':').next().unwrap_or_default()
}

/// Android names the network of the cable rndis0, usb0 or ncm0.
fn usb_name(name: &str) -> bool {
    ["rndis", "usb", "ncm"].iter().any(|p| name.starts_with(p))
}

/// All the networks this device is on now.
fn networks() -> Vec<Net> {
    let Ok(list) = if_addrs::get_if_addrs() else { return Vec::new() };
    list.iter()
        .filter_map(|i| match &i.addr {
            if_addrs::IfAddr::V4(v) if !v.ip.is_loopback() && !v.ip.is_link_local() && !v.ip.is_unspecified() => Some(Net { ip: v.ip, mask: v.netmask, usb: usb_name(&i.name) }),
            _ => None,
        })
        .collect()
}

/// Tell the others this device is here. A plain broadcast leaves through one network card only,
/// often the wrong one (VirtualBox's, or the Wi-Fi when the tablet is on the USB cable), so it
/// is sent from every address this device has, to that network's own broadcast address.
pub(super) fn announce(msg: &str, port: u16) {
    if cfg!(test) {
        return; // the tests stay on this computer
    }
    let send = |from: Ipv4Addr, to: Ipv4Addr| {
        if let Ok(s) = UdpSocket::bind((from, 0)) {
            let _ = s.set_broadcast(true);
            let _ = s.send_to(msg.as_bytes(), (to, port));
        }
    };
    send(Ipv4Addr::UNSPECIFIED, Ipv4Addr::BROADCAST);
    for n in networks() {
        send(n.ip, Ipv4Addr::BROADCAST);
        send(n.ip, n.broadcast());
    }
}

/// Where this device waits for others, and finds them when an address does not say.
#[derive(Clone, Copy)]
pub(super) struct Ports {
    pub band: u16,
    pub sync: u16,
    pub screen: u16,
}

impl Default for Ports {
    fn default() -> Self {
        Ports { band: super::connect::LINK_PORT, sync: crate::lan::PORT, screen: super::present::PRESENT_PORT }
    }
}

/// "192.168.1.20" with `port`; an address that names one keeps it.
pub(super) fn with_port(addr: &str, port: u16) -> String {
    if addr.contains(':') { addr.to_string() } else { format!("{addr}:{port}") }
}

/// Connect to `target` ("address:port"), at whichever of its addresses answers: a name may
/// have several, and the first is often the IPv6 one, where Palco does not listen.
pub(super) fn call(target: &str, patience: Duration) -> std::io::Result<TcpStream> {
    let mut last = std::io::ErrorKind::AddrNotAvailable.into();
    for a in target.to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, patience) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// How often the threads that wait for somebody look again (the tests are in a hurry).
pub(super) const LOOK: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 200 });

/// How the opening of a port goes, told by its thread to the screen.
#[derive(Clone, Default)]
pub(crate) struct Gate(Arc<Mutex<Opening>>);

#[derive(Default)]
enum Opening {
    #[default]
    Waiting,
    Open,
    Failed(String),
}

impl Gate {
    fn set(&self, to: Opening) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = to;
    }

    /// Why it did not open.
    pub(super) fn trouble(&self) -> Option<String> {
        match &*self.0.lock().unwrap_or_else(|e| e.into_inner()) {
            Opening::Failed(e) => Some(e.clone()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn is_open(&self) -> bool {
        matches!(*self.0.lock().unwrap(), Opening::Open)
    }
}

/// A port to wait for other devices at.
pub(super) struct Port {
    port: u16,
    /// none yet: somebody still has it
    listener: Option<TcpListener>,
    pub gate: Gate,
}

fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind((if cfg!(test) { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }, port))
}

/// Wait for other devices at `port`. Turned off and on again, the port takes a moment to be
/// free: then `Port::open` goes on trying, away from the screen.
pub(super) fn listen(port: u16) -> Result<Port, String> {
    let listener = match bind(port) {
        Ok(l) => Some(l),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => None,
        Err(e) => return Err(crate::tf!("porta {port} ocupada: {e}")),
    };
    let gate = Gate::default();
    if listener.is_some() {
        gate.set(Opening::Open);
    }
    Ok(Port { port, listener, gate })
}

impl Port {
    #[cfg(test)]
    pub(super) fn of(l: TcpListener) -> Port {
        Port { port: l.local_addr().unwrap().port(), listener: Some(l), gate: Gate::default() }
    }

    /// On the thread that will answer. None: turned off meanwhile, or the gate says why not.
    pub(super) fn open(self, stop: &AtomicBool) -> Option<TcpListener> {
        let end = Instant::now() + Duration::from_millis(600);
        let mut got = self.listener.map(Ok);
        loop {
            let tried = got.take().unwrap_or_else(|| bind(self.port));
            // after binding: who turns it off may knock to wake it up
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            match tried {
                Ok(l) => {
                    self.gate.set(Opening::Open);
                    return Some(l);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => {
                    self.gate.set(Opening::Failed(crate::tf!("porta {port} ocupada: {e}", port = self.port)));
                    return None;
                }
            }
        }
    }
}

type Device = (String, String, Instant);

/// Devices heard on the network: name, address, when last heard.
pub(crate) type Found = Arc<Mutex<Vec<Device>>>;

/// Devices announce themselves every 2 s; one silent for this long has gone.
const GONE_AFTER: Duration = Duration::from_secs(9);

/// Keeps a noisy network from filling the list.
const MAX_DEVICES: usize = 32;

/// Note an announcement. True when the list on screen changes.
fn heard(list: &mut Vec<Device>, name: String, addr: String, now: Instant) -> bool {
    let before = list.len();
    list.retain(|x| x.1 == addr || now.duration_since(x.2) < GONE_AFTER);
    let gone = list.len() != before;
    let full = list.len() >= MAX_DEVICES;
    match list.iter_mut().find(|x| x.1 == addr) {
        Some(x) => {
            let back = now.duration_since(x.2) >= GONE_AFTER;
            let renamed = x.0 != name;
            x.0 = name;
            x.2 = now;
            gone || renamed || back
        }
        None if full => gone,
        None => {
            list.push((name, addr, now));
            true
        }
    }
}

/// The devices still announcing themselves: (name, address).
fn still_there(found: &Found) -> Vec<(String, String)> {
    let now = Instant::now();
    found.lock().map(|l| l.iter().filter(|x| now.duration_since(x.2) < GONE_AFTER).map(|x| (x.0.clone(), x.1.clone())).collect()).unwrap_or_default()
}

/// The devices to show: not this one (it hears itself on every network), the ones on the
/// USB cable first. True: reached through the cable.
fn on_list(found: Vec<(String, String)>, nets: &[Net]) -> Vec<(String, String, bool)> {
    let own = |a: &str| nets.iter().any(|n| host(a) == n.ip.to_string());
    let mut out: Vec<_> = found
        .into_iter()
        .filter(|(_, a)| !own(a))
        .map(|(n, a)| {
            let usb = nets.iter().any(|x| x.usb && x.reaches(&a));
            (n, a, usb)
        })
        .collect();
    out.sort_by_key(|x| !x.2);
    out
}

pub(super) fn device_label(name: &str, addr: &str, usb: bool) -> String {
    if usb {
        format!("{name}  ({}, {addr})", tr("cabo USB"))
    } else {
        format!("{name}  ({addr})")
    }
}

/// What an announcement says: whether it is a sync computer (or a leader), its name and its
/// address. Anybody on the network can send one.
fn announced(msg: &[u8], from: IpAddr) -> Option<(bool, String, String)> {
    let msg = String::from_utf8_lossy(msg);
    let mut it = msg.splitn(3, ' ');
    let computer = match it.next() {
        Some("PALCO1") => false,
        Some(crate::lan::BEACON) => true,
        _ => return None,
    };
    let port = it.next()?.parse::<u16>().ok()?;
    let name: String = it.next().unwrap_or(tr("Líder")).chars().filter(|c| !c.is_control()).take(40).collect();
    Some((computer, name, format!("{from}:{port}")))
}

/// Listen for leaders' and sync computers' announcements.
fn listen_beacons(leaders: Found, syncs: Found, ctx: egui::Context) {
    std::thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", BEACON_PORT)) else { return };
        let mut buf = [0u8; 512];
        while let Ok((n, from)) = sock.recv_from(&mut buf) {
            let Some((computer, name, addr)) = announced(&buf[..n], from.ip()) else { continue };
            let list = if computer { &syncs } else { &leaders };
            if list.lock().is_ok_and(|mut l| heard(&mut l, name, addr, Instant::now())) {
                ctx.request_repaint();
            }
        }
    });
}

impl ConnState {
    /// This device's networks, looked up at most once a second.
    pub(super) fn nets(&mut self) -> Vec<Net> {
        match &self.nets {
            Some((at, n)) if at.elapsed() < Duration::from_secs(1) => n.clone(),
            _ => {
                let n = networks();
                self.nets = Some((Instant::now(), n.clone()));
                n
            }
        }
    }

    pub(super) fn leaders_near(&mut self) -> Vec<(String, String, bool)> {
        let nets = self.nets();
        on_list(still_there(&self.leaders), &nets)
    }

    pub(super) fn computers_near(&mut self) -> Vec<(String, String, bool)> {
        let nets = self.nets();
        on_list(still_there(&self.computers), &nets)
    }
}

impl PalcoApp {
    /// Start hearing the other devices' announcements (once), and keep the list on screen up
    /// to date while a panel shows it.
    pub(super) fn listen_for_devices(&mut self, ctx: &egui::Context) {
        if self.shot_mode {
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        if !self.conn.beacon_listen {
            self.conn.beacon_listen = true;
            listen_beacons(self.conn.leaders.clone(), self.conn.computers.clone(), ctx.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The computer hears itself on Wi-Fi, VirtualBox and the cable: none of those is a device
    /// to pick. The one on the tablet's cable is marked and comes first.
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

    #[test]
    fn announcements_are_read_with_care() {
        let from = IpAddr::from([10, 0, 0, 2]);
        let read = |m: &str| announced(m.as_bytes(), from);
        assert_eq!(read("PALCO1 48731 Teclas da Ana"), Some((false, "Teclas da Ana".into(), "10.0.0.2:48731".into())));
        assert_eq!(read("PALCOBETASYNC 48735 PC"), Some((true, "PC".into(), "10.0.0.2:48735".into())));
        for bad in ["", "PALCO1", "PALCO1 x PC", "PALCO1 99999 PC", "PALCOSYNC 1 PC"] {
            assert_eq!(read(bad), None, "{bad}");
        }
        let long = read(&format!("PALCO1 1 a\nb{}", "é".repeat(400))).unwrap().1;
        assert!(long.starts_with("ab") && long.chars().count() == 40);
        assert!(announced(&[0xFF; 512], from).is_none());
    }

    #[test]
    fn a_device_that_stops_announcing_leaves_the_list() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut l = Vec::new();
        assert!(heard(&mut l, "Teclas".into(), "10.0.0.2:48731".into(), at(0)));
        assert!(!heard(&mut l, "Teclas".into(), "10.0.0.2:48731".into(), at(2)));
        assert!(heard(&mut l, "Piano".into(), "10.0.0.2:48731".into(), at(4)));
        assert!(heard(&mut l, "PC".into(), "10.0.0.3:48731".into(), at(5)));
        assert!(heard(&mut l, "PC".into(), "10.0.0.3:48731".into(), at(14)));
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["PC"]);
    }

    #[test]
    fn a_noisy_network_does_not_fill_the_list() {
        let (mut l, now) = (Vec::new(), Instant::now());
        for i in 0..500 {
            heard(&mut l, "x".into(), format!("10.0.0.2:{i}"), now);
        }
        assert_eq!(l.len(), MAX_DEVICES);
    }
}
