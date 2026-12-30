//! Stable runtime identifiers shared by the desktop shell, host and engine.
//!
//! These values are frozen because they name running processes, Windows named
//! pipes, environment variables and operator data roots. Centralising them
//! keeps the executable/pipe boundary consistent across crates: a rename of an
//! executable, pipe prefix or operator data root happens here once and is
//! reviewed with its callers (ADR 0211 / ADR 0212).

pub const WORKBENCH_EXE: &str = "nai-workbench.exe";
pub const ENGINE_CONTROL_EXE: &str = "nai-live-control.exe";
pub const AUDIO_OUTPUT_EXE: &str = "nai-audio-output.exe";
pub const STREAM_AUDIO_OUTPUT_EXE: &str = "nai-stream-audio-output.exe";
pub const AUDITION_CONTROL_EXE: &str = "nai-audition-control.exe";
pub const AV_DIAGNOSTIC_EXE: &str = "nai-av-diagnostic.exe";

pub const AUDIO_OUTPUT_STEM: &str = "nai-audio-output";
pub const STREAM_AUDIO_OUTPUT_STEM: &str = "nai-stream-audio-output";
pub const AUDITION_CONTROL_STEM: &str = "nai-audition-control";

pub const STREAM_PIPE_PREFIX: &str = r"\\.\pipe\nai-stream-";
pub const DATA_ROOT_DIRNAME: &str = "nai-workbench";

pub const DEFAULT_EVENT_PORT: u16 = 8796;
pub const DEFAULT_EVENT_BASE_URL: &str = "http://127.0.0.1:8796";

pub const CAPABILITY_WORKBENCH: &str = "workbench";
pub const WINDOW_MAIN: &str = "main";
pub const ENV_WEBVIEW2_EXTRA_ARGS: &str = "NAI_WEBVIEW2_EXTRA_ARGS";
pub const ENV_AVATAR_PYTHON: &str = "NAI_AVATAR_PYTHON";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_identifiers_keep_frozen_values() {
        assert_eq!(WORKBENCH_EXE, "nai-workbench.exe");
        assert_eq!(ENGINE_CONTROL_EXE, "nai-live-control.exe");
        assert_eq!(STREAM_AUDIO_OUTPUT_EXE, "nai-stream-audio-output.exe");
        assert_eq!(STREAM_PIPE_PREFIX, r"\\.\pipe\nai-stream-");
        assert_eq!(DATA_ROOT_DIRNAME, "nai-workbench");
        assert_eq!(DEFAULT_EVENT_PORT, 8796);
        assert_eq!(DEFAULT_EVENT_BASE_URL, "http://127.0.0.1:8796");
    }
}
