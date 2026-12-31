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

/// What starts when the count-in bar ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CountInAction {
    Track { from_start: bool },
    Scroll,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CountIn {
    pub until: f64,
    pub action: CountInAction,
    /// the metronome was already on before the count-in, so it stays on after
    pub keep_metro: bool,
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
        // stopping it cancels a count-in waiting for the bar
        if self.metro.running {
            self.count_in = None;
        }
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

    /// One bar of clicks before `action`: the track is already loaded so it can
    /// start on the first beat after the bar.
    pub(super) fn begin_count_in(&mut self, now: f64, action: CountInAction) {
        let bpm = self.metro.bpm.max(1.0) as f64;
        let beats = self.metro.beats_per_bar.max(1) as f64;
        let keep_metro = self.count_in.as_ref().map(|c| c.keep_metro).unwrap_or(self.metro.running);
        self.count_in = Some(CountIn { until: now + beats * 60.0 / bpm, action, keep_metro });
        if !self.metro.running {
            self.metro.running = true;
            self.metro.since = now;
            if self.sound.is_none() && !self.shot_mode {
                match crate::audio::MetronomeOut::open() {
                    Ok(o) => self.sound = Some(o),
                    Err(e) => self.toast(crate::tf!("Metrónomo sem som: {e}"), now),
                }
            }
        }
        self.restart_bar(now);
        self.sync_sound();
    }

    pub(super) fn cancel_count_in(&mut self, now: f64) {
        let Some(ci) = self.count_in.take() else { return };
        if !ci.keep_metro && self.metro.running {
            self.metro.running = false;
            self.metro.since = now;
            self.sync_sound();
        }
    }

    /// Count again from the first beat.
    pub(super) fn restart_bar(&mut self, now: f64) {
        self.metro.start = now;
        self.metro.paced = self.metro.bpm;
        self.metro.epoch += 1;
    }

    /// One more tap on the beat: the tempo is the mean of the last ones.
    pub(super) fn tap_tempo(&mut self, now: f64) {
        self.metro.taps.retain(|t| now - *t < 2.5);
        self.metro.taps.push(now);
        let n = self.metro.taps.len();
        let time = now - self.metro.taps[0];
        if n >= 2 && time > 0.0 {
            self.metro.bpm = ((60.0 * (n - 1) as f64 / time) as f32).round().clamp(self.s().min_bpm, self.s().max_bpm);
        }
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
        if let Some(ci) = self.count_in.filter(|ci| now >= ci.until) {
            self.count_in = None;
            if !ci.keep_metro {
                self.metro.running = false;
                self.metro.since = now;
                self.sync_sound();
            }
            match ci.action {
                CountInAction::Track { from_start } => self.play_track_now(now, from_start),
                CountInAction::Scroll => self.start_autoscroll_now(now, 0.0),
            }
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
        if self.count_in.is_none() && limit > 0 && now - self.metro.since > limit as f64 {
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
