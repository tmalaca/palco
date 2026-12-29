//! Studio: from a recording to a chord chart (the computer's "Estúdio IA").
//!
//! This file is the signal side, plain Rust that runs anywhere: tempo and
//! beats, chords and key, where the singing is, the song's parts with a guess
//! at the chorus, and the chart text with the chords over the words. The
//! voice separation and the speech-to-text models live in `studio_engine`
//! (computer only); they hand over the vocal level and the timed words.

// signal processing: indices are the frames and bins themselves
#![allow(clippy::needless_range_loop, clippy::collapsible_if, clippy::let_and_return, clippy::manual_contains, clippy::double_ended_iterator_last)]

use rustfft::num_complex::Complex32;
use rustfft::FftPlanner;
use serde::{Deserialize, Serialize};

/// A sung word and when it starts and ends (seconds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    pub start: f32,
    pub end: f32,
    /// from lyrics the person gave: 1 starts a line, 2 starts a stanza
    #[serde(default, skip_serializing_if = "is_zero")]
    pub brk: u8,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

/// A chord and the time it lasts.
#[derive(Clone, Debug, PartialEq)]
pub struct ChordSpan {
    pub start: f32,
    pub end: f32,
    /// root 0–11 from C, minor
    pub root: usize,
    pub minor: bool,
}

/// The kinds of parts a song is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Part {
    Intro,
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Solo,
    Instrumental,
    Outro,
    /// a part the person named (`Analysis::part_names`, by number)
    Custom(u8),
}

impl Part {
    pub const ALL: [Part; 8] = [Part::Intro, Part::Verse, Part::PreChorus, Part::Chorus, Part::Bridge, Part::Solo, Part::Instrumental, Part::Outro];

    /// Name (a Portuguese key for the translation table).
    pub fn name(self) -> &'static str {
        match self {
            Part::Intro => "Intro",
            Part::Verse => "Verso",
            Part::PreChorus => "Pré-Refrão",
            Part::Chorus => "Refrão",
            Part::Bridge => "Ponte",
            Part::Solo => "Solo",
            Part::Instrumental => "Instrumental",
            Part::Outro => "Final",
            Part::Custom(_) => "Outra parte",
        }
    }

    /// The name shown: a named part's own name, else `tr_name` of the usual one.
    pub fn title(self, names: &[String], tr_name: impl Fn(&'static str) -> String) -> String {
        match self {
            Part::Custom(i) => names.get(i as usize).cloned().unwrap_or_else(|| tr_name(self.name())),
            _ => tr_name(self.name()),
        }
    }

    /// Parts that come back several times are numbered ("Verso 2").
    pub fn numbered(self) -> bool {
        matches!(self, Part::Verse)
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Part::Intro => [0x8E, 0x9A, 0xA8],
            Part::Verse => [0x4F, 0x8F, 0xE0],
            Part::PreChorus => [0x9B, 0x6F, 0xD9],
            Part::Chorus => [0xF0, 0x8A, 0x24],
            Part::Bridge => [0x3F, 0xB8, 0x8C],
            Part::Solo => [0xE0, 0x4F, 0x6A],
            Part::Instrumental => [0xB8, 0xA0, 0x48],
            Part::Outro => [0x6C, 0x76, 0x82],
            Part::Custom(i) => [[0x2F, 0xB5, 0xC8], [0xD9, 0x5F, 0xB0], [0x8F, 0xC0, 0x3A], [0xE8, 0x6A, 0x3C], [0x5A, 0x6F, 0xD8], [0xC9, 0x9A, 0x6B]][i as usize % 6],
        }
    }
}

/// A stretch of the song and what part it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub start: f32,
    pub end: f32,
    pub part: Part,
}

/// Everything found in a recording.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub duration: f32,
    pub tempo: f32,
    pub beats: Vec<f32>,
    /// beats in a bar (3 or 4) and the first downbeat's index in `beats`
    pub meter: usize,
    pub downbeat: usize,
    /// key root 0–11 from C, minor
    pub key: (usize, bool),
    pub chords: Vec<ChordSpan>,
    pub words: Vec<Word>,
    pub sections: Vec<Section>,
    /// sections that are the chorus by the words repeating (the guess to confirm)
    pub chorus_found: bool,
    /// loudness of the mix and of the voice, one value per `PEAK_DT`, 0..1
    pub peaks: Vec<f32>,
    pub voice: Vec<f32>,
    /// pitch-class energy of the band per beat, and where each of those beats starts
    pub chroma: Vec<[f32; 12]>,
    pub chroma_t: Vec<f32>,
    /// where sung syllables start in the voice: (time, strength)
    pub onsets: Vec<(f32, f32)>,
    /// names of the parts the person added (`Part::Custom`)
    pub part_names: Vec<String>,
}

/// Time step of `peaks` and `voice`.
pub const PEAK_DT: f32 = 0.05;

const SHARPS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
const FLATS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

/// Keys written with flats (F, Bb, Eb, Ab, Db and their relative minors).
fn flat_key(key: (usize, bool)) -> bool {
    let major = if key.1 { (key.0 + 3) % 12 } else { key.0 };
    matches!(major, 5 | 10 | 3 | 8 | 1 | 6)
}

pub fn note_name(root: usize, key: (usize, bool)) -> &'static str {
    let major = if key.1 { (key.0 + 3) % 12 } else { key.0 };
    if flat_key(key) {
        FLATS[root % 12]
    } else if matches!((major, root % 12), (4 | 11, 3) | (11, 10)) {
        // notes of the scales of E and B themselves, not borrowed ones
        ["D#", "A#"][(root % 12) / 10]
    } else {
        SHARPS[root % 12]
    }
}

pub fn chord_name(c: &ChordSpan, key: (usize, bool)) -> String {
    format!("{}{}", note_name(c.root, key), if c.minor { "m" } else { "" })
}

pub fn key_name(key: (usize, bool)) -> String {
    format!("{}{}", note_name(key.0, key), if key.1 { "m" } else { "" })
}

/// Moves the detected key and every chord by `semitones`, so the chart keeps
/// the same chords heard in another key.
pub fn transpose(a: &mut Analysis, semitones: i32) {
    let s = semitones.rem_euclid(12) as usize;
    a.key.0 = (a.key.0 + s) % 12;
    for c in &mut a.chords {
        c.root = (c.root + s) % 12;
    }
}

/// Changes the key to its relative major/minor, keeping the sounding chords.
pub fn relative_key(a: &mut Analysis) {
    a.key = if a.key.1 { ((a.key.0 + 3) % 12, false) } else { ((a.key.0 + 9) % 12, true) };
}

/// One BPM slower or faster, counted from the tempo on screen.
pub fn nudge_tempo(a: &mut Analysis, delta: f32) {
    if a.tempo <= 0.0 {
        return;
    }
    a.tempo = (a.tempo.round() + delta).clamp(20.0, 400.0);
}

/// Twice the tempo heard: the beats in between are kept too, so parts still
/// snap to the beat, and the first downbeat stays where it was.
pub fn double_tempo(a: &mut Analysis) {
    if a.tempo <= 0.0 {
        return;
    }
    let step = 60.0 / a.tempo;
    a.tempo = (a.tempo.round() * 2.0).clamp(20.0, 400.0);
    let old = std::mem::take(&mut a.beats);
    if old.is_empty() {
        a.downbeat = 0;
        return;
    }
    let mut out = Vec::with_capacity(old.len() * 2);
    for (i, &b) in old.iter().enumerate() {
        out.push(b);
        let next = old.get(i + 1).copied().unwrap_or(b + step);
        let mid = (b + next) / 2.0;
        if mid > b + 0.001 && mid < next && (a.duration <= 0.0 || mid <= a.duration) {
            out.push(mid);
        }
    }
    a.beats = out;
    a.downbeat = (a.downbeat.min(old.len().saturating_sub(1)) * 2).min(a.beats.len().saturating_sub(1));
}

/// Half the tempo heard: every other beat is kept.
pub fn halve_tempo(a: &mut Analysis) {
    if a.tempo <= 0.0 {
        return;
    }
    a.tempo = (a.tempo.round() / 2.0).clamp(20.0, 400.0);
    let old = std::mem::take(&mut a.beats);
    let last = old.len().saturating_sub(1);
    a.beats = old.into_iter().step_by(2).collect();
    a.downbeat = (a.downbeat.min(last) / 2).min(a.beats.len().saturating_sub(1));
}

/// Changes the time signature (beats in a bar, of a quarter note).
pub fn set_meter(a: &mut Analysis, meter: usize) {
    if meter > 0 {
        a.meter = meter;
    }
}

// ------------------------------------------------------------ signal basics

/// Mono at another rate: a windowed-sinc low-pass taken only at the output points.
pub fn resample_mono(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if x.is_empty() || from == 0 || to == 0 {
        return Vec::new();
    }
    if from == to {
        return x.to_vec();
    }
    let fc = 0.45 * to.min(from) as f32 / from as f32;
    let half = 24isize;
    let taps: Vec<f32> = (-half..=half)
        .map(|m| {
            let m = m as f32;
            let s = if m == 0.0 { 2.0 * fc } else { (2.0 * std::f32::consts::PI * fc * m).sin() / (std::f32::consts::PI * m) };
            let w = 0.54 + 0.46 * (std::f32::consts::PI * m / (half as f32 + 1.0)).cos();
            s * w
        })
        .collect();
    let step = from as f64 / to as f64;
    let n = (x.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let c = (i as f64 * step).round() as isize;
            let mut a = 0.0;
            for (k, h) in taps.iter().enumerate() {
                let j = c + k as isize - half;
                if j >= 0 && (j as usize) < x.len() {
                    a += h * x[j as usize];
                }
            }
            a
        })
        .collect()
}

/// Magnitude spectra (Hann window), one per hop.
fn spectra(x: &[f32], n: usize, hop: usize) -> Vec<Vec<f32>> {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
    let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos()).collect();
    let frames = if x.len() >= n { (x.len() - n) / hop + 1 } else { 0 };
    let mut buf = vec![Complex32::new(0.0, 0.0); n];
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let s = &x[f * hop..f * hop + n];
        for k in 0..n {
            buf[k] = Complex32::new(s[k] * win[k], 0.0);
        }
        fft.process(&mut buf);
        out.push(buf[..n / 2 + 1].iter().map(|c| c.norm()).collect());
    }
    out
}

fn mean(v: &[f32]) -> f32 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f32>() / v.len() as f32
    }
}

