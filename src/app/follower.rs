//! Following a leader: the connection, on its own thread.

use super::connect::BandState;
use std::io::Read;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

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

/// Before calling a leader that is not there again.
const AGAIN: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 50 } else { 2000 });

/// Follower: read states from the leader at `addr`. `up`: whether the leader is there.
pub(super) fn start_follower(addr: String, stop: Arc<std::sync::atomic::AtomicBool>, up: Arc<std::sync::atomic::AtomicBool>) -> Receiver<BandState> {
    // a leader that sends faster than the screen reads has to wait
    let (tx, rx) = std::sync::mpsc::sync_channel(32);
    std::thread::spawn(move || {
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            let conn = super::nets::call(&addr, std::time::Duration::from_secs(3)).ok();
            if let Some(mut s) = conn {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                up.store(true, std::sync::atomic::Ordering::Relaxed);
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
                up.store(false, std::sync::atomic::Ordering::Relaxed);
            }
            std::thread::sleep(AGAIN);
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn a_message_in_slow_pieces_still_arrives() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rx = start_follower(l.local_addr().unwrap().to_string(), stop.clone(), Default::default());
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
}
