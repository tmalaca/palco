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

include!("studio_part2.rs");
include!("studio_part3.rs");
include!("studio_part4.rs");
