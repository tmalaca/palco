//! Drum machine (OpenSong "Drummer": kits, parts, fills, follows the song's
//! tempo). The sounds are synthesised here; the patterns are common grooves
//! written for this app.

/// One groove: beats per bar, steps per beat and one row per instrument
/// ('x' hit, 'o' soft hit, '.' rest).
pub struct Style {
    pub name: &'static str,
    pub beats: usize,
    pub per_beat: usize,
    pub kick: &'static str,
    pub snare: &'static str,
    pub rim: &'static str,
    pub hat: &'static str,
}

pub const STYLES: [Style; 9] = [
    Style { name: "Pop / rock", beats: 4, per_beat: 4, kick: "x.......x.x.....", snare: "....x.......x...", rim: "................", hat: "x.o.x.o.x.o.x.o." },
    Style { name: "Balada", beats: 4, per_beat: 4, kick: "x.........x.....", snare: "................", rim: "....x.......x...", hat: "o...o...o...o..." },
    Style { name: "Pop animado", beats: 4, per_beat: 4, kick: "x.....x.x.......", snare: "....x.......x...", rim: "................", hat: "xoxoxoxoxoxoxoxo" },
    Style { name: "Valsa 3/4", beats: 3, per_beat: 4, kick: "x...........", snare: "....o...o...", rim: "............", hat: "x...x...x..." },
    Style { name: "6/8", beats: 2, per_beat: 3, kick: "x.....", snare: "...x..", rim: "......", hat: "xooxoo" },
    Style { name: "Bossa nova", beats: 4, per_beat: 4, kick: "x..xx..xx..xx..x", snare: "................", rim: "x..x..x...x..x..", hat: "oooooooooooooooo" },
    Style { name: "Reggae", beats: 4, per_beat: 4, kick: "........x.......", snare: "................", rim: "........x.......", hat: "..x...x...x...x." },
    Style { name: "5/4", beats: 5, per_beat: 4, kick: "x.......x.x.........", snare: "....x.......x...x...", rim: "....................", hat: "x.o.x.o.x.o.x.o.x.o." },
    Style { name: "7/8", beats: 7, per_beat: 1, kick: "x...x..", snare: "..x...x", rim: ".......", hat: "xoxoxoo" },
];

/// Groove that suits a time signature, so that its bars start with the song's: 3/4 waltz (and
/// 9/8, three groups of three), 6/8 or 12/8, 5/4, 7/8, else pop/rock.
pub fn style_for_time(time: Option<(u32, u32)>) -> usize {
    match time {
        Some((3 | 9, _)) | Some((6, 2 | 4)) => 3,
        Some((6 | 12, 8)) => 4,
        Some((5 | 10, _)) => 7,
        Some((7 | 14, _)) => 8,
        _ => 0,
    }
}

