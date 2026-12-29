//! Studio engine (computer only): reads the recording, separates the voice
//! with an MDX-Net model (ONNX Runtime), writes down the sung words with
//! Whisper (whisper.cpp), then hands everything to `studio::analyse`.
//! The chords come from the ChordMini model (MIT). The models are
//! downloaded once into the app's folder.

use crate::i18n::tr;
use crate::studio::{self, Analysis, Word};
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

pub const RATE: u32 = 44_100;

/// SHA-256 of each model, in the order of `MODELS`: another file is not used.
const SUMS: [&str; 3] = ["534b2070fcc7df514b13ef660dc8cbb328679c2374d04354a5c42bb14ecce111", "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2", "236bbb7b43946f32c4027e93fb938f2f353d722e2e789ee17cdb3f721154255f"];

/// The exact size of each model: a file cut short (a full disk, a copy that
/// stopped) is fetched again instead of failing at every analysis.
const SIZES: [u64; 3] = [66_762_490, 574_041_195, 13_044_180];

/// The models: (file name, where to get it, about how many MB).
pub const MODELS: [(&str, &str, u32); 3] = [
    ("UVR-MDX-NET-Voc_FT.onnx", "https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/UVR-MDX-NET-Voc_FT.onnx", 67),
    ("ggml-large-v3-turbo-q5_0.bin", "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin", 574),
    // ChordMini's BTC chord model (MIT, github.com/ptnghia-j/ChordMini), turned into ONNX
    ("chordmini-btc.onnx", "https://github.com/cp1975-byte/palco/releases/download/models-1/chordmini-btc.onnx", 13),
];

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("modelos")
}

/// Models not downloaded yet (or not whole).
pub fn missing_models(dir: &Path) -> Vec<(&'static str, &'static str, u32)> {
    let whole = |name: &str, size: u64| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.is_file() && m.len() == size);
    MODELS.iter().zip(SIZES).filter(|(m, size)| !whole(m.0, *size)).map(|(m, _)| *m).collect()
}

/// Fetch `url` into `to` by way of a ".part" file, if its SHA-256 is `sum`.
/// `on` hears the bytes of each piece. The network is read on a thread of its
/// own, so "cancel" is answered even while nothing arrives.
fn fetch_file(url: &str, to: &Path, sum: &str, cancel: &AtomicBool, mut on: impl FnMut(u64)) -> Result<(), String> {
    use std::sync::mpsc::{sync_channel, RecvTimeoutError};
    let (tx, rx) = sync_channel::<Result<Vec<u8>, String>>(8);
    let from = url.to_string();
    std::thread::spawn(move || {
        let wait = std::time::Duration::from_secs(30);
        let agent = ureq::AgentBuilder::new().timeout_connect(wait).timeout_read(wait).build();
        let mut body = match agent.get(&from).call() {
            Ok(r) => r.into_reader(),
            Err(e) => {
                let _ = tx.send(Err(match e {
                    ureq::Error::Status(c, _) => crate::tf!("o site respondeu com o erro {c}"),
                    ureq::Error::Transport(t) => crate::tf!("sem ligação ({})", t.kind()),
                }));
                return;
            }
        };
        loop {
            let mut buf = vec![0u8; 1 << 16];
            let r = body.read(&mut buf).map(|n| {
                buf.truncate(n);
                buf
            });
            let last = !matches!(&r, Ok(b) if !b.is_empty());
            if tx.send(r.map_err(|e| e.to_string())).is_err() || last {
                return;
            }
        }
    });
    let part = PathBuf::from(format!("{}.part", to.display()));
    let r = (|| {
        let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(tr("Cancelado").to_string());
            }
            let buf = match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(b) => b?,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => Vec::new(),
            };
            if buf.is_empty() {
                break;
            }
            f.write_all(&buf).map_err(|e| e.to_string())?;
            hash.update(&buf);
            on(buf.len() as u64);
        }
        f.flush().map_err(|e| e.to_string())?;
        let got: String = hash.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
        if got != sum {
            return Err(tr("o ficheiro descarregado não é o esperado").to_string());
        }
        std::fs::rename(&part, to).map_err(|e| e.to_string())
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

/// Download the missing models; messages: (done 0..1, what).
pub fn download_models(dir: PathBuf, cancel: Arc<AtomicBool>) -> Receiver<Result<(f32, String), String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let todo = missing_models(&dir);
        let total: u64 = todo.iter().map(|m| m.2 as u64 * 1_000_000).sum::<u64>().max(1);
        let mut done: u64 = 0;
        let _ = std::fs::create_dir_all(&dir);
        for (name, url, _) in todo {
            let Some(sum) = MODELS.iter().position(|m| m.0 == name).map(|i| SUMS[i]) else { continue };
            let mut last = done;
            let r = fetch_file(url, &dir.join(name), sum, &cancel, |n| {
                done += n;
                if done - last > 2_000_000 {
                    last = done;
                    let _ = tx.send(Ok(((done as f32 / total as f32).min(0.999), name.to_string())));
                }
            });
            if let Err(e) = r {
                let _ = tx.send(Err(e));
                return;
            }
        }
        let _ = tx.send(Ok((1.0, String::new())));
    });
    rx
}

/// A whole file as stereo at 44.1 kHz.
pub fn decode(path: &Path) -> Result<(Vec<f32>, Vec<f32>), String> {
    decode_whole(path).map(|(l, r, _, _)| (l, r))
}

/// Minutes of sound kept in memory at once (a small file can hold hours of silence).
const LONGEST: usize = 30;

/// The same, how many seconds the file says it has (0 = it does not say), and whether that
/// is its own length or an estimate from the bitrate.
fn decode_whole(path: &Path) -> Result<(Vec<f32>, Vec<f32>, f32, bool), String> {
    let (mut src, says) = crate::player::open_source(path, RATE)?;
    let exact = src.length_exact;
    let mut frames: Vec<[f32; 2]> = Vec::new();
    while src.next(&mut frames).is_some() {
        if frames.len() > LONGEST * 60 * RATE as usize {
            return Err(crate::tf!("a gravação é longa demais: no máximo {} minutos", LONGEST));
        }
    }
    if frames.is_empty() {
        return Err(tr("sem som no ficheiro").into());
    }
    Ok((frames.iter().map(|f| f[0]).collect(), frames.iter().map(|f| f[1]).collect(), says, exact))
}

/// Seconds of music needed to hear a tempo, a key and chords.
const SHORTEST: f32 = 5.0;

