//! Devices that talk to each other, for real on 127.0.0.1: the cloud, computer and tablet,
//! the band, the projector and MIDI. Pressed through the screen where there is a button.

use super::tests::app;
use super::*;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use std::time::{Duration, Instant};
use webdav::{Fault, Server};

mod webdav;

/// One device: an app with its own folders, removed at the end.
struct Device {
    h: Harness<'static, PalcoApp>,
    dir: PathBuf,
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// One nobody uses, not even another run of the tests or a Palco in use on this computer.
/// Below those the system gives to outgoing connections, which would take it between uses.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let first = std::process::id() as u16 % 200 * 50;
    loop {
        let port = 20_000 + first.wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed)) % 10_000;
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

fn device(songs: &[&str]) -> Device {
    let dir = std::env::temp_dir().join(format!("palco-devices-{}", crate::sync::new_uid()));
    std::fs::create_dir_all(dir.join("anexos")).unwrap();
    let mut h = app();
    h.set_size(vec2(1280.0, 800.0));
    let a = h.state_mut();
    a.conn.ports = nets::Ports { band: free_port(), sync: free_port(), screen: free_port() };
    a.lib = Library::default();
    for s in songs {
        a.lib.add_song(s.to_string());
    }
    a.current = a.lib.songs.first().map(|s| s.id);
    a.active_set = None;
    a.data_file = Some(dir.join("library.json"));
    a.export_dir = Some(dir.join("copias"));
    a.files_dir = Some(dir.join("anexos"));
    Device { h, dir }
}

fn click(pos: egui::Pos2) -> [egui::Event; 3] {
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    [egui::Event::PointerMoved(pos), button(true), button(false)]
}

impl Device {
    fn a(&mut self) -> &mut PalcoApp {
        self.h.state_mut()
    }

    /// Press what is written so.
    fn press(&mut self, label: &str) {
        self.h.run_steps(2);
        self.h.get_by_label(tr(label)).click();
        self.h.run_steps(2);
    }

    /// Press the first row under this heading (rows are drawn without names).
    fn press_row(&mut self, heading: &str) {
        self.h.run_steps(2);
        let above = self.h.get_by_label(tr(heading)).raw_bounds().unwrap();
        let gap = self.h.ctx.style().spacing.item_spacing.y;
        let y = above.y1 as f32 + gap + 22.0;
        self.h.input_mut().events.extend(click(pos2(above.x0 as f32 + 30.0, y)));
        self.h.run_steps(2);
    }

    /// Draw until this is so, for ten seconds at most.
    fn until(&mut self, what: &str, done: impl Fn(&PalcoApp) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done(self.h.state()) {
            assert!(Instant::now() < end, "never: {what}");
            std::thread::sleep(Duration::from_millis(5));
            self.h.run_steps(1);
        }
    }

    fn texts(&self) -> Vec<String> {
        let mut v: Vec<String> = self.h.state().lib.songs.iter().map(|s| s.text.clone()).collect();
        v.sort();
        v
    }

    fn edit(&mut self, from: &str, to: &str) {
        self.a().lib.songs.iter_mut().find(|s| s.text == from).unwrap().text = to.into();
    }

    fn delete(&mut self, text: &str) {
        let id = self.a().lib.songs.iter().find(|s| s.text == text).unwrap().id;
        self.a().lib.delete_song(id);
    }

    fn attach(&mut self, song: &str, name: &str, bytes: &[u8]) {
        let from = self.dir.join(name);
        std::fs::write(&from, bytes).unwrap();
        let dir = self.a().files_dir();
        let id = self.a().lib.songs.iter().find(|s| s.text == song).unwrap().id;
        self.a().lib.attach(id, &from, &dir).unwrap();
    }

    fn attached(&self, song: &str) -> Vec<Option<Vec<u8>>> {
        self.h.state().lib.songs.iter().find(|s| s.text == song).unwrap().files.iter().map(|f| std::fs::read(&f.path).ok()).collect()
    }

    fn on_cloud(mut self, url: &str) -> Self {
        let s = &mut self.a().lib.settings;
        s.cloud_url = url.into();
        self.a().panel = Some(Panel::Cloud);
        self
    }

    fn cloud(&mut self, button: &str) {
        self.press(button);
        self.until("the cloud answers", |a| a.conn.cloud_rx.is_none());
    }

    fn sync(&mut self) {
        self.cloud("Sincronizar (juntar e enviar)");
    }

