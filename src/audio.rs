//! Sound: the metronome click (output) and the tuner (microphone input).
//!
//! Tuner: McLeod-style pitch detection (NSDF) on a 48 kHz mono stream. Mixer: gain 0..4 and
//! a simple pan law. The metronome click is synthesised.

use crate::i18n::tr;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// ---------------------------------------------------------------- tuner constants

/// Microphone rate (48000 Hz, 1 channel).
pub const TUNER_SAMPLE_RATE: u32 = 48_000;
/// Analysis window in samples.
pub const TUNER_WINDOW: usize = 4096;
/// Ring buffer of float samples (a power of two).
pub const TUNER_RING: usize = 32_768;
/// Time between two analyses.
pub const TUNER_ANALYSIS_MS: u64 = 20;
/// Quietest signal that is analysed, and the range of notes detected.
pub const TUNER_MIN_RMS: f32 = 0.01;
pub const TUNER_MIN_HZ: f32 = 30.0;
pub const TUNER_MAX_HZ: f32 = 1500.0;
pub const TUNER_PEAK_RATIO: f32 = 0.9;
pub const TUNER_MIN_CLARITY: f32 = 0.6;
pub const TUNER_MAX_PEAKS: usize = 64;
/// TunerController$start$1.invokeSuspend: delay(0x21) between polls.
pub const TUNER_POLL_MS: u64 = 33;
/// TunerController$start$1.invokeSuspend: median over the last 5 pitches.
pub const TUNER_MEDIAN_WINDOW: usize = 5;
/// TunerController$start$1.invokeSuspend: 6 empty polls in a row clear the display.
pub const TUNER_MISS_HOLD: u32 = 6;
/// TunerController.noteInfo: cents are clamped to ±50.
pub const TUNER_CENTS_LIMIT: i32 = 50;
/// Reference pitch for A4: 440.0 in the original's starting settings (function 0x34e1e70, at 0x34e207b).
pub const TUNER_REFERENCE_HZ: f32 = 440.0;

/// TunerController.<clinit>: NAMES / FLATS (♯ and ♭ written as # and b because the bundled
/// font has no glyph for them).
pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const NOTE_FLATS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

// ---------------------------------------------------------------- mixer constants

/// Highest gain of a mixer bus.
pub const MIX_MAX_GAIN: f32 = 4.0;
/// Peaks below this are stored as 0.
pub const MIX_PEAK_FLOOR: f32 = 1e-20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    /// Hz, or -1 when there is no usable pitch.
    pub hz: f32,
    /// NSDF value at the chosen lag (0..1).
    pub clarity: f32,
    pub rms: f32,
}

impl Pitch {
    /// No reading yet: pitch -1, clarity 0.
    pub const NONE: Pitch = Pitch { hz: -1.0, clarity: 0.0, rms: 0.0 };
}