/// The recording to analyse, and what to tell the person when it is cut short.
#[allow(clippy::type_complexity)]
fn read_song(path: &Path) -> Result<(Vec<f32>, Vec<f32>, Option<String>), String> {
    let (l, r, says, exact) = decode_whole(path)?;
    if l.iter().chain(&r).all(|v| v.abs() < 0.002) {
        return Err(tr("sem som no ficheiro").into());
    }
    let secs = l.len() as f32 / RATE as f32;
    if secs < SHORTEST {
        return Err(crate::tf!("a gravação é curta demais: são precisos pelo menos {} segundos", SHORTEST));
    }
    let cut = cut_message(secs, says, exact);
    Ok((l, r, cut))
}

/// What to tell the person when the file stopped short of the length it states. `exact` is
/// false when that length is only a guess (an MP3 without a Xing, Info or VBRI tag), where a
/// cut cannot be told.
fn cut_message(secs: f32, says: f32, exact: bool) -> Option<String> {
    (exact && says - secs > (0.02 * says).max(2.0)).then(|| {
        let time = |t: f32| format!("{}:{:02}", t.round() as u32 / 60, t.round() as u32 % 60);
        let (has, all) = (time(secs), time(says));
        crate::tf!("Este ficheiro está cortado: tem {has} dos {all} que devia ter. Só essa parte foi analisada.")
    })
}

/// 16-bit stereo WAV.
pub fn write_wav(path: &Path, l: &[f32], r: &[f32], rate: u32) -> Result<(), String> {
    let n = l.len() as u32;
    let mut h = Vec::with_capacity(44 + l.len() * 4);
    h.extend(b"RIFF");
    h.extend((36 + n * 4).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(1u16.to_le_bytes());
    h.extend(2u16.to_le_bytes());
    h.extend(rate.to_le_bytes());
    h.extend((rate * 4).to_le_bytes());
    h.extend(4u16.to_le_bytes());
    h.extend(16u16.to_le_bytes());
    h.extend(b"data");
    h.extend((n * 4).to_le_bytes());
    for i in 0..l.len() {
        for v in [l[i], r[i]] {
            h.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
    }
    std::fs::write(path, h).map_err(|e| e.to_string())
}

// ------------------------------------------------------------ voice separation

/// ONNX Runtime allows one environment in the whole program: every model shares it.
fn runtime() -> Result<&'static ort::environment::Environment, String> {
    static ONE: std::sync::OnceLock<Result<ort::environment::Environment, String>> = std::sync::OnceLock::new();
    ONE.get_or_init(|| ort::init().with_name("palco").build().map_err(|e| e.to_string())).as_ref().map_err(Clone::clone)
}

/// MDX-Net vocal model: the STFT goes in, the voice's STFT comes out.
pub struct Mdx {
    session: ort::session::Session,
    /// running on the graphics card
    card: bool,
    fwd: Arc<dyn Fft<f32>>,
    inv: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
}

const N_FFT: usize = 7680;
const HOP: usize = 1024;
const DIM_F: usize = 3072;
const DIM_T: usize = 256;

impl Mdx {
    /// On the graphics card when there is one (any make, through WebGPU); else,
    /// or when the card cannot take it, on the processor.
    pub fn load(path: &Path, threads: usize) -> Result<Self, String> {
        if gpu_choice().is_some() {
            GPU_USED.store(true, Ordering::Relaxed);
            match Self::load_on(path, threads, true) {
                Ok(m) => return Ok(m),
                Err(e) => eprintln!("voice separation on the graphics card: {e}; using the processor"),
            }
        }
        Self::load_on(path, threads, false)
    }

    fn load_on(path: &Path, threads: usize, card: bool) -> Result<Self, String> {
        let mut builder = ort::session::Session::builder(runtime()?)
            .map_err(|e| e.to_string())?
            .with_intra_threads(threads)
            .map_err(|e| e.to_string())?;
        if card {
            #[cfg(feature = "gpu")]
            {
                builder = builder.with_execution_providers(gpu_providers()).map_err(|e| e.to_string())?;
            }
        }
        let session = builder.commit_from_file(path).map_err(|e| e.to_string())?;
        let mut p = FftPlanner::new();
        let window = (0..N_FFT).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N_FFT as f32).cos()).collect();
        Ok(Self { session, card, fwd: p.plan_fft_forward(N_FFT), inv: p.plan_fft_inverse(N_FFT), window })
    }

    fn chunk() -> usize {
        HOP * (DIM_T - 1)
    }

    fn run_chunk(&mut self, l: &[f32], r: &[f32]) -> Result<[Vec<f32>; 2], String> {
        let half = N_FFT / 2;
        let mut input = vec![0f32; 4 * DIM_F * DIM_T];
        let mut buf = vec![Complex32::new(0.0, 0.0); N_FFT];
        for (c, x) in [l, r].iter().enumerate() {
            let n = x.len() as isize;
            let at = |i: isize| -> f32 {
                let mut j = i.abs();
                if j >= n {
                    j = 2 * (n - 1) - j;
                }
                x[j.clamp(0, n - 1) as usize]
            };
            for t in 0..DIM_T {
                let start = (t * HOP) as isize - half as isize;
                for k in 0..N_FFT {
                    buf[k] = Complex32::new(at(start + k as isize) * self.window[k], 0.0);
                }
                self.fwd.process(&mut buf);
                for f in 0..DIM_F {
                    input[((c * 2) * DIM_F + f) * DIM_T + t] = buf[f].re;
                    input[((c * 2 + 1) * DIM_F + f) * DIM_T + t] = buf[f].im;
                }
            }
        }
        let tensor = ort::value::TensorRef::from_array_view(([1usize, 4, DIM_F, DIM_T], &input[..])).map_err(|e| e.to_string())?;
        let out = {
            let outputs = self.session.run(ort::inputs![tensor]).map_err(|e| e.to_string())?;
            let (_, out) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
            out.to_vec()
        };
        let len = Self::chunk();
        let total = N_FFT + HOP * (DIM_T - 1);
        let mut res: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        for (c, slot) in res.iter_mut().enumerate() {
            let mut acc = vec![0f32; total];
            let mut env = vec![0f32; total];
            for t in 0..DIM_T {
                buf.iter_mut().for_each(|b| *b = Complex32::new(0.0, 0.0));
                for f in 0..DIM_F {
                    let v = Complex32::new(out[((c * 2) * DIM_F + f) * DIM_T + t], out[((c * 2 + 1) * DIM_F + f) * DIM_T + t]);
                    buf[f] = v;
                    if f > 0 {
                        buf[N_FFT - f] = v.conj();
                    }
                }
                self.inv.process(&mut buf);
                for k in 0..N_FFT {
                    let w = self.window[k];
                    acc[t * HOP + k] += buf[k].re / N_FFT as f32 * w;
                    env[t * HOP + k] += w * w;
                }
            }
            *slot = (0..len)
                .map(|i| {
                    let e = env[i + half];
                    if e > 1e-8 {
                        acc[i + half] / e
                    } else {
                        0.0
                    }
                })
                .collect();
        }
        Ok(res)
    }

    /// The voice of a whole stereo song at 44.1 kHz.
    pub fn vocals(&mut self, l: &[f32], r: &[f32], cancel: &AtomicBool, mut progress: impl FnMut(f32)) -> Result<[Vec<f32>; 2], String> {
        let n = l.len();
        let chunk = Self::chunk();
        let trim = N_FFT / 2;
        let gen = chunk - 2 * trim;
        let nch = n.div_ceil(gen).max(1);
        let padded = |x: &[f32]| -> Vec<f32> {
            let mut v = vec![0f32; nch * gen + 2 * trim];
            v[trim..trim + n].copy_from_slice(x);
            v
        };
        let (pl, pr) = (padded(l), padded(r));
        let mut out = [Vec::with_capacity(nch * gen), Vec::with_capacity(nch * gen)];
        for j in 0..nch {
            if cancel.load(Ordering::Relaxed) {
                return Err(tr("Cancelado").into());
            }
            let a = j * gen;
            let [vl, vr] = self.run_chunk(&pl[a..a + chunk], &pr[a..a + chunk])?;
            out[0].extend_from_slice(&vl[trim..trim + gen]);
            out[1].extend_from_slice(&vr[trim..trim + gen]);
            progress((j + 1) as f32 / nch as f32);
        }
        out[0].truncate(n);
        out[1].truncate(n);
        Ok(out)
    }
}