    /// All that the cloud screen says after a sync.
    fn said(&self) -> String {
        let c = &self.h.state().conn;
        format!("{} | {}", c.cloud_status, c.cloud_note)
    }
}

// ------------------------------------------------------------ cloud

#[test]
fn the_first_sync_sends_the_library_to_an_empty_folder() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    a.sync();
    assert!(sv.state().files.contains_key("/palco-biblioteca.json"), "{}", a.said());
    let mut b = device(&["Dois\n"]).on_cloud(&sv.url);
    b.sync();
    a.sync();
    assert_eq!((a.texts(), b.texts()), (vec!["Dois\n".into(), "Um\n".into()], vec!["Dois\n".into(), "Um\n".into()]));
}

#[test]
fn a_folder_that_is_not_there_yet_is_made() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&format!("{}Palco", sv.url));
    a.attach("Um\n", "pauta.pdf", b"pauta");
    a.sync();
    assert!(sv.state().files.contains_key("/Palco/palco-biblioteca.json"), "{}", a.said());
    assert_eq!(sv.state().files.len(), 2);
    // but not a whole path: that is an address typed wrong
    let mut b = device(&["Um\n"]).on_cloud(&format!("{}engano/Palco", sv.url));
    b.sync();
    assert!(b.said().contains("folder"), "{}", b.said());
}

/// What the server refuses is said in words, never as a code, and nothing here changes.
#[test]
fn refusals_are_explained() {
    for (button, method, code, word) in [
        ("Sincronizar (juntar e enviar)", "GET", 401, "password"),
        ("Sincronizar (juntar e enviar)", "GET", 403, "permission"),
        ("Sincronizar (juntar e enviar)", "GET", 405, "WebDAV"),
        ("Sincronizar (juntar e enviar)", "GET", 500, "server"),
        ("Só enviar", "PUT", 401, "password"),
        ("Só enviar", "PUT", 403, "permission"),
        ("Só enviar", "PUT", 409, "folder"),
        ("Só enviar", "PUT", 507, "space"),
        ("Só enviar", "PUT", 503, "server"),
        ("Substituir pela da nuvem", "GET", 404, "no library"),
    ] {
        let sv = Server::start();
        sv.state().faults.push((method, "biblioteca", Fault::Status(code)));
        let mut a = device(&["Um\n"]).on_cloud(&sv.url);
        a.cloud(button);
        let said = a.said();
        assert!(said.contains(word) && !said.contains("status code"), "{method} {code}: {said}");
        assert_eq!(a.texts(), ["Um\n"]);
        assert!(a.a().lib.songs[0].synced.is_none(), "{method} {code}");
    }
}

#[test]
fn a_wrong_password_is_said_and_the_right_one_works() {
    let sv = Server::start();
    sv.state().login = Some("YW5hOnNlZ3JlZG8="); // ana:segredo
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    let s = &mut a.a().lib.settings;
    (s.cloud_user, s.cloud_pass) = ("ana".into(), "engano".into());
    a.sync();
    assert!(a.said().contains("password"), "{}", a.said());
    a.a().lib.settings.cloud_pass = "segredo".into();
    a.sync();
    assert_eq!(sv.state().files.len(), 1, "{}", a.said());
}

#[test]
fn without_a_network_the_person_is_told_in_words() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let mut a = device(&["Um\n"]).on_cloud(&format!("http://{closed}/"));
    a.sync();
    assert!(a.said().contains("network"), "{}", a.said());
}

/// A server that answers "it is somewhere else" took nothing.
#[test]
fn a_redirect_is_not_taken_for_success() {
    for code in [301, 302, 307, 308] {
        let (sv, other) = (Server::start(), Server::start());
        other.state().files.insert("/login".into(), (b"<html>login</html>".to_vec(), 1));
        let at = format!("{}login", other.url);
        for m in ["PUT", "HEAD", "GET"] {
            sv.state().faults.push((m, "anexos/", Fault::Moved(code, at.clone())));
        }
        sv.state().faults.push(("PUT", "biblioteca", Fault::Moved(code, at.clone())));
        let mut a = device(&["Um\n"]).on_cloud(&sv.url);
        a.attach("Um\n", "pauta.pdf", b"pauta");
        a.cloud("Só enviar");
        assert!(a.a().lib.songs[0].synced.is_none() && a.said().contains(&at), "{code}: {}", a.said());
        // nor is a login page a sheet
        sv.state().faults.pop();
        a.sync();
        let mut b = device(&[]).on_cloud(&sv.url);
        b.sync();
        assert_eq!(b.attached("Um\n"), [None], "{code}");
        assert!(b.said().contains("pauta.pdf"), "{}", b.said());
    }
}

