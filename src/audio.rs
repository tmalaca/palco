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

/// What to do when a stream fails: note in `lost` that its device went away.
pub(crate) fn on_error(who: &'static str, lost: &Arc<AtomicBool>) -> impl FnMut(cpal::StreamError) + Send + 'static {
    let lost = lost.clone();
    move |e| {
        eprintln!("{who}: {e}");
        if matches!(e, cpal::StreamError::DeviceNotAvailable) {
            lost.store(true, Ordering::Relaxed);
        }
    }
}

/// Seconds after which a microphone that gave nothing but zeros is taken for one that the
/// system does not let Palco hear (macOS does that instead of refusing).
const DEAF_S: f32 = 2.0;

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
    /// It goes on counting without being heard.
    pub muted: bool,
}

/// The metronome's clicks, one sample after the other (no device needed).
pub struct Click {
    sounds: Vec<(Vec<f32>, Vec<f32>)>,
    rate: u32,
    channels: usize,
    /// beats since the first one
    beats: f64,
    /// the next beat to sound
    next: u64,
    epoch: u64,
    playing: Option<(bool, usize)>,
}

impl Click {
    pub fn new(rate: u32, channels: usize) -> Self {
        // The click goes through the same int16 → float → resample path as pushMetronome.
        let sounds = (0..METRO_SOUNDS.len())
            .map(|k| {
                let mut accent = Vec::new();
                Resampler::new(44_100, rate).push(&metro_sound_pcm(k, true), &mut accent);
                let mut normal = Vec::new();
                Resampler::new(44_100, rate).push(&metro_sound_pcm(k, false), &mut normal);
                (accent, normal)
            })
            .collect();
        Self { sounds, rate, channels, beats: 0.0, next: 0, epoch: u64::MAX, playing: None }
    }

    /// Fill a buffer; returns the beats played before it. A new tempo counts from where
    /// the beat is, as the flash does.
    pub fn fill(&mut self, data: &mut [f32], p: &MetroParams) -> f64 {
        let channels = self.channels;
        let (accent, normal) = &self.sounds[p.sound.min(self.sounds.len() - 1)];
        if p.epoch != self.epoch {
            self.epoch = p.epoch;
            self.beats = 0.0;
            self.next = 0;
        }
        let before = self.beats;
        let (gl, gr) = pan_gains(p.gain, p.pan);
        let step = p.bpm.clamp(1.0, 1000.0) as f64 / 60.0 / self.rate as f64;
        for f in data.chunks_mut(channels) {
            if p.running {
                // (half a sample early rather than late: the sum of steps is not exact)
                if self.beats + step * 0.5 >= self.next as f64 {
                    self.playing = (!p.muted).then_some((self.next.is_multiple_of(p.beats_per_bar.max(1) as u64), 0));
                    self.next += 1;
                }
                self.beats += step;
            }
            let mut s = 0.0;
            if let Some((acc, pos)) = self.playing.as_mut() {
                let buf = if *acc { accent } else { normal };
                if *pos < buf.len() {
                    s = buf[*pos];
                    *pos += 1;
                } else {
                    self.playing = None;
                }
            }
            for (c, out) in f.iter_mut().enumerate() {
                let g = if channels == 1 { (gl + gr) * 0.5 } else if c % 2 == 0 { gl } else { gr };
                *out = (s * g).clamp(-1.0, 1.0);
            }
        }
        before
    }
}

/// How long after the callback its first sample is heard. The two times may come from
/// different clocks (on Android one counts from the opening of the stream and the other from
/// the start of the tablet): then it is the buffer's own length, what plays before it.
fn until_heard(t: &cpal::OutputStreamTimestamp, buffer: Duration) -> Duration {
    t.playback.duration_since(&t.callback).filter(|w| *w < Duration::from_secs(1)).unwrap_or(buffer)
}

struct MetroShared {
    params: Mutex<MetroParams>,
    /// start of the bar count, beats and when they are heard
    heard: Mutex<Option<(u64, f64, std::time::Instant)>>,
}

impl MetroShared {
    /// From the sound card's callback, which never waits: the next buffer says it again.
    fn note(&self, epoch: u64, beats: f64, at: std::time::Instant) {
        if let Ok(mut h) = self.heard.try_lock() {
            *h = Some((epoch, beats, at));
        }
    }
}