// ------------------------------------------------------------ words

/// Timed words with Whisper; `language` None = find it.
/// One Whisper pass over `audio` (16 kHz); word times from `offset` seconds.
fn whisper_pass(st: &mut whisper_rs::WhisperState, audio: &[f32], offset: f32, language: Option<&str>, cancel: &Arc<AtomicBool>, progress: Option<Sender<f32>>) -> Result<Vec<Word>, String> {
    use whisper_rs::{FullParams, SamplingStrategy};
    let mut p = FullParams::new(SamplingStrategy::BeamSearch { beam_size: 3, patience: -1.0 });
    p.set_n_threads(std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(16) as i32);
    p.set_language(Some(language.unwrap_or("auto")));
    p.set_token_timestamps(true);
    p.set_max_len(1);
    p.set_split_on_word(true);
    p.set_print_progress(false);
    p.set_print_realtime(false);
    p.set_print_special(false);
    p.set_print_timestamps(false);
    if let Some(progress) = progress {
        p.set_progress_callback_safe(move |v: i32| {
            let _ = progress.send(v as f32 / 100.0);
        });
    }
    // whisper-rs 0.16 reads a plain closure here through the wrong type (it
    // stores a boxed `dyn FnMut` but calls it as the closure itself), so the
    // "stop?" answer was random memory and the job sometimes stopped with
    // error -6. A boxed `dyn FnMut` as the closure makes both sides agree.
    let stop = cancel.clone();
    let ask: Box<dyn FnMut() -> bool> = Box::new(move || stop.load(Ordering::Relaxed));
    p.set_abort_callback_safe::<Box<dyn FnMut() -> bool>, Box<dyn FnMut() -> bool>>(ask);
    if let Err(e) = st.full(p, audio) {
        if cancel.load(Ordering::Relaxed) {
            return Err(tr("Cancelado").into());
        }
        return Err(crate::tf!("a escrita da letra falhou ({e})"));
    }
    let mut words = Vec::new();
    for s in st.as_iter() {
        let t = s.to_str_lossy().map(|c| c.to_string()).unwrap_or_default();
        let t = t.trim();
        if t.is_empty() || t.starts_with('[') || t.starts_with('(') && t.ends_with(')') {
            continue;
        }
        // the first real token's DTW time, else the segment's own
        let dtw = (0..s.n_tokens())
            .filter_map(|k| s.get_token(k))
            .filter(|tk| !tk.to_str_lossy().map(|x| x.starts_with("[_") || x.starts_with("<|")).unwrap_or(true))
            .map(|tk| tk.token_data().t_dtw)
            .find(|t| *t >= 0);
        let start = dtw.unwrap_or(s.start_timestamp()) as f32 / 100.0;
        words.push(Word { text: t.to_string(), start: start + offset, end: s.end_timestamp() as f32 / 100.0 + offset, brk: 0 });
    }
    Ok(words)
}

/// Stretches (seconds) where the voice is heard but no word was written,
/// each at most 28 s, cut where the voice is quietest.
pub fn unheard_stretches(audio16k: &[f32], words: &[Word]) -> Vec<(f32, f32)> {
    const DT: f32 = 0.05;
    let hop = (16_000.0 * DT) as usize;
    let lv: Vec<f32> = audio16k.chunks(hop).map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs()))).collect();
    let top = lv.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
    let voiced: Vec<bool> = lv.iter().map(|v| v / top > 0.12).collect();
    let n = voiced.len();
    let mut covered = vec![false; n];
    for w in words {
        let (a, b) = (((w.start - 0.3) / DT).max(0.0) as usize, (((w.end + 0.3) / DT) as usize).min(n));
        for c in covered.iter_mut().take(b).skip(a) {
            *c = true;
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if covered[i] {
            i += 1;
            continue;
        }
        let a = i;
        while i < n && !covered[i] {
            i += 1;
        }
        let gap = &voiced[a..i];
        let (Some(f), Some(l)) = (gap.iter().position(|v| *v), gap.iter().rposition(|v| *v)) else { continue };
        if gap.iter().filter(|v| **v).count() as f32 * DT < 3.0 {
            continue;
        }
        let (mut s, e) = ((a + f) as f32 * DT - 0.3, (a + l + 1) as f32 * DT + 0.3);
        s = s.max(0.0);
        // pieces of at most 28 s, cut at the quietest moment of the last 8 s
        while e - s > 28.0 {
            let (lo, hi) = (((s + 20.0) / DT) as usize, (((s + 28.0) / DT) as usize).min(n));
            let cut = (lo..hi).min_by(|x, y| lv[*x].total_cmp(&lv[*y])).unwrap_or(hi) as f32 * DT;
            out.push((s, cut));
            s = cut;
        }
        out.push((s, e));
    }
    out
}

