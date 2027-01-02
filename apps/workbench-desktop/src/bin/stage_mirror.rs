//! Desktop-owned stage mirror: a shared-memory channel the engine writes every
//! presented output frame into, an ffmpeg pump that turns those BGRA frames
//! into JPEG stills, and the `stage://` custom protocol the workbench stage and
//! the standalone stage window poll for the live picture.
//!
//! The desktop owns the mapping (create + read); the engine only opens it for
//! writing through the session profile's `mirror` name. Everything degrades to
//! "no live picture" when the channel is unavailable, ffmpeg is missing, or no
//! engine session is running — the frontend falls back to the portrait preview.

use nai_shared_memory::Owner;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const HEAD_BYTES: usize = 32;
const CHANNEL_BYTES: u64 = HEAD_BYTES as u64 + 1024u64 * 1024 * 4;
const MAX_FRAME_BYTES: usize = 1024 * 1024 * 4;
/// A playback stalled longer than this stops the encoder until new frames arrive.
const IDLE_SHUTDOWN: Duration = Duration::from_secs(15);
/// The pump never re-encodes faster than the presented frame cadence.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

struct Channel {
    owner: Owner,
    name: String,
}

static CHANNEL: OnceLock<Option<Channel>> = OnceLock::new();
static LATEST: Mutex<Option<Vec<u8>>> = Mutex::new(None);
/// Live diagnostics for the `stage://status` probe: where the frame chain
/// stops (engine frames seen, encoder spawn failures, JPEG frames out).
static FRAMES_SEEN: AtomicU64 = AtomicU64::new(0);
static ENCODER_FAILURES: AtomicU64 = AtomicU64::new(0);
static OUTPUT_FRAMES: AtomicU64 = AtomicU64::new(0);
/// Sequence-space restarts (a fresh engine process per playback restarts its
/// counter at one); bumped every time the pump accepts the regression.
static EPOCHS: AtomicU64 = AtomicU64::new(0);
static PUMP_STARTED: AtomicBool = AtomicBool::new(false);

/// Diagnostic snapshot for the `stage://status` probe.
pub struct Status {
    pub channel: bool,
    pub frames_seen: u64,
    pub encoder_failures: u64,
    pub output_frames: u64,
    pub epochs: u64,
}

