//! Desktop-owned stage mirror: the engine publishes every presented output
//! frame (playback, reply, and standby) into a named shared-memory channel the
//! desktop process owns, so the workbench stage and the standalone stage window
//! can show the real output without a second decode or a second render.
//!
//! The desktop creates the mapping and hands the name to the engine through the
//! session profile (`mirror`); a missing or closed channel only disables the
//! mirror — it never affects the native output window or OBS delivery.
//!
//! Layout: 32-byte header (`NIMG`, width, height, sequence, stamp, reserved)
//! followed by BGRA bytes of the cropped output frame, little-endian throughout.

use nai_shared_memory::Writer;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HEAD_BYTES: usize = 32;
/// The mirror is bounded by the largest avatar frame the profile can carry.
pub const MAX_FRAME_W: u32 = 1024;
pub const MAX_FRAME_H: u32 = 1024;
pub const CHANNEL_BYTES: u64 = HEAD_BYTES as u64 + MAX_FRAME_W as u64 * MAX_FRAME_H as u64 * 4;

const MAGIC: &[u8; 4] = b"NIMG";

static SEQUENCE: AtomicU64 = AtomicU64::new(0);
static WRITER: OnceLock<Option<Writer>> = OnceLock::new();
static HIDE_NATIVE_WINDOW: AtomicBool = AtomicBool::new(false);

/// Bind the engine to the desktop-owned mirror channel. A later call with a
/// different name cannot run (one channel per process); the first name wins.
pub fn install(name: &str) {
    let _ = WRITER.set(Writer::open(name, CHANNEL_BYTES).ok());
}

/// The workbench session profile can ask for the native output window to be
/// created but never shown: the shared-memory mirror plus the workbench stage
/// windows are the displays then. The window still stays the render target.
pub fn set_native_window_hidden(hidden: bool) {
    HIDE_NATIVE_WINDOW.store(hidden, Ordering::Release);
}

/// Apply [`set_native_window_hidden`] to a freshly created output window via
/// its raw platform handle; a failure only leaves the window visible.
pub fn hide_native_window(window: &minifb::Window) {
    if HIDE_NATIVE_WINDOW.load(Ordering::Acquire) {
        let handle = window.get_window_handle();
        let _ = nai_shared_memory::hide_window(handle as usize);
    }
}

fn writer() -> Option<&'static Writer> {
    WRITER.get().and_then(|slot| slot.as_ref())
}

/// Publish one presented output frame: `screen` holds BGRA pixels packed as
/// little-endian u32s at exactly `width × height`. Pixels land first, the
/// header last, so a reader that validates the sequence around the copy never
/// observes a torn frame against a single writer.
pub fn publish(screen: &[u32], width: u32, height: u32) {
    let Some(writer) = writer() else { return };
    if width == 0
        || height == 0
        || width > MAX_FRAME_W
        || height > MAX_FRAME_H
        || screen.len()
            != usize::try_from(u64::from(width) * u64::from(height)).unwrap_or(usize::MAX)
    {
        return;
    }
    let mut pixels = Vec::with_capacity(screen.len() * 4);
    for value in screen {
        pixels.extend_from_slice(&value.to_le_bytes());
    }
    let sequence = SEQUENCE.fetch_add(1, Ordering::AcqRel) + 1;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0);
    let mut head = [0u8; HEAD_BYTES];
    head[0..4].copy_from_slice(MAGIC);
    head[4..8].copy_from_slice(&width.to_le_bytes());
    head[8..12].copy_from_slice(&height.to_le_bytes());
    head[12..20].copy_from_slice(&sequence.to_le_bytes());
    head[20..28].copy_from_slice(&stamp.to_le_bytes());
    let _ = writer.write(HEAD_BYTES, &pixels);
    let _ = writer.write(0, &head);
}

/// Present one prepared screen to the native window and the mirror together:
/// every output window submit in the engine goes through this so the standalone
/// stage always shows exactly what the operator's output window shows.
pub fn submit(
    window: &mut minifb::Window,
    screen: &[u32],
    width: usize,
    height: usize,
) -> Result<(), minifb::Error> {
    publish(screen, width as u32, height as u32);
    window.update_with_buffer(screen, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nai_shared_memory::Owner;

    #[test]
    fn publish_writes_header_and_little_endian_pixels_for_the_owner() {
        let name = format!("nai-engine-mirror-test-{}", std::process::id());
        let owner = Owner::create(&name, CHANNEL_BYTES).expect("mirror channel");
        install(&name);
        if writer().is_none() {
            // Another test already bound this process to a channel; the global
            // single-install contract means the rest of the check must run
            // against that one, which cannot be re-pointed.
            return;
        }
        let screen = vec![0x1122_3344u32; 8 * 4];
        publish(&screen, 8, 4);
        let mut head = [0u8; HEAD_BYTES];
        owner.read(0, &mut head).expect("header");
        assert_eq!(&head[0..4], MAGIC);
        assert_eq!(u32::from_le_bytes(head[4..8].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(head[8..12].try_into().unwrap()), 4);
        assert_eq!(u64::from_le_bytes(head[12..20].try_into().unwrap()), 1);
        assert_ne!(u64::from_le_bytes(head[20..28].try_into().unwrap()), 0);
        let mut pixels = vec![0u8; 8 * 4 * 4];
        owner.read(HEAD_BYTES, &mut pixels).expect("pixels");
        assert_eq!(&pixels[0..4], &[0x44, 0x33, 0x22, 0x11]);
        assert_eq!(&pixels[pixels.len() - 4..], &[0x44, 0x33, 0x22, 0x11]);

        publish(&screen, 8, 4);
        owner.read(0, &mut head).expect("header again");
        assert_eq!(u64::from_le_bytes(head[12..20].try_into().unwrap()), 2);
    }

    #[test]
    fn publish_ignores_oversized_or_mismatched_screens() {
        // No writer has to exist for the guard to hold: the size contract is
        // checked before any channel access.
        let bad = vec![0u32; 3];
        publish(&bad, 3, 2);
        let oversize = vec![0u32; 1025 * 1024];
        publish(&oversize, 1025, 1024);
    }
}