/// The singing only: voiced stretches (with half a second around them)
/// joined by half a second of quiet, so Whisper does not spend time on
/// intros and solos. Returns the shorter audio and the map
/// (start in it, start in the original, length), both in seconds.
pub fn voiced_only(audio16k: &[f32]) -> (Vec<f32>, Vec<(f32, f32, f32)>) {
    const DT: f32 = 0.05;
    let hop = (16_000.0 * DT) as usize;
    let lv: Vec<f32> = audio16k.chunks(hop).map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs()))).collect();
    let top = lv.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
    let dur = audio16k.len() as f32 / 16_000.0;
    // runs of voice, gaps under 3 s bridged, 0.5 s added each side
    let mut runs: Vec<(f32, f32)> = Vec::new();
    for (k, v) in lv.iter().enumerate() {
        if v / top <= 0.08 {
            continue;
        }
        let (s, e) = (k as f32 * DT, (k + 1) as f32 * DT);
        match runs.last_mut() {
            Some(r) if s - r.1 < 3.0 => r.1 = e,
            _ => runs.push((s, e)),
        }
    }
    let runs: Vec<(f32, f32)> = runs.into_iter().map(|(s, e)| ((s - 0.5).max(0.0), (e + 0.5).min(dur))).collect();
    let kept: f32 = runs.iter().map(|r| r.1 - r.0).sum();
    // not worth it for a few seconds
    if runs.is_empty() || dur - kept < 8.0 {
        return (audio16k.to_vec(), vec![(0.0, 0.0, dur)]);
    }
    let mut out = Vec::new();
    let mut map = Vec::new();
    for (s, e) in runs {
        if !out.is_empty() {
            out.extend(std::iter::repeat_n(0.0, 8_000));
        }
        let (a, b) = ((s * 16_000.0) as usize, ((e * 16_000.0) as usize).min(audio16k.len()));
        map.push((out.len() as f32 / 16_000.0, s, (b - a) as f32 / 16_000.0));
        out.extend_from_slice(&audio16k[a..b]);
    }
    (out, map)
}

/// A time in the shorter audio back to the original recording.
fn unmap(map: &[(f32, f32, f32)], t: f32) -> f32 {
    let k = map.partition_point(|m| m.0 <= t).saturating_sub(1);
    let (c, o, l) = map[k];
    o + (t - c).clamp(0.0, l)
}

/// Rank of a graphics card for the Studio: a real card (NVIDIA, AMD, Intel
/// Arc) before the processor's built-in graphics, a software one never.
pub fn gpu_rank(name: &str) -> i32 {
    let n = name.to_lowercase();
    if n.contains("llvmpipe") || n.contains("swiftshader") || n.contains("software") {
        -1
    } else if ["nvidia", "geforce", "rtx", "quadro", "radeon rx", "radeon pro", " arc", "amd radeon(tm) rx"].iter().any(|k| n.contains(k)) {
        2
    } else {
        1
    }
}

/// Is there a Vulkan driver with at least one card? whisper.cpp throws an error
/// that ends the app when there is none (a computer without graphics drivers, a
/// virtual machine), so ask Vulkan first, once.
#[cfg(feature = "gpu")]
fn vulkan_works() -> bool {
    static WORKS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WORKS.get_or_init(|| {
        #[repr(C)]
        struct InstanceInfo {
            s_type: i32,
            p_next: *const std::ffi::c_void,
            flags: u32,
            app_info: *const std::ffi::c_void,
            layer_count: u32,
            layers: *const *const std::ffi::c_char,
            ext_count: u32,
            exts: *const *const std::ffi::c_char,
        }
        extern "system" {
            fn vkCreateInstance(info: *const InstanceInfo, alloc: *const std::ffi::c_void, out: *mut *mut std::ffi::c_void) -> i32;
            fn vkEnumeratePhysicalDevices(inst: *mut std::ffi::c_void, count: *mut u32, devs: *mut *mut std::ffi::c_void) -> i32;
            fn vkDestroyInstance(inst: *mut std::ffi::c_void, alloc: *const std::ffi::c_void);
        }
        let info = InstanceInfo { s_type: 1, p_next: std::ptr::null(), flags: 0, app_info: std::ptr::null(), layer_count: 0, layers: std::ptr::null(), ext_count: 0, exts: std::ptr::null() };
        let mut inst = std::ptr::null_mut();
        // SAFETY: plain Vulkan calls with a valid, empty instance description
        unsafe {
            if vkCreateInstance(&info, std::ptr::null(), &mut inst) != 0 || inst.is_null() {
                return false;
            }
            let mut n = 0u32;
            let ok = vkEnumeratePhysicalDevices(inst, &mut n, std::ptr::null_mut()) == 0 && n > 0;
            vkDestroyInstance(inst, std::ptr::null());
            ok
        }
    })
}

/// Which graphics card Whisper should use, if any.
fn gpu_choice() -> Option<i32> {
    let env = std::env::var("PALCO_GPU").unwrap_or_default();
    if env == "off" || !cfg!(feature = "gpu") {
        return None;
    }
    if let Ok(n) = env.parse::<i32>() {
        return Some(n);
    }
    #[cfg(feature = "gpu")]
    {
        if !vulkan_works() {
            return None;
        }
        let devs = whisper_rs::vulkan::list_devices();
        return devs.iter().filter(|d| gpu_rank(&d.name) >= 0).max_by_key(|d| (gpu_rank(&d.name), d.vram.total)).map(|d| d.id);
    }
    #[allow(unreachable_code)]
    None
}

/// The name of the graphics card the Studio works on; None = the processor.
/// (Asks the driver, which takes a moment: call it from the background.)
pub fn card_name() -> Option<String> {
    let n = gpu_choice()?;
    #[cfg(feature = "gpu")]
    if let Some(d) = whisper_rs::vulkan::list_devices().into_iter().find(|d| d.id == n) {
        return Some(d.name);
    }
    Some(format!("GPU {n}"))
}

/// The graphics card was used in this run of the app.
static GPU_USED: AtomicBool = AtomicBool::new(false);

/// End the app (everything already saved). After the graphics card was used, end it
/// at once: the NVIDIA driver can crash while the app's libraries are being unloaded
/// (its shader compiler thread is still running).
pub fn leave(code: i32) {
    if !GPU_USED.load(Ordering::Relaxed) {
        return;
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    #[cfg(unix)]
    {
        extern "C" {
            fn _exit(code: i32) -> !;
        }
        unsafe { _exit(code) }
    }
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn TerminateProcess(p: isize, code: u32) -> i32;
        }
        unsafe {
            TerminateProcess(GetCurrentProcess(), code as u32);
        }
    }
}

/// Where the voice separation may run besides the processor: WebGPU (Vulkan on
/// Linux, Direct3D 12 on Windows), so any make of card; measured on an RTX 5060
/// laptop: 68 s on the processor, 12 s on the card, the same voice (126 dB SNR).
#[cfg(feature = "gpu")]
fn gpu_providers() -> Vec<ort::ep::ExecutionProviderDispatch> {
    vec![ort::ep::WebGPU::default().build()]
}

