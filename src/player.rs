//! Backing tracks and pads (SongbookPro "Backing Tracks", "Pad backing track",
//! "Play/Pause Backing Track", "Restart Backing Track"; MobileSheets "Audio").
//!
//! A track is decoded a little ahead of time by a worker thread (MP3, WAV,
//! OGG, FLAC, AAC/M4A through `symphonia`) so even long files use little
//! memory; the sound card pulls from that queue. A pad is a soft sustained
//! chord on the song's key, made here (no files), fading in and out.

use crate::i18n::tr;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Seconds of decoded sound kept ready.
const AHEAD_S: f32 = 1.5;

struct Shared {
    queue: Mutex<VecDeque<[f32; 2]>>,
    playing: AtomicBool,
    /// frames sent to the speakers since the last load/seek
    played: AtomicU64,
    /// position (s) of the first queued frame after a load/seek
    base_bits: AtomicU32,
    total_bits: AtomicU32,
    gain_bits: AtomicU32,
    ended: AtomicBool,
    pad_on: AtomicBool,
    pad_hz_bits: AtomicU32,
    pad_minor: AtomicBool,
    pad_gain_bits: AtomicU32,
    drum_on: AtomicBool,
    drum_bpm_bits: AtomicU32,
    drum_style: AtomicU32,
    drum_gain_bits: AtomicU32,
    drum_fill: AtomicBool,
}

enum Cmd {
    Load(PathBuf),
    Seek(f32),
    Unload,
}

pub struct Player {
    _stream: cpal::Stream,
    sh: Arc<Shared>,
    tx: Sender<Cmd>,
    rate: u32,
    pub loaded: Option<PathBuf>,
    pub error: Arc<Mutex<Option<String>>>,
}

fn f(bits: &AtomicU32) -> f32 {
    f32::from_bits(bits.load(Ordering::Relaxed))
}

fn setf(bits: &AtomicU32, v: f32) {
    bits.store(v.to_bits(), Ordering::Relaxed)
}

/// Soft pad voice: a few slightly detuned sines per chord note.
struct Pad {
    phases: [f32; 12],
    amp: f32,
    lfo: f32,
}

impl Pad {
    fn next(&mut self, sh: &Shared, rate: f32) -> f32 {
        let on = sh.pad_on.load(Ordering::Relaxed);
        // 2 s fade in, 3 s fade out
        if on {
            self.amp = (self.amp + 1.0 / (2.0 * rate)).min(1.0);
        } else {
            self.amp = (self.amp - 1.0 / (3.0 * rate)).max(0.0);
        }
        if self.amp <= 0.0 {
            return 0.0;
        }
        let root = f(&sh.pad_hz_bits);
        let third = if sh.pad_minor.load(Ordering::Relaxed) { 1.189_207 } else { 1.259_921 };
        let notes = [root * 0.5, root, root * 1.498_307, root * third * 2.0];
        let detune = [0.998, 1.0, 1.003];
        let mut v = 0.0;
        for (i, n) in notes.iter().enumerate() {
            for (j, d) in detune.iter().enumerate() {
                let k = i * 3 + j;
                self.phases[k] = (self.phases[k] + n * d / rate).fract();
                v += (self.phases[k] * std::f32::consts::TAU).sin();
            }
        }
        self.lfo = (self.lfo + 0.18 / rate).fract();
        let swell = 0.85 + 0.15 * (self.lfo * std::f32::consts::TAU).sin();
        v / 12.0 * self.amp * swell * f(&sh.pad_gain_bits)
    }
}

