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
    for _ in 0..10_000 {
        let port = 20_000 + first.wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed)) % 10_000;
        match std::net::TcpListener::bind(("127.0.0.1", port)) {
            Ok(_) => return port,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => continue,
            Err(e) => panic!("cannot bind a test socket: {e}"),
        }
    }
    panic!("no free test port")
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
    // and what this device had seen in the right one stays, on disk too
    let seen = |l: &Library| (l.songs[0].synced, l.synced_with.clone());
    let before = seen(&a.a().lib);
    assert!(before.0.is_some());
    a.a().lib.settings.cloud_url = format!("{}engano/Palco", sv.url);
    a.sync();
    a.a().save_now().unwrap();
    assert!(a.said().contains("folder"), "{}", a.said());
    assert_eq!((seen(&a.a().lib), seen(&Library::load(&a.dir.join("library.json")).unwrap())), (before.clone(), before));
}

/// One device types the address wrong and puts it right: its old version of a song does not
/// win over the newer one the other device sent meanwhile.
#[test]
fn a_mistyped_address_does_not_bring_an_old_version_back() {
    // in a folder that cannot be made, and in one that is made and filled
    for wrong in ["engano/Palco", "Palcoo"] {
        mistyped(wrong);
    }
}

fn mistyped(wrong: &str) {
    let sv = Server::start();
    let (mut a, mut b) = (device(&["X1\n"]).on_cloud(&sv.url), device(&[]).on_cloud(&sv.url));
    a.sync();
    b.sync();
    for (from, to) in [("X1\n", "X2\n"), ("X2\n", "X3\n")] {
        b.edit(from, to);
        b.sync();
    }
    a.a().lib.settings.cloud_url = format!("{}{wrong}", sv.url);
    a.sync();
    a.a().lib.settings.cloud_url = sv.url.clone();
    a.sync();
    assert_eq!((a.texts(), a.a().lib.trash.len()), (vec!["X3\n".to_string()], 0), "{}", a.said());
    b.sync();
    assert_eq!((b.texts(), b.a().lib.trash.len()), (vec!["X3\n".to_string()], 0), "{}", b.said());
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

/// Where the password goes is not for a server to say.
#[test]
fn a_redirect_to_another_server_is_not_recommended() {
    let sv = Server::start();
    let mut a = device(&["Um\n"]).on_cloud(&sv.url);
    for to in ["https://engano.pt/dav/", "//engano.pt/dav/"] {
        sv.state().faults.push(("GET", "biblioteca", Fault::Moved(302, to.into())));
        a.sync();
        assert!(a.said().contains("engano.pt") && a.said().contains("only if you know it"), "{}", a.said());
        sv.state().faults.clear();
    }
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
        assert!(a.a().lib.songs[0].synced.is_none() && a.said().contains("another one (127.0.0.1)"), "{code}: {}", a.said());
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
    // nor does one that sends a byte now and then: at this pace the library takes minutes
    let size = sv.state().files["/palco-biblioteca.json"].0.len();
    sv.state().faults.last_mut().unwrap().2 = Fault::Slow(size, patience / 10);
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
    pc.until("it answers", |a| a.sync.server.as_ref().unwrap().gate.is_open());
    let silent = std::net::TcpStream::connect(("127.0.0.1", pc.a().conn.ports.sync)).unwrap();
    on_the_line(&mut pc);
    pc.press(SERVE);
    pc.press(SERVE);
    pc.until("it answers", |a| a.sync.server.as_ref().unwrap().gate.is_open());
    tab.press("Sincronizar");
    meet(&mut pc, &mut tab);
    assert_eq!(tab.texts(), ["Um\n"], "{}", tab.a().sync.status);
    drop(silent);
}

/// A port in use holds nobody's screen: it opens once it is free, or it is said that it is not.
#[test]
fn a_port_in_use_does_not_hold_the_screen() {
    let taken = |port: u16| std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    for freed in [true, false] {
        let mut d = device(&["Um\n"]);
        let ports = d.a().conn.ports;
        let held = [ports.sync, ports.band, ports.screen].map(taken);
        let ctx = d.h.ctx.clone();
        let t = Instant::now();
        d.a().sync_serve_start(&ctx);
        d.a().band_lead(0.0);
        d.a().present_start(&ctx);
        assert!(t.elapsed() < Duration::from_millis(300), "{:?}", t.elapsed());
        if freed {
            drop(held);
            d.until("all three are open", |a| a.sync.server.as_ref().unwrap().gate.is_open() && a.conn.leader.as_ref().unwrap().gate().is_open() && a.present.gate.is_open());
            assert!(d.a().sync.server_error.is_empty() && d.a().present.error.is_empty());
        } else {
            let said = std::cell::Cell::new(false);
            d.until("all three give up", |a| {
                said.set(said.get() || a.toast.as_ref().is_some_and(|t| t.0.contains(&ports.band.to_string())));
                a.sync.server.is_none() && a.conn.role == 0 && !a.present.on
            });
            assert!(said.get() && d.a().sync.server_error.contains(&ports.sync.to_string()) && d.a().present.error.contains(&ports.screen.to_string()));
        }
    }
}

/// Turned off while it still waits for its port, it does not open later.
#[test]
fn a_port_given_up_is_not_opened() {
    let mut d = device(&["Um\n"]);
    let port = d.a().conn.ports.screen;
    let held = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    let ctx = d.h.ctx.clone();
    d.a().present_start(&ctx);
    d.a().present_stop();
    drop(held);
    std::thread::sleep(Duration::from_millis(100));
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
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
    let mut had = 0;
    while tab.texts().len() < 2 {
        tries += 1;
        assert!(tries < 6, "never ends: {}", tab.a().sync.status);
        tab.a().sync.addr_text = bad_line(pc.a().conn.ports.sync, 500_000);
        tab.press("Sincronizar");
        meet(&mut pc, &mut tab);
        if tab.texts().len() < 2 {
            assert!(tab.a().sync.status.contains("connection"), "{}", tab.a().sync.status);
            assert!(tab.a().sync.came.len() > had, "nothing new came");
            had = tab.a().sync.came.len();
        }
    }
    assert!(tries > 1);
    assert!(tab.attached("Um\n").iter().all(|f| f.as_ref().is_some_and(|b| b.len() == 200_000)));
    assert_eq!((pc.texts().len(), pc.a().lib.trash.len()), (2, 0));
    let left = std::fs::read_dir(tab.dir.join("anexos")).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().ends_with(".part")).count();
    assert_eq!(left, 0);
}