/// A big file on a slow line takes its time; a server that says nothing does not hold the app.
#[test]
fn a_slow_line_brings_the_file_and_a_silent_server_gives_up() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    a.attach("Um\n", "pauta.pdf", &vec![7; 400_000]);
    a.sync();
    let patience = Duration::from_millis(600);
    let mut dav = crate::cloud::Dav::new(&sv.url, "", "");
    dav.patience = patience;
    // five pieces: together they take longer than the patience, each of them less
    sv.state().faults.push(("GET", "anexos/", Fault::Slow(5, patience / 4)));
    let into = a.dir.join("outro");
    let (lib, failed) = crate::cloud::get(&dav, &into).unwrap().unwrap();
    assert!(failed.is_empty());
    assert_eq!(std::fs::read(into.join(crate::sync::file_name(&lib.songs[0].files[0].path))).unwrap(), vec![7; 400_000]);
    sv.state().faults.push(("GET", "biblioteca", Fault::Slow(1, patience * 5)));
    let t = Instant::now();
    let e = crate::cloud::get(&dav, &into).err().unwrap();
    assert!(t.elapsed() < patience * 4 && e.contains("network"), "{:?} {e}", t.elapsed());
}

#[test]
fn a_cut_download_changes_nothing_and_is_tried_again() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    a.attach("Um\n", "pauta.pdf", &vec![7; 300_000]);
    a.sync();
    let mut b = device(&["Dois\n"]).on_cloud(&sv.url);
    sv.state().faults.push(("GET", "biblioteca", Fault::Cut));
    b.sync();
    assert_eq!(b.texts(), ["Dois\n"]);
    assert!(b.said().contains("Error"), "{}", b.said());
    sv.state().faults[0] = ("GET", "anexos/", Fault::Cut);
    b.sync();
    assert_eq!(b.attached("Um\n"), [None], "half a sheet is no sheet");
    assert!(b.said().contains("pauta.pdf"), "{}", b.said());
    sv.state().faults.clear();
    b.sync();
    assert_eq!(b.attached("Um\n"), [Some(vec![7; 300_000])]);
}

/// Three devices, with and without version tags: edits, deletions, sets, conflicts, files.
#[test]
fn three_devices_keep_the_same_library() {
    for tags in [true, false] {
        let sv = Server::start();
        sv.state().tags = tags;
        let mut a = device(&["Um\n", "Dois\n", "Três\n"]).on_cloud(&sv.url);
        let ids: Vec<u64> = a.a().lib.songs.iter().map(|s| s.id).collect();
        a.a().lib.push_set("Domingo", false, ids);
        a.attach("Um\n", "Canção #1 100%.pdf", b"pauta");
        a.sync();
        let (mut b, mut c) = (device(&[]).on_cloud(&sv.url), device(&["Quatro\n"]).on_cloud(&sv.url));
        b.sync();
        c.sync();
        a.edit("Um\n", "Um\nde A\n");
        b.edit("Um\n", "Um\nde B\n");
        c.delete("Dois\n");
        for _ in 0..2 {
            for d in [&mut a, &mut b, &mut c] {
                d.sync();
            }
        }
        for d in [&mut a, &mut b, &mut c] {
            // the last to meet the conflict keeps its own
            assert_eq!(d.texts(), ["Quatro\n", "Três\n", "Um\nde B\n"], "tags {tags}: {}", d.said());
            assert_eq!(d.attached("Um\nde B\n"), [Some(b"pauta".to_vec())]);
            assert_eq!((d.a().lib.sets.len(), d.a().lib.sets[0].songs.len()), (1, 2));
        }
        assert!(b.a().lib.trash.iter().any(|t| t.song.text == "Um\nde A\n"));
        // and it is all on disk
        assert_eq!(Library::load(&b.dir.join("library.json")).unwrap().songs.len(), 3);
    }
}