/// The beats of this time go in groups of three (6/8, 9/8, 12/8).
pub fn in_threes(time: Option<(u32, u32)>) -> bool {
    matches!(time, Some((6 | 9 | 12, 8)))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Inst {
    Kick,
    Snare,
    Rim,
    Hat,
    Crash,
}

fn vel(c: u8) -> f32 {
    match c {
        b'x' => 1.0,
        b'o' => 0.5,
        _ => 0.0,
    }
}

/// What plays on `step` of the bar; `fill` = last bar before a change (snare run in
/// the second half, getting louder).
pub fn hits(style: usize, step: usize, fill: bool) -> Vec<(Inst, f32)> {
    let s = &STYLES[style.min(STYLES.len() - 1)];
    let n = s.beats * s.per_beat;
    let i = step % n;
    let mut out = Vec::new();
    if fill && i >= n / 2 {
        let t = (i - n / 2) as f32 / (n - n / 2) as f32;
        out.push((Inst::Snare, 0.45 + 0.55 * t));
        if i.is_multiple_of(s.per_beat) {
            out.push((Inst::Kick, 0.9));
        }
        return out;
    }
    for (inst, row) in [(Inst::Kick, s.kick), (Inst::Snare, s.snare), (Inst::Rim, s.rim), (Inst::Hat, s.hat)] {
        let v = vel(row.as_bytes().get(i).copied().unwrap_or(b'.'));
        if v > 0.0 {
            out.push((inst, v));
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Voice {
    inst: Inst,
    gain: f32,
    t: f32,
    phase: f32,
}

/// The sound engine: call `next` once per output sample.
pub struct Drums {
    voices: [Option<Voice>; 12],
    step: usize,
    /// samples into the current step
    pos: f32,
    playing: bool,
    fill_bar: bool,
    crash_next: bool,
    rng: u32,
    last_noise: f32,
}

impl Default for Drums {
    fn default() -> Self {
        Drums { voices: [None; 12], step: 0, pos: 0.0, playing: false, fill_bar: false, crash_next: false, rng: 0x1234_5678, last_noise: 0.0 }
    }
}

impl Drums {
    fn noise(&mut self) -> f32 {
        // xorshift32
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn trigger(&mut self, inst: Inst, gain: f32) {
        let v = Voice { inst, gain, t: 0.0, phase: 0.0 };
        if inst == Inst::Hat {
            // a new hat chokes the previous one
            for s in self.voices.iter_mut() {
                if matches!(s, Some(o) if o.inst == Inst::Hat) {
                    *s = None;
                }
            }
        }
        let slot = self.voices.iter().position(|s| s.is_none()).unwrap_or_else(|| {
            // replace the oldest
            let mut best = 0;
            for (i, s) in self.voices.iter().enumerate() {
                if let (Some(a), Some(b)) = (s, &self.voices[best]) {
                    if a.t > b.t {
                        best = i;
                    }
                }
            }
            best
        });
        self.voices[slot] = Some(v);
    }

    /// One sample. `fill` is set by the app and cleared here when the fill bar starts.
    pub fn next(&mut self, on: bool, bpm: f32, style: usize, fill: &std::sync::atomic::AtomicBool, rate: f32) -> f32 {
        let st = &STYLES[style.min(STYLES.len() - 1)];
        let n = st.beats * st.per_beat;
        if on && !self.playing {
            self.playing = true;
            self.step = 0;
            self.pos = 0.0;
            self.start_step(style, n, fill);
        } else if !on {
            self.playing = false;
        }
        if self.playing {
            let step_len = rate * 60.0 / bpm.clamp(10.0, 1000.0) / st.per_beat as f32;
            self.pos += 1.0;
            if self.pos >= step_len {
                self.pos -= step_len;
                self.step = (self.step + 1) % n;
                self.start_step(style, n, fill);
            }
        }
        let mut out = 0.0;
        let dt = 1.0 / rate;
        for i in 0..self.voices.len() {
            let Some(mut v) = self.voices[i] else { continue };
            let t = v.t;
            let nz = self.noise();
            let hp = nz - self.last_noise;
            self.last_noise = nz;
            let (s, len) = match v.inst {
                Inst::Kick => {
                    let f = 48.0 + 75.0 * (-t * 28.0).exp();
                    v.phase = (v.phase + f * dt).fract();
                    ((v.phase * std::f32::consts::TAU).sin() * (-t * 7.0).exp() * 0.9, 0.5)
                }
                Inst::Snare => {
                    v.phase = (v.phase + 185.0 * dt).fract();
                    (nz * (-t * 18.0).exp() * 0.55 + (v.phase * std::f32::consts::TAU).sin() * (-t * 28.0).exp() * 0.4, 0.3)
                }
                Inst::Rim => {
                    v.phase = (v.phase + 1650.0 * dt).fract();
                    ((v.phase * std::f32::consts::TAU).sin() * (-t * 90.0).exp() * 0.4 + nz * (-t * 140.0).exp() * 0.25, 0.08)
                }
                Inst::Hat => (hp * (-t * 55.0).exp() * 0.22, 0.12),
                Inst::Crash => (hp * (-t * 2.0).exp() * 0.25, 2.0),
            };
            out += s * v.gain;
            v.t += dt;
            self.voices[i] = if v.t < len { Some(v) } else { None };
        }
        out * 0.6
    }

    fn start_step(&mut self, style: usize, n: usize, fill: &std::sync::atomic::AtomicBool) {
        use std::sync::atomic::Ordering;
        if self.step == 0 {
            if self.fill_bar {
                self.fill_bar = false;
                self.crash_next = true;
            } else if fill.swap(false, Ordering::Relaxed) {
                self.fill_bar = true;
            }
            if self.crash_next {
                self.crash_next = false;
                self.trigger(Inst::Crash, 0.9);
            }
        }
        let _ = n;
        for (inst, g) in hits(style, self.step, self.fill_bar) {
            self.trigger(inst, g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn patterns_are_whole_bars() {
        for s in &STYLES {
            let n = s.beats * s.per_beat;
            for row in [s.kick, s.snare, s.rim, s.hat] {
                assert_eq!(row.len(), n, "{}", s.name);
            }
        }
        // pop/rock: kick on 1, snare on 2 and 4
        assert!(hits(0, 0, false).iter().any(|h| h.0 == Inst::Kick));
        assert!(hits(0, 4, false).iter().any(|h| h.0 == Inst::Snare));
        assert!(hits(0, 12, false).iter().any(|h| h.0 == Inst::Snare));
        // fill: snare on every step of the second half
        assert!((8..16).all(|i| hits(0, i, true).iter().any(|h| h.0 == Inst::Snare)));
        assert_eq!(style_for_time(Some((3, 4))), 3);
        assert_eq!(style_for_time(Some((6, 8))), 4);
    }

    #[test]
    fn plays_in_time_and_stays_in_range() {
        let rate = 48_000.0;
        let mut d = Drums::default();
        let fill = AtomicBool::new(false);
        // 120 BPM: a beat is 0.5 s = 24000 samples; the snare on beat 2 starts at 24000
        let out: Vec<f32> = (0..96_000).map(|_| d.next(true, 120.0, 0, &fill, rate)).collect();
        assert!(out.iter().all(|v| v.abs() <= 1.0));
        let energy = |a: usize, b: usize| out[a..b].iter().map(|v| v * v).sum::<f32>();
        assert!(energy(0, 2000) > 1.0, "kick at the start");
        assert!(energy(24_000, 26_000) > energy(22_000, 23_900) * 2.0, "snare on beat 2");
        // stops when switched off (voices ring out, then silence)
        let tail: Vec<f32> = (0..48_000).map(|_| d.next(false, 120.0, 0, &fill, rate)).collect();
        assert!(tail[40_000..].iter().all(|v| v.abs() < 1e-3));
    }
}
