//! MIDI (both apps: "MIDI Events", "Fired on song load", pedals): the messages in a song's
//! "MIDI:" lines, sent only when the person allows it, and the pedals that turn pages.

use super::*;
#[cfg(not(target_os = "android"))]
use std::sync::mpsc::channel;

fn directive(line: &str) -> Option<&str> {
    let (key, value) = line.trim().split_once(':')?;
    key.trim().trim_start_matches('{').eq_ignore_ascii_case("midi").then(|| value.trim().trim_end_matches('}'))
}

/// A leader can share words and chords, never install commands on an instrument.
pub(super) fn band_chart(text: &str) -> String {
    // every line end the song reader knows, or a command hides behind the others
    text.replace("\r\n", "\n").replace('\r', "\n").split_inclusive('\n').filter(|line| directive(line).is_none()).collect()
}

/// MIDI messages of a song's "MIDI:" lines. Words: `PC5` program change
/// (1-128), `CC7:100` control change, `MSB0` / `LSB1` bank select,
/// `N60` note on+off, `@2` channel for what follows, or raw hex bytes `B0 07 64`.
pub fn midi_messages(text: &str, channel: u8) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut ch = channel.clamp(1, 16) - 1;
    for line in text.lines() {
        let Some(body) = directive(line) else { continue };
        let words: Vec<&str> = body.split([' ', ',', ';']).filter(|w| !w.is_empty()).collect();
        let mut i = 0;
        while i < words.len() {
            let w = words[i].to_ascii_uppercase();
            let num = |p: &str| w.strip_prefix(p).and_then(|x| x.parse::<u32>().ok());
            if let Some(c) = w.strip_prefix('@').and_then(|x| x.parse::<u8>().ok()) {
                ch = c.clamp(1, 16) - 1;
            } else if let Some(n) = num("PC") {
                out.push(vec![0xC0 | ch, (n.clamp(1, 128) - 1) as u8]);
            } else if let Some(rest) = w.strip_prefix("CC") {
                if let Some((c, v)) = rest.split_once(':') {
                    if let (Ok(c), Ok(v)) = (c.parse::<u8>(), v.parse::<u8>()) {
                        out.push(vec![0xB0 | ch, c & 0x7F, v & 0x7F]);
                    }
                }
            } else if let Some(n) = num("MSB") {
                out.push(vec![0xB0 | ch, 0, (n & 0x7F) as u8]);
            } else if let Some(n) = num("LSB") {
                out.push(vec![0xB0 | ch, 32, (n & 0x7F) as u8]);
            } else if let Some(n) = num("N") {
                out.push(vec![0x90 | ch, (n & 0x7F) as u8, 100]);
                out.push(vec![0x80 | ch, (n & 0x7F) as u8, 0]);
            } else if w.len() == 2 && u8::from_str_radix(&w, 16).is_ok() {
                // raw bytes: a status byte starts a message
                let mut msg = Vec::new();
                while i < words.len() && words[i].len() == 2 {
                    let Ok(b) = u8::from_str_radix(words[i], 16) else { break };
                    // a system exclusive message (F0) takes its own end (F7)
                    let end = b == 0xF7 && msg.first() == Some(&0xF0);
                    if b >= 0x80 && !msg.is_empty() && !end {
                        break;
                    }
                    msg.push(b);
                    i += 1;
                    if end {
                        break;
                    }
                }
                if !msg.is_empty() {
                    out.push(msg);
                }
                continue;
            }
            i += 1;
        }
    }
    out
}

/// What is sent of a song: a set list is not that long, and a file from somebody else must
/// not hold the instruments.
const MOST_MESSAGES: usize = 64;
const MOST_BYTES: usize = 4096;

/// The messages that may go out. Those of the system (F0 and above: SysEx, which can rewrite
/// an instrument's memory, and reset) only when `system`.
fn allowed(messages: Vec<Vec<u8>>, system: bool) -> Vec<Vec<u8>> {
    let top = if system { 0xFF } else { 0xEF };
    let mut bytes = 0;
    let fits = |m: &Vec<u8>| {
        bytes += m.len();
        bytes <= MOST_BYTES
    };
    messages.into_iter().filter(|m| m.first().is_some_and(|b| (0x80..=top).contains(b))).take(MOST_MESSAGES).take_while(fits).collect()
}