/// The files of songs deleted for good, still in the folder, are nobody else's business.
#[test]
fn the_names_of_files_no_song_has_stay_here() {
    let mut tab = device(&["Um\n"]);
    tab.attach("Um\n", "pauta.pdf", b"pauta");
    std::fs::write(tab.dir.join("anexos/segredo.pdf"), "x").unwrap();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = l.local_addr().unwrap().to_string();
    let dir = tab.dir.clone();
    let computer = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut have = Vec::new();
        let _ = crate::lan::serve(&mut s, "pc", &dir, |_| true, |hello| {
            have = hello.have;
            None
        });
        have
    });
    let ctx = tab.h.ctx.clone();
    tab.a().sync_now(&ctx, at);
    let have = computer.join().unwrap();
    assert!(have.len() == 1 && have[0].ends_with("-pauta.pdf"), "{have:?}");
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

// ------------------------------------------------------------ band

const SONG: &str = "Um\nKey: C\n\nVerso 1:\n[C]primeira linha\n[G]segunda\n\nRefrão:\n[F]terceira linha\n[C]quarta\n";

fn follower(lead: &mut Device, songs: &[&str]) -> Device {
    let mut d = device(songs);
    d.a().conn.ports = lead.a().conn.ports;
    d.a().panel = Some(Panel::Band);
    d.a().conn.ip_text = "127.0.0.1".into();
    // the first is the row's, if any; the button by the address is the only one here
    d.press("Seguir");
    assert_eq!(d.a().conn.role, 2);
    d
}

