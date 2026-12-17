//! Cross-platform native microphone recording (`cpal` + `hound`) and playback (`rodio`).

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use cpal::SampleFormat;
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};

/// Lists available microphone input device names on the current host.
#[must_use]
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| d.name().ok())
        .filter(|name| !name.to_ascii_lowercase().contains(".monitor"))
        .collect()
}

/// Active native microphone recorder writing 16 kHz mono PCM WAV and live RMS amplitude.
pub struct VoiceRecorderHandle {
    path: PathBuf,
    stop_flag: Arc<AtomicBool>,
    rms_bits: Arc<AtomicU32>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl VoiceRecorderHandle {
    /// Starts capturing audio from `preferred_device` (or the system default input device).
    ///
    /// # Errors
    /// Returns an error if no input device is available or the audio stream cannot be opened.
    #[expect(clippy::too_many_lines)]
    pub fn start(path: PathBuf, preferred_device: Option<&str>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = if let Some(wanted) = preferred_device {
            host.input_devices()
                .ok()
                .and_then(|mut devs| devs.find(|d| d.name().ok().as_deref() == Some(wanted)))
                .or_else(|| host.default_input_device())
        } else {
            host.default_input_device()
        }
        .ok_or_else(|| "No microphone input device available".to_owned())?;

        let supported = device
            .default_input_config()
            .map_err(|err| format!("Failed to query input config: {err}"))?;
        let sample_format = supported.sample_format();
        let channels = usize::from(supported.channels().max(1));
        let in_rate = supported.sample_rate().0.max(8_000);
        let stream_config: cpal::StreamConfig = supported.into();

        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let writer = hound::WavWriter::create(&path, spec)
            .map_err(|err| format!("Failed to create WAV file: {err}"))?;
        let writer = Arc::new(Mutex::new(Some(writer)));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let rms_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));

        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let stop_clone = Arc::clone(&stop_flag);
        let rms_clone = Arc::clone(&rms_bits);
        let writer_clone = Arc::clone(&writer);

