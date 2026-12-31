//! The cloud login: what leaves the device goes without it, and the password is only for
//! the server it was typed for. No screen or network here.

use crate::library::{Library, Settings};
use serde::{Deserialize, Serialize};

/// The cloud login, for keeping apart from the library.
#[derive(Serialize, Deserialize, Default, PartialEq)]
pub struct Login {
    url: String,
    pass: String,
    #[serde(default)]
    device: Device,
    #[serde(default)]
    pub(crate) generation: String,
}

#[derive(Serialize, Deserialize, Default, PartialEq)]
struct Device {
    id: String,
    code: String,
    serve: bool,
    last: String,
    songs: bool,
    sysex: bool,
    #[serde(default)]
    copy: crate::library::DeviceCopy,
    bases: std::collections::BTreeMap<String, crate::lan::Base>,
}

impl Device {
    /// Something allowed here is no longer allowed in `now`.
    fn allows_more_than(&self, now: &Device) -> bool {
        self.serve && !(now.serve && now.code == self.code) || self.songs && !now.songs || self.sysex && !now.sysex
    }
}

impl Login {
    pub(crate) fn allows_more_than(&self, now: &Login) -> bool {
        self.device.allows_more_than(&now.device)
    }
}

impl Settings {
    /// Forget the cloud account.
    pub(crate) fn clear_login(&mut self) {
        self.cloud_url.clear();
        self.cloud_user.clear();
        self.cloud_pass.clear();
        self.cloud_pass_for.clear();
        self.cloud_auto = false;
    }

    /// Use the cloud account of `from`.
    pub(crate) fn copy_login(&mut self, from: &Settings) {
        self.cloud_url = from.cloud_url.clone();
        self.cloud_user = from.cloud_user.clone();
        self.cloud_pass = from.cloud_pass.clone();
        self.cloud_pass_for = from.cloud_pass_for.clone();
        self.cloud_auto = from.cloud_auto;
    }

    /// Forget what the person allowed on this device: others syncing with it, and songs
    /// sending MIDI.
    pub(crate) fn clear_lan(&mut self) {
        self.copy_lan(&Settings::default());
    }

    /// Take back every permission, and stay the device the others already know.
    pub(crate) fn allow_nothing(&mut self) {
        (self.lan_serve, self.midi_songs, self.midi_sysex) = (false, false, false);
        self.lan_code.clear();
    }

    /// Allow the same as `from`.
    pub(crate) fn copy_lan(&mut self, from: &Settings) {
        self.midi_songs = from.midi_songs;
        self.midi_sysex = from.midi_sysex;
        self.lan_device = from.lan_device.clone();
        self.lan_code = from.lan_code.clone();
        self.lan_serve = from.lan_serve;
        self.lan_last = from.lan_last.clone();
        self.copy = from.copy.clone();
    }

    /// The password was just typed: it is for the address there is now, if any.
    pub fn password_typed(&mut self) {
        self.cloud_pass_for = if self.cloud_pass.is_empty() { String::new() } else { server_of(&self.cloud_url) };
    }

    /// A password not yet tied to a server (typed before the address, or saved by an older
    /// version) is for the present one.
    pub(crate) fn bind_password(&mut self) {
        if self.cloud_pass_for.is_empty() {
            self.password_typed();
        }
    }

    /// A login typed inside the address goes to its own fields, so that it is kept, hidden
    /// and tied to its server like any other. A password in it is the
    /// newest one, unless both come from an older version, which used the field.
    pub(crate) fn tidy_login(&mut self) {
        if !unclear(&self.cloud_url) {
            if let (url, Some(login)) = split_login(&self.cloud_url) {
                let (user, pass) = login.split_once(':').unwrap_or((&login, ""));
                self.cloud_url = url;
                let newest = !pass.is_empty() && (self.cloud_pass.is_empty() || !self.cloud_pass_for.is_empty());
                if newest || self.cloud_user.is_empty() {
                    self.cloud_user = user.into();
                }
                if newest {
                    self.cloud_pass = pass.into();
                    self.password_typed();
                }
            }
        }
        self.bind_password();
    }

    /// Before contacting the server: a password typed for another one is forgotten, and
    /// then this is false.
    pub fn password_fits(&mut self) -> bool {
        self.tidy_login();
        let fits = self.cloud_pass.is_empty() || self.cloud_pass_for == server_of(&self.cloud_url);
        if !fits {
            self.cloud_pass.clear();
            self.cloud_pass_for.clear();
        }
        fits
    }
}

