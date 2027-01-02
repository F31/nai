//! Voice clone library: operator-owned reference audio admitted locally and
//! registered as named audiocpp server presets. Request-scoped reference
//! audio stays forbidden (ADR 0209); a synthesis request only ever carries
//! the preset name. The library under `<数据根>/voice-library/` is the source
//! of truth; the server `voice_presets` table is its projection.

use nai_workbench_engine::shell_storage::workbench_store::{DataRoot, WorkbenchSetting};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const LIBRARY_DIR: &str = "voice-library";
const ENTRY_AUDIO: &str = "reference.wav";
const ENTRY_META: &str = "voice.json";
const MAX_ENTRIES: usize = 16;
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const MIN_DURATION_MS: u64 = 2_000;
const MAX_DURATION_MS: u64 = 60_000;
const MAX_PRESETS: usize = 64;
const MANAGE_KEY: WorkbenchSetting = WorkbenchSetting::VoiceServiceManage;
const REGISTER_POLL: Duration = Duration::from_secs(180);
const RESTART_WAIT: Duration = Duration::from_secs(120);

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Origin {
    Upload,
    Record,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum State {
    /// Stored locally; the server preset is not (yet) in effect.
    Pending,
    /// The preset was confirmed live via /v1/audio/voices after a restart.
    Active,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    id: String,
    name: String,
    origin: Origin,
    reference_text: String,
    sha256: String,
    duration_ms: u64,
    sample_rate: u32,
    rights_confirmed_at: i64,
    state: State,
}

impl Entry {
    fn preset(&self) -> &str {
        &self.id
    }
}

/// Operator-supplied audiocpp service management: config file to merge
/// presets into, endpoint for health/voice polling, and an optional restart
/// command (program + arguments, never a shell string).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manage {
    #[serde(default)]
    pub config_path: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub restart: Vec<String>,
}

impl Manage {
    fn configured(&self) -> bool {
        !self.config_path.is_empty() && !self.endpoint.is_empty()
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Request {
    List,
    Upload {
        name: String,
        reference_text: String,
        rights: bool,
    },
    /// Admit the staged microphone recording (cache/voice-recording.wav)
    /// through the same checks as an upload.
    SaveRecording {
        name: String,
        reference_text: String,
        rights: bool,
    },
    Delete {
        id: String,
        #[serde(default)]
        force: bool,
    },
    Register {
        id: String,
    },
    ManageRead,
    ManageSave {
        config_path: String,
        endpoint: String,
        restart: Vec<String>,
    },
}

#[derive(Debug, Serialize)]
pub(super) struct Outcome {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    state: State,
    detail: &'static str,
}

#[derive(Serialize)]
pub(super) struct LibraryView {
    entries: Vec<Entry>,
    manage: Manage,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<Outcome>,
}

#[derive(Debug, PartialEq)]
pub(super) struct WavInfo {
    pub channels: u16,
    pub sample_rate: u32,
    pub duration_ms: u64,
}

/// Parse a RIFF/WAVE header. Only PCM16, 8–48 kHz, 1–2 channels is accepted;
/// duration must be 2–60 s. No new codec dependency: the reference clip is
/// small and the format is fixed.
pub(super) fn inspect_wav(bytes: &[u8]) -> Result<WavInfo> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("VOICE_FORMAT");
    }
    let mut offset = 12usize;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    let mut data_bytes: Option<u64> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        offset += 8;
        if offset + size > bytes.len() {
            return Err("VOICE_FORMAT");
        }
        match id {
            b"fmt " => {
                if size < 16 {
                    return Err("VOICE_FORMAT");
                }
                let read16 = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap());
                let encoding = read16(offset);
                let channels = read16(offset + 2);
                let rate = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
                let bits = read16(offset + 14);
                format = Some((encoding, channels, rate, bits));
            }
            b"data" => data_bytes = Some(size as u64),
            _ => {}
        }
        offset += size + (size & 1);
    }
    let (encoding, channels, rate, bits) = format.ok_or("VOICE_FORMAT")?;
    let data = data_bytes.ok_or("VOICE_FORMAT")?;
    if encoding != 1
        || bits != 16
        || !(1..=2).contains(&channels)
        || !(8000..=48000).contains(&rate)
    {
        return Err("VOICE_FORMAT");
    }
    let frame_bytes = u64::from(channels) * 2;
    let duration_ms = data * 1000 / (u64::from(rate) * frame_bytes);
    if !(MIN_DURATION_MS..=MAX_DURATION_MS).contains(&duration_ms) {
        return Err("VOICE_DURATION");
    }
    Ok(WavInfo {
        channels,
        sample_rate: rate,
        duration_ms,
    })
}