/// A number for "learn": note-on note, or controller number with value > 0.
pub fn midi_trigger(msg: &[u8]) -> Option<u8> {
    match msg {
        [s, n, v, ..] if s & 0xF0 == 0x90 && *v > 0 => Some(*n),
        [s, c, v, ..] if s & 0xF0 == 0xB0 && *v > 0 => Some(128 + (*c & 0x7F)),
        _ => None,
    }
}

fn trigger_name(t: u8) -> String {
    if t >= 128 { crate::tf!("controlador {}", t - 128) } else { crate::tf!("nota {t}") }
}

/// What a learned pedal can do on stage or in a rehearsal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Next,
    Prev,
    Play,
    Metro,
    Loop,
    NextSong,
    PrevSong,
}

impl Action {
    const ALL: [Action; 7] = [Action::Next, Action::Prev, Action::Play, Action::Metro, Action::Loop, Action::NextSong, Action::PrevSong];

    fn code(self) -> u8 {
        match self {
            Action::Next => 1,
            Action::Prev => 2,
            Action::Play => 3,
            Action::Metro => 4,
            Action::Loop => 5,
            Action::NextSong => 6,
            Action::PrevSong => 7,
        }
    }

    fn from_code(c: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.code() == c)
    }

    fn label(self) -> &'static str {
        match self {
            Action::Next => "Avançar",
            Action::Prev => "Recuar",
            Action::Play => "Tocar / pausar a faixa",
            Action::Metro => "Ligar / desligar metrónomo",
            Action::Loop => "Loop A–B (marcar A, B ou limpar)",
            Action::NextSong => "Música seguinte",
            Action::PrevSong => "Música anterior",
        }
    }

    fn trigger(self, s: &crate::library::Settings) -> Option<u8> {
        match self {
            Action::Next => s.midi_next,
            Action::Prev => s.midi_prev,
            Action::Play => s.midi_play,
            Action::Metro => s.midi_metro,
            Action::Loop => s.midi_loop,
            Action::NextSong => s.midi_next_song,
            Action::PrevSong => s.midi_prev_song,
        }
    }

    fn set(self, s: &mut crate::library::Settings, t: Option<u8>) {
        match self {
            Action::Next => s.midi_next = t,
            Action::Prev => s.midi_prev = t,
            Action::Play => s.midi_play = t,
            Action::Metro => s.midi_metro = t,
            Action::Loop => s.midi_loop = t,
            Action::NextSong => s.midi_next_song = t,
            Action::PrevSong => s.midi_prev_song = t,
        }
    }
}

/// One pedal does one thing: the same note or controller is taken from the others.
fn assign(s: &mut crate::library::Settings, action: Action, t: u8) {
    for a in Action::ALL {
        if a != action && a.trigger(s) == Some(t) {
            a.set(s, None);
        }
    }
    action.set(s, Some(t));
}

/// Messages of a song that opened before the instruments did: on Android they open one by
/// one, some time after being asked.
#[derive(Default)]
pub(super) struct Waiting {
    messages: Vec<Vec<u8>>,
    until: f64,
    /// how many instruments were open, and since when
    open: (usize, f64),
}

impl Waiting {
    const LONGEST: f64 = 6.0;
    /// with no other instrument opening in this time, all are there
    const QUIET: f64 = 1.5;

    fn begin(now: f64) -> Self {
        Waiting { messages: Vec::new(), until: now + Self::LONGEST, open: (0, now) }
    }

    /// `None` while waiting; then what to send.
    fn over(&mut self, open: usize, now: f64) -> Option<Vec<Vec<u8>>> {
        if open != self.open.0 {
            self.open = (open, now);
        }
        let ready = open > 0 && now - self.open.1 >= Self::QUIET;
        (ready || now >= self.until).then(|| std::mem::take(&mut self.messages))
    }
}