        let worker = std::thread::spawn(move || {
            let err_fn = |err| {
                let _ = err;
            };
            let res_state = Arc::new(Mutex::new(ResampleState::new(in_rate, 16_000, channels)));
            let stream_res = match sample_format {
                SampleFormat::F32 => {
                    let w = Arc::clone(&writer_clone);
                    let r = Arc::clone(&rms_clone);
                    let rs = Arc::clone(&res_state);
                    device.build_input_stream(
                        &stream_config,
                        move |data: &[f32], _| {
                            push_samples(data.iter().copied(), &w, &r, &rs);
                        },
                        err_fn,
                        None,
                    )
                }
                SampleFormat::I16 => {
                    let w = Arc::clone(&writer_clone);
                    let r = Arc::clone(&rms_clone);
                    let rs = Arc::clone(&res_state);
                    device.build_input_stream(
                        &stream_config,
                        move |data: &[i16], _| {
                            push_samples(
                                data.iter().map(|&s| f32::from(s) / f32::from(i16::MAX)),
                                &w,
                                &r,
                                &rs,
                            );
                        },
                        err_fn,
                        None,
                    )
                }
                SampleFormat::U16 => {
                    let w = Arc::clone(&writer_clone);
                    let r = Arc::clone(&rms_clone);
                    let rs = Arc::clone(&res_state);
                    device.build_input_stream(
                        &stream_config,
                        move |data: &[u16], _| {
                            push_samples(
                                data.iter().map(|&s| (f32::from(s) - 32_768.0) / 32_768.0),
                                &w,
                                &r,
                                &rs,
                            );
                        },
                        err_fn,
                        None,
                    )
                }
                _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
            };

            let stream = match stream_res {
                Ok(s) => s,
                Err(err) => {
                    let _ = ready_tx.send(Err(format!("Failed to open audio input stream: {err}")));
                    return;
                }
            };
            if let Err(err) = stream.play() {
                let _ = ready_tx.send(Err(format!("Failed to start audio stream: {err}")));
                return;
            }
            let _ = ready_tx.send(Ok(()));

            while !stop_clone.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            drop(stream);
            if let Ok(mut guard) = writer_clone.lock()
                && let Some(w) = guard.take()
            {
                let _ = w.finalize();
            }
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                path,
                stop_flag,
                rms_bits,
                worker: Some(worker),
            }),
            Ok(Err(err)) => {
                let _ = worker.join();
                let _ = std::fs::remove_file(&path);
                Err(err)
            }
            Err(_) => {
                let _ = std::fs::remove_file(&path);
                Err("Audio recorder thread exited unexpectedly".to_owned())
            }
        }
    }

    /// Returns the most recent normalized microphone RMS level (`0.0..=1.0`).
    #[must_use]
    pub fn rms_level(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    /// Stops recording, finalizes the WAV header, and returns the saved file path.
    pub fn stop_and_save(mut self) -> PathBuf {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.path.clone()
    }

    /// Stops recording and deletes the temporary WAV file.
    pub fn discard(mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for VoiceRecorderHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

struct ResampleState {
    in_rate: u32,
    out_rate: u32,
    channels: usize,
    phase: f64,
}

impl ResampleState {
    const fn new(in_rate: u32, out_rate: u32, channels: usize) -> Self {
        Self {
            in_rate,
            out_rate,
            channels,
            phase: 0.0,
        }
    }
}

fn push_samples(
    samples: impl Iterator<Item = f32>,
    writer: &Arc<Mutex<Option<hound::WavWriter<std::io::BufWriter<File>>>>>,
    rms_bits: &Arc<AtomicU32>,
    res_state: &Arc<Mutex<ResampleState>>,
) {
    let raw: Vec<f32> = samples.collect();
    if raw.is_empty() {
        return;
    }

    let Ok(mut rs) = res_state.lock() else {
        return;
    };
    let ch = rs.channels.max(1);
    let frames = raw.len() / ch;
    if frames == 0 {
        return;
    }

    let mut mono = Vec::with_capacity(frames);
    let mut sum_sq = 0.0_f32;
    #[expect(clippy::cast_precision_loss)]
    let ch_f = ch as f32;
    for frame in raw.chunks_exact(ch) {
        let avg = frame.iter().copied().sum::<f32>() / ch_f;
        sum_sq += avg * avg;
        mono.push(avg);
    }
    #[expect(clippy::cast_precision_loss)]
    let rms = (sum_sq / mono.len() as f32).sqrt().clamp(0.0, 1.0);
    rms_bits.store(rms.to_bits(), Ordering::Relaxed);

    let step = f64::from(rs.in_rate) / f64::from(rs.out_rate);
    let mut out_pcm = Vec::new();
    let mut pos = rs.phase;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    while pos >= 0.0 && (pos as usize) < mono.len() {
        let idx = pos as usize;
        let sample = mono[idx].clamp(-1.0, 1.0);
        #[expect(clippy::cast_possible_truncation)]
        let pcm = (sample * f32::from(i16::MAX)) as i16;
        out_pcm.push(pcm);
        pos += step;
    }
    #[expect(clippy::cast_precision_loss)]
    {
        rs.phase = pos - mono.len() as f64;
    }
    drop(rs);

    if let Ok(mut guard) = writer.lock()
        && let Some(ref mut w) = *guard
    {
        for s in out_pcm {
            let _ = w.write_sample(s);
        }
    }
}

/// Active native WAV audio player powered by `rodio`.
pub struct VoicePlayerHandle {
    stop_flag: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl VoicePlayerHandle {
    /// Plays `path` on the system's default output device in a background thread.
    ///
    /// # Errors
    /// Returns an error if the output stream or WAV decoder cannot be initialized.
    pub fn play(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|err| format!("Failed to open WAV: {err}"))?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let fin_clone = Arc::clone(&finished);

        let worker = std::thread::spawn(move || {
            let Ok((_stream, handle)) = rodio::OutputStream::try_default() else {
                fin_clone.store(true, Ordering::Relaxed);
                return;
            };
            let Ok(sink) = rodio::Sink::try_new(&handle) else {
                fin_clone.store(true, Ordering::Relaxed);
                return;
            };
            let Ok(source) = rodio::Decoder::new(BufReader::new(file)) else {
                fin_clone.store(true, Ordering::Relaxed);
                return;
            };
            sink.append(source);
            while !sink.empty() && !stop_clone.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            sink.stop();
            fin_clone.store(true, Ordering::Relaxed);
        });

        Ok(Self {
            stop_flag,
            finished,
            worker: Some(worker),
        })
    }

    /// Returns `true` when playback has finished or stopped.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    /// Stops playback immediately.
    pub fn stop(mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for VoicePlayerHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}