fn now_ms() -> Result<i64> {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "VOICE_LIBRARY_IO")?
        .as_millis();
    i64::try_from(ms).map_err(|_| "VOICE_LIBRARY_IO")
}

fn library(data: &DataRoot) -> Result<PathBuf> {
    let dir = data.resolve(LIBRARY_DIR).map_err(|_| "VOICE_LIBRARY_IO")?;
    fs::create_dir_all(&dir).map_err(|_| "VOICE_LIBRARY_IO")?;
    Ok(dir)
}

fn checked_id(id: &str) -> Result<&str> {
    let id = id.trim();
    if id.len() <= 24
        && id.starts_with("v-")
        && id[2..]
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        Ok(id)
    } else {
        Err("VOICE_INVALID")
    }
}

fn checked_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("VOICE_NAME_INVALID");
    }
    Ok(name)
}

fn load_entry(dir: &Path) -> Option<Entry> {
    let raw = fs::read(dir.join(ENTRY_META)).ok()?;
    let entry: Entry = serde_json::from_slice(&raw).ok()?;
    if entry.id != dir.file_name()?.to_str()? {
        return None;
    }
    if !dir.join(ENTRY_AUDIO).is_file() {
        return None;
    }
    Some(entry)
}

pub(super) fn list(data: &DataRoot) -> Result<Vec<Entry>> {
    let root = library(data)?;
    let mut entries = Vec::new();
    for item in fs::read_dir(root).map_err(|_| "VOICE_LIBRARY_IO")? {
        let item = item.map_err(|_| "VOICE_LIBRARY_IO")?;
        if item.file_type().map(|kind| kind.is_dir()).unwrap_or(false)
            && let Some(entry) = load_entry(&item.path())
        {
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(entries)
}

pub(super) fn upload(
    data: &DataRoot,
    source: &Path,
    name: &str,
    reference_text: &str,
    origin: Origin,
    rights: bool,
) -> Result<Entry> {
    if !rights {
        return Err("VOICE_RIGHTS_REQUIRED");
    }
    let name = checked_name(name)?.to_owned();
    let reference_text = reference_text.trim();
    if reference_text.chars().count() < 2
        || reference_text.chars().count() > 200
        || reference_text.chars().any(char::is_control)
    {
        return Err("VOICE_TEXT_INVALID");
    }
    if !source.is_absolute() {
        return Err("VOICE_INVALID");
    }
    let metadata = fs::symlink_metadata(source).map_err(|_| "VOICE_INVALID")?;
    #[cfg(windows)]
    let redirected = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let redirected = metadata.file_type().is_symlink();
    if !metadata.is_file() || redirected {
        return Err("VOICE_INVALID");
    }
    if metadata.len() == 0 || metadata.len() > MAX_BYTES {
        return Err("VOICE_SIZE");
    }
    let mut bytes = Vec::new();
    File::open(source)
        .map_err(|_| "VOICE_INVALID")?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "VOICE_LIBRARY_IO")?;
    if bytes.len() as u64 != metadata.len() {
        return Err("VOICE_SIZE");
    }
    let info = inspect_wav(&bytes)?;
    let sha256 = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let id = format!("v-{}", &sha256[..16]);
    let root = library(data)?;
    let dir = root.join(&id);
    if dir.exists() {
        return Err("VOICE_DUPLICATE");
    }
    if list(data)?.len() >= MAX_ENTRIES {
        return Err("VOICE_LIMIT");
    }
    fs::create_dir(&dir).map_err(|_| "VOICE_LIBRARY_IO")?;
    let result = (|| {
        let mut draft = tempfile::NamedTempFile::new_in(&dir).map_err(|_| "VOICE_LIBRARY_IO")?;
        draft.write_all(&bytes).map_err(|_| "VOICE_LIBRARY_IO")?;
        draft.flush().map_err(|_| "VOICE_LIBRARY_IO")?;
        draft.as_file().sync_all().map_err(|_| "VOICE_LIBRARY_IO")?;
        draft
            .persist_noclobber(dir.join(ENTRY_AUDIO))
            .map_err(|_| "VOICE_LIBRARY_IO")?;
        let entry = Entry {
            id,
            name,
            origin,
            reference_text: reference_text.to_owned(),
            sha256,
            duration_ms: info.duration_ms,
            sample_rate: info.sample_rate,
            rights_confirmed_at: now_ms()?,
            state: State::Pending,
        };
        save_entry(&dir, &entry)?;
        Ok(entry)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    result
}

fn save_entry(dir: &Path, entry: &Entry) -> Result<()> {
    let staged = super::tts_settings::staged(dir, entry).map_err(|_| "VOICE_LIBRARY_IO")?;
    staged
        .persist(dir.join(ENTRY_META))
        .map_err(|_| "VOICE_LIBRARY_IO")?;
    Ok(())
}

pub(super) fn manage(data: &DataRoot) -> Result<Manage> {
    let stored =
        super::setting_state(data, MANAGE_KEY, || Ok(None)).map_err(|_| "VOICE_LIBRARY_IO")?;
    stored
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| "VOICE_MANAGE_INVALID")
        .map(|manage| manage.unwrap_or_default())
}

pub(super) fn save_manage(data: &DataRoot, manage: &Manage) -> Result<()> {
    let original =
        super::setting_state(data, MANAGE_KEY, || Ok(None)).map_err(|_| "VOICE_LIBRARY_IO")?;
    if !manage.config_path.is_empty() {
        let path = Path::new(&manage.config_path);
        if !path.is_absolute() || manage.config_path.len() > 1024 {
            return Err("VOICE_MANAGE_INVALID");
        }
    }
    let scheme_ok = manage.endpoint.is_empty()
        || manage.endpoint.starts_with("http://")
        || manage.endpoint.starts_with("https://");
    if !scheme_ok || manage.endpoint.len() > 512 {
        return Err("VOICE_MANAGE_INVALID");
    }
    if manage.restart.len() > 8
        || manage
            .restart
            .iter()
            .any(|part| part.is_empty() || part.len() > 1024 || part.contains('\0'))
    {
        return Err("VOICE_MANAGE_INVALID");
    }
    super::persist_setting_state(data, MANAGE_KEY, original.as_ref(), manage)
        .map(|_| ())
        .map_err(|error| {
            if error == "MODEL_SETTINGS_CHANGED" {
                "MODEL_SETTINGS_CHANGED"
            } else {
                "VOICE_LIBRARY_IO"
            }
        })
}

fn load_service_config(path: &Path) -> Result<serde_json::Value> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "VOICE_SERVICE_CONFIG_IO")?;
    if !metadata.is_file() || metadata.len() > 1024 * 1024 {
        return Err("VOICE_SERVICE_CONFIG_IO");
    }
    let raw = fs::read(path).map_err(|_| "VOICE_SERVICE_CONFIG_IO")?;
    let value: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|_| "VOICE_SERVICE_CONFIG_INVALID")?;
    if !value.is_object() {
        return Err("VOICE_SERVICE_CONFIG_INVALID");
    }
    Ok(value)
}