impl Player {
    pub fn open() -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let dev = host.default_output_device().ok_or(tr("sem saída de som"))?;
        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels().max(1) as usize;
        let sh = Arc::new(Shared {
            queue: Mutex::new(VecDeque::new()),
            playing: AtomicBool::new(false),
            played: AtomicU64::new(0),
            base_bits: AtomicU32::new(0f32.to_bits()),
            total_bits: AtomicU32::new(0f32.to_bits()),
            gain_bits: AtomicU32::new(0.8f32.to_bits()),
            ended: AtomicBool::new(false),
            pad_on: AtomicBool::new(false),
            pad_hz_bits: AtomicU32::new(196f32.to_bits()),
            pad_minor: AtomicBool::new(false),
            pad_gain_bits: AtomicU32::new(0.5f32.to_bits()),
            drum_on: AtomicBool::new(false),
            drum_bpm_bits: AtomicU32::new(96f32.to_bits()),
            drum_style: AtomicU32::new(0),
            drum_gain_bits: AtomicU32::new(0.6f32.to_bits()),
            drum_fill: AtomicBool::new(false),
        });
        let s2 = sh.clone();
        let mut pad = Pad { phases: [0.0; 12], amp: 0.0, lfo: 0.0 };
        let mut drums = crate::drums::Drums::default();
        let fr = rate as f32;
        let mut write = move |data: &mut [f32]| {
            let playing = s2.playing.load(Ordering::Relaxed);
            let gain = f(&s2.gain_bits);
            let (d_on, d_bpm, d_style, d_gain) =
                (s2.drum_on.load(Ordering::Relaxed), f(&s2.drum_bpm_bits), s2.drum_style.load(Ordering::Relaxed) as usize, f(&s2.drum_gain_bits));
            let mut q = if playing { s2.queue.try_lock().ok() } else { None };
            let mut n = 0u64;
            for frame in data.chunks_mut(channels) {
                let [l, r] = match q.as_mut().and_then(|q| q.pop_front()) {
                    Some(x) => {
                        n += 1;
                        x
                    }
                    None => [0.0, 0.0],
                };
                let p = pad.next(&s2, fr) + drums.next(d_on, d_bpm, d_style, &s2.drum_fill, fr) * d_gain;
                for (c, o) in frame.iter_mut().enumerate() {
                    let v = if channels == 1 { (l + r) * 0.5 } else if c % 2 == 0 { l } else { r };
                    *o = (v * gain + p).clamp(-1.0, 1.0);
                }
            }
            s2.played.fetch_add(n, Ordering::Relaxed);
        };
        let err = |e| eprintln!("player: {e}");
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
        let (tx, rx) = channel();
        let error = Arc::new(Mutex::new(None));
        let (s3, e3) = (sh.clone(), error.clone());
        std::thread::spawn(move || worker(rx, s3, rate, e3));
        Ok(Self { _stream: stream, sh, tx, rate, loaded: None, error })
    }

    /// Get a track ready (paused at the start).
    pub fn load(&mut self, path: &Path) {
        self.sh.playing.store(false, Ordering::Relaxed);
        let _ = self.tx.send(Cmd::Load(path.to_path_buf()));
        self.loaded = Some(path.to_path_buf());
    }

    pub fn unload(&mut self) {
        self.sh.playing.store(false, Ordering::Relaxed);
        let _ = self.tx.send(Cmd::Unload);
        self.loaded = None;
    }

    pub fn set_playing(&self, on: bool) {
        if on && self.sh.ended.load(Ordering::Relaxed) {
            self.seek(0.0);
        }
        self.sh.playing.store(on, Ordering::Relaxed);
    }

    pub fn playing(&self) -> bool {
        self.sh.playing.load(Ordering::Relaxed)
    }

    pub fn seek(&self, secs: f32) {
        let _ = self.tx.send(Cmd::Seek(secs.max(0.0)));
    }

    pub fn set_gain(&self, g: f32) {
        setf(&self.sh.gain_bits, g);
    }

    /// (position, length) in seconds.
    pub fn position(&self) -> (f32, f32) {
        let pos = f(&self.sh.base_bits) + self.sh.played.load(Ordering::Relaxed) as f32 / self.rate as f32;
        let total = f(&self.sh.total_bits);
        (if total > 0.0 { pos.min(total) } else { pos }, total)
    }

    pub fn ended(&self) -> bool {
        self.sh.ended.load(Ordering::Relaxed) && self.sh.queue.lock().map(|q| q.is_empty()).unwrap_or(true)
    }

    /// Pad on the song's key: `root_hz` of the key's root, minor or major.
    pub fn pad(&self, on: bool, root_hz: f32, minor: bool, gain: f32) {
        setf(&self.sh.pad_hz_bits, root_hz);
        self.sh.pad_minor.store(minor, Ordering::Relaxed);
        setf(&self.sh.pad_gain_bits, gain);
        self.sh.pad_on.store(on, Ordering::Relaxed);
    }

    /// Drum machine: on/off, tempo, groove (index into `drums::STYLES`) and volume.
    pub fn drums(&self, on: bool, bpm: f32, style: usize, gain: f32) {
        setf(&self.sh.drum_bpm_bits, bpm);
        self.sh.drum_style.store(style as u32, Ordering::Relaxed);
        setf(&self.sh.drum_gain_bits, gain);
        self.sh.drum_on.store(on, Ordering::Relaxed);
    }

    /// Play a fill in the next bar, then a crash.
    pub fn drum_fill(&self) {
        self.sh.drum_fill.store(true, Ordering::Relaxed);
    }

    pub fn drums_on(&self) -> bool {
        self.sh.drum_on.load(Ordering::Relaxed)
    }

    pub fn pad_on(&self) -> bool {
        self.sh.pad_on.load(Ordering::Relaxed)
    }
}