#[test]
fn replacing_takes_the_clouds_library_and_keeps_a_copy() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    a.attach("Um\n", "pauta.pdf", b"pauta");
    a.sync();
    let mut b = device(&["Minha\n"]).on_cloud(&sv.url);
    b.a().lib.settings.band_name = "Tablet da Ana".into();
    b.cloud("Substituir pela da nuvem");
    assert_eq!((b.texts(), b.attached("Um\n")), (vec!["Um\n".into()], vec![Some(b"pauta".to_vec())]));
    assert_eq!(b.a().lib.settings.band_name, "Tablet da Ana");
    assert_eq!(Library::load(&b.dir.join("copias/palco-antes-da-nuvem.json")).unwrap().songs[0].text, "Minha\n");
    assert!(b.a().current_song().is_some_and(|s| s.text == "Um\n"));
}

#[test]
fn it_syncs_when_the_app_opens_once_the_server_is_known() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    a.sync();
    let mut b = device(&["Dois\n"]).on_cloud(&sv.url);
    b.sync();
    b.press("Sincronizar ao abrir a app");
    assert!(b.a().lib.settings.cloud_auto);
    a.sync();
    a.edit("Um\n", "Um\nnova\n");
    a.sync();
    // opened again
    b.a().conn = Default::default();
    b.a().shot_mode = false;
    b.a().panel = None;
    b.until("it brings the edit in", |a| a.lib.songs.iter().any(|s| s.text == "Um\nnova\n"));
}

/// A library made to hurt: names that point outside, and at this device's own files.
#[test]
fn names_from_the_cloud_never_leave_the_folder() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    let secret = a.dir.join("segredo.pdf");
    std::fs::write(&secret, "SEGREDO").unwrap();
    let mut evil = Library::default();
    for path in ["../../fora.pdf", "..\\..\\fora.pdf", &secret.to_string_lossy(), "/etc/hosts", "%2e%2e%2ffora.pdf"] {
        let id = evil.add_song(format!("{path}\n"));
        let f = crate::song::Attachment { name: "x.pdf".into(), path: path.into(), kind: crate::sheet::FileKind::Pdf };
        evil.song_mut(id).unwrap().files.push(f);
    }
    sv.state().files.insert("/palco-biblioteca.json".into(), (serde_json::to_vec(&evil).unwrap(), 1));
    sv.state().files.insert("/anexos/fora.pdf".into(), (b"mal".to_vec(), 1));
    for button in ["Sincronizar (juntar e enviar)", "Substituir pela da nuvem", "Só enviar"] {
        a.cloud(button);
        let dir = a.a().files_dir();
        for f in a.a().lib.songs.iter().flat_map(|s| &s.files) {
            assert_eq!(Path::new(&f.path).parent(), Some(dir.as_path()), "{}", f.path);
        }
    }
    assert!(!a.dir.join("fora.pdf").exists() && !a.dir.parent().unwrap().join("fora.pdf").exists());
    assert!(!sv.state().files.values().any(|f| f.0 == b"SEGREDO"));
}

/// The folder was emptied on the server: that deletes nothing here.
#[test]
fn an_emptied_folder_is_filled_again() {
    let sv = Server::start();
    let mut a = device(&["Um\n", "Dois\n"]).on_cloud(&sv.url);
    a.sync();
    sv.state().files.clear();
    a.sync();
    assert_eq!(a.texts(), ["Dois\n", "Um\n"]);
    let mut b = device(&[]).on_cloud(&sv.url);
    b.sync();
    assert_eq!(b.texts(), ["Dois\n", "Um\n"]);
}

#[test]
fn an_address_without_https_is_explained() {
    let mut a = device(&["Um\n"]).on_cloud("nuvem.invalid/Palco");
    a.sync();
    assert!(a.said().contains("https://"), "{}", a.said());
}

// ------------------------------------------------------------ computer and tablet

const SERVE: &str = "Deixar os outros aparelhos sincronizar com este (use no computador)";

/// Draw both until the tablet has its answer.
fn meet(pc: &mut Device, tab: &mut Device) {
    let end = Instant::now() + Duration::from_secs(60);
    while tab.a().sync.visit.is_some() {
        assert!(Instant::now() < end, "{} / {}", pc.a().sync.status, tab.a().sync.status);
        pc.h.run_steps(1);
        tab.h.run_steps(1);
        std::thread::sleep(Duration::from_millis(5));
    }
    // the tablet's files may still be on their way
    pc.until("the computer is done", |a| a.sync.server.as_ref().is_none_or(|s| s.line.lock().unwrap().is_none()));
    pc.h.run_steps(1);
}