/// Insert (Some) or remove (None) a preset on the target model's
/// `voice_presets` table while preserving every other key of the operator's
/// audiocpp config. `voice_presets` is model-scoped in audiocpp; the target
/// model comes from the active TTS config, with a single-model config as
/// the unambiguous fallback.
fn set_preset(
    config: &mut serde_json::Value,
    model: Option<&str>,
    name: &str,
    preset: Option<serde_json::Value>,
) -> Result<()> {
    let models = config
        .get_mut("models")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or("VOICE_SERVICE_CONFIG_INVALID")?;
    let target = match model {
        Some(id) => models
            .iter_mut()
            .find(|entry| entry.get("id").and_then(serde_json::Value::as_str) == Some(id))
            .ok_or("VOICE_SERVICE_MODEL_NOT_FOUND")?,
        None if models.len() == 1 => &mut models[0],
        None => return Err("VOICE_SERVICE_MODEL_REQUIRED"),
    };
    if target.get("voice_presets").is_none() && preset.is_none() {
        return Ok(());
    }
    let table = target
        .as_object_mut()
        .ok_or("VOICE_SERVICE_CONFIG_INVALID")?
        .entry("voice_presets")
        .or_insert_with(|| serde_json::json!({}));
    let table = table
        .as_object_mut()
        .ok_or("VOICE_SERVICE_CONFIG_INVALID")?;
    match preset {
        Some(value) => {
            if !table.contains_key(name) && table.len() >= MAX_PRESETS {
                return Err("VOICE_SERVICE_PRESET_LIMIT");
            }
            table.insert(name.to_owned(), value);
        }
        None => {
            table.remove(name);
        }
    }
    Ok(())
}