fn percentile(v: &[f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    s[((s.len() - 1) as f32 * p).round() as usize]
}

/// Loudness per `PEAK_DT`, scaled so the loud parts are near 1.
pub fn levels(x: &[f32], rate: u32) -> Vec<f32> {
    let w = ((rate as f32 * PEAK_DT) as usize).max(1);
    let v: Vec<f32> = x.chunks(w).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let top = percentile(&v, 0.95).max(1e-6);
    v.iter().map(|x| (x / top).min(1.0)).collect()
}

// ------------------------------------------------------------ tempo and beats

const ONSET_RATE: u32 = 22_050;
const ONSET_HOP: usize = 512;

/// How much new sound starts in each frame (positive spectral change).
fn onset_envelope(x: &[f32]) -> Vec<f32> {
    let spec = spectra(x, 2048, ONSET_HOP);
    let top = 8000.0 / ONSET_RATE as f32 * 2048.0;
    let mut env = Vec::with_capacity(spec.len());
    let mut prev: Option<Vec<f32>> = None;
    for s in &spec {
        let l: Vec<f32> = s.iter().take(top as usize).map(|m| (1.0 + 1000.0 * m).ln()).collect();
        let flux = match &prev {
            Some(p) => l.iter().zip(p).map(|(a, b)| (a - b).max(0.0)).sum::<f32>(),
            None => 0.0,
        };
        env.push(flux);
        prev = Some(l);
    }
    // take away the slow loudness changes, keep the hits
    let fps = ONSET_RATE as f32 / ONSET_HOP as f32;
    let w = fps as usize;
    let mut out = vec![0f32; env.len()];
    for i in 0..env.len() {
        let a = i.saturating_sub(w / 2);
        let b = (i + w / 2).min(env.len());
        out[i] = (env[i] - mean(&env[a..b])).max(0.0);
    }
    let sd = (out.iter().map(|v| v * v).sum::<f32>() / out.len().max(1) as f32).sqrt().max(1e-9);
    out.iter().map(|v| v / sd).collect()
}

/// Time step of the voice's syllable search.
const SYL_DT: f32 = 0.01;

/// Where sung syllables start in the separated voice: (time, strength).
/// A syllable is a new vowel: sound in the vowel range (200–4000 Hz) that
/// rises, or whose colour changes, after a dip or a consonant.
pub fn voice_onsets(voice: &[f32], rate: u32) -> Vec<(f32, f32)> {
    let hop = ((rate as f32 * SYL_DT) as usize).max(1);
    let n = if rate > 30_000 { 2048 } else { 1024 };
    let spec = spectra(voice, n, hop);
    if spec.len() < 3 {
        return Vec::new();
    }
    let bin = |hz: f32| ((hz / rate as f32 * n as f32) as usize).min(n / 2);
    let (lo, hi) = (bin(200.0), bin(4000.0));
    // loudness of the vowel range, in dB, and how much new sound comes in
    let energy: Vec<f32> = spec.iter().map(|s| 10.0 * (s[lo..hi].iter().map(|m| m * m).sum::<f32>() + 1e-9).log10()).collect();
    let loud = percentile(&energy, 0.9);
    let mut flux = vec![0f32; spec.len()];
    for f in 1..spec.len() {
        let (a, b) = (&spec[f], &spec[f - 1]);
        flux[f] = (lo..hi).map(|k| ((1.0 + 100.0 * a[k]).ln() - (1.0 + 100.0 * b[k]).ln()).max(0.0)).sum::<f32>();
    }
    // a frame's rise in loudness over the next 40 ms against the 40 ms before
    let rise: Vec<f32> = (0..energy.len())
        .map(|f| {
            let before = energy[f.saturating_sub(4)..f.max(1)].iter().cloned().fold(f32::MAX, f32::min);
            let after = energy[f..(f + 4).min(energy.len())].iter().cloned().fold(f32::MIN, f32::max);
            (after - before).max(0.0)
        })
        .collect();
    let fsd = (flux.iter().map(|v| v * v).sum::<f32>() / flux.len() as f32).sqrt().max(1e-6);
    let score: Vec<f32> = (0..flux.len()).map(|f| flux[f] / fsd + rise[f] / 4.0).collect();
    // peaks: the highest within 60 ms, above the local level, with the voice heard just after
    let mut out: Vec<(f32, f32)> = Vec::new();
    for f in 1..score.len() - 1 {
        let (a, b) = (f.saturating_sub(6), (f + 7).min(score.len()));
        if score[a..b].iter().any(|v| *v > score[f]) || score[f] <= 0.0 {
            continue;
        }
        let (wa, wb) = (f.saturating_sub(50), (f + 50).min(score.len()));
        let local = mean(&score[wa..wb]);
        let heard = energy[f..(f + 8).min(energy.len())].iter().cloned().fold(f32::MIN, f32::max) > loud - 30.0;
        if score[f] > 1.1 * local + 0.3 && heard {
            let t = f as f32 * SYL_DT + n as f32 / 2.0 / rate as f32 - 0.5 * SYL_DT;
            if let Some(last) = out.last_mut() {
                if t - last.0 < 0.07 {
                    if score[f] > last.1 {
                        *last = (t, score[f]);
                    }
                    continue;
                }
            }
            out.push((t, score[f]));
        }
    }
    out
}

fn autocorr(env: &[f32], lag: f32) -> f32 {
    let l0 = lag.floor() as usize;
    let t = lag - l0 as f32;
    let at = |l: usize| -> f32 {
        if l == 0 || l >= env.len() {
            return 0.0;
        }
        let n = env.len() - l;
        (0..n).map(|i| env[i] * env[i + l]).sum::<f32>() / n as f32
    };
    at(l0) * (1.0 - t) + at(l0 + 1) * t
}

/// Tempo in BPM: the strongest repeat of the hits, leaning to 70–140.
fn estimate_tempo(env: &[f32], fps: f32) -> f32 {
    let mut best = (0.0f32, 100.0f32);
    let mut bpm = 50.0f32;
    while bpm <= 200.0 {
        let lag = fps * 60.0 / bpm;
        let a = autocorr(env, lag) + 0.5 * autocorr(env, 2.0 * lag) + 0.25 * autocorr(env, lag / 2.0);
        let w = (-0.5 * ((bpm / 100.0).log2() / 0.8).powi(2)).exp();
        if a * w > best.0 {
            best = (a * w, bpm);
        }
        bpm += 0.5;
    }
    // a pulse below 90 with the half beat as clear: the beat is the faster one
    // (finer chord changes; the chart shows the tempo musicians count)
    let lag = fps * 60.0 / best.1;
    let ratio = env_ratio(autocorr(env, lag / 2.0), autocorr(env, lag));
    if best.1 < 90.0 && ratio >= 0.35 {
        return best.1 * 2.0;
    }
    best.1
}

fn env_ratio(a: f32, b: f32) -> f32 {
    if b > 1e-9 {
        a / b
    } else {
        0.0
    }
}

/// Beat times: the hits that best keep to the tempo (dynamic programming).
fn track_beats(env: &[f32], fps: f32, bpm: f32) -> Vec<f32> {
    let p = fps * 60.0 / bpm;
    let n = env.len();
    if n == 0 {
        return Vec::new();
    }
    let mut score = vec![0f32; n];
    let mut back = vec![usize::MAX; n];
    let (lo, hi) = ((p / 2.0).round() as usize, (2.0 * p).round() as usize);
    for i in 0..n {
        let mut best = (0.0f32, usize::MAX);
        if i > lo {
            for prev in i.saturating_sub(hi)..=i - lo {
                let d = (i - prev) as f32 / p;
                // keeping close to the tempo matters: a looser walk slides onto
                // off-beat accents (3+3+2 rhythms gave two thirds of the tempo)
                let s = score[prev] - 20.0 * d.ln().powi(2);
                if back[prev] != usize::MAX || prev < hi {
                    if best.1 == usize::MAX || s > best.0 {
                        best = (s, prev);
                    }
                }
            }
        }
        score[i] = env[i] + if best.1 == usize::MAX { 0.0 } else { best.0 };
        back[i] = best.1;
    }
    let tail = n.saturating_sub(p.ceil() as usize);
    let mut i = (tail..n).max_by(|a, b| score[*a].partial_cmp(&score[*b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(n - 1);
    let mut beats = vec![i];
    while back[i] != usize::MAX {
        i = back[i];
        beats.push(i);
    }
    beats.reverse();
    beats.iter().map(|b| *b as f32 / fps).collect()
}

// ------------------------------------------------------------ chroma and chords

const CHROMA_RATE: u32 = 11_025;
const CHROMA_N: usize = 8192;
const CHROMA_HOP: usize = 1024;

/// Pitch-class energy per frame: (upper notes, bass notes). Peaks are taken
/// over a smoothed spectrum, so drums and noise count little.
fn chroma(x: &[f32]) -> (Vec<[f32; 12]>, Vec<[f32; 12]>) {
    let spec = spectra(x, CHROMA_N, CHROMA_HOP);
    let hz = CHROMA_RATE as f32 / CHROMA_N as f32;
    let lo = (40.0 / hz) as usize;
    let hi = ((2100.0 / hz) as usize).min(CHROMA_N / 2);
    // which pitch class and how near its centre each bin is
    let map: Vec<(usize, f32, f32)> = (lo..hi)
        .map(|b| {
            let f = b as f32 * hz;
            let m = 69.0 + 12.0 * (f / 440.0).log2();
            let r = m.round();
            let d = m - r;
            ((r as i64).rem_euclid(12) as usize, (std::f32::consts::PI * d).cos().powi(2), f)
        })
        .collect();
    let mut treble = Vec::with_capacity(spec.len());
    let mut bass = Vec::with_capacity(spec.len());
    for s in &spec {
        let mut t = [0f32; 12];
        let mut bs = [0f32; 12];
        // smoothed spectrum (±12 bins) to find tonal peaks
        let mut acc = 0f32;
        let w = 12usize;
        let mut smooth = vec![0f32; hi];
        for b in lo.saturating_sub(w)..(hi + w).min(s.len()) {
            acc += s[b];
            if b >= lo.saturating_sub(w) + 2 * w {
                let first = b - 2 * w;
                if first + w < hi {
                    smooth[first + w] = acc / (2 * w + 1) as f32;
                }
                acc -= s[first];
            }
        }
        for (i, b) in (lo..hi).enumerate() {
            let base = smooth[b].max(1e-9);
            let v = s[b] / base;
            if v <= 1.5 || (b > 0 && s[b] < s[b - 1]) || (b + 1 < s.len() && s[b] < s[b + 1]) {
                continue;
            }
            let (pc, wgt, f) = map[i];
            let e = (v - 1.0).ln_1p() * wgt;
            if f >= 100.0 {
                t[pc] += e;
            }
            if f < 260.0 {
                bs[pc] += e;
            }
        }
        treble.push(t);
        bass.push(bs);
    }
    (treble, bass)
}

fn frame_time(i: usize) -> f32 {
    (i * CHROMA_HOP + CHROMA_N / 2) as f32 / CHROMA_RATE as f32
}

/// Average of the frames inside each beat.
fn per_beat(frames: &[[f32; 12]], bounds: &[f32]) -> Vec<[f32; 12]> {
    let mut out = Vec::with_capacity(bounds.len().saturating_sub(1));
    for w in bounds.windows(2) {
        let mut acc = [0f32; 12];
        let mut n = 0;
        for (i, f) in frames.iter().enumerate() {
            let t = frame_time(i);
            if t >= w[0] && t < w[1] {
                for k in 0..12 {
                    acc[k] += f[k];
                }
                n += 1;
            }
        }
        if n == 0 {
            // a beat shorter than a frame: the nearest frame
            let mid = (w[0] + w[1]) / 2.0;
            if let Some((_, f)) = frames.iter().enumerate().min_by(|a, b| (frame_time(a.0) - mid).abs().partial_cmp(&(frame_time(b.0) - mid).abs()).unwrap_or(std::cmp::Ordering::Equal)) {
                acc = *f;
            }
        } else {
            for v in acc.iter_mut() {
                *v /= n as f32;
            }
        }
        out.push(acc);
    }
    out
}

const N_STATES: usize = 25; // 12 major, 12 minor, no chord

fn template(s: usize) -> [f32; 12] {
    let mut t = [0f32; 12];
    if s < 24 {
        let r = s % 12;
        let third = if s >= 12 { 3 } else { 4 };
        t[r] = 1.0;
        t[(r + third) % 12] = 0.85;
        t[(r + 7) % 12] = 0.8;
    }
    t
}

fn pearson(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let (ma, mb) = (mean(a), mean(b));
    let (mut num, mut da, mut db) = (0f32, 0f32, 0f32);
    for k in 0..12 {
        let (x, y) = (a[k] - ma, b[k] - mb);
        num += x * y;
        da += x * x;
        db += y * y;
    }
    if da < 1e-12 || db < 1e-12 {
        0.0
    } else {
        num / (da.sqrt() * db.sqrt())
    }
}

/// How well each chord fits one beat.
fn beat_scores(t: &[f32; 12], b: &[f32; 12], quiet: bool) -> [f32; N_STATES] {
    let mut out = [0f32; N_STATES];
    let bmax = b.iter().cloned().fold(0.0, f32::max).max(1e-9);
    for s in 0..24 {
        let r = s % 12;
        out[s] = pearson(t, &template(s)) + 0.25 * b[r] / bmax;
    }
    out[24] = if quiet { 1.0 } else { -0.2 };
    out
}

/// Chords that belong to a key, with how usual they are.
fn in_key(s: usize, key: (usize, bool)) -> f32 {
    if s >= 24 {
        return 0.0;
    }
    let (r, minor) = (s % 12, s >= 12);
    let tonic = if key.1 { (key.0 + 3) % 12 } else { key.0 }; // the relative major
    let d = (r + 12 - tonic) % 12;
    let usual = match (d, minor) {
        (0, false) | (5, false) | (7, false) | (9, true) => 1.0,
        (2, true) | (4, true) => 0.7,
        (10, false) | (2, false) | (4, false) | (5, true) => 0.35,
        _ => 0.0,
    };
    usual
}

/// Songs repeat: a beat whose surroundings sound like another stretch of the
/// song (a chorus coming back) takes the other's chord evidence too, so the
/// repeats agree and one muddy pass is outvoted by the clear ones.
fn with_repeats(scores: &[[f32; N_STATES]], tb: &[[f32; 12]], bb: &[[f32; 12]]) -> Vec<[f32; N_STATES]> {
    let n = scores.len();
    // 9 beats around each beat; up to 6 other stretches alike enough
    let (half, thr, top) = (4usize, 0.7f32, 6usize);
    if n < 4 * half {
        return scores.to_vec();
    }
    // each beat's chroma, scaled to 1
    let unit: Vec<[f32; 12]> = tb
        .iter()
        .zip(bb)
        .map(|(t, b)| {
            let mut c = [0f32; 12];
            for k in 0..12 {
                c[k] = t[k] + 0.5 * b[k];
            }
            let m = mean(&c);
            for v in c.iter_mut() {
                *v -= m;
            }
            let l = c.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
            c.map(|v| v / l)
        })
        .collect();
    let dot = |a: usize, b: usize| (0..12).map(|k| unit[a][k] * unit[b][k]).sum::<f32>();
    // how alike the stretches around i and j are
    let ctx = |i: usize, j: usize| -> f32 {
        let mut s = 0.0;
        let mut c = 0;
        for d in -(half as isize)..=(half as isize) {
            let (a, b) = (i as isize + d, j as isize + d);
            if a >= 0 && b >= 0 && (a as usize) < n && (b as usize) < n {
                s += dot(a as usize, b as usize);
                c += 1;
            }
        }
        if c == 0 { 0.0 } else { s / c as f32 }
    };
    let mut out = scores.to_vec();
    for i in 0..n {
        let mut near: Vec<(f32, usize)> = (0..n).filter(|j| j.abs_diff(i) >= 2 * half).map(|j| (ctx(i, j), j)).filter(|x| x.0 > thr).collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0));
        // one match per stretch: not the neighbours of a match already taken
        let mut taken: Vec<usize> = Vec::new();
        for (_, j) in near {
            if taken.iter().all(|t| t.abs_diff(j) > half) {
                taken.push(j);
                if taken.len() >= top {
                    break;
                }
            }
        }
        if taken.is_empty() {
            continue;
        }
        let w = 1.0 / (1 + taken.len()) as f32;
        for s in 0..N_STATES {
            out[i][s] = w * (scores[i][s] + taken.iter().map(|j| scores[*j][s]).sum::<f32>());
        }
    }
    out
}

/// The most likely chord per beat (Viterbi): changing costs `change`
/// (less on a downbeat), chords of the key are favoured.
fn viterbi(scores: &[[f32; N_STATES]], key: Option<(usize, bool)>, change: f32, downbeat: Option<(usize, usize)>) -> Vec<usize> {
    let n = scores.len();
    if n == 0 {
        return Vec::new();
    }
    let bonus = |s: usize| key.map(|k| 0.12 * in_key(s, k)).unwrap_or(0.0);
    let mut cost = vec![[0f32; N_STATES]; n];
    let mut back = vec![[0usize; N_STATES]; n];
    for s in 0..N_STATES {
        cost[0][s] = scores[0][s] + bonus(s);
    }
    for i in 1..n {
        let pen = match downbeat {
            Some((m, ph)) if m > 0 && i % m == ph % m => change * 0.1,
            Some(_) => change * 1.3,
            None => change,
        };
        let (best_prev, best_val) = (0..N_STATES).map(|s| (s, cost[i - 1][s])).fold((0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a });
        for s in 0..N_STATES {
            let stay = cost[i - 1][s];
            let (from, v) = if stay >= best_val - pen { (s, stay) } else { (best_prev, best_val - pen) };
            cost[i][s] = v + scores[i][s] + bonus(s);
            back[i][s] = from;
        }
    }
    let mut s = (0..N_STATES).max_by(|a, b| cost[n - 1][*a].partial_cmp(&cost[n - 1][*b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
    let mut path = vec![0; n];
    for i in (0..n).rev() {
        path[i] = s;
        s = back[i][s];
    }
    path
}

/// Key from the chords used: the tonic, IV and V weigh most.
fn key_from_chords(path: &[usize], chroma_sum: &[f32; 12]) -> (usize, bool) {
    const MAJ: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut best = ((0usize, false), f32::MIN);
    for k in 0..24 {
        let key = (k % 12, k >= 12);
        let mut s = 0.0;
        for &c in path {
            if c >= 24 {
                continue;
            }
            let tonic_chord = if key.1 { 12 + key.0 } else { key.0 };
            s += in_key(c, key) + if c == tonic_chord { 0.6 } else { 0.0 };
        }
        // the pitch profile breaks ties between relative keys
        let prof = if key.1 { MIN } else { MAJ };
        let mut rot = [0f32; 12];
        for i in 0..12 {
            rot[(i + key.0) % 12] = prof[i];
        }
        s += 0.5 * path.len() as f32 * pearson(chroma_sum, &rot).max(0.0) * 0.2;
        if s > best.1 {
            best = (key, s);
        }
    }
    best.0
}

/// Beats in a bar and where the first downbeat is, from where chords change.
fn meter_from_changes(path: &[usize]) -> (usize, usize) {
    let changes: Vec<usize> = (1..path.len()).filter(|i| path[*i] != path[i - 1]).collect();
    if changes.len() < 3 {
        return (4, 0);
    }
    let fit = |m: usize| -> (f32, usize) {
        (0..m)
            .map(|ph| (changes.iter().filter(|c| *c % m == ph).count() as f32 / changes.len() as f32, ph))
            .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a })
    };
    let (f3, p3) = fit(3);
    let (f4, p4) = fit(4);
    if f3 > f4 + 0.12 {
        (3, p3)
    } else {
        (4, p4)
    }
}

/// Chords of a recording (best without the voice) on the given beats.
pub struct ChordResult {
    pub spans: Vec<ChordSpan>,
    pub key: (usize, bool),
    pub meter: usize,
    pub downbeat: usize,
    pub chroma: Vec<[f32; 12]>,
    pub chroma_t: Vec<f32>,
}

/// For the dumped tests: 1 = no repeats, 2 = bar lines also with the model.
pub static EXP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn detect_chords(x: &[f32], rate: u32, beats: &[f32], duration: f32) -> ChordResult {
    detect_chords_with(x, rate, beats, duration, None)
}

/// With the ChordMini model's chances (`model`) the chords come from it; the
/// band's pitch classes still find the repeats, the key and the bar lines.
pub fn detect_chords_with(x: &[f32], rate: u32, beats: &[f32], duration: f32, model: Option<&FrameChords>) -> ChordResult {
    let mono = resample_mono(x, rate, CHROMA_RATE);
    let (tr, bs) = chroma(&mono);
    let mut bounds = vec![0.0];
    bounds.extend(beats.iter().copied().filter(|b| *b > 0.05 && *b < duration - 0.05));
    bounds.push(duration);
    let tb = per_beat(&tr, &bounds);
    let bb = per_beat(&bs, &bounds);
    let energy: Vec<f32> = tb.iter().map(|c| c.iter().sum::<f32>()).collect();
    let quiet_level = percentile(&energy, 0.9) * 0.08;
    let scores: Vec<[f32; N_STATES]> = match model {
        Some(fc) if !fc.probs.is_empty() => model_scores(fc, &bounds),
        _ => tb.iter().zip(&bb).zip(&energy).map(|((t, b), e)| beat_scores(t, b, *e < quiet_level)).collect(),
    };
    let scores = if EXP.load(std::sync::atomic::Ordering::Relaxed) & 1 != 0 { scores } else { with_repeats(&scores, &tb, &bb) };
    let mut sum = [0f32; 12];
    for c in &tb {
        for k in 0..12 {
            sum[k] += c[k];
        }
    }
    // first pass without a key, then with the key and the bar lines
    let p1 = viterbi(&scores, None, 0.6, None);
    let key = key_from_chords(&p1, &sum);
    let p2 = viterbi(&scores, Some(key), 0.6, None);
    let (meter, phase) = meter_from_changes(&p2);
    // the bar lines steady the guessed chords, but the model already hears
    // where its chords change: pulled to a bar line they come a beat or two
    // early (the two test songs: 1 and 0 such instead of 3 and 4, and no
    // more chords out of the song's loop)
    let bars = model.is_none() || EXP.load(std::sync::atomic::Ordering::Relaxed) & 2 != 0;
    let p3 = if bars { viterbi(&scores, Some(key), 0.6, Some((meter, phase))) } else { p2.clone() };
    let key = key_from_chords(&p3, &sum);
    let mut spans: Vec<ChordSpan> = Vec::new();
    for (i, &s) in p3.iter().enumerate() {
        let (a, b) = (bounds[i], bounds[i + 1]);
        if s >= 24 {
            continue;
        }
        let (root, minor) = (s % 12, s >= 12);
        match spans.last_mut() {
            Some(l) if l.root == root && l.minor == minor && (l.end - a).abs() < 0.01 => l.end = b,
            _ => spans.push(ChordSpan { start: a, end: b, root, minor }),
        }
    }
    // downbeat as an index into `beats`
    let skipped = beats.iter().filter(|b| **b <= 0.05).count();
    let first_down = (phase + meter - (1 % meter)) % meter; // bounds has an extra 0 at the start
    let downbeat = (first_down + skipped) % meter.max(1);
    // the band's pitch classes per beat, scaled to 1, for finding repeats
    let chroma = tb
        .iter()
        .zip(&bb)
        .map(|(t, b)| {
            let mut c = [0f32; 12];
            for k in 0..12 {
                c[k] = t[k] + 0.5 * b[k];
            }
            let n = c.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
            c.map(|v| v / n)
        })
        .collect();
    bounds.pop();
    ChordResult { spans, key, meter, downbeat, chroma, chroma_t: bounds }
}

// ------------------------------------------------------------ ChordMini (learned chords)

/// What the ChordMini model hears: the constant-Q spectrum librosa gives
/// for `cqt(sr=22050, hop_length=2048, fmin=C1, n_bins=144, bins_per_octave=24)`,
/// as log(|C| + 1e-6), one row per frame (every `CQT_DT` seconds).
pub const CQT_BINS: usize = 144;
pub const CQT_DT: f32 = 2048.0 / 22_050.0;

pub fn cqt_features(x: &[f32], rate: u32) -> Vec<[f32; CQT_BINS]> {
    // worked out at 11025 Hz (hop 1024), one octave at a time, each lower
    // octave on a signal halved again (as librosa does)
    const R0: f32 = 11_025.0;
    const BPO: usize = 24;
    let mut y = resample_mono(x, rate, R0 as u32);
    if y.is_empty() {
        return Vec::new();
    }
    let frames = 1 + y.len() / 1024;
    let mut out = vec![[0f32; CQT_BINS]; frames];
    let r = 2f32.powf(2.0 / BPO as f32);
    let q = (r + 1.0) / (r - 1.0);
    let fmin = 32.703_197_f32;
    for o in 0..CQT_BINS / BPO {
        let rate_o = R0 / (1u32 << o) as f32;
        let hop = 1024usize >> o;
        let n = y.len() as isize;
        for k in CQT_BINS - BPO * (o + 1)..CQT_BINS - BPO * o {
            let f = fmin * 2f32.powf(k as f32 / BPO as f32);
            let l_full = q * R0 / f;
            let l = l_full / (1u32 << o) as f32;
            let (a, b) = ((-l / 2.0).floor() as isize, (l / 2.0).floor() as isize);
            let len = (b - a) as usize;
            let mut wsum = 0.0f32;
            let kern: Vec<(f32, f32)> = (0..len)
                .map(|m| {
                    let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * m as f32 / len as f32).cos();
                    wsum += w;
                    let ph = 2.0 * std::f32::consts::PI * f * (a + m as isize) as f32 / rate_o;
                    (w * ph.cos(), w * ph.sin())
                })
                .collect();
            // librosa's scaling: the same level whatever the length
            let scale = std::f32::consts::SQRT_2 * l_full.sqrt() / wsum.max(1e-9);
            for (t, row) in out.iter_mut().enumerate() {
                let c = (t * hop) as isize;
                let (mut re, mut im) = (0.0f32, 0.0f32);
                let from = (c + a).max(0);
                let to = (c + b).min(n);
                for i in from..to {
                    let (kr, ki) = kern[(i - c - a) as usize];
                    let v = y[i as usize];
                    re += v * kr;
                    im += v * ki;
                }
                row[k] = ((re * re + im * im).sqrt() * scale + 1e-6).ln();
            }
        }
        if hop.is_multiple_of(2) {
            y = resample_mono(&y, 2, 1);
        }
    }
    out
}

/// The model's 170 answers per frame folded into ours: each root's major-like
/// chords (major, 7, maj7, 6, sus, aug) and minor-like ones (minor, m7, dim…);
/// "no chord" and "other" go to the last state.
pub fn chordmini_states(p: &[f32]) -> [f32; N_STATES] {
    // per root, in the model's order: min maj dim aug min6 maj6 min7 minmaj7 maj7 7 dim7 hdim7 sus2 sus4
    const MINOR: [bool; 14] = [true, false, true, false, true, false, true, true, false, false, true, true, false, false];
    let mut s = [0f32; N_STATES];
    for (i, v) in p.iter().enumerate().take(170) {
        if i >= 168 {
            s[24] += v;
        } else {
            let (root, q) = (i / 14, i % 14);
            s[if MINOR[q] { 12 + root } else { root }] += v;
        }
    }
    s
}

/// The model's chord chances, one row per `dt` seconds.
pub struct FrameChords {
    pub dt: f32,
    pub probs: Vec<[f32; N_STATES]>,
}

/// Per beat, the model's average chances (scaled like `beat_scores`).
fn model_scores(fc: &FrameChords, bounds: &[f32]) -> Vec<[f32; N_STATES]> {
    let n = fc.probs.len();
    bounds
        .windows(2)
        .map(|w| {
            let a = ((w[0] / fc.dt).round() as usize).min(n.saturating_sub(1));
            let b = ((w[1] / fc.dt).round() as usize).clamp(a + 1, n.max(a + 1));
            let mut s = [0f32; N_STATES];
            for p in fc.probs.iter().take(b).skip(a) {
                for k in 0..N_STATES {
                    s[k] += p[k];
                }
            }
            let c = (b - a).min(n.saturating_sub(a)).max(1) as f32;
            s.map(|v| 2.0 * v / c)
        })
        .collect()
}

/// Tempo (BPM) and beat times of a recording.
pub fn detect_beats(x: &[f32], rate: u32) -> (f32, Vec<f32>) {
    let mono = resample_mono(x, rate, ONSET_RATE);
    let env = onset_envelope(&mono);
    let fps = ONSET_RATE as f32 / ONSET_HOP as f32;
    let bpm = estimate_tempo(&env, fps);
    let beats: Vec<f32> = track_beats(&env, fps, bpm).iter().map(|t| t + 1024.0 / ONSET_RATE as f32).collect();
    // the tempo the beats actually keep
    let gaps: Vec<f32> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    // (beat times come in steps of 23 ms: the middle gap alone would make 126 BPM
    // 123; the mean of the gaps about as long, leaving out beats skipped, does not)
    let med = percentile(&gaps, 0.5);
    let near: Vec<f32> = gaps.into_iter().filter(|g| (g - med).abs() <= 0.15 * med).collect();
    let med = mean(&near);
    (if med > 0.0 { (60.0 / med * 2.0).round() / 2.0 } else { bpm }, beats)
}

// ------------------------------------------------------------ lyrics lines and parts

fn clean(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric() || *c == '\'').flat_map(|c| c.to_lowercase()).collect()
}

/// Words into lines (index ranges): a long pause, or a capital letter once the
/// line is long enough, starts a new one.
pub fn lines(words: &[Word], bar: f32) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    // the person's own lines, when the lyrics came from them
    if words.iter().any(|w| w.brk > 0) {
        for i in 1..words.len() {
            if words[i].brk > 0 {
                out.push((start, i));
                start = i;
            }
        }
        if start < words.len() {
            out.push((start, words.len()));
        }
        return out;
    }
    for i in 1..words.len() {
        let gap = words[i].start - words[i - 1].end;
        let n = i - start;
        let dur = words[i].start - words[start].start;
        let first = words[i].text.trim_start().chars().next();
        let cap = first.is_some_and(|c| c.is_uppercase()) && clean(&words[i].text) != "i";
        // (word times often touch, so a capital needs no pause)
        let brk = gap > (0.6 * bar).max(1.2) || (cap && (n >= 6 || (n >= 4 && dur >= 3.5 * bar))) || n >= 12 || dur >= 6.0 * bar;
        if brk {
            out.push((start, i));
            start = i;
        }
    }
    if start < words.len() {
        out.push((start, words.len()));
    }
    out
}

/// Word-level likeness of two lines (0..1).
fn line_likeness(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            dp[i][j] = if a[i - 1] == b[j - 1] { dp[i - 1][j - 1] + 1 } else { dp[i - 1][j].max(dp[i][j - 1]) };
        }
    }
    2.0 * dp[a.len()][b.len()] as f32 / (a.len() + b.len()) as f32
}

/// The block of lines that comes back most (the chorus): (length, starts).
pub fn repeated_block(texts: &[Vec<String>]) -> Option<(usize, Vec<usize>)> {
    repeated_block_with::<()>(texts, None)
}

