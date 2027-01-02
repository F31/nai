//! Voice-clip recorder façade for the desktop shell. Voice-cloning recording
//! is a shell service, not a domain port with competing implementations, so
//! the host wraps the cpal adapter directly and the shell sees only host
//! types: `apps/workbench-desktop/src` must not name `nai_audio_cpal`
//! (S2 desktop adapter redline, ADR 0227). The error strings are the command
//! surface's existing codes, which the shell forwards verbatim.

use nai_audio_cpal::microphone;
use nai_audio_cpal::recorder;

const UNAVAILABLE: &str = "VOICE_RECORD_UNAVAILABLE";
const TOO_SHORT: &str = "VOICE_RECORD_TOO_SHORT";

/// A recording in progress on the default input device. Dropping it stops
/// the capture stream, matching the adapter's own drop semantics.
pub struct Recorder(recorder::Recorder);

/// Captured clip data, owned by the host: WAV bytes at the adapter's fixed
/// target rate plus the duration in milliseconds.
pub struct Clip {
    pub wav_bytes: Vec<u8>,
    pub duration_ms: u64,
}

/// Starts recording the default input device, up to the adapter's bounded
/// duration. Device absence or contention is reported as
/// `VOICE_RECORD_UNAVAILABLE`.
pub fn start_default() -> Result<Recorder, &'static str> {
    let device = microphone::devices(true)
        .map_err(|_| UNAVAILABLE)?
        .into_iter()
        .find(|(_, info)| info.is_default)
        .map(|(device, _)| device)
        .ok_or(UNAVAILABLE)?;
    recorder::start(&device)
        .map_err(|_| UNAVAILABLE)
        .map(Recorder)
}

impl Recorder {
    /// Whether the bounded buffer overflowed while capturing.
    pub fn overflowed(&self) -> bool {
        self.0.overflowed()
    }

    /// Peak input level (i16 scale) since the previous poll, resetting it;
    /// the workbench stage polls this while the microphone is open to draw
    /// the live level meter in place of the removed "语音提问" label.
    pub fn input_peak(&self) -> u16 {
        self.0.input_peak()
    }

    /// Stops the recording and returns the captured clip; a clip shorter
    /// than the minimum is reported as `VOICE_RECORD_TOO_SHORT`.
    pub fn stop(self) -> Result<Clip, &'static str> {
        let clip = self.0.stop().map_err(|_| TOO_SHORT)?;
        Ok(Clip {
            wav_bytes: clip.wav_bytes(),
            duration_ms: clip.duration_ms,
        })
    }
}