/// McLeod-style NSDF pitch detection:
/// RMS gate, NSDF over lags 0..=maxLag, skip the first positive lobe, collect the peak of each
/// later positive region (up to 64), take the first peak ≥ 0.9·max, require lag ≥ minLag and
/// max ≥ 0.6, refine with a parabola and keep the result only inside 30–1500 Hz.
pub fn analyze(x: &[f32], sample_rate: f32) -> Pitch {
    let n = x.len();
    if n == 0 {
        return Pitch::NONE;
    }
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt();
    if rms < TUNER_MIN_RMS {
        return Pitch { hz: -1.0, clarity: 0.0, rms };
    }
    let min_lag = ((sample_rate / TUNER_MAX_HZ) as i32).max(1) as usize;
    let max_lag = ((sample_rate / TUNER_MIN_HZ) as i32).min((n / 2) as i32);
    if max_lag < 0 {
        return Pitch { hz: -1.0, clarity: 0.0, rms };
    }
    let max_lag = max_lag as usize;
    let mut nsdf = vec![0.0f32; max_lag + 1];
    for (tau, out) in nsdf.iter_mut().enumerate() {
        let mut acf = 0.0f32;
        let mut m = 0.0f32;
        for i in 0..n.saturating_sub(tau) {
            let a = x[i];
            let b = x[i + tau];
            acf += a * b;
            m += a * a + b * b;
        }
        *out = if m > 0.0 { 2.0 * acf / m } else { 0.0 };
    }
    // skip the positive lobe around lag 0
    let mut tau = 1usize;
    while tau < max_lag && nsdf[tau] > 0.0 {
        tau += 1;
    }
    if tau >= max_lag {
        return Pitch { hz: -1.0, clarity: 0.0, rms };
    }
    let mut peaks: Vec<usize> = Vec::new();
    let mut top = 0.0f32;
    while tau < max_lag && peaks.len() < TUNER_MAX_PEAKS {
        while tau < max_lag && nsdf[tau] <= 0.0 {
            tau += 1;
        }
        if tau >= max_lag {
            break;
        }
        let mut best = tau;
        while tau < max_lag && nsdf[tau] > 0.0 {
            if nsdf[tau] > nsdf[best] {
                best = tau;
            }
            tau += 1;
        }
        peaks.push(best);
        top = top.max(nsdf[best]);
    }
    for &p in &peaks {
        if nsdf[p] >= top * TUNER_PEAK_RATIO {
            if p < min_lag || top < TUNER_MIN_CLARITY {
                break;
            }
            let mut lag = p as f32;
            if p < max_lag && p >= 1 {
                let (l, c, r) = (nsdf[p - 1], nsdf[p], nsdf[p + 1]);
                let den = l - 2.0 * c + r;
                if den.abs() > 1e-9 {
                    lag += (((l - r) * 0.5) / den).clamp(-1.0, 1.0);
                }
            }
            let hz = sample_rate / lag;
            let hz = if hz.is_nan() || !(TUNER_MIN_HZ..=TUNER_MAX_HZ).contains(&hz) { -1.0 } else { hz };
            return Pitch { hz, clarity: nsdf[p], rms };
        }
    }
    Pitch { hz: -1.0, clarity: top, rms }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteInfo {
    pub name: &'static str,
    pub octave: i32,
    pub cents: i32,
}

/// TunerController.noteInfo(freq, reference, flats):
/// x = 12·log2(f/ref) + 69, note = round(x), cents = round((x − note)·100) clamped to ±50,
/// name = NAMES[note mod 12] (FLATS when asked), octave = floor(note / 12) − 1.
pub fn note_info(hz: f32, reference: f32, flats: bool) -> NoteInfo {
    let x = ((hz as f64 / reference as f64).ln() / std::f64::consts::LN_2) * 12.0 + 69.0;
    let note = x.round() as i32;
    let cents = (((x - note as f64) * 100.0).round() as i32).clamp(-TUNER_CENTS_LIMIT, TUNER_CENTS_LIMIT);
    let idx = note.rem_euclid(12) as usize;
    let name = if flats { NOTE_FLATS[idx] } else { NOTE_NAMES[idx] };
    NoteInfo { name, octave: note.div_euclid(12) - 1, cents }
}

/// The smoothing the tuner screen applies to the engine's readings
/// (TunerController$start$1.invokeSuspend).
#[derive(Default)]
pub struct TunerSmoother {
    recent: VecDeque<f32>,
    misses: u32,
    pub shown: Option<(f32, f32)>,
}

impl TunerSmoother {
    /// Feed one poll; returns the (median Hz, clarity) to show, or None for "no signal".
    pub fn push(&mut self, p: Pitch) -> Option<(f32, f32)> {
        if p.hz > 0.0 {
            self.recent.push_back(p.hz);
            while self.recent.len() > TUNER_MEDIAN_WINDOW {
                self.recent.pop_front();
            }
            let mut v: Vec<f32> = self.recent.iter().copied().collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            self.misses = 0;
            self.shown = Some((v[v.len() / 2], p.clarity));
        } else {
            self.misses += 1;
            if self.misses >= TUNER_MISS_HOLD {
                self.recent.clear();
                self.shown = None;
            }
        }
        self.shown
    }
}

// ---------------------------------------------------------------- mixer rules

/// Pan law: /// gain clamped to 0..4, pan to −1..1, left = min(1 − pan, 1)·gain, right = min(1 + pan, 1)·gain.
pub fn pan_gains(gain: f32, pan: f32) -> (f32, f32) {
    let g = gain.clamp(0.0, MIX_MAX_GAIN);
    let p = pan.clamp(-1.0, 1.0);
    ((1.0 - p).min(1.0) * g, (1.0 + p).min(1.0) * g)
}

/// int16 samples become s / 32768.
pub fn i16_to_f32(s: i16) -> f32 {
    s as f32 / 32768.0
}

/// Linear-interpolation resampler with
/// step = source rate / engine rate; keeps the last sample and the phase between calls.
pub struct Resampler {
    step: f64,
    phase: f64,
    last: f32,
}

impl Resampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        let src = if src_rate == 0 { dst_rate } else { src_rate };
        Self { step: src as f64 / dst_rate.max(1) as f64, phase: 0.0, last: 0.0 }
    }

    pub fn push(&mut self, input: &[i16], out: &mut Vec<f32>) {
        for &s in input {
            let cur = i16_to_f32(s);
            while self.phase < 1.0 {
                out.push(self.last + (cur - self.last) * self.phase as f32);
                self.phase += self.step;
            }
            self.phase -= 1.0;
            self.last = cur;
        }
    }
}