fn write_service_config(path: &Path, config: &serde_json::Value) -> Result<()> {
    let dir = path.parent().ok_or("VOICE_SERVICE_CONFIG_IO")?;
    let backup = path.with_extension("nai-backup");
    if !backup.exists() {
        fs::copy(path, &backup).map_err(|_| "VOICE_SERVICE_CONFIG_IO")?;
    }
    let staged = super::tts_settings::staged(dir, config).map_err(|_| "VOICE_SERVICE_CONFIG_IO")?;
    staged
        .persist(path)
        .map_err(|_| "VOICE_SERVICE_CONFIG_IO")?;
    Ok(())
}

fn run_restart(command: &[String]) -> Result<()> {
    let (program, args) = command.split_first().ok_or("VOICE_MANAGE_INCOMPLETE")?;
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| "VOICE_RESTART_FAILED")?;
    let deadline = Instant::now() + RESTART_WAIT;
    loop {
        match child.try_wait().map_err(|_| "VOICE_RESTART_FAILED")? {
            Some(status) if status.success() => return Ok(()),
            Some(_) => return Err("VOICE_RESTART_FAILED"),
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                return Err("VOICE_RESTART_TIMEOUT");
            }
            None => std::thread::sleep(Duration::from_millis(500)),
        }
    }
}

