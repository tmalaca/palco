//! Leading, following and leaving the band (what is sent: `leader.rs`; what arrives: `follower.rs`).

use super::connect::BEACON_PORT;
use super::follower::start_follower;
use super::leader::Leader;
use super::*;
use std::sync::Arc;

impl PalcoApp {
    /// Become the leader: the other devices show what this one shows.
    pub(super) fn band_lead(&mut self, now: f64) {
        self.band_stop();
        let name = if self.lib.settings.band_name.is_empty() { "Palco".to_string() } else { self.lib.settings.band_name.clone() };
        match Leader::start(name, self.conn.ports.band, BEACON_PORT) {
            Ok(leader) => {
                self.conn.role = 1;
                self.conn.leader = Some(leader);
                self.conn.last_sent = None;
            }
            Err(e) => self.toast(e, now),
        }
    }

    /// The port to lead at did not open.
    pub(super) fn band_check(&mut self, now: f64) {
        if let Some(e) = self.conn.leader.as_ref().and_then(|l| l.gate().trouble()) {
            self.band_stop();
            self.toast(e, now);
        }
    }

    /// Follow the leader at `addr`.
    pub(super) fn band_follow(&mut self, addr: String) {
        self.band_stop();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.conn.taken = 0;
        self.conn.leader_up = Default::default();
        self.conn.joined = false;
        self.conn.leader_addr = addr.clone();
        self.conn.inbox = Some(start_follower(super::nets::with_port(&addr, self.conn.ports.band), stop.clone(), self.conn.leader_up.clone()));
        self.conn.follower_stop = Some(stop);
        self.conn.role = 2;
        self.conn.status = crate::tf!("A ligar a {addr}…");
    }

    /// Stop leading or following.
    pub(super) fn band_stop(&mut self) {
        if let Some(s) = self.conn.follower_stop.take() {
            s.store(true, std::sync::atomic::Ordering::Relaxed);
            self.flash = None;
        }
        self.conn.leader = None;
        self.conn.inbox = None;
        self.conn.lead_key = None;
        self.conn.role = 0;
    }
}
