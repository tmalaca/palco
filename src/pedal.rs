//! Page-turn pedals: what a switch can do, what it sends (a key, or a MIDI note or
//! controller), and the models known by name. The screen is in `app/pedals.rs`.
//!
//! The MIDI number belongs to the action, whichever page it was learned on; the key
//! belongs to the switch. So neither signal is written down in two places.

use crate::library::Settings;
use serde::{Deserialize, Serialize};

/// What a pedal can do on stage or in a rehearsal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Action {
    #[default]
    Nothing,
    Next,
    Prev,
    NextSong,
    PrevSong,
    Start,
    Play,
    Metro,
    Loop,
    Scroll,
    FullScreen,
}

impl Action {
    /// Everything a pedal can be told to do.
    pub const ALL: [Action; 10] =
        [Action::Next, Action::Prev, Action::NextSong, Action::PrevSong, Action::Start, Action::Play, Action::Metro, Action::Loop, Action::Scroll, Action::FullScreen];

    /// How it is kept in the settings.
    fn id(self) -> &'static str {
        match self {
            Action::Nothing => "",
            Action::Next => "next",
            Action::Prev => "prev",
            Action::NextSong => "next-song",
            Action::PrevSong => "prev-song",
            Action::Start => "start",
            Action::Play => "play",
            Action::Metro => "metronome",
            Action::Loop => "loop",
            Action::Scroll => "autoscroll",
            Action::FullScreen => "full-screen",
        }
    }

    /// Its name, in Portuguese (`tr` shows it in the person's language).
    pub fn label(self) -> &'static str {
        match self {
            Action::Nothing => "Nada",
            Action::Next => "Avançar",
            Action::Prev => "Recuar",
            Action::NextSong => "Música seguinte",
            Action::PrevSong => "Música anterior",
            Action::Start => "Voltar ao início",
            Action::Play => "Tocar / pausar a faixa",
            Action::Metro => "Ligar / desligar metrónomo",
            Action::Loop => "Loop A–B (marcar A, B ou limpar)",
            Action::Scroll => "Rolagem automática",
            Action::FullScreen => "Ecrã inteiro",
        }
    }

    /// The MIDI note, or controller (128 and up), that asks for it.
    pub fn trigger(self, s: &Settings) -> Option<u8> {
        match self {
            Action::Next => s.midi_next,
            Action::Prev => s.midi_prev,
            Action::Play => s.midi_play,
            Action::Metro => s.midi_metro,
            Action::Loop => s.midi_loop,
            Action::NextSong => s.midi_next_song,
            Action::PrevSong => s.midi_prev_song,
            _ => s.pedal.midi.iter().find(|m| m.0 == self).map(|m| m.1),
        }
    }

    pub fn set_trigger(self, s: &mut Settings, t: Option<u8>) {
        match self {
            Action::Next => s.midi_next = t,
            Action::Prev => s.midi_prev = t,
            Action::Play => s.midi_play = t,
            Action::Metro => s.midi_metro = t,
            Action::Loop => s.midi_loop = t,
            Action::NextSong => s.midi_next_song = t,
            Action::PrevSong => s.midi_prev_song = t,
            Action::Nothing => {}
            _ => {
                s.pedal.midi.retain(|m| m.0 != self);
                s.pedal.midi.extend(t.map(|t| (self, t)));
            }
        }
    }
}

impl From<String> for Action {
    /// One from a newer version does nothing, and does not stop the library from opening.
    fn from(id: String) -> Self {
        Action::ALL.into_iter().find(|a| a.id() == id).unwrap_or_default()
    }
}

impl From<Action> for String {
    fn from(a: Action) -> Self {
        a.id().into()
    }
}

/// One signal does one thing: the same note or controller is taken from the others.
pub fn assign(s: &mut Settings, action: Action, t: u8) {
    for a in Action::ALL {
        if a != action && a.trigger(s) == Some(t) {
            a.set_trigger(s, None);
        }
    }
    action.set_trigger(s, Some(t));
}

/// One switch of the pedal: the key it sends and what it does.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Switch {
    pub key: String,
    pub act: Action,
}