/// `relisten`: listen again where voice was heard but no words written (not
/// needed when the lyrics are already known).
pub fn transcribe(model: &Path, audio16k: &[f32], language: Option<&str>, relisten: bool, cancel: Arc<AtomicBool>, progress: Sender<f32>) -> Result<Vec<Word>, String> {
    use whisper_rs::{DtwMode, DtwModelPreset, DtwParameters, WhisperContext, WhisperContextParameters};
    // DTW word timing (much closer to when each word is really sung)
    let mut cp = WhisperContextParameters::default();
    cp.dtw_parameters(DtwParameters { mode: DtwMode::ModelPreset { model_preset: DtwModelPreset::LargeV3Turbo }, ..Default::default() });
    // the graphics card when there is one (the real one, not the processor's
    // built-in graphics); PALCO_GPU=off uses the processor, PALCO_GPU=<n> a given card
    match gpu_choice() {
        Some(n) => {
            cp.use_gpu(true);
            cp.gpu_device = n;
        }
        None => {
            cp.use_gpu(false);
        }
    }
    let path = model.to_str().unwrap_or_default();
    let on_gpu = cp.use_gpu;
    if on_gpu {
        GPU_USED.store(true, Ordering::Relaxed);
    }
    let ctx = match WhisperContext::new_with_params(path, cp) {
        Ok(c) => c,
        Err(_) if on_gpu => {
            // the card could not take it: the processor then
            let mut cpu = WhisperContextParameters::default();
            cpu.dtw_parameters(DtwParameters { mode: DtwMode::ModelPreset { model_preset: DtwModelPreset::LargeV3Turbo }, ..Default::default() });
            cpu.use_gpu(false);
            WhisperContext::new_with_params(path, cpu).map_err(|e| e.to_string())?
        }
        Err(e) => return Err(e.to_string()),
    };
    let mut st = ctx.create_state().map_err(|e| e.to_string())?;
    let (ptx, prx) = channel::<f32>();
    let p2 = progress.clone();
    std::thread::spawn(move || {
        while let Ok(v) = prx.recv() {
            let _ = p2.send(v * 0.85);
        }
    });
    let (short, map) = voiced_only(audio16k);
    let mut words = whisper_pass(&mut st, &short, 0.0, language, &cancel, Some(ptx))?;
    for w in &mut words {
        w.start = unmap(&map, w.start);
        w.end = unmap(&map, w.end).max(w.start);
    }
    // Whisper sometimes writes one word and jumps to the end of its 30 s
    // window (a shout before a verse, a long held note): listen again to
    // every stretch with voice but no words, twice at most.
    for round in 0..(if relisten { 2 } else { 0 }) {
        let todo = unheard_stretches(audio16k, &words);
        if todo.is_empty() {
            break;
        }
        for (k, (s, e)) in todo.iter().enumerate() {
            let _ = progress.send(0.85 + 0.15 * (round as f32 + k as f32 / todo.len() as f32) / 2.0);
            let (a, b) = ((s * 16_000.0) as usize, ((e * 16_000.0) as usize).min(audio16k.len()));
            if b <= a + 16_000 {
                continue;
            }
            let found = whisper_pass(&mut st, &audio16k[a..b], *s, language, &cancel, None)?;
            // only what falls inside the stretch, among no other words, and
            // not a word already written just before or after (a short piece
            // makes Whisper finish the line it hears starting)
            let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
            let first: Vec<Word> = words.clone();
            for w in found {
                let p = plain(&w.text);
                let near_same = first.iter().any(|x| (x.start - w.start).abs() < 4.0 && plain(&x.text) == p);
                if w.start >= *s && w.start < *e && !near_same && !words.iter().any(|x| w.start < x.end - 0.05 && x.start < w.end - 0.05) {
                    words.push(w);
                }
            }
        }
        words.sort_by(|x, y| x.start.total_cmp(&y.start));
    }
    // each word lasts until the next one starts (or its own end, if sooner)
    for i in 0..words.len() {
        let next = words.get(i + 1).map(|w| w.start);
        let w = &mut words[i];
        if let Some(n) = next {
            if n > w.start {
                w.end = w.end.min(n).max(w.start + 0.05);
                if w.end >= n - 1.5 {
                    w.end = n;
                }
            }
        }
        w.end = w.end.max(w.start + 0.05);
    }
    Ok(words)
}

// ------------------------------------------------------------ chords (ChordMini)

/// ChordMini's chord model: 108 frames of `studio::cqt_features` in, each
/// frame's chances for 170 chords out, folded into ours.
pub fn chord_frames(path: &Path, mix: &[f32], rate: u32, threads: usize) -> Result<studio::FrameChords, String> {
    const T: usize = 108;
    const B: usize = studio::CQT_BINS;
    let feats = studio::cqt_features(mix, rate);
    let n = feats.len();
    if n == 0 {
        return Ok(studio::FrameChords { dt: studio::CQT_DT, probs: Vec::new() });
    }
    let mut builder = ort::session::Session::builder(runtime()?).map_err(|e| e.to_string())?.with_intra_threads(threads).map_err(|e| e.to_string())?;
    let mut session = builder.commit_from_file(path).map_err(|e| e.to_string())?;
    let mut probs = Vec::with_capacity(n);
    // a few windows at a time (the last one padded with silence)
    for chunk in feats.chunks(T * 8) {
        let windows = chunk.len().div_ceil(T);
        let mut input = vec![0f32; windows * T * B];
        for (i, row) in chunk.iter().enumerate() {
            input[i * B..(i + 1) * B].copy_from_slice(row);
        }
        let tensor = ort::value::TensorRef::from_array_view(([windows, T, B], &input[..])).map_err(|e| e.to_string())?;
        let outputs = session.run(ort::inputs![tensor]).map_err(|e| e.to_string())?;
        let (_, out) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        for i in 0..chunk.len() {
            probs.push(studio::chordmini_states(&out[i * 170..(i + 1) * 170]));
        }
    }
    Ok(studio::FrameChords { dt: studio::CQT_DT, probs })
}

// ------------------------------------------------------------ the whole job

pub struct Options {
    pub models: PathBuf,
    /// None = find the language
    pub language: Option<String>,
    /// where to keep the band-only recording (a backing track), if wanted
    pub band_out: Option<PathBuf>,
    /// the right lyrics are already known (pasted or from the video): the
    /// words heard are only needed for their times, so no second listening
    pub lyrics_known: bool,
}

pub enum Msg {
    /// what is being done (a Portuguese key) and how far the whole job is (0..1)
    Step(&'static str, f32),
    /// what it works on: the graphics card's name, or None for the processor
    Card(Option<String>),
    /// the file is cut short: what to tell the person
    Cut(String),
    Done(Box<Result<Analysis, String>>),
}

/// Analyse a recording in the background.
pub fn start(path: PathBuf, opts: Options, cancel: Arc<AtomicBool>) -> Receiver<Msg> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = run(&path, &opts, &cancel, &tx);
        if let (Err(_), Some(band)) = (&r, &opts.band_out) {
            let _ = std::fs::remove_file(band);
        }
        let _ = tx.send(Msg::Done(Box::new(r)));
    });
    rx
}