/// The same, where lines with the same chords (`chords`, per line) count as
/// alike with fewer words in common (words misheard one of the times).
pub fn repeated_block_with<C: PartialEq>(texts: &[Vec<String>], chords: Option<&[Vec<C>]>) -> Option<(usize, Vec<usize>)> {
    let n = texts.len();
    let same = |i: usize, j: usize| {
        let l = line_likeness(&texts[i], &texts[j]);
        l >= 0.6 || (l >= 0.4 && chords.is_some_and(|c| c[i].len() >= 2 && c[i] == c[j]))
    };
    // how often each line comes back anywhere (a chorus line, "oh, oh…",
    // is sung many times, more than the block itself comes back)
    let back: Vec<usize> = (0..n).map(|i| (0..n).filter(|j| *j != i && same(i, *j)).count()).collect();
    let mut best: Option<(f32, usize, Vec<usize>)> = None;
    for len in 1..=8.min(n / 2) {
        for i in 0..n.saturating_sub(len) {
            let mut starts = vec![i];
            let mut j = i + len;
            while j + len <= n {
                if (0..len).all(|k| same(i + k, j + k)) {
                    starts.push(j);
                    j += len;
                } else {
                    j += 1;
                }
            }
            if starts.len() >= 2 {
                let words: usize = (0..len).map(|k| texts[i + k].len()).sum();
                if words < 4 {
                    continue;
                }
                let more = (i..i + len).map(|k| back[k] as f32).sum::<f32>() / len as f32 - (starts.len() - 1) as f32;
                let v = (len as f32).powf(1.2) * (starts.len() - 1) as f32 * (1.0 + 0.1 * more.max(0.0));
                if best.as_ref().is_none_or(|b| v > b.0) {
                    best = Some((v, len, starts));
                }
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// Where the voice is: runs of at least `min_gap` seconds of quiet split it.
pub fn voiced_runs(voice: &[f32], min_gap: f32) -> Vec<(f32, f32)> {
    let on: Vec<bool> = voice.iter().map(|v| *v > 0.22).collect();
    let mut runs: Vec<(f32, f32)> = Vec::new();
    let mut i = 0;
    while i < on.len() {
        if on[i] {
            let a = i;
            while i < on.len() && on[i] {
                i += 1;
            }
            let (s, e) = (a as f32 * PEAK_DT, i as f32 * PEAK_DT);
            match runs.last_mut() {
                Some(l) if s - l.1 < min_gap => l.1 = e,
                _ => runs.push((s, e)),
            }
        } else {
            i += 1;
        }
    }
    runs.retain(|r| r.1 - r.0 >= 0.8);
    runs
}

fn snap(t: f32, beats: &[f32]) -> f32 {
    beats.iter().copied().min_by(|a, b| (a - t).abs().partial_cmp(&(b - t).abs()).unwrap_or(std::cmp::Ordering::Equal)).filter(|b| (b - t).abs() < 1.0).unwrap_or(t)
}

/// Index of the beat (in `chroma_t`) that holds time `t`.
fn beat_at(a: &Analysis, t: f32) -> usize {
    a.chroma_t.partition_point(|x| *x <= t).saturating_sub(1)
}

fn dot(x: &[f32; 12], y: &[f32; 12]) -> f32 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

/// After how many beats the music of beats `a..b` repeats, if it clearly
/// does. Among near-equal repeats the one closest to 12 bars wins (a whole
/// verse rather than half of it).
fn repeat_period(ch: &[[f32; 12]], a: usize, b: usize, min_l: usize, meter: usize) -> Option<usize> {
    let b = b.min(ch.len());
    if b <= a || b - a < 2 * min_l {
        return None;
    }
    let max_l = (b - a) * 2 / 3;
    let vals: Vec<(usize, f32)> = (min_l..=max_l)
        .map(|l| {
            let n = b - a - l;
            (l, (0..n).map(|i| dot(&ch[a + i], &ch[a + i + l])).sum::<f32>() / n.max(1) as f32)
        })
        .collect();
    let base = vals.iter().map(|v| v.1).sum::<f32>() / vals.len().max(1) as f32;
    let best = vals.iter().cloned().fold((0, f32::MIN), |m, v| if v.1 > m.1 { v } else { m });
    if best.1 < base + 0.04 {
        return None;
    }
    // local peaks near the best
    let peaks: Vec<(usize, f32)> = (0..vals.len())
        .filter(|&i| vals[i].1 >= best.1 - 0.03 && (i == 0 || vals[i].1 >= vals[i - 1].1) && (i + 1 == vals.len() || vals[i].1 >= vals[i + 1].1))
        .map(|i| vals[i])
        .collect();
    let bars = |l: usize| l as f32 / meter as f32;
    peaks.into_iter().min_by(|x, y| (bars(x.0) / 12.0).log2().abs().partial_cmp(&(bars(y.0) / 12.0).log2().abs()).unwrap_or(std::cmp::Ordering::Equal)).map(|p| p.0)
}

/// The words of one part (indices, in order) cut into sung lines. Lines
/// follow the music: the part is split into 1–16 equal phrases and the
/// number that best lands on line-like words wins (a capital letter, after
/// a held note, after a comma).
pub fn phrase_lines(words: &[Word], idx: &[usize], bar: f32) -> Vec<Vec<usize>> {
    if idx.iter().any(|i| words[*i].brk > 0) {
        let mut out: Vec<Vec<usize>> = Vec::new();
        for i in idx {
            if words[*i].brk > 0 || out.is_empty() {
                out.push(Vec::new());
            }
            out.last_mut().unwrap().push(*i);
        }
        return out;
    }
    if idx.len() < 3 {
        return vec![idx.to_vec()];
    }
    let start = words[idx[0]].start;
    let end = words[*idx.last().unwrap()].end;
    let span = (end - start).max(0.1);
    let mut durs: Vec<f32> = idx.iter().map(|i| words[*i].end - words[*i].start).collect();
    durs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = durs[durs.len() / 2].max(0.1);
    let score = |k: usize| -> f32 {
        let w = &words[idx[k]];
        let prev = &words[idx[k - 1]];
        let first = w.text.trim_start().chars().next();
        let cap = if first.is_some_and(|c| c.is_uppercase()) { if clean(&w.text) == "i" { 0.4 } else { 1.0 } } else { 0.0 };
        let held = ((prev.end - prev.start) / med).min(3.0) / 3.0 * 0.8;
        let punct = if prev.text.trim_end().ends_with([',', '.', '!', '?', ';']) { 0.3 } else { 0.0 };
        cap + held + punct
    };
    let mut best: (f32, Vec<usize>) = (f32::MIN, Vec::new());
    let chars = |a: usize, b: usize| idx[a..b].iter().map(|i| words[*i].text.trim().chars().count() + 1).sum::<usize>() as f32;
    for n in [1usize, 2, 3, 4, 5, 6, 8, 10, 12, 16] {
        let d = span / n as f32;
        if n > 1 && (d < 1.0 * bar || n > idx.len() / 2) {
            continue;
        }
        let mut cuts = Vec::new();
        let mut total = 0.0;
        let mut last = 0usize;
        for j in 1..n {
            let t = start + j as f32 * d;
            let pick = (last + 1..idx.len())
                .filter(|k| (words[idx[*k]].start - t).abs() < 0.45 * d)
                .map(|k| (k, score(k) - 0.6 * (words[idx[k]].start - t).abs() / d))
                .fold(None, |m: Option<(usize, f32)>, v| if m.is_none_or(|m| v.1 > m.1) { Some(v) } else { m });
            match pick {
                Some((k, v)) => {
                    total += v;
                    cuts.push(k);
                    last = k;
                }
                None => total -= 0.3,
            }
        }
        let avg = if n == 1 { 0.35 } else { total / (n - 1) as f32 };
        // lines that read well: about 32 letters (a sung line in a chart),
        // and not much shorter than a bar or longer than four
        let mut bounds = vec![0];
        bounds.extend(&cuts);
        bounds.push(idx.len());
        let lens: Vec<f32> = bounds.windows(2).map(|w| chars(w[0], w[1])).collect();
        let text = lens.iter().map(|l| -0.3 * (l.max(4.0) / 32.0).log2().abs()).sum::<f32>() / lens.len() as f32;
        let shape = text - 0.08 * (d / (2.5 * bar)).log2().abs();
        if avg + shape > best.0 {
            best = (avg + shape, cuts);
        }
    }
    let mut out = Vec::new();
    let mut from = 0;
    for c in best.1 {
        out.push(idx[from..c].to_vec());
        from = c;
    }
    out.push(idx[from..].to_vec());
    out
}

/// Letters only, lower case, without accents (for comparing words).
fn plain(w: &str) -> String {
    clean(w)
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .filter(|c| *c != '\'')
        .collect()
}

/// How alike two texts are by their letters in order, 0..1 (longest common
/// run of letters, not necessarily together).
fn letters_likeness(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut row = vec![0u16; b.len() + 1];
    for x in &a {
        let mut diag = 0;
        for (k, y) in b.iter().enumerate() {
            let up = row[k + 1];
            row[k + 1] = if x == y { diag + 1 } else { up.max(row[k]) };
            diag = up;
        }
    }
    2.0 * row[b.len()] as f32 / (a.len() + b.len()) as f32
}

/// How alike two words are, 0..1 (edit distance).
fn word_likeness(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cur = row[j];
            row[j] = (prev + usize::from(a[i - 1] != b[j - 1])).min(row[j] + 1).min(row[j - 1] + 1);
            prev = cur;
        }
    }
    1.0 - row[b.len()] as f32 / a.len().max(b.len()) as f32
}

/// A short line that only names a part ("Refrão:", "[Verse 2]", "Ponte").
pub fn heading_part(line: &str) -> Option<Part> {
    let raw = line.trim();
    let marked = raw.starts_with(['[', '{', '(']) || raw.ends_with(':');
    let t = raw.trim_start_matches(['[', '{', '(']).trim_end_matches([']', '}', ')', ':']).trim();
    let t = t.strip_prefix("c:").unwrap_or(t).trim();
    let words: Vec<String> = t.split_whitespace().map(plain).collect();
    // "Refrão 2", "Verso 1", "Refrão final", "Chorus x2"; other short lines
    // only when written as a name ("Ponte:", "[Solo]")
    let tag = |w: &String| w.chars().all(|c| c.is_ascii_digit()) || ["final", "x2", "x3", "x4", "2x", "3x", "i", "ii", "iii", "iv"].contains(&w.as_str()) || w.ends_with('a') && w.len() <= 3;
    if words.is_empty() || words.len() > 3 || !(marked || words[1..].iter().all(tag)) {
        return None;
    }
    let w0 = words[0].as_str();
    let has = |k: &[&str]| k.iter().any(|x| w0 == *x);
    Some(if has(&["refrao", "chorus", "coro", "estribillo", "refrain"]) {
        Part::Chorus
    } else if w0.starts_with("pre") && ["refr", "chorus", "coro"].iter().any(|k| words.join("").contains(k)) {
        Part::PreChorus
    } else if has(&["ponte", "bridge", "puente", "pont"]) {
        Part::Bridge
    } else if has(&["solo"]) {
        Part::Solo
    } else if has(&["intro", "introducao", "introduccion", "introduction"]) {
        Part::Intro
    } else if has(&["final", "outro", "ending", "fim", "fin", "coda"]) {
        Part::Outro
    } else if has(&["instrumental", "interludio", "interlude"]) {
        Part::Instrumental
    } else if has(&["verso", "verse", "estrofe", "estrofa", "couplet"]) {
        Part::Verse
    } else {
        return None;
    })
}

/// The lyrics in a video's description, if it has them: the lines after a
/// "Letra:" / "Lyrics:" / "Paroles:" heading, else the longest block of
/// short lines with no links, tags or "Name: value" credits.
pub fn lyrics_from_description(desc: &str) -> Option<String> {
    let lines: Vec<&str> = desc.lines().map(|l| l.trim_end()).collect();
    let marker = |l: &str| {
        let t = plain(l.trim().trim_end_matches(':'));
        let raw = l.trim();
        (raw.ends_with(':') || raw.chars().all(|c| !c.is_lowercase()) || t.len() <= 7)
            && ["letra", "letras", "lyrics", "lyric", "paroles", "letradamusica", "songlyrics"].contains(&t.as_str())
    };
    // where a block of credits or links starts
    let other = |l: &str| {
        let t = l.trim();
        let low = t.to_lowercase();
        low.contains("http") || low.contains("www.") || t.starts_with('#') || t.starts_with('@') || t.contains('©') || t.contains('℗')
            // "FICHA TÉCNICA:", "Siga-nos nas redes:"
            || (t.ends_with(':') && t.len() > 3)
    };
    let credit = |l: &str| {
        // "Produção: Fulano", "Bass | Name", "Bateria - Fulano"
        let t = l.trim();
        let split = t.split_once([':', '|']).or_else(|| t.split_once(" - ")).or_else(|| t.split_once(" – "));
        match split {
            Some((k, v)) => !k.trim().is_empty() && k.split_whitespace().count() <= 4 && !v.trim().is_empty() && !k.contains(','),
            None => false,
        }
    };
    let lyric_like = |l: &str| {
        let t = l.trim();
        t.is_empty() || (t.chars().count() <= 90 && !other(t) && !credit(t) && t.chars().any(|c| c.is_alphabetic()))
    };
    let tidy = |block: &[&str]| -> Option<String> {
        let mut out: Vec<String> = Vec::new();
        for l in block {
            let t = l.trim();
            if t.is_empty() {
                if out.last().is_some_and(|x| !x.is_empty()) {
                    out.push(String::new());
                }
            } else {
                out.push(t.to_string());
            }
        }
        while out.last().is_some_and(|x| x.is_empty()) {
            out.pop();
        }
        (out.iter().filter(|x| !x.is_empty()).count() >= 4).then(|| out.join("\n"))
    };
    // 1. after a heading
    if let Some(m) = lines.iter().position(|l| marker(l)) {
        let mut end = lines.len();
        let mut blanks = 0;
        for (k, l) in lines.iter().enumerate().skip(m + 1) {
            blanks = if l.trim().is_empty() { blanks + 1 } else { 0 };
            // credits after the lyrics: two such lines in a row
            let credits = credit(l) && lines.get(k + 1).is_some_and(|n| credit(n));
            if other(l) || blanks >= 3 || credits {
                end = k;
                break;
            }
        }
        if let Some(t) = tidy(&lines[m + 1..end]) {
            return Some(t);
        }
    }
    // 2. the longest block of lyric-like lines (blank lines allowed inside)
    let mut best: Option<(usize, usize, usize)> = None; // (lines with text, start, end)
    let mut i = 0;
    while i < lines.len() {
        if !lyric_like(lines[i]) || lines[i].trim().is_empty() {
            i += 1;
            continue;
        }
        let a = i;
        while i < lines.len() && lyric_like(lines[i]) {
            i += 1;
        }
        let n = lines[a..i].iter().filter(|l| !l.trim().is_empty()).count();
        if best.is_none_or(|b| n > b.0) {
            best = Some((n, a, i));
        }
    }
    let (n, a, b) = best?;
    // a real song: enough lines, and some of them come back (a chorus)
    let texts: Vec<String> = lines[a..b].iter().map(|l| plain(l)).filter(|l| !l.is_empty()).collect();
    let repeats = texts.iter().enumerate().any(|(k, t)| texts[k + 1..].contains(t));
    if n >= 8 && repeats {
        tidy(&lines[a..b])
    } else {
        None
    }
}

/// Words that were not heard, sung before `t1` (starts from `lo` on are
/// theirs): each goes on a syllable start heard in the voice there, in order,
/// near where spreading them by their syllables would put them. Without a
/// start near, a word keeps the time it had.
fn place_on_voice(ws: &mut [Word], lo: f32, t1: f32, onsets: &[(f32, f32)]) {
    // (they are sung from the first start that is theirs)
    let t0 = ws.first().map(|w| w.start).unwrap_or(lo).max(lo).min(t1 - 0.05);
    let syl: Vec<usize> = ws.iter().map(|w| syllable_starts(w.text.trim()).len().max(1)).collect();
    let total: usize = syl.iter().sum();
    let span = (t1 - t0).max(0.05);
    // where each word would start, by syllables
    let mut acc = 0;
    let expect: Vec<f32> = syl
        .iter()
        .map(|n| {
            let e = t0 + span * acc as f32 / total as f32;
            acc += n;
            e
        })
        .collect();
    let cand: Vec<(f32, f32)> = onsets.iter().copied().filter(|o| o.0 > lo && o.0 < t1 - 0.06).collect();
    if cand.is_empty() {
        return;
    }
    // ordered matching: a word on a start costs how far it is from where
    // expected; a word left without one, or a clear start left over, costs too
    let (n, m) = (ws.len(), cand.len());
    const MISS: f32 = 0.35;
    let leave = |j: usize| 0.06 * (cand[j].1 / 5.0).clamp(0.3, 1.5);
    let mut cost = vec![vec![f32::MAX; m + 1]; n + 1];
    let mut from = vec![vec![0u8; m + 1]; n + 1];
    cost[0][0] = 0.0;
    for j in 1..=m {
        cost[0][j] = cost[0][j - 1] + leave(j - 1);
    }
    for k in 1..=n {
        cost[k][0] = k as f32 * MISS;
        from[k][0] = 1;
        for j in 1..=m {
            let skip_start = cost[k][j - 1] + leave(j - 1);
            let skip_word = cost[k - 1][j] + MISS;
            let take = cost[k - 1][j - 1] + (cand[j - 1].0 - expect[k - 1]).abs() / span.max(0.5);
            let (b, f) = if take <= skip_start && take <= skip_word { (take, 2) } else if skip_word <= skip_start { (skip_word, 1) } else { (skip_start, 0) };
            cost[k][j] = b;
            from[k][j] = f;
        }
    }
    let (mut k, mut j) = (n, m);
    let mut at: Vec<Option<f32>> = vec![None; n];
    while k > 0 {
        match from[k][j] {
            2 => {
                at[k - 1] = Some(cand[j - 1].0);
                k -= 1;
                j -= 1;
            }
            1 => k -= 1,
            _ => j -= 1,
        }
    }
    for (w, t) in ws.iter_mut().zip(&at) {
        if let Some(t) = t {
            w.start = *t;
        }
    }
    // in order, each until the next
    for i in 1..ws.len() {
        if ws[i].start < ws[i - 1].start + 0.05 {
            ws[i].start = ws[i - 1].start + 0.05;
        }
    }
    for i in 0..ws.len() {
        let next = ws.get(i + 1).map(|w| w.start).unwrap_or(t1);
        ws[i].end = next.max(ws[i].start + 0.05);
    }
}

/// Whisper writes every word of a recording late by about the same time (0.24 s
/// measured), more than `settle_on_voice` may move one. Find that time, the one
/// that puts most words on a start heard in the voice, and take it back.
pub fn undo_lateness(words: &mut [Word], onsets: &[(f32, f32)]) {
    // with a few words any time would do
    if words.len() < 8 || onsets.is_empty() {
        return;
    }
    let near = |t: f32| {
        let k = onsets.partition_point(|o| o.0 < t);
        onsets[k.saturating_sub(1)..(k + 1).min(onsets.len())].iter().map(|o| (o.0 - t).abs()).fold(f32::MAX, f32::min)
    };
    let fit = |by: f32| words.iter().map(|w| (-(near(w.start - by) / 0.04).powi(2)).exp()).sum::<f32>() / words.len() as f32;
    let (by, best) = (0..=45).map(|c| c as f32 * 0.01).map(|by| (by, fit(by))).fold((0.0, 0.0), |b, x| if x.1 > b.1 { x } else { b });
    if best < 0.4 || best < 1.25 * fit(0.0) {
        return;
    }
    // (the ends stay: each is cut where the next word starts)
    for w in words.iter_mut() {
        w.start = (w.start - by).max(0.0);
    }
}

/// The words where somebody sings: elsewhere they are the model imagining things.
pub fn sung_words(mut words: Vec<Word>, voice_lv: &[f32]) -> Vec<Word> {
    words.retain(|w| {
        // (words come late: the last one of a line may start after the voice stopped)
        let (a, b) = (((w.start - 0.5).max(0.0) / PEAK_DT) as usize, ((w.end / PEAK_DT) as usize + 1).min(voice_lv.len()));
        w.text.chars().any(char::is_alphanumeric) && a < b && voice_lv[a..b].iter().cloned().fold(0.0, f32::max) > 0.12
    });
    words
}

/// Words on the syllable starts heard in the voice: each word's start moves
/// to the nearest start heard from 0.25 s before it to 0.12 s after it (the
/// words heard come a little late or early), never back over the word before;
/// further back when it would otherwise start on its own second syllable.
pub fn settle_on_voice(words: &mut [Word], onsets: &[(f32, f32)]) {
    if onsets.is_empty() {
        return;
    }
    for i in 0..words.len() {
        let w = words[i].start;
        let floor = if i > 0 { words[i - 1].start + 0.08 } else { f32::MIN };
        // well before it only while the word before keeps a start for each of its syllables
        let keeps = |t: f32| i == 0 || t >= w - 0.08 || onsets.iter().filter(|o| o.0 >= words[i - 1].start - 0.03 && o.0 < t - 0.03).count() >= syllable_starts(words[i - 1].text.trim()).len();
        let best = onsets.iter().filter(|o| o.0 >= (w - 0.25).max(floor) && o.0 <= w + 0.12 && keeps(o.0)).min_by(|a, b| (a.0 - w).abs().total_cmp(&(b.0 - w).abs()));
        if let Some(o) = best {
            let mut at = o.0;
            // fewer starts from there to the next word than it has syllables: it
            // sits on a later one of its own, and began on one before
            let mine = syllable_starts(words[i].text.trim()).len();
            // (the next word may still be late: a start just before it is its own)
            let until = words.get(i + 1).map_or(f32::MAX, |n| n.start - 0.15).min(w + 1.5);
            let left = |t: f32| onsets.iter().filter(|o| o.0 > t - 0.03 && o.0 < until).count();
            let before = |t: f32| onsets.iter().rev().map(|o| o.0).find(|o| *o < t - 0.03 && *o >= floor);
            while left(at) < mine {
                match before(at).filter(|t| *t >= w - 0.4 && keeps(*t)) {
                    Some(t) => at = t,
                    None => break,
                }
            }
            // two starts this close are one syllable: a consonant and its vowel
            if let Some(t) = before(at).filter(|t| at - *t < 0.13 && keeps(*t)) {
                at = t;
            }
            words[i].start = at;
        }
        if i > 0 && words[i - 1].end > words[i].start {
            words[i - 1].end = words[i].start;
        }
        if words[i].end < words[i].start + 0.05 {
            words[i].end = words[i].start + 0.05;
        }
        if i > 0 && words[i - 1].end < words[i - 1].start + 0.05 {
            words[i - 1].end = words[i - 1].start + 0.05;
        }
    }
}

/// The lyrics the person gave (one line per sung line, a blank line between
/// parts, part names allowed) laid over what was heard: every lyric word
/// gets the time of the heard word it matches (an alignment that allows
/// words misheard, missing or extra); the rest are spread between them.
pub fn fit_lyrics(heard: &[Word], lyrics: &str) -> Vec<Word> {
    fit_lyrics_on(heard, lyrics, &[])
}

/// The same, with the syllable starts heard in the voice (`onsets`): words
/// not heard are put on the starts sung where they should be, by their
/// syllables, instead of being spread by their length.
pub fn fit_lyrics_on(heard: &[Word], lyrics: &str, onsets: &[(f32, f32)]) -> Vec<Word> {
    // the lyric words, with where lines and stanzas start
    let mut lw: Vec<Word> = Vec::new();
    let mut next_brk = 2u8;
    let mut named: Vec<(usize, Part)> = Vec::new();
    for line in lyrics.lines() {
        let t = line.trim();
        if t.is_empty() {
            next_brk = 2;
            continue;
        }
        if let Some(p) = heading_part(t) {
            next_brk = 2;
            named.push((lw.len(), p));
            continue;
        }
        for (k, tok) in t.split_whitespace().enumerate() {
            lw.push(Word { text: tok.to_string(), start: -1.0, end: -1.0, brk: if k == 0 { next_brk.max(1) } else { 0 } });
        }
        next_brk = 1;
    }
    if lw.is_empty() {
        return heard.to_vec();
    }
    lw[0].brk = 2;
    // remember named parts in the words themselves: a stanza start marked 2
    // keeps its name through `given_stanzas` (encoded as 10 + part index)
    for (i, p) in named {
        if let Some(w) = lw.get_mut(i) {
            w.brk = 10 + Part::ALL.iter().position(|x| *x == p).unwrap_or(0) as u8;
        }
    }
    // lyrics in one block (a video's description often has no blank lines):
    // no parts from them, the parts come from what repeats
    let stanzas = lw.iter().filter(|w| w.brk >= 2).count() >= 2;
    if !stanzas {
        for w in lw.iter_mut() {
            w.brk = w.brk.min(1);
        }
    }
    let n = lw.len();
    let m = heard.len();
    let lp: Vec<String> = lw.iter().map(|w| plain(&w.text)).collect();
    let hp: Vec<String> = heard.iter().map(|w| plain(&w.text)).collect();
    let pair = |i: usize, j: usize| -> f32 {
        if lp[i] == hp[j] {
            2.0
        } else {
            let l = word_likeness(&lp[i], &hp[j]);
            if l >= 0.6 { 1.0 } else { -0.6 }
        }
    };
    // alignment where the lyrics may be sung again from any line (lyrics
    // often give a chorus once though it is sung three times): a lyric word
    // unheard or a heard word extra inside a line costs 1, a heard word
    // between lines less (heard words before the lyrics are free), going back
    // (or ahead) to another line costs `JUMP`
    const JUMP: f32 = 5.0;
    const BETWEEN: f32 = 0.5;
    let bound: Vec<bool> = (0..=n).map(|i| i == 0 || i == n || lw[i].brk >= 1).collect();
    let neg = f32::MIN / 4.0;
    let mut dp = vec![vec![neg; m + 1]; n + 1];
    // 1 diagonal, 2 lyric word unheard, 3 heard word extra, 4 jump, 5 start, 6 line misheard
    let mut from = vec![vec![0u8; m + 1]; n + 1];
    let mut jump_from = vec![0usize; m + 1];
    // a whole line sung as heard words that are not its words but sound
    // a little alike and are as long (misheard), costs a little per word
    const SUB: f32 = 0.1;
    let syl = |t: &str| syllable_starts(t.trim()).len().max(1);
    let mut lsyl = vec![0usize; n + 1];
    for i in 0..n {
        lsyl[i + 1] = lsyl[i] + syl(&lw[i].text);
    }
    let mut hsyl = vec![0usize; m + 1];
    for j in 0..m {
        hsyl[j + 1] = hsyl[j] + syl(&heard[j].text);
    }
    let mut line_from = vec![0usize; n + 1];
    let mut last = 0;
    for i in 1..=n {
        line_from[i] = last;
        if bound[i] {
            last = i;
        }
    }
    let mut sub_from = vec![vec![0u32; m + 1]; n + 1];
    for j in 0..=m {
        for i in 0..=n {
            let mut best = if i == 0 { (0.0, 5u8) } else { (neg, 0u8) };
            if i > 0 && j > 0 {
                let d = dp[i - 1][j - 1] + pair(i - 1, j - 1);
                if d > best.0 {
                    best = (d, 1);
                }
            }
            if i > 0 {
                let u = dp[i - 1][j] - 1.0;
                if u > best.0 {
                    best = (u, 2);
                }
            }
            if j > 0 {
                let l = dp[i][j - 1] - if bound[i] { BETWEEN } else { 1.0 };
                if l > best.0 {
                    best = (l, 3);
                }
            }
            // (a whole text pasted as one line is not a misheard line)
            if i > 0 && bound[i] && j >= 2 && i - line_from[i] <= 60 {
                let st = line_from[i];
                let ls = (lsyl[i] - lsyl[st]) as f32;
                for j0 in j.saturating_sub(2 * (i - st) + 2)..=j - 2 {
                    let hs = (hsyl[j] - hsyl[j0]) as f32;
                    if hs < 0.6 * ls || hs > 1.6 * ls {
                        continue;
                    }
                    // (the more its letters sound alike, the less)
                    let lt: String = lp[st..i].concat();
                    let ht: String = hp[j0..j].concat();
                    let like = letters_likeness(&lt, &ht);
                    if like < 0.4 {
                        continue;
                    }
                    let v = dp[st][j0] - SUB * (j - j0) as f32 - 1.5 * (1.0 - like);
                    if v > best.0 {
                        best = (v, 6);
                        sub_from[i][j] = j0 as u32;
                    }
                }
            }
            dp[i][j] = best.0;
            from[i][j] = best.1;
        }
        // from the end of the best line to the start of another
        let Some(e) = (1..=n).filter(|i| bound[*i]).max_by(|a, b| dp[*a][j].total_cmp(&dp[*b][j])) else { continue };
        jump_from[j] = e;
        let v = dp[e][j] - JUMP;
        for s in (0..n).filter(|s| bound[*s] && *s != e) {
            if v > dp[s][j] {
                dp[s][j] = v;
                from[s][j] = 4;
            }
        }
        for i in 1..=n {
            let u = dp[i - 1][j] - 1.0;
            if u > dp[i][j] {
                dp[i][j] = u;
                from[i][j] = 2;
            }
        }
    }
    // the singing ends at the end of a line (before the lyrics' end costs a little)
    const EARLY_END: f32 = 2.0;
    let end = (1..=n).filter(|i| bound[*i]).max_by(|a, b| {
        let s = |i: usize| dp[i][m] - if i < n { EARLY_END } else { 0.0 };
        s(*a).total_cmp(&s(*b))
    });
    enum Step {
        Lyric(usize, Option<usize>),
        Heard(usize, bool),
        Jump,
        Sub(usize, usize, usize),
    }
    let mut steps = Vec::new();
    let (mut i, mut j) = (end.unwrap_or(n), m);
    loop {
        match from[i][j] {
            1 => {
                steps.push(Step::Lyric(i - 1, Some(j - 1)));
                i -= 1;
                j -= 1;
            }
            2 => {
                steps.push(Step::Lyric(i - 1, None));
                i -= 1;
            }
            3 => {
                steps.push(Step::Heard(j - 1, bound[i] && i > 0));
                j -= 1;
            }
            4 => {
                steps.push(Step::Jump);
                i = jump_from[j];
            }
            6 => {
                let (st, j0) = (line_from[i], sub_from[i][j] as usize);
                steps.push(Step::Sub(st, i, j0));
                i = st;
                j = j0;
            }
            _ => break,
        }
    }
    steps.reverse();
    // lyrics sung once through but their last lines not heard: still theirs
    let end_at = end.unwrap_or(n);
    if end_at < n && !steps.iter().any(|s| matches!(s, Step::Jump)) {
        steps.extend((end_at..n).map(|i| Step::Lyric(i, None)));
    }
    // the words sung: lyric words with the time of the heard word they match
    // (or misheard in the same place), and heard lines the lyrics don't have
    let stanza_brk = if stanzas { 2 } else { 1 };
    let mut out: Vec<Word> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    let mut fresh = false;
    let flush = |run: &mut Vec<usize>, out: &mut Vec<Word>, fresh: &mut bool| {
        if run.len() >= 4 {
            for (k, &h) in run.iter().enumerate() {
                let mut w = heard[h].clone();
                w.brk = if k == 0 { stanza_brk } else { w.brk.min(1) };
                out.push(w);
            }
            *fresh = true;
        }
        run.clear();
    };
    for st in steps {
        match st {
            Step::Lyric(i, h) => {
                flush(&mut run, &mut out, &mut fresh);
                let mut w = lw[i].clone();
                if let Some(h) = h {
                    w.start = heard[h].start;
                    w.end = heard[h].end;
                }
                if fresh && bound[i] && !out.is_empty() {
                    w.brk = w.brk.max(stanza_brk);
                }
                fresh = false;
                out.push(w);
            }
            Step::Heard(h, between) => {
                if between {
                    run.push(h);
                }
            }
            Step::Jump => {
                flush(&mut run, &mut out, &mut fresh);
                fresh = true;
            }
            Step::Sub(a, b, h) => {
                // the line starts where those words start; its words go on the voice
                flush(&mut run, &mut out, &mut fresh);
                for i in a..b {
                    let mut w = lw[i].clone();
                    if i == a {
                        w.start = heard[h].start;
                        w.end = heard[h].end;
                        if fresh && !out.is_empty() {
                            w.brk = w.brk.max(stanza_brk);
                        }
                    }
                    out.push(w);
                }
                fresh = false;
            }
        }
    }
    flush(&mut run, &mut out, &mut fresh);
    if out.is_empty() {
        return heard.to_vec();
    }
    if stanzas {
        out[0].brk = out[0].brk.max(2);
    }
    let mut lw = out;
    let n = lw.len();
    // words with no time: spread between their neighbours by their length
    let mut k = 0;
    while k < n {
        if lw[k].start >= 0.0 {
            k += 1;
            continue;
        }
        let a = k;
        while k < n && lw[k].start < 0.0 {
            k += 1;
        }
        let len = |w: &Word| w.text.chars().count() as f32 + 1.0;
        let total: f32 = lw[a..k].iter().map(len).sum();
        // (a missed word right after a heard one starts after that one's sound)
        let t0 = if a > 0 { if onsets.is_empty() { lw[a - 1].end.max(lw[a - 1].start + 0.1) } else { lw[a - 1].start + 0.1 } } else { (lw.get(k).map(|w| w.start).unwrap_or(0.0) - 0.3 * (k - a) as f32).max(0.0) };
        let t1 = lw.get(k).map(|w| w.start).unwrap_or(t0 + 0.3 * (k - a) as f32).max(t0 + 0.05 * (k - a) as f32);
        // (sung on from the word before, not spread over a solo up to the next)
        let syl_run: usize = lw[a..k].iter().map(|w| syllable_starts(w.text.trim()).len().max(1)).sum();
        let t1 = if a > 0 { t1.min(t0 + 0.6 * syl_run as f32 + 1.0) } else { t1 };
        let mut t = t0;
        for w in lw[a..k].iter_mut() {
            let d = (t1 - t0) * len(w) / total;
            w.start = t;
            w.end = t + d;
            t += d;
        }
        if !onsets.is_empty() {
            // the heard word before keeps a start for each of its syllables
            let lo = if a > 0 {
                let prev = &lw[a - 1];
                let n = syllable_starts(prev.text.trim()).len();
                onsets.iter().filter(|o| o.0 >= prev.start - 0.03).nth(n).map(|o| o.0 - 0.01).unwrap_or(t1)
            } else {
                t0 - 0.3
            };
            place_on_voice(&mut lw[a..k], lo, t1, onsets);
        }
    }
    // in order, each lasting until the next
    for i in 1..n {
        if lw[i].start < lw[i - 1].start + 0.01 {
            lw[i].start = lw[i - 1].start + 0.01;
        }
    }
    for i in 0..n {
        let next = lw.get(i + 1).map(|w| w.start);
        let w = &mut lw[i];
        if let Some(nx) = next {
            w.end = if w.end > w.start && w.end < nx { w.end } else { nx };
        }
        w.end = w.end.max(w.start + 0.05);
    }
    lw
}

/// Parts from the lyrics the person gave: each stanza is a part; a part name
/// written above it wins; otherwise the stanza that comes back most is the
/// chorus and other stanzas that come back right before it, the pre-chorus.
fn given_stanzas(ws: &[Word]) -> (Vec<(f32, Part)>, bool) {
    let mut st: Vec<(usize, usize, Option<Part>)> = Vec::new();
    for i in 0..ws.len() {
        if ws[i].brk >= 2 || i == 0 {
            let named = (ws[i].brk >= 10).then(|| Part::ALL.get((ws[i].brk - 10) as usize).copied()).flatten();
            st.push((i, ws.len(), named));
            let k = st.len();
            if k >= 2 {
                st[k - 2].1 = i;
            }
        }
    }
    let texts: Vec<Vec<String>> = st.iter().map(|(a, b, _)| ws[*a..*b].iter().map(|w| plain(&w.text)).filter(|w| !w.is_empty()).collect()).collect();
    // groups of alike stanzas
    let n = st.len();
    let mut group = vec![usize::MAX; n];
    let mut g = 0;
    for i in 0..n {
        if group[i] != usize::MAX {
            continue;
        }
        group[i] = g;
        for j in i + 1..n {
            if group[j] == usize::MAX && line_likeness(&texts[i], &texts[j]) >= 0.7 {
                group[j] = g;
            }
        }
        g += 1;
    }
    let count = |gg: usize| group.iter().filter(|x| **x == gg).count();
    let chorus = (0..g).filter(|gg| count(*gg) >= 2).max_by_key(|gg| count(*gg) * group.iter().zip(&texts).filter(|(x, _)| *x == gg).map(|(_, t)| t.len()).max().unwrap_or(0));
    let mut out = Vec::new();
    for k in 0..n {
        let part = match st[k].2 {
            Some(p) => p,
            None if Some(group[k]) == chorus => Part::Chorus,
            None if count(group[k]) >= 2 && k + 1 < n && Some(group[k + 1]) == chorus && (0..n).filter(|x| group[*x] == group[k]).all(|x| x + 1 < n && Some(group[x + 1]) == chorus) => Part::PreChorus,
            // a stanza that comes back right after each chorus ("traz, traz…")
            None if count(group[k]) >= 2 && (0..n).filter(|x| group[*x] == group[k]).all(|x| x > 0 && Some(group[x - 1]) == chorus) => Part::Bridge,
            // a last short stanza on its own ("Traz, traz") is the ending
            None if k + 1 == n && n > 1 && count(group[k]) == 1 && texts[k].len() <= 4 => Part::Outro,
            None => Part::Verse,
        };
        out.push((ws[st[k].0].start, part));
    }
    let named_chorus = st.iter().any(|s| s.2 == Some(Part::Chorus));
    (out, chorus.is_some() || named_chorus)
}

/// The song's parts: instrumental stretches (intro, solo, end), the chorus
/// where the words come back, verses for the rest; strophic songs (same
/// tune, new words) are split where the tune repeats.
pub fn find_sections(a: &Analysis) -> (Vec<Section>, bool) {
    let dur = a.duration.max(0.1);
    let beat = if a.tempo > 0.0 { 60.0 / a.tempo } else { 0.5 };
    let bar = beat * a.meter.max(1) as f32;
    let words: Vec<&Word> = a.words.iter().collect();
    let ws: Vec<Word> = words.iter().map(|w| (*w).clone()).collect();
    let lns = lines(&ws, bar);
    let texts: Vec<Vec<String>> = lns.iter().map(|(s, e)| ws[*s..*e].iter().map(|w| clean(&w.text)).filter(|w| !w.is_empty()).collect()).collect();
    let line_time = |i: usize| (ws[lns[i].0].start, ws[lns[i].1 - 1].end);

    // vocal stretches: from the voice level, or from the words when there is no level
    let mut runs = voiced_runs(&a.voice, (2.2 * bar).max(3.0));
    if runs.is_empty() && !lns.is_empty() {
        runs.push((line_time(0).0, line_time(lns.len() - 1).1));
    }
    // each line's chords, to tell lines apart that were heard a little
    // differently each time (only when the song has more than one chord pattern)
    let line_chords: Vec<Vec<(usize, bool)>> = (0..lns.len())
        .map(|i| {
            let (s, e) = line_time(i);
            let mut seq: Vec<(usize, bool)> = Vec::new();
            for c in a.chords.iter().filter(|c| c.end > s + 0.1 && c.start < e - 0.1) {
                if seq.last() != Some(&(c.root, c.minor)) {
                    seq.push((c.root, c.minor));
                }
            }
            seq
        })
        .collect();
    let pairs = (lns.len() * lns.len().saturating_sub(1) / 2).max(1);
    let same_pairs = (0..lns.len()).flat_map(|i| (i + 1..lns.len()).map(move |j| (i, j))).filter(|(i, j)| line_chords[*i] == line_chords[*j]).count();
    let chords_tell = same_pairs * 2 < pairs;
    let chords_of = if chords_tell { Some(&line_chords[..]) } else { None };
    // chorus lines: the block of lines that comes back most
    let mut line_part: Vec<Option<Part>> = vec![None; lns.len()];
    let block = repeated_block_with(&texts, chords_of);
    if let Some((len, starts)) = &block {
        for s in starts {
            for k in 0..*len {
                line_part[s + k] = Some(Part::Chorus);
            }
        }
    }
    let found = block.is_some();
    // how often the music comes back decides too: the first lines of the block
    // that never come back on their own are a pre-chorus, and lines alike to
    // the chorus later on (a last chorus sung differently) are chorus too
    let alike = |i: usize, j: usize| {
        let l = line_likeness(&texts[i], &texts[j]);
        l >= 0.6 || (l >= 0.4 && chords_of.is_some_and(|c| c[i].len() >= 2 && c[i] == c[j]))
    };
    if let Some((len, starts)) = &block {
        let (len, first) = (*len, starts[0]);
        let in_block = |j: usize| starts.iter().any(|s| j >= *s && j < s + len);
        let elsewhere = |k: usize| (0..lns.len()).filter(|j| !in_block(*j) && alike(first + k, *j)).count();
        // (and the last ones that never come back alone are what follows the chorus)
        let lead = (0..len).take_while(|k| elsewhere(*k) == 0).count();
        let trail = if lead < len { (lead..len).rev().take_while(|k| elsewhere(*k) == 0).count() } else { 0 };
        let mut core: Vec<usize> = (0..len).collect();
        if lead + trail < len && len - lead - trail >= 2 {
            core = (lead..len - trail).collect();
            for s in starts {
                for k in 0..lead {
                    line_part[s + k] = Some(Part::PreChorus);
                }
                for k in len - trail..len {
                    line_part[s + k] = Some(Part::Bridge);
                }
            }
        }
        // more chorus: free lines alike to two different chorus lines in their
        // order, within three lines, with what lies between them (one line
        // alike again and again, "la, la", is not enough)
        let chorus_like: Vec<Option<usize>> = (0..lns.len()).map(|j| if line_part[j].is_none() { core.iter().copied().find(|k| alike(first + k, j)) } else { None }).collect();
        let mut j = 0;
        while j < lns.len() {
            if let Some(kj) = chorus_like[j] {
                // the next line within three alike to a later chorus line
                if let Some(nx) = (j + 1..(j + 3).min(lns.len() - 1) + 1).find(|x| chorus_like[*x].is_some_and(|kx| kx > kj)) {
                    if (j..=nx).all(|x| line_part[x].is_none() || chorus_like[x].is_some()) {
                        for x in j..=nx {
                            line_part[x] = Some(Part::Chorus);
                        }
                    }
                    j = nx;
                    continue;
                }
            }
            j += 1;
        }
        // and a free line right after a chorus line that goes on with the
        // chorus in its order (the chorus's last line, sung once more at the end)
        let ks = |j: usize| -> Vec<usize> { core.iter().copied().filter(|k| alike(first + k, j)).collect() };
        for j in 1..lns.len() {
            if line_part[j].is_none() && line_part[j - 1] == Some(Part::Chorus) {
                let (before, now) = (ks(j - 1), ks(j));
                if before.iter().any(|kp| now.contains(&(kp + 1))) {
                    line_part[j] = Some(Part::Chorus);
                }
            }
        }
    }
    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
        for (i, t) in texts.iter().enumerate() {
            eprintln!("line {i:>2} {:>6.1} {:?} {}", line_time(i).0, line_part[i], t.join(" "));
        }
        eprintln!("chorus block {block:?}, chords tell lines apart: {chords_tell}");
    }
    // then, word by word (heard lines are often cut in odd places): the words
    // that end the stretches before a chorus and are alike in two or more of
    // them are the pre-chorus; those that begin the stretches after a chorus
    // ("la, la…") are the bridge
    let word_part: Vec<Option<Part>> = {
        let mut m = vec![None; ws.len()];
        for (i, (s, e)) in lns.iter().enumerate() {
            m[*s..*e].iter_mut().for_each(|x| *x = line_part[i]);
        }
        m
    };
    let in_chorus: Vec<bool> = word_part.iter().map(|p| p.is_some()).collect();
    let mut extra_parts: Vec<(f32, Part)> = Vec::new();
    if found {
        // stretches of words outside the chorus: (first, end, after a chorus, before one)
        let mut stretches: Vec<(usize, usize, bool, bool)> = Vec::new();
        let mut i = 0;
        while i < ws.len() {
            if in_chorus[i] {
                i += 1;
                continue;
            }
            let st = i;
            while i < ws.len() && !in_chorus[i] {
                i += 1;
            }
            // (right after / right before the chorus itself, not its pre-chorus)
            stretches.push((st, i, st > 0 && word_part[st - 1] == Some(Part::Chorus), i < ws.len() && word_part[i] == Some(Part::Chorus)));
        }
        let lyric_lines = ws.iter().any(|w| w.brk > 0);
        let words_of = |a: usize, b: usize| -> Vec<String> { ws[a..b].iter().map(|w| clean(&w.text)).collect() };
        const ALIKE: f32 = 0.7;
        // how many words two stretches share from their ends (or starts)
        let from_end = |x: (usize, usize), y: (usize, usize), tail: bool| -> (usize, usize) {
            let (mut p, mut q) = (words_of(x.0, x.1), words_of(y.0, y.1));
            if tail {
                p.reverse();
                q.reverse();
            }
            let (n, m) = (p.len().min(60), q.len().min(60));
            let mut dp = vec![vec![0usize; m + 1]; n + 1];
            for i in 1..=n {
                for j in 1..=m {
                    dp[i][j] = if p[i - 1] == q[j - 1] { dp[i - 1][j - 1] + 1 } else { dp[i - 1][j].max(dp[i][j - 1]) };
                }
            }
            let mut best = (0, 0);
            for i in 6..=n {
                for j in 6..=m {
                    let c = dp[i][j];
                    // (the last word of each counts: the stretch must end alike)
                    // (and its last words too: two verses that end alike
                    // before the same pre-chorus are not part of it)
                    // (words from the lyrics are the same each time: stricter)
                    let need = if lyric_lines { 5 } else { 4 };
                    let close = c - dp[i - 6][j] >= need && c - dp[i][j - 6] >= need;
                    if c >= 6 && close && c as f32 >= ALIKE * i.max(j) as f32 && p[i - 1] == q[j - 1] && i + j > best.0 + best.1 {
                        best = (i, j);
                    }
                }
            }
            best
        };
        for tail in [true, false] {
            let part = if tail { Part::PreChorus } else { Part::Bridge };
            let idx: Vec<usize> = (0..stretches.len()).filter(|k| if tail { stretches[*k].3 } else { stretches[*k].2 }).collect();
            let mut take = vec![0usize; stretches.len()];
            for (x, &ka) in idx.iter().enumerate() {
                for &kb in &idx[x + 1..] {
                    let (sa, sb) = (stretches[ka], stretches[kb]);
                    let (la, lb) = from_end((sa.0, sa.1), (sb.0, sb.1), tail);
                    take[ka] = take[ka].max(la);
                    take[kb] = take[kb].max(lb);
                }
            }
            for (k, n) in take.iter().enumerate() {
                let (st, en, _, _) = stretches[k];
                if *n == 0 || *n > en - st {
                    continue;
                }
                if tail {
                    // lyric lines given: the pre-chorus starts at a line
                    let mut c = en - n;
                    if lyric_lines {
                        if let Some(&(a, b)) = lns.iter().find(|(a, b)| *a < c && c < *b) {
                            c = if c - a < b - c { a } else { b.min(en - 1) };
                        }
                    }
                    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                        eprintln!("pre-chorus from word {} ({}) snapped to {} ({})", en - n, ws[en - n].text, c, ws[c].text);
                    }
                    extra_parts.push((ws[c].start, part));
                } else {
                    extra_parts.push((ws[st].start, part));
                    // the bridge goes on while the singing does (its last
                    // "la, la" was heard differently); after a pause, a verse
                    let mut n = *n;
                    while st + n < en && ws[st + n].start - ws[st + n - 1].end < bar {
                        n += 1;
                    }
                    if st + n + 6 <= en {
                        extra_parts.push((ws[st + n].start, Part::Verse));
                    }
                }
            }
        }
        if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
            eprintln!("pre-chorus and bridge cuts {extra_parts:?}");
        }
    }
    let blocks: Vec<(usize, Vec<usize>)> = block.iter().cloned().collect();

    // the singing cut into stanzas: chorus blocks, long pauses, and new
    // stanzas where the tune comes back (strophic songs)
    let mut cuts: Vec<(f32, Part)> = Vec::new(); // start of each sung stanza and its part
    // (a stanza under a heading, "Refrão:", is marked by its part instead of 2)
    let given = ws.iter().any(|w| w.brk >= 2);
    let mut found = found;
    if given {
        let (c, f) = given_stanzas(&ws);
        cuts = c;
        found = f;
    }
    for (i, _) in lns.iter().enumerate().filter(|_| !given) {
        let (s, _) = line_time(i);
        let prev_gap = if i == 0 { f32::MAX } else { s - line_time(i - 1).1 };
        let part = line_part[i].unwrap_or(Part::Verse);
        let starts_block = blocks.iter().any(|(_, st)| st.contains(&i));
        let changes = i == 0 || line_part[i] != line_part[i - 1] || starts_block;
        if changes || prev_gap > (2.2 * bar).max(3.0) {
            cuts.push((s, part));
        }
    }
    if !given && !extra_parts.is_empty() {
        // a bridge then a pre-chorus in one stretch: the bridge's verse cut
        // goes when the pre-chorus starts first
        cuts.retain(|c| !extra_parts.iter().any(|e| (e.0 - c.0).abs() < 0.5));
        cuts.extend(extra_parts.iter().copied());
        cuts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        // a verse cut inside a pre-chorus or a bridge goes
        let mut kept: Vec<(f32, Part)> = Vec::new();
        for c in cuts {
            if c.1 == Part::Verse && kept.last().is_some_and(|l| matches!(l.1, Part::PreChorus) && extra_parts.iter().all(|e| (e.0 - c.0).abs() > 0.01)) {
                continue;
            }
            kept.push(c);
        }
        cuts = kept;
    }
    // a verse stretch whose tune comes back (strophic songs, or two verses in
    // a row): new stanza at each repeat, on the word nearest to it
    if !given && !a.chroma.is_empty() && !cuts.is_empty() {
        let mut extra = Vec::new();
        let min_l = (4 * a.meter.max(1)).max(8);
        for k in 0..cuts.len() {
            if cuts[k].1 != Part::Verse {
                continue;
            }
            let s = cuts[k].0;
            let last_word = ws.iter().filter(|w| w.start < cuts.get(k + 1).map(|c| c.0).unwrap_or(f32::MAX)).map(|w| w.end).fold(s, f32::max);
            let (ba, bb) = (beat_at(a, s), beat_at(a, last_word) + 1);
            let rp = repeat_period(&a.chroma, ba, bb, min_l, a.meter.max(1));
            if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                eprintln!("stanza {s:.1}..{last_word:.1} beats {ba}..{bb} period {rp:?} beat {:.2}", a.chroma_t.get(ba + 1).unwrap_or(&0.0) - a.chroma_t.get(ba).unwrap_or(&0.0));
            }
            if let Some(l) = rp {
                let mut j = ba + l;
                while j + l / 2 < bb {
                    // the singer may speed up or slow down: line the repeat up with the
                    // first stanza's music within two bars
                    let m = a.meter.max(1);
                    let fit = |jj: usize| -> f32 {
                        let n = l.min(bb.saturating_sub(jj)).min(a.chroma.len().saturating_sub(jj)).max(1);
                        (0..n).map(|q| dot(&a.chroma[ba + q], &a.chroma[(jj + q).min(a.chroma.len() - 1)])).sum::<f32>() / n as f32
                    };
                    j = (j.saturating_sub(2 * m)..=(j + 2 * m).min(bb.saturating_sub(1))).max_by(|x, y| fit(*x).partial_cmp(&fit(*y)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(j);
                    let t = a.chroma_t[j.min(a.chroma_t.len() - 1)];
                    if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                        eprintln!("  repeat at beat {j} = {t:.1}s");
                    }
                    // the word starting nearest the repeat (within a bar)
                    // (a capital, or a held note before it, makes a word a likely start)
                    let looks = |i: usize| -> f32 {
                        let w = &ws[i];
                        let cap = w.text.trim_start().chars().next().is_some_and(|c| c.is_uppercase()) && clean(&w.text) != "i";
                        let held = if i > 0 { ((ws[i - 1].end - ws[i - 1].start) / beat).min(4.0) / 4.0 } else { 0.0 };
                        (if cap { 1.0 } else { 0.0 }) + 0.6 * held - 0.25 * (w.start - t).abs() / bar
                    };
                    if let Some(i) = (0..ws.len()).filter(|i| ws[*i].start > s + bar && (ws[*i].start - t).abs() < 2.0 * bar).max_by(|x, y| looks(*x).partial_cmp(&looks(*y)).unwrap_or(std::cmp::Ordering::Equal)) {
                        extra.push((ws[i].start, Part::Verse));
                    }
                    j += l;
                }
            }
        }
        cuts.extend(extra);
        cuts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        cuts.dedup_by(|b, a| (b.0 - a.0).abs() < 0.5);
    }

    // build the timeline: instrumental before, between and after the singing
    let mut secs: Vec<Section> = Vec::new();
    let sung_end = |t: f32| runs.iter().find(|r| r.0 <= t + 0.5 && r.1 >= t).map(|r| r.1);
    // the music after the singing starts with a bar (the last chord sung is
    // still the last line's), and never before the last word
    let after_singing = |stop: f32, end: f32| -> f32 {
        let last = ws.iter().map(|w| w.start).filter(|t| *t < end).fold(0.0, f32::max);
        let bar_line = a.beats.iter().skip(a.downbeat).step_by(a.meter.max(1)).copied().find(|b| *b >= stop - 0.5 * beat && *b > last + 0.3);
        bar_line.filter(|b| *b < end - bar).unwrap_or(stop.max(last + 0.06))
    };
    let first_sung = cuts.first().map(|c| c.0).or(runs.first().map(|r| r.0)).unwrap_or(dur);
    let sung = !cuts.is_empty() || !runs.is_empty();
    if sung && first_sung > 2.0 * beat {
        secs.push(Section { start: 0.0, end: first_sung, part: Part::Intro });
    }
    for (k, (s, part)) in cuts.iter().enumerate() {
        let next = cuts.get(k + 1).map(|c| c.0);
        let mut end = next.unwrap_or(dur);
        // a long quiet stretch before the next stanza is its own instrumental part
        let sing_end = sung_end(*s).unwrap_or(end).min(end);
        let last_word = ws.iter().filter(|w| w.start >= *s && w.start < end).map(|w| w.end).fold(*s, f32::max);
        let stop = sing_end.max(last_word);
        let from = after_singing(stop, end);
        if end - stop > 4.0 * bar.max(1.0) {
            secs.push(Section { start: *s, end: from, part: *part });
            let kind = if next.is_none() { Part::Outro } else if end - stop > 6.0 * bar { Part::Solo } else { Part::Instrumental };
            secs.push(Section { start: from, end, part: kind });
            continue;
        }
        if next.is_none() && dur - stop > 2.0 * bar.max(1.0) {
            end = from;
            secs.push(Section { start: *s, end, part: *part });
            secs.push(Section { start: end, end: dur, part: Part::Outro });
            continue;
        }
        secs.push(Section { start: *s, end, part: *part });
    }
    if secs.is_empty() {
        secs.push(Section { start: 0.0, end: dur, part: if a.words.is_empty() { Part::Instrumental } else { Part::Verse } });
    }
    // snap to beats, keep it contiguous from 0 to the end
    // (never past a word that starts the part: then the beat before it)
    for s in secs.iter_mut() {
        let orig = s.start;
        let mut st = snap(orig, &a.beats);
        if st > orig && ws.iter().any(|w| w.start >= orig - 0.05 && w.start < st) {
            st = a.beats.iter().copied().filter(|b| *b <= orig).last().unwrap_or(orig);
        }
        // nor before a word that belongs to the part before
        if st < orig && ws.iter().any(|w| w.start >= st - 0.05 && w.start < orig - 0.05) {
            st = orig - 0.05;
        }
        // words given but never heard may be placed past the end of the recording
        s.start = st.min(dur);
        s.end = snap(s.end, &a.beats);
    }
    secs[0].start = 0.0;
    let n = secs.len();
    secs[n - 1].end = dur;
    for i in 1..secs.len() {
        secs[i - 1].end = secs[i].start;
    }
    secs.retain(|s| s.end - s.start > 0.3);
    // what a dropped part held goes to the one before it (the first: to the one after)
    for i in 1..secs.len() {
        secs[i - 1].end = secs[i].start;
    }
    if let Some(first) = secs.first_mut() {
        first.start = 0.0;
    }
    if let Some(last) = secs.last_mut() {
        last.end = dur;
    }
    (merge_touching(secs), found)
}