/// The computer answering at its address, and the tablet with its code and address written.
fn pair(pc: &[&str], tab: &[&str]) -> (Device, Device) {
    let (mut pc, mut tab) = (device(pc), device(tab));
    tab.a().conn.ports = pc.a().conn.ports;
    pc.a().panel = Some(Panel::Sync);
    tab.a().panel = Some(Panel::Sync);
    pc.press(SERVE);
    assert!(pc.a().sync.server.is_some());
    tab.a().sync.code_text = pc.a().lib.settings.lan_code.clone();
    tab.a().sync.addr_text = "127.0.0.1".into();
    (pc, tab)
}

/// Wait until the computer is talking to somebody.
fn on_the_line(pc: &mut Device) {
    pc.until("somebody comes in", |a| a.sync.server.as_ref().unwrap().line.lock().unwrap().is_some());
}

#[test]
fn computer_and_tablet_by_the_buttons() {
    let (mut pc, mut tab) = pair(&["Um\n"], &["Dois\n"]);
    pc.attach("Um\n", "pauta.pdf", b"do computador");
    tab.attach("Dois\n", "foto.png", b"do tablet");
    tab.press("Sincronizar");
    meet(&mut pc, &mut tab);
    assert_eq!((pc.texts(), tab.texts()), (vec!["Dois\n".to_string(), "Um\n".into()], vec!["Dois\n".to_string(), "Um\n".into()]));
    assert_eq!(tab.attached("Um\n"), [Some(b"do computador".to_vec())]);
    assert_eq!(pc.attached("Dois\n"), [Some(b"do tablet".to_vec())]);
    // the remembered computer, and the code changed meanwhile
    let old = tab.a().sync.code_text.clone();
    pc.press("Mudar o código");
    assert_ne!(pc.a().lib.settings.lan_code, old);
    tab.edit("Um\n", "Um\ndo tablet\n");
    let again = crate::tf!("Sincronizar agora ({last})", last = "127.0.0.1");
    tab.press(&again);
    meet(&mut pc, &mut tab);
    assert!(tab.a().sync.status.contains("wrong code"), "{}", tab.a().sync.status);
    assert!(pc.texts().contains(&"Um\n".to_string()));
    tab.a().sync.code_text = pc.a().lib.settings.lan_code.clone();
    tab.press(&again);
    meet(&mut pc, &mut tab);
    assert!(pc.texts().contains(&"Um\ndo tablet\n".to_string()), "{}", tab.a().sync.status);
    // and it goes on after both are closed and opened: what was seen is on disk
    let saved = Library::load(&tab.dir.join("library.json")).unwrap();
    assert_eq!((saved.settings.lan_last.as_str(), saved.lan_bases.len()), ("127.0.0.1", 1));
    // off: nobody answers
    pc.press(SERVE);
    std::thread::sleep(nets::LOOK * 20);
    tab.press(&again);
    meet(&mut pc, &mut tab);
    let at = format!("connect to 127.0.0.1:{}", tab.a().conn.ports.sync);
    assert!(tab.a().sync.status.contains(&at), "{}", tab.a().sync.status);
}

/// Off and on again, even while somebody holds the line.
#[test]
fn answering_can_be_turned_off_and_on_at_once() {
    let (mut pc, mut tab) = pair(&["Um\n"], &[]);
    pc.press(SERVE);
    pc.press(SERVE);
    assert!(pc.a().sync.server.is_some(), "{}", pc.a().sync.server_error);
    let silent = std::net::TcpStream::connect(("127.0.0.1", pc.a().conn.ports.sync)).unwrap();
    on_the_line(&mut pc);
    pc.press(SERVE);
    pc.press(SERVE);
    assert!(pc.a().sync.server.is_some(), "{}", pc.a().sync.server_error);
    tab.press("Sincronizar");
    meet(&mut pc, &mut tab);
    assert_eq!(tab.texts(), ["Um\n"], "{}", tab.a().sync.status);
    drop(silent);
}

