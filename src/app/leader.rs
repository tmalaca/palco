//! Leading the band: accept followers, announce this device and send what is on screen.
//! All of it on its own threads, so a follower with bad Wi-Fi never holds the leader's screen.

use super::connect::BandState;
use super::nets::Gate;
use std::io::Write;
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// More than any band has; keeps a noisy network from filling the list.
const MAX_FOLLOWERS: usize = 32;

/// A device that lost the network may come back with its old connections still open here:
/// past this many, the oldest one goes.
const MAX_PER_DEVICE: usize = 4;

/// One that takes longer than this to read one song is dropped (it connects again).
const PATIENCE: Duration = Duration::from_secs(2);

/// What the screen and the followers' threads share.
#[derive(Default)]
struct Shared {
    /// The state on screen and its number. Only the latest: nothing piles up behind a slow follower.
    state: Mutex<(u64, Arc<BandState>)>,
    changed: Condvar,
    /// Who is following, oldest first: a number, the address and the connection.
    followers: Mutex<Vec<(u64, IpAddr, TcpStream)>>,
    stop: AtomicBool,
    gate: Gate,
}

/// Leading until dropped.
pub(crate) struct Leader(Arc<Shared>);

impl Leader {
    pub(crate) fn start(name: String, port: u16, beacon_port: u16) -> Result<Leader, String> {
        let door = super::nets::listen(port)?;
        let leader = Self::on(door.gate.clone(), move |stop| door.open(stop).filter(|l| l.set_nonblocking(true).is_ok()));
        let shared = leader.0.clone();
        std::thread::spawn(move || announce(&format!("PALCO1 {port} {name}"), beacon_port, &shared.stop));
        Ok(leader)
    }

    /// Lead whoever connects to the listener (non-blocking) that `open` gives.
    fn on(gate: Gate, open: impl FnOnce(&AtomicBool) -> Option<TcpListener> + Send + 'static) -> Leader {
        let shared = Arc::new(Shared { gate, ..Default::default() });
        let s = shared.clone();
        std::thread::spawn(move || {
            if let Some(listener) = open(&s.stop) {
                accept(&listener, &s);
            }
        });
        Leader(shared)
    }

    pub(crate) fn gate(&self) -> &Gate {
        &self.0.gate
    }

    /// Show this to every follower. Returns at once.
    pub(crate) fn send(&self, st: BandState) {
        if let Ok(mut s) = self.0.state.lock() {
            *s = (s.0 + 1, Arc::new(st));
            self.0.changed.notify_all();
        }
    }

    pub(crate) fn followers(&self) -> usize {
        self.0.followers.lock().map(|f| f.len()).unwrap_or(0)
    }
}