fn draw_all(all: &mut [&mut Device], what: &str, done: impl Fn(&[&mut Device]) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done(all) {
        assert!(Instant::now() < end, "never: {what}");
        for d in all.iter_mut() {
            d.h.run_steps(1);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_band_follows_the_leader() {
    let mut lead = device(&[SONG, "Dois\nKey: D\n[D]lá\n"]);
    lead.a().panel = Some(Panel::Band);
    lead.press("Ser o líder (os outros seguem este)");
    assert_eq!(lead.a().conn.role, 1);
    // one has the song in another key, one the same, one does not have it
    let mut same = follower(&mut lead, &["Outra\n", SONG]);
    let mut in_d = follower(&mut lead, &["Outra\n", "Um\nKey: D\n[D]primeira linha\n"]);
    let mut without = follower(&mut lead, &["Outra\n"]);
    // the player is told, with the panel closed too
    let told = std::cell::Cell::new(false);
    draw_all(&mut [&mut lead, &mut same, &mut in_d, &mut without], "all are there", |d| {
        told.set(told.get() || d[3].h.state().toast.as_ref().is_some_and(|t| t.0.contains("Um")));
        let on = |i: usize| d[i].h.state().current_song().is_some_and(|s| s.text.starts_with("Um\n"));
        d[0].h.state().conn.leader.as_ref().unwrap().followers() == 3 && told.get() && on(1) && on(2)
    });
    assert_eq!(without.texts(), ["Outra\n"]);
    // the leader's key, page and section
    lead.a().set_current_transpose(2);
    lead.a().lib.settings.stage_mode = true;
    same.a().lib.settings.stage_mode = true;
    lead.a().panel = None;
    lead.h.run_steps(3);
    lead.a().turn_page(1, 1.0);
    draw_all(&mut [&mut lead, &mut same, &mut in_d], "the key and the section", |d| {
        let shift = |i: usize| { let a = d[i].h.state(); a.song_transpose(&a.current_song().unwrap()) };
        shift(1) == 2 && shift(2) == 0 && d[1].h.state().page == 1
    });
    assert_eq!(same.a().selected_section, Some(1));
    // and nothing of it stays in the follower's own songs
    assert!(same.a().lib.songs.iter().all(|s| s.transpose == 0));
    // a message, and one who comes late
    lead.a().show_flash("Repetir o refrão".into(), 1.0);
    let mut late = follower(&mut lead, &[]);
    late.a().conn.take_songs = true;
    draw_all(&mut [&mut lead, &mut same], "the message", |d| d[1].h.state().flash.as_ref().is_some_and(|f| f.0 == "Repetir o refrão"));
    draw_all(&mut [&mut lead, &mut late], "the late one takes the song", |d| d[1].h.state().lib.songs.len() == 1);
    // the next song
    let two = lead.a().lib.songs[1].id;
    lead.a().open_song(two, 2.0);
    draw_all(&mut [&mut lead, &mut late], "the next song", |d| d[1].h.state().current_song().is_some_and(|s| s.text.starts_with("Dois")));
    // the leader leaves: the followers know, and come back by themselves
    lead.a().panel = Some(Panel::Band);
    lead.press("Parar de liderar");
    draw_all(&mut [&mut same], "it is said", |d| d[0].h.state().conn.status.contains("127.0.0.1"));
    lead.press("Ser o líder (os outros seguem este)");
    assert_eq!(lead.a().conn.role, 1, "at once");
    draw_all(&mut [&mut lead, &mut same], "back, with a song this one does not have", |d| d[1].h.state().conn.status.contains("\"Dois\""));
    same.press("Deixar de seguir");
    assert_eq!(same.a().conn.role, 0);
}

/// The screens a musician uses to send a message, and "Control" in the sync screen.
#[test]
fn messages_go_from_every_button_to_the_band() {
    let mut lead = device(&[SONG]);
    lead.a().panel = Some(Panel::Sync);
    lead.press("Controlar os outros a partir deste");
    let mut other = follower(&mut lead, &[SONG]);
    draw_all(&mut [&mut lead, &mut other], "joined", |d| d[1].h.state().conn.joined);
    let arrives = |lead: &mut Device, other: &mut Device, m: &str| {
        assert!(lead.a().panel.is_none() && lead.a().flash.as_ref().is_some_and(|f| f.0 == m), "{m}");
        draw_all(&mut [lead, other], m, |d| d[1].h.state().flash.as_ref().is_some_and(|f| f.0 == m));
    };
    lead.a().panel = Some(Panel::Messages);
    lead.press("Final");
    arrives(&mut lead, &mut other, tr("Final"));
    // another one at once, written
    lead.a().panel = Some(Panel::Messages);
    lead.a().message_text = "  Capo 2!  ".into();
    lead.press("Enviar");
    arrives(&mut lead, &mut other, "Capo 2!");
    // and one of the recent ones
    lead.a().panel = Some(Panel::Messages);
    lead.a().flash = None;
    lead.press_row("Recentes");
    arrives(&mut lead, &mut other, "Capo 2!");
    assert_eq!(lead.a().recent_messages, ["Capo 2!"]);
    lead.a().panel = Some(Panel::Sync);
    lead.press("Parar de controlar");
    assert_eq!(lead.a().conn.role, 0);
    // alone, the message is only here
    lead.a().show_flash("Só aqui".into(), 1.0);
    assert!(lead.a().conn.out_msg.as_ref().is_none_or(|m| m.1 != "Só aqui"));
}

/// An address may be a name ("teclas.local"), as in the sync screen.
#[test]
fn a_leader_is_found_by_name() {
    let mut lead = device(&[SONG]);
    lead.a().panel = Some(Panel::Band);
    lead.press("Ser o líder (os outros seguem este)");
    let mut d = device(&[SONG, "Outra\n"]);
    d.a().conn.ports = lead.a().conn.ports;
    d.a().panel = Some(Panel::Band);
    d.a().conn.ip_text = " localhost ".into();
    d.press("Seguir");
    draw_all(&mut [&mut lead, &mut d], "joined", |d| d[1].h.state().conn.joined);
    let (mut pc, mut tab) = pair(&["Um\n"], &[]);
    tab.a().sync.addr_text = "localhost".into();
    tab.press("Sincronizar");
    meet(&mut pc, &mut tab);
    assert_eq!(tab.texts(), ["Um\n"], "{}", tab.a().sync.status);
}

fn state(text: &str) -> connect::BandState {
    connect::BandState { title: song::parse(text).meta.title, text: text.into(), ..Default::default() }
}

/// Clocks of tablets without internet are often wrong.
#[test]
fn a_message_shows_whatever_the_clocks_say() {
    let mut d = device(&["Um\n"]);
    let old = library::unix_now() - 3600;
    let say = |m: &str, at: u64| connect::BandState { msg: Some((at, m.into())), ..state("Um\n") };
    d.a().follow(say("antiga", old), 0.0);
    assert!(d.a().flash.is_none(), "one from before joining");
    d.a().follow(say("Final", old + 5), 0.0);
    assert!(d.a().flash.as_ref().is_some_and(|f| f.0 == "Final"));
    d.a().flash = None;
    d.a().follow(say("Final", old + 5), 0.0);
    assert!(d.a().flash.is_none(), "once");
}

#[test]
fn a_leader_with_wild_numbers_breaks_nothing() {
    for json in [r#"{"title":"Um","text":"Um\nlinha\n","page":18446744073709551615,"scroll":1e38,"half":true,"transpose":2147483647}"#, r#"{"title":"Um","text":"Um\nlinha\n","page":9,"scroll":-1e39,"transpose":-2147483648}"#] {
        let Ok(st) = serde_json::from_str::<connect::BandState>(json) else { continue };
        for mode in 0..4 {
            let mut d = device(&["Um\nlinha\n"]);
            let s = &mut d.a().lib.settings;
            (s.page_mode, s.stage_mode) = (mode == 1, mode == 2);
            d.a().sheet.active = mode == 3;
            d.a().follow(st.clone(), 1.0);
            d.h.run_steps(4);
            assert!(d.a().scroll_offset.is_finite());
            d.a().turn_page(1, 2.0);
            d.a().turn_page(-1, 2.0);
            d.h.run_steps(2);
        }
    }
}

/// The leader scrolls: each step must not read the whole library again.
#[test]
fn following_with_a_big_library_is_quick() {
    let mut d = device(&[]);
    let words = "[G]Uma linha com [D]palavras e [Em]acordes\n".repeat(40);
    for n in 0..2000 {
        d.a().lib.add_song(format!("Música {n}\n{words}"));
    }
    d.a().follow(state(&format!("Música 1999\nKey: D\n{words}")), 0.0);
    // the quickest: what the step costs, and not what else the computer is doing
    let step = |n: usize| {
        let st = connect::BandState { scroll: n as f32 * 10.0, ..state(&format!("Música 1999\nKey: D\n{words}")) };
        let t = Instant::now();
        d.a().follow(st, 0.0);
        t.elapsed()
    };
    let quickest = (0..20).map(step).min().unwrap();
    assert!(quickest < Duration::from_millis(8), "{quickest:?}");
}

/// What is being written stays, whatever the leader opens.
#[test]
fn the_leader_does_not_take_the_editor_away() {
    let mut d = device(&["Um\n", "Dois\n"]);
    let id = d.a().lib.songs[0].id;
    d.a().begin_edit(Some(id));
    d.a().editor_text = "Um\nescrito agora\n".into();
    d.a().follow(state("Dois\n"), 1.0);
    d.h.run_steps(3);
    assert!(d.a().panel == Some(Panel::Editor) && d.a().editor_text.contains("escrito agora"));
    d.a().save_editor(2.0);
    assert_eq!(d.texts(), ["Dois\n", "Um\nescrito agora\n"]);
}

// ------------------------------------------------------------ projector

fn on_the_tv(d: &mut Device) -> Option<serde_json::Value> {
    get_page(d, "/estado").and_then(|p| serde_json::from_str(p.split_once("\r\n\r\n")?.1).ok())
}

fn get_page(d: &mut Device, path: &str) -> Option<String> {
    use std::io::{Read, Write};
    let mut c = std::net::TcpStream::connect(("127.0.0.1", d.a().conn.ports.screen)).ok()?;
    c.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).ok()?;
    let mut s = String::new();
    c.read_to_string(&mut s).ok()?;
    Some(s)
}

fn lines(v: &serde_json::Value) -> Vec<String> {
    v["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_projector_shows_the_words_and_follows_the_stage() {
    let mut d = device(&[SONG, "Dois\n\noutra linha\n"]);
    d.a().panel = Some(Panel::Video);
    d.press("Ligar o projetor");
    let first = on_the_tv(&mut d).unwrap();
    assert_eq!((first["mode"].as_str(), lines(&first)), (Some("letra"), vec!["Um".to_string()]));
    d.press("Seguinte ›");
    assert_eq!(lines(&on_the_tv(&mut d).unwrap()), ["primeira linha", "segunda"]);
    // the third of three, drawn as one control without names
    let top = d.h.get_by_label(tr("O que se vê")).raw_bounds().unwrap();
    d.h.input_mut().events.extend(click(pos2(1280.0 - top.x0 as f32 - 40.0, top.y1 as f32 + 25.0)));
    d.h.run_steps(2);
    assert_eq!(on_the_tv(&mut d).unwrap()["mode"], "preto");
    d.press("Seguinte ›");
    assert_eq!(on_the_tv(&mut d).unwrap()["mode"], "letra", "the next slide lights it again");
    // stage mode: its section goes there
    d.a().panel = None;
    d.a().lib.settings.stage_mode = true;
    d.h.run_steps(3);
    d.a().turn_page(1, 1.0);
    d.h.run_steps(3);
    let v = on_the_tv(&mut d).unwrap();
    assert_eq!(lines(&v), ["terceira linha", "quarta"]);
    d.a().lib.settings.stage_mode = false;
    // off, and on again with the same words: the television, still open, shows them
    d.a().panel = Some(Panel::Video);
    d.a().present.idx = 0;
    d.h.run_steps(2);
    d.press("Desligar o projetor");
    assert!(on_the_tv(&mut d).is_none());
    d.press("Ligar o projetor");
    d.until("it is on", |a| a.present.gate.is_open());
    let again = on_the_tv(&mut d).unwrap();
    assert_eq!(lines(&again), ["Um"], "not a black screen");
    assert!(again["v"].as_u64() > v["v"].as_u64(), "the page only draws what is new");
    // the app opened again: the page left open on the television still follows
    d.press("Desligar o projetor");
    d.a().present = Default::default();
    std::thread::sleep(Duration::from_millis(30)); // no app opens faster
    d.press("Ligar o projetor");
    d.until("it is on", |a| a.present.gate.is_open());
    assert!(on_the_tv(&mut d).unwrap()["v"].as_u64() > again["v"].as_u64());
    d.press("Desligar o projetor");
}

/// The small control over the song, on a phone too, and the list of slides.
#[test]
fn the_projector_is_led_from_the_song() {
    let mut d = device(&[SONG]);
    d.h.set_size(vec2(360.0, 780.0));
    d.a().present.window = true;
    d.a().panel = None;
    d.h.run_steps(3);
    let bar = |d: &mut Device, id: &str| {
        let r = d.h.ctx.read_response(Id::new(id)).expect("drawn").rect;
        assert!(d.h.ctx.screen_rect().contains_rect(r), "{id} {r:?}");
        d.h.input_mut().events.extend(click(r.center()));
        d.h.run_steps(2);
    };
    bar(&mut d, "pb-next");
    bar(&mut d, "pb-next");
    assert_eq!(d.a().present.idx, 2);
    bar(&mut d, "pb-prev");
    assert_eq!(d.a().present.idx, 1);
    bar(&mut d, "pb-black");
    assert_eq!(d.a().present.mode, 2);
    // and nothing of the hidden slide goes out
    assert!(d.a().present.last.title.is_empty() && d.a().present.last.lines.is_empty());
    bar(&mut d, "pb-black");
    assert_eq!((d.a().present.mode, d.a().present.idx), (0, 1));
    d.h.set_size(vec2(360.0, 1600.0));
    d.a().panel = Some(Panel::Video);
    d.press_row("Slides desta música");
    assert_eq!(d.a().present.idx, 0);
}

#[test]
fn turning_the_projector_off_leaves_its_window_and_the_title_clear_of_the_bar() {
    let mut d = device(&[SONG]);
    d.a().panel = Some(Panel::Video);
    d.press("Ligar o projetor");
    d.a().present.window = true;
    d.a().panel = None;
    d.h.run_steps(3);
    // the bar has a strip of its own above the song, so it does not cover the title
    let strip = d.h.ctx.read_response(Id::new("present_strip")).expect("present strip").rect;
    let bar = d.h.ctx.memory(|m| m.area_rect(Id::new("present_bar"))).expect("present bar");
    assert!(strip.bottom() >= bar.bottom() - 1.0 && strip.top() <= bar.top() + 1.0, "{strip:?} {bar:?}");
    d.a().panel = Some(Panel::Video);
    d.h.run_steps(2);
    d.press("Desligar o projetor");
    assert!(!d.a().present.on);
    assert!(d.a().present.window, "the window on this computer stays");
    d.a().panel = None;
    d.h.run_steps(2);
    assert!(d.a().present_bar_visible());
}

#[test]
fn the_projector_page_speaks_the_persons_language() {
    let mut d = device(&[SONG]);
    d.a().panel = Some(Panel::Video);
    d.press("Ligar o projetor");
    let page = get_page(&mut d, "/").unwrap();
    assert!(page.contains("lang=\"en\"") && !page.contains("ecrã") && !page.contains("Projetor"));
    d.press("Desligar o projetor");
}

#[test]
fn the_slides_are_those_of_the_open_song() {
    let mut d = device(&[SONG, "Dois\n\noutra linha\n"]);
    d.a().panel = Some(Panel::Video);
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides.len(), 3);
    d.a().panel = None;
    let two = d.a().lib.songs[1].id;
    d.a().open_song(two, 1.0);
    d.a().panel = Some(Panel::Video);
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides.last().unwrap().lines, ["outra linha"]);
    // fewer lines each: another cut, the same place
    d.a().lib.songs[1].text = "Dois\n\na\nb\nc\nd\ne\nf\ng\nh\n".into();
    d.a().lib.settings.present_lines = 4;
    d.h.run_steps(2);
    d.a().present.idx = 2;
    d.a().lib.settings.present_lines = 2;
    d.h.run_steps(2);
    let p = &d.a().present;
    assert_eq!(p.slides[p.idx].lines, ["e", "f"]);
}

#[test]
fn the_slides_follow_the_order_only_when_asked() {
    let mut d = device(&["Um\nFlow: C V1\n\nVerse 1:\n[C]verso\n\nChorus:\n[F]coro\n"]);
    d.a().present.window = true; // no window opens in a test
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides[1].lines, ["coro"]);
    d.a().lib.settings.follow_flow = false;
    d.h.run_steps(2);
    assert_eq!(d.a().present.slides[1].lines, ["verso"]);
}

