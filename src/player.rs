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
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// How loud each thing plays, kept with the settings.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Levels {
    /// the metronome is heard (its lamps go on without it)
    pub click: bool,
    pub metronome: f32,
    /// −1 left to 1 right
    pub metronome_pan: f32,
    pub track: f32,
    pub pad: f32,
    pub drums: f32,
    pub tone: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self { click: true, metronome: 1.0, metronome_pan: 0.0, track: 0.8, pad: 0.5, drums: 0.6, tone: 0.5 }
    }
}

/// Seconds of decoded sound kept ready.
const AHEAD_S: f32 = 1.5;

/// Frames put in the queue each time: the sound card never waits for more than this copy.
const PIECE: usize = 1024;

/// The sound card's callback waits for the queue, because going on without it is a hole in the
/// music. So whoever else holds it only copies a few frames: it has all its room from the
/// start (`ahead`), nothing is decoded with it held, and the screen reads `queued` instead.
struct Shared {
    queue: Mutex<VecDeque<[f32; 2]>>,
    /// how many frames are in the queue
    queued: AtomicUsize,
    /// how many it may have
    ahead: usize,
    playing: AtomicBool,
    /// frames sent to the speakers since the last load/seek
    played: AtomicU64,
    /// position (s) of the first queued frame after a load/seek
    base_bits: AtomicU32,
    total_bits: AtomicU32,
    gain_bits: AtomicU32,
    /// the decoder reached the end (the queue may still have sound)
    ended: AtomicBool,
    /// number of the last load (or unload), and of the last one whose file could not be played
    file: AtomicU64,
    failed: AtomicU64,
    /// number of the last load or seek asked for, and of the one the queue holds: while
    /// they differ the queue is of another place, or another song
    asked: AtomicU64,
    held: AtomicU64,
    /// position (s) asked for
    asked_bits: AtomicU32,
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

impl Shared {
    /// The queue holds what was last asked for.
    fn ready(&self) -> bool {
        self.held.load(Ordering::Acquire) == self.asked.load(Ordering::Acquire)
    }

    /// Start the queue again, for request `n`, at `at` seconds.
    fn begin(&self, n: u64, at: f32) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.clear();
        self.queued.store(0, Ordering::Release);
        self.played.store(0, Ordering::Relaxed);
        setf(&self.base_bits, at);
        self.ended.store(false, Ordering::Relaxed);
        self.held.store(n, Ordering::Release);
    }
}

/// Each with the number of the request.
enum Cmd {
    Load(PathBuf, u64),
    Seek(f32, u64),
    Unload(u64),
}

pub struct Player {
    _stream: Option<cpal::Stream>,
    sh: Arc<Shared>,
    tx: Sender<Cmd>,
    rate: u32,
    pub loaded: Option<PathBuf>,
    pub error: Arc<Mutex<Option<String>>>,
    lost: Arc<AtomicBool>,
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

impl Shared {
    fn new(rate: u32) -> Arc<Self> {
        let ahead = (AHEAD_S * rate as f32) as usize;
        Arc::new(Shared {
            queue: Mutex::new(VecDeque::with_capacity(ahead)),
            queued: AtomicUsize::new(0),
            ahead,
            playing: AtomicBool::new(false),
            played: AtomicU64::new(0),
            base_bits: AtomicU32::new(0f32.to_bits()),
            total_bits: AtomicU32::new(0f32.to_bits()),
            gain_bits: AtomicU32::new(0.8f32.to_bits()),
            ended: AtomicBool::new(false),
            file: AtomicU64::new(0),
            failed: AtomicU64::new(u64::MAX),
            asked: AtomicU64::new(0),
            held: AtomicU64::new(0),
            asked_bits: AtomicU32::new(0f32.to_bits()),
            pad_on: AtomicBool::new(false),
            pad_hz_bits: AtomicU32::new(196f32.to_bits()),
            pad_minor: AtomicBool::new(false),
            pad_gain_bits: AtomicU32::new(0.5f32.to_bits()),
            drum_on: AtomicBool::new(false),
            drum_bpm_bits: AtomicU32::new(96f32.to_bits()),
            drum_style: AtomicU32::new(0),
            drum_gain_bits: AtomicU32::new(0.6f32.to_bits()),
            drum_fill: AtomicBool::new(false),
        })
    }
}

/// Track, pad and drums together, one buffer after the other (no device needed).
pub(crate) struct Mixer {
    sh: Arc<Shared>,
    rate: f32,
    channels: usize,
    pad: Pad,
    drums: crate::drums::Drums,
    /// how open the track is (0 to 1): it opens and closes in a few milliseconds, without a click
    open: f32,
    last: [f32; 2],
}

/// Seconds a track takes to come in or go out.
const RAMP_S: f32 = 0.005;

impl Mixer {
    fn new(sh: Arc<Shared>, rate: u32, channels: usize) -> Self {
        Self { sh, rate: rate as f32, channels, pad: Pad { phases: [0.0; 12], amp: 0.0, lfo: 0.0 }, drums: Default::default(), open: 0.0, last: [0.0; 2] }
    }

