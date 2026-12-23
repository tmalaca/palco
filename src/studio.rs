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
    if flat_key(key) {
        FLATS[root % 12]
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
    best.1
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
                let s = score[prev] - 100.0 * d.ln().powi(2) * 0.04;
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
            Some((m, ph)) if m > 0 && i % m == ph % m => change * 0.35,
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

pub fn detect_chords(x: &[f32], rate: u32, beats: &[f32], duration: f32) -> ChordResult {
    let mono = resample_mono(x, rate, CHROMA_RATE);
    let (tr, bs) = chroma(&mono);
    let mut bounds = vec![0.0];
    bounds.extend(beats.iter().copied().filter(|b| *b > 0.05 && *b < duration - 0.05));
    bounds.push(duration);
    let tb = per_beat(&tr, &bounds);
    let bb = per_beat(&bs, &bounds);
    let energy: Vec<f32> = tb.iter().map(|c| c.iter().sum::<f32>()).collect();
    let quiet_level = percentile(&energy, 0.9) * 0.08;
    let scores: Vec<[f32; N_STATES]> = tb.iter().zip(&bb).zip(&energy).map(|((t, b), e)| beat_scores(t, b, *e < quiet_level)).collect();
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
    let p3 = viterbi(&scores, Some(key), 0.6, Some((meter, phase)));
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

/// Tempo (BPM) and beat times of a recording.
pub fn detect_beats(x: &[f32], rate: u32) -> (f32, Vec<f32>) {
    let mono = resample_mono(x, rate, ONSET_RATE);
    let env = onset_envelope(&mono);
    let fps = ONSET_RATE as f32 / ONSET_HOP as f32;
    let bpm = estimate_tempo(&env, fps);
    let beats: Vec<f32> = track_beats(&env, fps, bpm).iter().map(|t| t + 1024.0 / ONSET_RATE as f32).collect();
    // the tempo the beats actually keep
    let gaps: Vec<f32> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    let med = percentile(&gaps, 0.5);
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
    let n = texts.len();
    let same = |i: usize, j: usize| line_likeness(&texts[i], &texts[j]) >= 0.6;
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
                let v = (len as f32).powf(1.2) * (starts.len() - 1) as f32;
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

/// The lyrics the person gave (one line per sung line, a blank line between
/// parts, part names allowed) laid over what was heard: every lyric word
/// gets the time of the heard word it matches (an alignment that allows
/// words misheard, missing or extra); the rest are spread between them.
pub fn fit_lyrics(heard: &[Word], lyrics: &str) -> Vec<Word> {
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
    let (n, m) = (lw.len(), heard.len());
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
    // global alignment (gaps cost 1; skipping heard words at either end is free)
    let mut dp = vec![vec![0f32; m + 1]; n + 1];
    let mut from = vec![vec![0u8; m + 1]; n + 1]; // 1 diagonal, 2 lyric word unheard, 3 heard word extra
    for i in 1..=n {
        dp[i][0] = -(i as f32);
        from[i][0] = 2;
    }
    for j in 1..=m {
        from[0][j] = 3;
    }
    for i in 1..=n {
        for j in 1..=m {
            let d = dp[i - 1][j - 1] + pair(i - 1, j - 1);
            let u = dp[i - 1][j] - 1.0;
            let l = dp[i][j - 1] - if i == n { 0.0 } else { 1.0 };
            let (v, f) = if d >= u && d >= l { (d, 1) } else if u >= l { (u, 2) } else { (l, 3) };
            dp[i][j] = v;
            from[i][j] = f;
        }
    }
    let (mut i, mut j) = (n, m);
    while i > 0 {
        match from[i][j] {
            1 => {
                // matched, or misheard in the same place: its time either way
                lw[i - 1].start = heard[j - 1].start;
                lw[i - 1].end = heard[j - 1].end;
                i -= 1;
                j -= 1;
            }
            2 => i -= 1,
            _ => j -= 1,
        }
    }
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
        let t0 = if a > 0 { lw[a - 1].end.max(lw[a - 1].start + 0.1) } else { (lw.get(k).map(|w| w.start).unwrap_or(0.0) - 0.3 * (k - a) as f32).max(0.0) };
        let t1 = lw.get(k).map(|w| w.start).unwrap_or(t0 + 0.3 * (k - a) as f32).max(t0 + 0.05 * (k - a) as f32);
        let mut t = t0;
        for w in lw[a..k].iter_mut() {
            let d = (t1 - t0) * len(w) / total;
            w.start = t;
            w.end = t + d;
            t += d;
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
    // chorus lines
    let mut chorus_lines = vec![false; lns.len()];
    let block = repeated_block(&texts);
    if let Some((len, starts)) = &block {
        for s in starts {
            for k in 0..*len {
                chorus_lines[s + k] = true;
            }
        }
    }
    let found = block.is_some();

    // the singing cut into stanzas: chorus blocks, long pauses, and new
    // stanzas where the tune comes back (strophic songs)
    let mut cuts: Vec<(f32, Part)> = Vec::new(); // start of each sung stanza and its part
    let given = ws.iter().any(|w| w.brk == 2);
    let mut found = found;
    if given {
        let (c, f) = given_stanzas(&ws);
        cuts = c;
        found = f;
    }
    for (i, _) in lns.iter().enumerate().filter(|_| !given) {
        let (s, _) = line_time(i);
        let prev_gap = if i == 0 { f32::MAX } else { s - line_time(i - 1).1 };
        let part = if chorus_lines[i] { Part::Chorus } else { Part::Verse };
        let starts_block = block.as_ref().is_some_and(|(_, st)| st.contains(&i));
        let changes = i == 0 || chorus_lines[i] != chorus_lines[i - 1] || starts_block;
        if changes || prev_gap > (2.2 * bar).max(3.0) {
            cuts.push((s, part));
        }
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
    let first_sung = cuts.first().map(|c| c.0).or(runs.first().map(|r| r.0)).unwrap_or(dur);
    if first_sung > 2.0 * beat {
        secs.push(Section { start: 0.0, end: first_sung, part: Part::Intro });
    }
    for (k, (s, part)) in cuts.iter().enumerate() {
        let next = cuts.get(k + 1).map(|c| c.0);
        let mut end = next.unwrap_or(dur);
        // a long quiet stretch before the next stanza is its own instrumental part
        let sing_end = sung_end(*s).unwrap_or(end).min(end);
        let last_word = ws.iter().filter(|w| w.start >= *s && w.start < end).map(|w| w.end).fold(*s, f32::max);
        let stop = sing_end.max(last_word);
        if end - stop > 4.0 * bar.max(1.0) {
            secs.push(Section { start: *s, end: stop, part: *part });
            let kind = if next.is_none() { Part::Outro } else if end - stop > 6.0 * bar { Part::Solo } else { Part::Instrumental };
            secs.push(Section { start: stop, end, part: kind });
            continue;
        }
        if next.is_none() && dur - stop > 2.0 * bar.max(1.0) {
            end = stop;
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
        s.start = st;
        s.end = snap(s.end, &a.beats);
    }
    secs[0].start = 0.0;
    let n = secs.len();
    secs[n - 1].end = dur;
    for i in 1..secs.len() {
        secs[i - 1].end = secs[i].start;
    }
    secs.retain(|s| s.end - s.start > 0.3);
    (secs, found)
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
    // neighbours of the same part that touch become one only for instrumental kinds
    let mut merged: Vec<Section> = Vec::new();
    for s in out {
        match merged.last_mut() {
            Some(l) if l.part == s.part && (l.end - s.start).abs() < 0.01 && matches!(s.part, Part::Intro | Part::Outro | Part::Solo | Part::Instrumental) => l.end = s.end,
            _ => merged.push(s),
        }
    }
    *secs = merged;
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

/// The syllable of `w` being sung at time `t` (its byte offset): short
/// syllables first, a held word holds its last one.
fn syllable_at(w: &Word, t: f32) -> usize {
    let text = w.text.trim();
    let syl = syllable_starts(text);
    let n = syl.len();
    if n <= 1 || t <= w.start {
        return 0;
    }
    let dur = (w.end - w.start).max(0.05);
    let step = if dur > 0.3 * n as f32 + 0.3 { 0.22 } else { dur / n as f32 };
    let k = (((t - w.start) / step) as usize).min(n - 1);
    syl[k]
}

fn section_of_exact(secs: &[Section], t: f32) -> Option<usize> {
    secs.iter().position(|s| t >= s.start && t < s.end).or_else(|| if secs.last().is_some_and(|s| t >= s.end) { Some(secs.len() - 1) } else { None })
}

/// The chord chart: title, artist, key, tempo and time, then each part with
/// its lines and the chords placed before the word they fall on.
pub fn chart(a: &Analysis, title: &str, artist: &str, name: impl Fn(Part) -> String) -> String {
    let mut out = String::new();
    out += &format!("{}\n", if title.trim().is_empty() { "?" } else { title.trim() });
    if !artist.trim().is_empty() {
        out += &format!("{}\n", artist.trim());
    }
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
    for (si, sec) in a.sections.iter().enumerate() {
        out += &format!("\n{}:\n", titles[si]);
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
                out += &format!("{}\n", line.join(" "));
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
        for (t, c) in &chords {
            let tt = t + lead;
            let first_word = in_sec[0];
            // word times wobble by about 0.2 s: a word starting that close to
            // the change takes it on its first syllable
            let near = in_sec
                .iter()
                .copied()
                .filter(|i| (a.words[*i].start - t).abs() <= 0.25)
                .min_by(|x, y| (a.words[*x].start - t).abs().total_cmp(&(a.words[*y].start - t).abs()));
            let slot = if let Some(i) = near {
                Some((i, 0))
            } else { match in_sec.iter().rposition(|i| a.words[*i].start <= tt) {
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
                        _ => Some((i, syllable_at(w, tt))),
                    }
                }
            } };
            match slot {
                Some(k) => {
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
            let t0 = a.words[f].start;
            // a change just after the line starts moves to its start
            let early = at.range((f, 0)..(f, usize::MAX)).next().map(|(k, v)| (*k, v.clone())).filter(|(_, v)| v.0 - t0 < 0.35);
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
            let mut last_chord: Option<String> = None;
            for i in idx {
                let text = a.words[i].text.trim();
                let mut from = 0;
                for ((_, off), (_, c)) in at.range((i, 0)..(i, usize::MAX)) {
                    let off = (*off).min(text.len());
                    line += &text[from..off];
                    if last_chord.as_deref() != Some(c.as_str()) || off == 0 && from == 0 && line.trim().is_empty() {
                        line += &format!("[{c}]");
                    }
                    last_chord = Some(c.clone());
                    from = off;
                }
                line += &text[from..];
                line.push(' ');
            }
            out += line.trim_end();
            out.push('\n');
        }
        if !trailing.is_empty() {
            let line: Vec<String> = trailing.iter().map(|c| format!("[{c}]")).collect();
            out += &format!("{}\n", line.join(" "));
        }
    }
    out
}

// ------------------------------------------------------------ putting it together

/// Analyse a song from its mix, its voice (if separated) and the sung words.
/// `mix` and `voice` are mono at `rate`.
pub fn analyse(mix: &[f32], voice: Option<&[f32]>, rate: u32, words: Vec<Word>) -> Analysis {
    let duration = mix.len() as f32 / rate.max(1) as f32;
    let (tempo, beats) = detect_beats(mix, rate);
    // chords from the band without the voice when we have it
    let band: Vec<f32> = match voice {
        Some(v) => mix.iter().zip(v).map(|(m, v)| m - v).collect(),
        None => mix.to_vec(),
    };
    let cr = detect_chords(&band, rate, &beats, duration);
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
    };
    let (secs, found) = find_sections(&a);
    a.sections = secs;
    a.chorus_found = found;
    a
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // a held word takes the chord on its held (last) syllable
        let w = Word { text: "lembrávamos".into(), start: 10.0, end: 12.0, brk: 0 };
        assert_eq!(syllable_at(&w, 11.5), "lembráva".len());
        assert_eq!(syllable_at(&w, 10.0), 0);
    }

    #[test]
    fn every_line_starts_with_a_chord_and_changes_fall_mid_word() {
        let mut words = Vec::new();
        for (k, t) in ["Um", "dia", "eu", "vou", "Outro", "dia", "eu", "fico"].iter().enumerate() {
            words.push(Word { text: t.to_string(), start: 1.0 + k as f32 * 0.5, end: 1.5 + k as f32 * 0.5, brk: if k % 4 == 0 { 1 } else { 0 } });
        }
        // G for both lines, D changes on the second syllable of "fico"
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
        assert!(t.contains("Verso:\n[G]Um dia eu vou\n[G]Outro dia eu fi[D]co\n"), "{t}");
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
    #[ignore]
    fn dumped_recording() {
        let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(std::path::PathBuf::from) else { return };
        let raw = |n: &str| std::fs::read(dir.join(n)).unwrap().chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<f32>>();
        let (mix, voice) = (raw("mix.f32"), raw("voice.f32"));
        let mut words: Vec<Word> = serde_json::from_slice(&std::fs::read(dir.join("words.json")).unwrap()).unwrap();
        // PALCO_STUDIO_LYRICS=file: the right lyrics laid over what was heard
        if let Some(f) = std::env::var_os("PALCO_STUDIO_LYRICS") {
            words = fit_lyrics(&words, &std::fs::read_to_string(f).unwrap());
            for w in &words {
                if std::env::var_os("PALCO_STUDIO_DEBUG").is_some() {
                    eprintln!("{:>6.2} {:>6.2} {} {}", w.start, w.end, w.brk, w.text);
                }
            }
        }
        let a = analyse(&mix, Some(&voice), 44_100, words);
        eprintln!("tempo {} meter {} key {} chorus {}", a.tempo, a.meter, key_name(a.key), a.chorus_found);
        for s in &a.sections {
            eprintln!("{:>6.1}–{:>6.1} {}", s.start, s.end, s.part.name());
        }
        eprintln!("{}", chart(&a, "?", "", |p| p.name().to_string()));
    }
}