// ------------------------------------------------------------ MIDI

const MIDI_HINT: &str = "Esta música tem mensagens MIDI. Para as enviar, ligue-as em Utilitários › MIDI.";

/// The app opened again, and nobody went to the MIDI screen.
fn opened(songs: &[&str], settings: impl Fn(&mut library::Settings)) -> Device {
    let mut d = device(songs);
    settings(&mut d.a().lib.settings);
    d.a().shot_mode = false;
    d.a().panel = None;
    d.a().desk.mode = desk::Mode::Read;
    d.h.run_steps(2);
    d
}

#[test]
fn a_songs_midi_lines_are_sent_when_it_opens() {
    let two = "Dois\nMIDI: PC5 CC7:100\nMIDI: F0 43 10 4C F7\nlinha\n";
    let mut d = opened(&["Um\n", two], |s| (s.midi_songs, s.midi_sysex) = (true, true));
    let id = d.a().lib.songs[1].id;
    d.a().open_song(id, 1.0);
    assert_eq!(d.a().conn.midi_sent, [vec![0xC0, 4], vec![0xB0, 7, 100], vec![0xF0, 0x43, 0x10, 0x4C, 0xF7]]);
    // the messages of the system are asked for apart
    let mut e = opened(&["Um\n", two], |s| s.midi_songs = true);
    let id = e.a().lib.songs[1].id;
    e.a().open_song(id, 1.0);
    assert_eq!(e.a().conn.midi_sent, [vec![0xC0, 4], vec![0xB0, 7, 100]]);
    // the first song with such a line, written after opening the app
    let mut e = opened(&["Um\n"], |s| s.midi_songs = true);
    assert!(!e.a().conn.midi_started);
    let new = e.a().lib.add_song("Novo\nMIDI: PC2\n".into());
    e.a().open_song(new, 1.0);
    assert_eq!(e.a().conn.midi_sent, [[0xC0, 1]]);
    // and the line is not on the page, nor on the projector
    let slides = present::song_slides(&d.a().lib.songs[1].text, false, 4);
    assert!(slides.iter().all(|s| s.lines.iter().all(|l| !l.contains("PC5"))), "{slides:?}");
}