    pub(crate) fn fill(&mut self, data: &mut [f32]) {
        let (s2, fr, channels) = (&self.sh, self.rate, self.channels);
        let playing = s2.playing.load(Ordering::Relaxed);
        let gain = f(&s2.gain_bits);
        let (d_on, d_bpm, d_style, d_gain) =
            (s2.drum_on.load(Ordering::Relaxed), f(&s2.drum_bpm_bits), s2.drum_style.load(Ordering::Relaxed) as usize, f(&s2.drum_gain_bits));
        let ready = s2.ready();
        let ended = s2.ended.load(Ordering::Acquire);
        let mut q = if playing || self.open > 0.0 { s2.queue.lock().ok() } else { None };
        if playing && ready && self.open == 0.0 && s2.played.load(Ordering::Relaxed) == 0 && f(&s2.base_bits) == 0.0 && q.as_ref().is_some_and(|q| !q.is_empty()) {
            self.open = 1.0; // from its very start: the first note is whole
        }
        let step = 1.0 / (RAMP_S * fr);
        let mut n = 0u64;
        for frame in data.chunks_mut(channels) {
            let sound = q.as_ref().is_some_and(|q| !q.is_empty());
            let to = if playing && ready && sound { 1.0 } else { 0.0 };
            self.open = if self.open < to { (self.open + step).min(to) } else { (self.open - step).max(to) };
            if self.open > 0.0 {
                if let Some(x) = q.as_mut().and_then(|q| q.pop_front()) {
                    n += 1;
                    self.last = x;
                }
            }
            let [l, r] = self.last.map(|v| v * self.open);
            let p = self.pad.next(s2, fr) + self.drums.next(d_on, d_bpm, d_style, &s2.drum_fill, fr) * d_gain;
            for (c, o) in frame.iter_mut().enumerate() {
                let v = if channels == 1 { (l + r) * 0.5 } else if c % 2 == 0 { l } else { r };
                *o = (v * gain + p).clamp(-1.0, 1.0);
            }
        }
        s2.played.fetch_add(n, Ordering::Relaxed);
        if let Some(q) = &q {
            s2.queued.store(q.len(), Ordering::Release);
        }
        if playing && ready && ended && q.is_some_and(|q| q.is_empty()) {
            s2.playing.store(false, Ordering::Relaxed);
        }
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
        let sh = Shared::new(rate);
        let mut mixer = Mixer::new(sh.clone(), rate, channels);
        let mut write = move |data: &mut [f32]| mixer.fill(data);
        let lost = Arc::new(AtomicBool::new(false));
        let err = crate::audio::on_error("player", &lost);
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
        Ok(Self { lost, ..Self::with(Some(stream), sh, rate) })
    }

    /// A player without a sound card, and the mixer that would feed it.
    #[cfg(test)]
    pub(crate) fn silent(rate: u32) -> (Self, Mixer) {
        let sh = Shared::new(rate);
        (Self::with(None, sh.clone(), rate), Mixer::new(sh, rate, 2))
    }