/// The words sung in `voice` (at `RATE`), with Whisper on a thread of its own.
fn write_words(voice: &[f32], opts: &Options, cancel: &Arc<AtomicBool>, step: &dyn Fn(&'static str, f32)) -> Result<Vec<Word>, String> {
    let v16 = studio::resample_mono(voice, RATE, 16_000);
    let (ptx, prx) = channel();
    let model = opts.models.join(MODELS[1].0);
    let lang = opts.language.clone();
    let c2 = cancel.clone();
    let relisten = !opts.lyrics_known;
    let handle = std::thread::spawn(move || transcribe(&model, &v16, lang.as_deref(), relisten, c2, ptx));
    // (whisper keeps its progress callback, so the channel never closes: poll)
    while !handle.is_finished() {
        if let Ok(p) = prx.recv_timeout(std::time::Duration::from_millis(200)) {
            step("A escrever a letra…", 0.4 + 0.5 * p);
        }
    }
    let words = handle.join().map_err(|_| "whisper".to_string())??;
    if cancel.load(Ordering::Relaxed) {
        return Err(tr("Cancelado").into());
    }
    Ok(words)
}

fn run(path: &Path, opts: &Options, cancel: &Arc<AtomicBool>, tx: &Sender<Msg>) -> Result<Analysis, String> {
    // PALCO_TIMES=1: how long each stage takes, on the terminal
    let t0 = std::time::Instant::now();
    let times = std::env::var_os("PALCO_TIMES").is_some();
    let last = std::cell::Cell::new("");
    let step = |k: &'static str, f: f32| {
        if times && last.get() != k {
            eprintln!("\n[{:6.1} s] {k}", t0.elapsed().as_secs_f32());
            last.set(k);
        }
        let _ = tx.send(Msg::Step(k, f));
    };
    step("A ler o ficheiro…", 0.01);
    let _ = tx.send(Msg::Card(card_name()));
    let (l, r, cut) = read_song(path)?;
    if let Some(c) = cut {
        let _ = tx.send(Msg::Cut(c));
    }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(16);
    step("A separar a voz…", 0.03);
    let voice_model = opts.models.join(MODELS[0].0);
    let mut mdx = Mdx::load(&voice_model, threads).map_err(|e| crate::tf!("modelo da voz: {e}"))?;
    let on = |p| step("A separar a voz…", 0.03 + 0.37 * p);
    let split = match mdx.vocals(&l, &r, cancel, on) {
        // the card gave up half way (little memory, driver): again on the processor
        Err(e) if mdx.card && !cancel.load(Ordering::Relaxed) => {
            eprintln!("voice separation on the graphics card: {e}; using the processor");
            mdx = Mdx::load_on(&voice_model, threads, false).map_err(|e| crate::tf!("modelo da voz: {e}"))?;
            mdx.vocals(&l, &r, cancel, on)
        }
        other => other,
    };
    let [vl, vr] = split?;
    drop(mdx);
    let mix: Vec<f32> = l.iter().zip(&r).map(|(a, b)| (a + b) * 0.5).collect();
    let voice: Vec<f32> = vl.iter().zip(&vr).map(|(a, b)| (a + b) * 0.5).collect();
    if let Some(out) = &opts.band_out {
        let bl: Vec<f32> = l.iter().zip(&vl).map(|(a, b)| a - b).collect();
        let br: Vec<f32> = r.iter().zip(&vr).map(|(a, b)| a - b).collect();
        write_wav(out, &bl, &br, RATE)?;
    }
    step("A escrever a letra…", 0.4);
    let words = if studio::somebody_sings(&mix, &voice) { write_words(&voice, opts, cancel, &step)? } else { Vec::new() };
    let words = studio::sung_words(words, &studio::levels(&voice, RATE));
    // for checking the analysis without the models: PALCO_STUDIO_DUMP=folder
    if let Some(dir) = std::env::var_os("PALCO_STUDIO_DUMP").map(PathBuf::from) {
        let _ = std::fs::create_dir_all(&dir);
        let raw = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let _ = std::fs::write(dir.join("mix.f32"), raw(&mix));
        let _ = std::fs::write(dir.join("voice.f32"), raw(&voice));
        let _ = std::fs::write(dir.join("words.json"), serde_json::to_vec(&words).unwrap_or_default());
    }
    step("A procurar os acordes, o tempo e o refrão…", 0.92);
    let chords_model = opts.models.join(MODELS[2].0);
    let frames = if chords_model.is_file() {
        chord_frames(&chords_model, &mix, RATE, threads).map_err(|e| eprintln!("chord model: {e}")).ok()
    } else {
        None
    };
    let a = studio::analyse_with(&mix, Some(&voice), RATE, words, frames.as_ref());
    if cancel.load(Ordering::Relaxed) {
        return Err(tr("Cancelado").into());
    }
    if times {
        eprintln!("\n[{:6.1} s] done", t0.elapsed().as_secs_f32());
    }
    Ok(a)
}

// ------------------------------------------------------------ links (YouTube…)

pub enum LinkMsg {
    Step(String, f32),
    /// the sound file and the video's description (often holds the lyrics)
    Done(Result<(PathBuf, Option<String>), String>),
}

/// Is this something to hand to the downloader?
pub fn is_link(s: &str) -> bool {
    let s = s.trim();
    (s.starts_with("https://") || s.starts_with("http://")) && !s.contains(char::is_whitespace) && s.len() > 10
}

/// The JavaScript runtime for yt-dlp, as its `--js-runtimes` value (YouTube needs one).
fn js_runtime() -> Option<String> {
    ["deno", "node"].iter().find_map(|n| which(n).map(|p| format!("{n}:{}", p.display())))
}

/// A program the person installed. The app never downloads programs to run.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    // an app opened from Finder does not get the folders of Homebrew
    let more = if cfg!(target_os = "macos") { &["/opt/homebrew/bin", "/usr/local/bin"][..] } else { &[] };
    find_program(name, std::env::split_paths(&path).chain(more.iter().map(PathBuf::from)))
}

fn find_program(name: &str, folders: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    // only whole paths: never a program lying in the current folder
    folders.filter(|d| d.is_absolute()).map(|d| d.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))).find(|f| f.is_file())
}

/// The lines a program writes. A line that isn't valid UTF-8 comes with marks in
/// place of the bad letters, instead of ending the reading there.
pub(crate) fn lines_lossy(r: impl Read) -> impl Iterator<Item = String> {
    use std::io::BufRead;
    std::io::BufReader::new(r).split(b'\n').map_while(Result::ok).map(|l| String::from_utf8_lossy(&l).into_owned())
}