#[test]
fn while_the_instruments_open_only_the_song_on_the_screen_waits() {
    let mut d = opened(&["Um\nMIDI: PC1\n", "Dois\nMIDI: PC2\n"], |s| s.midi_songs = true);
    let ids: Vec<u64> = d.a().lib.songs.iter().map(|s| s.id).collect();
    d.a().conn.midi_sent.clear();
    d.a().conn.midi_wait = Some(Default::default());
    d.a().open_song(ids[0], 1.0);
    d.a().open_song(ids[1], 1.0);
    assert!(d.a().conn.midi_sent.is_empty());
    d.a().midi_tick(1.0);
    assert_eq!(d.a().conn.midi_sent, [[0xC0, 1]]);
    assert!(d.a().conn.midi_wait.is_none());
}

/// A song may come from anybody, also from the leader of the band.
#[test]
fn a_song_sends_no_midi_unless_the_person_wants_it() {
    let mut d = opened(&["Um\n", "Dois\nMIDI: PC5\nMIDI: F0 43 F7\n"], |_| ());
    let ids: Vec<u64> = d.a().lib.songs.iter().map(|s| s.id).collect();
    d.a().open_song(ids[0], 1.0);
    assert!(d.a().toast.is_none());
    d.a().open_song(ids[1], 1.0);
    assert_eq!(d.a().toast.take().unwrap().0, tr(MIDI_HINT));
    let leader = connect::BandState { title: "Tres".into(), text: "Tres\nMIDI: PC9\n".into(), ..Default::default() };
    d.a().conn.take_songs = true;
    d.a().follow(leader, 2.0);
    assert_eq!(library::song_title(&d.a().current_song().unwrap()), "Tres");
    assert!(d.a().toast.is_none(), "said once");
    assert!(d.a().conn.midi_sent.is_empty() && !d.a().conn.midi_started);
    // a pedal already learned works as soon as the app opens, and sends nothing either
    let mut d = opened(&["Um\nMIDI: PC5\n"], |s| s.midi_next = Some(60));
    let id = d.a().lib.songs[0].id;
    d.a().open_song(id, 1.0);
    assert!(d.a().conn.midi_started && d.a().conn.midi_sent.is_empty());
}