/// Click sound as 16-bit PCM at 44.1 kHz: a short decaying tone, higher on beat 1.
pub fn click_pcm(accent: bool) -> Vec<i16> {
    let sr = 44_100.0f32;
    let freq = if accent { 1760.0 } else { 1175.0 };
    let len = (sr * 0.035) as usize;
    (0..len)
        .map(|i| {
            let t = i as f32 / sr;
            let env = (-t * 140.0).exp();
            ((2.0 * std::f32::consts::PI * freq * t).sin() * env * 0.8 * 32767.0) as i16
        })
        .collect()
}

/// Names of the metronome sounds (OpenSong offers click, wood, bell, hi-hat, digital…).
pub const METRO_SOUNDS: [&str; 5] = ["Clique", "Madeira", "Sino", "Prato", "Digital"];

/// One metronome sound as 16-bit PCM at 44.1 kHz; 0 is the plain click.
pub fn metro_sound_pcm(kind: usize, accent: bool) -> Vec<i16> {
    let sr = 44_100.0f32;
    let tau = 2.0 * std::f32::consts::PI;
    let mut rng: u32 = 0x9E37_79B9;
    let mut noise = move || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        (rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    let gen = |secs: f32, f: &mut dyn FnMut(f32) -> f32| -> Vec<i16> {
        (0..(sr * secs) as usize).map(|i| (f(i as f32 / sr).clamp(-1.0, 1.0) * 32767.0) as i16).collect()
    };
    match kind {
        1 => {
            // wood block: two partials, very short
            let f0 = if accent { 1250.0 } else { 950.0 };
            gen(0.06, &mut |t| ((tau * f0 * t).sin() * 0.7 + (tau * f0 * 2.76 * t).sin() * 0.3) * (-t * 85.0).exp() * 0.9)
        }
        2 => {
            // bell: inharmonic partials, longer ring
            let f0 = if accent { 2093.0 } else { 1568.0 };
            gen(0.3, &mut |t| ((tau * f0 * t).sin() * 0.6 + (tau * f0 * 2.4 * t).sin() * 0.25 + (tau * f0 * 5.95 * t).sin() * 0.15) * (-t * 13.0).exp() * 0.8)
        }
        3 => {
            // hi-hat: bright noise
            let mut last = 0.0;
            let (len, dec, g) = if accent { (0.12, 30.0, 0.9) } else { (0.06, 70.0, 0.6) };
            gen(len, &mut |t| {
                let n = noise();
                let hp = n - last;
                last = n;
                hp * (-t * dec).exp() * g * 0.6
            })
        }
        4 => {
            // digital beep: square wave
            let f0 = if accent { 1500.0 } else { 1000.0 };
            gen(0.03, &mut |t| if (t * f0).fract() < 0.5 { 0.35 } else { -0.35 })
        }
        _ => click_pcm(accent),
    }
}

// ---------------------------------------------------------------- devices

#[derive(Clone, Copy)]
pub struct MetroParams {
    pub running: bool,
    pub bpm: f32,
    pub beats_per_bar: u32,
    /// Metronome gain (the mixer clamps it to 0..4).
    pub gain: f32,
    /// Metronome pan (clamped to −1..1).
    pub pan: f32,
    /// Changes every time the metronome is (re)started so the callback restarts at beat 1.
    pub epoch: u64,
    /// index into METRO_SOUNDS
    pub sound: usize,
}

struct MetroShared {
    params: Mutex<MetroParams>,
}

/// The metronome's sound output.
pub struct MetronomeOut {
    _stream: cpal::Stream,
    shared: Arc<MetroShared>,
}

impl MetronomeOut {
    pub fn open() -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let dev = host.default_output_device().ok_or(tr("sem saída de som"))?;
        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels().max(1) as usize;
        let shared = Arc::new(MetroShared {
            params: Mutex::new(MetroParams { running: false, bpm: 96.0, beats_per_bar: 4, gain: 1.0, pan: 0.0, epoch: 0, sound: 0 }),
        });
        // The click goes through the same int16 → float → resample path as pushMetronome.
        let sounds: Vec<(Vec<f32>, Vec<f32>)> = (0..METRO_SOUNDS.len())
            .map(|k| {
                let mut accent = Vec::new();
                Resampler::new(44_100, rate).push(&metro_sound_pcm(k, true), &mut accent);
                let mut normal = Vec::new();
                Resampler::new(44_100, rate).push(&metro_sound_pcm(k, false), &mut normal);
                (accent, normal)
            })
            .collect();
        let sh = shared.clone();
        let mut frame: u64 = 0;
        let mut next_beat: u64 = 0;
        let mut beat: u64 = 0;
        let mut epoch = u64::MAX;
        let mut playing: Option<(bool, usize)> = None;
        let mut write = move |data: &mut [f32]| {
            let p = sh.params.lock().map(|g| *g).unwrap_or(MetroParams {
                running: false,
                bpm: 96.0,
                beats_per_bar: 4,
                gain: 1.0,
                pan: 0.0,
                epoch: 0,
                sound: 0,
            });
            let (accent, normal) = &sounds[p.sound.min(sounds.len() - 1)];
            if p.epoch != epoch {
                epoch = p.epoch;
                frame = 0;
                next_beat = 0;
                beat = 0;
            }
            let (gl, gr) = pan_gains(p.gain, p.pan);
            let period = ((60.0 / p.bpm.max(1.0)) * rate as f32) as u64;
            for f in data.chunks_mut(channels) {
                if p.running && frame >= next_beat {
                    playing = Some((beat.is_multiple_of(p.beats_per_bar.max(1) as u64), 0));
                    beat += 1;
                    next_beat += period.max(1);
                }
                let mut s = 0.0;
                if let Some((acc, pos)) = playing.as_mut() {
                    let buf = if *acc { accent } else { normal };
                    if *pos < buf.len() {
                        s = buf[*pos];
                        *pos += 1;
                    } else {
                        playing = None;
                    }
                }
                frame += 1;
                for (c, out) in f.iter_mut().enumerate() {
                    let g = if channels == 1 { (gl + gr) * 0.5 } else if c % 2 == 0 { gl } else { gr };
                    *out = (s * g).clamp(-1.0, 1.0);
                }
            }
        };
        let err = |e| eprintln!("audio: {e}");
        let conf: cpal::StreamConfig = cfg.clone().into();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&conf, move |d: &mut [f32], _| write(d), err, None),
            cpal::SampleFormat::I16 => {
                let mut tmp = Vec::new();
                dev.build_output_stream(
                    &conf,
                    move |d: &mut [i16], _| {
                        tmp.resize(d.len(), 0.0);
                        write(&mut tmp);
                        for (o, v) in d.iter_mut().zip(&tmp) {
                            *o = (v * 32767.0) as i16;
                        }
                    },
                    err,
                    None,
                )
            }
            f => return Err(crate::tf!("formato de som não suportado: {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream, shared })
    }

    pub fn set(&self, p: MetroParams) {
        if let Ok(mut g) = self.shared.params.lock() {
            *g = p;
        }
    }
}

struct TunerShared {
    ring: Mutex<(Vec<f32>, usize)>,
    latest: Mutex<Pitch>,
    stop: AtomicBool,
}

/// Microphone + analysis thread.
pub struct TunerIn {
    _stream: Option<cpal::Stream>,
    shared: Arc<TunerShared>,
}

impl TunerIn {
    pub fn open() -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let dev = host.default_input_device().ok_or(tr("sem microfone"))?;
        let def = dev.default_input_config().map_err(|e| e.to_string())?;
        // Ask for 48 kHz; fall back to the device's own rate.
        let wanted = cpal::SampleRate(TUNER_SAMPLE_RATE);
        let cfg = dev
            .supported_input_configs()
            .ok()
            .and_then(|mut it| {
                it.find(|c| c.sample_format() == def.sample_format() && c.min_sample_rate() <= wanted && c.max_sample_rate() >= wanted)
                    .map(|c| c.with_sample_rate(wanted))
            })
            .unwrap_or(def);
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels().max(1) as usize;
        let shared = Self::shared();
        let sh = shared.clone();
        // Average the channels into mono and write them into the ring.
        let push = move |data: &[f32]| {
            if let Ok(mut g) = sh.ring.lock() {
                let (ring, w) = &mut *g;
                for f in data.chunks(channels) {
                    ring[*w & (TUNER_RING - 1)] = f.iter().sum::<f32>() / f.len() as f32;
                    *w = w.wrapping_add(1);
                }
            }
        };
        let err = |e| eprintln!("tuner: {e}");
        let conf: cpal::StreamConfig = cfg.clone().into();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(&conf, move |d: &[f32], _| push(d), err, None),
            cpal::SampleFormat::I16 => {
                let mut tmp = Vec::new();
                dev.build_input_stream(
                    &conf,
                    move |d: &[i16], _| {
                        tmp.clear();
                        tmp.extend(d.iter().map(|s| i16_to_f32(*s)));
                        push(&tmp);
                    },
                    err,
                    None,
                )
            }
            f => return Err(crate::tf!("formato de som não suportado: {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Self::spawn_analysis(shared.clone(), rate as f32);
        Ok(Self { _stream: Some(stream), shared })
    }

    /// A tuner fed by a generated tone instead of the microphone (used for screenshots and
    /// when no microphone is available to show what the screen looks like).
    pub fn demo(hz: f32) -> Self {
        let shared = Self::shared();
        if let Ok(mut g) = shared.ring.lock() {
            let (ring, w) = &mut *g;
            #[allow(clippy::needless_range_loop)] // `i` is also the place in the window
            for i in 0..TUNER_WINDOW {
                let t = i as f32 / TUNER_SAMPLE_RATE as f32;
                let s = (2.0 * std::f32::consts::PI * hz * t).sin() * 0.5 + (4.0 * std::f32::consts::PI * hz * t).sin() * 0.2;
                ring[i] = s;
            }
            *w = TUNER_WINDOW;
        }
        let window = Self::window(&shared);
        if let Ok(mut l) = shared.latest.lock() {
            *l = analyze(&window, TUNER_SAMPLE_RATE as f32);
        }
        Self { _stream: None, shared }
    }

    fn shared() -> Arc<TunerShared> {
        Arc::new(TunerShared { ring: Mutex::new((vec![0.0; TUNER_RING], 0)), latest: Mutex::new(Pitch::NONE), stop: AtomicBool::new(false) })
    }

    fn window(sh: &TunerShared) -> Vec<f32> {
        let g = sh.ring.lock().unwrap_or_else(|e| e.into_inner());
        let (ring, w) = &*g;
        let start = w.wrapping_sub(TUNER_WINDOW);
        (0..TUNER_WINDOW).map(|i| ring[start.wrapping_add(i) & (TUNER_RING - 1)]).collect()
    }

    fn spawn_analysis(sh: Arc<TunerShared>, rate: f32) {
        std::thread::spawn(move || {
            while !sh.stop.load(Ordering::Relaxed) {
                let w = Self::window(&sh);
                let p = analyze(&w, rate);
                if let Ok(mut l) = sh.latest.lock() {
                    *l = p;
                }
                std::thread::sleep(Duration::from_millis(TUNER_ANALYSIS_MS));
            }
        });
    }

    /// Latest reading.
    pub fn poll(&self) -> Pitch {
        self.shared.latest.lock().map(|g| *g).unwrap_or(Pitch::NONE)
    }
}

impl Drop for TunerIn {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

// ------------------------------------------------------------ rehearsal recorder

/// 16-bit mono WAV header for `frames` samples.
pub fn wav_header(rate: u32, frames: u32) -> [u8; 44] {
    let data = frames * 2;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&1u16.to_le_bytes());
    h[24..28].copy_from_slice(&rate.to_le_bytes());
    h[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

/// Records the microphone straight to a WAV file (OpenSong "Audio recorder").
pub struct Recorder {
    _stream: cpal::Stream,
    tx: Option<std::sync::mpsc::Sender<Vec<i16>>>,
    writer: Option<std::thread::JoinHandle<std::io::Result<u32>>>,
    frames: Arc<std::sync::atomic::AtomicU64>,
    level_bits: Arc<std::sync::atomic::AtomicU32>,
    pub rate: u32,
    pub path: std::path::PathBuf,
}

impl Recorder {
    pub fn start(path: &std::path::Path) -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use std::io::{Seek, Write};
        let host = cpal::default_host();
        let dev = host.default_input_device().ok_or(tr("sem microfone"))?;
        let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels().max(1) as usize;
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut file = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
        file.write_all(&wav_header(rate, 0)).map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<i16>>();
        let writer = std::thread::spawn(move || -> std::io::Result<u32> {
            let mut n: u32 = 0;
            for chunk in rx {
                for v in &chunk {
                    file.write_all(&v.to_le_bytes())?;
                }
                n = n.saturating_add(chunk.len() as u32);
            }
            file.seek(std::io::SeekFrom::Start(0))?;
            file.write_all(&wav_header(rate, n))?;
            file.flush()?;
            Ok(n)
        });
        let frames = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let level_bits = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (f2, l2, tx2) = (frames.clone(), level_bits.clone(), tx.clone());
        let push = move |data: &[f32]| {
            let mut peak = 0f32;
            let chunk: Vec<i16> = data
                .chunks(channels)
                .map(|f| {
                    let v = f.iter().sum::<f32>() / f.len() as f32;
                    peak = peak.max(v.abs());
                    (v.clamp(-1.0, 1.0) * 32767.0) as i16
                })
                .collect();
            f2.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            // meter falls back slowly
            let old = f32::from_bits(l2.load(Ordering::Relaxed));
            l2.store(peak.max(old * 0.85).to_bits(), Ordering::Relaxed);
            let _ = tx2.send(chunk);
        };
        let err = |e| eprintln!("recorder: {e}");
        let conf: cpal::StreamConfig = cfg.clone().into();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(&conf, move |d: &[f32], _| push(d), err, None),
            cpal::SampleFormat::I16 => {
                let mut tmp = Vec::new();
                dev.build_input_stream(
                    &conf,
                    move |d: &[i16], _| {
                        tmp.clear();
                        tmp.extend(d.iter().map(|s| i16_to_f32(*s)));
                        push(&tmp);
                    },
                    err,
                    None,
                )
            }
            f => return Err(crate::tf!("formato de som não suportado: {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream, tx: Some(tx), writer: Some(writer), frames, level_bits, rate, path: path.to_path_buf() })
    }

    pub fn seconds(&self) -> f32 {
        self.frames.load(Ordering::Relaxed) as f32 / self.rate.max(1) as f32
    }

    /// Peak level 0..1 of the last moments.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    /// Stop and close the file; returns its path.
    pub fn finish(mut self) -> Result<std::path::PathBuf, String> {
        drop(self._stream);
        self.tx.take();
        match self.writer.take().map(|w| w.join()) {
            Some(Ok(Ok(_))) => Ok(self.path.clone()),
            Some(Ok(Err(e))) => Err(e.to_string()),
            _ => Err(tr("a gravação falhou").into()),
        }
    }
}

/// Instruments for the tuner and their open strings as MIDI notes, low to high
/// (OpenSong "String tunings": guitar, drop D, open G, bass, ukulele, cavaquinho, mandolin, banjo).
pub const TUNINGS: [(&str, &[i32]); 10] = [
    ("Cromático", &[]),
    ("Guitarra", &[40, 45, 50, 55, 59, 64]),
    ("Guitarra Drop D", &[38, 45, 50, 55, 59, 64]),
    ("Guitarra Open G", &[38, 43, 50, 55, 59, 62]),
    ("Baixo (4 cordas)", &[28, 33, 38, 43]),
    ("Baixo (5 cordas)", &[23, 28, 33, 38, 43]),
    ("Ukulele", &[67, 60, 64, 69]),
    ("Cavaquinho", &[62, 67, 71, 74]),
    ("Bandolim / violino", &[55, 62, 69, 76]),
    ("Banjo (5 cordas)", &[67, 50, 55, 59, 62]),
];

/// The string nearest to `hz` and how far from it, in cents (+ = sharp).
pub fn nearest_string(hz: f32, reference: f32, strings: &[i32]) -> Option<(usize, f32)> {
    strings
        .iter()
        .enumerate()
        .map(|(i, m)| (i, 1200.0 * (hz / note_hz(*m, reference)).log2()))
        .min_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap_or(std::cmp::Ordering::Equal))
}

/// Frequency of a MIDI note for a given A4 (inverse of `note_info`).
pub fn note_hz(midi: i32, reference: f32) -> f32 {
    reference * 2f32.powf((midi - 69) as f32 / 12.0)
}

struct ToneShared {
    hz_bits: std::sync::atomic::AtomicU32,
    on: AtomicBool,
    gain_bits: std::sync::atomic::AtomicU32,
}

/// Reference-tone generator: a steady tone with 10 ms fade in/out.
pub struct ToneOut {
    _stream: cpal::Stream,
    shared: Arc<ToneShared>,
}

impl ToneOut {
    pub fn open() -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let dev = host.default_output_device().ok_or(tr("sem saída de som"))?;
        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let rate = cfg.sample_rate().0 as f32;
        let channels = cfg.channels().max(1) as usize;
        let shared = Arc::new(ToneShared {
            hz_bits: std::sync::atomic::AtomicU32::new(440f32.to_bits()),
            on: AtomicBool::new(false),
            gain_bits: std::sync::atomic::AtomicU32::new(0.5f32.to_bits()),
        });
        let sh = shared.clone();
        let mut phase = 0.0f32;
        let mut amp = 0.0f32;
        let step = 1.0 / (0.010 * rate);
        let mut write = move |data: &mut [f32]| {
            let hz = f32::from_bits(sh.hz_bits.load(Ordering::Relaxed));
            let target = if sh.on.load(Ordering::Relaxed) { 1.0 } else { 0.0 };
            let (gl, gr) = pan_gains(f32::from_bits(sh.gain_bits.load(Ordering::Relaxed)), 0.0);
            for f in data.chunks_mut(channels) {
                if amp < target {
                    amp = (amp + step).min(1.0);
                } else if amp > target {
                    amp = (amp - step).max(0.0);
                }
                let v = (phase * std::f32::consts::TAU).sin() * 0.8 + (phase * 2.0 * std::f32::consts::TAU).sin() * 0.15;
                phase = (phase + hz / rate).fract();
                let s = v * amp * 0.6;
                for (c, o) in f.iter_mut().enumerate() {
                    *o = (s * if channels == 1 || c % 2 == 0 { gl } else { gr }).clamp(-1.0, 1.0);
                }
            }
        };
        let err = |e| eprintln!("tone: {e}");
        let conf: cpal::StreamConfig = cfg.clone().into();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&conf, move |d: &mut [f32], _| write(d), err, None),
            cpal::SampleFormat::I16 => {
                let mut tmp = Vec::new();
                dev.build_output_stream(
                    &conf,
                    move |d: &mut [i16], _| {
                        tmp.resize(d.len(), 0.0);
                        write(&mut tmp);
                        for (o, v) in d.iter_mut().zip(&tmp) {
                            *o = (v * 32767.0) as i16;
                        }
                    },
                    err,
                    None,
                )
            }
            f => return Err(crate::tf!("formato de som não suportado: {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream, shared })
    }

    pub fn set(&self, on: bool, hz: f32, gain: f32) {
        self.shared.hz_bits.store(hz.to_bits(), Ordering::Relaxed);
        self.shared.gain_bits.store(gain.to_bits(), Ordering::Relaxed);
        self.shared.on.store(on, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / 48_000.0).sin() * 0.5).collect()
    }

    #[test]
    fn tuner_finds_a440_and_low_e() {
        for hz in [440.0f32, 82.41, 196.0, 1000.0] {
            let p = analyze(&tone(hz, TUNER_WINDOW), 48_000.0);
            assert!((p.hz - hz).abs() / hz < 0.005, "{hz} -> {}", p.hz);
            assert!(p.clarity > 0.9);
        }
    }

    #[test]
    fn tuner_silence_and_noise_gate() {
        let p = analyze(&vec![0.001; TUNER_WINDOW], 48_000.0);
        assert_eq!(p.hz, -1.0);
        assert_eq!(p.clarity, 0.0);
    }

    #[test]
    fn notes_and_cents() {
        assert_eq!(note_info(440.0, 440.0, false), NoteInfo { name: "A", octave: 4, cents: 0 });
        assert_eq!(note_info(261.63, 440.0, false).name, "C");
        assert_eq!(note_info(261.63, 440.0, false).octave, 4);
        assert_eq!(note_info(466.16, 440.0, true).name, "Bb");
        assert_eq!(note_info(446.0, 440.0, false).cents, 23);
        assert_eq!(note_info(452.0, 440.0, false).cents, 47);
    }

    #[test]
    fn smoother_median_and_hold() {
        let mut s = TunerSmoother::default();
        for hz in [100.0, 300.0, 110.0] {
            s.push(Pitch { hz, clarity: 0.9, rms: 0.1 });
        }
        assert_eq!(s.shown.unwrap().0, 110.0);
        for _ in 0..5 {
            s.push(Pitch::NONE);
        }
        assert!(s.shown.is_some());
        s.push(Pitch::NONE);
        assert!(s.shown.is_none());
    }

    #[test]
    fn note_frequencies() {
        assert!((note_hz(69, 440.0) - 440.0).abs() < 1e-3);
        assert!((note_hz(60, 440.0) - 261.626).abs() < 1e-2);
        assert_eq!(note_info(note_hz(64, 442.0), 442.0, false), NoteInfo { name: "E", octave: 4, cents: 0 });
    }

    #[test]
    fn mixer_pan_law() {
        assert_eq!(pan_gains(1.0, 0.0), (1.0, 1.0));
        assert_eq!(pan_gains(2.0, -1.0), (2.0, 0.0));
        assert_eq!(pan_gains(9.0, 0.5), (2.0, 4.0));
        assert_eq!(pan_gains(-1.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn wav_header_reads_back() {
        let dir = std::env::temp_dir().join(format!("palco-wavhdr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        let mut bytes = wav_header(44_100, 4410).to_vec();
        bytes.extend((0..4410).flat_map(|i| (((i as f32 * 0.06).sin() * 9000.0) as i16).to_le_bytes()));
        std::fs::write(&p, bytes).unwrap();
        let (_src, total) = crate::player::open_source(&p, 48_000).unwrap();
        assert!((total - 0.1).abs() < 0.01, "{total}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn metronome_sounds_are_short_and_loud() {
        for k in 0..METRO_SOUNDS.len() {
            for acc in [true, false] {
                let s = metro_sound_pcm(k, acc);
                assert!(!s.is_empty() && s.len() <= 44_100 / 3, "{k}");
                assert!(s.iter().map(|v| v.unsigned_abs()).max().unwrap() > 5000, "{k} audible");
            }
        }
    }

    #[test]
    fn tuner_picks_the_nearest_string() {
        let g = TUNINGS[1].1;
        // a slightly flat low E string
        let (i, c) = nearest_string(81.5, 440.0, g).unwrap();
        assert_eq!(i, 0);
        assert!(c < -5.0 && c > -20.0, "{c}");
        // drop D: 73.4 Hz is the 6th string tuned to D
        assert_eq!(nearest_string(73.42, 440.0, TUNINGS[2].1).unwrap().0, 0);
        // cavaquinho top string D5
        assert_eq!(nearest_string(587.3, 440.0, TUNINGS[7].1).unwrap().0, 3);
        assert!(nearest_string(100.0, 440.0, TUNINGS[0].1).is_none());
    }

    #[test]
    fn resampler_doubles_rate() {
        let mut out = Vec::new();
        Resampler::new(24_000, 48_000).push(&[16384, 16384], &mut out);
        assert_eq!(out.len(), 4);
        assert!((out[1] - 0.25).abs() < 1e-6);
        assert!((out[3] - 0.5).abs() < 1e-6);
    }
}