impl Drop for Leader {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
        self.0.changed.notify_all();
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    let mut number = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        let Ok((sock, from)) = listener.accept() else {
            std::thread::sleep(super::nets::LOOK);
            continue;
        };
        let ip = from.ip();
        let Ok(handle) = sock.try_clone() else { continue };
        let Ok(mut all) = shared.followers.lock() else { return };
        let replaces = all.iter().filter(|f| f.1 == ip).count() >= MAX_PER_DEVICE;
        if replaces {
            if let Some(i) = all.iter().position(|f| f.1 == ip) {
                let _ = all.remove(i).2.shutdown(Shutdown::Both); // its thread ends by itself
            }
        } else if all.len() >= MAX_FOLLOWERS {
            continue;
        }
        number += 1;
        let me = number;
        all.push((me, ip, handle));
        drop(all);
        let s = shared.clone();
        std::thread::spawn(move || {
            serve(sock, &s);
            if let Ok(mut all) = s.followers.lock() {
                all.retain(|f| f.0 != me);
            }
        });
        if replaces {
            // one that keeps coming back must not pile up threads
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn announce(msg: &str, port: u16, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        super::nets::announce(msg, port);
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Send one follower the present state and each new one, until it leaves, stops reading or
/// the `Leader` is dropped. Each has its own thread, so none waits for another.
fn serve(mut sock: TcpStream, shared: &Shared) {
    let _ = sock.set_nodelay(true);
    // on some systems it inherits "non-blocking" from the listener
    let _ = sock.set_nonblocking(false);
    let _ = sock.set_write_timeout(Some(Duration::from_millis(300)));
    let _ = sock.set_read_timeout(Some(Duration::from_millis(1)));
    let mut seen = 0;
    while !shared.stop.load(Ordering::Relaxed) {
        let Ok(state) = shared.state.lock() else { return };
        let Ok((state, _)) = shared.changed.wait_timeout_while(state, Duration::from_secs(1), |s| s.0 == seen && !shared.stop.load(Ordering::Relaxed)) else { return };
        let (number, st) = state.clone();
        drop(state); // the screen writes here: never held while sending
        if number == seen {
            // nothing new: has it left?
            if matches!(sock.peek(&mut [0]), Ok(0)) {
                return;
            }
            continue;
        }
        seen = number;
        let line = serde_json::to_string(&*st).unwrap_or_default() + "\n";
        if !write_in_time(&mut sock, line.as_bytes(), &shared.stop) {
            return;
        }
    }
}

/// Write it all within `PATIENCE` (the socket itself gives up after 300 ms without room).
fn write_in_time(s: &mut TcpStream, mut left: &[u8], stop: &AtomicBool) -> bool {
    let end = Instant::now() + PATIENCE;
    while !left.is_empty() {
        if Instant::now() > end || stop.load(Ordering::Relaxed) {
            return false;
        }
        match s.write(left) {
            Ok(0) => return false,
            Ok(n) => left = &left[n..],
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::follower::start_follower;
    use super::*;
    use std::io::Read;
    use std::sync::mpsc::Receiver;

    fn lead() -> (Leader, String) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        l.set_nonblocking(true).unwrap();
        (Leader::on(Gate::default(), |_| Some(l)), addr)
    }

    fn wait_for(rx: &Receiver<BandState>, st: &BandState) {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if rx.recv_timeout(Duration::from_secs(1)).is_ok_and(|got| got == *st) {
                return;
            }
        }
        panic!("{} never arrived", st.title);
    }

    #[test]
    fn a_follower_sees_the_present_song_and_then_every_change() {
        let (leader, addr) = lead();
        let first = BandState { title: "Canção".into(), text: "Canção\n[G]Olá\n".into(), page: 2, half: true, msg: Some((5, "Repetir o refrão".into())), ..Default::default() };
        leader.send(first.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let rx = start_follower(addr, stop.clone(), Default::default());
        wait_for(&rx, &first);
        // counted just after it is sent
        let end = Instant::now() + Duration::from_secs(5);
        while leader.followers() != 1 {
            assert!(Instant::now() < end, "never counted");
            std::thread::sleep(Duration::from_millis(5));
        }
        let next = BandState { title: "Outra".into(), ..Default::default() };
        leader.send(next.clone());
        wait_for(&rx, &next);
        stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn a_follower_that_stopped_reading_holds_nobody() {
        let (leader, addr) = lead();
        let stuck = TcpStream::connect(&addr).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let rx = start_follower(addr, stop.clone(), Default::default());
        // more than the network's buffers hold
        let big = |n: usize| BandState { title: format!("{n}"), text: "x".repeat(900_000), ..Default::default() };
        let t = Instant::now();
        for n in 0..20 {
            leader.send(big(n));
        }
        assert!(t.elapsed() < Duration::from_millis(250), "sending never waits: {:?}", t.elapsed());
        for n in 20..30 {
            leader.send(big(n));
            std::thread::sleep(Duration::from_millis(50));
        }
        wait_for(&rx, &big(29));
        drop(stuck);
        stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn slow_followers_delay_nobody() {
        let (leader, addr) = lead();
        // these come first and never read
        let slow: Vec<_> = (0..MAX_PER_DEVICE - 1).map(|_| TcpStream::connect(&addr).unwrap()).collect();
        let stop = Arc::new(AtomicBool::new(false));
        let rx = start_follower(addr, stop.clone(), Default::default());
        let small = BandState { title: "Já".into(), ..Default::default() };
        leader.send(small.clone());
        wait_for(&rx, &small);
        // one after another they would take 300 ms each
        let big = BandState { title: "Grande".into(), text: "x".repeat(900_000), ..Default::default() };
        let t = Instant::now();
        leader.send(big.clone());
        wait_for(&rx, &big);
        assert!(t.elapsed() < Duration::from_millis(800), "{:?}", t.elapsed());
        drop(slow);
        stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn a_device_that_comes_back_replaces_its_oldest_connection() {
        let (leader, addr) = lead();
        let old: Vec<_> = (0..MAX_PER_DEVICE).map(|_| TcpStream::connect(&addr).unwrap()).collect();
        // now: macOS refuses it once the other side has closed
        old[0].set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let rx = start_follower(addr, stop.clone(), Default::default());
        let st = BandState { title: "Olá".into(), ..Default::default() };
        leader.send(st.clone());
        wait_for(&rx, &st);
        assert_eq!(leader.followers(), MAX_PER_DEVICE);
        assert!((&old[0]).read_to_end(&mut Vec::new()).is_ok(), "the oldest was closed");
        stop.store(true, Ordering::Relaxed);
    }

    #[test]
    fn whoever_leaves_is_no_longer_counted() {
        let (leader, addr) = lead();
        let one = TcpStream::connect(&addr).unwrap();
        let until = |n: usize| {
            let end = Instant::now() + Duration::from_secs(5);
            while leader.followers() != n {
                assert!(Instant::now() < end, "never {n}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        until(1);
        drop(one);
        until(0);
    }

    #[test]
    fn a_follower_that_reads_in_drops_is_let_go() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut slow = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (mut s, _) = l.accept().unwrap();
        s.set_write_timeout(Some(Duration::from_millis(300))).unwrap();
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while slow.read(&mut b).is_ok_and(|n| n > 0) {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let t = Instant::now();
        assert!(!write_in_time(&mut s, &vec![b'x'; 20_000_000], &AtomicBool::new(false)));
        assert!(t.elapsed() < PATIENCE + Duration::from_secs(1));
    }
}