/// One open file being decoded.
pub struct Source {
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track: u32,
    rate: u32,
    rs: Resample,
}

pub fn open_source(path: &Path, out_rate: u32) -> Result<(Source, f32), String> {
    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())
        .map_err(|e| crate::tf!("formato não reconhecido: {e}"))?;
    let format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or(tr("sem som no ficheiro"))?;
    let rate = track.codec_params.sample_rate.unwrap_or(44_100);
    let total = track.codec_params.n_frames.map(|n| n as f32 / rate as f32).unwrap_or(0.0);
    let decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| format!("codec: {e}"))?;
    let id = track.id;
    Ok((Source { format, decoder, track: id, rate, rs: Resample::new(rate, out_rate) }, total))
}

impl Source {
    /// Decode the next packet into stereo frames at the output rate; None at the end.
    pub(crate) fn next(&mut self, out: &mut Vec<[f32; 2]>) -> Option<()> {
        use symphonia::core::audio::SampleBuffer;
        use symphonia::core::errors::Error;
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(Error::ResetRequired) => return None,
                Err(_) => return None,
            };
            if packet.track_id() != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let spec = *buf.spec();
                    let ch = spec.channels.count().max(1);
                    let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                    sb.copy_interleaved_ref(buf);
                    let frames: Vec<[f32; 2]> = sb.samples().chunks(ch).map(|c| if ch == 1 { [c[0], c[0]] } else { [c[0], c[1]] }).collect();
                    self.rs.push(&frames, out);
                    return Some(());
                }
                Err(Error::DecodeError(_)) => continue,
                Err(_) => return None,
            }
        }
    }

    fn seek(&mut self, secs: f32) -> f32 {
        use symphonia::core::formats::{SeekMode, SeekTo};
        use symphonia::core::units::Time;
        let t = Time { seconds: secs as u64, frac: secs.fract() as f64 };
        let r = self.format.seek(SeekMode::Coarse, SeekTo::Time { time: t, track_id: Some(self.track) });
        self.decoder.reset();
        self.rs = Resample::new(self.rate, self.rs.dst);
        match r {
            Ok(s) => s.actual_ts as f32 / self.rate as f32,
            Err(_) => 0.0,
        }
    }
}

/// Linear resampler for stereo frames.
pub struct Resample {
    src: u32,
    dst: u32,
    pos: f64,
    prev: [f32; 2],
}

impl Resample {
    pub fn new(src: u32, dst: u32) -> Self {
        // `pos` counts in a virtual list [prev, input...]; 1.0 = first new frame
        Self { src, dst, pos: 1.0, prev: [0.0, 0.0] }
    }

    pub fn push(&mut self, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) {
        if input.is_empty() {
            return;
        }
        if self.src == self.dst {
            out.extend_from_slice(input);
            return;
        }
        let step = self.src as f64 / self.dst as f64;
        let at = |i: usize| if i == 0 { self.prev } else { input[i - 1] };
        let len = input.len();
        while (self.pos.floor() as usize) < len {
            let i = self.pos.floor() as usize;
            let t = (self.pos - i as f64) as f32;
            let (a, b) = (at(i), at(i + 1));
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            self.pos += step;
        }
        self.pos -= len as f64;
        self.prev = input[len - 1];
    }
}