/// Parts that join up into one: a chorus right after a chorus is one longer
/// chorus (the same for the pre-chorus and the parts without singing).
fn joins_up(p: Part) -> bool {
    matches!(p, Part::Chorus | Part::PreChorus | Part::Intro | Part::Outro | Part::Solo | Part::Instrumental)
}

fn merge_touching(secs: Vec<Section>) -> Vec<Section> {
    let mut merged: Vec<Section> = Vec::new();
    for s in secs {
        match merged.last_mut() {
            Some(l) if l.part == s.part && (l.end - s.start).abs() < 0.05 && joins_up(s.part) => l.end = s.end,
            _ => merged.push(s),
        }
    }
    merged
}

/// Mark `start..end` as `part`: sections inside it are replaced, the ones
/// it cuts are shortened.
pub fn set_part(secs: &mut Vec<Section>, start: f32, end: f32, part: Part) {
    let (start, end) = (start.min(end), start.max(end));
    if end - start < 0.2 {
        return;
    }
    let mut out = Vec::new();
    for s in secs.iter() {
        if s.end <= start || s.start >= end {
            out.push(s.clone());
            continue;
        }
        if s.start < start {
            out.push(Section { start: s.start, end: start, part: s.part });
        }
        if s.end > end {
            out.push(Section { start: end, end: s.end, part: s.part });
        }
    }
    out.push(Section { start, end, part });
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    // neighbours of the same part that touch become one (not verses)
    *secs = merge_touching(out);
}

