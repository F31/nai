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

/// Create the desktop-owned channel and start the pump. Returns the channel
/// name for the session profile; `None` when the channel could not be created.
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
    std::thread::Builder::new()
        .name("nai-stage-mirror".into())
        .spawn(move || pump(owner_ptr))
        .ok()?;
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
/// and stopped after the channel has been idle for [`IDLE_SHUTDOWN`].
struct Encoder {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    stdout: std::process::ChildStdout,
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
        Some(Self {
            child,
            stdin: Some(stdin),
            stdout,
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
        let mut buffer = [0u8; 65_536];
        loop {
            match self.stdout.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let mut pending = buffer[..read].to_vec();
                    for frame in drain_jpeg_frames(&mut pending) {
                        if let Ok(mut latest) = LATEST.lock() {
                            *latest = Some(frame);
                        }
                    }
                }
            }
        }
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
        let size = (width, height);
        if encoder.as_ref().is_none_or(|current| current.size != size) {
            if let Some(current) = encoder.as_mut() {
                current.stop();
            }
            encoder = Encoder::start(size);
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
}