fn worker(rx: Receiver<Cmd>, sh: Arc<Shared>, out_rate: u32, error: Arc<Mutex<Option<String>>>) {
    let mut src: Option<Source> = None;
    let ahead = (AHEAD_S * out_rate as f32) as usize;
    let mut buf = Vec::new();
    loop {
        // commands first
        let cmd = if src.is_some() && !sh.ended.load(Ordering::Relaxed) {
            match rx.try_recv() {
                Ok(c) => Some(c),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(_) => return,
            }
        } else {
            match rx.recv() {
                Ok(c) => Some(c),
                Err(_) => return,
            }
        };
        match cmd {
            Some(Cmd::Load(p)) => {
                if let Ok(mut q) = sh.queue.lock() {
                    q.clear();
                }
                sh.played.store(0, Ordering::Relaxed);
                setf(&sh.base_bits, 0.0);
                sh.ended.store(false, Ordering::Relaxed);
                match open_source(&p, out_rate) {
                    Ok((s, total)) => {
                        setf(&sh.total_bits, total);
                        src = Some(s);
                        if let Ok(mut e) = error.lock() {
                            *e = None;
                        }
                    }
                    Err(e) => {
                        src = None;
                        setf(&sh.total_bits, 0.0);
                        if let Ok(mut x) = error.lock() {
                            *x = Some(e);
                        }
                    }
                }
                continue;
            }
            Some(Cmd::Seek(t)) => {
                if let Some(s) = src.as_mut() {
                    let at = s.seek(t);
                    if let Ok(mut q) = sh.queue.lock() {
                        q.clear();
                    }
                    sh.played.store(0, Ordering::Relaxed);
                    setf(&sh.base_bits, at);
                    sh.ended.store(false, Ordering::Relaxed);
                }
                continue;
            }
            Some(Cmd::Unload) => {
                src = None;
                if let Ok(mut q) = sh.queue.lock() {
                    q.clear();
                }
                continue;
            }
            None => {}
        }
        let Some(s) = src.as_mut() else { continue };
        let queued = sh.queue.lock().map(|q| q.len()).unwrap_or(0);
        if queued >= ahead {
            std::thread::sleep(std::time::Duration::from_millis(20));
            continue;
        }
        buf.clear();
        match s.next(&mut buf) {
            Some(()) => {
                if let Ok(mut q) = sh.queue.lock() {
                    q.extend(buf.iter().copied());
                }
            }
            None => {
                sh.ended.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// Frequency of a pad's root for a key name like "G", "F#m", "Bb".
pub fn pad_root(key: &str) -> Option<(f32, bool)> {
    let (root, minor) = crate::song::key_root(key)?;
    // pads sit around G3–F#4
    let midi = 55 + (root - 7).rem_euclid(12);
    Some((440.0 * 2f32.powf((midi as f32 - 69.0) / 12.0), minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(path: &Path, rate: u32, secs: f32, hz: f32) {
        let n = (rate as f32 * secs) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 4).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 4).to_le_bytes());
        for i in 0..n {
            let v = ((i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * 12000.0) as i16;
            b.extend_from_slice(&v.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn decodes_and_resamples_a_wav() {
        let dir = std::env::temp_dir().join(format!("palco-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        wav(&p, 44_100, 1.0, 440.0);
        let (mut s, total) = open_source(&p, 48_000).unwrap();
        assert!((total - 1.0).abs() < 0.01, "{total}");
        let mut out = Vec::new();
        while s.next(&mut out).is_some() {}
        // 1 s at 48 kHz, give or take a packet edge
        assert!((out.len() as i64 - 48_000).abs() < 200, "{}", out.len());
        let peak = out.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!(peak > 0.3 && peak < 0.4, "{peak}");
        // seek to the middle
        let at = s.seek(0.5);
        assert!((at - 0.5).abs() < 0.05, "{at}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pad_roots() {
        let (g, minor) = pad_root("G").unwrap();
        assert!((g - 196.0).abs() < 0.5 && !minor);
        let (a, minor) = pad_root("Am").unwrap();
        assert!((a - 220.0).abs() < 0.5 && minor);
        let (fs, _) = pad_root("F#").unwrap();
        assert!((fs - 369.99).abs() < 0.5);
    }
}