pub fn status() -> Status {
    Status {
        channel: CHANNEL.get().and_then(|slot| slot.as_ref()).is_some(),
        frames_seen: FRAMES_SEEN.load(std::sync::atomic::Ordering::Relaxed),
        encoder_failures: ENCODER_FAILURES.load(std::sync::atomic::Ordering::Relaxed),
        output_frames: OUTPUT_FRAMES.load(std::sync::atomic::Ordering::Relaxed),
        epochs: EPOCHS.load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// Create the desktop-owned channel and start the pump. Returns the channel
/// name for the session profile; `None` when the channel could not be created.
/// Idempotent: repeated calls (main + builder setup) start at most one pump.
pub fn install() -> Option<&'static str> {
    let slot = CHANNEL.get_or_init(|| {
        let name = format!("nai-stage-mirror-{}", std::process::id());
        let owner = match Owner::create(&name, CHANNEL_BYTES) {
            Ok(owner) => owner,
            Err(_) => {
                eprintln!("[stage-mirror] channel unavailable, live stage disabled");
                return None;
            }
        };
        Some(Channel { owner, name })
    });
    let channel = slot.as_ref()?;
    let owner_ptr: &Owner = &channel.owner;
    if !PUMP_STARTED.swap(true, Ordering::AcqRel) {
        std::thread::Builder::new()
            .name("nai-stage-mirror".into())
            .spawn(move || pump(owner_ptr))
            .ok()?;
    }
    Some(&channel.name)
}

/// The channel name to hand to the engine session profile, if any.
pub fn channel_name() -> Option<String> {
    let slot = CHANNEL.get()?;
    slot.as_ref().map(|channel| channel.name.clone())
}

/// The newest encoded JPEG still, if any.
pub fn latest_jpeg() -> Option<Vec<u8>> {
    LATEST.lock().ok()?.as_ref().map(|jpeg| jpeg.clone())
}

/// One parsed mirror header: width, height and sequence of the newest frame.
fn parse_header(head: &[u8; HEAD_BYTES]) -> Option<(u32, u32, u64)> {
    if &head[0..4] != b"NIMG" {
        return None;
    }
    let width = u32::from_le_bytes(head[4..8].try_into().ok()?);
    let height = u32::from_le_bytes(head[8..12].try_into().ok()?);
    let sequence = u64::from_le_bytes(head[12..20].try_into().ok()?);
    if width == 0
        || height == 0
        || width > 1024
        || height > 1024
        || sequence == 0
        || !usize::try_from(u64::from(width) * u64::from(height) * 4)
            .is_ok_and(|bytes| bytes <= MAX_FRAME_BYTES)
    {
        return None;
    }
    Some((width, height, sequence))
}

/// Drain complete JPEG frames (`FFD8 … FFD9`) from the accumulated stream,
/// leaving any partial trailing frame in `buffer`.
fn drain_jpeg_frames(buffer: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    loop {
        let Some(start) = find_marker(buffer, 0, &[0xFF, 0xD8]) else {
            buffer.clear();
            break;
        };
        match find_marker(buffer, start + 2, &[0xFF, 0xD9]) {
            Some(end) => {
                let frame = buffer[start..end + 2].to_vec();
                buffer.drain(..end + 2);
                if frame.len() >= 4 {
                    frames.push(frame);
                }
            }
            None => {
                buffer.drain(..start);
                break;
            }
        }
    }
    frames
}

fn find_marker(buffer: &[u8], from: usize, marker: &[u8]) -> Option<usize> {
    (from..buffer.len().saturating_sub(marker.len() - 1))
        .find(|at| buffer[*at] == marker[0] && buffer[*at + 1] == marker[1])
}

/// Bounded ffmpeg rawvideo→MJPEG encoder; rebuilt when the frame size changes
/// and stopped after the channel has been idle for [`IDLE_SHUTDOWN`]. The
/// encoder's stdout is drained on its own thread: reading it inline deadlocks
/// the pump, because the muxer only flushes a packet once a later packet (or
/// EOF) arrives.
struct Encoder {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    size: (u32, u32),
}

impl Encoder {
    fn start(size: (u32, u32)) -> Option<Self> {
        let mut command = std::process::Command::new("ffmpeg");
        command
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "bgra",
                "-video_size",
                &format!("{}x{}", size.0, size.1),
                "-framerate",
                "25",
                "-i",
                "pipe:0",
                "-an",
                "-c:v",
                "mjpeg",
                "-q:v",
                "4",
                "-f",
                "image2pipe",
                "-flush_packets",
                "1",
                "pipe:1",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().ok()?;
        let stdin = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        std::thread::Builder::new()
            .name("nai-stage-mirror-out".into())
            .spawn(move || read_jpeg_stream(stdout))
            .ok()?;
        Some(Self {
            child,
            stdin: Some(stdin),
            size,
        })
    }

    fn submit(&mut self, pixels: &[u8]) {
        let Some(stdin) = self.stdin.as_mut() else {
            return;
        };
        if stdin.write_all(pixels).is_err() {
            return;
        }
        let _ = stdin.flush();
    }

    fn stop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.wait();
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Consume ffmpeg's JPEG stream until EOF, keeping the newest complete frame.
fn read_jpeg_stream(mut stdout: std::process::ChildStdout) {
    let mut buffer = [0u8; 65_536];
    let mut pending = Vec::new();
    loop {
        match stdout.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                pending.extend_from_slice(&buffer[..read]);
                for frame in drain_jpeg_frames(&mut pending) {
                    OUTPUT_FRAMES.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut latest) = LATEST.lock() {
                        *latest = Some(frame);
                    }
                }
            }
        }
    }
}