#[test]
fn midi_is_allowed_on_each_device_by_its_person() {
    let mut d = device(&["Um\nMIDI: PC5\n"]);
    let (songs, system) = ("Enviar as mensagens MIDI das músicas", "Incluir mensagens de sistema (SysEx)");
    d.a().panel = Some(Panel::Midi);
    d.h.run_steps(2);
    assert!(d.h.query_by_label(tr(system)).is_none());
    d.a().lib.save_profile("antes");
    d.press(songs);
    d.press(system);
    let on = |s: &library::Settings| (s.midi_songs, s.midi_sysex);
    assert_eq!(on(&d.a().lib.settings), (true, true));
    // a profile changes neither, nor carries them
    d.a().lib.use_profile(0);
    assert_eq!(on(&d.a().lib.settings), (true, true));
    d.a().lib.save_profile("depois");
    assert_eq!(on(&d.a().lib.profiles[1].1), (false, false));
    // they do not leave the device, nor come from another one
    assert_eq!(on(&d.a().lib.without_secrets().settings), (false, false));
    let theirs = d.a().lib.clone();
    let mut other = Library::default();
    other.restore_from(theirs, Path::new("."));
    assert_eq!(on(&other.settings), (false, false));
    // switched off, the other one says nothing
    d.press(songs);
    assert!(!d.a().lib.settings.midi_songs);
    assert!(d.h.query_by_label(tr(system)).is_none());
}