fn poll_preset(endpoint: &str, preset: &str, present: bool, budget: Duration) -> Result<()> {
    let deadline = Instant::now() + budget;
    while Instant::now() < deadline {
        if nai_workbench_host::tts_provider::audiocpp_health(endpoint).is_ok()
            && let Ok(voices) = nai_workbench_host::tts_provider::audiocpp_voices(endpoint)
            && voices.iter().any(|voice| voice == preset) == present
        {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err("VOICE_RESTART_TIMEOUT")
}

fn set_state(data: &DataRoot, entry: &mut Entry, state: State) -> Result<()> {
    entry.state = state;
    save_entry(&library(data)?.join(&entry.id), entry)
}

/// Merge the entry into the audiocpp config, restart if a command is
/// configured, and only mark Active after the preset shows up live.
pub(super) fn register(data: &DataRoot, id: &str) -> Result<Outcome> {
    register_with(data, id, REGISTER_POLL)
}

fn register_with(data: &DataRoot, id: &str, poll: Duration) -> Result<Outcome> {
    let dir = library(data)?.join(checked_id(id)?);
    let mut entry = load_entry(&dir).ok_or("VOICE_NOT_FOUND")?;
    let manage = manage(data)?;
    if !manage.configured() {
        set_state(data, &mut entry, State::Pending)?;
        return Ok(Outcome {
            id: Some(entry.id.clone()),
            state: State::Pending,
            detail: "VOICE_PENDING_NO_MANAGE",
        });
    }
    let config_path = PathBuf::from(&manage.config_path);
    let mut config = load_service_config(&config_path)?;
    let audio = fs::canonicalize(dir.join(ENTRY_AUDIO)).map_err(|_| "VOICE_LIBRARY_IO")?;
    #[cfg(windows)]
    let audio = {
        let text = audio.to_string_lossy();
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
    };
    let model = active_audiocpp_model(data)?;
    set_preset(
        &mut config,
        model.as_deref(),
        entry.preset(),
        Some(serde_json::json!({
            "voice_ref": audio,
            "reference_text": entry.reference_text,
        })),
    )?;
    write_service_config(&config_path, &config)?;
    if manage.restart.is_empty() {
        set_state(data, &mut entry, State::Pending)?;
        return Ok(Outcome {
            id: Some(entry.id.clone()),
            state: State::Pending,
            detail: "VOICE_PENDING_MANUAL_RESTART",
        });
    }
    if let Err(code) = run_restart(&manage.restart) {
        set_state(data, &mut entry, State::Pending)?;
        return Err(code);
    }
    match poll_preset(&manage.endpoint, entry.preset(), true, poll) {
        Ok(()) => {
            set_state(data, &mut entry, State::Active)?;
            Ok(Outcome {
                id: Some(entry.id.clone()),
                state: State::Active,
                detail: "VOICE_REGISTERED",
            })
        }
        Err(code) => {
            set_state(data, &mut entry, State::Pending)?;
            Err(code)
        }
    }
}

/// TTS configs referencing this preset; used to gate deletion honestly.
fn referenced_by(data: &DataRoot, preset: &str) -> Result<Vec<String>> {
    let stored = super::speech_model_state(data).map_err(|_| "VOICE_LIBRARY_IO")?;
    let Some(value) = stored else {
        return Ok(Vec::new());
    };
    let catalog = super::tts_settings::Catalog::from_value(value)?;
    Ok(catalog.audiocpp_voice_references(preset))
}

/// The audiocpp model id of the active TTS config, when it is an audiocpp
/// profile; presets are model-scoped in the server config.
fn active_audiocpp_model(data: &DataRoot) -> Result<Option<String>> {
    let stored = super::speech_model_state(data).map_err(|_| "VOICE_LIBRARY_IO")?;
    let Some(value) = stored else {
        return Ok(None);
    };
    let catalog = super::tts_settings::Catalog::from_value(value)?;
    Ok(catalog.active_audiocpp_model())
}

pub(super) fn delete(data: &DataRoot, id: &str, force: bool) -> Result<Outcome> {
    delete_with(data, id, force, REGISTER_POLL)
}

fn delete_with(data: &DataRoot, id: &str, force: bool, poll: Duration) -> Result<Outcome> {
    let id = checked_id(id)?.to_owned();
    let dir = library(data)?.join(&id);
    let entry = load_entry(&dir).ok_or("VOICE_NOT_FOUND")?;
    if !force && !referenced_by(data, entry.preset())?.is_empty() {
        return Err("VOICE_IN_USE");
    }
    let manage = manage(data)?;
    if manage.configured() {
        let config_path = PathBuf::from(&manage.config_path);
        let mut config = load_service_config(&config_path)?;
        let model = active_audiocpp_model(data)?;
        set_preset(&mut config, model.as_deref(), entry.preset(), None)?;
        write_service_config(&config_path, &config)?;
        fs::remove_dir_all(&dir).map_err(|_| "VOICE_LIBRARY_IO")?;
        if manage.restart.is_empty() {
            return Ok(Outcome {
                id: None,
                state: State::Pending,
                detail: "VOICE_PENDING_MANUAL_RESTART",
            });
        }
        run_restart(&manage.restart)?;
        poll_preset(&manage.endpoint, entry.preset(), false, poll)?;
        return Ok(Outcome {
            id: None,
            state: State::Active,
            detail: "VOICE_DELETED",
        });
    }
    fs::remove_dir_all(&dir).map_err(|_| "VOICE_LIBRARY_IO")?;
    Ok(Outcome {
        id: None,
        state: State::Pending,
        detail: "VOICE_PENDING_NO_MANAGE",
    })
}

pub(super) fn handle(
    data: &DataRoot,
    request: Request,
    source: Option<PathBuf>,
) -> Result<LibraryView> {
    let outcome = match request {
        Request::List | Request::ManageRead => None,
        Request::ManageSave {
            config_path,
            endpoint,
            restart,
        } => {
            save_manage(
                data,
                &Manage {
                    config_path: config_path.trim().to_owned(),
                    endpoint: endpoint.trim().to_owned(),
                    restart,
                },
            )?;
            None
        }
        Request::Upload {
            name,
            reference_text,
            rights,
        } => {
            let source = source.ok_or("VOICE_INVALID")?;
            let entry = upload(
                data,
                &source,
                &name,
                &reference_text,
                Origin::Upload,
                rights,
            )?;
            Some(Outcome {
                id: Some(entry.id.clone()),
                state: entry.state,
                detail: "VOICE_STORED",
            })
        }
        Request::SaveRecording {
            name,
            reference_text,
            rights,
        } => {
            let staged = data
                .resolve("cache/voice-recording.wav")
                .map_err(|_| "VOICE_LIBRARY_IO")?;
            if !staged.is_file() {
                return Err("VOICE_RECORD_NOT_STARTED");
            }
            let entry = upload(
                data,
                &staged,
                &name,
                &reference_text,
                Origin::Record,
                rights,
            )?;
            Some(Outcome {
                id: Some(entry.id.clone()),
                state: entry.state,
                detail: "VOICE_STORED",
            })
        }
        Request::Delete { id, force } => Some(delete(data, &id, force)?),
        Request::Register { id } => Some(register(data, &id)?),
    };
    Ok(LibraryView {
        entries: list(data)?,
        manage: manage(data)?,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, duration_ms: u64) -> Vec<u8> {
        let samples = u64::from(rate) * u64::from(channels) * duration_ms / 1000;
        let data = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data as u32).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
        bytes.extend_from_slice(&(channels * 2).to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data as u32).to_le_bytes());
        bytes.resize(44 + data as usize, 0);
        bytes
    }

    fn root() -> (tempfile::TempDir, DataRoot) {
        let dir = tempfile::tempdir().unwrap();
        let data = DataRoot::open(dir.path()).unwrap();
        (dir, data)
    }

    #[test]
    fn inspect_wav_accepts_pcm16_and_rejects_other_shapes() {
        let info = inspect_wav(&wav(16000, 1, 3000)).unwrap();
        assert_eq!(
            info,
            WavInfo {
                channels: 1,
                sample_rate: 16000,
                duration_ms: 3000
            }
        );
        assert_eq!(
            inspect_wav(&wav(44100, 2, 10000)).unwrap().sample_rate,
            44100
        );
        assert_eq!(inspect_wav(b"not a wave"), Err("VOICE_FORMAT"));
        assert_eq!(inspect_wav(&wav(16000, 1, 1000)), Err("VOICE_DURATION"));
        assert_eq!(inspect_wav(&wav(16000, 1, 61000)), Err("VOICE_DURATION"));
        assert_eq!(inspect_wav(&wav(8000 - 1, 1, 3000)), Err("VOICE_FORMAT"));
        let mut float = wav(16000, 1, 3000);
        float[20] = 3; // IEEE float encoding
        assert_eq!(inspect_wav(&float), Err("VOICE_FORMAT"));
        let mut truncated = wav(16000, 1, 3000);
        truncated.truncate(30);
        assert_eq!(inspect_wav(&truncated), Err("VOICE_FORMAT"));
    }

    #[test]
    fn upload_validates_then_dedupes_by_content() {
        let (tmp, data) = root();
        let source_dir = tempfile::tempdir().unwrap();
        let source = source_dir.path().join("clip.wav");
        fs::write(&source, wav(16000, 1, 5000)).unwrap();
        assert_eq!(
            upload(
                &data,
                &source,
                "音色",
                "你好，这是数字人。",
                Origin::Upload,
                false
            )
            .unwrap_err(),
            "VOICE_RIGHTS_REQUIRED"
        );
        assert_eq!(
            upload(
                &data,
                &source,
                "",
                "你好，这是数字人。",
                Origin::Upload,
                true
            )
            .unwrap_err(),
            "VOICE_NAME_INVALID"
        );
        assert_eq!(
            upload(&data, &source, "音色", "短", Origin::Upload, true).unwrap_err(),
            "VOICE_TEXT_INVALID"
        );
        let entry = upload(
            &data,
            &source,
            "新音色",
            "你好，这是数字人直播。",
            Origin::Upload,
            true,
        )
        .unwrap();
        assert_eq!(entry.state, State::Pending);
        assert!(entry.id.starts_with("v-"));
        assert!(
            data.root()
                .join("voice-library")
                .join(&entry.id)
                .join(ENTRY_AUDIO)
                .is_file()
        );
        assert_eq!(
            upload(
                &data,
                &source,
                "重复",
                "你好，这是数字人直播。",
                Origin::Upload,
                true
            )
            .unwrap_err(),
            "VOICE_DUPLICATE"
        );
        let listed = list(&data).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "新音色");
        assert_eq!(listed[0].duration_ms, 5000);
        let reopened = DataRoot::open(tmp.path()).unwrap();
        assert_eq!(list(&reopened).unwrap().len(), 1);
    }

    #[test]
    fn upload_rejects_bad_audio_and_limit() {
        let (_tmp, data) = root();
        let source_dir = tempfile::tempdir().unwrap();
        let bad = source_dir.path().join("bad.wav");
        fs::write(&bad, b"junk").unwrap();
        assert_eq!(
            upload(
                &data,
                &bad,
                "音色",
                "你好，这是数字人。",
                Origin::Upload,
                true
            )
            .unwrap_err(),
            "VOICE_FORMAT"
        );
        let short = source_dir.path().join("short.wav");
        fs::write(&short, wav(16000, 1, 500)).unwrap();
        assert_eq!(
            upload(
                &data,
                &short,
                "音色",
                "你好，这是数字人。",
                Origin::Upload,
                true
            )
            .unwrap_err(),
            "VOICE_DURATION"
        );
        assert!(list(&data).unwrap().is_empty());
    }

    #[test]
    fn manage_settings_round_trip_and_validate() {
        let (tmp, data) = root();
        assert_eq!(manage(&data).unwrap(), Manage::default());
        assert_eq!(
            save_manage(
                &data,
                &Manage {
                    config_path: "relative.json".into(),
                    endpoint: String::new(),
                    restart: Vec::new(),
                }
            )
            .unwrap_err(),
            "VOICE_MANAGE_INVALID"
        );
        assert_eq!(
            save_manage(
                &data,
                &Manage {
                    config_path: String::new(),
                    endpoint: "ftp://x".into(),
                    restart: Vec::new(),
                }
            )
            .unwrap_err(),
            "VOICE_MANAGE_INVALID"
        );
        let absolute = if cfg!(windows) {
            "C:\\svc\\cosyvoice3.json"
        } else {
            "/srv/cosyvoice3.json"
        };
        let saved = Manage {
            config_path: absolute.into(),
            endpoint: "http://127.0.0.1:50000/v1".into(),
            restart: vec!["/srv/restart.sh".into()],
        };
        save_manage(&data, &saved).unwrap();
        let reopened = DataRoot::open(tmp.path()).unwrap();
        assert_eq!(manage(&reopened).unwrap().config_path, absolute);
    }

    #[test]
    fn merge_presets_preserves_other_keys_and_bounds_table() {
        let mut config =
            serde_json::json!({"port": 50000, "models": [{"id": "cosyvoice3", "task": "tts"}]});
        set_preset(
            &mut config,
            None,
            "v-abc",
            Some(serde_json::json!({"voice_ref": "/a.wav", "reference_text": "t"})),
        )
        .unwrap();
        assert_eq!(config["port"], 50000);
        assert_eq!(
            config["models"][0]["voice_presets"]["v-abc"]["voice_ref"],
            "/a.wav"
        );
        set_preset(&mut config, None, "v-abc", None).unwrap();
        assert!(
            config["models"][0]["voice_presets"]
                .as_object()
                .unwrap()
                .is_empty()
        );
        let mut named = serde_json::json!({"models": [{"id": "a"}, {"id": "b"}]});
        assert_eq!(
            set_preset(&mut named, None, "v-x", Some(serde_json::json!({}))).unwrap_err(),
            "VOICE_SERVICE_MODEL_REQUIRED"
        );
        assert_eq!(
            set_preset(
                &mut named,
                Some("missing"),
                "v-x",
                Some(serde_json::json!({}))
            )
            .unwrap_err(),
            "VOICE_SERVICE_MODEL_NOT_FOUND"
        );
        set_preset(&mut named, Some("b"), "v-x", Some(serde_json::json!({}))).unwrap();
        assert!(
            named["models"][1]["voice_presets"]
                .as_object()
                .unwrap()
                .contains_key("v-x")
        );
        let mut bad = serde_json::json!({"models": [{"id": "a", "voice_presets": ["array"]}]});
        assert_eq!(
            set_preset(&mut bad, None, "v-x", Some(serde_json::json!({}))).unwrap_err(),
            "VOICE_SERVICE_CONFIG_INVALID"
        );
        let mut legacy = serde_json::json!({"model": "cosyvoice3"});
        assert_eq!(
            set_preset(&mut legacy, None, "v-x", Some(serde_json::json!({}))).unwrap_err(),
            "VOICE_SERVICE_CONFIG_INVALID"
        );
    }

    #[test]
    fn register_without_manage_stays_pending_with_guidance() {
        let (_tmp, data) = root();
        let source_dir = tempfile::tempdir().unwrap();
        let source = source_dir.path().join("clip.wav");
        fs::write(&source, wav(16000, 1, 5000)).unwrap();
        let entry = upload(
            &data,
            &source,
            "音色",
            "你好，这是数字人直播。",
            Origin::Upload,
            true,
        )
        .unwrap();
        let outcome = register_with(&data, &entry.id, Duration::from_millis(200)).unwrap();
        assert_eq!(outcome.state, State::Pending);
        assert_eq!(outcome.detail, "VOICE_PENDING_NO_MANAGE");
        assert_eq!(list(&data).unwrap()[0].state, State::Pending);
        assert_eq!(register(&data, "v-nope").unwrap_err(), "VOICE_NOT_FOUND");
        assert_eq!(register(&data, "../escape").unwrap_err(), "VOICE_INVALID");
    }

    #[test]
    fn register_merges_config_and_times_out_honestly_without_server() {
        let (_tmp, data) = root();
        let source_dir = tempfile::tempdir().unwrap();
        let source = source_dir.path().join("clip.wav");
        fs::write(&source, wav(16000, 1, 5000)).unwrap();
        let entry = upload(
            &data,
            &source,
            "音色",
            "你好，这是数字人直播。",
            Origin::Upload,
            true,
        )
        .unwrap();
        let service_dir = tempfile::tempdir().unwrap();
        let config_path = service_dir.path().join("cosyvoice3.json");
        fs::write(
            &config_path,
            serde_json::to_vec(
                &serde_json::json!({"port": 50000, "models": [{"id": "cosyvoice3"}]}),
            )
            .unwrap(),
        )
        .unwrap();
        let restart: Vec<String> = if cfg!(windows) {
            vec!["cmd".into(), "/c".into(), "exit".into(), "0".into()]
        } else {
            vec!["true".into()]
        };
        save_manage(
            &data,
            &Manage {
                config_path: config_path.to_string_lossy().into(),
                endpoint: "http://127.0.0.1:9/v1".into(),
                restart,
            },
        )
        .unwrap();
        assert_eq!(
            register_with(&data, &entry.id, Duration::from_millis(1500)).unwrap_err(),
            "VOICE_RESTART_TIMEOUT"
        );
        let merged: serde_json::Value =
            serde_json::from_slice(&fs::read(&config_path).unwrap()).unwrap();
        assert_eq!(merged["port"], 50000);
        assert_eq!(
            merged["models"][0]["voice_presets"][entry.preset()]["reference_text"],
            "你好，这是数字人直播。"
        );
        assert!(config_path.with_extension("nai-backup").is_file());
        assert_eq!(list(&data).unwrap()[0].state, State::Pending);
    }

    #[test]
    fn delete_gates_on_tts_references_and_removes_preset() {
        let (_tmp, data) = root();
        let source_dir = tempfile::tempdir().unwrap();
        let source = source_dir.path().join("clip.wav");
        fs::write(&source, wav(16000, 1, 5000)).unwrap();
        let entry = upload(
            &data,
            &source,
            "音色",
            "你好，这是数字人直播。",
            Origin::Upload,
            true,
        )
        .unwrap();
        data.compare_workbench_setting(
            WorkbenchSetting::SpeechModels,
            None,
            &serde_json::json!({
                "active": "默认",
                "models": {
                    "默认": {
                        "endpoint": "http://127.0.0.1:50000/v1",
                        "provider": {"audiocpp": {"model": "cosyvoice3", "voice": entry.id, "language": "chinese"}}
                    }
                }
            }),
        )
        .unwrap();
        assert_eq!(delete(&data, &entry.id, false).unwrap_err(), "VOICE_IN_USE");
        let outcome = delete(&data, &entry.id, true).unwrap();
        assert_eq!(outcome.detail, "VOICE_PENDING_NO_MANAGE");
        assert!(list(&data).unwrap().is_empty());
        assert_eq!(
            delete(&data, &entry.id, true).unwrap_err(),
            "VOICE_NOT_FOUND"
        );
    }

    /// Real audiocpp round-trip: upload → merge → operator restart command →
    /// poll until the preset is live → (optionally) delete. Dev-only glue
    /// lives in the operator restart script; the register/poll path is the
    /// production one. Run explicitly:
    ///   NAI_VOICE_CLONE_E2E=1 NAI_VOICE_CLONE_FIXTURE=E:\...\clip.wav \
    ///   NAI_VOICE_CLONE_CONFIG=E:\...\cosyvoice3.json \
    ///   NAI_VOICE_CLONE_RESTART=E:\...\restart-audiocpp.ps1 \
    ///   cargo test ... -- --ignored real_service --nocapture
    /// Set NAI_VOICE_CLONE_KEEP=1 to keep the entry for a synthesis smoke.
    #[test]
    #[ignore = "requires the real audiocpp service"]
    fn real_service_register_and_delete_cycle() {
        if std::env::var("NAI_VOICE_CLONE_E2E").as_deref() != Ok("1") {
            return;
        }
        let fixture = std::env::var("NAI_VOICE_CLONE_FIXTURE").unwrap();
        let owned;
        let data = if let Ok(path) = std::env::var("NAI_VOICE_CLONE_DATA") {
            // Persistent root so a synthesis smoke can run after this test.
            DataRoot::open(path).unwrap()
        } else {
            owned = root();
            owned.1.clone()
        };
        let entry = upload(
            &data,
            Path::new(&fixture),
            "实测音色",
            "你好，这是数字人直播。",
            Origin::Upload,
            true,
        )
        .unwrap();
        save_manage(
            &data,
            &Manage {
                config_path: std::env::var("NAI_VOICE_CLONE_CONFIG").unwrap(),
                endpoint: "http://127.0.0.1:50000/v1".into(),
                restart: vec![
                    "powershell".into(),
                    "-File".into(),
                    std::env::var("NAI_VOICE_CLONE_RESTART").unwrap(),
                ],
            },
        )
        .unwrap();
        let outcome = register(&data, &entry.id).unwrap();
        assert_eq!(outcome.state, State::Active);
        assert_eq!(outcome.detail, "VOICE_REGISTERED");
        assert_eq!(list(&data).unwrap()[0].state, State::Active);
        if std::env::var("NAI_VOICE_CLONE_KEEP").as_deref() == Ok("1") {
            return;
        }
        let outcome = delete(&data, &entry.id, false).unwrap();
        assert_eq!(outcome.detail, "VOICE_DELETED");
        assert!(list(&data).unwrap().is_empty());
    }
}
