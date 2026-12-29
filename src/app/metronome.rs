//! The metronome: starting and stopping, its clock (shared by the flash and the click), and
//! what is done when a sound device goes away.

use super::*;

/// Where the count has to start for the flash to agree with the click: the click runs on
/// the sound card's clock, starts a little after the button and is heard later still.
/// Small differences stay, or the flash would tremble.
fn follow(start: f64, now: f64, bpm: f64, heard: f64) -> f64 {
    let late = (now - start) - heard * 60.0 / bpm;
    if late.abs() > 0.015 { start + late } else { start }
}

/// The time signature to write in a song: its own when it has these beats.
pub(super) fn time_text(beats: u32, own: Option<(u32, u32)>) -> String {
    match own {
        Some((a, b)) if a == beats => format!("{a}/{b}"),
        _ if beats == 6 => "6/8".into(),
        _ => format!("{beats}/4"),
    }
}

impl PalcoApp {
    pub(super) fn metro_state(&self, now: f64) -> Option<(u32, bool)> {
        self.metro_phase(now).map(|(beat, phase)| (beat, phase < 1.0 / self.s().blink_divisor.max(1.0)))
    }

    /// Beat of the bar (from 0) and how far into it (0–1), while the metronome runs.
    pub(super) fn metro_phase(&self, now: f64) -> Option<(u32, f32)> {
        if !self.metro.running {
            return None;
        }
        let beats = (now - self.metro.start).max(0.0) * self.metro.paced.max(1.0) as f64 / 60.0;
        Some(((beats as u64 % self.metro.beats_per_bar.max(1) as u64) as u32, beats.fract() as f32))
    }

    pub(super) fn toggle_metronome(&mut self, now: f64) {
        self.metro.running = !self.metro.running;
        self.metro.since = now;
        self.restart_bar(now);
        if self.metro.running && self.sound.is_none() && !self.shot_mode {
            match crate::audio::MetronomeOut::open() {
                Ok(o) => self.sound = Some(o),
                Err(e) => self.toast(crate::tf!("Metrónomo sem som: {e}"), now),
            }
        }
        self.sync_sound();
    }

    /// Count again from the first beat.
    pub(super) fn restart_bar(&mut self, now: f64) {
        self.metro.start = now;
        self.metro.paced = self.metro.bpm;
        self.metro.epoch += 1;
    }

    /// A song was opened: its tempo and time. A running metronome takes them too, from the
    /// first beat; without a tempo in the song it goes on as it was.
    pub(super) fn metronome_for(&mut self, meta: &Meta, now: f64) {
        let tempo = meta.tempo.filter(|t| (1.0..=1000.0).contains(t));
        self.metro.beats_per_bar = meta.time.map(|t| t.0).unwrap_or(4).clamp(1, 16);
        match (self.metro.running, tempo) {
            (false, tempo) => self.metro.bpm = tempo.unwrap_or(self.lib.settings.metronome_bpm),
            (true, Some(tempo)) => {
                self.metro.bpm = tempo;
                self.desk.looping = None;
                self.restart_bar(now);
            }
            (true, None) => {}
        }
    }

    /// At the start of each frame: a new tempo goes on from the beat it is in, and the flash
    /// keeps to the click.
    pub(super) fn metronome_tick(&mut self, ctx: &egui::Context, now: f64) {
        let last = std::mem::replace(&mut self.metro.last, now);
        if self.sound.as_ref().is_some_and(|s| s.lost()) {
            self.sound = None;
            self.toast(crate::tf!("Metrónomo sem som: {e}", e = tr("a saída de som desligou-se")), now);
        }
        if !self.metro.running {
            self.metro.paced = self.metro.bpm;
            // a stopped metronome gives the audio device back (after its last click)
            if self.sound.is_some() {
                if now - self.metro.start > SOUND_TAIL {
                    self.sound = None;
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(SOUND_TAIL));
                }
            }
            return;
        }
        let before = self.metro.start;
        if self.metro.paced != self.metro.bpm {
            let part = self.metro.paced.max(1.0) as f64 / self.metro.bpm.max(1.0) as f64;
            self.metro.start = last - (last - before) * part;
            self.metro.paced = self.metro.bpm;
        }
        if let Some(heard) = self.sound.as_ref().filter(|_| self.s().levels.click).and_then(|s| s.beats(self.metro.epoch, self.metro.bpm)) {
            let start = follow(self.metro.start, now, self.metro.bpm.max(1.0) as f64, heard);
            // the section being rehearsed goes with it
            if let Some(pass) = &mut self.desk.looping {
                pass.start += start - self.metro.start;
            }
            self.metro.start = start;
        }
        // SongbookPro "Metronome timeout"
        let limit = self.s().metronome_timeout;
        if limit > 0 && now - self.metro.since > limit as f64 {
            self.toggle_metronome(now);
            self.toast(tr("Metrónomo parado (tempo limite)"), now);
        }
        ctx.request_repaint();
    }

    /// Hand the current metronome settings to the audio callback.
    pub(super) fn sync_sound(&self) {
        if let Some(o) = &self.sound {
            let levels = self.s().levels;
            o.set(crate::audio::MetroParams {
                running: self.metro.running,
                bpm: self.metro.bpm,
                beats_per_bar: self.metro.beats_per_bar,
                gain: levels.metronome,
                pan: levels.metronome_pan,
                epoch: self.metro.epoch,
                sound: self.lib.settings.metronome_sound,
                muted: !levels.click,
            });
        }
    }

    /// Volume and side of the metronome, and its sound.
    pub(super) fn metronome_levels(&mut self, ui: &mut Ui) {
        let before = self.s().levels;
        let levels = &mut self.lib.settings.levels;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut levels.click, tr("Som"));
            ui.add(egui::Slider::new(&mut levels.metronome, 0.0..=crate::audio::MIX_MAX_GAIN).text(tr("Volume")).show_value(false));
        });
        ui.add(egui::Slider::new(&mut levels.metronome_pan, -1.0..=1.0).text(tr("Esquerda / direita")).show_value(false));
        self.dirty |= self.s().levels != before;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flash_stays_with_a_sound_card_that_runs_slow() {
        // the click starts 120 ms late and its clock loses 300 parts in a million
        let bpm = 133.0;
        let mut start = 0.0;
        for frame in 0..60 * 600 {
            let now = frame as f64 / 60.0;
            let heard = (now - 0.12) * 0.9997 * bpm / 60.0;
            start = follow(start, now, bpm, heard);
            let flash = (now - start) * bpm / 60.0;
            assert!((flash - heard).abs() * 60.0 / bpm < 0.0151, "{now} s: {flash} {heard}");
        }
        assert!(start > 0.25, "it did have to move: {start}");
    }

    #[test]
    fn the_time_written_is_the_songs_own() {
        assert_eq!(time_text(7, Some((7, 8))), "7/8");
        assert_eq!(time_text(6, None), "6/8");
        assert_eq!(time_text(6, Some((3, 4))), "6/8");
        assert_eq!(time_text(3, Some((6, 8))), "3/4");
    }
}