impl PalcoApp {
    /// The instruments being opened, and the song's messages when they are.
    pub(super) fn midi_tick(&mut self, now: f64) {
        // nor while the person chooses another one in the list
        if self.desk.mode != desk::Mode::Home && !self.songs_open && self.conn.midi_due.take().is_some_and(|id| self.current == Some(id)) {
            if let Some(song) = self.current_song() {
                self.midi_song_opened(&song, now);
            }
        }
        #[cfg(target_os = "android")]
        if self.conn.midi_wait.is_some() {
            self.conn.midi_devices = crate::ime::midi::devices();
        }
        let open = self.conn.midi_devices.len();
        let Some(w) = &mut self.conn.midi_wait else { return };
        // Consent can change while Android is still opening the instruments.
        if !self.lib.settings.midi_songs {
            w.messages.clear();
        } else if !self.lib.settings.midi_sysex {
            w.messages = allowed(std::mem::take(&mut w.messages), false);
        }
        if let Some(messages) = w.over(open, now) {
            self.conn.midi_wait = None;
            messages.iter().for_each(|m| self.midi_send(m));
        }
    }

    pub(super) fn midi_start(&mut self, now: f64) {
        if self.conn.midi_started || self.shot_mode {
            return;
        }
        self.conn.midi_started = true;
        if cfg!(test) {
            return; // no real device in a test
        }
        self.conn.midi_wait = cfg!(target_os = "android").then(|| Waiting::begin(now));
        #[cfg(target_os = "android")]
        {
            if crate::ime::midi::start() {
                self.conn.midi_devices = crate::ime::midi::devices();
            } else {
                self.conn.midi_wait = None;
                self.conn.midi_devices = vec![tr("Este aparelho não tem MIDI").into()];
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let (tx, rx) = channel::<Vec<u8>>();
            self.conn.midi_rx = Some(rx);
            let mut names = Vec::new();
            if let Ok(probe) = midir::MidiInput::new("Palco") {
                for p in probe.ports() {
                    let name = probe.port_name(&p).unwrap_or_default();
                    if let Ok(inp) = midir::MidiInput::new("Palco") {
                        let tx = tx.clone();
                        if let Ok(c) = inp.connect(&p, "palco-in", move |_, m, _| {
                            let _ = tx.send(m.to_vec());
                        }, ()) {
                            names.push(crate::tf!("Entrada: {name}"));
                            self.conn.midi_in.push(c);
                        }
                    }
                }
            }
            if let Ok(probe) = midir::MidiOutput::new("Palco") {
                for p in probe.ports() {
                    let name = probe.port_name(&p).unwrap_or_default();
                    if let Ok(out) = midir::MidiOutput::new("Palco") {
                        if let Ok(c) = out.connect(&p, "palco-out") {
                            names.push(crate::tf!("Saída: {name}"));
                            self.conn.midi_out.push(c);
                        }
                    }
                }
            }
            self.conn.midi_devices = names;
        }
    }

    pub(super) fn midi_send(&mut self, msg: &[u8]) {
        #[cfg(test)]
        self.conn.midi_sent.push(msg.to_vec());
        #[cfg(target_os = "android")]
        crate::ime::midi::send(msg);
        #[cfg(not(target_os = "android"))]
        for c in &mut self.conn.midi_out {
            let _ = c.send(msg);
        }
    }

    /// The app was just opened: pedals already learned work at once, and the song on the
    /// screen sends its messages.
    pub(super) fn midi_at_start(&mut self, now: f64) {
        let s = &self.lib.settings;
        let sends = |x: &Song| !midi_messages(&x.text, s.midi_channel).is_empty();
        if Action::ALL.iter().any(|a| a.trigger(s).is_some()) || s.midi_songs && self.lib.songs.iter().any(sends) {
            self.midi_start(now);
        }
        if let Some(song) = self.current_song() {
            self.midi_song_opened(&song, now);
        }
    }

    /// Gone home before the instruments opened: nothing goes out for a song nobody sees.
    pub(super) fn midi_hold(&mut self) {
        if let Some(w) = self.conn.midi_wait.as_mut().filter(|w| !w.messages.is_empty()) {
            w.messages.clear();
            self.conn.midi_due = self.current;
        }
    }

    /// What this song may send.
    fn midi_of(&self, song: &Song) -> Vec<Vec<u8>> {
        let s = self.s();
        allowed(midi_messages(&song.text, s.midi_channel), s.midi_songs && s.midi_sysex)
    }

    /// A song opened: send its "MIDI:" messages (program changes...), if the person wants
    /// that; if not, say once how to.
    pub(super) fn midi_song_opened(&mut self, song: &Song, now: f64) {
        // not while the app is still being made
        if !self.conn.opened() {
            return;
        }
        // a song behind the home screen was not opened by the person
        let home = self.desk.mode == desk::Mode::Home;
        self.conn.midi_due = home.then_some(song.id);
        if home {
            return;
        }
        if !self.s().midi_songs {
            if !self.conn.midi_told && !midi_messages(&song.text, 1).is_empty() {
                self.conn.midi_told = true;
                self.toast = Some((tr("Esta música tem mensagens MIDI. Para as enviar, ligue-as em Utilitários › MIDI.").into(), now + 6.0));
            }
            return;
        }
        let msgs = self.midi_of(song);
        if !msgs.is_empty() {
            self.midi_start(now);
        }
        match &mut self.conn.midi_wait {
            // the song on the screen, not the one before
            Some(w) => w.messages = msgs,
            None if self.conn.midi_started => msgs.iter().for_each(|m| self.midi_send(m)),
            None => {}
        }
    }

    pub(super) fn on_midi(&mut self, msg: &[u8], now: f64) {
        let Some(t) = midi_trigger(msg) else { return };
        self.conn.midi_last = trigger_name(t);
        if let Some(action) = Action::from_code(self.conn.midi_learn) {
            assign(&mut self.lib.settings, action, t);
            self.conn.midi_learn = 0;
            self.dirty = true;
            self.toast(format!("{}: {}", tr(action.label()), trigger_name(t)), now);
            return;
        }
        // The song behind the home screen is not being read.
        if self.desk.mode == desk::Mode::Home {
            return;
        }
        if let Some(action) = Action::ALL.into_iter().find(|a| a.trigger(&self.lib.settings) == Some(t)) {
            self.midi_action(action, now);
        }
    }

    fn midi_action(&mut self, action: Action, now: f64) {
        match action {
            Action::Next => self.turn_or_scroll(1, now),
            Action::Prev => self.turn_or_scroll(-1, now),
            Action::Play => self.toggle_track_playback(now),
            Action::Metro => self.toggle_metronome(now),
            Action::Loop => self.toggle_track_loop(now),
            Action::NextSong => self.step_song(1, now),
            Action::PrevSong => self.step_song(-1, now),
        }
    }

    /// Like a page-turn pedal: pages in page/sheet view, else down (or up) the song, and at
    /// its end the next (or previous) one.
    fn turn_or_scroll(&mut self, dir: i32, now: f64) {
        if self.sheet.active || self.page_mode_on() {
            self.turn_page(dir, now);
        } else if dir > 0 {
            self.scroll_on(now);
        } else if self.scroll_to.unwrap_or(self.scroll_offset) > 1.0 {
            self.glide_by(-self.view_h * self.s().scroll_percentage);
        } else {
            self.step_song(-1, now);
        }
    }

    pub(super) fn midi_panel(&mut self, ui: &mut Ui, now: f64) {
        self.midi_start(now);
        group_label(ui, tr("Aparelhos"));
        if ui.button(tr("Procurar outra vez")).clicked() {
            self.conn.midi_started = false;
            #[cfg(not(target_os = "android"))]
            {
                self.conn.midi_in.clear();
                self.conn.midi_out.clear();
            }
            self.midi_start(now);
        }
        #[cfg(target_os = "android")]
        if ui.button(tr("Ligar aparelhos MIDI Bluetooth emparelhados")).clicked() {
            crate::ime::midi::bluetooth();
            self.toast(tr("A ligar… (emparelhe primeiro nas definições de Bluetooth)"), now);
        }
        for d in &self.conn.midi_devices {
            ui.label(d);
        }
        if self.conn.midi_devices.is_empty() {
            ui.label(RichText::new(tr("Nenhum aparelho MIDI ligado (USB ou Bluetooth).")).color(DARK_LABEL));
        }
        group_label(ui, tr("Ações dos pedais MIDI"));
        card(ui, |ui| {
            for action in Action::ALL {
                let label = tr(action.label());
                let which = action.code();
                let val = action.trigger(&self.lib.settings);
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{label}: {}", val.map(trigger_name).unwrap_or_else(|| "—".into())));
                    let learning = self.conn.midi_learn == which;
                    if ui.button(if learning { tr("Carregue no pedal ou tecla…") } else { tr("Aprender") }).clicked() {
                        self.conn.midi_learn = if learning { 0 } else { which };
                    }
                    if val.is_some() && ui.button(tr("Limpar")).clicked() {
                        action.set(&mut self.lib.settings, None);
                        if learning {
                            self.conn.midi_learn = 0;
                        }
                        self.dirty = true;
                    }
                });
            }
            if !self.conn.midi_last.is_empty() {
                ui.label(RichText::new(crate::tf!("Último recebido: {}", self.conn.midi_last)).size(12.0).color(DARK_LABEL));
            }
        });
        group_label(ui, tr("Mensagens ao abrir a música"));
        card(ui, |ui| {
            self.dirty |= toggle_row(ui, tr("Enviar as mensagens MIDI das músicas"), &mut self.lib.settings.midi_songs);
            if self.lib.settings.midi_songs {
                self.dirty |= toggle_row(ui, tr("Incluir mensagens de sistema (SysEx)"), &mut self.lib.settings.midi_sysex);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Canal"));
                let mut c = self.lib.settings.midi_channel as i32;
                if ui.add(egui::DragValue::new(&mut c).range(1..=16)).changed() {
                    self.lib.settings.midi_channel = c as u8;
                    self.dirty = true;
                }
            });
            ui.label(RichText::new(tr("Escreva na música uma linha \"MIDI:\", por exemplo  MIDI: PC5  (programa 5),  MIDI: MSB0 LSB1 PC12,  MIDI: CC7:100  ou bytes  MIDI: C0 04. \"@2\" muda o canal.")).size(12.0).color(DARK_LABEL));
            if let Some(song) = self.current_song() {
                let msgs = self.midi_of(&song);
                ui.label(crate::tf!("Esta música envia {} mensagem(ns).", msgs.len()));
                if !msgs.is_empty() && ui.button(tr("Enviar agora")).clicked() {
                    for m in msgs {
                        self.midi_send(&m);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_does_not_send_the_hidden_song() {
        let mut h = crate::app::tests::app();
        let a = h.state_mut();
        a.lib.settings.midi_songs = true;
        a.current = Some(a.lib.add_song("Song\nMIDI: PC5\n".into()));
        a.shot_mode = false;
        a.panel = None;
        a.desk.mode = desk::Mode::Home;
        h.run_steps(2);
        assert!(h.state().conn.midi_sent.is_empty());
        // "Continuar" on the home screen
        h.state_mut().desk.mode = desk::Mode::Read;
        h.run_steps(3);
        assert_eq!(h.state().conn.midi_sent, [[0xC0, 4]], "sent once, when it is seen");
    }

    /// From the home screen to the list, to choose another song.
    #[test]
    fn the_song_behind_the_list_waits_too() {
        let mut h = crate::app::tests::app();
        let a = h.state_mut();
        a.shot_mode = false;
        h.run_steps(2);
        let a = h.state_mut();
        a.lib.settings.midi_songs = true;
        a.conn.midi_started = true;
        a.lib.songs[0].text = "Song\nMIDI: PC5\n".into();
        a.current = Some(a.lib.songs[0].id);
        a.conn.midi_due = a.current;
        (a.desk.mode, a.songs_open) = (desk::Mode::Read, true);
        a.midi_tick(1.0);
        assert!(a.conn.midi_sent.is_empty());
        a.songs_open = false;
        a.midi_tick(2.0);
        assert_eq!(a.conn.midi_sent, [[0xC0, 4]]);
    }

    #[test]
    fn a_sync_behind_the_home_screen_sends_nothing() {
        let mut h = crate::app::tests::app();
        let a = h.state_mut();
        a.lib.settings.midi_songs = true;
        a.lib.songs[0].text = "Song\nMIDI: PC5\n".into();
        a.shot_mode = false;
        a.go_home();
        h.run_steps(2);
        let a = h.state_mut();
        let gone = a.lib.add_song("Gone\n".into());
        a.open_song(gone, 1.0);
        a.go_home();
        let mut joined = a.lib.clone();
        joined.songs.retain(|s| s.id != gone);
        a.conn.midi_started = true;
        a.replace_joined(joined, 2.0);
        assert!(a.desk.mode == desk::Mode::Home && a.conn.midi_sent.is_empty());
        a.desk.mode = desk::Mode::Read;
        a.midi_tick(3.0);
        assert_eq!(a.conn.midi_sent, [[0xC0, 4]]);
    }

    #[test]
    fn going_home_holds_the_queue_until_the_song_is_back() {
        let mut h = crate::app::tests::app();
        let a = h.state_mut();
        a.shot_mode = false;
        h.run_steps(2);
        let a = h.state_mut();
        a.lib.settings.midi_songs = true;
        a.conn.midi_started = true;
        a.current = Some(a.lib.add_song("Song\nMIDI: PC5\n".into()));
        a.desk.mode = desk::Mode::Read;
        a.conn.midi_wait = Some(Waiting { messages: vec![vec![0xC0, 4]], ..Default::default() });
        a.go_home();
        a.midi_tick(20.0);
        assert!(a.conn.midi_sent.is_empty());
        a.desk.mode = desk::Mode::Read;
        a.midi_tick(21.0);
        assert_eq!(a.conn.midi_sent, [[0xC0, 4]]);
    }

    #[test]
    fn unicode_ligatures_are_not_midi_bytes() {
        assert_eq!(midi_messages("MIDI: ﬀ PC5", 1), [[0xC0, 4]]);
    }

    #[test]
    fn a_band_chart_cannot_install_instrument_commands() {
        let chart = "Song\nMIDI: PC5\n {Midi: F0 43 F7}\nWords\n";
        assert_eq!(band_chart(chart), "Song\nWords\n");
        // the old Mac's line end hides a line from `lines`, until a detail is written again
        for chart in ["Song\nWords\rMIDI: F0 43 F7\n", "Song\rMIDI: PC5\r\nWords\r"] {
            let taken = crate::header::set(&band_chart(chart), "Capo", "2");
            assert!(midi_messages(&taken, 1).is_empty(), "{taken:?}");
        }
    }

    #[test]
    fn revoked_permissions_stop_queued_midi() {
        for songs in [true, false] {
            let mut h = crate::app::tests::app();
            let a = h.state_mut();
            a.lib.settings.midi_songs = songs;
            a.lib.settings.midi_sysex = false;
            a.conn.midi_wait = Some(Waiting { messages: vec![vec![0xC0, 4], vec![0xF0, 0x43, 0xF7]], ..Default::default() });
            a.midi_tick(2.0);
            assert_eq!(a.conn.midi_sent, if songs { vec![vec![0xC0, 4]] } else { vec![] });
        }
    }

    /// Android opens the instruments one by one, after the song is on the screen.
    #[test]
    fn messages_wait_for_the_instruments_to_open() {
        let mut w = Waiting::begin(10.0);
        w.messages = vec![vec![0xC0, 4]];
        assert_eq!(w.over(0, 10.5), None);
        assert_eq!(w.over(1, 11.0), None);
        assert_eq!(w.over(2, 11.5), None, "one more has just opened");
        assert_eq!(w.over(2, 12.9), None);
        assert_eq!(w.over(2, 13.0), Some(vec![vec![0xC0, 4]]));
        // with none, it does not wait for ever
        assert_eq!(Waiting::begin(10.0).over(0, 16.0), Some(vec![]));
    }

    #[test]
    fn a_song_sends_so_much_and_no_more() {
        let all = |text: &str, system| allowed(midi_messages(text, 1), system);
        assert_eq!(all(&format!("MIDI: {}", "PC1 ".repeat(500)), true).len(), 64);
        let long = format!("MIDI: PC1 F0 {}F7 PC2", "00 ".repeat(5000));
        assert_eq!(all(&long, true), [[0xC0, 0]]);
        assert_eq!(all(&long, false), [[0xC0, 0], [0xC0, 1]]);
        // nothing of the system: SysEx, its end by itself, bytes without a beginning, reset
        assert_eq!(all("MIDI: 43 10 F0 43 F7 F7 FF C0 04", false), [[0xC0, 4]]);
        assert_eq!(all("MIDI: F0 43 F7 FF", true), [vec![0xF0, 0x43, 0xF7], vec![0xFF]]);
    }

    #[test]
    fn midi_lines() {
        let t = "Song\nMIDI: PC5 CC7:100\n{midi: @2 MSB0 LSB1 PC12}\nMidi: C0 04 B0 07 64\nVerse:\n";
        let m = midi_messages(t, 1);
        assert_eq!(m[0], vec![0xC0, 4]);
        assert_eq!(m[1], vec![0xB0, 7, 100]);
        assert_eq!(m[2], vec![0xB1, 0, 0]);
        assert_eq!(m[3], vec![0xB1, 32, 1]);
        assert_eq!(m[4], vec![0xC1, 11]);
        assert_eq!(m[5], vec![0xC0, 4]);
        assert_eq!(m[6], vec![0xB0, 7, 100]);
        assert_eq!(m.len(), 7);
        assert_eq!(midi_trigger(&[0x90, 60, 90]), Some(60));
        assert_eq!(midi_trigger(&[0x90, 60, 0]), None);
        assert_eq!(midi_trigger(&[0xB0, 64, 127]), Some(192));
    }

    #[test]
    fn new_pedal_actions_are_learned_and_run() {
        let mut h = crate::app::tests::app();
        let a = h.state_mut();
        a.shot_mode = false;
        a.desk.mode = desk::Mode::Read;
        let press = [0x90, 60, 100];
        // Metro: learn and toggle
        a.conn.midi_learn = Action::Metro.code();
        a.on_midi(&press, 1.0);
        assert_eq!(a.lib.settings.midi_metro, Some(60));
        let before = a.metro.running;
        a.on_midi(&press, 2.0);
        assert_ne!(a.metro.running, before);
        // one pedal does one thing: learning NextSong takes the note from Metro
        a.conn.midi_learn = Action::NextSong.code();
        a.on_midi(&press, 3.0);
        assert_eq!((a.lib.settings.midi_metro, a.lib.settings.midi_next_song), (None, Some(60)));
        // NextSong moves within the set on stage
        a.active_set = Some(0);
        a.set_pos = 0;
        let first = a.lib.sets[0].songs[0];
        a.open_song(first, 4.0);
        a.on_midi(&press, 5.0);
        assert_eq!(a.set_pos, 1);
        // Play/pause a track through the pedal, without opening sound in a test
        let wav = std::env::temp_dir().join(format!("palco-midi-{}.wav", crate::sync::new_uid()));
        let mut bytes = crate::audio::wav_header(44_100, 4410).to_vec();
        bytes.extend((0..4410).flat_map(|i| (((i as f32 * 0.06).sin() * 4000.0) as i16).to_le_bytes()));
        std::fs::write(&wav, bytes).unwrap();
        let id = a.lib.add_song("Play\n\nla".into());
        a.lib.song_mut(id).unwrap().files.push(crate::song::Attachment { name: "a.wav".into(), path: wav.to_string_lossy().into(), kind: crate::sheet::FileKind::Audio });
        a.current = Some(id);
        a.player = Some(crate::player::Player::silent(48_000).0);
        a.lib.settings.midi_play = Some(61);
        a.on_midi(&[0x90, 61, 100], 6.0);
        assert!(a.player.as_ref().unwrap().playing());
        a.on_midi(&[0x90, 61, 100], 6.1);
        assert!(!a.player.as_ref().unwrap().playing());
        // Loop pedal: marks A, then clears a region
        let path = wav.to_string_lossy().to_string();
        a.lib.settings.midi_loop = Some(62);
        a.on_midi(&[0x90, 62, 100], 7.0);
        assert_eq!(a.track_loop.a(&path), Some(0.0));
        a.track_loop.mark_b(&path, 3.0);
        a.on_midi(&[0x90, 62, 100], 8.0);
        assert_eq!(a.track_loop.region(&path), None);
        let _ = std::fs::remove_file(&wav);
    }
}