/// Fetch the sound of a web video (YouTube and many other sites) into `out_dir`.
pub fn fetch_link(url: String, out_dir: PathBuf, cancel: Arc<AtomicBool>) -> Receiver<LinkMsg> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = (|| -> Result<(PathBuf, Option<String>), String> {
            if !is_link(&url) {
                return Err(tr("isto não parece um endereço da internet").into());
            }
            let exe = which("yt-dlp").ok_or_else(|| tr("Para usar links, instale primeiro o yt-dlp neste computador, ou escolha um ficheiro de som."))?;
            let js = js_runtime();
            std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let _ = tx.send(LinkMsg::Step(tr("A buscar o áudio…").into(), 0.3));
            let mut child = crate::webimport::quiet_command(&exe)
                // on Windows it would otherwise write accents in the system's old code page
                .args(["--encoding", "utf-8"])
                .args(["--no-playlist", "--newline", "--progress", "--no-colors", "--windows-filenames", "--write-description"])
                .args(js.iter().flat_map(|j| ["--js-runtimes", j.as_str()]))
                .args(["-f", "bestaudio[ext=m4a]/bestaudio[ext=mp3]/best[ext=mp4]/bestaudio/best"])
                .arg("-o")
                .arg(out_dir.join("%(title).80B.%(ext)s"))
                .args(["--print", "after_move:filepath", "--", url.trim()])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            // progress lines ("[download]  42.0% of …") come on either stream
            let mut lines: Vec<Box<dyn Read + Send>> = Vec::new();
            if let Some(o) = child.stdout.take() {
                lines.push(Box::new(o));
            }
            if let Some(e) = child.stderr.take() {
                lines.push(Box::new(e));
            }
            let (ltx, lrx) = channel::<(bool, String)>();
            for (k, s) in lines.into_iter().enumerate() {
                let ltx = ltx.clone();
                std::thread::spawn(move || {
                    for l in lines_lossy(s) {
                        let _ = ltx.send((k == 0, l));
                    }
                });
            }
            drop(ltx);
            let mut path = None;
            let mut last_err = String::new();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    return Err(tr("Cancelado").into());
                }
                match lrx.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok((out, l)) => {
                        let t = l.trim();
                        if let Some(p) = t.strip_prefix("[download]").and_then(|r| r.trim().split('%').next()).and_then(|n| n.trim().parse::<f32>().ok()) {
                            let _ = tx.send(LinkMsg::Step(tr("A buscar o áudio…").into(), 0.3 + 0.7 * (p / 100.0).min(1.0)));
                        } else if out && !t.is_empty() && Path::new(t).is_file() {
                            path = Some(PathBuf::from(t));
                        } else if t.starts_with("ERROR") {
                            last_err = t.trim_start_matches("ERROR:").trim().to_string();
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            match path {
                Some(p) if ok => {
                    let d = p.with_extension("description");
                    let text = std::fs::read_to_string(&d).ok().filter(|t| !t.trim().is_empty());
                    let _ = std::fs::remove_file(&d);
                    Ok((p, text))
                }
                _ => Err(if last_err.is_empty() { tr("não foi possível buscar o áudio deste endereço").into() } else { last_err }),
            }
        })();
        let _ = tx.send(LinkMsg::Done(r));
    });
    rx
}

#[cfg(test)]
mod voiced_tests {
    use super::*;