/// Takes a part away: the part right before it (when they touch) grows over
/// its place, else the one right after it; with gaps on both sides it just goes.
pub fn remove_part(secs: &mut Vec<Section>, i: usize) {
    // the only part stays: words and chords outside every part are not written
    if i >= secs.len() || secs.len() == 1 {
        return;
    }
    let gone = secs.remove(i);
    if i > 0 && (gone.start - secs[i - 1].end).abs() < 0.05 {
        secs[i - 1].end = gone.end;
    } else if i < secs.len() && (secs[i].start - gone.end).abs() < 0.05 {
        secs[i].start = gone.start;
    }
}

/// What is held when a part is dragged in the Studio's timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartGrab {
    Start(usize),
    End(usize),
    Move(usize),
}

/// The shortest a part can be made by dragging (seconds).
pub const MIN_PART: f32 = 1.0;

/// The parts after dragging `grab` by `dt` seconds (from `orig`, the parts as
/// they were when the drag began). A part that touches the one dragged
/// follows it: it grows or shrinks so there is no gap and no overlap, but
/// never below `MIN_PART`. The song's two ends stay covered: moving the first part
/// right, or the last one left, only moves its inner edge. `snap` puts the edges that move on a beat.
pub fn drag_part(orig: &[Section], grab: PartGrab, dt: f32, dur: f32, snap: impl Fn(f32) -> f32) -> Vec<Section> {
    let mut s = orig.to_vec();
    let n = s.len();
    let grab = match grab {
        PartGrab::Move(0) | PartGrab::Start(0) if n == 1 => return s,
        PartGrab::Move(0) if dt > 0.0 => PartGrab::End(0),
        PartGrab::Move(i) if i + 1 == n && dt < 0.0 => PartGrab::Start(i),
        g => g,
    };
    let touch = |a: usize, b: usize| (orig[b].start - orig[a].end).abs() < 0.05;
    // how far left / right the edges may go
    let left_limit = |i: usize| -> f32 {
        if i == 0 {
            0.0
        } else if touch(i - 1, i) {
            orig[i - 1].start + MIN_PART
        } else {
            orig[i - 1].end
        }
    };
    let right_limit = |i: usize| -> f32 {
        if i + 1 >= n {
            dur
        } else if touch(i, i + 1) {
            orig[i + 1].end - MIN_PART
        } else {
            orig[i + 1].start
        }
    };
    let follow = |s: &mut Vec<Section>, i: usize| {
        if i > 0 && touch(i - 1, i) {
            s[i - 1].end = s[i].start;
        }
        if i + 1 < n && touch(i, i + 1) {
            s[i + 1].start = s[i].end;
        }
    };
    match grab {
        PartGrab::Start(i) if i < n => {
            let lo = left_limit(i);
            let hi = if i == 0 { orig[0].start } else { orig[i].end - MIN_PART }.max(lo);
            s[i].start = snap(orig[i].start + dt).clamp(lo, hi);
            follow(&mut s, i);
        }
        PartGrab::End(i) if i < n => {
            let hi = right_limit(i);
            let lo = if i + 1 == n { orig[i].end } else { orig[i].start + MIN_PART }.min(hi);
            s[i].end = snap(orig[i].end + dt).clamp(lo, hi);
            follow(&mut s, i);
        }
        PartGrab::Move(i) if i < n => {
            let len = orig[i].end - orig[i].start;
            // the snap may point the other way: the song's ends stay covered all the same
            let lo = if i + 1 == n { orig[i].start } else { left_limit(i) };
            let hi = if i == 0 { orig[0].start } else { right_limit(i) - len }.max(lo);
            let start = snap(orig[i].start + dt).clamp(lo, hi);
            s[i].start = start;
            s[i].end = start + len;
            follow(&mut s, i);
        }
        _ => {}
    }
    // no room between two very short parts: nothing moves
    let short = s.iter().zip(orig).any(|(new, old)| new.end - new.start < (old.end - old.start).min(MIN_PART) - 0.001);
    let past_the_end = s.last().zip(orig.last()).is_some_and(|(new, old)| new.end > dur.max(old.end) + 0.001);
    if short || past_the_end || s.windows(2).any(|w| w[0].end > w[1].start + 0.05) {
        return orig.to_vec();
    }
    s
}

// ------------------------------------------------------------ the chart

/// Section titles in order: "Verso 1", "Refrão", "Verso 2"…
pub fn section_titles(secs: &[Section], name: impl Fn(Part) -> String) -> Vec<String> {
    let multi = |p: Part| secs.iter().filter(|s| s.part == p).count() > 1;
    let mut count = std::collections::HashMap::new();
    secs.iter()
        .map(|s| {
            let n = count.entry(s.part).or_insert(0);
            *n += 1;
            if s.part.numbered() && multi(s.part) {
                format!("{} {}", name(s.part), n)
            } else {
                name(s.part)
            }
        })
        .collect()
}

/// The section a word belongs to: where it starts, give or take a moment
/// (section edges sit on beats, words start a little before or after them).
pub fn section_of(secs: &[Section], t: f32) -> Option<usize> {
    let t = t + 0.25;
    secs.iter().position(|s| t >= s.start && t < s.end).or_else(|| if secs.last().is_some_and(|s| t >= s.end) { Some(secs.len() - 1) } else { None })
}

/// Where the syllables of a sung word start (byte offsets, the first is 0):
/// each vowel group is a syllable, starting at the consonant before it
/// (two for "ch", "lh", "nh", "pr", "bl"… ).
pub fn syllable_starts(w: &str) -> Vec<usize> {
    const CLUSTERS: [&str; 22] = ["ch", "lh", "nh", "pr", "br", "tr", "cr", "dr", "fr", "gr", "vr", "pl", "bl", "cl", "fl", "gl", "tl", "th", "sh", "ph", "wh", "qu"];
    let ch: Vec<(usize, char)> = w.char_indices().collect();
    let is_v = |c: char| "aeiouyáéíóúâêôãõàèìòùüAEIOUYÁÉÍÓÚÂÊÔÃÕÀ".contains(c);
    let n = ch.len();
    let mut starts = vec![0];
    let mut k = 0;
    while k < n && !is_v(ch[k].1) {
        k += 1;
    }
    while k < n && is_v(ch[k].1) {
        k += 1;
    }
    loop {
        let c0 = k;
        while k < n && !is_v(ch[k].1) {
            k += 1;
        }
        if k >= n || k == c0 {
            break;
        }
        let mut st = k - 1;
        if k - c0 >= 2 {
            let pair: String = ch[k - 2..k].iter().map(|x| x.1).flat_map(char::to_lowercase).collect();
            if CLUSTERS.contains(&pair.as_str()) {
                st = k - 2;
            }
        }
        if ch[st].1.is_alphabetic() {
            starts.push(ch[st].0);
        } else if st + 1 < k {
            starts.push(ch[st + 1].0);
        }
        while k < n && is_v(ch[k].1) {
            k += 1;
        }
    }
    starts.dedup();
    starts
}

/// When each syllable of `w` is sung: (byte offset, time). The syllable
/// starts heard in the voice (`onsets`) are matched to the syllables in
/// order, near where an even spread would put them; a syllable with no
/// start heard goes between its neighbours. `until` is when the next word
/// starts, `after` when the last syllable before it was sung.
pub fn syllable_times(w: &Word, after: f32, until: Option<f32>, onsets: &[(f32, f32)]) -> Vec<(usize, f32)> {
    let syl = syllable_starts(w.text.trim());
    let n = syl.len();
    let end = until.map(|u| u.min(w.end.max(w.start + 0.05))).unwrap_or(w.end).max(w.start + 0.05);
    // the first syllable: the voice start nearest the word's start
    let t0 = onsets
        .iter()
        .filter(|o| o.0 >= (w.start - 0.1).max(after + 0.06) && o.0 <= (w.start + 0.15).min(end - 0.02))
        .min_by(|a, b| (a.0 - w.start).abs().total_cmp(&(b.0 - w.start).abs()))
        .map(|o| o.0)
        .unwrap_or(w.start);
    if n <= 1 {
        return vec![(0, t0)];
    }
    let dur = (end - t0).max(0.05);
    // short syllables first, a held word holds its last one
    let step = if dur > 0.3 * n as f32 + 0.3 { 0.22 } else { dur / n as f32 };
    let expect = |k: usize| t0 + k as f32 * step;
    let heard: Vec<(f32, f32)> = onsets.iter().copied().filter(|o| o.0 > t0 + 0.06 && o.0 < end - 0.03).collect();
    let cand: Vec<f32> = heard.iter().map(|o| o.0).collect();
    // best ordered matching of syllables 1..n to the starts heard: the even
    // spread is only a weak guess, a clear start left over costs more than a faint one
    const MISS: f32 = 0.3;
    let leave = |j: usize| 0.08 * (heard[j].1 / 5.0).clamp(0.3, 1.5);
    let (s, m) = (n - 1, cand.len());
    let mut cost = vec![vec![f32::MAX; m + 1]; s + 1];
    let mut from = vec![vec![0u8; m + 1]; s + 1];
    for j in 0..=m {
        cost[0][j] = if j == 0 { 0.0 } else { cost[0][j - 1] + leave(j - 1) };
    }
    for k in 1..=s {
        cost[k][0] = k as f32 * MISS;
        from[k][0] = 1;
        for j in 1..=m {
            let skip_start = cost[k][j - 1] + leave(j - 1);
            let skip_syl = cost[k - 1][j] + MISS;
            let take = cost[k - 1][j - 1] + 0.3 * (cand[j - 1] - expect(k)).abs();
            let (best, f) = if take <= skip_start && take <= skip_syl { (take, 2) } else if skip_syl <= skip_start { (skip_syl, 1) } else { (skip_start, 0) };
            cost[k][j] = best;
            from[k][j] = f;
        }
    }
    let mut times: Vec<Option<f32>> = vec![None; n];
    times[0] = Some(t0);
    let (mut k, mut j) = (s, m);
    while k > 0 {
        match from[k][j] {
            2 => {
                times[k] = Some(cand[j - 1]);
                k -= 1;
                j -= 1;
            }
            1 => k -= 1,
            _ => j -= 1,
        }
    }
    // syllables with no start heard: spread between the known ones
    let known: Vec<(usize, f32)> = times.iter().enumerate().filter_map(|(k, t)| t.map(|t| (k, t))).collect();
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let t = match times[k] {
            Some(t) => t,
            None => {
                let (pk, pt) = known.iter().rev().find(|x| x.0 < k).copied().unwrap_or((0, t0));
                match known.iter().find(|x| x.0 > k) {
                    Some(&(nk, nt)) => pt + (nt - pt) * (k - pk) as f32 / (nk - pk) as f32,
                    None => pt + (k - pk) as f32 * step.min((end - pt) / (n - pk) as f32),
                }
            }
        };
        out.push((syl[k], t));
    }
    out
}

fn section_of_exact(secs: &[Section], t: f32) -> Option<usize> {
    secs.iter().position(|s| t >= s.start && t < s.end).or_else(|| if secs.last().is_some_and(|s| t >= s.end) { Some(secs.len() - 1) } else { None })
}

/// A line of chords only, with rounds that are exactly the same written once and
/// counted: "[Am] [F] [Dm] [G] x3 [Am] [E]". Every chord stays: what differs follows.
pub fn chord_run(chords: &[String]) -> String {
    for p in 2..=chords.len() / 2 {
        let rounds = chords.chunks(p).take_while(|r| *r == &chords[..p]).count();
        if rounds >= 2 {
            let rest: String = chords[rounds * p..].iter().map(|c| format!(" {c}")).collect();
            return format!("{} x{rounds}{rest}", chords[..p].join(" "));
        }
    }
    chords.join(" ")
}

/// The chord chart: title, artist, key, tempo and time, then each part with
/// its lines and the chords placed before the word they fall on.
pub fn chart(a: &Analysis, title: &str, artist: &str, name: impl Fn(Part) -> String) -> String {
    let mut out = String::new();
    // (a title such as "Tema [Ao vivo]" is written so that it is read as one)
    out += crate::lyrics::song_text(if title.trim().is_empty() { "?" } else { title }, artist, "").trim_end();
    out.push('\n');
    if !a.chords.is_empty() {
        out += &format!("Key: {}\n", key_name(a.key));
    }
    if a.tempo > 0.0 {
        out += &format!("Tempo: {}\n", a.tempo.round() as i32);
    }
    out += &format!("Time: {}/4\n", a.meter.max(1));
    let beat = if a.tempo > 0.0 { 60.0 / a.tempo } else { 0.5 };
    let bar = beat * a.meter.max(1) as f32;
    let titles = section_titles(&a.sections, &name);
    // the person's lines stay whole: a line goes where its first word is
    let mut line_head: Vec<usize> = (0..a.words.len()).collect();
    if a.words.iter().any(|w| w.brk > 0) {
        for i in 1..a.words.len() {
            if a.words[i].brk == 0 {
                line_head[i] = line_head[i - 1];
            }
        }
    }
    // a word just before a part's edge belongs to it only if it starts a
    // phrase (a pause or a capital before it), not as the tail of the last line
    let word_section: Vec<Option<usize>> = (0..a.words.len())
        .map(|i| {
            let w = &a.words[i];
            let strict = section_of_exact(&a.sections, w.start);
            let near = section_of(&a.sections, w.start);
            let starts_phrase = i == 0 || w.start - a.words[i - 1].end > 0.2 || w.text.trim_start().chars().next().is_some_and(|c| c.is_uppercase()) || w.brk > 0;
            if near != strict && !starts_phrase { strict } else { near }
        })
        .collect();
    // a chord is written where it changes only: one still sounding from the
    // last line (or the last part) is not written again
    let mut last_chord: Option<String> = None;
    for (si, sec) in a.sections.iter().enumerate() {
        // a name with brackets would read as a chord
        out += &format!("\n{}:\n", titles[si].replace(['[', '{'], "(").replace([']', '}'], ")").trim_end_matches(':'));
        // chords sounding in this part (the one already sounding at its start too)
        let mut chords: Vec<(f32, String)> = a
            .chords
            .iter()
            .filter(|c| c.end > sec.start + 0.05 && c.start < sec.end - 0.05)
            .map(|c| (c.start.max(sec.start), chord_name(c, a.key)))
            .collect();
        chords.dedup_by(|b, a| a.1 == b.1);
        let in_sec: Vec<usize> = (0..a.words.len()).filter(|i| word_section[line_head[*i]] == Some(si)).collect();
        if in_sec.is_empty() {
            let line: Vec<String> = chords.iter().map(|c| format!("[{}]", c.1)).collect();
            if !line.is_empty() {
                out += &format!("{}\n", chord_run(&line));
                last_chord = chords.last().map(|c| c.1.clone());
            }
            continue;
        }
        // where each chord change falls: on the syllable being sung then
        // (a chord a little early belongs to the next word), every line
        // starting with the chord that sounds there
        let lines_idx = phrase_lines(&a.words, &in_sec, bar);
        let last_in_line: std::collections::HashSet<usize> = lines_idx.iter().filter_map(|l| l.last().copied()).collect();
        let lead = (0.3 * beat).clamp(0.12, 0.3);
        // (word, byte offset in it) -> (time, chord)
        let mut at: std::collections::BTreeMap<(usize, usize), (f32, String)> = std::collections::BTreeMap::new();
        let mut trailing: Vec<String> = Vec::new();
        // chords played while nobody sings (a gap of more than a bar between
        // words): written on a line of their own before the word that follows
        let mut gaps: std::collections::BTreeMap<usize, Vec<String>> = std::collections::BTreeMap::new();
        // every syllable of the part and when it is sung
        let mut syls: Vec<((usize, usize), f32)> = Vec::new();
        for (p, &i) in in_sec.iter().enumerate() {
            let until = in_sec.get(p + 1).map(|n| a.words[*n].start);
            let after = syls.last().map(|x| x.1).unwrap_or(f32::MIN);
            syls.extend(syllable_times(&a.words[i], after, until, &a.onsets).into_iter().map(|(off, t)| ((i, off), t)));
        }
        let syl_time: std::collections::HashMap<(usize, usize), f32> = syls.iter().copied().collect();
        // a syllable sung on the change (or pushed a little before it) takes it,
        // even in the middle of a word
        let early_win = (0.5 * beat).clamp(0.2, 0.35);
        for (t, c) in &chords {
            let tt = t + lead;
            let first_word = in_sec[0];
            let on_it = syls
                .iter()
                .filter(|(_, s)| *s >= t - early_win && *s <= t + 0.22)
                // a little early is likelier than late: singers push
                .min_by(|x, y| {
                    let d = |s: f32| if s < *t { (t - s) * 0.8 } else { s - t };
                    d(x.1).total_cmp(&d(y.1))
                })
                .map(|x| x.0);
            // nobody singing: before the first word, or after a word that has
            // ended, well before the next one, across a gap of more than a bar
            let in_gap = |prev_end: Option<f32>, next: usize| {
                let ns = a.words[next].start;
                ns - t > 2.0 * beat && prev_end.is_none_or(|e| tt >= e - 0.05 && ns - e > bar)
            };
            let slot = if let Some(k) = on_it {
                Some(k)
            } else {
                match in_sec.iter().rposition(|i| a.words[*i].start <= tt) {
                    None if in_gap(None, first_word) => {
                        gaps.entry(first_word).or_default().push(c.clone());
                        continue;
                    }
                    Some(p) if in_sec.get(p + 1).is_some_and(|n| in_gap(Some(a.words[in_sec[p]].end), *n)) => {
                        gaps.entry(in_sec[p + 1]).or_default().push(c.clone());
                        continue;
                    }
                    None => Some((first_word, 0)),
                    Some(p) => {
                        let i = in_sec[p];
                        let w = &a.words[i];
                        let next = in_sec.get(p + 1).copied();
                        let finished = tt >= w.end - 0.05;
                        // a change at the end of a line that leads into the next one
                        let into_next = last_in_line.contains(&i) && next.is_some_and(|n| a.words[n].start - tt < beat);
                        match next {
                            Some(n) if finished || into_next => Some((n, 0)),
                            None if finished && tt > w.end + beat => None,
                            // a held word: the syllable being held when the chord changes
                            _ => Some((i, syls.iter().filter(|x| x.0 .0 == i && x.1 <= tt).last().map(|x| x.0 .1).unwrap_or(0))),
                        }
                    }
                }
            };
            match slot {
                Some(mut k) => {
                    // two changes on one syllable: the later one goes to the next free one
                    if at.contains_key(&k) {
                        match syls.iter().position(|x| x.0 == k).and_then(|p| syls[p + 1..].iter().find(|x| !at.contains_key(&x.0))) {
                            Some(n) => k = n.0,
                            None => {
                                trailing.push(c.clone());
                                continue;
                            }
                        }
                    }
                    at.insert(k, (*t, c.clone()));
                }
                None => trailing.push(c.clone()),
            }
        }
        let sounding = |t: f32| a.chords.iter().find(|c| c.start <= t + 0.05 && t < c.end).map(|c| chord_name(c, a.key));
        for line in &lines_idx {
            let Some(&f) = line.first() else { continue };
            if at.contains_key(&(f, 0)) {
                continue;
            }
            let t0 = syl_time.get(&(f, 0)).copied().unwrap_or(a.words[f].start);
            // a change a hair after the line starts moves to its start (one on
            // a later syllable of the first word stays there)
            let early = at.range((f, 0)..(f, usize::MAX)).next().map(|(k, v)| (*k, v.clone())).filter(|(_, v)| v.0 - t0 < 0.12);
            match early {
                Some((k, v)) => {
                    at.remove(&k);
                    at.insert((f, 0), v);
                }
                None => {
                    if let Some(c) = sounding(t0) {
                        at.insert((f, 0), (t0, c));
                    }
                }
            }
        }
        for idx in lines_idx {
            if idx.is_empty() {
                continue;
            }
            let mut line = String::new();
            for (n, i) in idx.into_iter().enumerate() {
                if let Some(g) = gaps.get(&i) {
                    let g: Vec<String> = g.iter().filter(|c| last_chord.replace((*c).clone()).as_deref() != Some(c.as_str())).map(|c| format!("[{c}]")).collect();
                    if !g.is_empty() {
                        if n == 0 {
                            out += &format!("{}\n", chord_run(&g));
                        } else {
                            line += &format!("{} ", chord_run(&g));
                        }
                    }
                }
                let text = a.words[i].text.trim();
                let mut from = 0;
                for ((_, off), (_, c)) in at.range((i, 0)..(i, usize::MAX)) {
                    let off = (*off).min(text.len());
                    line += &text[from..off];
                    if last_chord.as_deref() != Some(c.as_str()) {
                        line += &format!("[{c}]");
                    }
                    last_chord = Some(c.clone());
                    from = off;
                }
                line += &text[from..];
                line.push(' ');
            }
            // words that alone on a line would read as the name of a part ("Coro",
            // "Final") show their chord again, or lose the colon that makes them one
            let mut line = line.trim_end().to_string();
            if crate::song::section_heading(&line, false).is_some() || crate::song::is_section_label(&line) {
                match &last_chord {
                    Some(c) => line = format!("[{c}]{line}"),
                    None => line = line.trim_end_matches(':').to_string(),
                }
            }
            out += &line;
            out.push('\n');
        }
        if !trailing.is_empty() {
            let line: Vec<String> = trailing.iter().map(|c| format!("[{c}]")).collect();
            out += &format!("{}\n", chord_run(&line));
            last_chord = trailing.last().cloned();
        }
    }
    out
}