#[test]
fn pedals_are_learned_and_turn_the_pages() {
    let long = format!("Um\n{}", "linha\n".repeat(200));
    let mut d = device(&[&long, "Vinte\n"]);
    d.a().panel = Some(Panel::Midi);
    d.h.run_steps(2);
    d.h.get_all_by_label(tr("Aprender")).next().unwrap().click();
    d.h.run_steps(2);
    d.a().on_midi(&[0xF8], 1.0); // the clock some keyboards send all the time
    d.a().on_midi(&[0xB0, 64, 0], 1.0);
    d.a().on_midi(&[0xB0, 64, 127], 1.0);
    assert_eq!(d.a().lib.settings.midi_next, Some(192));
    d.h.run_steps(2);
    d.h.get_all_by_label(tr("Aprender")).nth(1).unwrap().click();
    d.h.run_steps(2);
    d.a().on_midi(&[0x90, 60, 90], 1.0);
    assert_eq!(d.a().lib.settings.midi_prev, Some(60));
    d.a().panel = None;
    // pages
    d.h.run_steps(3);
    d.a().on_midi(&[0xB0, 64, 127], 2.0);
    d.a().on_midi(&[0xB0, 64, 0], 2.0);
    assert_eq!(d.a().page, 1);
    d.a().on_midi(&[0x90, 60, 90], 3.0);
    assert_eq!(d.a().page, 0);
    // one long page: down the song first, the next song only at its end
    let first = d.a().current;
    d.a().lib.settings.page_mode = false;
    d.h.run_steps(4);
    d.a().on_midi(&[0xB0, 64, 127], 4.0);
    d.h.run_steps(8);
    assert_eq!(d.a().current, first, "the rest of the song is not skipped");
    assert!(d.a().scroll_offset > 100.0);
    for n in 0..60 {
        d.a().on_midi(&[0xB0, 64, 127], 5.0 + n as f64);
        d.h.run_steps(4);
    }
    assert_ne!(d.a().current, first);
    // one pedal does one thing
    d.a().conn.midi_learn = 2;
    d.a().on_midi(&[0xB0, 64, 127], 90.0);
    assert_eq!((d.a().lib.settings.midi_next, d.a().lib.settings.midi_prev), (None, Some(192)));
}