    #[test]
    fn a_recording_with_nothing_to_hear_says_so() {
        let d = std::env::temp_dir().join(format!("palco-read-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        let tone = |secs: usize, amp: f32| (0..secs * RATE as usize).map(|i| (i as f32 * 0.05).sin() * amp).collect::<Vec<f32>>();
        let file = |n: &str, x: &[f32]| {
            write_wav(&d.join(n), x, x, RATE).unwrap();
            d.join(n)
        };
        assert_eq!(read_song(&file("silent.wav", &tone(8, 0.0))).err(), Some(tr("sem som no ficheiro").to_string()));
        assert!(read_song(&file("two.wav", &tone(2, 0.5))).err().is_some_and(|e| e.contains('5')));
        let whole = file("whole.wav", &tone(20, 0.5));
        assert_eq!(read_song(&whole).unwrap().2, None);
        // a copy that stopped half way: what is there, and a word about it
        let b = std::fs::read(&whole).unwrap();
        std::fs::write(d.join("cut.wav"), &b[..b.len() / 2 + 3]).unwrap();
        let (l, _, cut) = read_song(&d.join("cut.wav")).unwrap();
        assert!((l.len() as f32 / RATE as f32 - 10.0).abs() < 0.2);
        assert!(cut.as_deref().is_some_and(|c| c.contains("0:10") && c.contains("0:20")), "{cut:?}");
        // an MP3 that says how long it is (Xing tag), cut short: the frames it has, and a word about it
        let mut mp3 = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/tone.mp3")).unwrap();
        let xing = mp3.windows(4).position(|w| w == b"Xing").unwrap();
        mp3[xing + 8..xing + 12].copy_from_slice(&400u32.to_be_bytes());
        let body = mp3[20..].to_vec();
        mp3.extend_from_slice(&body);
        std::fs::write(d.join("cut.mp3"), &mp3).unwrap();
        let (l, _, cut) = read_song(&d.join("cut.mp3")).unwrap();
        assert!(l.len() as f32 / RATE as f32 > 5.0, "{}", l.len() as f32 / RATE as f32);
        assert!(cut.as_deref().is_some_and(|c| c.contains("0:06") && c.contains("0:10")), "{cut:?}");
        // an MP3 without such a tag: the length is a guess, so nothing is said about a cut
        assert_eq!(cut_message(6.0, 10.0, false), None);
        assert_eq!(cut_message(1.5, 3.0, true), None);
        assert!(cut_message(6.0, 10.0, true).is_some_and(|c| c.contains("0:06") && c.contains("0:10")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_real_graphics_card_comes_first() {
        assert!(gpu_rank("NVIDIA GeForce RTX 5060 Laptop GPU") > gpu_rank("Intel(R) Graphics (RPL-S)"));
        assert!(gpu_rank("AMD Radeon RX 7600") > gpu_rank("AMD Radeon(TM) Graphics"));
        assert!(gpu_rank("llvmpipe (LLVM 19.1.7, 256 bits)") < 0);
    }

    #[test]
    fn only_the_singing_goes_to_whisper() {
        // 20 s quiet, 10 s "voice", 30 s quiet, 10 s voice
        let mut a = vec![0f32; 70 * 16_000];
        for t in (20 * 16_000..30 * 16_000).chain(60 * 16_000..70 * 16_000) {
            a[t] = (t as f32 * 0.05).sin() * 0.5;
        }
        let (short, map) = voiced_only(&a);
        assert_eq!(map.len(), 2);
        assert!(short.len() < 23 * 16_000, "{}", short.len() / 16_000);
        // times come back to the recording
        assert!((unmap(&map, 0.5) - 20.0).abs() < 0.06);
        let second = map[1].0;
        assert!((unmap(&map, second + 1.0) - 60.5).abs() < 0.06);
    }
}

#[cfg(test)]
mod download_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A server on this computer that answers once with `body`, saying it is `says` long.
    fn serve(body: &'static [u8], says: usize, stay: Duration) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/m", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let _ = s.read(&mut [0; 2048]);
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {says}\r\n\r\n").as_bytes());
            let _ = s.write_all(body);
            std::thread::sleep(stay);
        });
        at
    }

    fn folder() -> PathBuf {
        let d = std::env::temp_dir().join(format!("palco-models-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// SHA-256 of "modelo"
    const SUM: &str = "8cce676e2f83bf17677057a2ed35e199bb465755e22987c1cff8c9e8bcd1e480";

    #[test]
    fn a_whole_file_is_kept_and_a_damaged_one_is_not() {
        let d = folder();
        let go = AtomicBool::new(false);
        let mut heard = 0;
        fetch_file(&serve(b"modelo", 6, Duration::ZERO), &d.join("a"), SUM, &go, |n| heard += n).unwrap();
        assert_eq!((std::fs::read(d.join("a")).unwrap().as_slice(), heard), (&b"modelo"[..], 6));
        // other content, and a connection that falls half way
        assert!(fetch_file(&serve(b"modela", 6, Duration::ZERO), &d.join("b"), SUM, &go, |_| ()).is_err());
        assert!(fetch_file(&serve(b"mod", 6, Duration::ZERO), &d.join("b"), SUM, &go, |_| ()).is_err());
        assert!(fetch_file("http://127.0.0.1:1/m", &d.join("b"), SUM, &go, |_| ()).is_err(), "no network");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing left behind");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cancel_is_answered_while_the_network_is_silent() {
        let d = folder();
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            s2.store(true, Ordering::Relaxed);
        });
        let t = Instant::now();
        assert!(fetch_file(&serve(b"mod", 6, Duration::from_secs(8)), &d.join("a"), SUM, &stop, |_| ()).is_err());
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_model_cut_short_is_asked_for_again() {
        let d = folder();
        assert_eq!(missing_models(&d).len(), 3);
        for (m, size) in MODELS.iter().zip(SIZES) {
            std::fs::File::create(d.join(m.0)).unwrap().set_len(size).unwrap();
        }
        assert!(missing_models(&d).is_empty());
        std::fs::write(d.join(MODELS[1].0), "half").unwrap();
        assert_eq!(missing_models(&d), [MODELS[1]]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}

#[cfg(test)]
mod ort_tests {
    /// The voice model and the chord model (and a second analysis) all get the
    /// runtime: ONNX Runtime refuses a second environment in one process.
    #[test]
    fn every_model_gets_the_one_runtime() {
        assert!(super::runtime().is_ok());
        assert!(super::runtime().is_ok());
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;

    #[test]
    fn programs_are_looked_for_in_whole_paths_only() {
        let d = std::env::temp_dir().join(format!("palco-which-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("tool{}", std::env::consts::EXE_SUFFIX)), "").unwrap();
        assert!(find_program("tool", ["/none".into(), d.clone()].into_iter()).is_some());
        assert!(find_program("Cargo.toml", [PathBuf::from(".")].into_iter()).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn links_are_recognised() {
        assert!(is_link("https://www.youtube.com/watch?v=abc123"));
        assert!(!is_link("ficheiro.mp3"));
        assert!(!is_link("https://a b"));
    }

    /// An accent in the old Windows code page must not hide the lines after it.
    #[test]
    fn a_badly_written_accent_does_not_stop_the_reading() {
        let l: Vec<String> = lines_lossy(&b"Ambr\xf3sio.m4a\r\n[download] 100%\r\n"[..]).collect();
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].trim(), "[download] 100%");
    }

    /// Needs the internet and yt-dlp: PALCO_LINK_TEST=<url>
    #[test]
    #[ignore]
    fn fetches_a_link() {
        let url = std::env::var("PALCO_LINK_TEST").unwrap();
        let out = std::env::temp_dir().join("palco-link-test");
        let rx = fetch_link(url, out, Arc::new(AtomicBool::new(false)));
        loop {
            match rx.recv().unwrap() {
                LinkMsg::Step(s, p) => eprintln!("{p:.2} {s}"),
                LinkMsg::Done(r) => {
                    let (p, desc) = r.unwrap();
                    eprintln!("got {}", p.display());
                    if let Some(l) = desc.as_deref().and_then(studio::lyrics_from_description) {
                        eprintln!("lyrics in the description:\n{l}");
                    }
                    let (_, total) = crate::player::open_source(&p, RATE).unwrap();
                    assert!(total > 10.0 || total == 0.0);
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod whisper_experiments {
    use super::*;

    /// PALCO_STUDIO_DUMP=dir PALCO_WX=cur|seg|nc PALCO_WX_END=95
    #[test]
    #[ignore]
    fn whisper_settings() {
        use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
        let dir = PathBuf::from(std::env::var("PALCO_STUDIO_DUMP").unwrap());
        let mode = std::env::var("PALCO_WX").unwrap_or_default();
        let b = std::fs::read(dir.join(if mode.contains("mix") { "mix.f32" } else { "voice.f32" })).unwrap();
        let voice: Vec<f32> = b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        let end: f32 = std::env::var("PALCO_WX_END").ok().and_then(|s| s.parse().ok()).unwrap_or(95.0);
        let start: f32 = std::env::var("PALCO_WX_START").ok().and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let v16 = studio::resample_mono(&voice[(start * RATE as f32) as usize..((end * RATE as f32) as usize).min(voice.len())], RATE, 16_000);
        let models = dirs::data_dir().unwrap().join("com.tmalaca.palco/modelos");
        let ctx = WhisperContext::new_with_params(models.join(MODELS[1].0).to_str().unwrap(), WhisperContextParameters::default()).unwrap();
        let mut st = ctx.create_state().unwrap();
        let mut p = if mode.contains("greedy") { FullParams::new(SamplingStrategy::Greedy { best_of: 1 }) } else { FullParams::new(SamplingStrategy::BeamSearch { beam_size: 3, patience: -1.0 }) };
        p.set_n_threads(std::env::var("PALCO_WX_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(8));
        p.set_language(Some("pt"));
        let t0 = std::time::Instant::now();
        p.set_token_timestamps(true);
        if mode.contains("cur") || mode == "nc" {
            p.set_max_len(1);
            p.set_split_on_word(true);
        }
        if mode.contains("seg") {
            p.set_no_context(true);
        }
        if mode == "nc" {
            p.set_no_context(true);
        }
        st.full(p, &v16).unwrap();
        eprintln!("whisper took {:.1} s", t0.elapsed().as_secs_f32());
        for s in st.as_iter() {
            eprintln!("{:>6.1} {:>6.1} {}", s.start_timestamp() as f32 / 100.0, s.end_timestamp() as f32 / 100.0, s.to_str_lossy().unwrap_or_default());
        }
    }
}