/// Somebody who gives the code one byte at a time does not keep the tablet out.
#[test]
fn a_visitor_that_dawdles_is_shown_out() {
    use std::io::Write;
    let (mut pc, mut tab) = pair(&["Um\n"], &[]);
    let mut slow = std::net::TcpStream::connect(("127.0.0.1", pc.a().conn.ports.sync)).unwrap();
    std::thread::spawn(move || {
        let _ = slow.write_all(&4000u32.to_le_bytes());
        while slow.write_all(b" ").is_ok() {
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    on_the_line(&mut pc);
    let t = Instant::now();
    tab.press("Sincronizar");
    meet(&mut pc, &mut tab);
    assert_eq!(tab.texts(), ["Um\n"], "{}", tab.a().sync.status);
    assert!(t.elapsed() < Duration::from_secs(6), "{:?}", t.elapsed());
}

#[test]
fn guessing_from_many_connections_gets_five_tries() {
    let (mut pc, _tab) = pair(&["Um\n"], &[]);
    let port = pc.a().conn.ports.sync;
    let code: u32 = pc.a().lib.settings.lan_code.parse().unwrap();
    let guesses: Vec<_> = (1..=12)
        .map(|n| {
            std::thread::spawn(move || {
                let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
                s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
                let wrong = format!("{:06}", (code + n) % 1_000_000);
                Some(matches!(crate::lan::visit(&mut s, &wrong, Default::default(), &Default::default(), &Default::default(), Path::new("/none")), Err(Ok(_))))
            })
        })
        .collect();
    let judged = guesses.into_iter().map(|g| g.join().unwrap()).filter(|j| *j == Some(true)).count();
    assert_eq!(judged as u32, crate::lan::MAX_WRONG);
    pc.until("it turns itself off", |a| a.sync.server.is_none());
    assert!(!pc.a().lib.settings.lan_serve && pc.a().lib.settings.lan_code != format!("{code:06}"));
}

/// Passes everything on to the computer, and cuts the line after so many bytes of its answer.
fn bad_line(port: u16, bytes: usize) -> String {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (mut tab, _) = l.accept().unwrap();
        let mut pc = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (mut from, mut to) = (tab.try_clone().unwrap(), pc.try_clone().unwrap());
        std::thread::spawn(move || std::io::copy(&mut from, &mut to));
        let (mut left, mut b) = (bytes, [0u8; 8192]);
        while left > 0 {
            let Ok(n) = pc.read(&mut b[..left.min(8192)]) else { break };
            if n == 0 || tab.write_all(&b[..n]).is_err() {
                break;
            }
            left -= n;
        }
        let _ = pc.shutdown(std::net::Shutdown::Both);
        let _ = tab.shutdown(std::net::Shutdown::Both);
    });
    at
}

/// On a bad line each try brings some of the sheets, and what came is not sent again.
#[test]
fn an_interrupted_sync_goes_on_where_it_was() {
    let (mut pc, mut tab) = pair(&["Um\n"], &["Dois\n"]);
    for n in 0..6 {
        pc.attach("Um\n", &format!("pauta{n}.pdf"), &vec![n; 200_000]);
    }
    let mut tries = 0;
    while tab.texts().len() < 2 {
        tries += 1;
        assert!(tries < 6, "never ends: {}", tab.a().sync.status);
        tab.a().sync.addr_text = bad_line(pc.a().conn.ports.sync, 500_000);
        tab.press("Sincronizar");
        meet(&mut pc, &mut tab);
        if tab.texts().len() < 2 {
            assert!(tab.a().sync.status.contains("connection"), "{}", tab.a().sync.status);
        }
    }
    assert!(tries > 1);
    assert!(tab.attached("Um\n").iter().all(|f| f.as_ref().is_some_and(|b| b.len() == 200_000)));
    assert_eq!((pc.texts().len(), pc.a().lib.trash.len()), (2, 0));
    let left = std::fs::read_dir(tab.dir.join("anexos")).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().ends_with(".part")).count();
    assert_eq!(left, 0);
}

#[test]
fn a_large_library_goes_over_the_network() {
    let (mut pc, mut tab) = pair(&[], &[]);
    let words = "[G]Uma linha com [D]palavras e [Em]acordes\n".repeat(40);
    for n in 0..3000 {
        pc.a().lib.add_song(format!("Música {n}\n{words}"));
    }
    let ids: Vec<u64> = pc.a().lib.songs.iter().map(|s| s.id).collect();
    pc.a().lib.push_set("Todas", true, ids);
    pc.a().panel = None;
    let t = Instant::now();
    tab.press("Sincronizar");
    meet(&mut pc, &mut tab);
    println!("3000 songs: {:?}", t.elapsed());
    assert_eq!((tab.a().lib.songs.len(), tab.a().lib.sets[0].songs.len()), (3000, 3000));
    tab.a().lib.songs[7].text.push_str("mais\n");
    let t = Instant::now();
    tab.press("Sincronizar");
    meet(&mut pc, &mut tab);
    println!("again: {:?}", t.elapsed());
    assert!(pc.a().lib.songs[7].text.ends_with("mais\n") && t.elapsed() < Duration::from_secs(20));
}