impl Library {
    /// A copy that may leave the app's own folder: without the cloud password or what
    /// ties this device to others.
    pub fn without_secrets(&self) -> Library {
        let mut l = self.clone();
        l.revisions.clear();
        l.settings.cloud_pass.clear();
        l.settings.cloud_url = url_without_login(&l.settings.cloud_url);
        l.settings.clear_lan();
        l.lan_bases.clear();
        l.device_generation.clear();
        l.seen_elsewhere.clear();
        l.brought.clear();
        for (_, p) in &mut l.profiles {
            p.clear_login();
            p.clear_lan();
        }
        l
    }

    /// What `without_secrets` leaves out.
    pub fn login(&self) -> Login {
        let s = &self.settings;
        Login {
            url: s.cloud_url.clone(),
            pass: s.cloud_pass.clone(),
            generation: String::new(),
            device: Device {
                id: s.lan_device.clone(),
                code: s.lan_code.clone(),
                serve: s.lan_serve,
                last: s.lan_last.clone(),
                songs: s.midi_songs,
                sysex: s.midi_sysex,
                copy: s.copy.clone(),
                bases: self.lan_bases.clone(),
            },
        }
    }

    /// Put back a login kept apart: only for the server it was written for, and never over
    /// one that is already here.
    pub fn restore_login(&mut self, login: Login) {
        // Up to beta.1 this file had only the login, and the rest was with the songs. What each
        // computer had seen goes on being true of them; the permissions may be of another device.
        let earlier = login.generation.is_empty();
        let d = if !login.generation.is_empty() && login.generation == self.device_generation {
            login.device
        } else {
            Device::default()
        };
        self.settings.lan_device = d.id;
        self.settings.lan_code = d.code;
        self.settings.lan_serve = d.serve;
        self.settings.lan_last = d.last;
        self.settings.midi_songs = d.songs;
        self.settings.midi_sysex = d.sysex;
        self.settings.copy = d.copy;
        if !earlier {
            self.lan_bases = d.bases;
        }
        self.restore_password(login.url, login.pass);
    }

    pub(crate) fn restore_password(&mut self, url: String, pass: String) {
        if self.settings.cloud_pass.is_empty() && url_without_login(&url) == self.settings.cloud_url {
            self.settings.cloud_url = url;
            self.settings.cloud_pass = pass;
            self.settings.tidy_login();
        }
    }

    pub fn has_secrets(&self) -> bool {
        std::iter::once(&self.settings).chain(self.profiles.iter().map(|p| &p.1)).any(|s| !s.cloud_pass.is_empty() || unclear(&s.cloud_url) || split_login(&s.cloud_url).1.is_some())
    }

    /// Syncing without being asked: only with a folder that has already answered here, never
    /// with an address left half typed (the first sync of all makes the folder).
    pub fn may_sync_alone(&self) -> bool {
        !self.synced_with.is_empty() && self.synced_with == url_without_login(self.settings.cloud_url.trim()).trim_end_matches('/')
    }
}

/// "https://user:password@server/folder" → "https://server/folder". Nothing at all when it
/// is not certain where a login in it ends.
pub fn url_without_login(url: &str) -> String {
    if unclear(url) {
        return String::new();
    }
    split_login(url).0
}

/// An address that may have a login with a "/" or "@" inside, so that nobody can tell where
/// the server's name starts. It is neither used nor written outside this device.
pub fn unclear(url: &str) -> bool {
    let (clean, login) = split_login(url);
    let rest = &clean[after_scheme(&clean)..];
    let host = rest.split('/').next().unwrap_or("");
    // "user:pass/word@server", or not typed to the end: what follows the ":" is no port
    let no_port = !host.starts_with('[') && host.rsplit_once(':').is_some_and(|(_, p)| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()));
    no_port || (login.is_some() && rest.contains('@'))
}

/// "https://user:password@Server:8080/folder" → "https://server:8080".
pub fn server_of(url: &str) -> String {
    let url = url_without_login(url);
    let start = after_scheme(&url);
    let end = url[start..].find('/').map_or(url.len(), |i| start + i);
    url[..end].to_lowercase()
}

/// Where the server's name (or the login) starts. Also right for addresses typed without
/// "https://" or with a slash too few or too many.
fn after_scheme(url: &str) -> usize {
    match url.find(':') {
        Some(i) if i > 0 && url[..i].bytes().all(|b| b.is_ascii_alphanumeric()) && url[i + 1..].starts_with('/') => i + 1 + url[i + 1..].bytes().take_while(|b| *b == b'/').count(),
        _ => 0,
    }
}