#[test]
fn a_learned_pedal_can_be_cleared() {
    let mut d = device(&["Um\n"]);
    d.a().lib.settings.midi_next = Some(192);
    d.a().lib.settings.midi_prev = Some(60);
    d.a().panel = Some(Panel::Midi);
    d.h.run_steps(3);
    let clears: Vec<_> = d.h.get_all_by_label(tr("Limpar")).collect();
    assert_eq!(clears.len(), 2);
    clears[0].click();
    d.h.run_steps(2);
    assert_eq!((d.a().lib.settings.midi_next, d.a().lib.settings.midi_prev), (None, Some(60)));
    d.h.get_all_by_label(tr("Limpar")).next().unwrap().click();
    d.h.run_steps(2);
    assert_eq!(d.a().lib.settings.midi_prev, None);
}

#[test]
fn the_midi_screen_sends_and_looks_again() {
    // (asked for by hand, without the switch; still nothing of the system)
    let mut d = device(&["Um\nMIDI: PC5 F0 43 F7\n"]);
    d.a().panel = Some(Panel::Midi);
    d.press("Enviar agora");
    assert_eq!(d.a().conn.midi_sent, [[0xC0, 4]]);
    d.a().lib.settings.midi_channel = 3;
    d.press("Procurar outra vez");
    d.press("Enviar agora");
    assert_eq!(d.a().conn.midi_sent[1], [0xC2, 4]);
}