    #[cfg(test)]
    pub(crate) fn lose(&self) {
        self.lost.store(true, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn pad_hz(&self) -> f32 {
        f(&self.sh.pad_hz_bits)
    }

    #[cfg(test)]
    pub(crate) fn drums_bpm(&self) -> f32 {
        f(&self.sh.drum_bpm_bits)
    }

    fn with(stream: Option<cpal::Stream>, sh: Arc<Shared>, rate: u32) -> Self {
        let (tx, rx) = channel();
        let error = Arc::new(Mutex::new(None));
        let (s3, e3) = (sh.clone(), error.clone());
        std::thread::spawn(move || worker(rx, s3, rate, e3));
        Self { _stream: stream, sh, tx, rate, loaded: None, error, lost: Default::default() }
    }

    /// The sound output went away (headphones unplugged, for example).
    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    fn ask(&self, at: f32) -> u64 {
        setf(&self.sh.asked_bits, at);
        self.sh.asked.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Another file, or none: what the last one still has to say no longer matters.
    fn another(&self) -> u64 {
        let n = self.ask(0.0);
        let mut e = self.error.lock().unwrap_or_else(|e| e.into_inner());
        self.sh.file.store(n, Ordering::Release);
        *e = None;
        n
    }

    /// Get a track ready (paused at the start).
    pub fn load(&mut self, path: &Path) {
        self.sh.playing.store(false, Ordering::Relaxed);
        setf(&self.sh.total_bits, 0.0);
        let _ = self.tx.send(Cmd::Load(path.to_path_buf(), self.another()));
        self.loaded = Some(path.to_path_buf());
    }

    pub fn unload(&mut self) {
        self.sh.playing.store(false, Ordering::Relaxed);
        let _ = self.tx.send(Cmd::Unload(self.another()));
        self.loaded = None;
    }

    pub fn set_playing(&self, on: bool) {
        if on && self.ended() {
            self.seek(0.0);
        }
        self.sh.playing.store(on, Ordering::Relaxed);
    }

    pub fn playing(&self) -> bool {
        self.sh.playing.load(Ordering::Relaxed) && !self.failed()
    }

    /// The file could not be played: it has to be loaded again.
    pub fn failed(&self) -> bool {
        self.sh.failed.load(Ordering::Acquire) == self.sh.file.load(Ordering::Acquire)
    }

    pub fn seek(&self, secs: f32) {
        let secs = secs.max(0.0);
        let _ = self.tx.send(Cmd::Seek(secs, self.ask(secs)));
    }

    pub fn set_gain(&self, g: f32) {
        setf(&self.sh.gain_bits, g);
    }

    /// (position, length) in seconds.
    pub fn position(&self) -> (f32, f32) {
        let pos = if self.sh.ready() {
            f(&self.sh.base_bits) + self.sh.played.load(Ordering::Relaxed) as f32 / self.rate as f32
        } else {
            f(&self.sh.asked_bits)
        };
        let total = f(&self.sh.total_bits);
        (if total > 0.0 { pos.min(total) } else { pos }, total)
    }

    pub fn ended(&self) -> bool {
        self.sh.ready() && self.sh.ended.load(Ordering::Acquire) && self.sh.queued.load(Ordering::Acquire) == 0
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
    // (a few bytes that say "1 Hz" would become hours)
    if !(4_000..=768_000).contains(&rate) {
        return Err(crate::tf!("formato não reconhecido: {e}", e = format!("{rate} Hz")));
    }
    let total = track.codec_params.n_frames.map(|n| n as f32 / rate as f32).unwrap_or(0.0);
    let decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|e| crate::tf!("formato não reconhecido: {e}"))?;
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

    /// Go to `secs`; returns where it really is, or None if the file does not allow it.
    fn seek(&mut self, secs: f32) -> Option<f32> {
        use symphonia::core::formats::{SeekMode, SeekTo};
        use symphonia::core::units::Time;
        let t = Time { seconds: secs as u64, frac: secs.fract() as f64 };
        let r = self.format.seek(SeekMode::Coarse, SeekTo::Time { time: t, track_id: Some(self.track) });
        self.decoder.reset();
        self.rs = Resample::new(self.rate, self.rs.dst);
        r.ok().map(|s| s.actual_ts as f32 / self.rate as f32)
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

/// Open a track at `secs`. The beginning is always read afresh: going back to it inside an
/// MP3 loses its first notes.
fn open_at(path: &Path, open: Option<Source>, secs: f32, total: f32, out_rate: u32) -> Result<(Source, f32), String> {
    // the last moment is still inside the file, and playing it ends the track
    let secs = if total > 0.0 { secs.min(total - 0.1) } else { secs };
    if secs > 0.3 {
        if let Some(mut s) = open {
            if let Some(at) = s.seek(secs) {
                return Ok((s, at));
            }
        }
    }
    let (mut s, _) = open_source(path, out_rate)?;
    // a file that cannot be sought is read up to the place
    let (mut skipped, mut buf) = (0, Vec::new());
    while (skipped as f32) < secs * out_rate as f32 {
        buf.clear();
        if s.next(&mut buf).is_none() {
            break;
        }
        skipped += buf.len();
    }
    Ok((s, skipped as f32 / out_rate as f32))
}

fn worker(rx: Receiver<Cmd>, sh: Arc<Shared>, out_rate: u32, error: Arc<Mutex<Option<String>>>) {
    let mut src: Option<Source> = None;
    let mut path = PathBuf::new();
    // sound has come out of the file since it was opened
    let mut heard = false;
    // the load it came from; if there was another since, nobody wants to know
    let mut file = 0;
    let fail = |file: u64, e: String| {
        let mut x = error.lock().unwrap_or_else(|e| e.into_inner());
        if sh.file.load(Ordering::Acquire) == file {
            sh.failed.store(file, Ordering::Release);
            *x = Some(e);
        }
    };
    // decoded, and how much of it is already in the queue
    let (mut buf, mut sent) = (Vec::new(), 0);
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
        if cmd.is_some() {
            buf.clear();
            sent = 0;
        }
        match cmd {
            Some(Cmd::Load(p, n)) => {
                path = p;
                file = n;
                heard = false;
                src = None;
                match open_source(&path, out_rate) {
                    Ok((s, total)) => {
                        setf(&sh.total_bits, total);
                        src = Some(s);
                    }
                    Err(e) => fail(file, e),
                }
                sh.begin(n, 0.0);
                continue;
            }
            Some(Cmd::Seek(t, n)) => {
                let mut at = 0.0;
                if src.is_some() {
                    match open_at(&path, src.take(), t, f(&sh.total_bits), out_rate) {
                        Ok((s, really)) => {
                            src = Some(s);
                            at = really;
                        }
                        Err(e) => fail(file, e),
                    }
                }
                sh.begin(n, at);
                continue;
            }
            Some(Cmd::Unload(n)) => {
                src = None;
                sh.begin(n, 0.0);
                continue;
            }
            None => {}
        }
        let Some(s) = src.as_mut() else { continue };
        let room = sh.ahead.saturating_sub(sh.queued.load(Ordering::Acquire));
        if room == 0 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            continue;
        }
        if sent < buf.len() {
            let piece = &buf[sent..buf.len().min(sent + room.min(PIECE))];
            let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.extend(piece);
            sh.queued.store(q.len(), Ordering::Release);
            sent += piece.len();
            continue;
        }
        buf.clear();
        sent = 0;
        match s.next(&mut buf) {
            Some(()) => heard |= !buf.is_empty(),
            None => {
                if !heard {
                    fail(file, tr("sem som no ficheiro").into());
                }
                sh.ended.store(true, Ordering::Release);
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
        let at = s.seek(0.5).unwrap();
        assert!((at - 0.5).abs() < 0.05, "{at}");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn media(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media").join(name)
    }

    fn hz(v: &[f32]) -> f32 {
        crate::audio::analyze(&v[..4096.min(v.len())], 48_000.0).hz
    }

    /// What the speakers would get in `secs` (left side), as the sound card asks for it.
    fn listen(m: &mut Mixer, secs: f32) -> Vec<f32> {
        let mut out = Vec::new();
        let mut buf = vec![0.0; 2 * 480];
        while out.len() < (secs * 48_000.0) as usize {
            m.fill(&mut buf);
            out.extend(buf.chunks(2).map(|f| f[0]));
            std::thread::sleep(std::time::Duration::from_micros(700));
        }
        out
    }

    fn ready(p: &Player) {
        for _ in 0..500 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            let full = p.sh.queue.lock().unwrap().len() > 24_000;
            if full || p.sh.ended.load(Ordering::Relaxed) || p.error.lock().unwrap().is_some() {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }

    #[test]
    fn every_format_plays_at_its_pitch_and_can_be_sought() {
        for name in ["tone.mp3", "tone.ogg", "tone.flac", "tone.m4a"] {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&media(name));
            p.set_gain(1.0);
            ready(&p);
            assert!((p.position().1 - 3.0).abs() < 0.1, "{name}: {:?}", p.position());
            for (t, want) in [(0.2, 500.0), (1.3, 800.0), (2.4, 1100.0), (0.0, 500.0)] {
                p.seek(t);
                ready(&p);
                assert!((p.position().0 - t).abs() < 0.15, "{name}: {t} -> {:?}", p.position());
                p.set_playing(true);
                let heard = listen(&mut m, 0.4);
                p.set_playing(false);
                listen(&mut m, 0.05);
                assert!((hz(&heard[12_000..]) - want).abs() < 3.0, "{name} at {t}: {} Hz", hz(&heard[12_000..]));
                let quiet = heard.iter().position(|v| v.abs() > 0.1).unwrap();
                assert!(t > 0.0 || quiet < 1500, "{name}: the start is cut, {quiet} silent samples");
            }
        }
    }

    #[test]
    fn a_seek_to_the_very_end_ends_the_track() {
        for name in ["tone.mp3", "tone.ogg", "tone.flac", "tone.m4a"] {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&media(name));
            ready(&p);
            p.set_playing(true);
            p.seek(p.position().1);
            ready(&p);
            assert!(p.position().0 > 2.5, "{name}: {:?}", p.position());
            listen(&mut m, 0.5);
            assert!(!p.playing(), "{name}");
            // and play starts it again
            p.set_playing(true);
            ready(&p);
            let heard = listen(&mut m, 0.5);
            assert!((hz(&heard[12_000..]) - 500.0).abs() < 3.0, "{name}");
        }
    }

    #[test]
    fn the_end_stops_and_a_pause_near_it_does_not_start_over() {
        let (mut p, mut m) = Player::silent(48_000);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        listen(&mut m, 2.3);
        p.set_playing(false);
        listen(&mut m, 0.1);
        std::thread::sleep(std::time::Duration::from_millis(50));
        p.set_playing(true);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let heard = listen(&mut m, 0.2);
        assert!((hz(&heard) - 1100.0).abs() < 5.0, "goes on where it was, {} Hz", hz(&heard));
        listen(&mut m, 1.0);
        assert!(!p.playing(), "the button goes back to play");
        assert!((p.position().0 - 3.0).abs() < 0.05);
    }

    #[test]
    fn another_song_never_starts_with_the_last_one() {
        let dir = std::env::temp_dir().join(format!("palco-next-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let next = dir.join("next.wav");
        wav(&next, 48_000, 2.0, 300.0);
        let (mut p, mut m) = Player::silent(48_000);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        listen(&mut m, 0.2);
        p.load(&next);
        p.set_playing(true);
        assert!(p.position().0 < 0.05, "{:?}", p.position());
        let heard = listen(&mut m, 0.6);
        // (the last one may fade out for a few milliseconds)
        let from = 480 + heard[480..].iter().position(|v| v.abs() > 0.05).unwrap();
        assert!((hz(&heard[from..]) - 300.0).abs() < 3.0, "{} Hz", hz(&heard[from..]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pause_play_and_seek_make_no_click() {
        let (mut p, mut m) = Player::silent(48_000);
        p.set_gain(1.0);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        let mut heard = listen(&mut m, 0.111);
        for _ in 0..4 {
            p.set_playing(false);
            heard.extend(listen(&mut m, 0.053));
            p.set_playing(true);
            heard.extend(listen(&mut m, 0.057));
        }
        p.seek(0.5);
        heard.extend(listen(&mut m, 0.3));
        // the tone itself moves 0.4·2π·500/48000 = 0.026 a sample
        let jump = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.035, "{jump}");
    }

    #[test]
    fn the_decoder_at_work_does_not_make_a_hole() {
        let (mut p, mut m) = Player::silent(48_000);
        p.load(&media("tone.flac"));
        ready(&p);
        p.set_playing(true);
        listen(&mut m, 0.1);
        let sh = p.sh.clone();
        let (tx, rx) = channel();
        let busy = std::thread::spawn(move || {
            let _q = sh.queue.lock().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        });
        rx.recv().unwrap();
        let mut buf = vec![0.0; 960];
        m.fill(&mut buf);
        busy.join().unwrap();
        assert!(buf.iter().any(|v| v.abs() > 0.1), "10 ms of silence");
    }

    #[test]
    fn the_screen_never_waits_for_the_queue_and_it_never_grows() {
        let dir = std::env::temp_dir().join(format!("palco-room-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        // from 8 kHz each packet becomes six times longer
        let slow = dir.join("slow.wav");
        wav(&slow, 8_000, 6.0, 300.0);
        let (mut p, mut m) = Player::silent(48_000);
        let room = p.sh.queue.lock().unwrap().capacity();
        for path in [slow, media("tone.flac"), media("tone.mp3")] {
            p.load(&path);
            ready(&p);
            p.set_playing(true);
            for _ in 0..50 {
                listen(&mut m, 0.03);
                let q = p.sh.queue.lock().unwrap();
                assert!(q.capacity() == room && q.len() <= p.sh.ahead, "{path:?}: {} of {room}", q.len());
            }
        }
        listen(&mut m, 3.0);
        let sh = p.sh.clone();
        let (tx, rx) = channel();
        let busy = std::thread::spawn(move || {
            let _q = sh.queue.lock().unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
        });
        rx.recv().unwrap();
        let t = std::time::Instant::now();
        assert!(p.ended() && t.elapsed().as_millis() < 250, "it waited {:?}", t.elapsed());
        busy.join().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_late_failure_does_not_stop_the_next_track() {
        let dir = std::env::temp_dir().join(format!("palco-late-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.mp3");
        std::fs::write(&junk, vec![7u8; 400_000]).unwrap();
        for _ in 0..10 {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&junk);
            p.load(&media("tone.flac"));
            p.set_playing(true);
            ready(&p);
            listen(&mut m, 0.1);
            assert!(p.playing() && !p.failed() && p.error.lock().unwrap().is_none());
            // but its own failure, with the place changed since, is said
            p.load(&junk);
            p.seek(1.0);
            p.set_playing(true);
            for _ in 0..500 {
                if p.failed() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert!(!p.playing() && p.error.lock().unwrap().is_some());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_damaged_or_unknown_file_says_so_and_does_not_look_like_playing() {
        let dir = std::env::temp_dir().join(format!("palco-bad-{}", crate::sync::new_uid()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("junk.mp3"), vec![7u8; 40_000]).unwrap();
        std::fs::write(dir.join("empty.wav"), b"").unwrap();
        std::fs::write(dir.join("nothing.wav"), crate::audio::wav_header(44_100, 0)).unwrap();
        for path in [dir.join("gone.mp3"), dir.join("junk.mp3"), dir.join("empty.wav"), dir.join("nothing.wav"), media("lossless.m4a")] {
            let (mut p, mut m) = Player::silent(48_000);
            p.load(&path);
            p.set_playing(true);
            ready(&p);
            listen(&mut m, 0.1);
            assert!(p.error.lock().unwrap().is_some(), "{path:?}");
            assert!(!p.playing(), "{path:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pad_and_drums_sound_right_and_never_clip() {
        for rate in [44_100u32, 48_000] {
            let (p, mut m) = Player::silent(rate);
            let (root, minor) = pad_root("Am").unwrap();
            p.pad(true, root, minor, 1.0);
            let mut buf = vec![0.0; 2 * rate as usize * 4];
            m.fill(&mut buf);
            let left: Vec<f32> = buf.chunks(2).map(|f| f[0]).collect();
            let peak = left.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!(peak > 0.3 && peak < 0.99, "pad {peak}");
            assert!(left[..200].iter().all(|v| v.abs() < 0.01), "it comes in slowly");
            p.pad(false, root, minor, 1.0);
            for (style, s) in crate::drums::STYLES.iter().enumerate() {
                p.drums(true, 120.0, style, 1.0);
                m.fill(&mut buf);
                let clipped = buf.iter().filter(|v| v.abs() >= 1.0).count();
                assert_eq!(clipped, 0, "{} clips", s.name);
            }
        }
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