/// An address without its login, and the login ("user:password"), if it has one.
pub fn split_login(url: &str) -> (String, Option<String>) {
    let url = url.trim();
    let (scheme, rest) = url.split_at(after_scheme(url));
    let host = rest.find('/').unwrap_or(rest.len());
    match rest[..host].rfind('@') {
        Some(at) => (format!("{scheme}{}", &rest[at + 1..]), Some(rest[..at].to_string())),
        None => (url.to_string(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_url(url: &str) -> Library {
        let mut lib = Library::default();
        lib.settings.cloud_url = url.into();
        lib
    }

    #[test]
    fn a_login_in_the_address_moves_to_its_fields() {
        for url in [" https://ana:CHAVE@nuvem.pt/x", "\thttps://ana:CHAVE@nuvem.pt/x\n", "ana:CHAVE@nuvem.pt/x"] {
            let mut lib = with_url(url);
            assert!(lib.has_secrets() && !lib.without_secrets().settings.cloud_url.contains("CHAVE"), "{url}");
            assert!(lib.settings.password_fits());
            assert!(lib.settings.cloud_url.ends_with("nuvem.pt/x") && !lib.settings.cloud_url.contains('@'), "{url}");
            assert_eq!((lib.settings.cloud_user.as_str(), lib.settings.cloud_pass.as_str()), ("ana", "CHAVE"));
            lib.settings.cloud_url = "https://outra.pt/".into();
            assert!(!lib.settings.password_fits());
            // one typed now replaces the one before
            lib.settings.cloud_pass = "antiga".into();
            lib.settings.password_typed();
            lib.settings.cloud_url = "https://rui:NOVA@outra.pt/".into();
            assert!(lib.settings.password_fits());
            assert_eq!((lib.settings.cloud_user.as_str(), lib.settings.cloud_pass.as_str(), lib.settings.cloud_pass_for.as_str()), ("rui", "NOVA", "https://outra.pt"));
        }
        for url in ["https://nuvem.pt/files/ana@mail.pt/", "https://nuvem.pt:8443/ana@mail.pt/", "http://[::1]/ana@mail.pt", "nas:5005/a@b"] {
            assert!(!unclear(url) && split_login(url) == (url.to_string(), None), "{url}");
        }
    }

    #[test]
    fn an_unclear_address_never_leaves() {
        for url in ["https://ana:a/CHAVE@nuvem.pt/x", "https://ana:a/CHAVE@b@nuvem.pt/x", "https://ana:p@ss/CHAVE@nuvem.pt/x", "https://ana@mail.pt:a/CHAVE@nuvem.pt/x", "https://ana:/CHAVE@nuvem.pt", "https://ana:CHAVE"] {
            let mut lib = with_url(url);
            assert!(unclear(url) && lib.has_secrets(), "{url}");
            assert_eq!(lib.without_secrets().settings.cloud_url, "");
            // and what was typed is still here to be put right
            lib.settings.tidy_login();
            assert_eq!(lib.settings.cloud_url, url);
        }
    }

    #[test]
    fn a_password_kept_apart_by_an_earlier_version_is_tied_to_its_server() {
        let mut lib = with_url("https://nuvem.pt/");
        lib.upgrade();
        lib.restore_login(Login { url: "https://nuvem.pt/".into(), pass: "x".into(), ..Default::default() });
        lib.settings.cloud_url = "https://outra.pt/".into();
        assert!(!lib.settings.password_fits() && lib.settings.cloud_pass.is_empty());
    }

    #[test]
    fn a_password_is_only_for_the_server_it_was_typed_for() {
        let mut s = Settings { cloud_url: "https://Nuvem.pt/palco".into(), cloud_pass: "x".into(), ..Default::default() };
        s.password_typed();
        s.cloud_url = "https://nuvem.pt/outra".into();
        assert!(s.password_fits());
        for other in ["http://nuvem.pt/palco", "https://nuvem.p", "https://nuvem.pt:444/palco"] {
            let mut t = s.clone();
            t.cloud_url = other.into();
            assert!(!t.password_fits() && t.cloud_pass.is_empty(), "{other}");
        }
        // typed before the address
        let mut s = Settings { cloud_pass: "x".into(), ..Default::default() };
        s.password_typed();
        s.cloud_url = "https://nuvem.pt/".into();
        assert!(s.password_fits() && s.cloud_pass_for == "https://nuvem.pt");
    }
}
