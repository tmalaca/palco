//! A small WebDAV server on 127.0.0.1, with folders, a login, version tags and refusals.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Clone)]
pub enum Fault {
    Status(u16),
    /// "somewhere else", with this code and address
    Moved(u16, String),
    /// the connection closes in the middle of the answer
    Cut,
    /// the answer comes in this many pieces, each after this pause
    Slow(usize, Duration),
}

pub struct State {
    pub files: HashMap<String, (Vec<u8>, u64)>,
    /// "/" and what MKCOL made; a file only goes into a folder there is
    pub folders: HashSet<String>,
    /// "user:password" in base64
    pub login: Option<&'static str>,
    pub tags: bool,
    /// what to do instead, for a method and a piece of the path
    pub faults: Vec<(&'static str, &'static str, Fault)>,
    /// "PUT /x 201"
    pub log: Vec<String>,
    version: u64,
}

pub struct Server {
    pub url: String,
    state: Arc<Mutex<State>>,
}

impl Server {
    pub fn start() -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State { files: HashMap::new(), folders: ["/".to_string()].into(), login: None, tags: true, faults: Vec::new(), log: Vec::new(), version: 0 }));
        let held = state.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let held = held.clone();
                std::thread::spawn(move || answer(c, &held));
            }
        });
        Server { url, state }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

fn answer(mut c: TcpStream, state: &Mutex<State>) {
    let Some((head, body)) = request(&mut c) else { return };
    let field = |k: &str| head.lines().find_map(|l| l.split_once(": ").filter(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.trim().to_string()));
    let mut words = head.split_whitespace();
    let (method, path) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
    let mut s = state.lock().unwrap();
    let fault = s.faults.iter().find(|(m, p, _)| *m == method && path.contains(p)).map(|f| f.2.clone());
    let tag = s.files.get(&path).map(|f| format!("\"{}\"", f.1));
    let parent = path.trim_end_matches('/').rsplit_once('/').map(|(p, _)| format!("{p}/")).unwrap_or_default();
    let mut to = String::new();
    let (code, out) = if s.login.is_some_and(|l| field("Authorization") != Some(format!("Basic {l}"))) {
        (401, vec![])
    } else if let Some(Fault::Status(n)) = fault {
        (n, b"<html>no</html>".to_vec())
    } else if let Some(Fault::Moved(n, at)) = &fault {
        to = format!("Location: {at}\r\n");
        (*n, vec![])
    } else {
        match (method.as_str(), &tag) {
            ("GET", Some(_)) => (200, s.files[&path].0.clone()),
            ("HEAD", Some(_)) => (200, vec![]),
            ("MKCOL", _) if s.folders.contains(&path) => (405, vec![]),
            ("MKCOL" | "PUT", _) if !s.folders.contains(&parent) => (409, vec![]),
            ("MKCOL", _) => {
                s.folders.insert(path.clone());
                (201, vec![])
            }
            ("PUT", Some(_)) if field("If-None-Match").is_some() => (412, vec![]),
            ("PUT", t) if s.tags && field("If-Match").is_some_and(|m| Some(&m) != t.as_ref()) => (412, vec![]),
            ("PUT", _) => {
                s.version += 1;
                let v = s.version;
                s.files.insert(path.clone(), (body, v));
                (201, vec![])
            }
            _ => (404, vec![]),
        }
    };
    s.log.push(format!("{method} {path} {code}"));
    let tag = tag.filter(|_| s.tags).map(|t| format!("ETag: {t}\r\n")).unwrap_or_default();
    drop(s);
    let head = format!("HTTP/1.1 {code} x\r\n{tag}{to}Content-Length: {}\r\nConnection: close\r\n\r\n", out.len());
    let _ = c.write_all(head.as_bytes());
    match fault {
        Some(Fault::Cut) => drop(c.write_all(&out[..out.len() / 2])),
        Some(Fault::Slow(pieces, pause)) => {
            for part in out.chunks(out.len().div_ceil(pieces).max(1)) {
                std::thread::sleep(pause);
                if c.write_all(part).is_err() {
                    return;
                }
            }
        }
        _ => drop(c.write_all(&out)),
    }
}

fn request(c: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let (mut all, mut b) = (Vec::new(), [0u8; 16384]);
    let head = loop {
        if let Some(p) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        let n = c.read(&mut b).ok().filter(|n| *n > 0)?;
        all.extend_from_slice(&b[..n]);
    };
    let text = String::from_utf8_lossy(&all[..head]).to_string();
    let len: usize = text.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length: ").and_then(|v| v.trim().parse().ok())).unwrap_or(0);
    while all.len() < head + len {
        let n = c.read(&mut b).ok().filter(|n| *n > 0)?;
        all.extend_from_slice(&b[..n]);
    }
    Some((text, all.split_off(head)))
}
