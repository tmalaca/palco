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
#[path = "audio_tests.rs"]
mod tests;
