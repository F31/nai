//! Bounded microphone recording for voice cloning: up to 60 seconds, saved
//! as 16 kHz mono PCM WAV. This is separate from microphone.rs's real-time
//! relay, which never touches disk by design. Device absence or contention
//! is reported as DeviceUnavailable; no partial files are produced.
use super::DeviceUnavailable;
use cpal::traits::{DeviceTrait, StreamTrait};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::Instant;

pub const MAX_DURATION_MS: u64 = 60_000;
pub const TARGET_RATE: u32 = 16_000;

pub struct Recorder {
    stream: cpal::Stream,
    captured: Arc<Mutex<Vec<f32>>>,
    overflow: Arc<AtomicBool>,
    /// Peak |sample| (i16 scale) since the last `input_peak` poll; the audio
    /// thread only ever raises it, the consumer polls and resets it, so the
    /// real-time callback never blocks on a mutex for this path.
    peak: Arc<AtomicU32>,
    channels: usize,
    sample_rate: u32,
    started: Instant,
}

/// Captured mono clip at TARGET_RATE, ready to write as WAV.
pub struct RecordedClip {
    samples: Vec<i16>,
    pub duration_ms: u64,
}

impl RecordedClip {
    pub fn wav_bytes(&self) -> Vec<u8> {
        let data = (self.samples.len() * 2) as u32;
        let mut bytes = Vec::with_capacity(44 + data as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&TARGET_RATE.to_le_bytes());
        bytes.extend_from_slice(&(TARGET_RATE * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for sample in &self.samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }
}

/// Mono-mix and linearly resample to `to_rate`, converting to PCM16. Pure
/// and deterministic so it can be verified without audio hardware.
fn resample_mono(samples: &[f32], channels: usize, from_rate: u32, to_rate: u32) -> Vec<i16> {
    let frames = samples.len() / channels.max(1);
    let mono = |frame: usize| {
        let base = frame * channels;
        let sum: f32 = samples[base..base + channels].iter().sum();
        sum / channels as f32
    };
    let out_frames = (frames as u64 * u64::from(to_rate) / u64::from(from_rate)) as usize;
    let mut out = Vec::with_capacity(out_frames);
    for index in 0..out_frames {
        let position = index as f64 * f64::from(from_rate) / f64::from(to_rate);
        let lower = position as usize;
        let upper = (lower + 1).min(frames.saturating_sub(1));
        let frac = (position - lower as f64) as f32;
        let value = mono(lower) * (1.0 - frac) + mono(upper) * frac;
        out.push((value.clamp(-1.0, 1.0) * 32767.0) as i16);
    }
    out
}

pub fn start(device: &cpal::Device) -> Result<Recorder, DeviceUnavailable> {
    let supported = device
        .default_input_config()
        .map_err(|_| DeviceUnavailable)?;
    let sample_rate = supported.sample_rate().0;
    let channels = usize::from(supported.channels());
    if !(8000..=48000).contains(&sample_rate) || channels == 0 || channels > 2 {
        return Err(DeviceUnavailable);
    }
    let capacity = sample_rate as usize * channels * MAX_DURATION_MS as usize / 1000;
    let captured = Arc::new(Mutex::new(Vec::with_capacity(capacity)));
    let overflow = Arc::new(AtomicBool::new(false));
    let peak = Arc::new(AtomicU32::new(0));
    let config = supported.config();
    macro_rules! build {
        ($ty:ty, $convert:expr) => {{
            let captured = Arc::clone(&captured);
            let overflow = Arc::clone(&overflow);
            let peak = Arc::clone(&peak);
            device
                .build_input_stream(
                    &config,
                    move |data: &[$ty], _| {
                        // The level meter rides the same callback without
                        // touching the capture mutex: one fetch_max per chunk.
                        let chunk_peak = data
                            .iter()
                            .map(|value| {
                                let converted: f32 = $convert(*value);
                                (converted.abs() * 32768.0) as u32
                            })
                            .max()
                            .unwrap_or(0);
                        peak.fetch_max(chunk_peak, Ordering::Release);
                        // try_lock: the consumer only locks on stop/elapsed, so a
                        // contested callback marks overflow instead of blocking
                        // the audio thread.
                        let Ok(mut buffer) = captured.try_lock() else {
                            overflow.store(true, Ordering::Release);
                            return;
                        };
                        let room = capacity.saturating_sub(buffer.len());
                        if room < data.len() {
                            overflow.store(true, Ordering::Release);
                        }
                        let convert: fn($ty) -> f32 = $convert;
                        buffer.extend(data.iter().take(room).map(|value| convert(*value)));
                    },
                    |_| {},
                    None,
                )
                .map_err(|_| DeviceUnavailable)?
        }};
    }
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build!(f32, |value| value),
        cpal::SampleFormat::I16 => build!(i16, |value| f32::from(value) / 32768.0),
        cpal::SampleFormat::U16 => build!(u16, |value| (f32::from(value) - 32768.0) / 32768.0),
        _ => return Err(DeviceUnavailable),
    };
    stream.play().map_err(|_| DeviceUnavailable)?;
    Ok(Recorder {
        stream,
        captured,
        overflow,
        peak,
        channels,
        sample_rate,
        started: Instant::now(),
    })
}

impl Recorder {
    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// True when the device stopped delivering or the 60 s bound truncated
    /// the capture; the clip is still usable, the flag is surfaced honestly.
    pub fn overflowed(&self) -> bool {
        self.overflow.load(Ordering::Acquire)
    }

    /// Peak input level (i16 scale, 0–32767) observed since the previous
    /// call, resetting it: polling every ~150 ms yields a live level meter.
    pub fn input_peak(&self) -> u16 {
        self.peak.swap(0, Ordering::AcqRel).min(u32::from(u16::MAX)) as u16
    }

    pub fn stop(self) -> Result<RecordedClip, DeviceUnavailable> {
        drop(self.stream);
        let captured = self.captured.lock().map_err(|_| DeviceUnavailable)?;
        if captured.len() < self.channels * self.sample_rate as usize * 2 {
            return Err(DeviceUnavailable);
        }
        let samples = resample_mono(&captured, self.channels, self.sample_rate, TARGET_RATE);
        Ok(RecordedClip {
            duration_ms: samples.len() as u64 * 1000 / u64::from(TARGET_RATE),
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_preserves_length_and_constant_signal() {
        let constant = vec![0.5f32; 48000];
        let out = resample_mono(&constant, 1, 48000, TARGET_RATE);
        assert_eq!(out.len(), 16000);
        assert!(out.iter().all(|sample| (*sample - 16383).abs() <= 1));
        let stereo = vec![0.25f32; 44100 * 2];
        let out = resample_mono(&stereo, 2, 44100, TARGET_RATE);
        assert_eq!(out.len(), 16000);
        assert!(out.iter().all(|sample| (*sample - 8191).abs() <= 1));
    }

    #[test]
    fn resample_clips_and_handles_same_rate() {
        let loud = vec![2.0f32, -2.0, 0.0, 1.0];
        let out = resample_mono(&loud, 1, TARGET_RATE, TARGET_RATE);
        assert_eq!(out, vec![32767, -32767, 0, 32767]);
    }

    #[test]
    fn wav_bytes_have_a_well_formed_header() {
        let clip = RecordedClip {
            samples: vec![0, 1, -1],
            duration_ms: 0,
        };
        let bytes = clip.wav_bytes();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(
            u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            TARGET_RATE
        );
        assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16);
        assert_eq!(bytes.len(), 44 + 6);
    }
}