// ------------------------------------------------------------ putting it together

/// Whisper sometimes stretches a word over a long stretch with no singing
/// (a solo after the line): a word ends where the voice goes quiet for a while.
pub fn trim_to_voice(mut words: Vec<Word>, voice_lv: &[f32]) -> Vec<Word> {
    let quiet_for = (0.8 / PEAK_DT) as usize;
    for w in words.iter_mut() {
        if w.end - w.start < 1.5 {
            continue;
        }
        let from = ((w.start + 0.3) / PEAK_DT) as usize;
        let to = ((w.end / PEAK_DT) as usize).min(voice_lv.len());
        let mut run = 0;
        for i in from..to {
            if voice_lv[i] < 0.1 {
                run += 1;
                if run >= quiet_for {
                    let end = (i + 1 - run) as f32 * PEAK_DT;
                    w.end = end.max(w.start + 0.3);
                    break;
                }
            } else {
                run = 0;
            }
        }
    }
    words
}

/// Is there a voice, or only what the separation leaves of the band? (0.2 % of
/// the recording's level measured without a singer, 37 % and more with one.)
/// Whisper writes "Thank you." over such a rest.
pub fn somebody_sings(mix: &[f32], voice: &[f32]) -> bool {
    // the loud moments of each: a song may be sung for a few lines only
    let loud = |x: &[f32]| {
        let pieces: Vec<f32> = x.chunks(4096).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
        percentile(&pieces, 0.98)
    };
    loud(voice) > 0.02 * loud(mix)
}

/// Analyse a song from its mix, its voice (if separated) and the sung words.
/// `mix` and `voice` are mono at `rate`.
pub fn analyse(mix: &[f32], voice: Option<&[f32]>, rate: u32, words: Vec<Word>) -> Analysis {
    analyse_with(mix, voice, rate, words, None)
}