impl Switch {
    /// It has something to do and a way to be told.
    pub fn is_set(&self, s: &Settings) -> bool {
        self.act != Action::Nothing && (!self.key.is_empty() || self.act.trigger(s).is_some())
    }
}

/// The pedal of this device, in the settings.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pedal {
    /// `Model::id`; empty: found by its name
    pub model: String,
    /// empty until the person changes one
    pub switches: Vec<Switch>,
    /// the MIDI numbers of the actions without a setting of their own
    pub midi: Vec<(Action, u8)>,
}

impl Pedal {
    pub fn is_default(&self) -> bool {
        *self == Pedal::default()
    }

    /// Its switches, one for each the pedal has. Untouched, the first two turn the pages:
    /// every pedal of this kind sends Page Up and Page Down.
    pub fn list(&self, n: usize) -> Vec<Switch> {
        let mut out = self.switches.clone();
        if out.is_empty() {
            let prev = Switch { key: "PageUp".into(), act: Action::Prev };
            let next = Switch { key: "PageDown".into(), act: Action::Next };
            out = if n == 1 { vec![next] } else { vec![prev, next] };
        }
        out.resize(n, Switch::default());
        out
    }

    /// What the person made this key do.
    pub fn action_of(&self, key: &str) -> Option<Action> {
        self.switches.iter().find(|s| s.key == key && s.act != Action::Nothing).map(|s| s.act)
    }
}

/// The key a switch sends; any other that had it lets go of it.
pub fn learn_key(list: &mut [Switch], at: usize, key: &str) {
    for (i, s) in list.iter_mut().enumerate() {
        if i == at {
            s.key = key.to_string();
        } else if s.key == key {
            s.key.clear();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    /// wide plates to press with the foot
    Pads,
    /// round metal buttons
    Buttons,
    /// plates that tilt, higher at the back
    Plates,
}

pub struct Model {
    pub id: &'static str,
    /// empty: one of the general ones, named by how many switches it has
    pub name: &'static str,
    pub n: usize,
    pub look: Look,
    /// any of these in the name the pedal gives itself
    words: &'static [&'static str],
}

const fn model(id: &'static str, name: &'static str, n: usize, look: Look, words: &'static [&'static str]) -> Model {
    Model { id, name, n, look, words }
}

/// The pedals known by name; the larger ones first, as some share a word.
pub const MODELS: [Model; 16] = [
    model("airturn-quad", "AirTurn QUAD", 4, Look::Pads, &["quad 200", "quad 500", "airturn quad"]),
    model("airturn-s6", "AirTurn BT500S-6", 6, Look::Buttons, &["bt500s-6", "bt500s6"]),
    model("airturn-s4", "AirTurn BT500S-4", 4, Look::Buttons, &["bt500s-4", "bt500s4"]),
    model("airturn-s2", "AirTurn BT500S-2", 2, Look::Buttons, &["bt500s"]),
    model("airturn", "AirTurn DUO / PED", 2, Look::Pads, &["airturn", "duo 200", "duo 500"]),
    model("dragonfly", "PageFlip Dragonfly", 4, Look::Plates, &["dragonfly"]),
    model("pageflip", "PageFlip Firefly / Butterfly", 2, Look::Plates, &["pageflip", "firefly", "butterfly"]),
    model("mvave", "M-VAVE Cube Turner", 2, Look::Pads, &["cube turner", "cubeturner", "m-vave", "mvave"]),
    model("donner", "Donner", 2, Look::Pads, &["donner"]),
    model("lekato", "LEKATO", 2, Look::Pads, &["lekato"]),
    model("blueboard", "iRig BlueBoard", 4, Look::Pads, &["blueboard"]),
    model("blueturn", "iRig BlueTurn", 2, Look::Buttons, &["blueturn"]),
    model("airstep", "XSONIC AIRSTEP", 5, Look::Buttons, &["airstep"]),
    model("g2", "", 2, Look::Pads, &["page turner", "pageturner", "turner", "pedal", "footswitch", "foot switch"]),
    model("g4", "", 4, Look::Buttons, &[]),
    model("g1", "", 1, Look::Buttons, &[]),
];

