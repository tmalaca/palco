//! The library's copy on a WebDAV server (SongbookPro "Backup & Sync", "Sync.WebDav"):
//! reading and writing it. How two copies are joined is in `sync.rs`.

use crate::i18n::tr;
use crate::library::Library;
use crate::sync::{self, file_name};
use std::io::Read;
use std::path::Path;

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

/// Largest library and largest attached file accepted from the server.
const MAX_LIBRARY: u64 = 64 << 20;
const MAX_FILE: u64 = 300 << 20;

/// Longest silence of the server.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);

/// Bytes a second below which a body is as good as silent.
const SLOWEST: f32 = 1024.0;

/// Read a body of at most `max` bytes. A server that sends a few bytes now and then, always
/// within `patience`, does not hold the sync: after that time it has to keep a pace.
fn body(mut from: impl Read, max: u64, patience: std::time::Duration) -> std::io::Result<Vec<u8>> {
    let start = std::time::Instant::now();
    let (mut all, mut piece) = (Vec::new(), [0; 16 << 10]);
    while all.len() as u64 <= max {
        match from.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => all.extend_from_slice(&piece[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
        if (all.len() as f32) < start.elapsed().saturating_sub(patience).as_secs_f32() * SLOWEST {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
    }
    Ok(all)
}

/// When a file may be written.
enum OnlyIf {
    Always,
    /// it does not exist yet
    Missing,
    /// it is still the version with this tag
    Still(String),
}

pub struct Dav {
    base: String,
    auth: String,
    pub(crate) patience: std::time::Duration,
}

impl Dav {
    pub fn new(url: &str, user: &str, pass: &str) -> Self {
        // a login inside the address goes in the header: errors show the address
        let (mut base, login) = crate::login::split_login(url.trim());
        let login = login.filter(|_| user.is_empty() && pass.is_empty()).unwrap_or(format!("{user}:{pass}"));
        if !base.ends_with('/') {
            base.push('/');
        }
        Dav { base, auth: format!("Basic {}", b64(login.as_bytes())), patience: PATIENCE }
    }

    fn agent(&self) -> ureq::Agent {
        // for each piece, not for the whole: a big file on a slow line takes its time.
        // Redirects are not followed: a PUT would become a GET and count as sent, and a
        // login page would be kept as a sheet.
        ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(30)).timeout_read(self.patience).timeout_write(self.patience).redirects(0).build()
    }

    fn ask(&self, method: &str, name: &str) -> ureq::Request {
        self.agent().request(method, &format!("{}{}", self.base, name)).set("Authorization", &self.auth)
    }

    fn put(&self, name: &str, body: &[u8], only_if: OnlyIf) -> Result<(), String> {
        let req = self.ask("PUT", name);
        let req = match &only_if {
            OnlyIf::Always => req,
            OnlyIf::Missing => req.set("If-None-Match", "*"),
            OnlyIf::Still(tag) => req.set("If-Match", tag),
        };
        taken(req.send_bytes(body)).map(drop).map_err(|e| e.text)
    }

    /// The file and its version tag, if the server gives one that can be used in `put`.
    fn get(&self, name: &str, max: u64) -> Result<Option<(Vec<u8>, OnlyIf)>, String> {
        // compressed answers may carry another tag, which `put` could not use
        match taken(self.ask("GET", name).set("Accept-Encoding", "identity").call()) {
            Ok(r) => {
                let tag = r.header("ETag").filter(|t| !t.starts_with("W/")).map(|t| OnlyIf::Still(t.to_string())).unwrap_or(OnlyIf::Always);
                let v = body(r.into_reader(), max, self.patience).map_err(no_answer)?;
                if v.len() as u64 > max {
                    return Err(crate::tf!("ficheiro demasiado grande: {name}"));
                }
                Ok(Some((v, tag)))
            }
            Err(e) if e.code == 404 => Ok(None),
            Err(e) => Err(e.text),
        }
    }

    fn exists(&self, name: &str) -> bool {
        taken(self.ask("HEAD", name).call()).is_ok()
    }

    /// True when the folder was not there and now is.
    fn mkcol(&self, name: &str) -> bool {
        taken(self.ask("MKCOL", name).call()).is_ok_and(|r| r.status() == 201)
    }
}

/// Why the server did not do it. `code` is 0 when it did not answer.
struct Refusal {
    code: u16,
    text: String,
}

fn no_answer(e: impl std::fmt::Display) -> String {
    crate::tf!("o servidor não respondeu: confirme a rede e o endereço ({e})")
}

/// The server in an address, with the port if it says one, as a browser would read it.
fn authority(url: &str) -> &str {
    let rest = url.split_once("//").map_or(url, |(_, r)| r).trim_start_matches(['/', '\\']);
    let server = rest.split(['/', '\\', '?', '#']).next().unwrap_or("");
    server.rsplit('@').next().unwrap_or("")
}

/// The server's name in an address, without the port.
fn host(url: &str) -> String {
    authority(url).split(':').next().unwrap_or("").chars().filter(|c| !c.is_whitespace()).take(80).collect()
}

/// Is `to` surely in the server that answered at `from` (or the same one, now with https)?
fn stays(from: &str, to: &str) -> bool {
    if !to.is_ascii() || to.contains(['\\', '@', '?', '#', '%']) || to.contains(|c: char| c.is_whitespace() || c.is_control()) || to.len() > 200 {
        return false;
    }
    let (a, b) = (crate::login::server_of(from), crate::login::server_of(to));
    to.starts_with('/') && !to.starts_with("//") || a == b || a.strip_prefix("http://").is_some_and(|a| b.strip_prefix("https://") == Some(a))
}

/// Does `to` name no other server, even if it is not one to repeat to the person?
fn at_home(from: &str, to: &str) -> bool {
    to.starts_with('/') && !to[1..].starts_with(['/', '\\']) && !to.contains(|c: char| c.is_control()) || authority(from).eq_ignore_ascii_case(authority(to))
}

/// The answer, if the server did what was asked; if not, why, in the person's words.
fn taken(r: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, Refusal> {
    let (code, text) = match r {
        Ok(r) if r.status() < 300 => return Ok(r),
        Ok(r) => {
            let to = r.header("Location").unwrap_or("?");
            // only its own server's word is taken for where to send the password
            let text = if stays(r.get_url(), to) {
                crate::tf!("o servidor mudou de endereço para {}: escreva esse", to)
            } else if at_home(r.get_url(), to) {
                tr("o servidor mudou a pasta de sítio: confirme o endereço na página dele").into()
            } else {
                crate::tf!("o servidor manda para outro ({}): só o use se o conhece", host(to))
            };
            (r.status(), text)
        }
        Err(ureq::Error::Status(code, _)) => {
            let text = match code {
                401 => tr("o utilizador ou a palavra-passe não estão certos").into(),
                403 => tr("sem permissão para escrever ou ler nesta pasta").into(),
                404 | 409 => tr("a pasta não existe no servidor: confirme o endereço").into(),
                405 | 501 => tr("este endereço não é uma pasta WebDAV").into(),
                412 => tr("outro aparelho enviou alterações ao mesmo tempo. Sincronize outra vez.").into(),
                413 | 507 => tr("não há espaço no servidor").into(),
                500.. => crate::tf!("o servidor está com problemas ({code}): tente mais tarde"),
                _ => crate::tf!("o servidor recusou ({code})"),
            };
            (code, text)
        }
        // never the address: it may have a login inside
        Err(ureq::Error::Transport(t)) => match t.kind() {
            ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme => (0, tr("o endereço não é válido: deve começar por https://").into()),
            _ => (0, no_answer(std::error::Error::source(&t).map(|s| s.to_string()).or(t.message().map(str::to_string)).unwrap_or_default())),
        },
    };
    Err(Refusal { code, text })
}

const CLOUD_FILE: &str = "palco-biblioteca.json";

/// Address of an attached file, from the library's folder.
fn attachment(name: &str) -> String {
    format!("anexos/{}", crate::webimport::url_encode(name).replace('+', "%20"))
}

/// The cloud's library, if there is one, and the condition for replacing it.
fn library(dav: &Dav) -> Result<Option<(Library, OnlyIf)>, String> {
    let Some((bytes, tag)) = dav.get(CLOUD_FILE, MAX_LIBRARY)? else { return Ok(None) };
    let mut lib: Library = serde_json::from_slice(&bytes).map_err(|e| crate::tf!("ficheiro da nuvem ilegível: {e}"))?;
    lib.upgrade();
    Ok(Some((lib, tag)))
}

/// What was sent: how many files, the ones the server did not take, and what the cloud
/// holds now.
pub struct Sent {
    pub files: usize,
    /// the folder was not on the server and was made
    pub made_folder: bool,
    pub failed: Vec<String>,
    pub versions: sync::Versions,
}

/// Upload the library (without the cloud password) and attached files not there yet.
/// Refused when the cloud has changes this device has not brought in.
pub fn send(dav: &Dav, lib: &Library) -> Result<Sent, String> {
    let mut lib = lib.clone();
    let mut made_folder = false;
    let only_if = match library(dav)? {
        Some((cloud, _)) if sync::cloud_is_ahead(&lib, &cloud) => {
            return Err(tr("a nuvem tem alterações que este aparelho ainda não tem. Use \"Sincronizar\".").into());
        }
        Some((cloud, tag)) => {
            // or a third device would bring back what this one never saw deleted
            sync::learn_deletions(&mut lib, &cloud);
            tag
        }
        None => {
            made_folder = dav.mkcol("");
            OnlyIf::Missing
        }
    };
    // files first: whoever gets the library finds them there. One the server does not take
    // (too large, no room) must not hold back the songs.
    dav.mkcol("anexos/");
    let (mut files, mut failed) = (0, Vec::new());
    for f in lib.songs.iter().flat_map(|s| &s.files) {
        let name = attachment(&file_name(&f.path));
        if !dav.exists(&name) {
            if !sync::KEEPS_AUDIO && sync::is_audio(&f.path) && !Path::new(&f.path).exists() {
                continue; // the recording is on the computer, as it should be
            }
            match std::fs::read(&f.path).map_err(|e| e.to_string()).and_then(|b| dav.put(&name, &b, OnlyIf::Always)) {
                Ok(()) => files += 1,
                Err(_) => failed.push(f.name.clone()),
            }
        }
    }
    let json = serde_json::to_vec_pretty(&lib.without_secrets()).map_err(|e| e.to_string())?;
    dav.put(CLOUD_FILE, &json, only_if)?;
    Ok(Sent { files, made_folder, failed, versions: sync::versions(&lib) })
}

/// Download the library, and into `dir` the attached files missing there. Also returns
/// the names of the files that did not come (the next sync tries again). `None`: the cloud
/// has no library yet.
pub fn get(dav: &Dav, dir: &Path) -> Result<Option<(Library, Vec<String>)>, String> {
    let Some((lib, _)) = library(dav)? else { return Ok(None) };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut failed = Vec::new();
    for f in lib.songs.iter().flat_map(|s| &s.files) {
        let name = file_name(&f.path);
        let dest = dir.join(&name);
        if dest.exists() || (!sync::KEEPS_AUDIO && sync::is_audio(&name)) {
            continue;
        }
        // whole or not at all: half a file would be taken for the real one
        let part = dir.join("a-receber.tmp");
        let came = matches!(dav.get(&attachment(&name), MAX_FILE), Ok(Some((b, _))) if std::fs::write(&part, &b).and_then(|_| std::fs::rename(&part, &dest)).is_ok());
        if !came {
            failed.push(f.name.clone());
        }
    }
    Ok(Some((lib, failed)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn base64() {
        assert_eq!(b64(b"ana:segredo"), "YW5hOnNlZ3JlZG8=");
        assert_eq!(b64(b"a"), "YQ==");
    }

    #[test]
    fn a_login_in_the_address_is_used_but_never_shown() {
        for url in ["http://ana:CHAVE@127.0.0.1:9/x", "http:///ana:CHAVE@127.0.0.1:9/x", "ana:CHAVE@127.0.0.1:9/x"] {
            let dav = Dav::new(url, "", "");
            assert_eq!(dav.auth, format!("Basic {}", b64(b"ana:CHAVE")));
            assert!(!dav.base.contains("CHAVE") && !send(&dav, &Library::default()).err().unwrap().contains("CHAVE"));
        }
        assert_eq!(Dav::new("https://nuvem.pt/files/ana@mail.pt/", "ana", "x").base, "https://nuvem.pt/files/ana@mail.pt/");
    }

    #[test]
    fn only_the_same_server_is_recommended() {
        let from = "http://bom.pt/dav/";
        for to in ["/outra/", "http://bom.pt/outra/", "https://bom.pt/dav/", "https://BOM.pt/"] {
            assert!(stays(from, to), "{to}");
        }
        for (to, shown) in [
            ("https://mau.pt\\@bom.pt/", "mau.pt"),
            ("https://mau.pt?@bom.pt/", "mau.pt"),
            ("https://mau.pt#@bom.pt/", "mau.pt"),
            ("https://bom.pt\\.mau.pt/", "bom.pt"),
            ("https://bom.pt@mau.pt/", "mau.pt"),
            ("https://bom.pt.mau.pt/", "bom.pt.mau.pt"),
            ("//mau.pt/", "mau.pt"),
            ("/\\mau.pt/", "mau.pt"),
            ("http://bom.pt:81/", "bom.pt"),
            ("/ligue para o 999", ""),
            ("/\u{202e}vad/", ""),
        ] {
            assert!(!stays(from, to), "{to}");
            assert!(shown.is_empty() || host(to) == shown, "{to}: {}", host(to));
        }
        // an e-mail or a space in the folder: the same server, though not an address to repeat
        for to in ["https://bom.pt/files/ana%40mail.pt/", "/files/Ana%20Silva/", "/login?redirect_url=/dav/", "https://BOM.pt/a?b"] {
            assert!(!stays(from, to) && at_home(from, to), "{to}");
        }
        for to in ["https://bom.pt@mau.pt/", "//mau.pt/", "/\\mau.pt/", "/\t/mau.pt/", "https://mau.pt?@bom.pt/", "http://bom.pt:81/", "mau.pt", "?"] {
            assert!(!at_home(from, to), "{to}");
        }
        assert!(!stays("https://bom.pt/", "http://bom.pt/"), "never without encryption again");
    }

    /// A WebDAV server with one folder, enough for these tests.
    struct Server {
        url: String,
        files: Arc<Mutex<std::collections::HashMap<String, Vec<u8>>>>,
    }

    fn server() -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        let files: Arc<Mutex<std::collections::HashMap<String, Vec<u8>>>> = Default::default();
        let held = files.clone();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                let mut req = Vec::new();
                let mut b = [0u8; 4096];
                let head = loop {
                    let n = c.read(&mut b).unwrap();
                    req.extend_from_slice(&b[..n]);
                    if let Some(p) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p + 4;
                    }
                    if n == 0 {
                        break req.len();
                    }
                };
                let text = String::from_utf8_lossy(&req[..head]).to_string();
                let field = |k: &str| text.lines().find_map(|l| l.split_once(": ").filter(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.to_string()));
                let len: usize = field("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
                while req.len() < head + len {
                    let n = c.read(&mut b).unwrap();
                    req.extend_from_slice(&b[..n]);
                }
                let mut words = text.split_whitespace();
                let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or("").to_string());
                let mut files = held.lock().unwrap();
                let tag = files.get(&path).map(|f| format!("\"{}-{}\"", f.len(), f.iter().map(|b| *b as u64).sum::<u64>()));
                let (code, body) = match (method, &tag) {
                    ("PUT", _) if path.contains("enorme") => (413, vec![]),
                    ("PUT", Some(_)) if field("If-None-Match").is_some() => (412, vec![]),
                    ("PUT", t) if field("If-Match").is_some_and(|m| Some(&m) != t.as_ref()) => (412, vec![]),
                    ("PUT", _) => {
                        files.insert(path.clone(), req[head..].to_vec());
                        (201, vec![])
                    }
                    ("GET", Some(_)) => (200, files[&path].clone()),
                    ("HEAD", Some(_)) => (200, vec![]),
                    ("MKCOL", _) => (201, vec![]),
                    _ => (404, vec![]),
                };
                let tag = tag.map(|t| format!("ETag: {t}\r\n")).unwrap_or_default();
                let _ = c.write_all(format!("HTTP/1.1 {code} x\r\n{tag}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = c.write_all(&body);
            }
        });
        Server { url, files }
    }

    #[test]
    fn the_password_never_reaches_the_cloud() {
        let sv = server();
        let mut lib = Library::default();
        lib.add_song("Um\n".into());
        lib.settings.cloud_pass = "SEGREDO".into();
        lib.save_profile("Voz");
        // as profiles saved by older versions
        lib.profiles[0].1.cloud_pass = "SEGREDO".into();
        send(&Dav::new(&sv.url, "eu", "SEGREDO"), &lib).unwrap();
        let files = sv.files.lock().unwrap();
        let sent = String::from_utf8_lossy(&files["/palco-biblioteca.json"]).to_string();
        assert!(sent.contains("Um") && !sent.contains("SEGREDO"));
    }

    #[test]
    fn a_file_the_server_refuses_does_not_hold_back_the_songs() {
        let sv = server();
        let dav = Dav::new(&sv.url, "", "");
        let d = std::env::temp_dir().join(format!("palco-test-cloud-{}", sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        let mut a = Library::default();
        let id = a.add_song("Um\n".into());
        for name in ["enorme.pdf", "Canção 1.pdf"] {
            std::fs::write(d.join(name), name).unwrap();
            a.attach(id, &d.join(name), &d.join("a")).unwrap();
        }
        let sent = send(&dav, &a).unwrap();
        assert_eq!((sent.files, sent.failed), (1, vec!["enorme.pdf".to_string()]));
        // the other device gets the song and the file that went
        let (cloud, failed) = get(&dav, &d.join("b")).unwrap().unwrap();
        assert_eq!(failed, ["enorme.pdf"]);
        let mut b = Library::default();
        sync::merge(&mut b, &cloud, &d.join("b"));
        assert_eq!(std::fs::read_to_string(&b.songs[0].files[1].path).unwrap(), "Canção 1.pdf");
    }

    #[test]
    fn sending_does_not_undo_what_another_device_sent() {
        let sv = server();
        let dav = Dav::new(&sv.url, "", "");
        let mut a = Library::default();
        a.add_song("Um\n".into());
        send(&dav, &a).unwrap();
        let mut b = Library::default();
        b.add_song("Dois\n".into());
        assert!(send(&dav, &b).is_err(), "B has not seen A's song");
        let (cloud, _) = get(&dav, &std::env::temp_dir()).unwrap().unwrap();
        sync::merge(&mut b, &cloud, std::path::Path::new("/tmp"));
        send(&dav, &b).unwrap();
        assert_eq!(library(&dav).unwrap().unwrap().0.songs.len(), 2);
        // sent by another device between our reading and our writing
        let stale = OnlyIf::Still("\"1-1\"".into());
        assert!(dav.put(CLOUD_FILE, b"{}", stale).is_err());
    }
}