/// The metronome's sound output.
pub struct MetronomeOut {
    _stream: Option<cpal::Stream>,
    shared: Arc<MetroShared>,
    lost: Arc<AtomicBool>,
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
            params: Mutex::new(MetroParams { running: false, bpm: 96.0, beats_per_bar: 4, gain: 1.0, pan: 0.0, epoch: 0, sound: 0, muted: false }),
            heard: Mutex::new(None),
        });
        let sh = shared.clone();
        let mut click = Click::new(rate, channels);
        let mut write = move |data: &mut [f32], at: &cpal::OutputCallbackInfo| {
            if let Ok(p) = sh.params.lock().map(|g| *g) {
                let beats = click.fill(data, &p);
                let buffer = Duration::from_secs_f64((data.len() / channels) as f64 / rate.max(1) as f64);
                sh.note(p.epoch, beats, std::time::Instant::now() + until_heard(&at.timestamp(), buffer));
            }
        };
        let lost = Arc::new(AtomicBool::new(false));
        let err = on_error("audio", &lost);
        let conf: cpal::StreamConfig = cfg.clone().into();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&conf, move |d: &mut [f32], at: &cpal::OutputCallbackInfo| write(d, at), err, None),
            cpal::SampleFormat::I16 => {
                let mut tmp = Vec::new();
                dev.build_output_stream(
                    &conf,
                    move |d: &mut [i16], at: &cpal::OutputCallbackInfo| {
                        tmp.resize(d.len(), 0.0);
                        write(&mut tmp, at);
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
        Ok(Self { _stream: Some(stream), shared, lost })
    }

    /// Without a sound card, which has played so many beats of the count `epoch`.
    #[cfg(test)]
    pub(crate) fn silent(epoch: u64, beats: f64, lost: bool) -> Self {
        let params = MetroParams { running: true, bpm: 96.0, beats_per_bar: 4, gain: 1.0, pan: 0.0, epoch, sound: 0, muted: false };
        let shared = MetroShared { params: Mutex::new(params), heard: Mutex::new(Some((epoch, beats, std::time::Instant::now()))) };
        Self { _stream: None, shared: Arc::new(shared), lost: Arc::new(lost.into()) }
    }

    /// The sound output went away.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// Beats heard until now, for the count `epoch` (none yet: None).
    pub fn beats(&self, epoch: u64, bpm: f32) -> Option<f64> {
        let (e, beats, at) = (*self.shared.heard.lock().ok()?)?;
        let now = std::time::Instant::now();
        let since = now.saturating_duration_since(at).as_secs_f64() - at.saturating_duration_since(now).as_secs_f64();
        (e == epoch).then_some(beats + since * bpm as f64 / 60.0)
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
    /// something other than zeros came in
    alive: AtomicBool,
}

/// What the microphone hears, made mono, on its way to the analysis. Its window is made for
/// 48 kHz: from a faster microphone every few samples become one, or low strings do not fit.
struct Ear {
    sh: Arc<TunerShared>,
    channels: usize,
    rate: u32,
    every: usize,
    sum: f32,
    count: usize,
}

impl Ear {
    fn new(sh: Arc<TunerShared>, rate: u32, channels: usize) -> Self {
        Self { sh, channels, rate, every: (rate / 44_100).max(1) as usize, sum: 0.0, count: 0 }
    }

    /// Samples a second that reach the analysis.
    fn rate(&self) -> f32 {
        self.rate as f32 / self.every as f32
    }

    fn hear(&mut self, data: &[f32]) {
        if data.iter().any(|v| *v != 0.0) {
            self.sh.alive.store(true, Ordering::Relaxed);
        }
        if let Ok(mut g) = self.sh.ring.lock() {
            let (ring, w) = &mut *g;
            for f in data.chunks(self.channels) {
                self.sum += f.iter().sum::<f32>() / f.len() as f32;
                self.count += 1;
                if self.count == self.every {
                    ring[*w & (TUNER_RING - 1)] = self.sum / self.every as f32;
                    *w = w.wrapping_add(1);
                    self.sum = 0.0;
                    self.count = 0;
                }
            }
        }
    }
}

/// Microphone + analysis thread.
pub struct TunerIn {
    _stream: Option<cpal::Stream>,
    shared: Arc<TunerShared>,
    lost: Arc<AtomicBool>,
    since: std::time::Instant,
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
        let mut ear = Ear::new(shared.clone(), rate, channels);
        let rate = ear.rate();
        let mut push = move |data: &[f32]| ear.hear(data);
        let lost = Arc::new(AtomicBool::new(false));
        let err = on_error("tuner", &lost);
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
        Self::spawn_analysis(shared.clone(), rate);
        Ok(Self { _stream: Some(stream), shared, lost, since: std::time::Instant::now() })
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
        shared.alive.store(true, Ordering::Relaxed);
        Self { _stream: None, shared, lost: Default::default(), since: std::time::Instant::now() }
    }

    fn shared() -> Arc<TunerShared> {
        Arc::new(TunerShared { ring: Mutex::new((vec![0.0; TUNER_RING], 0)), latest: Mutex::new(Pitch::NONE), stop: AtomicBool::new(false), alive: AtomicBool::new(false) })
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

    /// The microphone went away.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// Nothing at all comes from the microphone, not even noise: the system does not allow it.
    pub fn deaf(&self) -> bool {
        self.since.elapsed().as_secs_f32() > DEAF_S && !self.shared.alive.load(Ordering::Relaxed)
    }

    /// A microphone that goes away, or that gives nothing.
    #[cfg(test)]
    pub(crate) fn broken(lost: bool) -> Self {
        let since = std::time::Instant::now().checked_sub(Duration::from_secs(10)).unwrap();
        Self { _stream: None, shared: Self::shared(), lost: Arc::new(lost.into()), since }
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

/// Write what arrives after the header, then the header again with the real length. When the
/// disk fails, what was written until then is still made a good file: returns its samples
/// and the problem.
fn write_wav(rx: std::sync::mpsc::Receiver<Vec<i16>>, file: &mut (impl std::io::Write + std::io::Seek), rate: u32) -> (u32, std::io::Result<()>) {
    use std::io::SeekFrom;
    let mut n: u32 = 0;
    let mut body = Ok(());
    for chunk in rx {
        let bytes: Vec<u8> = chunk.iter().flat_map(|v| v.to_le_bytes()).collect();
        body = file.write_all(&bytes);
        if body.is_err() {
            break;
        }
        n = n.saturating_add(chunk.len() as u32).min((u32::MAX - 36) / 2);
    }
    let head = file.seek(SeekFrom::Start(0)).and_then(|_| file.write_all(&wav_header(rate, n))).and_then(|_| file.flush());
    (n, body.and(head))
}

/// Records the microphone straight to a WAV file (OpenSong "Audio recorder").
pub struct Recorder {
    _stream: Option<cpal::Stream>,
    tx: Option<std::sync::mpsc::Sender<Vec<i16>>>,
    writer: Option<std::thread::JoinHandle<(u32, std::io::Result<()>)>>,
    frames: Arc<std::sync::atomic::AtomicU64>,
    level_bits: Arc<std::sync::atomic::AtomicU32>,
    lost: Arc<AtomicBool>,
    /// something other than zeros was recorded
    alive: Arc<AtomicBool>,
    pub rate: u32,
    pub path: std::path::PathBuf,
}

/// The file of a recording that did not begin: it goes when this does.
struct Begun<'a>(Option<&'a std::path::Path>);

impl Drop for Begun<'_> {
    fn drop(&mut self) {
        if let Some(p) = self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl Recorder {
    pub fn start(path: &std::path::Path) -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use std::io::Write;
        let host = cpal::default_host();
        let dev = host.default_input_device().ok_or(tr("sem microfone"))?;
        let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels().max(1) as usize;
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut file = std::fs::File::create_new(path).map_err(|e| e.to_string())?;
        let mut begun = Begun(Some(path));
        file.write_all(&wav_header(rate, 0)).map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<i16>>();
        let writer = std::thread::spawn(move || write_wav(rx, &mut file, rate));
        let frames = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let level_bits = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let alive = Arc::new(AtomicBool::new(false));
        let (f2, l2, tx2, a2) = (frames.clone(), level_bits.clone(), tx.clone(), alive.clone());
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
            if peak > 0.0 {
                a2.store(true, Ordering::Relaxed);
            }
            let _ = tx2.send(chunk); // (a writer that stopped is seen by `failed`)
        };
        let lost = Arc::new(AtomicBool::new(false));
        let err = on_error("recorder", &lost);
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
        begun.0 = None;
        Ok(Self { _stream: Some(stream), tx: Some(tx), writer: Some(writer), frames, level_bits, lost, alive, rate, path: path.to_path_buf() })
    }

    /// Without a microphone: it has heard `sound`.
    #[cfg(test)]
    pub(crate) fn fed(path: &std::path::Path, rate: u32, sound: Vec<i16>, lost: bool) -> Self {
        use std::io::Write;
        let mut file = std::fs::File::create(path).unwrap();
        file.write_all(&wav_header(rate, 0)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (frames, alive) = (Arc::new((sound.len() as u64).into()), Arc::new(sound.iter().any(|v| *v != 0).into()));
        tx.send(sound).unwrap();
        let writer = Some(std::thread::spawn(move || write_wav(rx, &mut file, rate)));
        Self { _stream: None, tx: Some(tx), writer, frames, level_bits: Default::default(), lost: Arc::new(lost.into()), alive, rate, path: path.to_path_buf() }
    }

    pub fn seconds(&self) -> f32 {
        self.frames.load(Ordering::Relaxed) as f32 / self.rate.max(1) as f32
    }

    /// Peak level 0..1 of the last moments.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    /// It cannot go on: the disk is full or the microphone went away.
    pub fn failed(&self) -> bool {
        self.lost.load(Ordering::Relaxed) || self.writer.as_ref().is_some_and(|w| w.is_finished())
    }

    /// Nothing at all comes from the microphone: the system does not allow it.
    pub fn deaf(&self) -> bool {
        self.seconds() > DEAF_S && !self.alive.load(Ordering::Relaxed)
    }

    /// Stop and close the file; returns its path, and what went wrong if it is not whole.
    pub fn finish(mut self) -> Result<(std::path::PathBuf, Option<String>), String> {
        drop(self._stream);
        self.tx.take();
        let lost = self.lost.load(Ordering::Relaxed).then(|| tr("sem microfone").to_string());
        let wrote = self.writer.take().map(|w| w.join());
        // nothing was heard: no file stays
        let _empty = Begun(matches!(wrote, Some(Ok((0, _)))).then_some(self.path.as_path()));
        match wrote {
            Some(Ok((n, r))) if n > 0 => Ok((self.path.clone(), r.err().map(|e| e.to_string()).or(lost))),
            Some(Ok((_, Err(e)))) => Err(e.to_string()),
            _ => Err(lost.unwrap_or_else(|| tr("a gravação falhou").into())),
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

/// The reference tone, one sample after the other (no device needed).
pub struct Tone {
    rate: f32,
    channels: usize,
    phase: f32,
    amp: f32,
}

impl Tone {
    pub fn new(rate: f32, channels: usize) -> Self {
        Self { rate, channels, phase: 0.0, amp: 0.0 }
    }

    pub fn fill(&mut self, data: &mut [f32], on: bool, hz: f32, gain: f32) {
        let step = 1.0 / (0.010 * self.rate);
        let target = if on { 1.0 } else { 0.0 };
        let (gl, gr) = pan_gains(gain, 0.0);
        for f in data.chunks_mut(self.channels) {
            if self.amp < target {
                self.amp = (self.amp + step).min(1.0);
            } else if self.amp > target {
                self.amp = (self.amp - step).max(0.0);
            }
            let v = (self.phase * std::f32::consts::TAU).sin() * 0.8 + (self.phase * 2.0 * std::f32::consts::TAU).sin() * 0.15;
            self.phase = (self.phase + hz / self.rate).fract();
            let s = v * self.amp * 0.6;
            for (c, o) in f.iter_mut().enumerate() {
                *o = (s * if self.channels == 1 || c % 2 == 0 { gl } else { gr }).clamp(-1.0, 1.0);
            }
        }
    }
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
    lost: Arc<AtomicBool>,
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
        let mut tone = Tone::new(rate, channels);
        let mut write = move |data: &mut [f32]| {
            let get = |b: &std::sync::atomic::AtomicU32| f32::from_bits(b.load(Ordering::Relaxed));
            tone.fill(data, sh.on.load(Ordering::Relaxed), get(&sh.hz_bits), get(&sh.gain_bits));
        };
        let lost = Arc::new(AtomicBool::new(false));
        let err = on_error("tone", &lost);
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
        Ok(Self { _stream: stream, shared, lost })
    }

    /// The sound output went away.
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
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

    const PLAIN: MetroParams = MetroParams { running: true, bpm: 100.0, beats_per_bar: 4, gain: 1.0, pan: 0.0, epoch: 1, sound: 0, muted: false };

    /// The left side of what the metronome plays, asked for in buffers of 441 frames.
    /// `change` may touch the settings before each.
    fn play(rate: u32, secs: f32, mut p: MetroParams, mut change: impl FnMut(f32, &mut MetroParams)) -> Vec<f32> {
        let mut c = Click::new(rate, 2);
        let mut buf = vec![0.0; 2 * 441];
        let mut out = Vec::new();
        while out.len() < (secs * rate as f32) as usize {
            change(out.len() as f32 / rate as f32, &mut p);
            c.fill(&mut buf, &p);
            out.extend(buf.chunks(2).map(|f| f[0]));
        }
        out
    }

    /// Where each click starts, in seconds, and how loud its pitch says it is the first beat.
    fn clicks(x: &[f32], rate: u32) -> Vec<f64> {
        let mut last = usize::MAX;
        let mut at = Vec::new();
        for (i, v) in x.iter().enumerate() {
            if v.abs() > 0.02 {
                if last == usize::MAX || i - last > rate as usize / 100 {
                    at.push(i as f64 / rate as f64);
                }
                last = i;
            }
        }
        at
    }

    #[test]
    fn clicks_keep_time_for_ten_minutes() {
        for rate in [44_100u32, 48_000] {
            for bpm in [40.0f32, 97.0, 133.0, 199.0] {
                let t = clicks(&play(rate, 600.0, MetroParams { bpm, ..PLAIN }, |_, _| {}), rate);
                let n = t.len() - 1;
                let late = t[n] - t[0] - n as f64 * 60.0 / bpm as f64;
                assert!(late.abs() < 0.0005, "{rate} Hz, {bpm} BPM: {:.1} ms off", late * 1000.0);
            }
        }
    }

    #[test]
    fn the_first_beat_is_accented_in_every_time() {
        for beats in [2u32, 3, 4, 5, 6, 7, 9, 12] {
            let x = play(48_000, 60.0 / 200.0 * beats as f32 * 3.0, MetroParams { bpm: 200.0, beats_per_bar: beats, ..PLAIN }, |_, _| {});
            for (i, t) in clicks(&x, 48_000).into_iter().enumerate() {
                let at = (t * 48_000.0) as usize;
                if at + 960 > x.len() {
                    break; // only its beginning was played
                }
                let ups = x[at..(at + 960).min(x.len())].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
                // 20 ms: 35 waves of the accent, 23 of the others
                assert_eq!(ups > 29, i % beats as usize == 0, "{beats} beats, click {i}: {ups}");
            }
        }
    }

    #[test]
    fn the_sound_switched_back_on_comes_in_on_the_beat() {
        // 100 BPM: a beat each 0.6 s; off from 1 s to 4.3 s
        let x = play(48_000, 7.0, PLAIN, |t, p| p.muted = (1.0..4.3).contains(&t));
        let t = clicks(&x, 48_000);
        for t in &t {
            let off = (t / 0.6 - (t / 0.6).round()) * 600.0;
            assert!(off.abs() < 2.0, "a click at {t:.3} s: {t:?}");
        }
    }

    #[test]
    fn a_new_tempo_goes_on_from_the_beat_it_is_in() {
        // half way between two beats at 60 BPM, then 120: the next one comes 0.25 s later
        let t = clicks(&play(44_100, 5.0, MetroParams { bpm: 60.0, ..PLAIN }, |t, p| p.bpm = if t < 2.5 { 60.0 } else { 120.0 }), 44_100);
        for (got, want) in t.iter().zip([0.0, 1.0, 2.0, 2.75, 3.25, 3.75]) {
            assert!((got - want).abs() < 0.01, "{t:?}");
        }
    }

    #[test]
    fn two_clocks_that_do_not_agree_do_not_hold_the_lamps() {
        let at = |callback: (i64, u32), playback: (i64, u32)| cpal::OutputStreamTimestamp {
            callback: cpal::StreamInstant::new(callback.0, callback.1),
            playback: cpal::StreamInstant::new(playback.0, playback.1),
        };
        let buffer = Duration::from_millis(10);
        // the same clock
        assert_eq!(until_heard(&at((50, 0), (50, 30_000_000)), buffer), Duration::from_millis(30));
        assert_eq!(until_heard(&at((50, 0), (50, 0)), buffer), Duration::ZERO);
        // Android: 2 s since the stream was opened, 3 days since the tablet was
        assert_eq!(until_heard(&at((2, 0), (259_200, 5)), buffer), buffer);
        // no time given, or already past
        assert_eq!(until_heard(&at((2, 0), (0, 0)), buffer), buffer);
    }

    #[test]
    fn the_sound_card_does_not_wait_for_the_screen() {
        let out = MetronomeOut::silent(1, 2.0, false);
        let reading = out.shared.heard.lock().unwrap();
        let sh = out.shared.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            sh.note(1, 3.0, std::time::Instant::now());
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok(), "the callback waits");
        drop(reading);
    }

    /// A disk with room for so many bytes.
    struct SmallDisk(std::io::Cursor<Vec<u8>>, usize);

    impl std::io::Write for SmallDisk {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.0.position() as usize + b.len() > self.1 {
                return Err(std::io::Error::other("disk full"));
            }
            self.0.write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl std::io::Seek for SmallDisk {
        fn seek(&mut self, p: std::io::SeekFrom) -> std::io::Result<u64> {
            self.0.seek(p)
        }
    }

    #[test]
    fn a_full_disk_keeps_what_was_recorded() {
        use std::io::Write;
        let mut disk = SmallDisk(Default::default(), 10_044);
        disk.write_all(&wav_header(48_000, 0)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        for _ in 0..20 {
            tx.send(vec![1000i16; 500]).unwrap();
        }
        drop(tx);
        let (n, r) = write_wav(rx, &mut disk, 48_000);
        assert_eq!(n, 5000);
        assert!(r.is_err());
        assert_eq!(disk.0.get_ref()[..44], wav_header(48_000, 5000));
        assert_eq!(disk.0.get_ref().len(), 10_044);
    }

    #[test]
    fn no_metronome_sound_clips_or_ends_in_a_click() {
        for rate in [44_100u32, 48_000] {
            for (sound, name) in METRO_SOUNDS.iter().enumerate() {
                let x = play(rate, 3.0, MetroParams { sound, ..PLAIN }, |_, _| {});
                assert!(x.iter().all(|v| v.abs() < 1.0), "{sound}");
                // (the digital one is a square wave: it is all steps)
                for accent in [true, false].into_iter().filter(|_| sound != 4) {
                    let end = metro_sound_pcm(sound, accent).last().unwrap().unsigned_abs();
                    assert!(end < 700, "{} ends at {end}", name);
                }
            }
        }
    }

    #[test]
    fn the_tone_has_its_pitch_and_no_click() {
        for rate in [44_100.0f32, 48_000.0] {
            for midi in [28, 45, 69, 88] {
                let hz = note_hz(midi, 440.0);
                let mut t = Tone::new(rate, 1);
                let mut x = vec![0.0; rate as usize];
                t.fill(&mut x, true, hz, 1.0);
                let mut end = vec![0.0; 2048];
                t.fill(&mut end, false, hz, 1.0);
                let p = analyze(&x[4800..4800 + TUNER_WINDOW], rate);
                let cents = 1200.0 * (p.hz / hz).log2();
                assert!(cents.abs() < 1.0, "{hz}: {cents}");
                x.extend(&end);
                let jump = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
                assert!(jump < 1.2 * std::f32::consts::TAU * hz / rate * 0.6 && x.iter().all(|v| v.abs() < 1.0), "{hz}: {jump}");
                assert_eq!(end[2047], 0.0);
            }
        }
    }

    /// A string: harmonics, stronger than the note itself, and some noise.
    fn string(hz: f32, rate: f32, n: usize, noise: f32) -> Vec<f32> {
        let mut seed = 1u32;
        (0..n)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let t = i as f64 / rate as f64;
                let v: f64 = [0.15, 1.0, 0.7, 0.5, 0.2].iter().enumerate().map(|(k, a)| a * (std::f64::consts::TAU * hz as f64 * (k + 1) as f64 * t + k as f64).sin()).sum();
                v as f32 * 0.2 + (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * noise
            })
            .collect()
    }

    #[test]
    fn the_tuner_is_right_from_e1_to_e6_at_every_microphone_rate() {
        for rate in [44_100u32, 48_000, 88_200, 96_000, 192_000] {
            for midi in 28..=88 {
                // 7 cents sharp
                let hz = note_hz(midi, 440.0) * 2f32.powf(7.0 / 1200.0);
                let sh = TunerIn::shared();
                let mut ear = Ear::new(sh.clone(), rate, 1);
                ear.hear(&string(hz, rate as f32, rate as usize / 5, 0.01));
                let p = analyze(&TunerIn::window(&sh), ear.rate());
                let cents = 1200.0 * (p.hz.max(1.0) / hz).log2();
                assert!(cents.abs() < 2.0, "{rate} Hz, note {midi}: {cents} cents");
            }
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