fn pump(owner: &Owner) {
    let mut seen = 0u64;
    let mut encoder: Option<Encoder> = None;
    let mut last_frame = Instant::now() - IDLE_SHUTDOWN;
    let mut head = [0u8; HEAD_BYTES];
    loop {
        std::thread::sleep(POLL_INTERVAL);
        if owner.read(0, &mut head).is_err() {
            continue;
        }
        let Some((width, height, sequence)) = parse_header(&head) else {
            continue;
        };
        if sequence < seen {
            // Every playback spawns a fresh engine process whose sequence
            // counter restarts at one; a regression is a new epoch, not a
            // stale frame. Without this the pump would filter the entire
            // second session and the stage would freeze on the last picture.
            seen = 0;
            EPOCHS.fetch_add(1, Ordering::Relaxed);
        }
        if sequence <= seen {
            if encoder.is_some() && last_frame.elapsed() > IDLE_SHUTDOWN {
                if let Some(current) = encoder.as_mut() {
                    current.stop();
                }
                encoder = None;
            }
            continue;
        }
        seen = sequence;
        last_frame = Instant::now();
        FRAMES_SEEN.fetch_add(1, Ordering::Relaxed);
        let size = (width, height);
        if encoder.as_ref().is_none_or(|current| current.size != size) {
            if let Some(current) = encoder.as_mut() {
                current.stop();
            }
            encoder = Encoder::start(size);
            if encoder.is_none() {
                ENCODER_FAILURES.fetch_add(1, Ordering::Relaxed);
            }
        }
        let bytes = usize::try_from(u64::from(width) * u64::from(height) * 4).unwrap_or(usize::MAX);
        let mut pixels = vec![0u8; bytes];
        if owner.read(HEAD_BYTES, &mut pixels).is_err() {
            continue;
        }
        if let Some(current) = encoder.as_mut() {
            current.submit(&pixels);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_without_the_mirror_contract_are_rejected() {
        let mut head = [0u8; HEAD_BYTES];
        assert_eq!(parse_header(&head), None);
        head[0..4].copy_from_slice(b"NIMG");
        assert_eq!(parse_header(&head), None, "zero size is not a frame");
        head[4..8].copy_from_slice(&768u32.to_le_bytes());
        head[8..12].copy_from_slice(&432u32.to_le_bytes());
        assert_eq!(parse_header(&head), None, "sequence zero is not a frame");
        head[12..20].copy_from_slice(&7u64.to_le_bytes());
        assert_eq!(parse_header(&head), Some((768, 432, 7)));
        head[4..8].copy_from_slice(&1025u32.to_le_bytes());
        assert_eq!(parse_header(&head), None, "oversized frames are rejected");
        head[0..4].copy_from_slice(b"XXXX");
        assert_eq!(parse_header(&head), None, "a foreign magic is rejected");
    }

    #[test]
    fn jpeg_drain_keeps_partial_frames_and_drops_noise() {
        let mut buffer: Vec<u8> = vec![0x12, 0x34];
        assert_eq!(drain_jpeg_frames(&mut buffer), Vec::<Vec<u8>>::new());
        assert!(buffer.is_empty(), "noise before any SOI is dropped");
        let frame = vec![0xFF, 0xD8, 1, 2, 3, 0xFF, 0xD9];
        buffer.extend_from_slice(&frame);
        buffer.extend_from_slice(&[0xFF, 0xD8, 9]);
        let frames = drain_jpeg_frames(&mut buffer);
        assert_eq!(frames, vec![frame]);
        assert_eq!(buffer, vec![0xFF, 0xD8, 9], "the partial frame is kept");
        buffer.extend_from_slice(&[0xFF, 0xD9]);
        assert_eq!(
            drain_jpeg_frames(&mut buffer),
            vec![vec![0xFF, 0xD8, 9, 0xFF, 0xD9]]
        );
        assert!(buffer.is_empty());
    }

    #[test]
    fn install_and_channel_name_are_consistent() {
        // The channel is process-wide; wherever it is available the profile
        // helper exposes the same name the engine will be handed.
        if let Some(name) = install() {
            assert_eq!(channel_name().as_deref(), Some(name));
            assert!(name.starts_with("nai-stage-mirror-"));
        }
    }

    #[test]
    #[ignore = "needs ffmpeg on PATH; run explicitly with --ignored"]
    fn pump_turns_written_frames_into_a_jpeg_and_accepts_an_epoch_restart() {
        let Some(name) = install().map(str::to_owned) else {
            panic!("channel unavailable in a normal desktop environment");
        };
        // Open the mapping exactly like the engine would.
        let writer = nai_shared_memory::Writer::open(&name, CHANNEL_BYTES).expect("writer");
        let (width, height) = (64u32, 48u32);
        let pixels = vec![96u8; (width as usize) * (height as usize) * 4];
        let mut head = [0u8; HEAD_BYTES];
        // Feed ~1.2s of frames at the presented cadence before judging the
        // chain: the encoder may legitimately buffer the first frame.
        for sequence in 1u64..=30 {
            head[0..4].copy_from_slice(b"NIMG");
            head[4..8].copy_from_slice(&width.to_le_bytes());
            head[8..12].copy_from_slice(&height.to_le_bytes());
            head[12..20].copy_from_slice(&sequence.to_le_bytes());
            writer.write(HEAD_BYTES, &pixels).expect("pixels");
            writer.write(0, &head).expect("head");
            std::thread::sleep(Duration::from_millis(40));
            if let Some(jpeg) = latest_jpeg() {
                assert!(
                    jpeg.starts_with(&[0xFF, 0xD8]),
                    "JPEG stream starts with SOI"
                );
                assert!(jpeg.ends_with(&[0xFF, 0xD9]), "JPEG stream ends with EOI");
                // Epoch restart: a fresh engine process per playback restarts
                // its sequence at one; the pump must accept the regression and
                // encode the new session's frames, not filter them as stale.
                // Drain the first epoch's in-flight output first so a later
                // growth cannot be its asynchronous tail.
                std::thread::sleep(Duration::from_millis(600));
                let before = status().output_frames;
                for restart in 1u64..=15 {
                    head[12..20].copy_from_slice(&restart.to_le_bytes());
                    writer.write(HEAD_BYTES, &pixels).expect("pixels");
                    writer.write(0, &head).expect("head");
                    std::thread::sleep(Duration::from_millis(40));
                    let after = status();
                    if after.epochs >= 1 && after.output_frames > before {
                        return;
                    }
                }
                let diagnosis = status();
                panic!(
                    "epoch-restarted frames never encoded: frames_seen={} output_frames={} (before {}) epochs={}",
                    diagnosis.frames_seen, diagnosis.output_frames, before, diagnosis.epochs,
                );
            }
        }
        let diagnosis = status();
        panic!(
            "no JPEG after 30 frames: channel={} frames_seen={} encoder_failures={} output_frames={}",
            diagnosis.channel,
            diagnosis.frames_seen,
            diagnosis.encoder_failures,
            diagnosis.output_frames,
        );
    }
}