pub fn by_id(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// The first of the connected things that is a known pedal, and its own name.
pub fn detect(names: &[String]) -> Option<(&'static Model, String)> {
    MODELS.iter().find_map(|m| {
        let hit = names.iter().find(|n| {
            let low = n.to_lowercase();
            m.words.iter().any(|w| low.contains(w))
        })?;
        // "Entrada: AirTurn", and a tablet lists the pedal as the keyboard it passes for
        let name = hit.split_once(": ").map_or(hit.as_str(), |x| x.1).trim();
        Some((m, name.strip_suffix(" Keyboard").unwrap_or(name).to_string()))
    })
}

/// The names in what `reg query … /v Name` prints: there they are in hexadecimal.
pub fn registry_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let hex = l.split_once("REG_BINARY")?.1.trim();
            let bytes: Vec<u8> = hex.as_bytes().chunks(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
            let name = String::from_utf8_lossy(&bytes).trim_matches('\0').trim().to_string();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pedals_are_known_by_their_names() {
        let get = |n: &str| detect(&[n.to_string()]).map(|(m, name)| (m.id, m.n, name));
        assert_eq!(get("Entrada: AirTurn DUO 500"), Some(("airturn", 2, "AirTurn DUO 500".into())));
        assert_eq!(get("AirTurn QUAD 500").unwrap().1, 4);
        assert_eq!(get("AIRTURN BT500S-6 v1").unwrap().1, 6);
        assert_eq!(get("Bluetooth Page Turner").unwrap().0, "g2");
        assert_eq!(get("CubeTurner Keyboard"), Some(("mvave", 2, "CubeTurner".into())));
        assert_eq!(get("Logitech K380"), None);
    }

    #[test]
    fn untouched_switches_turn_the_pages_and_what_was_learned_before_counts() {
        let mut s = Settings { midi_next: Some(64), ..Default::default() };
        let list = s.pedal.list(4);
        assert_eq!(list.iter().map(|x| x.act).collect::<Vec<_>>(), [Action::Prev, Action::Next, Action::Nothing, Action::Nothing]);
        assert_eq!(list[1].act.trigger(&s), Some(64), "learned on the MIDI page");
        assert_eq!(s.pedal.action_of("PageDown"), None, "the app's own keys, until one is changed");
        s.pedal.switches = list;
        assert_eq!(s.pedal.action_of("PageDown"), Some(Action::Next));
    }

    #[test]
    fn one_signal_does_one_thing() {
        let mut s = Settings { midi_metro: Some(60), ..Default::default() };
        assign(&mut s, Action::FullScreen, 60);
        assert_eq!((s.midi_metro, Action::FullScreen.trigger(&s)), (None, Some(60)));
        assign(&mut s, Action::Start, 60);
        assert_eq!((Action::FullScreen.trigger(&s), Action::Start.trigger(&s)), (None, Some(60)));
        let mut list = s.pedal.list(2);
        learn_key(&mut list, 0, "PageDown");
        assert_eq!((list[0].key.as_str(), list[1].key.as_str()), ("PageDown", ""));
        assert!(list[0].is_set(&s) && !list[1].is_set(&s));
    }

    #[test]
    fn settings_come_back_and_an_action_of_a_newer_version_does_not_stop_them() {
        let mut s = Settings::default();
        assert!(!serde_json::to_string(&s).unwrap().contains("pedal"), "an untouched pedal is not written");
        s.pedal = Pedal { model: "g4".into(), switches: vec![Switch { key: "F".into(), act: Action::FullScreen }], midi: vec![(Action::Start, 7)] };
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap().pedal, s.pedal);
        let newer = text.replace("full-screen", "from-the-future");
        assert_eq!(serde_json::from_str::<Settings>(&newer).unwrap().pedal.switches[0].act, Action::Nothing);
    }

    #[test]
    fn reads_the_names_windows_keeps() {
        let t = "\r\nHKEY_LOCAL_MACHINE\\X\\aa\r\n    Name    REG_BINARY    4475657420506564616C00\r\n";
        assert_eq!(registry_names(t), ["Duet Pedal"]);
    }
}