/// `model`: the ChordMini model's chord chances for the recording, when it ran.
pub fn analyse_with(mix: &[f32], voice: Option<&[f32]>, rate: u32, words: Vec<Word>, model: Option<&FrameChords>) -> Analysis {
    let duration = mix.len() as f32 / rate.max(1) as f32;
    let voice = voice.filter(|v| somebody_sings(mix, v));
    let (tempo, beats) = detect_beats(mix, rate);
    // chords from the band without the voice when we have it
    let band: Vec<f32> = match voice {
        Some(v) => mix.iter().zip(v).map(|(m, v)| m - v).collect(),
        None => mix.to_vec(),
    };
    let cr = detect_chords_with(&band, rate, &beats, duration, model);
    let peaks = levels(mix, rate);
    let voice_lv = match voice {
        Some(v) => levels(v, rate),
        None => {
            // without separation: where the words are
            let mut lv = vec![0f32; peaks.len()];
            for w in &words {
                let (a, b) = ((w.start / PEAK_DT) as usize, ((w.end / PEAK_DT) as usize).min(lv.len()));
                for x in lv.iter_mut().take(b).skip(a) {
                    *x = 1.0;
                }
            }
            lv
        }
    };
    let words = if voice.is_some() { trim_to_voice(words, &voice_lv) } else { words };
    // each word on the syllable start heard in the voice
    let onsets = voice.map(|v| voice_onsets(v, rate)).unwrap_or_default();
    let mut words = words;
    undo_lateness(&mut words, &onsets);
    settle_on_voice(&mut words, &onsets);
    let mut a = Analysis {
        duration,
        tempo,
        beats,
        meter: cr.meter,
        downbeat: cr.downbeat,
        key: cr.key,
        chords: cr.spans,
        words,
        sections: Vec::new(),
        chorus_found: false,
        peaks,
        voice: voice_lv,
        chroma: cr.chroma,
        chroma_t: cr.chroma_t,
        onsets,
        part_names: Vec::new(),
    };
    let (secs, found) = find_sections(&a);
    a.sections = secs;
    a.chorus_found = found;
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correcting_the_key_transposes_the_chords_and_keeps_their_spelling() {
        let mut a = Analysis {
            key: (7, false),
            chords: vec![
                ChordSpan { start: 0.0, end: 1.0, root: 7, minor: false },
                ChordSpan { start: 1.0, end: 2.0, root: 4, minor: true },
            ],
            ..Default::default()
        };
        transpose(&mut a, 2);
        assert_eq!(a.key, (9, false));
        assert_eq!(a.chords.iter().map(|c| chord_name(c, a.key)).collect::<Vec<_>>(), ["A", "F#m"]);
        transpose(&mut a, -2);
        assert_eq!(a.key, (7, false));
        assert_eq!(a.chords.iter().map(|c| chord_name(c, a.key)).collect::<Vec<_>>(), ["G", "Em"]);
        transpose(&mut a, -1);
        assert_eq!(a.key, (6, false));
        assert_eq!(a.chords[0].root, 6);
    }

    #[test]
    fn the_relative_key_changes_the_key_and_not_the_chords() {
        let mut a = Analysis {
            key: (9, true),
            chords: vec![ChordSpan { start: 0.0, end: 1.0, root: 9, minor: true }],
            ..Default::default()
        };
        relative_key(&mut a);
        assert_eq!(a.key, (0, false));
        assert_eq!(a.chords[0].root, 9);
        relative_key(&mut a);
        assert_eq!(a.key, (9, true));
    }

    #[test]
    fn doubling_the_tempo_adds_the_beats_between_and_keeps_the_downbeat() {
        let mut a = Analysis { tempo: 100.0, duration: 4.0, beats: vec![0.0, 0.6, 1.2, 1.8], downbeat: 1, ..Default::default() };
        double_tempo(&mut a);
        assert_eq!(a.tempo, 200.0);
        assert_eq!(a.downbeat, 2);
        assert_eq!(a.beats.len(), 8);
        assert!((a.beats[1] - 0.3).abs() < 1e-4);
        assert!((a.beats[7] - 2.1).abs() < 1e-4);
        let mut one = Analysis { tempo: 90.0, duration: 1.0, beats: vec![0.2], ..Default::default() };
        double_tempo(&mut one);
        assert_eq!(one.beats.len(), 2);
    }

    #[test]
    fn halving_the_tempo_keeps_every_other_beat() {
        let mut a = Analysis { tempo: 168.0, duration: 3.0, beats: vec![0.0, 0.357, 0.714, 1.071, 1.429], downbeat: 0, ..Default::default() };
        halve_tempo(&mut a);
        assert_eq!(a.tempo, 84.0);
        assert_eq!(a.beats, vec![0.0, 0.714, 1.429]);
    }

    #[test]
    fn nudging_and_meter_stay_in_range() {
        let mut a = Analysis { tempo: 99.6, meter: 4, ..Default::default() };
        nudge_tempo(&mut a, 1.0);
        assert_eq!(a.tempo, 101.0);
        nudge_tempo(&mut a, -1.0);
        assert_eq!(a.tempo, 100.0);
        let mut low = Analysis { tempo: 20.0, ..Default::default() };
        nudge_tempo(&mut low, -5.0);
        assert_eq!(low.tempo, 20.0);
        set_meter(&mut a, 3);
        assert_eq!(a.meter, 3);
        set_meter(&mut a, 0);
        assert_eq!(a.meter, 3);
    }

    /// A synthetic song: plucked triads with harmonics and a click on each beat.
    fn synth(chords: &[(usize, bool)], beats_per_chord: usize, bpm: f32, rate: u32) -> Vec<f32> {
        let beat = 60.0 / bpm;
        let n = (chords.len() * beats_per_chord) as f32 * beat;
        let len = (n * rate as f32) as usize;
        let mut x = vec![0f32; len];
        for (ci, (root, minor)) in chords.iter().enumerate() {
            let notes = [*root as f32, *root as f32 + if *minor { 3.0 } else { 4.0 }, *root as f32 + 7.0];
            for b in 0..beats_per_chord {
                let t0 = ((ci * beats_per_chord + b) as f32 * beat * rate as f32) as usize;
                let dur = (beat * rate as f32) as usize;
                for (k, nn) in notes.iter().enumerate() {
                    let f = 130.81 * 2f32.powf(nn / 12.0);
                    for i in 0..dur.min(len - t0) {
                        let t = i as f32 / rate as f32;
                        let env = (-t * 3.0).exp();
                        let mut v = 0.0;
                        for h in 1..5 {
                            v += (2.0 * std::f32::consts::PI * f * h as f32 * t).sin() / h as f32;
                        }
                        x[t0 + i] += 0.12 * env * v * if k == 0 { 1.2 } else { 1.0 };
                    }
                }
                // bass note on the root
                let fb = 65.41 * 2f32.powf(*root as f32 / 12.0);
                for i in 0..dur.min(len - t0) {
                    let t = i as f32 / rate as f32;
                    x[t0 + i] += 0.15 * (-t * 2.0).exp() * (2.0 * std::f32::consts::PI * fb * t).sin();
                }
                // click
                for i in 0..200.min(len - t0) {
                    x[t0 + i] += 0.3 * (1.0 - i as f32 / 200.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
                }
            }
        }
        x
    }

    #[test]
    fn finds_tempo_and_chords_of_a_synthetic_song() {
        let rate = 22_050;
        // C G Am F, twice, one bar of 4 each, 100 BPM
        let seq = [(0, false), (7, false), (9, true), (5, false), (0, false), (7, false), (9, true), (5, false)];
        let x = synth(&seq, 4, 100.0, rate);
        let (tempo, beats) = detect_beats(&x, rate);
        assert!((tempo - 100.0).abs() < 4.0, "tempo {tempo}");
        let dur = x.len() as f32 / rate as f32;
        let cr = detect_chords(&x, rate, &beats, dur);
        let (chords, key, meter) = (cr.spans, cr.key, cr.meter);
        let names: Vec<String> = chords.iter().map(|c| chord_name(c, key)).collect();
        let mut seen = names.clone();
        seen.dedup();
        assert_eq!(&seen[..4], &["C", "G", "Am", "F"], "{names:?}");
        assert_eq!(key, (0, false));
        assert_eq!(meter, 4);
    }

    fn w(text: &str, start: f32) -> Word {
        Word { text: text.into(), start, end: start + 0.4, brk: 0 }
    }

    fn sung(lines: &[&str], start: f32, line_gap: f32) -> (Vec<Word>, f32) {
        let mut out = Vec::new();
        let mut t = start;
        for l in lines {
            for (i, word) in l.split_whitespace().enumerate() {
                let txt = if i == 0 { word.to_string() } else { word.to_lowercase() };
                out.push(w(&txt, t));
                t += 0.5;
            }
            t += line_gap;
        }
        (out, t)
    }

    #[test]
    fn the_lines_that_come_back_are_the_chorus() {
        let verse1 = ["Walking down the road today", "Thinking of the things I say", "Every step another way", "Nothing ever wants to stay"];
        let chorus = ["Sing it loud and sing it high", "Underneath the open sky"];
        let verse2 = ["Morning comes and light is new", "All the colours coming through", "Something old and something blue", "Every road comes back to you"];
        let mut words = Vec::new();
        let mut t = 8.0;
        for block in [&verse1[..], &chorus[..], &verse2[..], &chorus[..]] {
            let (ws, end) = sung(block, t, 1.4);
            words.extend(ws);
            t = end + 3.0;
        }
        let dur = t + 6.0;
        let beats: Vec<f32> = (0..(dur * 2.0) as usize).map(|i| i as f32 * 0.5).collect();
        let a = Analysis { duration: dur, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
        let (secs, found) = find_sections(&a);
        assert!(found);
        let parts: Vec<Part> = secs.iter().map(|s| s.part).collect();
        assert_eq!(parts.first(), Some(&Part::Intro), "{secs:?}");
        assert_eq!(parts.iter().filter(|p| **p == Part::Chorus).count(), 2, "{secs:?}");
        assert!(parts.iter().filter(|p| **p == Part::Verse).count() >= 2, "{secs:?}");
        // the chorus is found where its words are
        let ch = secs.iter().find(|s| s.part == Part::Chorus).unwrap();
        let first_chorus_word = a.words.iter().find(|w| w.text == "Sing").unwrap();
        assert!((ch.start - first_chorus_word.start).abs() < 1.0, "{ch:?}");
    }

    #[test]
    fn stanzas_nobody_heard_do_not_run_past_the_end() {
        let (heard, end) = sung(&["Walking down the road today", "Thinking of the things I say"], 2.0, 1.0);
        let unheard = ["Morning comes and light is new\nAll the colours coming through", "Nobody knows where rivers go\nUnder bridges made of snow", "Seven birds upon a wire\nWaiting for the winter fire"];
        let lyrics = format!("Walking down the road today\nThinking of the things I say\n\n{}", unheard.join("\n\n"));
        let beats: Vec<f32> = (0..(end * 2.0) as usize).map(|i| i as f32 * 0.5).collect();
        let a = Analysis { duration: end, tempo: 120.0, beats, meter: 4, words: fit_lyrics(&heard, &lyrics), ..Default::default() };
        let (secs, _) = find_sections(&a);
        assert!(secs.iter().all(|s| s.start < s.end && s.end <= end), "{end}: {secs:?}");
        assert_eq!(secs.last().unwrap().end, end);
        let song = chart(&Analysis { sections: secs, ..a }, "T", "A", |p| format!("{p:?}"));
        assert!(song.contains("Waiting for the winter"), "{song}");
    }

    #[test]
    fn what_comes_back_before_and_after_the_chorus() {
        // verse, pre-chorus, chorus, a short tag after it; twice; then the
        // chorus once more at the end
        let verse1 = ["Walking down the road today", "Thinking of the things I say"];
        let verse2 = ["Morning comes and light is new", "All the colours coming through"];
        let pre = ["Hold on hold on we are almost there", "Hold on the night is cold out there"];
        let chorus = ["Sing it loud and sing it high", "Underneath the open sky", "Every heart will learn to fly", "Never ever say goodbye"];
        let tag = ["Oh oh oh yeah oh oh oh", "Oh oh oh yeah oh oh oh"];
        let end = chorus;
        let mut words = Vec::new();
        let mut t = 8.0;
        let mut at: Vec<(Part, f32)> = Vec::new();
        for (part, block) in [(Part::Verse, &verse1[..]), (Part::PreChorus, &pre[..]), (Part::Chorus, &chorus[..]), (Part::Bridge, &tag[..]), (Part::Verse, &verse2[..]), (Part::PreChorus, &pre[..]), (Part::Chorus, &chorus[..]), (Part::Bridge, &tag[..]), (Part::Chorus, &end[..])] {
            at.push((part, t));
            let (ws, e) = sung(block, t, 1.4);
            words.extend(ws);
            t = e + 1.0;
            if part == Part::Bridge {
                t += 10.0;
            }
        }
        let dur = t + 6.0;
        let beats: Vec<f32> = (0..(dur * 2.0) as usize).map(|i| i as f32 * 0.5).collect();
        let a = Analysis { duration: dur, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
        let (secs, found) = find_sections(&a);
        assert!(found);
        // each part is found where it was sung
        for (part, t) in &at {
            let s = secs.iter().find(|s| s.start <= t + 0.6 && s.end > t + 0.6).unwrap();
            assert_eq!(s.part, *part, "at {t}: {secs:?}");
        }
    }

    #[test]
    fn a_fast_or_slow_beat_is_not_heard_at_another_speed() {
        for bpm in [66.0, 84.0, 168.0] {
            let x = synth(&[(9, true), (5, false), (0, false), (7, false)].repeat(4), 4, bpm, 22_050);
            let (tempo, _) = detect_beats(&x, 22_050);
            assert!((tempo - bpm).abs() <= 0.5, "{bpm} heard as {tempo}");
        }
    }

    #[test]
    fn the_tempo_is_not_rounded_to_the_step_of_the_search() {
        for bpm in [84.0, 97.0, 110.0, 126.0, 133.0, 140.0] {
            let x = synth(&[(9, true), (5, false), (0, false), (7, false)].repeat(4), 4, bpm, 22_050);
            let (tempo, _) = detect_beats(&x, 22_050);
            assert!((tempo - bpm).abs() <= 0.5, "{bpm} heard as {tempo}");
        }
    }

    #[test]
    fn words_written_late_go_back_to_where_they_are_sung() {
        // sung at uneven moments, with a second syllable in some words
        let sung: Vec<f32> = (0..24).map(|i| 5.0 + i as f32 * 0.6 + [0.0, 0.07, -0.05, 0.11][i % 4]).collect();
        let mut on: Vec<(f32, f32)> = sung.iter().map(|t| (*t, 5.0)).collect();
        on.extend(sung.iter().step_by(3).map(|t| (t + 0.19, 3.0)));
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        let late = |by: f32, n: usize| -> Vec<Word> { sung[..n].iter().enumerate().map(|(i, t)| w("la", t + by + [0.02, -0.02, 0.01][i % 3])).collect() };
        let off = |ws: &[Word]| ws.iter().zip(&sung).map(|(w, t)| (w.start - t).abs()).fold(0.0, f32::max);
        let mut ws = late(0.26, 24);
        undo_lateness(&mut ws, &on);
        assert!(off(&ws) < 0.05, "{}", off(&ws));
        // right already, or too few to tell: left alone
        for mut ws in [late(0.0, 24), late(0.26, 4)] {
            let before = ws.clone();
            undo_lateness(&mut ws, &on);
            assert!(ws.iter().zip(&before).all(|(a, b)| a.start == b.start));
        }
    }

    #[test]
    fn a_word_written_just_after_the_voice_is_not_thrown_away() {
        // the voice is heard from 1 s to 2 s
        let lv: Vec<f32> = (0..200).map(|i| if (20..40).contains(&i) { 0.8 } else { 0.0 }).collect();
        let word = |t: &str, a: f32, b: f32| Word { text: t.into(), start: a, end: b, brk: 0 };
        let kept = sung_words(vec![word("my", 1.2, 1.6), word(".", 1.6, 1.7), word("darling.", 2.3, 2.35), word("Thanks", 6.0, 6.5)], &lv);
        assert_eq!(kept.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["my", "darling."]);
    }

    #[test]
    fn the_last_word_sung_stays_in_its_part_and_the_solo_starts_on_a_bar() {
        // 120 BPM: bars of 2 s; sung from 4 s to 13 s, then nobody
        let mut words: Vec<Word> = (0..18).map(|i| w("la", 4.0 + i as f32 * 0.5)).collect();
        words.push(Word { text: "fim".into(), start: 12.96, end: 13.01, brk: 0 });
        let a = Analysis {
            duration: 40.0,
            tempo: 120.0,
            meter: 4,
            beats: (0..80).map(|i| i as f32 * 0.5).collect(),
            chords: vec![ChordSpan { start: 0.0, end: 14.0, root: 0, minor: false }, ChordSpan { start: 14.0, end: 40.0, root: 9, minor: true }],
            words,
            ..Default::default()
        };
        let (secs, _) = find_sections(&a);
        assert_eq!(secs.last().map(|s| (s.part, s.start)), Some((Part::Outro, 14.0)), "{secs:?}");
        let t = chart(&Analysis { sections: secs, ..a }, "x", "", |p| p.name().to_string());
        assert!(t.contains("fim\n") && t.trim_end().ends_with(":\n[Am]"), "{t}");
    }

    #[test]
    fn a_recording_nobody_sings_in_is_one_instrumental_part() {
        let mix = synth(&[(9, true), (5, false), (0, false), (7, false)].repeat(3), 4, 100.0, 22_050);
        // what the separation leaves of the band is not a voice
        let left: Vec<f32> = mix.iter().enumerate().map(|(i, v)| if (i / 40_000) % 2 == 0 { v * 0.003 } else { 0.0 }).collect();
        assert!(!somebody_sings(&mix, &left));
        let a = analyse_with(&mix, Some(&left), 22_050, Vec::new(), None);
        assert_eq!(a.sections.iter().map(|s| s.part).collect::<Vec<_>>(), [Part::Instrumental]);
        // a quiet singer is one
        let sung: Vec<f32> = mix.iter().map(|v| v * 0.1).collect();
        assert!(somebody_sings(&mix, &sung));
    }

    #[test]
    fn a_word_goes_to_the_start_beside_it_even_when_the_one_before_lost_a_syllable() {
        // "to-night my": only one start was heard for "tonight"
        let mut ws = vec![w("tonight,", 30.59), w("my", 31.27)];
        settle_on_voice(&mut ws, &[(30.59, 5.0), (31.21, 5.0), (31.8, 5.0)]);
        assert_eq!(ws[1].start, 31.21);
    }

    #[test]
    fn a_word_does_not_start_on_its_own_second_syllable() {
        // measured: "esta noite" sung at 27.14 and 27.86, "muda de" at 48.57 and
        // 49.29, "dorme na" at 14.29 and 15.00 (a consonant, then its vowel)
        let settled = |words: &[(&str, f32)], on: &[f32]| {
            let mut ws: Vec<Word> = words.iter().map(|(t, s)| w(t, *s)).collect();
            settle_on_voice(&mut ws, &on.iter().map(|t| (*t, 5.0)).collect::<Vec<_>>());
            ws.iter().map(|w| w.start).collect::<Vec<_>>()
        };
        assert_eq!(settled(&[("esta", 27.29), ("noite.", 28.07)], &[27.14, 27.26, 27.37, 27.84, 28.17])[1], 27.84);
        assert_eq!(settled(&[("muda", 48.73), ("de", 49.35)], &[48.56, 48.82, 49.26, 50.0]), [48.56, 49.26]);
        assert_eq!(settled(&[("dorme", 14.43), ("na", 15.07)], &[14.28, 14.37, 14.99, 15.1])[1], 14.99);
        // a word whose other syllables are heard after it stays
        assert_eq!(settled(&[("a", 10.0), ("noite", 10.6)], &[10.0, 10.3, 10.6, 10.9])[1], 10.6);
    }

    #[test]
    fn words_sit_on_the_syllables_sung() {
        let w = |t: &str, s: f32, e: f32| Word { text: t.into(), start: s, end: e, brk: 0 };
        // heard a little late and a little early; the voice starts each syllable
        let mut ws = vec![w("Se", 1.2, 1.4), w("fores", 1.45, 2.0), w("tu", 2.05, 2.3)];
        let on = [(1.0, 5.0), (1.5, 5.0), (1.75, 4.0), (2.15, 5.0)];
        settle_on_voice(&mut ws, &on);
        assert_eq!(ws.iter().map(|w| w.start).collect::<Vec<_>>(), vec![1.0, 1.5, 2.15]);
        assert!(ws[0].end <= ws[1].start && ws[1].end <= ws[2].start);
        // never onto the last syllable of the word before ("fo-res": 1.5 and 1.75)
        let mut ws = vec![w("fores", 1.5, 1.9), w("tu", 1.95, 2.3)];
        settle_on_voice(&mut ws, &[(1.5, 5.0), (1.75, 5.0)]);
        assert_eq!(ws[1].start, 1.95);
    }

    #[test]
    fn lyric_words_not_heard_go_where_the_voice_sings_them() {
        // heard: "canta" and "Marília"; the lyrics have "canta ao Marília"
        let w = |t: &str, s: f32, e: f32| Word { text: t.into(), start: s, end: e, brk: 0 };
        let heard = vec![w("canta", 10.0, 10.5), w("Marília", 11.0, 12.0)];
        let on = [(10.0, 5.0), (10.3, 4.0), (10.7, 5.0), (11.0, 5.0)];
        let got = fit_lyrics_on(&heard, "canta ao Marília", &on);
        assert_eq!(got.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec!["canta", "ao", "Marília"]);
        // "ao" on the voice's start at 10.7, not halfway by its letters
        assert!((got[1].start - 10.7).abs() < 0.01, "{got:?}");
        // without the voice, as before: spread between its neighbours
        let old = fit_lyrics(&heard, "canta ao Marília");
        assert!(old[1].start > 10.4 && old[1].start < 11.0, "{old:?}");
    }

    #[test]
    fn a_chorus_given_once_is_sung_each_time() {
        // the lyrics give the chorus once; it is sung twice, misheard the
        // second time ("cantar" for "contar"), with a line the lyrics lack
        let w = |t: &str, s: f32| Word { text: t.into(), start: s, end: s + 0.4, brk: 0 };
        let mut heard = Vec::new();
        let mut t = 1.0;
        let say = |line: &str, heard: &mut Vec<Word>, t: &mut f32| {
            for x in line.split_whitespace() {
                heard.push(w(x, *t));
                *t += 0.5;
            }
            *t += 1.0;
        };
        say("o barco desce o rio devagar", &mut heard, &mut t);
        say("a lua acende a serra inteira", &mut heard, &mut t);
        say("vem comigo ver o mar", &mut heard, &mut t);
        say("sempre a contar estrelas", &mut heard, &mut t);
        say("o vento leva a voz do norte", &mut heard, &mut t);
        say("vem comigo ver o mar", &mut heard, &mut t);
        say("sempre a cantar estrelas", &mut heard, &mut t);
        say("dança dança roda roda gira", &mut heard, &mut t);
        let lyrics = "O barco desce o rio devagar\nA lua acende a serra inteira\nVem comigo ver o mar\nSempre a contar estrelas\nO vento leva a voz do norte";
        let got = fit_lyrics(&heard, lyrics);
        let text: Vec<&str> = got.iter().map(|w| w.text.as_str()).collect();
        let s = text.join(" ");
        // the chorus comes back with the lyrics' words, the line not in them as heard
        assert_eq!(s.matches("Vem comigo ver o mar Sempre a contar estrelas").count(), 2, "{s}");
        assert!(s.ends_with("dança dança roda roda gira"), "{s}");
        // in time order
        assert!(got.windows(2).all(|p| p[0].start < p[1].start), "{got:?}");
        // one block of lyrics: no stanzas from it, the parts come from what repeats
        assert!(got.iter().all(|w| w.brk <= 1));
    }

    #[test]
    fn a_part_the_person_named() {
        let w = |t: &str, s: f32| Word { text: t.into(), start: s, end: s + 0.8, brk: 0 };
        let words = vec![w("Sol", 1.0), w("nasceu", 2.0), w("Ah", 9.0), w("ah", 10.0)];
        let beats: Vec<f32> = (0..40).map(|i| i as f32 * 0.5).collect();
        let mut a = Analysis { duration: 16.0, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
        a.sections = vec![Section { start: 0.0, end: 8.0, part: Part::Verse }, Section { start: 8.0, end: 16.0, part: Part::Verse }];
        a.part_names = vec!["Interlúdio".into()];
        set_part(&mut a.sections, 8.0, 16.0, Part::Custom(0));
        let t = chart(&a, "x", "", |p| p.title(&a.part_names, |n| n.to_string()));
        assert!(t.contains("Interlúdio:\nAh ah"), "{t}");
        assert!(t.contains("Verso:\nSol nasceu"), "{t}");
    }

    #[test]
    fn lyrics_with_part_names_keep_them() {
        // every stanza under a heading: the headings give the parts
        let heard: Vec<Word> = "um dois três quatro cinco seis sete oito nove dez onze doze".split(' ').enumerate().map(|(i, t)| Word { text: t.into(), start: 2.0 + i as f32 * 2.0, end: 3.5 + i as f32 * 2.0, brk: 0 }).collect();
        let lyrics = "Verso 1:\num dois três\n\nPré-Refrão:\nquatro cinco seis\n\nRefrão:\nsete oito nove\n\nPonte:\ndez onze doze\n";
        let words = fit_lyrics(&heard, lyrics);
        let beats: Vec<f32> = (0..60).map(|i| i as f32 * 0.5).collect();
        let a = Analysis { duration: 28.0, tempo: 120.0, beats, meter: 4, words, ..Default::default() };
        let (secs, _) = find_sections(&a);
        let parts: Vec<Part> = secs.iter().map(|s| s.part).filter(|p| *p != Part::Intro && *p != Part::Outro).collect();
        assert_eq!(parts, vec![Part::Verse, Part::PreChorus, Part::Chorus, Part::Bridge], "{secs:?}");
    }

    #[test]
    fn marking_a_range_replaces_and_cuts_parts() {
        let mut secs = vec![Section { start: 0.0, end: 10.0, part: Part::Intro }, Section { start: 10.0, end: 30.0, part: Part::Verse }, Section { start: 30.0, end: 40.0, part: Part::Outro }];
        set_part(&mut secs, 20.0, 35.0, Part::Chorus);
        let got: Vec<(f32, f32, Part)> = secs.iter().map(|s| (s.start, s.end, s.part)).collect();
        assert_eq!(got, vec![(0.0, 10.0, Part::Intro), (10.0, 20.0, Part::Verse), (20.0, 35.0, Part::Chorus), (35.0, 40.0, Part::Outro)]);
    }

    #[test]
    fn chart_puts_chords_before_their_words() {
        let words = vec![w("Amazing", 1.0), w("grace", 2.0), w("how", 3.0), w("sweet", 4.0)];
        let a = Analysis {
            duration: 6.0,
            tempo: 60.0,
            meter: 3,
            key: (7, false),
            chords: vec![ChordSpan { start: 0.0, end: 2.9, root: 7, minor: false }, ChordSpan { start: 2.9, end: 6.0, root: 0, minor: false }],
            words,
            sections: vec![Section { start: 0.0, end: 6.0, part: Part::Verse }],
            ..Default::default()
        };
        let t = chart(&a, "Graça", "Alguém", |p| p.name().to_string());
        assert!(t.starts_with("Graça\nAlguém\nKey: G\nTempo: 60\nTime: 3/4\n"), "{t}");
        assert!(t.contains("Verso:\n[G]Amazing grace [C]how sweet\n"), "{t}");
        let parsed = crate::song::parse(&t);
        assert_eq!(parsed.meta.title, "Graça");
        assert_eq!(parsed.sections(), vec!["Verso"]);
    }

    #[test]
    fn verses_are_numbered_only_when_there_are_several() {
        let secs = vec![Section { start: 0.0, end: 1.0, part: Part::Verse }, Section { start: 1.0, end: 2.0, part: Part::Chorus }, Section { start: 2.0, end: 3.0, part: Part::Verse }];
        assert_eq!(section_titles(&secs, |p| p.name().to_string()), vec!["Verso 1", "Refrão", "Verso 2"]);
    }

    /// A real recording dumped by the engine (PALCO_STUDIO_DUMP): prints the parts and the chart.
    #[test]
    fn the_right_lyrics_take_the_times_of_what_was_heard() {
        // heard: one word misheard ("sal" for "sol"), one missing ("bem"), one extra ("oh")
        let heard: Vec<Word> = "o sal nasceu cedo oh canta comigo agora canta comigo agora"
            .split(' ')
            .enumerate()
            .map(|(i, t)| w(t, 1.0 + i as f32 * 0.5))
            .collect();
        let lyrics = "O sol nasceu bem cedo\n\nRefrão:\nCanta comigo agora\n\nCanta comigo agora\n";
        let got = fit_lyrics(&heard, lyrics);
        let texts: Vec<&str> = got.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(texts, ["O", "sol", "nasceu", "bem", "cedo", "Canta", "comigo", "agora", "Canta", "comigo", "agora"]);
        assert!((got[1].start - 1.5).abs() < 0.01, "misheard word keeps its time");
        assert!(got[3].start > got[2].start && got[3].start < got[4].start, "missing word between its neighbours");
        assert!((got[5].start - 3.5).abs() < 0.01, "extra heard word skipped");
        assert_eq!((got[0].brk, got[1].brk, got[8].brk), (2, 0, 2));
        // parts: the named chorus, and the stanza that repeats it
        let (cuts, found) = given_stanzas(&got);
        let parts: Vec<Part> = cuts.iter().map(|c| c.1).collect();
        assert_eq!(parts, [Part::Verse, Part::Chorus, Part::Chorus]);
        assert!(found);
        // the chart keeps the given lines
        let idx: Vec<usize> = (0..got.len()).collect();
        assert_eq!(phrase_lines(&got, &idx, 2.0).len(), 3);
    }

    #[test]
    fn lyrics_are_found_in_a_video_description() {
        // a heading, then the lyrics, then links
        let d = "Artist - Song (2025)\nOut now at https://example.com\n\nCREDITS:\nMusic: Someone\nBass: Other\n\nLYRICS:\nLine one of the song\nLine two of the song   \n\n\nChorus line here\nChorus line again\n\nFollow us | https://example.com/f\n#tag";
        assert_eq!(lyrics_from_description(d).as_deref(), Some("Line one of the song\nLine two of the song\n\nChorus line here\nChorus line again"));
        // no heading: the block of short lines that has a chorus
        let d2 = "New video!\nProduced by: Someone\n\nWalking down the road\nSun is in my eyes\nSing it with me now\nSing it loud tonight\n\nEvery single day\nI hear the river call\nSing it with me now\nSing it loud tonight\n\nhttps://example.com";
        let got = lyrics_from_description(d2).unwrap();
        assert!(got.starts_with("Walking down the road") && got.ends_with("Sing it loud tonight"));
        // credits with dashes after the lyrics are not lyrics
        let d3 = format!("{d2}\n\nMúsica - Someone\nBateria - Other\nOur page:").replace("\nhttps://example.com", "");
        assert!(lyrics_from_description(&d3).unwrap().ends_with("Sing it loud tonight"));
        // a plain description has none
        assert_eq!(lyrics_from_description("Official video.\nSubscribe!\nhttps://example.com\nDirector: Someone"), None);
    }

    #[test]
    fn words_split_into_syllables() {
        let pieces = |w: &str| {
            let st = syllable_starts(w);
            st.iter().enumerate().map(|(k, a)| w[*a..*st.get(k + 1).unwrap_or(&w.len())].to_string()).collect::<Vec<_>>()
        };
        assert_eq!(pieces("chocolatinho"), ["cho", "co", "la", "ti", "nho"]);
        assert_eq!(pieces("lembrávamos"), ["lem", "brá", "va", "mos"]);
        assert_eq!(pieces("traz,"), ["traz,"]);
        assert_eq!(pieces("Fala-me"), ["Fa", "la-", "me"]);
        assert_eq!(pieces("amazing"), ["a", "ma", "zing"]);
        // with no voice heard: short syllables first, the last one held
        let w = Word { text: "lembrávamos".into(), start: 10.0, end: 12.0, brk: 0 };
        let st = syllable_times(&w, f32::MIN, None, &[]);
        assert_eq!(st.iter().map(|x| x.0).collect::<Vec<_>>(), [0, "lem".len(), "lembrá".len(), "lembráva".len()]);
        assert!(st.windows(2).all(|p| p[1].1 > p[0].1) && st[3].1 < 11.0, "{st:?}");
    }

    #[test]
    fn syllables_take_the_starts_heard_in_the_voice() {
        // "chocolatinho" sung unevenly: a long "co", then quick syllables
        let w = Word { text: "chocolatinho".into(), start: 1.0, end: 3.0, brk: 0 };
        let heard = [(1.05, 5.0), (1.2, 4.0), (2.0, 6.0), (2.25, 5.0), (2.5, 4.0), (2.9, 1.0)];
        let st = syllable_times(&w, f32::MIN, Some(3.0), &heard);
        let times: Vec<f32> = st.iter().map(|x| x.1).collect();
        assert_eq!(times, [1.05, 1.2, 2.0, 2.25, 2.5], "{st:?}");
        // a start the last word already used is not taken again
        let w2 = Word { text: "uma".into(), start: 1.1, end: 1.6, brk: 0 };
        assert_eq!(syllable_times(&w2, 1.05, None, &[(1.05, 5.0), (1.4, 5.0)]).iter().map(|x| x.1).collect::<Vec<_>>(), [1.1, 1.4]);
    }

    #[test]
    fn a_chord_change_in_the_middle_of_a_word_lands_on_its_syllable() {
        let words = vec![
            Word { text: "o".into(), start: 0.5, end: 1.0, brk: 0 },
            Word { text: "chocolatinho".into(), start: 1.0, end: 3.0, brk: 0 },
            Word { text: "doce".into(), start: 3.0, end: 3.8, brk: 0 },
        ];
        // an even spread would put 2.0 s on "co"; the voice says "la" starts there
        let a = Analysis {
            duration: 4.0,
            tempo: 120.0,
            meter: 4,
            key: (0, false),
            chords: vec![ChordSpan { start: 0.0, end: 2.0, root: 0, minor: false }, ChordSpan { start: 2.0, end: 4.0, root: 7, minor: false }],
            words,
            sections: vec![Section { start: 0.0, end: 4.0, part: Part::Verse }],
            onsets: vec![(0.52, 5.0), (1.05, 5.0), (1.2, 4.0), (2.0, 6.0), (2.25, 5.0), (2.5, 4.0), (3.02, 5.0), (3.4, 4.0)],
            ..Default::default()
        };
        let t = chart(&a, "x", "", |p| p.name().to_string());
        assert!(t.contains("[C]o choco[G]latinho doce"), "{t}");
    }

    #[test]
    fn a_chord_is_written_only_where_it_changes() {
        let mut words = Vec::new();
        for (k, t) in ["Um", "dia", "eu", "vou", "Outro", "dia", "eu", "fico"].iter().enumerate() {
            words.push(Word { text: t.to_string(), start: 1.0 + k as f32 * 0.5, end: 1.5 + k as f32 * 0.5, brk: if k % 4 == 0 { 1 } else { 0 } });
        }
        // G for both lines (written once), D changes on the second syllable of "fico"
        let a = Analysis {
            duration: 6.0,
            tempo: 120.0,
            meter: 4,
            key: (7, false),
            chords: vec![ChordSpan { start: 0.0, end: 4.85, root: 7, minor: false }, ChordSpan { start: 4.85, end: 6.0, root: 2, minor: false }],
            words,
            sections: vec![Section { start: 0.0, end: 6.0, part: Part::Verse }],
            ..Default::default()
        };
        let t = chart(&a, "x", "", |p| p.name().to_string());
        assert!(t.contains("Verso:\n[G]Um dia eu vou\nOutro dia eu fi[D]co\n"), "{t}");
    }

    #[test]
    fn a_sung_word_is_not_taken_for_the_name_of_a_part() {
        let w = |t: &str, a: f32| Word { text: t.into(), start: a, end: a + 0.5, brk: 1 };
        let a = Analysis {
            duration: 6.0,
            tempo: 120.0,
            meter: 4,
            chords: vec![ChordSpan { start: 0.0, end: 6.0, root: 0, minor: false }],
            words: vec![w("Canto", 1.0), w("Final", 3.0), w("Digo:", 5.0)],
            sections: vec![Section { start: 0.0, end: 6.0, part: Part::Verse }],
            ..Default::default()
        };
        let t = chart(&a, "x", "", |p| p.name().to_string());
        assert_eq!(crate::song::parse(&t).sections(), ["Verso"], "{t}");
    }

    #[test]
    fn chords_are_written_as_the_key_writes_them() {
        let name = |root, minor, key| chord_name(&ChordSpan { start: 0.0, end: 1.0, root, minor }, key);
        // B major: B C#m D#m E F# G#m
        assert_eq!(name(3, true, (11, false)), "D#m");
        assert_eq!(name(3, true, (8, true)), "D#m");
        // the major chord on V of G#m, and VII of E
        assert_eq!(name(3, false, (8, true)), "D#");
        // borrowed chords of C, G, D and A stay as musicians write them
        assert_eq!((name(10, false, (0, false)), name(3, false, (0, false))), ("Bb".into(), "Eb".into()));
        assert_eq!(name(10, false, (5, false)), "Bb");
    }

    #[test]
    fn chords_played_between_sung_lines_get_a_line_of_their_own() {
        // "um dia" (1–2 s), nobody sings 2–10 s, "outro dia" (10–11 s); a chord every 2 s
        let w = |t: &str, a: f32, b: f32, brk: u8| Word { text: t.into(), start: a, end: b, brk };
        let words = vec![w("Um", 1.0, 1.5, 1), w("dia", 1.5, 2.0, 0), w("Outro", 10.0, 10.5, 1), w("dia", 10.5, 11.0, 0)];
        let names = [(9usize, true), (5, false), (2, true), (7, false), (9, true), (5, false)];
        let chords = names.iter().enumerate().map(|(k, (r, m))| ChordSpan { start: k as f32 * 2.0, end: k as f32 * 2.0 + 2.0, root: *r, minor: *m }).collect();
        let a = Analysis { duration: 12.0, tempo: 120.0, meter: 4, key: (9, true), chords, words, sections: vec![Section { start: 0.0, end: 12.0, part: Part::Verse }], ..Default::default() };
        let t = chart(&a, "x", "", |p| p.name().to_string());
        assert!(t.contains("[Am]Um dia\n[F] [Dm] [G] [Am]\n[F]Outro dia\n"), "{t}");
    }

    #[test]
    fn a_word_stretched_over_silence_ends_where_the_voice_stops() {
        // voice for 1 s, then quiet for 20 s
        let lv: Vec<f32> = (0..(21.0 / PEAK_DT) as usize).map(|i| if (i as f32 * PEAK_DT) < 1.0 { 0.8 } else { 0.0 }).collect();
        let w = trim_to_voice(vec![Word { text: "longe".into(), start: 0.2, end: 21.0, brk: 0 }], &lv);
        assert!((w[0].end - 1.0).abs() < 0.06, "{}", w[0].end);
    }

    #[test]
    fn a_chord_sequence_that_comes_round_is_written_once_with_a_count() {
        let run = |s: &str| chord_run(&s.split(' ').map(String::from).collect::<Vec<_>>());
        // the last round ends differently: every chord of it is written
        assert_eq!(run("[Am] [F] [Dm] [G] [Am] [F] [Dm] [G] [Am] [F] [Dm] [G] [Am] [F] [Am] [G]"), "[Am] [F] [Dm] [G] x3 [Am] [F] [Am] [G]");
        assert_eq!(run("[C] [G] [C] [G] [C] [F]"), "[C] [G] x2 [C] [F]");
        assert_eq!(run("[C] [G] [Am] [C] [G] [Am] [C] [G] [F]"), "[C] [G] [Am] x2 [C] [G] [F]");
        assert_eq!(run("[C] [G] [C] [G] [C] [G]"), "[C] [G] x3");
        // a part of the round left at the end follows the count
        assert_eq!(run("[Am] [F] [C] [G] [Am] [F] [C] [G] [Am]"), "[Am] [F] [C] [G] x2 [Am]");
        // nothing that comes round: as it is
        assert_eq!(run("[Am] [F] [C] [G] [E]"), "[Am] [F] [C] [G] [E]");
        assert_eq!(run("[Am] [F] [C] [G] [Am] [Dm] [E] [G]"), "[Am] [F] [C] [G] [Am] [Dm] [E] [G]");
    }

    #[test]
    fn a_chorus_right_after_a_chorus_is_one_chorus() {
        let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
        let m = merge_touching(vec![sec(0.0, 10.0, Part::Verse), sec(10.0, 20.0, Part::Chorus), sec(20.0, 30.0, Part::Chorus), sec(30.0, 40.0, Part::Verse), sec(40.0, 50.0, Part::Verse)]);
        let parts: Vec<(f32, f32, Part)> = m.iter().map(|s| (s.start, s.end, s.part)).collect();
        // the two verses at the end stay two verses
        assert_eq!(parts, vec![(0.0, 10.0, Part::Verse), (10.0, 30.0, Part::Chorus), (30.0, 40.0, Part::Verse), (40.0, 50.0, Part::Verse)]);
        // marking a chorus next to a chorus by hand joins them too
        let mut s = vec![sec(0.0, 10.0, Part::Chorus), sec(10.0, 20.0, Part::Verse)];
        set_part(&mut s, 10.0, 20.0, Part::Chorus);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].start, s[0].end), (0.0, 20.0));
    }

    #[test]
    fn part_names_in_lyrics() {
        assert_eq!(heading_part("Refrão:"), Some(Part::Chorus));
        assert_eq!(heading_part("[Verse 2]"), Some(Part::Verse));
        assert_eq!(heading_part("Pré-Refrão"), Some(Part::PreChorus));
        assert_eq!(heading_part("Ponte:"), Some(Part::Bridge));
        assert_eq!(heading_part("Final de tarde"), None);
        assert_eq!(heading_part("Solo de mim"), None);
    }

    #[test]
    fn dragging_a_parts_edge_resizes_the_part_next_to_it() {
        let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
        let orig = vec![sec(0.0, 10.0, Part::Intro), sec(10.0, 30.0, Part::Verse), sec(30.0, 50.0, Part::Chorus), sec(55.0, 70.0, Part::Verse)];
        let same = |t: f32| t;
        // verse 1 longer: the chorus after it starts later and is shorter
        let s = drag_part(&orig, PartGrab::End(1), 4.0, 80.0, same);
        assert_eq!((s[1].end, s[2].start, s[2].end), (34.0, 34.0, 50.0));
        // never past the next part's own end (it keeps 1 s)
        let s = drag_part(&orig, PartGrab::End(1), 100.0, 80.0, same);
        assert_eq!((s[1].end, s[2].start), (49.0, 49.0));
        // the verse's start pulls the intro's end along
        let s = drag_part(&orig, PartGrab::Start(1), -3.0, 80.0, same);
        assert_eq!((s[0].end, s[1].start), (7.0, 7.0));
        // with a gap the neighbour is left alone and the edge stops at it
        let s = drag_part(&orig, PartGrab::End(2), 10.0, 80.0, same);
        assert_eq!((s[2].end, s[3].start), (55.0, 55.0));
        // moving a whole part: the one before grows, the one after shrinks
        let s = drag_part(&orig, PartGrab::Move(1), 2.0, 80.0, same);
        assert_eq!((s[0].end, s[1].start, s[1].end, s[2].start), (12.0, 12.0, 32.0, 32.0));
        // edges land on the beat given by `snap`
        let s = drag_part(&orig, PartGrab::End(1), 4.3, 80.0, |t: f32| t.round());
        assert_eq!(s[1].end, 34.0);
    }

    #[test]
    fn no_drag_or_removal_leaves_the_song_uncovered() {
        let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
        let orig = vec![sec(0.0, 20.0, Part::Verse), sec(20.0, 20.5, Part::Solo), sec(20.5, 21.0, Part::Bridge), sec(21.0, 40.0, Part::Chorus)];
        for i in 0..orig.len() {
            for grab in [PartGrab::Start(i), PartGrab::End(i), PartGrab::Move(i)] {
                for dt in [-50.0, -10.0, -0.3, -0.01, 0.0, 0.01, 0.3, 10.0, 50.0] {
                    // free, and on beats that start late and stop early
                    for on_beat in [false, true] {
                        let s = drag_part(&orig, grab, dt, 40.0, |t| if on_beat { t.round().clamp(0.5, 39.5) } else { t });
                        assert_eq!((s[0].start, s[3].end), (0.0, 40.0), "{grab:?} {dt} {on_beat}");
                        assert!(s.windows(2).all(|w| (w[0].end - w[1].start).abs() < 0.01), "{grab:?} {dt} {on_beat}: {s:?}");
                        assert!(s.iter().all(|p| p.end > p.start), "{grab:?} {dt} {on_beat}: {s:?}");
                    }
                }
            }
        }
        // the first part moved right gets longer
        assert_eq!(drag_part(&[sec(0.0, 10.0, Part::Verse), sec(10.0, 40.0, Part::Chorus)], PartGrab::Move(0), 5.0, 40.0, |t| t)[0].end, 15.0);
        let mut one = vec![sec(0.0, 40.0, Part::Verse)];
        remove_part(&mut one, 0);
        assert_eq!(one.len(), 1);
    }

    #[test]
    fn a_removed_part_leaves_its_place_to_the_one_before() {
        let sec = |a: f32, b: f32, part: Part| Section { start: a, end: b, part };
        let mut s = vec![sec(0.0, 10.0, Part::Intro), sec(10.0, 30.0, Part::Verse), sec(30.0, 50.0, Part::Chorus)];
        remove_part(&mut s, 1);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].part, s[0].end, s[1].start), (Part::Intro, 30.0, 30.0));
        // the first part goes: the next one takes its place
        remove_part(&mut s, 0);
        assert_eq!((s[0].part, s[0].start, s[0].end), (Part::Chorus, 0.0, 50.0));
    }

    /// The model's input for a dumped recording, written to PALCO_CQT_OUT (frames × 144, f32).
    #[test]
    #[ignore]
    fn dumped_cqt() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let mix: Vec<f32> = std::fs::read(dir.join("mix.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let t = std::time::Instant::now();
        let f = cqt_features(&mix, 44_100);
        eprintln!("{} frames in {:.2} s", f.len(), t.elapsed().as_secs_f32());
        let bytes: Vec<u8> = f.iter().flat_map(|r| r.iter().flat_map(|v| v.to_le_bytes())).collect();
        std::fs::write(std::env::var("PALCO_CQT_OUT").unwrap(), bytes).unwrap();
    }

    #[test]
    fn a_pure_tone_lights_its_own_cqt_bin() {
        // A4 = 440 Hz is bin 24 * log2(440 / C1) = 24 * 3.75 = 90
        let x: Vec<f32> = (0..44_100 * 3).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 44_100.0).sin() * 0.5).collect();
        let f = cqt_features(&x, 44_100);
        let row = &f[f.len() / 2];
        let best = (0..CQT_BINS).max_by(|a, b| row[*a].total_cmp(&row[*b])).unwrap();
        assert_eq!(best, 90);
    }

    #[test]
    fn the_models_answers_fold_into_major_and_minor() {
        let mut p = vec![0f32; 170];
        p[9 * 14] = 0.5; // A:min
        p[7 * 14 + 9] = 0.3; // G:7
        p[169] = 0.2; // N
        let s = chordmini_states(&p);
        assert_eq!((s[12 + 9], s[7], s[24]), (0.5, 0.3, 0.2));
    }

    /// Repeats of one part should get the same chords: PALCO_REPEATS="t1,t2,…" and PALCO_REPEAT_LEN.
    #[cfg(feature = "studio")]
    #[test]
    #[ignore]
    fn dumped_consistency() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
        let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
        let starts: Vec<f32> = std::env::var("PALCO_REPEATS").unwrap().split(',').map(|x| x.parse().unwrap()).collect();
        let len: f32 = std::env::var("PALCO_REPEAT_LEN").unwrap().parse().unwrap();
        let duration = mix.len() as f32 / 44_100.0;
        let (_, beats) = detect_beats(&mix, 44_100);
        let band: Vec<f32> = mix.iter().zip(&voice).map(|(m, v)| m - v).collect();
        let frames = std::env::var_os("PALCO_CHORD_MODEL").filter(|m| !m.is_empty()).map(|m| crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap());
        let cr = detect_chords_with(&band, 44_100, &beats, duration, frames.as_ref());
        let at = |t: f32| cr.spans.iter().find(|c| c.start <= t && t < c.end).map(|c| chord_name(c, cr.key)).unwrap_or("-".into());
        let (mut same, mut all) = (0, 0);
        for k in 0..(len / 0.1) as usize {
            let names: Vec<String> = starts.iter().map(|s| at(s + k as f32 * 0.1)).collect();
            for i in 0..names.len() {
                for j in i + 1..names.len() {
                    all += 1;
                    same += (names[i] == names[j]) as usize;
                }
            }
        }
        for s in &starts {
            let seq: Vec<String> = cr.spans.iter().filter(|c| c.end > *s && c.start < s + len).map(|c| format!("{}@{:.1}", chord_name(c, cr.key), (c.start - s).max(0.0))).collect();
            eprintln!("{s:>7.2}: {}", seq.join(" "));
        }
        eprintln!("AGREE {:.3}", same as f32 / all.max(1) as f32);
    }

    /// Tempo candidates of a dumped recording (PALCO_STUDIO_DUMP).
    #[test]
    #[ignore]
    fn dumped_tempo() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let mix: Vec<f32> = std::fs::read(dir.join("mix.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let mono = resample_mono(&mix, 44_100, ONSET_RATE);
        let env = onset_envelope(&mono);
        let fps = ONSET_RATE as f32 / ONSET_HOP as f32;
        for bpm in [60.0, 67.5, 80.0, 89.0, 90.0, 101.0, 110.0, 120.0, 128.0, 135.0, 140.0, 178.0] {
            let lag = fps * 60.0 / bpm;
            let r: Vec<String> = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 8.0].iter().map(|m| format!("x{m}={:.3}", autocorr(&env, lag * m))).collect();
            eprintln!("{bpm:>6} {}", r.join(" "));
        }
        eprintln!("estimate {}", estimate_tempo(&env, fps));
        let (t, b) = detect_beats(&mix, 44_100);
        eprintln!("tempo {t}, {} beats", b.len());
    }

    /// How well the syllable search lines up with the heard words of a dumped recording.
    #[test]
    #[ignore]
    fn dumped_onsets() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let voice: Vec<f32> = std::fs::read(dir.join("voice.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let words: Vec<Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap()).unwrap();
        let t = std::time::Instant::now();
        let on = voice_onsets(&voice, 44_100);
        eprintln!("{} onsets in {:.2} s", on.len(), t.elapsed().as_secs_f32());
        let mut d: Vec<f32> = words.iter().map(|w| on.iter().map(|o| o.0 - w.start).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(9.0)).collect();
        let near = d.iter().filter(|x| x.abs() < 0.08).count();
        let syl: usize = words.iter().map(|w| syllable_starts(w.text.trim()).len()).sum();
        d.sort_by(|a, b| a.total_cmp(b));
        eprintln!("words {} syllables {} ; onset within 80 ms of a word start: {} ; median offset {:.3}", words.len(), syl, near, d[d.len() / 2]);
        let (mut exact, mut err) = (0, 0usize);
        for (i, w) in words.iter().enumerate() {
            let end = words.get(i + 1).map(|x| x.start).unwrap_or(w.end).min(w.end + 0.3);
            let c = on.iter().filter(|o| o.0 >= w.start - 0.05 && o.0 < end - 0.05).count();
            let n = syllable_starts(w.text.trim()).len();
            exact += (c == n) as usize;
            err += c.abs_diff(n);
        }
        eprintln!("SCORE exact {exact} / {} ; count error {err}", words.len());
        // where the nearest voice start lies around each word start (−0.5..+0.3 s, 50 ms bins)
        let mut hist = [0usize; 16];
        for w in &words {
            if let Some(o) = on.iter().filter(|o| o.0 > w.start - 0.5 && o.0 < w.start + 0.3).min_by(|a, b| (a.0 - w.start).abs().total_cmp(&(b.0 - w.start).abs())) {
                hist[(((o.0 - w.start) + 0.5) / 0.05).floor().clamp(0.0, 15.0) as usize] += 1;
            }
        }
        for (k, c) in hist.iter().enumerate() {
            eprintln!("offset {:+.2} {:>4} {}", -0.5 + k as f32 * 0.05, c, "#".repeat(*c / 2));
        }
        if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
            for w in &words {
                let inside: Vec<String> = on.iter().filter(|o| o.0 >= w.start - 0.1 && o.0 < w.end).map(|o| format!("{:.2}({:.1})", o.0, o.1)).collect();
                eprintln!("{:>6.2} {:>6.2} {:<14} {} | {}", w.start, w.end, w.text, syllable_starts(w.text.trim()).len(), inside.join(" "));
            }
        }
    }

    /// How well the words sit on the voice's syllables: as heard, settled, and
    /// with the right lyrics laid on (old and new way).
    /// PALCO_STUDIO_DUMP=dir [PALCO_STUDIO_LYRICS=file]
    #[test]
    #[ignore]
    fn dumped_syllable_sync() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let voice: Vec<f32> = std::fs::read(dir.join("voice.f32")).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let heard: Vec<Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap()).unwrap();
        let on = voice_onsets(&voice, 44_100);
        let score = |name: &str, ws: &[Word]| {
            let on_start = ws.iter().filter(|w| on.iter().any(|o| (o.0 - w.start).abs() < 0.04)).count();
            let mut exact = 0;
            for (i, w) in ws.iter().enumerate() {
                let end = ws.get(i + 1).map(|x| x.start).unwrap_or(w.end).min(w.end + 0.3);
                let c = on.iter().filter(|o| o.0 >= w.start - 0.03 && o.0 < end - 0.03).count();
                exact += (c == syllable_starts(w.text.trim()).len()) as usize;
            }
            eprintln!("{name:<22} words {:>4}: start on a syllable {:>4} ({:>3.0} %), syllables all there {:>4} ({:>3.0} %)", ws.len(), on_start, 100.0 * on_start as f32 / ws.len() as f32, exact, 100.0 * exact as f32 / ws.len() as f32);
        };
        score("heard", &heard);
        let mut settled = heard.clone();
        settle_on_voice(&mut settled, &on);
        score("heard, settled", &settled);
        if let Some(f) = std::env::var_os("PALCO_STUDIO_LYRICS") {
            let lyrics = std::fs::read_to_string(f).unwrap();
            score("lyrics (old)", &fit_lyrics(&heard, &lyrics));
            let mut new = fit_lyrics_on(&settled, &lyrics, &on);
            settle_on_voice(&mut new, &on);
            score("lyrics (new)", &new);
        }
    }

    /// How far the chord changes in the chart are from the model's own
    /// changes, with parts of the chord finding turned off.
    /// PALCO_STUDIO_DUMP=dir PALCO_CHORD_MODEL=onnx
    #[cfg(feature = "studio")]
    #[test]
    #[ignore]
    fn dumped_timing() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
        let mix = raw("mix.f32");
        let m = std::env::var_os("PALCO_CHORD_MODEL").unwrap();
        let fc = crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap();
        // the model's changes: runs of one chord at least 0.5 s long
        let arg: Vec<usize> = fc.probs.iter().map(|p| (0..25).max_by(|a, b| p[*a].partial_cmp(&p[*b]).unwrap()).unwrap()).collect();
        let mut runs: Vec<(usize, f32, f32)> = Vec::new();
        for (i, k) in arg.iter().enumerate() {
            let t = i as f32 * fc.dt;
            match runs.last_mut() {
                Some(r) if r.0 == *k => r.2 = t + fc.dt,
                _ => runs.push((*k, t, t + fc.dt)),
            }
        }
        runs.retain(|r| r.2 - r.1 >= 0.5 && r.0 < 24);
        let mut model_changes: Vec<f32> = Vec::new();
        for w in runs.windows(2) {
            if w[0].0 != w[1].0 {
                model_changes.push(w[1].1);
            }
        }
        let dur = mix.len() as f32 / 44_100.0;
        let (_, beats) = detect_beats(&mix, 44_100);
        for exp in [0u32, 2, 1] {
            EXP.store(exp, std::sync::atomic::Ordering::Relaxed);
            let r = detect_chords_with(&mix, 44_100, &beats, dur, Some(&fc));
            let ours: Vec<f32> = r.spans.windows(2).filter(|w| (w[0].root, w[0].minor) != (w[1].root, w[1].minor)).map(|w| w[1].start).collect();
            let d: Vec<f32> = ours.iter().filter_map(|t| model_changes.iter().map(|m| t - m).min_by(|a, b| a.abs().total_cmp(&b.abs()))).filter(|d| d.abs() < 1.2).collect();
            let mean = d.iter().sum::<f32>() / d.len().max(1) as f32;
            let early = d.iter().filter(|x| **x < -0.6).count();
            let late = d.iter().filter(|x| **x > 0.6).count();
            let mut sorted = d.clone();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let med = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
            // PALCO_LOOP="G,D,A,Bm": changes that do not follow the loop
            let off_loop = std::env::var("PALCO_LOOP").ok().map(|l| {
                let lp: Vec<String> = l.split(',').map(|x| x.to_string()).collect();
                let names: Vec<String> = r.spans.iter().map(|c| chord_name(c, r.key)).collect();
                let mut seq: Vec<String> = Vec::new();
                for n in names {
                    if seq.last() != Some(&n) {
                        seq.push(n);
                    }
                }
                let bad = seq.windows(2).filter(|w| lp.iter().position(|x| *x == w[0]).map(|i| lp[(i + 1) % lp.len()] != w[1]).unwrap_or(true)).count();
                format!(", {bad} of {} changes off the loop", seq.len().saturating_sub(1))
            }).unwrap_or_default();
            eprintln!("exp {exp}: {} changes, {} near the model's; mean {:+.2} s, median {:+.2} s, {early} more than 0.6 s early, {late} late{off_loop}", ours.len(), d.len(), mean, med);
        }
        EXP.store(0, std::sync::atomic::Ordering::Relaxed);
    }

    /// The bass note of each stretch of a dumped recording (the band without
    /// the voice), to check where the chords really change.
    /// PALCO_STUDIO_DUMP=dir PALCO_BASS="from,step,count"
    #[test]
    #[ignore]
    fn dumped_bass() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
        let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
        let band: Vec<f32> = mix.iter().zip(&voice).map(|(a, b)| a - b).collect();
        let v: Vec<f32> = std::env::var("PALCO_BASS").unwrap().split(',').map(|x| x.parse().unwrap()).collect();
        let sr = 44_100.0;
        let names = ["A", "Bb", "B", "C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#"];
        for i in 0..v[2] as usize {
            let a = v[0] + i as f32 * v[1];
            let seg = &band[((a + 0.03) * sr) as usize..((a + v[1] - 0.03) * sr) as usize];
            let n = seg.len();
            let mut e = [0.0f32; 12];
            for (k, ek) in e.iter_mut().enumerate() {
                // the note in the two lowest octaves (A1..G#3)
                for oct in [1.0, 2.0, 4.0] {
                    let f = 55.0 * 2f32.powf(k as f32 / 12.0) * oct;
                    let w = 2.0 * std::f32::consts::PI * f / sr;
                    let (mut s1, mut s2) = (0.0f32, 0.0f32);
                    for (j, x) in seg.iter().enumerate() {
                        let h = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * j as f32 / n as f32).cos();
                        let s0 = x * h + 2.0 * w.cos() * s1 - s2;
                        s2 = s1;
                        s1 = s0;
                    }
                    *ek += (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).sqrt() / oct;
                }
            }
            let mut o: Vec<usize> = (0..12).collect();
            o.sort_by(|x, y| e[*y].partial_cmp(&e[*x]).unwrap());
            eprintln!("{:>7.2} {:>3} {:>3} {:.2}", a, names[o[0]], names[o[1]], e[o[0]] / e[o[1]]);
        }
        // the beats found, in the stretch
        {
            let (_, beats) = detect_beats(&mix, 44_100);
            let (t0, t1) = (v[0], v[0] + v[1] * v[2]);
            let shown: Vec<String> = beats.iter().filter(|b| **b >= t0 && **b <= t1).map(|b| format!("{b:.2}")).collect();
            eprintln!("beats {}", shown.join(" "));
        }
        // PALCO_VOICE=1: the voice level, 10 per second
        if std::env::var_os("PALCO_VOICE").is_some() {
            let lv = levels(&voice, 44_100);
            let (t0, t1) = (v[0], v[0] + v[1] * v[2]);
            let mut line = String::new();
            for (i, l) in lv.iter().enumerate() {
                let t = i as f32 * PEAK_DT;
                if t < t0 || t > t1 {
                    continue;
                }
                line += &format!("{:>6.2} {:.2} {}\n", t, l, "#".repeat((l * 40.0) as usize));
            }
            eprint!("{line}");
        }
        // PALCO_CHORD_MODEL: the model's own chord, frame by frame (runs)
        #[cfg(feature = "studio")]
        if let Some(m) = std::env::var_os("PALCO_CHORD_MODEL") {
            let fc = crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap();
            let cn = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
            let name = |k: usize| if k == 24 { "N".to_string() } else if k >= 12 { format!("{}m", cn[k - 12]) } else { cn[k].to_string() };
            let (t0, t1) = (v[0], v[0] + v[1] * v[2]);
            let mut run: Option<(usize, f32)> = None;
            for (i, p) in fc.probs.iter().enumerate() {
                let t = i as f32 * fc.dt;
                if t < t0 || t > t1 {
                    continue;
                }
                let k = (0..25).max_by(|a, b| p[*a].partial_cmp(&p[*b]).unwrap()).unwrap();
                if run.map(|r| r.0) != Some(k) {
                    if let Some((rk, rt)) = run {
                        eprintln!("model {:>7.2} {:>7.2} {}", rt, t, name(rk));
                    }
                    run = Some((k, t));
                }
            }
        }
    }

    #[cfg(feature = "studio")]
    #[test]
    #[ignore]
    fn dumped_recording() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
        let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
        let mut words: Vec<Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap()).unwrap();
        // PALCO_STUDIO_LYRICS=file: the right lyrics laid over what was heard
        if let Some(f) = std::env::var_os("PALCO_STUDIO_LYRICS") {
            let on = voice_onsets(&voice, 44_100);
            let mut w = words.clone();
            settle_on_voice(&mut w, &on);
            words = fit_lyrics_on(&w, &std::fs::read_to_string(f).unwrap(), &on);
            settle_on_voice(&mut words, &on);
            for w in &words {
                if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                    eprintln!("{:>6.2} {:>6.2} {} {}", w.start, w.end, w.brk, w.text);
                }
            }
        }
        // PALCO_CHORD_MODEL=<onnx>: the chords from the ChordMini model
        let frames = std::env::var_os("PALCO_CHORD_MODEL").filter(|m| !m.is_empty()).map(|m| crate::studio_engine::chord_frames(std::path::Path::new(&m), &mix, 44_100, 4).unwrap());
        let a = analyse_with(&mix, Some(&voice), 44_100, words, frames.as_ref());
        if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
            for c in &a.chords {
                eprintln!("{:>7.2} {:>7.2} {}", c.start, c.end, chord_name(c, a.key));
            }
        }
        eprintln!("tempo {} meter {} key {} chorus {}", a.tempo, a.meter, key_name(a.key), a.chorus_found);
        for s in &a.sections {
            eprintln!("{:>6.1}–{:>6.1} {}", s.start, s.end, s.part.name());
        }
        eprintln!("{}", chart(&a, "?", "", |p| p.name().to_string()));
    }
}
