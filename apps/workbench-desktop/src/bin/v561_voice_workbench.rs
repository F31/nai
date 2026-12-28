#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! Current single-room AV entry. No legacy DB or audio-only fallback.
use nai_contracts::studio_live::{Event, Kind};
use nai_contracts::workbench::WorkbenchError;
use nai_foundation_sqlite::v561::{
    V561AssetKind, V561DataRoot, V561ImportOptions, V561StoreError, V561WorkbenchSetting,
};
use nai_workbench_host::v561_live::Controller;
use prost::Message;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
#[path = "v561_faq/mod.rs"]
mod confirmed_faq;
mod v561_chat;
mod v561_avatar_stage;
mod v561_faq_catalog;
mod v561_danmaku_bridge;
mod v561_live_director;
mod v561_narrative_library;
mod v561_storytelling_skill;
mod v561_seven_domain_memory;
mod v561_playback_checkpoint;
mod v561_unattended_safety;
mod v561_session_evidence;
mod v561_gift_thanks;
mod v561_viewer_memory;
#[cfg(test)]
mod v561_same_room_acceptance;
mod v561_scene;
mod v561_trial;
mod v561_tts_settings;
mod v561_video_library;
mod v561_voice_library;
mod v561_visual_settings;

use v561_avatar_stage::{CropSetting, VisualClock};
use v561_live_director::{
    DirectorError, DirectorRequest, DirectorTask, LiveDirector, PlaybackReceipt, PlaybackState,
    director_now,
};
use v561_narrative_library::{
    CatalogView, LibraryStore, NarrativeLibrary, Request as LibraryRequest,
};
use v561_playback_checkpoint::{
    CheckpointState, CrashPoint, PlaybackCheckpoint, UnknownDisposition,
};
use v561_seven_domain_memory::{
    MemoryDomain, MemoryScope, MemoryStore as SevenDomainMemoryStore, MemorySubject,
    SevenDomainMemory,
};
use v561_storytelling_skill::{
    Config as StoryConfig, FallbackDecision, Prefetch as StoryPrefetch, StoryGenerator, StorySkill,
    StoryStore, VoteOutcome,
};
use v561_unattended_safety::{
    CallKind as SafetyCallKind, CallStatus as SafetyCallStatus, FallbackAction, FaultKind,
    PreflightInput, SafetyPolicy, UnattendedSafety,
};
use v561_session_evidence::{
    CallStatus as EvidenceCallStatus, EvidenceLayer, EventInput, SessionEvidence, TraceStage,
};

fn data_path(data: &V561DataRoot, path: &str) -> Result<PathBuf, String> {
    data.resolve(path)
        .map_err(|_| "DATA_ROOT_UNAVAILABLE".into())
}
struct SelectedSession {
    controller: Option<Arc<Controller>>,
    profile: PathBuf,
    _profile_files: Vec<tempfile::NamedTempFile>,
    faq: Result<confirmed_faq::ConfirmedFaq, &'static str>,
    memory: confirmed_faq::Memory,
}
struct Live {
    controller: Mutex<Option<SelectedSession>>,
    runtime: PathBuf,
    data: Result<V561DataRoot, String>,
    importing: Arc<Mutex<()>>,
    trial: Mutex<v561_trial::Trial>,
    recording: Mutex<Option<nai_audio_cpal::recorder::Recorder>>,
    live_inbox: Mutex<LiveInbox>,
    error: Mutex<String>,
    drill: Mutex<confirmed_faq::drill::Drill>,
}
fn live_action(
    live: &Live,
    action: impl FnOnce(&Controller) -> Result<(), String>,
) -> Result<(), String> {
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    if trial.opened
        || trial
            .audio
            .as_ref()
            .is_some_and(|audio| audio.status().busy)
    {
        return Err("TRIAL_ACTIVE".into());
    }
    let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    if inbox.voice_mode || inbox.voice_busy() || inbox.narration.is_some() {
        return Err("LIVE_VOICE_ACTIVE".into());
    }
    action(&*controller(live)?)
}

#[tauri::command]
fn v561_trial_enter(live: tauri::State<Live>) -> Result<u32, String> {
    let mut trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    if controller(&live).is_ok_and(|controller| controller.status().busy) {
        return Err("BUSY".into());
    }
    let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    if inbox.voice_busy() || inbox.narration.is_some() {
        return Err("LIVE_VOICE_ACTIVE".into());
    }
    drop(inbox);
    let epoch = trial.enter()?;
    close_live_inbox(&live);
    Ok(epoch)
}

#[tauri::command]
fn v561_trial_status(live: tauri::State<Live>, epoch: u32) -> Result<Vec<u8>, String> {
    use nai_contracts::studio_audition::{Event, Kind};
    let mut trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    trial.check(epoch)?;
    let mut event = trial
        .audio
        .as_ref()
        .map(|audio| audio.status())
        .unwrap_or(Event {
            version: 1,
            kind: Kind::Idle as i32,
            ..Default::default()
        });
    event.config_label.clear();
    trial.observe_audio(&event, std::time::Instant::now());
    Ok(event.encode_to_vec())
}

fn setting_state(
    data: &V561DataRoot,
    key: V561WorkbenchSetting,
    legacy: impl FnOnce() -> Result<Option<serde_json::Value>, String>,
) -> Result<Option<serde_json::Value>, String> {
    let stored = data.workbench_setting(key).map_err(|_| "MODEL_DB_IO")?;
    if stored.is_some() {
        return Ok(stored);
    }
    let Some(import) = legacy()? else {
        return Ok(None);
    };
    data.compare_workbench_setting(key, None, &import)
        .map_err(|_| "MODEL_DB_IO")?;
    data.workbench_setting(key)
        .map_err(|_| "MODEL_DB_IO".into())
}

fn persist_setting_state(
    data: &V561DataRoot,
    key: V561WorkbenchSetting,
    expected: Option<&serde_json::Value>,
    value: &impl serde::Serialize,
) -> Result<serde_json::Value, String> {
    let value = serde_json::to_value(value).map_err(|_| "MODEL_DB_IO")?;
    if !data
        .compare_workbench_setting(key, expected, &value)
        .map_err(|_| "MODEL_DB_IO")?
    {
        return Err("MODEL_SETTINGS_CHANGED".into());
    }
    data.workbench_setting(key)
        .map_err(|_| "MODEL_DB_IO")?
        .ok_or("MODEL_DB_IO".into())
}

struct SqliteLibraryStore<'a> {
    data: &'a V561DataRoot,
}

impl LibraryStore for SqliteLibraryStore<'_> {
    fn load(&self) -> std::result::Result<Option<serde_json::Value>, &'static str> {
        self.data
            .workbench_setting(V561WorkbenchSetting::NarrativeLibrary)
            .map_err(|_| "NARRATIVE_IO")
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> std::result::Result<serde_json::Value, &'static str> {
        if !self
            .data
            .compare_workbench_setting(V561WorkbenchSetting::NarrativeLibrary, expected, value)
            .map_err(|_| "NARRATIVE_IO")?
        {
            return Err("NARRATIVE_CONFLICT");
        }
        self.load()?.ok_or("NARRATIVE_IO")
    }
}

fn narrative_library(
    data: &V561DataRoot,
) -> std::result::Result<NarrativeLibrary<SqliteLibraryStore<'_>>, String> {
    NarrativeLibrary::open(SqliteLibraryStore { data }).map_err(|code| code.to_owned())
}

struct SqliteSevenDomainMemoryStore<'a> {
    data: &'a V561DataRoot,
}

impl SevenDomainMemoryStore for SqliteSevenDomainMemoryStore<'_> {
    fn load(&self) -> std::result::Result<Option<serde_json::Value>, &'static str> {
        self.data
            .workbench_setting(V561WorkbenchSetting::SevenDomainMemory)
            .map_err(|_| "MEMORY_IO")
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> std::result::Result<serde_json::Value, &'static str> {
        if !self
            .data
            .compare_workbench_setting(V561WorkbenchSetting::SevenDomainMemory, expected, value)
            .map_err(|_| "MEMORY_IO")?
        {
            return Err("MEMORY_CONFLICT");
        }
        self.load()?.ok_or("MEMORY_IO")
    }
}

fn seven_domain_memory(
    data: &V561DataRoot,
) -> std::result::Result<SevenDomainMemory<SqliteSevenDomainMemoryStore<'_>>, String> {
    SevenDomainMemory::open(SqliteSevenDomainMemoryStore { data }).map_err(|code| code.to_owned())
}

fn playback_checkpoint(data: &V561DataRoot) -> std::result::Result<PlaybackCheckpoint, String> {
    let stored = data
        .workbench_setting(V561WorkbenchSetting::PlaybackCheckpoint)
        .map_err(|_| "CHECKPOINT_IO".to_owned())?;
    PlaybackCheckpoint::open(stored).map_err(|code| code.to_owned())
}

fn save_playback_checkpoint(
    data: &V561DataRoot,
    checkpoint: &PlaybackCheckpoint,
) -> std::result::Result<(), String> {
    let expected = data
        .workbench_setting(V561WorkbenchSetting::PlaybackCheckpoint)
        .map_err(|_| "CHECKPOINT_IO".to_owned())?;
    let value = checkpoint.persist().map_err(|code| code.to_owned())?;
    if !data
        .compare_workbench_setting(
            V561WorkbenchSetting::PlaybackCheckpoint,
            expected.as_ref(),
            &value,
        )
        .map_err(|_| "CHECKPOINT_IO".to_owned())?
    {
        return Err("CHECKPOINT_CONFLICT".to_owned());
    }
    Ok(())
}

fn unattended_safety(data: &V561DataRoot) -> std::result::Result<UnattendedSafety, String> {
    let stored = data
        .workbench_setting(V561WorkbenchSetting::UnattendedSafety)
        .map_err(|_| "SAFETY_IO".to_owned())?;
    UnattendedSafety::open(stored).map_err(|code| code.to_owned())
}

fn save_unattended_safety(
    data: &V561DataRoot,
    safety: &UnattendedSafety,
) -> std::result::Result<(), String> {
    let expected = data
        .workbench_setting(V561WorkbenchSetting::UnattendedSafety)
        .map_err(|_| "SAFETY_IO".to_owned())?;
    let value = safety.persist().map_err(|code| code.to_owned())?;
    if !data
        .compare_workbench_setting(
            V561WorkbenchSetting::UnattendedSafety,
            expected.as_ref(),
            &value,
        )
        .map_err(|_| "SAFETY_IO".to_owned())?
    {
        return Err("SAFETY_CONFLICT".to_owned());
    }
    Ok(())
}

fn session_evidence(data: &V561DataRoot) -> std::result::Result<SessionEvidence, String> {
    let stored = data
        .workbench_setting(V561WorkbenchSetting::SessionEvidence)
        .map_err(|_| "EVIDENCE_IO".to_owned())?;
    SessionEvidence::open(stored).map_err(|code| code.to_owned())
}

fn save_session_evidence(
    data: &V561DataRoot,
    evidence: &SessionEvidence,
) -> std::result::Result<(), String> {
    let expected = data
        .workbench_setting(V561WorkbenchSetting::SessionEvidence)
        .map_err(|_| "EVIDENCE_IO".to_owned())?;
    let value = evidence.persist().map_err(|code| code.to_owned())?;
    if !data
        .compare_workbench_setting(
            V561WorkbenchSetting::SessionEvidence,
            expected.as_ref(),
            &value,
        )
        .map_err(|_| "EVIDENCE_IO".to_owned())?
    {
        return Err("EVIDENCE_CONFLICT".to_owned());
    }
    Ok(())
}

struct SqliteStoryStore<'a> {
    data: &'a V561DataRoot,
}

impl StoryStore for SqliteStoryStore<'_> {
    fn load(&self) -> std::result::Result<Option<serde_json::Value>, &'static str> {
        self.data
            .workbench_setting(V561WorkbenchSetting::StorySkill)
            .map_err(|_| "STORY_IO")
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> std::result::Result<serde_json::Value, &'static str> {
        if !self
            .data
            .compare_workbench_setting(V561WorkbenchSetting::StorySkill, expected, value)
            .map_err(|_| "STORY_IO")?
        {
            return Err("STORY_CONFLICT");
        }
        self.load()?.ok_or("STORY_IO")
    }
}

/// 故事生成端口：仅使用已激活且已授权的本地/API 文本模型，不编造备用文本。
struct ConfiguredStoryGenerator<'a> {
    data: &'a V561DataRoot,
}

fn story_model(
    data: &V561DataRoot,
) -> std::result::Result<confirmed_faq::semantic::Config, &'static str> {
    active_text_model(data)
        .map_err(|_| "STORY_GENERATION_FAILED")?
        .ok_or("STORY_GENERATION_FAILED")
}

fn parse_story_items(raw: &str, key: &str) -> std::result::Result<Vec<String>, &'static str> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|_| "STORY_GENERATION_FAILED")?;
    let items = value
        .get(key)
        .and_then(|value| value.as_array())
        .ok_or("STORY_GENERATION_FAILED")?;
    if items.is_empty() {
        return Err("STORY_GENERATION_FAILED");
    }
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or("STORY_GENERATION_FAILED")
        })
        .collect()
}

/// 故事模块的默认时长闸门（20–40 秒/段、3–8 秒/句、每秒 16 字）换算成提示词
/// 可执行的硬范围：5 句 × 64–72 字 = 320–360 字 = 20–25 秒，逐字/整段都落在
/// `validate_candidates` 之内，避免自由输出落空区间。
const STORY_PARAGRAPH_SENTENCE_COUNT: usize = 5;
const STORY_PARAGRAPH_SENTENCE_MIN_CHARS: usize = 64;
const STORY_PARAGRAPH_SENTENCE_MAX_CHARS: usize = 72;

fn story_paragraph_prompt() -> String {
    format!(
        "你是直播故事电台的撰稿人。只输出 JSON 对象 {{\"sentences\":[\"...\"]}}，按给定段落标题原创一段 20 到 40 秒中文口播：严格输出 {count} 句，每句 {min} 到 {max} 个汉字（不含标点），整段 {total_min} 到 {total_max} 个汉字；不得编造业务事实、价格或承诺；不要输出 JSON 以外的文字。",
        count = STORY_PARAGRAPH_SENTENCE_COUNT,
        min = STORY_PARAGRAPH_SENTENCE_MIN_CHARS,
        max = STORY_PARAGRAPH_SENTENCE_MAX_CHARS,
        total_min = STORY_PARAGRAPH_SENTENCE_COUNT * STORY_PARAGRAPH_SENTENCE_MIN_CHARS,
        total_max = STORY_PARAGRAPH_SENTENCE_COUNT * STORY_PARAGRAPH_SENTENCE_MAX_CHARS,
    )
}

impl StoryGenerator for ConfiguredStoryGenerator<'_> {
    fn outline(&mut self, topic: &str, version: u64) -> std::result::Result<Vec<String>, &'static str> {
        let config = story_model(self.data)?;
        let system = "你是直播故事电台的大纲编辑。只输出 JSON 对象 {\"items\":[\"...\"]}，给出 3 到 8 个中文段落标题，内容原创、不含未确认业务事实。不要输出其它文字。".to_owned();
        let input = serde_json::json!({"topic": topic, "branch_version": version}).to_string();
        let raw = confirmed_faq::semantic::story_completion(config, system, input)?;
        parse_story_items(&raw, "items")
    }

    fn paragraph(
        &mut self,
        topic: &str,
        item: &str,
        index: usize,
        version: u64,
    ) -> std::result::Result<Vec<String>, &'static str> {
        let config = story_model(self.data)?;
        let system = story_paragraph_prompt();
        let input = serde_json::json!({
            "topic": topic, "outline_item": item, "paragraph_index": index,
            "branch_version": version,
        })
        .to_string();
        let raw = confirmed_faq::semantic::story_completion(config, system, input)?;
        parse_story_items(&raw, "sentences")
    }
}

fn story_skill(
    data: &V561DataRoot,
) -> std::result::Result<StorySkill<ConfiguredStoryGenerator<'_>, SqliteStoryStore<'_>>, String> {
    StorySkill::open(
        StoryConfig::default(),
        ConfiguredStoryGenerator { data },
        SqliteStoryStore { data },
    )
    .map_err(|code| code.to_owned())
}

fn text_model_state(data: &V561DataRoot) -> Result<Option<serde_json::Value>, String> {
    use confirmed_faq::semantic::{Catalog, Config};
    setting_state(data, V561WorkbenchSetting::TextModels, || {
        let Some(config) = Config::load(&data_path(data, "semantic-model.json")?)? else {
            return Ok(None);
        };
        let mut catalog = Catalog::default();
        catalog.save("已保存模型".into(), None, config)?;
        serde_json::to_value(catalog)
            .map(Some)
            .map_err(|_| "LLM_CONFIG_INVALID".into())
    })
}

fn speech_model_state(data: &V561DataRoot) -> Result<Option<serde_json::Value>, String> {
    setting_state(data, V561WorkbenchSetting::SpeechModels, || {
        let path = data_path(data, "tts-settings.json")?;
        if !path.is_file() {
            return Ok(None);
        }
        let catalog = v561_tts_settings::Catalog::from_value(
            read_setup_config(&path, 180_000).ok_or("TTS_CONFIG_INVALID")?,
        )?;
        serde_json::to_value(catalog)
            .map(Some)
            .map_err(|_| "TTS_CONFIG_INVALID".into())
    })
}

fn active_text_model(
    data: &V561DataRoot,
) -> Result<Option<confirmed_faq::semantic::Config>, String> {
    text_model_state(data)?
        .map(confirmed_faq::semantic::Catalog::from_value)
        .transpose()
        .map(|catalog| catalog.and_then(|catalog| catalog.active().cloned()))
        .map_err(str::to_owned)
}

#[tauri::command]
async fn v561_tts_settings(
    live: tauri::State<'_, Live>,
    request: v561_tts_settings::Action,
) -> Result<v561_tts_settings::Catalog, String> {
    use v561_tts_settings::{Action, Catalog};
    let data = live.data.as_ref().map_err(Clone::clone)?;
    if let Action::Check { draft } = request {
        tauri::async_runtime::spawn_blocking(move || draft.health())
            .await
            .map_err(|_| "TTS_CONFIG_IO")??;
        return Ok(Catalog::default());
    }

    let _guard = live.importing.try_lock().map_err(|_| "BUSY")?;
    let stored = speech_model_state(data)?;
    let mut catalog = if let Some(value) = stored.clone() {
        Catalog::from_value(value)?
    } else {
        let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        selected
            .as_ref()
            .and_then(|session| read_setup_config(&session.profile, 32768))
            .and_then(|profile| {
                let speech = profile.get("tts_config")?.as_str()?;
                let values = read_setup_config(Path::new(speech), 32768)?;
                Some(serde_json::json!({
                    "endpoint": values["endpoint"], "provider": values["provider"]
                }))
            })
            .map(Catalog::from_value)
            .transpose()?
            .unwrap_or_default()
    };
    match request {
        Action::Read => return Ok(catalog),
        Action::Save { name, draft } => catalog.save_checked(name, draft)?,
        Action::Activate { name } => catalog.activate(name)?,
        Action::Check { .. } => unreachable!(),
    }
    let saved = persist_setting_state(
        data,
        V561WorkbenchSetting::SpeechModels,
        stored.as_ref(),
        &catalog,
    )?;
    Catalog::from_value(saved).map_err(str::to_owned)
}

#[tauri::command]
async fn v561_tts_voices(request: v561_tts_settings::Draft) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || request.list_voices())
        .await
        .map_err(|_| "TTS_CONFIG_IO")?
        .map_err(str::to_owned)
}

#[tauri::command]
async fn v561_voice_library(
    live: tauri::State<'_, Live>,
    request: v561_voice_library::Request,
) -> Result<v561_voice_library::LibraryView, String> {
    use v561_voice_library::Request;
    let source = if matches!(request, Request::Upload { .. }) {
        rfd::AsyncFileDialog::new()
            .set_title("选择已获授权的参考音频（WAV，2–60 秒）")
            .add_filter("WAV 音频", &["wav"])
            .pick_file()
            .await
            .map(|file| file.path().to_owned())
    } else {
        None
    };
    let importing = Arc::clone(&live.importing);
    let data = live.data.as_ref().map_err(Clone::clone)?.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = importing.try_lock().map_err(|_| "BUSY")?;
        v561_voice_library::handle(&data, request, source).map_err(str::to_owned)
    })
    .await
    .map_err(|_| "VOICE_LIBRARY_IO")?
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum VoiceRecordAction {
    Start,
    Stop,
}

/// Bounded microphone recording for voice cloning (≤ 60 s, 16 kHz mono WAV
/// staged under the data root). Recording never auto-starts and never runs
/// alongside a live or trial session.
#[tauri::command]
fn v561_voice_record(
    live: tauri::State<'_, Live>,
    action: VoiceRecordAction,
) -> Result<serde_json::Value, String> {
    use base64::Engine as _;
    match action {
        VoiceRecordAction::Start => {
            if live.trial.try_lock().map_err(|_| "BUSY")?.opened {
                return Err("TRIAL_ACTIVE".into());
            }
            if controller(&live).is_ok_and(|controller| controller.status().busy) {
                return Err("BUSY".into());
            }
            if live
                .live_inbox
                .lock()
                .map_err(|_| "STATE_FAILED")?
                .voice_busy()
            {
                return Err("LIVE_VOICE_ACTIVE".into());
            }
            let mut slot = live.recording.lock().map_err(|_| "STATE_FAILED")?;
            if slot.is_some() {
                return Err("BUSY".into());
            }
            let device = nai_audio_cpal::microphone::devices(true)
                .map_err(|_| "VOICE_RECORD_UNAVAILABLE")?
                .into_iter()
                .find(|(_, info)| info.is_default)
                .map(|(device, _)| device)
                .ok_or("VOICE_RECORD_UNAVAILABLE")?;
            let recorder = nai_audio_cpal::recorder::start(&device)
                .map_err(|_| "VOICE_RECORD_UNAVAILABLE")?;
            *slot = Some(recorder);
            Ok(serde_json::json!({"recording": true}))
        }
        VoiceRecordAction::Stop => {
            let recorder = live
                .recording
                .lock()
                .map_err(|_| "STATE_FAILED")?
                .take()
                .ok_or("VOICE_RECORD_NOT_STARTED")?;
            let overflowed = recorder.overflowed();
            let clip = recorder.stop().map_err(|_| "VOICE_RECORD_TOO_SHORT")?;
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let path = data_path(data, "cache/voice-recording.wav")?;
            std::fs::write(&path, clip.wav_bytes()).map_err(|_| "VOICE_LIBRARY_IO")?;
            Ok(serde_json::json!({
                "duration_ms": clip.duration_ms,
                "overflowed": overflowed,
                "audio": base64::engine::general_purpose::STANDARD.encode(clip.wav_bytes()),
            }))
        }
    }
}

#[tauri::command]
async fn v561_semantic_settings(
    live: tauri::State<'_, Live>,
    request: confirmed_faq::semantic::Settings,
) -> Result<Option<serde_json::Value>, String> {
    use confirmed_faq::semantic::{Catalog, Settings};
    let data = live.data.as_ref().map_err(Clone::clone)?;
    if let Settings::Check { ref name } | Settings::TestModel { ref name } = request {
        let catalog = text_model_state(data)?
            .map(Catalog::from_value)
            .transpose()?
            .unwrap_or_default();
        let config = catalog.get(name).cloned().ok_or("LLM_MODEL_NAME_INVALID")?;
        if matches!(request, Settings::Check { .. }) {
            config.check_credential()?;
        } else {
            tauri::async_runtime::spawn_blocking(move || config.test_model())
                .await
                .map_err(|_| "LLM_REQUEST_FAILED")??;
        }
        return Ok(None);
    }
    let _guard = live.importing.try_lock().map_err(|_| "BUSY")?;
    let stored = text_model_state(data)?;
    let mut catalog = stored
        .clone()
        .map(Catalog::from_value)
        .transpose()?
        .unwrap_or_default();
    match request {
        Settings::Read => return Ok(Some(catalog.view())),
        Settings::Save {
            name,
            original,
            mut config,
            secret,
        } => {
            catalog.check_name(&name, original.as_deref())?;
            config.prepare_credential(
                original.as_deref().and_then(|name| catalog.get(name)),
                secret,
            )?;
            catalog.save(name, original.as_deref(), config)?;
        }
        Settings::Activate { name } => catalog.activate(name)?,
        _ => unreachable!(),
    }
    let saved = persist_setting_state(
        data,
        V561WorkbenchSetting::TextModels,
        stored.as_ref(),
        &catalog,
    )?;
    Ok(Some(Catalog::from_value(saved)?.view()))
}

fn trial_semantic_config(
    live: &Live,
    selected: &SelectedSession,
) -> Result<confirmed_faq::semantic::Config, String> {
    use confirmed_faq::semantic;
    let data = live.data.as_ref().map_err(Clone::clone)?;
    Ok(match active_text_model(data)? {
        Some(config) => config,
        None => {
            let cfg = read_setup_config(&selected.profile, 32768).ok_or("CONFIG_INVALID")?;
            let llm = cfg
                .get("llm")
                .filter(|value| !value.is_null())
                .ok_or("LLM_NOT_CONFIGURED")?;
            serde_json::from_value::<semantic::Config>(llm.clone())
                .map_err(|_| "LLM_CONFIG_INVALID")?
        }
    })
}

#[tauri::command]
async fn v561_trial_semantic(
    live: tauri::State<'_, Live>,
    epoch: u32,
    question: String,
) -> Result<Option<confirmed_faq::semantic::Match>, String> {
    use confirmed_faq::semantic;
    faq_input(&question, None)?;
    let (config, candidates, op) = {
        let mut trial = live.trial.try_lock().map_err(|_| "BUSY")?;
        trial.check(epoch)?;
        if trial.semantic.is_some() {
            return Err("BUSY".into());
        }
        let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
        let config = trial_semantic_config(&live, selected)?;
        let candidates = selected.faq.as_ref().map_err(|error| *error)?.candidates();
        let op = nai_runtime_core::foundation::Operation::model_task(15000)
            .map_err(|_| "STATE_FAILED")?;
        trial.semantic = Some(op.clone());
        (config, candidates, op)
    };
    let worker = op.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        semantic::search(config, question, candidates, worker)
    })
    .await;
    let mut trial = live.trial.lock().map_err(|_| "STATE_FAILED")?;
    trial.check(epoch)?;
    trial.semantic = None;
    op.check().map_err(|_| "LLM_TIMEOUT")?;
    result
        .map_err(|_| "LLM_REQUEST_FAILED".to_owned())?
        .map_err(str::to_owned)
}

fn stage_bridge_reply(
    trial: &mut v561_trial::Trial,
    revision: u32,
    answer: confirmed_faq::Answer,
    expires: std::time::Instant,
    decision: &str,
) -> Result<String, String> {
    let now = std::time::Instant::now();
    if expires <= now {
        return Err("BRIDGE_COMMENT_STALE".into());
    }
    if trial.recently_played_bridge_reply(revision, &answer.text, now) {
        return Err("BRIDGE_REPLY_RECENT".into());
    }
    trial.stage_candidate(revision, String::new(), answer, now)?;
    let candidate = trial.candidate.as_mut().ok_or("TRIAL_STALE")?;
    candidate.expires = candidate.expires.min(expires);
    candidate.from_bridge = true;
    Ok(serde_json::json!({
        "source": "danmaku", "decision": decision, "id": candidate.id,
        "revision": candidate.revision, "answer": candidate.answer.text
    })
    .to_string())
}

async fn preview_bridge_reply(live: &Live, epoch: u32, request: u32) -> Result<String, String> {
    use confirmed_faq::semantic;
    use std::time::Instant;

    let (comment, revision, config, candidates, op) = {
        let mut trial = live.trial.try_lock().map_err(|_| "BUSY")?;
        trial.check(epoch)?;
        if trial.semantic.is_some() {
            return Err("BUSY".into());
        }
        if let Some(event) = trial.audio.as_ref().map(|audio| audio.status()) {
            if event.busy {
                return Err("BUSY".into());
            }
            trial.observe_audio(&event, Instant::now());
        }
        let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
        let faq = selected.faq.as_ref().map_err(|error| *error)?;
        let revision = faq.revision.ok_or("FAQ_NO_MATCH")?;
        let now = Instant::now();
        let comment = trial
            .bridge
            .as_ref()
            .filter(|b| b.running())
            .ok_or("BRIDGE_DISABLED")?
            .take(request, now)?;
        trial.candidate = None;
        match faq.answer(&comment.content, "", &trial.voice_memory) {
            Ok(answer) => {
                return stage_bridge_reply(
                    &mut trial,
                    revision,
                    answer,
                    comment.expires,
                    "exact_faq",
                );
            }
            Err("FAQ_NO_MATCH") => {}
            Err(reason) => return Err(reason.into()),
        }
        let candidates = faq.candidates();
        if candidates.is_empty() {
            return Err("FAQ_NO_MATCH".into());
        }
        let config = trial_semantic_config(live, selected)?;
        let budget = comment
            .expires
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(15000) as u32;
        if budget == 0 {
            return Err("BRIDGE_COMMENT_STALE".into());
        }
        let op = nai_runtime_core::foundation::Operation::model_task(budget)
            .map_err(|_| "STATE_FAILED")?;
        trial.semantic = Some(op.clone());
        (comment, revision, config, candidates, op)
    };
    let question = comment.content;
    let worker = op.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        semantic::search(config, question, candidates, worker)
    })
    .await;

    let mut trial = live.trial.lock().map_err(|_| "STATE_FAILED")?;
    trial.check(epoch)?;
    trial.semantic = None;
    op.check().map_err(|_| "TRIAL_STALE")?;
    if !trial.bridge.as_ref().is_some_and(|bridge| bridge.running()) {
        return Err("BRIDGE_DISABLED".into());
    }
    let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let faq = selected
        .as_ref()
        .ok_or("CONFIG_REQUIRED")?
        .faq
        .as_ref()
        .map_err(|error| *error)?;
    if faq.revision != Some(revision) {
        return Err("TRIAL_STALE".into());
    }
    let matched = result
        .map_err(|_| "LLM_REQUEST_FAILED")??
        .ok_or("FAQ_NO_MATCH")?;
    let answer = faq.answer(&matched.question, "", &trial.voice_memory)?;
    stage_bridge_reply(
        &mut trial,
        revision,
        answer,
        comment.expires,
        "semantic_faq",
    )
}

#[tauri::command]
async fn v561_trial_control(
    live: tauri::State<'_, Live>,
    epoch: u32,
    action: String,
    text: Option<String>,
    request: Option<u32>,
    participant: Option<String>,
) -> Result<String, String> {
    if action == "bridge_preview" {
        return preview_bridge_reply(&live, epoch, request.ok_or("BRIDGE_COMMENT_STALE")?).await;
    }
    let mut trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    trial.check(epoch)?;
    match action.as_str() {
        "leave" => trial.leave(),
        "stop" | "mute" => {
            trial.bridge = None;
            trial.reset_bridge_memory();
            trial.candidate = None;
            if let Some(op) = &trial.semantic {
                op.cancel();
            }
            trial.voice_memory.discard_pending();
            if let Some(audio) = &trial.audio {
                audio.stop();
            }
        }
        "bridge_start" => {
            if !trial
                .bridge
                .as_ref()
                .is_some_and(v561_danmaku_bridge::Bridge::running)
            {
                let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
                let address = inbox.bridge_address(&live)?;
                trial.bridge = Some(v561_danmaku_bridge::Bridge::start_with(
                    address,
                    false,
                    bridge_log(&live),
                )?);
            }
        }
        "bridge_stop" => {
            if let Some(op) = &trial.semantic {
                op.cancel();
            }
            trial.bridge = None;
            trial.reset_bridge_memory();
            trial.candidate = None;
        }
        "bridge_status" => {
            let bridge = trial.bridge.as_ref().filter(|bridge| bridge.running());
            let comments = bridge
                .map(|bridge| bridge.list(std::time::Instant::now()))
                .transpose()?
                .unwrap_or_default();
            let address = live
                .live_inbox
                .lock()
                .map_err(|_| "STATE_FAILED")?
                .bridge_address(&live)?
                .url();
            return Ok(serde_json::json!({"running": bridge.is_some(), "comments": comments, "address":address}).to_string());
        }
        "speak" | "speak_faq" | "preview_faq" | "confirm_faq" => {
            let now = std::time::Instant::now();
            if let Some(event) = trial.audio.as_ref().map(|audio| audio.status()) {
                if event.busy {
                    return Err("BUSY".into());
                }
                trial.observe_audio(&event, now);
            }
            let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
            let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
            if trial.semantic.is_some() {
                return Err("BUSY".into());
            }
            if action == "preview_faq" {
                trial.candidate = None;
                let question = text.ok_or("TEXT_INVALID")?;
                let person = faq_input(&question, participant.as_deref())?;
                let faq = selected.faq.as_ref().map_err(|error| *error)?;
                let answer = faq.answer(&question, person, &trial.voice_memory)?;
                let candidate = trial.stage_candidate(
                    faq.revision.ok_or("FAQ_NO_MATCH")?,
                    person.to_owned(),
                    answer,
                    now,
                )?;
                return Ok(serde_json::json!({
                    "source": "manual", "id": candidate.id,
                    "revision": candidate.revision, "answer": candidate.answer.text
                })
                .to_string());
            }
            let mut bridge_reply = None;
            let (text, person, answer) = if action == "confirm_faq" {
                let revision = selected.faq.as_ref().map_err(|error| *error)?.revision;
                let candidate =
                    trial.take_candidate(request.ok_or("TRIAL_STALE")?, revision, now)?;
                if candidate.from_bridge
                    && !trial
                        .bridge
                        .as_ref()
                        .is_some_and(v561_danmaku_bridge::Bridge::running)
                {
                    return Err("BRIDGE_DISABLED".into());
                }
                if candidate.from_bridge {
                    bridge_reply = Some((candidate.revision, candidate.answer.text.clone()));
                }
                (
                    candidate.answer.text.clone(),
                    candidate.participant,
                    Some(candidate.answer),
                )
            } else {
                // Explicit speech also supersedes the candidate displayed for the prior turn.
                trial.candidate = None;
                let text = text.ok_or("TEXT_INVALID")?;
                if action == "speak_faq" {
                    let person = faq_input(&text, participant.as_deref())?.to_owned();
                    let answer = selected.faq.as_ref().map_err(|error| *error)?.answer(
                        &text,
                        &person,
                        &trial.voice_memory,
                    )?;
                    (answer.text.clone(), person, Some(answer))
                } else {
                    (text, String::new(), None)
                }
            };
            let audio = voice_output(selected)?;
            audio.start(text)?;
            trial.track_bridge_reply(bridge_reply);
            trial.voice_memory.discard_pending();
            if let Some(answer) = answer {
                trial.voice_memory.queued(0, &person, answer, now);
            }
            trial.audio = Some(audio);
        }
        "ask" => {
            return trial
                .ask(
                    epoch,
                    request.ok_or("TEXT_INVALID")?,
                    &text.ok_or("TEXT_INVALID")?,
                )
                .map(str::to_owned)
                .map_err(str::to_owned);
        }
        "displayed" => trial.displayed(epoch, request.ok_or("TEXT_INVALID")?)?,
        _ => return Err("ARGUMENTS_INVALID".into()),
    }
    Ok(String::new())
}
fn controller(live: &Live) -> Result<Arc<Controller>, String> {
    live.controller
        .lock()
        .map_err(|_| "STATE_FAILED")?
        .as_ref()
        .and_then(|selected| selected.controller.clone())
        .ok_or_else(|| {
            live.error
                .lock()
                .map(|v| v.clone())
                .unwrap_or("STATE_FAILED".into())
        })
}
#[tauri::command]
fn v561_live_status(live: tauri::State<Live>) -> Vec<u8> {
    controller(&live)
        .map(|c| c.status())
        .unwrap_or_else(|code| Event {
            version: 1,
            kind: Kind::Unprepared as i32,
            code,
            ..Default::default()
        })
        .encode_to_vec()
}
#[tauri::command]
fn v561_live_prepare(live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, Controller::prepare)
}
#[tauri::command]
fn v561_live_begin_local(text: String, live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, |controller| controller.begin_local(text))
}

#[tauri::command]
fn v561_local_scene(
    request: v561_scene::Action,
    live: tauri::State<Live>,
) -> Result<v561_scene::Response, String> {
    use v561_scene::{Action, Draft, MAX_SCENES, Response, Summary, file_name};
    let data = live.data.as_ref().map_err(Clone::clone)?;
    let path = |slot| data_path(data, &file_name(slot)?);
    let load = |slot| Draft::load(&path(slot)?).map_err(str::to_owned);
    let scene_response = |slot, draft| Response {
        selected: Some(slot),
        draft,
        ..Default::default()
    };
    match request {
        Action::List => {
            let mut scenes = Vec::new();
            for slot in 1..=MAX_SCENES {
                if let Some(draft) = load(slot)? {
                    scenes.push(Summary {
                        slot,
                        title: draft.title,
                    });
                }
            }
            return Ok(Response {
                scenes,
                ..Default::default()
            });
        }
        Action::Read { slot } => return Ok(scene_response(slot, load(slot)?)),
        Action::Copy { slot } => {
            let (slot, draft) = load(slot)?
                .ok_or("SCENE_NOT_SAVED")?
                .copy_to_free_slot(path)?;
            return Ok(scene_response(slot, Some(draft)));
        }
        _ => {}
    }
    let mut result = Response::default();
    live_action(&live, |controller| {
        let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let faq = selected
            .as_ref()
            .ok_or("CONFIG_REQUIRED")?
            .faq
            .as_ref()
            .map_err(|error| *error)?;
        let (slot, draft) = match request {
            Action::Save {
                slot,
                title,
                script,
            } => {
                let draft = Draft::new(title, script, faq.revision);
                draft.save(&path(slot)?)?;
                (slot, draft)
            }
            Action::Start { slot } => {
                let draft = load(slot)?.ok_or("SCENE_NOT_SAVED")?;
                draft.check_faq(faq.revision)?;
                controller.begin_local(draft.script.clone())?;
                (slot, draft)
            }
            _ => unreachable!("read and copy handled before accessing the session"),
        };
        result = scene_response(slot, Some(draft));
        Ok(())
    })?;
    Ok(result)
}
#[tauri::command]
fn v561_live_start(text: String, live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, |controller| controller.start(text))
}
#[tauri::command]
fn v561_live_prepare_content(text: String, live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, |controller| controller.prepare_content(text))
}
#[tauri::command]
fn v561_live_play_prepared(
    text: String,
    obs: Option<bool>,
    live: tauri::State<Live>,
) -> Result<(), String> {
    live_action(&live, |controller| {
        if obs.unwrap_or(false) {
            controller.play_prepared_obs(text)
        } else {
            controller.play_prepared(text)
        }
    })
}
#[tauri::command]
fn v561_faq_preview(
    question: String,
    participant: Option<String>,
    live: tauri::State<Live>,
) -> Result<confirmed_faq::Preview, String> {
    preview_faq(&live, &question, participant.as_deref())
}

fn preview_faq(
    live: &Live,
    question: &str,
    participant: Option<&str>,
) -> Result<confirmed_faq::Preview, String> {
    let person = faq_input(question, participant)?;
    let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
    let faq = selected.faq.as_ref().map_err(|error| *error)?;
    let mut memory = confirmed_faq::Memory::default();
    if let Some(view) = selected
        .controller
        .as_ref()
        .map(|controller| controller.status())
        && faq_playing(&view)
    {
        memory = selected.memory.clone();
        memory.observe(&view, std::time::Instant::now());
    }
    Ok(faq.preview(question, person, &memory))
}

#[tauri::command]
fn v561_chat_config(
    request: v561_chat::Action,
    live: tauri::State<Live>,
) -> Result<Option<v561_chat::Draft>, String> {
    use v561_chat::Action;
    match request {
        Action::Check { draft } => {
            draft.check()?;
            Ok(Some(draft))
        }
        Action::Read { platform } => {
            v561_chat::read(live.data.as_ref().map_err(Clone::clone)?, platform)
        }
        Action::Save { draft } => {
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let saved = v561_chat::save(data, draft)?;
            if saved.platform() == v561_chat::Platform::Douyin {
                close_live_inbox(&live);
            }
            Ok(Some(saved))
        }
    }
}

#[tauri::command]
fn v561_confirmed_faq_catalog(
    request: v561_faq_catalog::Action,
    live: tauri::State<Live>,
) -> Result<v561_faq_catalog::View, String> {
    let data = live.data.as_ref().map_err(Clone::clone)?;
    if !matches!(request, v561_faq_catalog::Action::Publish { .. }) {
        return v561_faq_catalog::apply(data, request).map(|(view, _)| view);
    }
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    let mut selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    if trial.opened || trial.audio.as_ref().is_some_and(|audio| audio.status().busy)
        || inbox.voice_busy() || inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
        || selected.as_ref().and_then(|profile| profile.controller.as_ref())
            .is_some_and(|controller| controller.status().busy)
    {
        return Err("FAQ_PUBLISH_ACTIVE".into());
    }
    let (view, activated) = v561_faq_catalog::apply(data, request)?;
    if let (Some(selected), Some(faq)) = (selected.as_mut(), activated) {
        selected.faq = Ok(faq);
        selected.memory = confirmed_faq::Memory::default();
    }
    Ok(view)
}

#[tauri::command]
fn v561_faq_replay(
    raw: String,
    live: tauri::State<Live>,
) -> Result<Vec<confirmed_faq::fixture::Outcome>, String> {
    let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
    let faq = selected.faq.as_ref().map_err(|error| *error)?;
    confirmed_faq::fixture::replay(&raw, faq).map_err(str::to_owned)
}

#[tauri::command]
fn v561_faq_drill(
    request: confirmed_faq::drill::Action,
    live: tauri::State<Live>,
) -> Result<confirmed_faq::drill::Status, String> {
    use confirmed_faq::drill::Action;
    let mut drill = live.drill.lock().map_err(|_| "STATE_FAILED")?;
    let now = std::time::Instant::now();
    drill.check_round(controller(&live).map_or(0, |controller| controller.local_playback_round()));
    match request {
        Action::Status => Ok(drill.status(now)),
        Action::Enable | Action::EnablePlayback => {
            let controller = controller(&live)?;
            let playback = matches!(request, Action::EnablePlayback);
            let round = controller.local_playback_round();
            if playback && (round == 0 || !faq_playing(&controller.status())) {
                return Err("REPLY_NOT_AVAILABLE".into());
            }
            drill
                .enable(now, playback.then_some(round))
                .map_err(str::to_owned)
        }
        Action::Disable => {
            drill.disable();
            Ok(drill.status(now))
        }
        Action::Event {
            generation,
            id,
            question,
            participant,
        } => drill.submit(
            generation,
            id,
            now,
            || preview_faq(&live, &question, participant.as_deref()),
            |answer, ticket| {
                live_action(&live, |controller| {
                    controller.automatic_reply(question.clone(), answer.to_owned(), ticket)
                })
            },
        ),
    }
}

fn faq_input<'a>(question: &str, participant: Option<&'a str>) -> Result<&'a str, String> {
    if question.trim().is_empty() || question.len() > 4096 || question.chars().count() > 1024 {
        return Err("TEXT_INVALID".into());
    }
    let person = participant.unwrap_or("").trim();
    if person.chars().count() > 64 || person.chars().any(char::is_control) {
        return Err("FAQ_PARTICIPANT_INVALID".into());
    }
    Ok(person)
}

fn faq_playing(view: &Event) -> bool {
    view.busy
        && matches!(
            view.code.as_str(),
            "PLAYING_PREPARED" | "REPLY_ANSWER_PLAYED"
        )
}

#[tauri::command]
fn v561_live_ask(
    question: String,
    confirmed_faq: Option<bool>,
    participant: Option<String>,
    live: tauri::State<Live>,
) -> Result<(), String> {
    live_action(&live, |controller| {
        if confirmed_faq != Some(true) {
            return controller.ask(question);
        }
        let participant = faq_input(&question, participant.as_deref())?;
        let mut selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let selected = selected.as_mut().ok_or("CONFIG_REQUIRED")?;
        let faq = selected.faq.as_ref().map_err(|error| *error)?;
        let view = controller.status();
        if !faq_playing(&view) {
            return Err("REPLY_NOT_AVAILABLE".into());
        }
        let now = std::time::Instant::now();
        selected.memory.observe(&view, now);
        let answer = faq.answer(&question, participant, &selected.memory)?;
        controller.reply_text(question, answer.text.clone())?;
        selected
            .memory
            .queued(view.request_sequence, participant, answer, now);
        Ok(())
    })
}
fn voice_output(
    selected: &SelectedSession,
) -> Result<nai_workbench_host::v561_audition::Controller, String> {
    let config = read_setup_config(&selected.profile, 32768)
        .and_then(|profile| profile.get("tts_config")?.as_str().map(PathBuf::from))
        .ok_or("CONFIG_INVALID")?;
    // Acceptance harnesses run under libtest, so current_exe() cannot serve
    // --private-audition-control; the real engine/audio programs come from an
    // operator-provided directory instead (same sealed-sentence wire shape).
    #[cfg(test)]
    if let Some(programs) = std::env::var_os("NAI_SAME_ROOM_PROGRAMS").map(PathBuf::from) {
        let suffix = std::env::consts::EXE_SUFFIX;
        return nai_workbench_host::v561_audition::Controller::new_private_trial(
            programs.join(format!("nai-v561-audition-control{suffix}")),
            programs.join(format!("nai-v561-stream-audio-output{suffix}")),
            config,
        )
        .map_err(|code| {
            if code == "PROGRAMS_MISSING" {
                "TRIAL_AUDIO_UNAVAILABLE".into()
            } else {
                code
            }
        });
    }
    let executable = std::env::current_exe().map_err(|_| "TRIAL_AUDIO_UNAVAILABLE")?;
    nai_workbench_host::v561_audition::Controller::new_embedded_trial(executable, config)
    .map_err(|code| {
        if code == "PROGRAMS_MISSING" {
            "TRIAL_AUDIO_UNAVAILABLE".into()
        } else {
            code
        }
    })
}

fn close_live_inbox(live: &Live) {
    if let Ok(mut inbox) = live.live_inbox.lock() {
        inbox.close();
    }
}

fn bridge_log(live: &Live) -> Option<PathBuf> {
    live.data
        .as_ref()
        .ok()
        .and_then(|data| data.logs_dir().ok())
        .map(|dir| dir.join("danmaku-bridge.log"))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct AvatarBinding {
    round: u64,
    epoch: u64,
    sequence: u64,
}

impl AvatarBinding {
    fn capture(round: u64, view: &Event) -> Option<Self> {
        (round != 0 && view.content_prepared && faq_playing(view)).then_some(Self {
            round, epoch: view.epoch, sequence: view.request_sequence,
        })
    }
}

struct AvatarReply {
    id: u32,
    origin: ReplyOrigin,
    answer: Option<String>,
    expires: std::time::Instant,
}

#[derive(Default)]
struct LiveInbox {
    narration: Option<Narration>,
    address: Option<v561_danmaku_bridge::Address>,
    bridge: Option<v561_danmaku_bridge::Bridge>,
    review: Option<LiveReview>,
    queued_reviews: std::collections::VecDeque<LiveReview>,
    conversation_preferences: Option<ConversationPreferences>,
    policy_revisions: Option<PolicyRevisions>,
    gift_memory: Option<v561_viewer_memory::GiftMemory>,
    gift_memory_watermark: u32,
    stream_generation: u32,
    active: Option<nai_workbench_host::v561_live::AutomaticReplyTicket>,
    avatar_round: Option<u64>,
    avatar_binding: Option<AvatarBinding>,
    avatar_reply: Option<AvatarReply>,
    review_sequence: u32,
    semantic: Option<(u32, nai_runtime_core::foundation::Operation)>,
    voice_mode: bool,
    voice: Option<nai_workbench_host::v561_audition::Controller>,
    smart_review: bool,
    auto_speak: bool,
    smart_epoch: u64,
    smart_inflight: Option<u32>,
    last_smart_review: Option<std::time::Instant>,
    spoken_event: Option<(u32, ReplyOrigin)>,
    active_timing: Option<ReplyTiming>,
    last_timing: Option<ReplyTiming>,
    automatic_voice: bool,
    conversation: bool,
    mixed: bool,
    recent_chat: std::collections::VecDeque<String>,
    spoken_chat: Option<String>,
    gift_policy: Option<v561_gift_thanks::Policy>,
    spoken_social_members: Vec<u32>,
    auto_gifts: bool,
    auto_welcome: bool,
    auto_follow: bool,
    auto_like: bool,
    automatic_gift_in_flight: bool,
    automatic_welcome_in_flight: bool,
    automatic_follow_in_flight: bool,
    automatic_like_in_flight: bool,
    next_auto_gift: Option<std::time::Instant>,
    director: LiveDirector,
    director_request: u64,
    program_receipt: Option<PlaybackState>,
    story_receipt: Option<(StoryCursor, PlaybackState)>,
    pending_candidate: Option<v561_narrative_library::Candidate>,
}

/// 授权内容库当前播报位置的游标，供视图与断点核对使用。
#[derive(Clone, Debug)]
struct ProgramCursor {
    content_id: String,
    round: u32,
}

/// 故事段落播放位置，绑定活跃分支版本与逐句审批通过的段落。
#[derive(Clone, Debug, PartialEq, Eq)]
struct StoryCursor {
    branch_id: String,
    version: u64,
    paragraph_index: usize,
    sentence_index: usize,
}

/// 讲稿来源：普通文本循环、授权内容库候选或故事已审批段落。
enum NarrationSource {
    Plain,
    Program(ProgramCursor),
    Story(StoryCursor),
}

/// 纯语音直播的讲稿播报：按句循环，回复优先，失败即终止并如实记录。
struct Narration {
    sentences: Vec<String>,
    next: usize,
    current: Option<usize>,
    failure: Option<String>,
    source: NarrationSource,
}

#[cfg(test)]
const NARRATION_SENTENCE_LIMIT: usize = v561_narrative_library::NARRATION_SENTENCE_LIMIT;

fn split_narration(text: &str) -> Vec<String> {
    v561_narrative_library::split_sentences(text)
}

fn narration_ready(inbox: &LiveInbox, trial_opened: bool) -> bool {
    let Some(narration) = &inbox.narration else {
        return false;
    };
    let now = director_now();
    narration.failure.is_none()
        && !trial_opened
        && inbox.spoken_event.is_none()
        && !inbox.voice_busy()
        && inbox.review.is_none()
        && inbox.semantic.is_none()
        && inbox.smart_inflight.is_none()
        && !inbox.director.main_protection_active(now)
        && !inbox.director.unknown_position()
}

/// Single director gate for every spoken task. Business cooldowns stay in the bridge;
/// the director owns permit arbitration, protection windows and revocation only.
fn director_request(
    director: &mut LiveDirector,
    sequence: &mut u64,
    task: DirectorTask,
    has_mainline: bool,
) -> Result<DirectorRequest, String> {
    let now = director_now();
    *sequence = sequence.wrapping_add(1);
    let request = DirectorRequest {
        request_id: *sequence,
        epoch: director.epoch(),
        task,
        has_mainline,
        deadline: now + director.policy().candidate_deadline,
    };
    director
        .can_grant(now, request)
        .map(|()| request)
        .map_err(|_| "BUSY".into())
}

fn request_director_permit(
    inbox: &mut LiveInbox,
    task: DirectorTask,
    has_mainline: bool,
) -> Result<DirectorRequest, String> {
    director_request(
        &mut inbox.director,
        &mut inbox.director_request,
        task,
        has_mainline,
    )
}

fn wall_clock_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn next_program_candidate(
    data: &V561DataRoot,
) -> Result<v561_narrative_library::Candidate, String> {
    let mut library = narrative_library(data)?;
    let now = wall_clock_ms();
    library.refresh(now).map_err(|code| code.to_owned())?;
    let seed = now ^ u64::from(library.catalog(now).round);
    match library.next_candidate(now, seed) {
        Ok(candidate) => Ok(candidate),
        Err("NARRATIVE_ROUND_ROTATED") => {
            library.next_candidate(now, seed.wrapping_add(1)).map_err(|code| code.to_owned())
        }
        Err(code) => Err(code.to_owned()),
    }
}

/// 每句开播前写入内容库 pending 断点。同一内容的多句共用待播候选，直到最后
/// 一句提交后由 `commit_program_receipt` 换成下一候选。
fn mark_program_pending(
    inbox: &mut LiveInbox,
    data: Option<&V561DataRoot>,
    index: usize,
) -> Result<(), String> {
    let program = inbox
        .narration
        .as_ref()
        .is_some_and(|narration| matches!(narration.source, NarrationSource::Program(_)));
    let marked = match (&inbox.pending_candidate, data) {
        (Some(candidate), Some(data)) => narrative_library(data)
            .and_then(|mut library| {
                library
                    .mark_pending(candidate, index)
                    .map_err(|error| error.to_owned())
            })
            .map(|()| true)?,
        _ => false,
    };
    if program && !marked {
        return Err("NARRATIVE_PENDING_COMMIT".into());
    }
    Ok(())
}

/// 仅在设备 Complete 回执后提交断点与历史；部分/未知位置显式阻断续播。
fn commit_program_receipt(live: &Live, inbox: &mut LiveInbox) -> Result<(), String> {
    let Some(state) = inbox.program_receipt.take() else {
        return Ok(());
    };
    let Ok(data) = live.data.as_ref() else {
        return Ok(());
    };
    let mut library = narrative_library(data)?;
    let outcome = match state {
        PlaybackState::Complete => library.commit_sentence(wall_clock_ms()),
        PlaybackState::Partial | PlaybackState::Unknown => Err("NARRATIVE_UNKNOWN_POSITION"),
        PlaybackState::Playing | PlaybackState::Submitted => return Ok(()),
    };
    match outcome {
        Ok(None) => Ok(()),
        Ok(Some(_)) => {
            let candidate = next_program_candidate(data)?;
            if let Some(narration) = inbox.narration.as_mut() {
                narration.sentences = candidate.sentences.clone();
                narration.next = 0;
                narration.current = None;
                narration.source = NarrationSource::Program(ProgramCursor {
                    content_id: candidate.content_id.clone(),
                    round: candidate.round,
                });
            }
            inbox.pending_candidate = Some(candidate);
            Ok(())
        }
        Err(code) => {
            let _ = library.mark_unknown();
            if let Some(narration) = inbox.narration.as_mut() {
                narration.failure = Some(code.to_owned());
            }
            Err(code.to_owned())
        }
    }
}

/// 故事段仅由设备 Complete 回执提交已播历史；部分/未知位置不提交并终止播报。
fn commit_story_receipt(live: &Live, inbox: &mut LiveInbox) -> Result<(), String> {
    let Some((cursor, state)) = inbox.story_receipt.take() else {
        return Ok(());
    };
    let Ok(data) = live.data.as_ref() else {
        return Ok(());
    };
    match state {
        PlaybackState::Complete => {}
        PlaybackState::Partial | PlaybackState::Unknown => {
            if let Some(narration) = inbox.narration.as_mut() {
                narration.failure = Some("STORY_PLAYBACK_INCOMPLETE".to_owned());
            }
            return Ok(());
        }
        PlaybackState::Playing | PlaybackState::Submitted => return Ok(()),
    }
    let committed = story_skill(data).and_then(|mut story| {
        story
            .commit_played(
                &cursor.branch_id,
                cursor.version,
                cursor.paragraph_index,
                cursor.sentence_index,
                wall_clock_ms(),
            )
            .map_err(|code| code.to_owned())
    });
    if let Err(code) = committed {
        if let Some(narration) = inbox.narration.as_mut() {
            narration.failure = Some(code.clone());
        }
        return Err(code);
    }
    let paragraph_done = inbox.narration.as_ref().is_some_and(|narration| {
        matches!(&narration.source, NarrationSource::Story(active) if active == &cursor)
            && cursor.sentence_index + 1 >= narration.sentences.len()
    });
    if paragraph_done {
        inbox.narration = None;
    } else if let Some(narration) = inbox.narration.as_mut()
        && let NarrationSource::Story(active) = &mut narration.source
    {
        active.sentence_index = cursor.sentence_index + 1;
        narration.next = cursor.sentence_index + 1;
    }
    Ok(())
}

/// Speaks the next narration sentence through the single director permit.
/// Queued reviews no longer starve the mainline indefinitely: bounded interaction
/// protection decides when replies yield to narration.
fn advance_narration(live: &Live) -> Result<(), String> {
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.settle_voice();
    commit_program_receipt(live, &mut inbox)?;
    commit_story_receipt(live, &mut inbox)?;
    if !narration_ready(&inbox, trial.opened) {
        return Ok(());
    }
    let request = match request_director_permit(&mut inbox, DirectorTask::Narration, true) {
        Ok(request) => request,
        Err(_) => return Ok(()),
    };
    let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
    if selected
        .controller
        .as_ref()
        .is_some_and(|controller| controller.status().busy)
    {
        return Ok(());
    }
    let index = inbox.narration.as_ref().ok_or("STATE_FAILED")?.next;
    let text = inbox
        .narration
        .as_ref()
        .and_then(|narration| narration.sentences.get(index).cloned())
        .ok_or("STATE_FAILED")?;
    match voice_output(selected).and_then(|voice| voice.start(text).map(|_| voice)) {
        Ok(voice) => {
            if let Err(reason) = inbox.director.commit_grant(director_now(), request) {
                voice.stop();
                if let Some(narration) = inbox.narration.as_mut() {
                    narration.failure = Some(format!("{reason:?}"));
                }
                return Ok(());
            }
            if let Err(code) = mark_program_pending(&mut inbox, live.data.as_ref().ok(), index) {
                voice.stop();
                if let Some(narration) = inbox.narration.as_mut() {
                    narration.failure = Some(code);
                }
                return Ok(());
            }
            if let Some(narration) = inbox.narration.as_mut() {
                if let NarrationSource::Story(cursor) = &mut narration.source {
                    cursor.sentence_index = index;
                }
                narration.current = Some(index);
                narration.next = (index + 1) % narration.sentences.len();
            }
            inbox.spoken_event = None;
            inbox.voice = Some(voice);
        }
        Err(code) => {
            if let Some(narration) = inbox.narration.as_mut() {
                narration.failure = Some(code);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum ConversationMode {
    Business,
    Chat,
    /// FAQ first, then guarded free chat: open questions are still answered
    /// without a human in the loop, so this is the default.
    #[default]
    Mixed,
}

#[derive(Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct ConversationPreferences {
    #[serde(default)]
    mode: ConversationMode,
    #[serde(default)]
    persona: String,
    #[serde(default)]
    remember_gifters: bool,
    #[serde(default)]
    rules: String,
    #[serde(default)]
    blocked_words: Vec<String>,
    #[serde(default)]
    max_reply_chars: Option<u32>,
    #[serde(default)]
    refusal: String,
    #[serde(default = "default_true")]
    speak_refusal: bool,
}

/// Persisted revision counters for the two saved runtime policies. Each
/// explicit save replaces the applied snapshot at the next decision boundary;
/// a save carrying an older expected revision is refused instead of
/// overwriting a newer value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
struct PolicyRevisions {
    #[serde(default)]
    conversation: u32,
    #[serde(default)]
    gift: u32,
}

impl Default for ConversationPreferences {
    fn default() -> Self {
        Self {
            mode: ConversationMode::Mixed,
            persona: String::new(),
            remember_gifters: false,
            rules: String::new(),
            blocked_words: Vec::new(),
            max_reply_chars: None,
            refusal: String::new(),
            // Auto-handle instead of parking comments as "needs human": the
            // model's human decision and LLM failures both speak this line.
            speak_refusal: true,
        }
    }
}

fn default_true() -> bool { true }

const DEFAULT_REFUSAL: &str = "这个话题不方便回应，我们聊点别的。";
const REPLY_CHARS_HARD_LIMIT: u32 = 96;

impl ConversationPreferences {
    fn normalize(mut self) -> Result<Self, &'static str> {
        self.persona = self.persona.trim().to_owned();
        if self.persona.chars().count() > 240
            || self.persona.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        self.rules = self.rules.trim().to_owned();
        if self.rules.chars().count() > 480
            || self.rules.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        let mut words: Vec<String> = Vec::new();
        for word in self.blocked_words {
            let word = word.trim().to_owned();
            if word.is_empty() || words.contains(&word) {
                continue;
            }
            if word.chars().count() > 32 || word.chars().any(char::is_control) {
                return Err("CONVERSATION_PREFS_INVALID");
            }
            if words.len() >= 64 {
                return Err("CONVERSATION_PREFS_INVALID");
            }
            words.push(word);
        }
        self.blocked_words = words;
        if let Some(limit) = self.max_reply_chars
            && !(16..=REPLY_CHARS_HARD_LIMIT).contains(&limit)
        {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        self.refusal = self.refusal.trim().to_owned();
        if self.refusal.chars().count() > 96 || self.refusal.chars().any(char::is_control) {
            return Err("CONVERSATION_PREFS_INVALID");
        }
        Ok(self)
    }

    fn reply_char_limit(&self) -> usize {
        self.max_reply_chars.unwrap_or(REPLY_CHARS_HARD_LIMIT) as usize
    }

    fn refusal_text(&self) -> String {
        if self.refusal.is_empty() {
            DEFAULT_REFUSAL.to_owned()
        } else {
            self.refusal.clone()
        }
    }

    fn blocks(&self, text: &str) -> bool {
        self.blocked_words.iter().any(|word| text.contains(word))
    }

    /// 出口守门：操作员字数上限 + 屏蔽词；协议层 96 字硬上限在 parse_chat 已执行。
    fn reply_permitted(&self, text: &str) -> bool {
        text.chars().count() <= self.reply_char_limit() && !self.blocks(text)
    }
}

impl LiveInbox {
    fn refresh_stream_generation(&mut self) {
        let Some((_, generation, _, _)) = self.bridge.as_ref().and_then(v561_danmaku_bridge::Bridge::stream_status)
        else { return };
        if generation != self.stream_generation {
            self.stream_generation = generation;
            self.active_timing = None;
            self.last_timing = None;
            self.disable_smart_review();
            self.review = None;
            self.cancel_semantic();
            self.recent_chat.clear();
            self.spoken_chat = None;
            if let Some(ticket) = self.active.take() {
                ticket.revoke();
            }
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
        }
    }
    fn load_conversation_preferences(&mut self, live: &Live) -> Result<(), String> {
        if self.conversation_preferences.is_none() {
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let old = data.workbench_setting(V561WorkbenchSetting::ConversationPreferences)
                .map_err(|_| "CONVERSATION_PREFS_IO")?;
            let prefs: ConversationPreferences = old.map(serde_json::from_value)
                .transpose().map_err(|_| "CONVERSATION_PREFS_INVALID")?.unwrap_or_default();
            self.conversation_preferences = Some(prefs.normalize()?);
        }
        Ok(())
    }

    fn save_conversation_preferences(&mut self, live: &Live, prefs: ConversationPreferences) -> Result<(), String> {
        let prefs = prefs.normalize()?;
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = V561WorkbenchSetting::ConversationPreferences;
        let old = data.workbench_setting(key).map_err(|_| "CONVERSATION_PREFS_IO")?;
        persist_setting_state(data, key, old.as_ref(), &prefs)?;
        if self.conversation_preferences.as_ref().is_none_or(|old| old.remember_gifters != prefs.remember_gifters) {
            self.gift_memory = None;
            if let Some(bridge) = &self.bridge {
                self.gift_memory_watermark = bridge.gift_memory_facts(self.gift_memory_watermark)?
                    .iter().map(|(id, _, _)| *id).max().unwrap_or(self.gift_memory_watermark);
            }
        }
        let changed_persona = self.conversation_preferences.as_ref()
            .is_none_or(|old| old.persona != prefs.persona);
        if self.conversation && changed_persona {
            self.disable_smart_review();
            self.recent_chat.clear();
            self.spoken_chat = None;
        }
        if self.smart_review && let Some(bridge) = &self.bridge {
            bridge.smart_admission(Some(&prefs.blocked_words));
        }
        self.conversation_preferences = Some(prefs);
        Ok(())
    }

    fn load_policy_revisions(&mut self, live: &Live) -> Result<PolicyRevisions, String> {
        if let Some(revisions) = self.policy_revisions {
            return Ok(revisions);
        }
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let stored = data
            .workbench_setting(V561WorkbenchSetting::PolicyRevisions)
            .map_err(|_| "POLICY_REVISION_IO")?;
        let revisions: PolicyRevisions = stored
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| "POLICY_REVISION_IO")?
            .unwrap_or_default();
        self.policy_revisions = Some(revisions);
        Ok(revisions)
    }

    fn store_policy_revisions(&mut self, live: &Live, next: PolicyRevisions) -> Result<(), String> {
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = V561WorkbenchSetting::PolicyRevisions;
        let old = data
            .workbench_setting(key)
            .map_err(|_| "POLICY_REVISION_IO")?;
        persist_setting_state(data, key, old.as_ref(), &next)
            .map_err(|_| "POLICY_REVISION_IO")?;
        self.policy_revisions = Some(next);
        Ok(())
    }

    /// Explicitly apply conversation preferences as a new revision. Saving is
    /// the apply boundary: the new snapshot is used from the next reply
    /// decision, in-flight playback is not interrupted, and a draft based on
    /// an older revision is refused instead of overwriting a newer value.
    fn apply_conversation_preferences(
        &mut self,
        live: &Live,
        prefs: ConversationPreferences,
        expected_revision: Option<u32>,
    ) -> Result<u32, String> {
        let expected = expected_revision.ok_or("POLICY_REVISION_REQUIRED")?;
        let revisions = self.load_policy_revisions(live)?;
        if expected != revisions.conversation {
            return Err("POLICY_REVISION_STALE".into());
        }
        let prefs = prefs.normalize()?;
        self.load_conversation_preferences(live)?;
        let changed = self.conversation_preferences.as_ref() != Some(&prefs);
        let mode_changed = self
            .conversation_preferences
            .as_ref()
            .is_some_and(|old| old.mode != prefs.mode);
        let mode = prefs.mode;
        self.save_conversation_preferences(live, prefs)?;
        // A voice interaction session routes from these flags at each reply
        // decision. Apply a mode change here so the next judgement uses the
        // new revision, while in-flight playback, already-judged candidates and
        // the runtime switches stay untouched. Avatar mode binds its own mixed
        // routing (EnableAvatar), so it is not rewritten here.
        if mode_changed && self.voice_mode {
            let (conversation, mixed) = match mode {
                ConversationMode::Business => (false, false),
                ConversationMode::Chat => (true, false),
                ConversationMode::Mixed => (true, true),
            };
            self.conversation = conversation;
            self.mixed = mixed;
        }
        if !changed {
            return Ok(revisions.conversation);
        }
        let next = revisions
            .conversation
            .checked_add(1)
            .ok_or("POLICY_REVISION_IO")?;
        self.store_policy_revisions(
            live,
            PolicyRevisions { conversation: next, ..revisions },
        )?;
        Ok(next)
    }

    /// Explicitly apply the gift thanks policy under the same revision rules as
    /// conversation preferences. A pending social preview is cleared so stale
    /// wording is never spoken after the template changed.
    fn apply_gift_policy(
        &mut self,
        live: &Live,
        policy: v561_gift_thanks::Policy,
        expected_revision: Option<u32>,
    ) -> Result<u32, String> {
        let expected = expected_revision.ok_or("POLICY_REVISION_REQUIRED")?;
        let revisions = self.load_policy_revisions(live)?;
        if expected != revisions.gift {
            return Err("POLICY_REVISION_STALE".into());
        }
        policy.check()?;
        self.read_gift_policy(live)?;
        let changed = self.gift_policy.as_ref() != Some(&policy);
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = V561WorkbenchSetting::GiftThanksPolicy;
        let old = data.workbench_setting(key).map_err(|_| "GIFT_POLICY_IO")?;
        persist_setting_state(data, key, old.as_ref(), &policy)?;
        self.gift_policy = Some(policy);
        if self.review.as_ref().is_some_and(|review| {
            review.gift || review.welcome || review.follow || review.like
        }) {
            let review = self.review.take();
            if let (Some(bridge), Some(review)) = (&self.bridge, review) {
                bridge.clear_disposition(review.comment_id);
            }
        }
        if !changed {
            return Ok(revisions.gift);
        }
        let next = revisions.gift.checked_add(1).ok_or("POLICY_REVISION_IO")?;
        self.store_policy_revisions(live, PolicyRevisions { gift: next, ..revisions })?;
        Ok(next)
    }

    fn refresh_gift_memory(&mut self, live: &Live) -> Result<(), String> {
        if !self.conversation_preferences.as_ref().is_some_and(|prefs| prefs.remember_gifters) {
            return Ok(());
        }
        let Some(bridge) = self.bridge.as_ref().filter(|bridge| bridge.running() && !bridge.direct()) else {
            return Ok(());
        };
        let facts = bridge.gift_memory_facts(self.gift_memory_watermark)?;
        if facts.is_empty() && self.gift_memory.is_some() {
            return Ok(());
        }
        let now = v561_viewer_memory::wall_time_ms().ok_or("VIEWER_MEMORY_IO")?;
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = V561WorkbenchSetting::ViewerGiftMemory;
        let old = data.workbench_setting(key).map_err(|_| "VIEWER_MEMORY_IO")?;
        let mut memory: v561_viewer_memory::GiftMemory = old.clone().map(serde_json::from_value)
            .transpose().map_err(|_| "VIEWER_MEMORY_IO")?.unwrap_or_default();
        let latest = facts.iter().map(|(id, _, _)| *id).max().unwrap_or(self.gift_memory_watermark);
        memory.refresh(facts.into_iter().map(|(_, key, at)| (key, at)), now);
        let updated = serde_json::to_value(&memory).map_err(|_| "VIEWER_MEMORY_IO")?;
        if let Some(previous) = old.as_ref() {
            if previous != &updated {
                persist_setting_state(data, key, Some(previous), &updated)?;
            }
        } else if updated.as_object().is_some_and(|facts| !facts.is_empty()) {
            persist_setting_state(data, key, None, &updated)?;
        }
        self.gift_memory_watermark = latest;
        self.gift_memory = Some(memory);
        Ok(())
    }

    fn enqueue_smart_review(&mut self, mut review: LiveReview, now: std::time::Instant) {
        if let Some(binding) = self.avatar_binding {
            review.voice_only = false;
            review.epoch = binding.epoch;
            review.round = binding.round;
            review.request_sequence = binding.sequence;
        }
        if self.smart_inflight == Some(review.comment_id) {
            review.review_window = self.last_smart_review.map(|start| (start, now));
        }
        if let Some(bridge) = &self.bridge {
            bridge.disposition(review.comment_id, "queued_review");
        }
        self.queued_reviews.push_back(review);
        self.promote_review(now);
    }

    fn promote_review(&mut self, now: std::time::Instant) {
        self.queued_reviews.retain(|review| review.event.expires > now);
        if self.review.as_ref().is_some_and(|review| review.event.expires <= now) {
            self.review = None;
        }
        if self.review.is_none() && let Some(review) = self.queued_reviews.pop_front() {
            if let Some(bridge) = &self.bridge {
                bridge.disposition(review.comment_id, "candidate");
            }
            self.review = Some(review);
        }
    }

    fn read_gift_policy(&mut self, live: &Live) -> Result<(), String> {
        if self.gift_policy.is_none() {
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let saved = data.workbench_setting(V561WorkbenchSetting::GiftThanksPolicy)
                .map_err(|_| "GIFT_POLICY_IO")?;
            let policy: v561_gift_thanks::Policy = saved.map(serde_json::from_value)
                .transpose().map_err(|_| "GIFT_POLICY_INVALID")?.unwrap_or_default();
            policy.check()?;
            self.gift_policy = Some(policy);
        }
        Ok(())
    }

    fn bridge_address(&mut self, live: &Live) -> Result<v561_danmaku_bridge::Address, String> {
        if let Some(address) = self.address {
            return Ok(address);
        }
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let value = data
            .workbench_setting(V561WorkbenchSetting::DanmakuBridgeAddress)
            .map_err(|_| "BRIDGE_ADDRESS_IO")?;
        let address = value
            .map(serde_json::from_value::<v561_danmaku_bridge::Address>)
            .transpose()
            .map_err(|_| "BRIDGE_ADDRESS_INVALID")?
            .unwrap_or_default()
            .validate()?;
        self.address = Some(address);
        Ok(address)
    }

    fn save_bridge_address(&mut self, live: &Live, raw: &str) -> Result<(), String> {
        let address = v561_danmaku_bridge::Address::parse(raw)?;
        let data = live.data.as_ref().map_err(Clone::clone)?;
        let key = V561WorkbenchSetting::DanmakuBridgeAddress;
        let original = data
            .workbench_setting(key)
            .map_err(|_| "BRIDGE_ADDRESS_IO")?;
        let saved = persist_setting_state(data, key, original.as_ref(), &address)?;
        self.address = Some(serde_json::from_value(saved).map_err(|_| "BRIDGE_ADDRESS_INVALID")?);
        Ok(())
    }

    fn cancel_semantic(&mut self) {
        if let Some((_, op)) = self.semantic.take() {
            op.cancel();
        }
    }

    fn finish_semantic(&mut self, sequence: u32) -> Result<(), &'static str> {
        if self.semantic.as_ref().map(|(current, _)| *current) != Some(sequence) {
            return Err("LIVE_REVIEW_STALE");
        }
        self.semantic = None;
        Ok(())
    }

    fn voice_busy(&self) -> bool {
        self.voice.as_ref().is_some_and(|voice| voice.status().busy)
    }

    /// 独立安全动作：静音与接管各自只置对应标志，均立即撤权并停止当前出声。
    fn apply_safety(&mut self, action: LiveSafetyAction) -> LiveSafetyReceipt {
        match action {
            LiveSafetyAction::Mute => {
                self.director.set_muted(true);
                self.cancel_semantic();
                self.automatic_voice = false;
            }
            LiveSafetyAction::Takeover => {
                self.director.set_takeover(true);
                self.auto_speak = false;
                self.cancel_semantic();
                self.automatic_voice = false;
            }
        }
        if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
            voice.stop();
        }
        self.safety_receipt()
    }

    fn safety_receipt(&self) -> LiveSafetyReceipt {
        LiveSafetyReceipt {
            muted: self.director.muted(),
            takeover: self.director.takeover(),
            epoch: self.director.epoch(),
        }
    }

    fn close(&mut self) {
        // Revoke every outstanding permit and invalidate stale generation results.
        self.director.bump_epoch();
        self.disable_auto_gifts();
        self.disable_auto_welcome();
        self.disable_auto_follow();
        self.disable_auto_likes();
        self.disable_smart_review();
        self.narration = None;
        self.program_receipt = None;
        self.story_receipt = None;
        self.pending_candidate = None;
        self.bridge = None;
        self.stream_generation = 0;
        self.review = None;
        self.cancel_semantic();
        self.voice_mode = false;
        if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
            voice.stop();
        }
        if let Some(ticket) = self.active.take() {
            ticket.revoke();
        }
        self.spoken_event = None;
        self.active_timing = None;
        self.last_timing = None;
        self.conversation = false;
        self.mixed = false;
        self.recent_chat.clear();
        self.spoken_chat = None;
        self.spoken_social_members.clear();
    }

    fn disable_auto_gifts(&mut self) {
        self.auto_gifts = false;
        self.next_auto_gift = None;
        if self.automatic_gift_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_gift_in_flight = false;
        }
    }

    fn disable_auto_follow(&mut self) {
        self.auto_follow = false;
        if self.automatic_follow_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_follow_in_flight = false;
        }
    }

    fn disable_auto_likes(&mut self) {
        self.auto_like = false;
        if self.automatic_like_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_like_in_flight = false;
        }
    }

    fn settle_avatar(&mut self, cancel: bool) {
        let Some(reply) = self.avatar_reply.as_ref() else { return };
        let played = self.active.as_ref().is_some_and(|ticket| ticket.answer_played());
        if !played && !cancel && std::time::Instant::now() < reply.expires {
            return;
        }
        let reply = self.avatar_reply.take().unwrap();
        if let Some(ticket) = self.active.take() {
            ticket.revoke();
        }
        if let Some(bridge) = &self.bridge {
            bridge.disposition(reply.id, if played {
                reply.origin.completed_label()
            } else {
                "avatar_unconfirmed"
            });
        }
        if played && let Some(answer) = reply.answer {
            if self.recent_chat.len() == 4 {
                self.recent_chat.pop_front();
            }
            self.recent_chat.push_back(answer);
        }
    }

    fn disable_smart_review(&mut self) {
        if self.avatar_round.take().is_some() {
            self.settle_avatar(true);
            self.avatar_binding = None;
            self.conversation = false;
            self.mixed = false;
            self.recent_chat.clear();
        }
        if let Some(bridge) = &self.bridge {
            bridge.smart_admission(None);
        }
        if self.smart_inflight.take().is_some() {
            self.cancel_semantic();
        }
        self.smart_review = false;
        self.auto_speak = false;
        self.smart_epoch = self.smart_epoch.wrapping_add(1);
        self.last_smart_review = None;
        let front = if self.review.as_ref().is_some_and(|review| review.smart_managed) {
            self.review.take()
        } else {
            None
        };
        for review in self.queued_reviews.drain(..).chain(front) {
            if let Some(bridge) = &self.bridge {
                bridge.clear_disposition(review.comment_id);
            }
        }
        if self.automatic_voice {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_voice = false;
        }
    }

    fn disable_auto_welcome(&mut self) {
        self.auto_welcome = false;
        if self.automatic_welcome_in_flight {
            if let Some(voice) = self.voice.as_ref().filter(|voice| voice.status().busy) {
                voice.stop();
            }
            self.automatic_welcome_in_flight = false;
        }
    }

    /// Reconciles the director's active permit against the device view, including
    /// narration sentences (which have no spoken_event).
    /// Settles the active director permit and returns its terminal state, if any.
    fn settle_director(&mut self) -> Option<PlaybackState> {
        let permit = self.director.active_permit()?;
        let Some(event) = self.voice.as_ref().map(|voice| voice.status()) else {
            let _ = self.director.settle(PlaybackReceipt {
                permit_id: permit.id,
                epoch: permit.epoch,
                state: PlaybackState::Unknown,
                played_samples: 0,
                expected_samples: 0,
            });
            return Some(PlaybackState::Unknown);
        };
        let view = LiveVoiceView::from(event.clone());
        let played = event.played_samples.unwrap_or(0);
        let expected = event.samples.unwrap_or(0);
        if view.busy {
            let state = if played > 0 {
                PlaybackState::Playing
            } else {
                PlaybackState::Submitted
            };
            let _ = self.director.settle(PlaybackReceipt {
                permit_id: permit.id,
                epoch: permit.epoch,
                state,
                played_samples: played,
                expected_samples: expected,
            });
            return None;
        }
        let state = if view.completed {
            PlaybackState::Complete
        } else if played > 0 {
            PlaybackState::Partial
        } else {
            PlaybackState::Unknown
        };
        let settled = match self.director.settle(PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state,
            played_samples: played,
            expected_samples: expected,
        }) {
            Ok(()) => state,
            Err(DirectorError::IncompleteSamples) => PlaybackState::Partial,
            Err(_) => PlaybackState::Unknown,
        };
        #[cfg(debug_assertions)]
        trace_voice(
            u32::try_from(permit.id).unwrap_or(0),
            format_args!(
                "settle busy={} completed={} code={} kind={} samples={:?} played={:?} state={state:?} settled={settled:?}",
                view.busy, view.completed, event.code, event.kind, event.samples, event.played_samples
            ),
        );
        let story_cursor = self.narration.as_ref().and_then(|narration| match &narration.source {
            NarrationSource::Story(cursor) => Some(cursor.clone()),
            _ => None,
        });
        let is_program = self.narration.as_ref().is_some_and(|narration| {
            matches!(narration.source, NarrationSource::Program(_))
        });
        if is_program {
            self.program_receipt = Some(settled);
        }
        if let Some(cursor) = story_cursor {
            self.story_receipt = Some((cursor, settled));
        }
        Some(settled)
    }

    fn settle_voice(&mut self) {
        let director_state = self.settle_director();
        let (Some((id, origin)), Some(voice)) = (self.spoken_event, self.voice.as_ref()) else {
            return;
        };
        let status = voice.status();
        let receipt = LiveVoiceView::from(status.clone());
        if !receipt.busy {
            let complete = receipt.completed && director_state == Some(PlaybackState::Complete);
            #[cfg(debug_assertions)]
            trace_voice(id, format_args!("completed={} samples={:?} played={:?} code={}", receipt.completed, status.samples, status.played_samples, receipt.code));
            if let Some(bridge) = &self.bridge {
                let disposition = if complete {
                    origin.result(&receipt)
                } else if matches!(receipt.code.as_str(), "SOFTWARE_STOPPED" | "CANCELLED") {
                    "playback_stopped"
                } else {
                    "playback_failed"
                };
                for id in std::iter::once(id).chain(self.spoken_social_members.iter().copied()) {
                    bridge.disposition(id, disposition);
                }
            }
            if let Some(mut timing) = self.active_timing.take() {
                timing.tts_pcm_ms = status.timing.and_then(|t| t.tts_first_pcm_ms);
                timing.device_ms = status.timing.and_then(|t| t.device_first_observed_ms);
                timing.terminal_ms = status.timing.and_then(|t| t.terminal_ms);
                #[cfg(debug_assertions)]
                trace_voice(id, format_args!("stages={timing:?}"));
                self.last_timing = Some(timing);
            }
            self.spoken_event = None;
            self.automatic_voice = false;
            self.automatic_welcome_in_flight = false;
            self.automatic_follow_in_flight = false;
            self.automatic_like_in_flight = false;
            self.spoken_social_members.clear();
            self.automatic_gift_in_flight = false;
            if let Some(answer) = self.spoken_chat.take().filter(|_| complete) {
                if self.recent_chat.len() == 4 {
                    self.recent_chat.pop_front();
                }
                self.recent_chat.push_back(answer);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReplyOrigin {
    Faq,
    Model,
    HumanFallback,
    ModelFallback,
    Thanks,
    Welcome,
}

impl ReplyOrigin {
    fn result(self, receipt: &LiveVoiceView) -> &'static str {
        if !receipt.completed {
            return match receipt.code.as_str() {
                "SOFTWARE_STOPPED" | "CANCELLED" => "playback_stopped",
                _ => "playback_failed",
            };
        }
        self.completed_label()
    }

    fn completed_label(self) -> &'static str {
        match self {
            Self::Faq => "answered",
            Self::Model => "model_answered",
            Self::HumanFallback => "human_fallback",
            Self::ModelFallback => "model_fallback",
            Self::Thanks => "thanked",
            Self::Welcome => "welcomed",
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
struct ReplyTiming {
    event_id: u32,
    pending_ms: Option<u64>,
    review_ms: u64,
    queue_ms: u64,
    // Child offsets have different time origins. Never sum them.
    tts_pcm_ms: Option<u64>,
    device_ms: Option<u64>,
    terminal_ms: Option<u64>,
}

impl ReplyTiming {
    fn new(event_id: u32, received: Option<std::time::Instant>,
        (start, ready): (std::time::Instant, std::time::Instant), dispatch: std::time::Instant) -> Self {
        Self {
            event_id,
            pending_ms: received.and_then(|at| start.checked_duration_since(at)).map(|d| d.as_millis() as u64),
            review_ms: ready.saturating_duration_since(start).as_millis() as u64,
            queue_ms: dispatch.saturating_duration_since(ready).as_millis() as u64,
            tts_pcm_ms: None,
            device_ms: None,
            terminal_ms: None,
        }
    }
}

#[derive(Clone, serde::Serialize)]
struct LiveReview {
    #[serde(skip)]
    review_window: Option<(std::time::Instant, std::time::Instant)>,
    #[serde(skip)]
    origin: ReplyOrigin,
    id: u32,
    comment_id: u32,
    revision: u32,
    answer: String,
    #[serde(skip)]
    event: v561_danmaku_bridge::Comment,
    #[serde(skip)]
    round: u64,
    #[serde(skip)]
    epoch: u64,
    #[serde(skip)]
    request_sequence: u64,
    #[serde(skip)]
    voice_only: bool,
    semantic_question: Option<String>,
    conversation: bool,
    gift: bool,
    welcome: bool,
    follow: bool,
    like: bool,
    #[serde(skip)]
    smart_managed: bool,
    #[serde(skip)]
    social_members: Vec<u32>,
}

impl LiveReview {
    fn matches(
        &self,
        id: u32,
        epoch: u64,
        sequence: u64,
        round: u64,
        now: std::time::Instant,
    ) -> bool {
        self.id == id
            && self.event.expires > now
            && self.epoch == epoch
            && self.request_sequence == sequence
            && self.round == round
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum LiveSafetyAction {
    Mute,
    Takeover,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
struct LiveSafetyReceipt {
    muted: bool,
    takeover: bool,
    epoch: u64,
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum LiveInboxAction {
    Start,
    StartVoice,
    StartChat,
    StartMixed,
    ConfigureAddress,
    ConfigureGifts,
    ConfigureConversation,
    Stop,
    Status,
    Tick,
    Preview,
    PreviewGift,
    PreviewWelcome,
    PreviewFollow,
    PreviewLike,
    Confirm,
    EnableAvatar,
    EnableSmart,
    DisableSmart,
    EnableAutoSpeak,
    DisableAutoSpeak,
    EnableAutoGifts,
    DisableAutoGifts,
    EnableAutoWelcome,
    DisableAutoWelcome,
    EnableAutoFollow,
    DisableAutoFollow,
    EnableAutoLikes,
    DisableAutoLikes,
}

#[derive(serde::Serialize)]
struct LiveInboxView {
    narration: Option<NarrationView>,
    address: String,
    direct: bool,
    stream_connected: bool,
    stream_reconnecting: bool,
    last_stream_event_ms: Option<u64>,
    stream_port: Option<u16>,
    listening: bool,
    comments: Vec<v561_danmaku_bridge::InboxRow>,
    review: Option<LiveReview>,
    voice_mode: bool,
    avatar_auto: bool,
    voice: Option<LiveVoiceView>,
    last_timing: Option<ReplyTiming>,
    smart_review: bool,
    auto_speak: bool,
    conversation: bool,
    mixed: bool,
    queued_reviews: usize,
    review_queue_full: bool,
    last_played_sample: Option<u64>,
    visual_clock: Option<VisualClock>,
    muted: bool,
    takeover: bool,
    conversation_preferences: Option<ConversationPreferences>,
    gift_policy: Option<v561_gift_thanks::Policy>,
    auto_gifts: bool,
    auto_welcome: bool,
    auto_follow: bool,
    auto_like: bool,
    stream_caps: Option<v561_danmaku_bridge::StreamCaps>,
    stream_stats: Option<v561_danmaku_bridge::StreamStats>,
    room_live: Option<bool>,
    room_name: Option<String>,
    conversation_revision: u32,
    gift_revision: u32,
}

#[derive(serde::Serialize)]
struct NarrationView {
    position: Option<usize>,
    total: usize,
    failure: Option<String>,
    story: bool,
    program: Option<ProgramView>,
}

#[derive(serde::Serialize)]
struct ProgramView {
    content_id: String,
    round: u32,
}

#[derive(serde::Serialize)]
struct LiveVoiceView {
    busy: bool,
    completed: bool,
    code: String,
}

impl From<nai_contracts::studio_audition::Event> for LiveVoiceView {
    fn from(event: nai_contracts::studio_audition::Event) -> Self {
        let completed = !event.busy
            && event.kind == nai_contracts::studio_audition::Kind::Completed as i32
            && event.code == "COMPLETED"
            && event
                .samples
                .is_some_and(|samples| samples > 0 && event.played_samples == Some(samples));
        Self {
            busy: event.busy,
            completed,
            code: event.code,
        }
    }
}

#[derive(Default)]
struct InboxClock {
    pending: std::sync::atomic::AtomicBool,
    stopped: std::sync::atomic::AtomicBool,
}

impl InboxClock {
    // Keep at most one unacknowledged event, even during WebView suspension.
    fn notify(&self, send: impl FnOnce() -> bool) {
        use std::sync::atomic::Ordering;
        if !self.pending.swap(true, Ordering::AcqRel) && !send() {
            self.pending.store(false, Ordering::Release);
        }
    }
}

async fn advance_inbox(live: &Live) {
    if let Ok(mut inbox) = live.live_inbox.lock() {
        inbox.refresh_stream_generation();
        let _ = inbox.load_conversation_preferences(live);
        if inbox.refresh_gift_memory(live).is_err() {
            inbox.gift_memory = None;
        }
    }
    if !advance_auto_social(live) {
        advance_smart_review(live).await;
    }
    let _ = advance_narration(live);
}

fn wait_for_review(
    completion: &std::sync::mpsc::Receiver<()>,
    stopped: &std::sync::atomic::AtomicBool,
    mut pump: impl FnMut(),
) {
    use std::sync::{atomic::Ordering, mpsc::RecvTimeoutError};
    let step = std::time::Duration::from_millis(200);
    loop {
        let result = completion.recv_timeout(step);
        if stopped.load(Ordering::Acquire) {
            return;
        }
        match result {
            Ok(()) => break,
            Err(RecvTimeoutError::Timeout) => pump(),
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(std::time::Duration::from_secs(1));
                return;
            }
        }
    }
    // Immediate handoff, then service ready work during the normal one-second cooldown.
    for _ in 0..5 {
        if stopped.load(Ordering::Acquire) {
            return;
        }
        pump();
        std::thread::sleep(step);
    }
}

fn run_inbox_clock(app: tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    use std::sync::atomic::Ordering;
    let clock = app.state::<InboxClock>();
    let live = app.state::<Live>();
    while !clock.stopped.load(Ordering::Acquire) {
        let active = live.live_inbox.lock().is_ok_and(|i| {
            i.bridge.is_some() || i.narration.is_some() || i.voice_busy()
        });
        if active {
            clock.notify(|| app.emit_to("v561-voice", "nai-inbox-dirty", ()).is_ok());
            // One review cycle at a time. Never hold the inbox lock while waiting.
            let worker = app.clone();
            let (done, completion) = std::sync::mpsc::sync_channel(1);
            tauri::async_runtime::spawn(async move {
                advance_inbox(&worker.state::<Live>()).await;
                let _ = done.try_send(());
            });
            wait_for_review(&completion, &clock.stopped, || pump_ready_voice(&live));
            continue;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

// Tauri maps each command argument by name from the JS invoke payload, so the
// optional policy fields stay as flat arguments instead of a wrapper object.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn v561_live_inbox(
    clock: tauri::State<'_, InboxClock>,
    live: tauri::State<'_, Live>,
    action: LiveInboxAction,
    id: Option<u32>,
    address: Option<String>,
    gift_policy: Option<v561_gift_thanks::Policy>,
    conversation_preferences: Option<ConversationPreferences>,
    expected_revision: Option<u32>,
) -> Result<LiveInboxView, String> {
    if matches!(action, LiveInboxAction::ConfigureConversation) {
        let prefs = conversation_preferences.ok_or("CONVERSATION_PREFS_INVALID")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.apply_conversation_preferences(&live, prefs, expected_revision)?;
        inbox.bridge_address(&live)?;
        return live_inbox_view(&inbox, std::time::Instant::now());
    }
    if matches!(action, LiveInboxAction::ConfigureGifts) {
        let policy = gift_policy.ok_or("GIFT_POLICY_INVALID")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.apply_gift_policy(&live, policy, expected_revision)?;
        inbox.bridge_address(&live)?;
        return live_inbox_view(&inbox, std::time::Instant::now());
    }
    if matches!(action, LiveInboxAction::Tick) {
        clock.pending.store(false, std::sync::atomic::Ordering::Release);
    }
    let result = live_inbox_action(&live, action, id, address.as_deref());
    if matches!(action, LiveInboxAction::Preview)
        && matches!(&result, Err(reason) if reason == "FAQ_NO_MATCH")
    {
        return review_live_semantic(&live, id.ok_or("BRIDGE_COMMENT_STALE")?, None).await;
    }
    result
}

fn advance_auto_social(live: &Live) -> bool {
    use std::time::{Duration, Instant};
    let Ok(trial) = live.trial.try_lock() else { return false };
    let Ok(mut inbox) = live.live_inbox.lock() else { return false };
    let now = Instant::now();
    inbox.settle_voice();
    if (!inbox.auto_gifts && !inbox.auto_welcome && !inbox.auto_follow && !inbox.auto_like)
        || !inbox.voice_mode || trial.opened || inbox.voice_busy()
        || inbox.semantic.is_some() || inbox.smart_inflight.is_some()
        || inbox.review.as_ref().is_some_and(|review| review.event.expires > now)
        || inbox.next_auto_gift.is_some_and(|allowed| allowed > now)
    {
        return false;
    }
    let Some((bridge, policy)) = inbox.bridge.as_ref()
        .filter(|bridge| bridge.running())
        .zip(inbox.gift_policy.as_ref())
    else { return false };
    // Priority: settled gifts > follows > joins > likes; at most one spoken
    // line per tick and only while the device is idle.
    let (preview, ids) = 'select: {
        if inbox.auto_gifts {
            let ids = bridge.next_gifts(now, policy).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewGift, ids);
            }
        }
        if inbox.auto_follow {
            let ids = bridge.next_follows(now, policy.follow_secs).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewFollow, ids);
            }
        }
        if inbox.auto_welcome {
            let timestamp = v561_viewer_memory::wall_time_ms();
            let ids = bridge.next_joins(now, policy.welcome_secs, |key| {
                inbox.gift_memory.as_ref().zip(timestamp)
                    .is_some_and(|(memory, timestamp)| memory.active(key, timestamp))
            }).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewWelcome, ids);
            }
        }
        if inbox.auto_like {
            let ids = bridge.next_likes(now, policy.like_min, policy.like_secs).unwrap_or_default();
            if !ids.is_empty() {
                break 'select (LiveInboxAction::PreviewLike, ids);
            }
        }
        return false;
    };
    let Some((&event_id, members)) = ids.split_first() else { return false };
    inbox.next_auto_gift = Some(now + Duration::from_secs(5));
    let result = review_live_comment(live, &mut inbox, preview, event_id, now, false)
        .and_then(|_| {
            if !members.is_empty() {
                let answer = social_group_answer(&inbox, event_id, members, preview, now)?;
                let review = inbox.review.as_mut().ok_or("LIVE_REVIEW_STALE")?;
                review.social_members = members.to_vec();
                review.answer = answer;
            }
            let id = inbox.review.as_ref().ok_or("LIVE_REVIEW_STALE")?.id;
            review_live_comment(live, &mut inbox, LiveInboxAction::Confirm, id, Instant::now(), false)
        });
    match result {
        Ok(()) => {
            inbox.automatic_gift_in_flight = matches!(preview, LiveInboxAction::PreviewGift);
            inbox.automatic_welcome_in_flight = matches!(preview, LiveInboxAction::PreviewWelcome);
            inbox.automatic_follow_in_flight = matches!(preview, LiveInboxAction::PreviewFollow);
            inbox.automatic_like_in_flight = matches!(preview, LiveInboxAction::PreviewLike);
            true
        }
        Err(reason) if matches!(reason.as_str(), "BUSY" | "LIVE_REVIEW_STALE" | "BRIDGE_COMMENT_STALE") => {
            if inbox.review.as_ref().is_some_and(|review| {
                (review.gift || review.welcome || review.follow || review.like)
                    && review.comment_id == event_id
            }) {
                inbox.review = None;
                if let Some(bridge) = &inbox.bridge {
                    bridge.clear_disposition(event_id);
                }
            }
            false
        }
        Err(_) => {
            inbox.review = None;
            if let Some(bridge) = &inbox.bridge {
                for id in ids {
                    bridge.disposition(id, "needs_human");
                }
            }
            false
        }
    }
}

fn social_group_answer(inbox: &LiveInbox, id: u32, members: &[u32], action: LiveInboxAction, now: std::time::Instant) -> Result<String, String> {
    let pending = inbox.bridge.as_ref().ok_or("BRIDGE_DISABLED")?.list(now)?;
    let events = std::iter::once(id).chain(members.iter().copied())
        .map(|id| pending.iter().find(|event| event.id == id).ok_or("BRIDGE_COMMENT_STALE"))
        .collect::<Result<Vec<_>, _>>()?;
    let policy = inbox.gift_policy.as_ref().ok_or("GIFT_POLICY_INVALID")?;
    let answer = match action {
        LiveInboxAction::PreviewWelcome => policy.welcome_answer(&events),
        LiveInboxAction::PreviewFollow => policy.follow_answer(&events),
        LiveInboxAction::PreviewLike => {
            let total = events.iter().filter_map(|event| event.like()).fold(0u32, u32::saturating_add);
            if total == 0 {
                return Err("LIVE_REVIEW_STALE".into());
            }
            policy.like_answer(total)
        }
        _ => policy.group_answer(&events),
    };
    answer.map_err(str::to_owned)
}

async fn review_live_semantic(live: &Live, event_id: u32, smart_epoch: Option<u64>) -> Result<LiveInboxView, String> {
    use confirmed_faq::semantic;
    use nai_runtime_core::foundation::Operation;
    use std::time::Instant;

    let (event, revision, config, candidates, operation, sequence) = {
        let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        if smart_epoch.is_some_and(|epoch| !inbox.smart_review || inbox.smart_epoch != epoch) {
            return Err("LIVE_REVIEW_STALE".into());
        }
        if !inbox.voice_mode {
            return Err("FAQ_NO_MATCH".into());
        }
        if trial.opened || inbox.semantic.is_some()
            || (smart_epoch.is_none() && (inbox.voice_busy() || inbox.review.is_some()))
        {
            return Err("BUSY".into());
        }
        let event = inbox
            .bridge
            .as_ref()
            .filter(|bridge| bridge.running())
            .ok_or("BRIDGE_DISABLED")?
            .list(Instant::now())?
            .into_iter()
            .find(|event| event.id == event_id && !event.content.is_empty())
            .ok_or("BRIDGE_COMMENT_STALE")?;
        let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
        let faq = selected.faq.as_ref().map_err(|error| *error)?;
        let revision = faq.revision.ok_or("FAQ_NO_MATCH")?;
        let candidates = faq.candidates();
        if candidates.is_empty() {
            return Err("FAQ_NO_MATCH".into());
        }
        let config = trial_semantic_config(live, selected)?;
        let budget = event
            .expires
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(15000) as u32;
        let operation = Operation::model_task(budget).map_err(|_| "BRIDGE_COMMENT_STALE")?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        let sequence = inbox.review_sequence;
        inbox.semantic = Some((sequence, operation.clone()));
        (event, revision, config, candidates, operation, sequence)
    };
    let worker = operation.clone();
    let content = event.content.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        semantic::search(config, content, candidates, worker)
    })
    .await;

    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.finish_semantic(sequence)?;
    operation.check().map_err(|_| "LLM_TIMEOUT")?;
    if !inbox.voice_mode
        || smart_epoch.is_some_and(|epoch| !inbox.smart_review || inbox.smart_epoch != epoch)
        || (smart_epoch.is_none() && inbox.voice_busy())
        || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
        || event.expires <= Instant::now()
    {
        return Err("LIVE_REVIEW_STALE".into());
    }
    let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let faq = selected
        .as_ref()
        .ok_or("CONFIG_REQUIRED")?
        .faq
        .as_ref()
        .map_err(|error| *error)?;
    if faq.revision != Some(revision) {
        return Err("LIVE_REVIEW_STALE".into());
    }
    let matched = result
        .map_err(|_| "LLM_REQUEST_FAILED")??
        .ok_or("FAQ_NO_MATCH")?;
    let answer = faq.answer(&matched.question, "", &confirmed_faq::Memory::default())?;
    let candidate = LiveReview {
        review_window: None,
        id: sequence,
        comment_id: event.id,
        revision,
        answer: answer.text,
        event,
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: Some(matched.question),
        origin: ReplyOrigin::Faq,
        conversation: false,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: smart_epoch.is_some(),
    };
    if smart_epoch.is_some() {
        inbox.enqueue_smart_review(candidate, Instant::now());
    } else {
        inbox.review = Some(candidate);
    }
    inbox.load_policy_revisions(live)?;
    live_inbox_view(&inbox, Instant::now())
}

// Local acceptance only. Never include viewer data, model output or credentials.
#[cfg(debug_assertions)]
fn trace_voice(event_id: u32, stage: std::fmt::Arguments<'_>) {
    if std::env::var_os("NAI_TRACE_VOICE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        use std::io::Write;
        let ms = v561_viewer_memory::wall_time_ms().unwrap_or_default();
        let _ = writeln!(std::io::stderr(), "voice-check {ms} event={event_id} {stage}");
    }
}

async fn review_live_chat(live: &Live, event_id: u32, epoch: u64) -> Result<(), String> {
    use confirmed_faq::semantic::{self, ChatDecision};
    use nai_runtime_core::foundation::Operation;
    use std::time::Instant;
    let (event, config, context, persona, rules, prefs, business, operation, sequence) = {
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        if !inbox.conversation || inbox.smart_epoch != epoch || inbox.smart_inflight != Some(event_id) {
            return Err("LIVE_REVIEW_STALE".into());
        }
        inbox.load_conversation_preferences(live)?;
        let prefs = inbox.conversation_preferences.clone().unwrap_or_default();
        let persona = prefs.persona.clone();
        let rules = prefs.rules.clone();
        let now = Instant::now();
        let event = inbox.bridge.as_ref().filter(|bridge| bridge.running()).ok_or("BRIDGE_DISABLED")?
            .list(now)?.into_iter().find(|event| event.id == event_id).ok_or("BRIDGE_COMMENT_STALE")?;
        let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
        let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
        let config = trial_semantic_config(live, selected)?;
        // A missing/unpublished FAQ must not block free chat in mixed mode.
        let business = if inbox.mixed {
            selected.faq.as_ref().ok().and_then(|faq| {
                faq.revision.map(|revision| {
                    (revision, faq.candidates().into_iter().take(semantic::CHAT_QUESTION_LIMIT).map(|(question, _)| question).collect::<Vec<_>>())
                })
            })
        } else {
            None
        };
        let budget = event.expires.saturating_duration_since(now).as_millis().min(15000) as u32;
        let operation = Operation::model_task(budget).map_err(|_| "BRIDGE_COMMENT_STALE")?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        let sequence = inbox.review_sequence;
        inbox.semantic = Some((sequence, operation.clone()));
        (event, config, inbox.recent_chat.iter().cloned().collect(), persona, rules, prefs, business, operation, sequence)
    };
    let worker = operation.clone();
    let content = event.content.clone();
    let questions = business.as_ref().map(|(_, questions)| questions.clone());
    #[cfg(debug_assertions)]
    trace_voice(event_id, format_args!("chat=start"));
    let output = tauri::async_runtime::spawn_blocking(move || semantic::chat(config, content, context, persona, rules, questions, worker)).await;
    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.finish_semantic(sequence)?;
    operation.check().map_err(|_| "LLM_TIMEOUT")?;
    if inbox.smart_epoch != epoch || !inbox.conversation || event.expires <= Instant::now()
        || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
    {
        return Err("LIVE_REVIEW_STALE".into());
    }
    #[cfg(debug_assertions)]
    trace_voice(event_id, format_args!("chat={}", match &output {
        Ok(Ok(ChatDecision::Reply { .. })) => "reply",
        Ok(Ok(ChatDecision::Skip {})) => "skip",
        Ok(Ok(ChatDecision::Business { .. })) => "business",
        Ok(Ok(ChatDecision::Clarify {})) => "clarify",
        Ok(Ok(ChatDecision::Human {})) => "human",
        Ok(Err(code)) => code,
        Err(_) => "worker_failed",
    }));
    let (answer, revision, semantic_question, origin) = match output.map_err(|_| "LLM_REQUEST_FAILED")?? {
        ChatDecision::Reply { text } => {
            if !prefs.reply_permitted(&text) {
                return Err("REPLY_RULE_BLOCKED".into());
            }
            (text, 0, None, ReplyOrigin::Model)
        }
        ChatDecision::Skip {} => return Err("CHAT_SKIP".into()),
        ChatDecision::Clarify {} => return Err("FAQ_CLARIFY".into()),
        ChatDecision::Human {} => {
            if prefs.speak_refusal {
                (prefs.refusal_text(), 0, None, ReplyOrigin::HumanFallback)
            } else {
                return Err("CHAT_NEEDS_HUMAN".into());
            }
        }
        ChatDecision::Business { id } => {
            let (revision, questions) = business.ok_or("LLM_ANSWER_INVALID")?;
            let index = id.ok_or("CHAT_NO_MATERIAL")?;
            let question = questions.get(index).ok_or("LLM_ANSWER_INVALID")?;
            let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
            let faq = selected.as_ref().ok_or("CONFIG_REQUIRED")?.faq.as_ref().map_err(|reason| *reason)?;
            if faq.revision != Some(revision) {
                return Err("LIVE_REVIEW_STALE".into());
            }
            let answer = faq.answer(question, "", &confirmed_faq::Memory::default())?;
            (answer.text, revision, Some(question.clone()), ReplyOrigin::Faq)
        }
    };
    let candidate = LiveReview {
        review_window: None,
        id: sequence, comment_id: event.id, revision, answer, event, round: 0,
        epoch: 0, request_sequence: 0, voice_only: true, semantic_question,
        origin,
        conversation: origin != ReplyOrigin::Faq,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: true,
    };
    inbox.enqueue_smart_review(candidate, Instant::now());
    Ok(())
}

fn review_spacing(pending: usize, waiting: usize, speaking: bool) -> std::time::Duration {
    std::time::Duration::from_secs(match waiting {
        0 if pending >= 2 && !speaking => 2,
        0 | 1 => 5,
        _ => 8,
    })
}

fn dispatch_review(live: &Live, inbox: &mut LiveInbox, now: std::time::Instant) {
    inbox.promote_review(now);
    // A device may finish between settle_voice and this check. Preserve its
    // receipt until settlement releases the event slot.
    if inbox.auto_speak && inbox.spoken_event.is_none() && !inbox.voice_busy()
        && let Some((id, comment_id)) = inbox.review.as_ref()
            .filter(|candidate| candidate.smart_managed)
            .map(|candidate| (candidate.id, candidate.comment_id))
    {
        match review_live_comment(live, inbox, LiveInboxAction::Confirm, id, now, false) {
            Ok(()) => inbox.automatic_voice = inbox.voice_mode,
            Err(reason) if reason == "BUSY" => {}
            Err(_) => {
                inbox.review = None;
                if let Some(bridge) = &inbox.bridge {
                    bridge.disposition(comment_id, "needs_human");
                }
            }
        }
        inbox.promote_review(now);
    }
}

fn pump_ready_voice(live: &Live) {
    let Ok(trial) = live.trial.try_lock() else { return };
    let Ok(mut inbox) = live.live_inbox.try_lock() else { return };
    if trial.opened || !inbox.smart_review || !inbox.auto_speak {
        return;
    }
    inbox.refresh_stream_generation();
    inbox.settle_voice();
    if inbox.smart_review && inbox.auto_speak && ready_for_review(live, &mut inbox) {
        dispatch_review(live, &mut inbox, std::time::Instant::now());
    }
}

fn ready_for_review(live: &Live, inbox: &mut LiveInbox) -> bool {
    if inbox.voice_mode {
        return true;
    }
    let Some(round) = inbox.avatar_round else { return false };
    inbox.settle_avatar(false);
    let Ok(output) = controller(live) else {
        inbox.disable_smart_review();
        return false;
    };
    if output.local_playback_round() != round {
        inbox.disable_smart_review();
        return false;
    }
    if inbox.avatar_reply.is_some() || inbox.smart_inflight.is_some() {
        return false;
    }
    let Some(binding) = AvatarBinding::capture(round, &output.status()) else { return false };
    if let Some(review) = &inbox.review
        && !review.matches(review.id, binding.epoch, binding.sequence, round, std::time::Instant::now())
    {
        if let Some(bridge) = &inbox.bridge {
            bridge.disposition(review.comment_id, "review_expired");
        }
        inbox.review = None;
    }
    inbox.avatar_binding = Some(binding);
    true
}

async fn advance_smart_review(live: &Live) {
    use std::time::Instant;

    let (event_id, epoch, mixed, exact) = {
        let Ok(trial) = live.trial.try_lock() else { return };
        let Ok(mut inbox) = live.live_inbox.lock() else { return };
        let now = Instant::now();
        inbox.settle_voice();
        if trial.opened || !inbox.smart_review || !ready_for_review(live, &mut inbox) {
            return;
        }
        dispatch_review(live, &mut inbox, now);
        if (!inbox.voice_mode && (inbox.review.is_some() || inbox.avatar_reply.is_some()))
            || !inbox.director.spoken_admission_open(inbox.queued_reviews.len())
            || inbox.semantic.is_some() || inbox.smart_inflight.is_some()
        {
            return;
        }
        let Some((event_id, pending)) = inbox.bridge.as_ref()
            .filter(|bridge| bridge.running())
            .and_then(|bridge| bridge.review_head(now).ok().flatten())
        else { return };
        let waiting = inbox.queued_reviews.len() + usize::from(inbox.review.is_some());
        let spacing = review_spacing(pending, waiting, inbox.voice_busy());
        if inbox.last_smart_review.is_some_and(|start| now.saturating_duration_since(start) < spacing) {
            return;
        }
        if let Some(words) = inbox
            .conversation_preferences
            .as_ref()
            .filter(|prefs| !prefs.blocked_words.is_empty())
            .map(|prefs| prefs.blocked_words.clone())
        {
            let hit = inbox
                .bridge
                .as_ref()
                .and_then(|bridge| bridge.list(now).ok())
                .and_then(|events| events.into_iter().find(|event| event.id == event_id))
                .is_some_and(|event| words.iter().any(|word| event.content.contains(word)));
            if hit {
                if let Some(bridge) = &inbox.bridge {
                    bridge.disposition(event_id, "rule_blocked");
                }
                return;
            }
        }
        // Admission runs on the stream reader. Recheck ownership under its lock.
        if !inbox.bridge.as_ref().is_some_and(|bridge| bridge.reserve_review(event_id, now)) {
            return;
        }
        inbox.smart_inflight = Some(event_id);
        inbox.last_smart_review = Some(now);
        let exact = (!inbox.conversation || inbox.mixed)
            .then(|| review_live_comment(live, &mut inbox, LiveInboxAction::Preview, event_id, now, true));
        (event_id, inbox.smart_epoch, inbox.mixed, exact)
    };

    let decision = match exact {
        None => review_live_chat(live, event_id, epoch).await,
        Some(Err(reason)) if mixed && reason == "FAQ_NO_MATCH" => review_live_chat(live, event_id, epoch).await,
        Some(Err(reason)) if reason == "FAQ_NO_MATCH" => review_live_semantic(live, event_id, Some(epoch)).await.map(|_| ()),
        Some(result) => result,
    };
    let Ok(mut inbox) = live.live_inbox.lock() else { return };
    if inbox.smart_epoch != epoch || inbox.smart_inflight != Some(event_id) {
        return;
    }
    // An unavailable or failing LLM must not park the comment as "needs human":
    // speak the operator-configured refusal/fallback line instead.
    let staged = matches!(&decision, Err(reason) if matches!(reason.as_str(),
        "LLM_NOT_CONFIGURED" | "LLM_REQUEST_FAILED" | "LLM_TIMEOUT" | "LLM_INPUT_TOO_LARGE"))
        && stage_llm_fallback(&mut inbox, event_id, Instant::now());
    if let Some(bridge) = &inbox.bridge {
        if !staged && let Some(outcome) = decision.err().as_deref().and_then(review_failure_state) {
            bridge.disposition(event_id, outcome);
        }
        bridge.release_review(event_id);
    }
    inbox.smart_inflight = None;
}

fn review_failure_state(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "FAQ_NO_MATCH" | "FAQ_CLARIFY" => "needs_clarification",
        "CHAT_SKIP" => "skipped",
        "CHAT_NO_MATERIAL" => "no_material",
        "CHAT_INVALID_JSON" => "invalid_json",
        "CHAT_INVALID_FIELDS" => "invalid_fields",
        "CHAT_INVALID_TEXT" => "invalid_text",
        "CHAT_BUSINESS_DISABLED" | "CHAT_INVALID_REFERENCE" => "invalid_reference",
        "CHAT_INVALID_RESPONSE" | "CHAT_EMPTY_CONTENT" | "LLM_ANSWER_TRUNCATED" => "invalid_response",
        "REPLY_RULE_BLOCKED" => "reply_blocked",
        "BRIDGE_COMMENT_STALE" | "LIVE_REVIEW_STALE" | "BUSY" => return None,
        _ => "needs_human",
    })
}

/// Stage the configured refusal line as an auto-speakable candidate when the
/// LLM is unavailable or fails, so comments are never parked as "needs human".
fn stage_llm_fallback(inbox: &mut LiveInbox, event_id: u32, now: std::time::Instant) -> bool {
    let Some(prefs) = inbox.conversation_preferences.as_ref() else { return false };
    if !prefs.speak_refusal {
        return false;
    }
    let answer = prefs.refusal_text();
    let Some(bridge) = inbox.bridge.as_ref().filter(|bridge| bridge.running()) else {
        return false;
    };
    let Ok(events) = bridge.list(now) else { return false };
    let Some(event) = events.into_iter().find(|event| event.id == event_id) else {
        return false;
    };
    let Some(sequence) = inbox.review_sequence.checked_add(1) else { return false };
    inbox.review_sequence = sequence;
    let candidate = LiveReview {
        review_window: None,
        id: sequence,
        comment_id: event_id,
        revision: 0,
        answer,
        event,
        round: 0,
        epoch: 0,
        request_sequence: 0,
        voice_only: true,
        semantic_question: None,
        origin: ReplyOrigin::ModelFallback,
        conversation: true,
        gift: false,
        welcome: false,
        follow: false,
        like: false,
        social_members: Vec::new(),
        smart_managed: true,
    };
    inbox.enqueue_smart_review(candidate, now);
    true
}

fn live_inbox_action(
    live: &Live,
    action: LiveInboxAction,
    id: Option<u32>,
    address: Option<&str>,
) -> Result<LiveInboxView, String> {
    // Serialize listening changes with the transition into private rehearsal.
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    // 场控启动音画自动回复前先做五项资源预检；任一不足显式阻断，不进入自动回复。
    if matches!(action, LiveInboxAction::EnableAvatar)
        && let Some(code) = v561_visual_settings::blocker(live)
    {
        return Err(code.to_owned());
    }
    let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    inbox.refresh_stream_generation();
    inbox.load_policy_revisions(live)?;
    let now = std::time::Instant::now();
    match action {
        LiveInboxAction::ConfigureGifts => return Err("GIFT_POLICY_INVALID".into()),
        LiveInboxAction::ConfigureConversation => return Err("CONVERSATION_PREFS_INVALID".into()),
        LiveInboxAction::Start | LiveInboxAction::StartVoice | LiveInboxAction::StartChat | LiveInboxAction::StartMixed => {
            if trial.opened {
                return Err("TRIAL_ACTIVE".into());
            }
            let voice_mode = !matches!(action, LiveInboxAction::Start);
            let mixed = matches!(action, LiveInboxAction::StartMixed);
            let conversation = matches!(action, LiveInboxAction::StartChat | LiveInboxAction::StartMixed);
            if inbox.voice_busy() {
                return Err("LIVE_VOICE_ACTIVE".into());
            }
            if voice_mode {
                if trial
                    .audio
                    .as_ref()
                    .is_some_and(|audio| audio.status().busy)
                {
                    return Err("TRIAL_ACTIVE".into());
                }
                let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
                let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
                if selected
                    .controller
                    .as_ref()
                    .is_some_and(|controller| controller.status().busy)
                {
                    return Err("BUSY".into());
                }
            }
            if !inbox
                .bridge
                .as_ref()
                .is_some_and(v561_danmaku_bridge::Bridge::running)
            {
                inbox.close();
                let address = inbox.bridge_address(live)?;
                inbox.bridge = Some(v561_danmaku_bridge::Bridge::start_with(
                    address,
                    true,
                    bridge_log(live),
                )?);
            }
            if inbox.voice_mode != voice_mode || inbox.conversation != conversation || inbox.mixed != mixed {
                if (inbox.conversation != conversation || inbox.mixed != mixed)
                    && let Some(bridge) = &inbox.bridge
                {
                    bridge.clear_for_mode_change()?;
                }
                inbox.disable_smart_review();
                inbox.disable_auto_gifts();
                inbox.disable_auto_welcome();
                inbox.disable_auto_follow();
                inbox.disable_auto_likes();
                inbox.review = None;
                inbox.cancel_semantic();
                if let Some(ticket) = inbox.active.take() {
                    ticket.revoke();
                }
                inbox.voice = None;
                inbox.voice_mode = voice_mode;
                inbox.conversation = conversation;
                inbox.mixed = mixed;
                inbox.recent_chat.clear();
                inbox.spoken_chat = None;
            }
        }
        LiveInboxAction::ConfigureAddress => {
            if trial.opened || inbox.bridge.as_ref().is_some_and(|bridge| bridge.running()) {
                return Err("BRIDGE_ADDRESS_ACTIVE".into());
            }
            inbox.save_bridge_address(live, address.ok_or("BRIDGE_ADDRESS_INVALID")?)?;
        }
        LiveInboxAction::Stop => inbox.close(),
        LiveInboxAction::Status => {
            inbox.settle_voice();
            inbox.read_gift_policy(live)?;
            inbox.load_conversation_preferences(live)?;
        }
        LiveInboxAction::Tick => {
            inbox.settle_voice();
            let _ = inbox.load_conversation_preferences(live);
        }
        LiveInboxAction::EnableAvatar => {
            if trial.opened || inbox.voice_mode || inbox.voice_busy() || inbox.narration.is_some()
                || inbox.review.is_some() || inbox.semantic.is_some() || inbox.smart_review
            {
                return Err("BUSY".into());
            }
            let output = controller(live)?;
            let binding = AvatarBinding::capture(output.local_playback_round(), &output.status())
                .ok_or("REPLY_NOT_AVAILABLE")?;
            inbox.load_conversation_preferences(live)?;
            let bridge = inbox.bridge.as_ref().filter(|b| b.direct() && b.running())
                .ok_or("BRIDGE_DISABLED")?;
            bridge.clear_for_mode_change()?;
            if let Some(prefs) = &inbox.conversation_preferences {
                bridge.smart_admission(Some(&prefs.blocked_words));
            }
            inbox.avatar_round = Some(binding.round);
            inbox.avatar_binding = Some(binding);
            inbox.conversation = true;
            inbox.mixed = true;
            inbox.smart_review = true;
            inbox.auto_speak = true;
        }
        LiveInboxAction::EnableSmart | LiveInboxAction::EnableAutoSpeak => {
            if trial.opened || !inbox.voice_mode || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running()) {
                return Err("BRIDGE_DISABLED".into());
            }
            if matches!(action, LiveInboxAction::EnableAutoSpeak) {
                if !inbox.smart_review {
                    return Err("BRIDGE_DISABLED".into());
                }
                inbox.director.set_muted(false);
                inbox.director.set_takeover(false);
                inbox.auto_speak = true;
            } else {
                if inbox.semantic.is_some() && !inbox.smart_review {
                    return Err("BUSY".into());
                }
                inbox.director.set_muted(false);
                inbox.director.set_takeover(false);
                inbox.load_conversation_preferences(live)?;
                if let (Some(bridge), Some(prefs)) = (&inbox.bridge, &inbox.conversation_preferences) {
                    if let Some(review) = &inbox.review {
                        bridge.disposition(review.comment_id, "candidate");
                    }
                    bridge.smart_admission(Some(&prefs.blocked_words));
                }
                inbox.smart_review = true;
            }
        }
        LiveInboxAction::DisableSmart => inbox.disable_smart_review(),
        LiveInboxAction::DisableAutoSpeak => {
            // Safety mute and manual takeover outrank every autonomous action.
            inbox.director.set_muted(true);
            inbox.director.set_takeover(true);
            if inbox.avatar_round.is_some() {
                inbox.disable_smart_review();
            }
            inbox.auto_speak = false;
            if inbox.automatic_voice {
                if let Some(voice) = inbox.voice.as_ref().filter(|voice| voice.status().busy) {
                    voice.stop();
                }
                inbox.automatic_voice = false;
            }
        }
        LiveInboxAction::EnableAutoGifts | LiveInboxAction::EnableAutoWelcome
        | LiveInboxAction::EnableAutoFollow | LiveInboxAction::EnableAutoLikes => {
            if trial.opened || !inbox.voice_mode
                || !inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
            {
                return Err("GIFT_AUTO_UNAVAILABLE".into());
            }
            // Settled gifts arrive as `settled=true` events from the danmaku
            // v1 stream (or the nai_v1 HTTP path); raw combo updates never do.
            if matches!(action, LiveInboxAction::EnableAutoGifts)
                && inbox.bridge.as_ref().and_then(|bridge| bridge.caps())
                    .is_some_and(|caps| !caps.gift)
            {
                return Err("GIFT_AUTO_UNAVAILABLE".into());
            }
            inbox.read_gift_policy(live)?;
            match action {
                LiveInboxAction::EnableAutoGifts => inbox.auto_gifts = true,
                LiveInboxAction::EnableAutoWelcome => inbox.auto_welcome = true,
                LiveInboxAction::EnableAutoFollow => inbox.auto_follow = true,
                _ => inbox.auto_like = true,
            }
        }
        LiveInboxAction::DisableAutoGifts => inbox.disable_auto_gifts(),
        LiveInboxAction::DisableAutoWelcome => inbox.disable_auto_welcome(),
        LiveInboxAction::DisableAutoFollow => inbox.disable_auto_follow(),
        LiveInboxAction::DisableAutoLikes => inbox.disable_auto_likes(),
        LiveInboxAction::Preview | LiveInboxAction::PreviewGift | LiveInboxAction::PreviewWelcome
        | LiveInboxAction::PreviewFollow | LiveInboxAction::PreviewLike | LiveInboxAction::Confirm => {
            if trial.opened {
                return Err("TRIAL_ACTIVE".into());
            }
            if !matches!(action, LiveInboxAction::Confirm)
                && (inbox.semantic.is_some() || inbox.smart_inflight.is_some())
            {
                return Err("BUSY".into());
            }
            if matches!(action, LiveInboxAction::PreviewGift | LiveInboxAction::PreviewWelcome
                | LiveInboxAction::PreviewFollow | LiveInboxAction::PreviewLike)
            {
                inbox.read_gift_policy(live)?;
            }
            let id = id.ok_or("BRIDGE_COMMENT_STALE")?;
            review_live_comment(live, &mut inbox, action, id, now, false)?;
        }
    }
    inbox.promote_review(now);
    inbox.bridge_address(live)?;
    live_inbox_view(&inbox, now)
}

fn live_inbox_view(inbox: &LiveInbox, now: std::time::Instant) -> Result<LiveInboxView, String> {
    let active = inbox.bridge.as_ref().filter(|bridge| bridge.running());
    let stream = active.and_then(v561_danmaku_bridge::Bridge::stream_status);
    let room = active.map(v561_danmaku_bridge::Bridge::room).unwrap_or_default();
    let comments = active
        .map(|bridge| bridge.recent(now))
        .transpose()?
        .unwrap_or_default();
    Ok(LiveInboxView {
        narration: inbox.narration.as_ref().map(|narration| NarrationView {
            position: narration.current.map(|index| index + 1),
            total: narration.sentences.len(),
            failure: narration.failure.clone(),
            story: matches!(narration.source, NarrationSource::Story(_)),
            program: match &narration.source {
                NarrationSource::Program(program) => Some(ProgramView {
                    content_id: program.content_id.clone(),
                    round: program.round,
                }),
                _ => None,
            },
        }),
        address: inbox.address.ok_or("BRIDGE_ADDRESS_IO")?.url(),
        listening: active.is_some(),
        direct: active.is_some_and(v561_danmaku_bridge::Bridge::direct),
        stream_connected: stream.is_some_and(|(connected, _, _, _)| connected),
        stream_reconnecting: stream.is_some_and(|(connected, generation, _, _)| !connected && generation > 0),
        last_stream_event_ms: stream.and_then(|(_, _, latest, _)| latest),
        stream_port: stream.and_then(|(_, _, _, port)| port),
        comments,
        review: inbox
            .review
            .as_ref()
            .filter(|candidate| active.is_some() && candidate.event.expires > now)
            .cloned(),
        voice_mode: inbox.voice_mode,
        last_timing: inbox.last_timing,
        avatar_auto: inbox.avatar_round.is_some(),
        voice: inbox.voice.as_ref().map(|voice| voice.status().into()),
        smart_review: inbox.smart_review,
        auto_speak: inbox.auto_speak,
        conversation: inbox.conversation,
        mixed: inbox.mixed,
        queued_reviews: inbox.queued_reviews.len(),
        review_queue_full: !inbox.director.spoken_admission_open(inbox.queued_reviews.len()),
        last_played_sample: inbox.director.last_played_sample(),
        visual_clock: inbox.director.bound_visual(),
        muted: inbox.director.muted(),
        takeover: inbox.director.takeover(),
        conversation_preferences: inbox.conversation_preferences.clone(),
        gift_policy: inbox.gift_policy.clone(),
        auto_gifts: inbox.auto_gifts,
        auto_welcome: inbox.auto_welcome,
        auto_follow: inbox.auto_follow,
        auto_like: inbox.auto_like,
        stream_caps: active.and_then(v561_danmaku_bridge::Bridge::caps),
        stream_stats: active.map(v561_danmaku_bridge::Bridge::stats),
        room_live: room.live,
        room_name: room.name,
        conversation_revision: inbox.policy_revisions.unwrap_or_default().conversation,
        gift_revision: inbox.policy_revisions.unwrap_or_default().gift,
    })
}

fn review_live_comment(
    live: &Live,
    inbox: &mut LiveInbox,
    action: LiveInboxAction,
    id: u32,
    now: std::time::Instant,
    queue_candidate: bool,
) -> Result<(), String> {
    let bridge = inbox
        .bridge
        .as_ref()
        .filter(|bridge| bridge.running())
        .ok_or("BRIDGE_DISABLED")?;
    let selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = selected.as_ref().ok_or("CONFIG_REQUIRED")?;
    let (epoch, request_sequence, round) = if inbox.voice_mode {
        if (!queue_candidate && inbox.voice_busy())
            || selected
                .controller
                .as_ref()
                .is_some_and(|controller| controller.status().busy)
        {
            return Err("BUSY".into());
        }
        (0, 0, 0)
    } else {
        let controller = selected.controller.as_ref().ok_or("REPLY_NOT_AVAILABLE")?;
        let view = controller.status();
        let round = controller.local_playback_round();
        if round == 0 || !faq_playing(&view) {
            return Err("REPLY_NOT_AVAILABLE".into());
        }
        (view.epoch, view.request_sequence, round)
    };
    let memory = confirmed_faq::Memory::default();
    if matches!(action, LiveInboxAction::PreviewGift | LiveInboxAction::PreviewWelcome
        | LiveInboxAction::PreviewFollow | LiveInboxAction::PreviewLike) {
        if !inbox.voice_mode || inbox.review.as_ref().is_some_and(|review| review.event.expires > now) {
            return Err("BUSY".into());
        }
        let event = bridge.list(now)?.into_iter().find(|event| event.id == id)
            .ok_or("BRIDGE_COMMENT_STALE")?;
        let answer = social_group_answer(inbox, id, &[], action, now)?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        inbox.review = Some(LiveReview {
            review_window: None,
            id: inbox.review_sequence, comment_id: id, revision: 0, answer, event,
            round, epoch, request_sequence, voice_only: true, semantic_question: None,
            origin: if matches!(action, LiveInboxAction::PreviewWelcome) { ReplyOrigin::Welcome } else { ReplyOrigin::Thanks },
            conversation: inbox.conversation,
            gift: matches!(action, LiveInboxAction::PreviewGift),
            welcome: matches!(action, LiveInboxAction::PreviewWelcome),
            follow: matches!(action, LiveInboxAction::PreviewFollow),
            like: matches!(action, LiveInboxAction::PreviewLike),
            social_members: Vec::new(), smart_managed: false,
        });
        bridge.disposition(id, "candidate");
        return Ok(());
    }
    if matches!(action, LiveInboxAction::Preview) {
        if !queue_candidate && inbox.review.as_ref().is_some_and(|review| {
            (review.gift || review.welcome || review.follow || review.like || review.smart_managed)
                && review.event.expires > now
        }) {
            return Err("BUSY".into());
        }
        if inbox.conversation && !inbox.mixed {
            return Err("REPLY_NOT_AVAILABLE".into());
        }
        let faq = selected.faq.as_ref().map_err(|error| *error)?;
        let revision = faq.revision.ok_or("FAQ_NO_MATCH")?;
        if !queue_candidate { inbox.review = None; }
        let event = bridge
            .list(now)?
            .into_iter()
            .find(|event| event.id == id && !event.content.is_empty())
            .ok_or("BRIDGE_COMMENT_STALE")?;
        let answer = faq.answer(&event.content, "", &memory)?;
        inbox.review_sequence = inbox.review_sequence.checked_add(1).ok_or("STATE_FAILED")?;
        let candidate = LiveReview {
            review_window: None,
            id: inbox.review_sequence,
            comment_id: event.id,
            revision,
            answer: answer.text,
            event,
            round,
            epoch,
            request_sequence,
            voice_only: inbox.voice_mode,
            semantic_question: None,
            origin: ReplyOrigin::Faq,
            conversation: false,
            gift: false,
            welcome: false,
            follow: false,
            like: false,
            social_members: Vec::new(),
            smart_managed: queue_candidate,
        };
        if queue_candidate {
            inbox.enqueue_smart_review(candidate, now);
        } else {
            inbox.review = Some(candidate);
        }
    } else {
        let candidate = inbox.review.as_ref().ok_or("LIVE_REVIEW_STALE")?;
        if !candidate.matches(id, epoch, request_sequence, round, now)
            || candidate.voice_only != inbox.voice_mode
            || (!inbox.mixed && candidate.conversation != inbox.conversation)
        {
            return Err("LIVE_REVIEW_STALE".into());
        }
        if bridge.direct() && !bridge.list(now)?.iter().any(|event| event.id == candidate.event.id) {
            return Err("LIVE_REVIEW_STALE".into());
        }
        let social_kind = if candidate.gift {
            Some(LiveInboxAction::PreviewGift)
        } else if candidate.welcome {
            Some(LiveInboxAction::PreviewWelcome)
        } else if candidate.follow {
            Some(LiveInboxAction::PreviewFollow)
        } else if candidate.like {
            Some(LiveInboxAction::PreviewLike)
        } else {
            None
        };
        if let Some(kind) = social_kind {
            let expected = social_group_answer(inbox, candidate.event.id, &candidate.social_members, kind, now)?;
            if !inbox.voice_mode || expected != candidate.answer {
                return Err("LIVE_REVIEW_STALE".into());
            }
        } else if !candidate.conversation {
            let faq = selected.faq.as_ref().map_err(|error| *error)?;
            let question = candidate.semantic_question.as_deref().unwrap_or(&candidate.event.content);
            if faq.revision != Some(candidate.revision)
                || faq.answer(question, "", &memory)?.text != candidate.answer
            {
                return Err("LIVE_REVIEW_STALE".into());
            }
        }
        let question = candidate.event.content.clone();
        let answer = candidate.answer.clone();
        let task = if social_kind.is_some() {
            DirectorTask::AutoSocial
        } else {
            DirectorTask::Reply
        };
        if inbox.voice_mode {
            let voice = voice_output(selected)?;
            if candidate.event.expires <= std::time::Instant::now() {
                return Err("LIVE_REVIEW_STALE".into());
            }
            if let Some(kind) = social_kind
                && !candidate.social_members.is_empty()
                && social_group_answer(inbox, candidate.event.id, &candidate.social_members, kind, std::time::Instant::now())? != answer
            {
                return Err("LIVE_REVIEW_STALE".into());
            }
            let has_mainline = inbox.narration.as_ref().is_some_and(|narration| {
                narration.failure.is_none()
                    && inbox.spoken_event.is_none()
                    && !inbox.voice_busy()
            });
            let director = &mut inbox.director;
            let sequence = &mut inbox.director_request;
            let request = director_request(director, sequence, task, has_mainline)?;
            let dispatch = std::time::Instant::now();
            voice.start(answer.clone())?;
            if inbox.director.commit_grant(director_now(), request).is_err() {
                voice.stop();
                return Err("BUSY".into());
            }
            inbox.active_timing = candidate.review_window.map(|window| {
                ReplyTiming::new(candidate.event.id, bridge.received_at(candidate.event.id), window, dispatch)
            });
            inbox.voice = Some(voice);
            inbox.spoken_chat = (candidate.conversation
                && !candidate.gift
                && !candidate.welcome
                && !candidate.follow
                && !candidate.like)
                .then_some(answer);
            inbox.spoken_social_members = candidate.social_members.clone();
            inbox.spoken_event = Some((candidate.event.id, candidate.origin));
            bridge.disposition(candidate.event.id, "speaking");
            for &id in &candidate.social_members {
                bridge.disposition(id, "speaking");
                let _ = bridge.take(id, now);
            }
        } else {
            let controller = selected.controller.as_ref().ok_or("REPLY_NOT_AVAILABLE")?;
            let ticket = nai_workbench_host::v561_live::AutomaticReplyTicket::new(
                candidate.event.expires,
                round,
            );
            if candidate.smart_managed && (inbox.avatar_round != Some(round) || !inbox.auto_speak
                || inbox.avatar_reply.is_some() || !inbox.smart_review)
            {
                return Err("LIVE_REVIEW_STALE".into());
            }
            // 单任务驱动音画：绑定未释放时只接受当前任务的时钟，旧帧/旧时钟直接判过期。
            let clock = VisualClock {
                round: candidate.round,
                epoch: candidate.epoch,
                request_sequence: candidate.request_sequence,
            };
            if inbox.director.bound_visual().is_some() && !inbox.director.accepts_visual(clock) {
                return Err("LIVE_REVIEW_STALE".into());
            }
            if clock.round == 0 {
                return Err("VISUAL_ROUND_INVALID".into());
            }
            let director = &mut inbox.director;
            let sequence = &mut inbox.director_request;
            let request = director_request(director, sequence, task, false)?;
            controller.reviewed_reply(
                question,
                answer.clone(),
                ticket.clone(),
                candidate.request_sequence,
            )?;
            let permit = match inbox.director.commit_grant(director_now(), request) {
                Ok(permit) => permit,
                Err(_) => return Err("BUSY".into()),
            };
            if let Err(error) = inbox.director.bind_visual(permit.id, clock) {
                // 绑定失败视作音画任务异常：立即撤权阻止旧帧继续播放。
                inbox.director.set_muted(true);
                return Err(error.code().into());
            }
            if candidate.smart_managed {
                inbox.avatar_reply = Some(AvatarReply {
                    id: candidate.comment_id,
                    origin: candidate.origin,
                    answer: candidate.conversation.then_some(answer),
                    expires: candidate.event.expires,
                });
                bridge.disposition(candidate.comment_id, "avatar_submitted");
            }
            inbox.active = Some(ticket);
        }
        let event_id = candidate.event.id;
        inbox.review = None;
        // Consume only after the single host action slot accepts submission.
        let _ = bridge.take(event_id, now);
    }
    Ok(())
}

#[cfg(test)]
mod live_inbox_tests {
    use v561_live_director::DirectorPolicy;

    #[test]
    fn avatar_requires_prepared_round_and_binds_review_to_request() {
        let mut view = Event {
            busy: true, epoch: 4, request_sequence: 9,
            code: "PLAYING_PREPARED".into(), ..Default::default()
        };
        assert!(AvatarBinding::capture(3, &view).is_none());
        view.content_prepared = true;
        assert!(AvatarBinding::capture(0, &view).is_none());
        let mut inbox = LiveInbox {
            avatar_round: Some(3),
            avatar_binding: AvatarBinding::capture(3, &view),
            smart_review: true, auto_speak: true, mixed: true, conversation: true,
            ..Default::default()
        };
        let now = std::time::Instant::now();
        inbox.enqueue_smart_review(LiveReview {
            review_window: None,
            id: 1,
            comment_id: 1,
            revision: 1,
            answer: "答复".into(),
            event: v561_danmaku_bridge::Comment::pending(1),
            round: 0,
            epoch: 0,
            request_sequence: 0,
            voice_only: true,
            semantic_question: None,
            origin: ReplyOrigin::Faq,
            conversation: false,
            gift: false,
            welcome: false,
            follow: false,
            like: false,
            social_members: Vec::new(),
            smart_managed: true,
        }, now);
        let review = inbox.review.as_ref().unwrap();
        assert!(!review.voice_only && review.matches(1, 4, 9, 3, now));
        assert!(!review.matches(1, 4, 10, 3, now));
        assert!(!review.matches(1, 4, 9, 5, now));
        inbox.disable_smart_review();
        assert!(inbox.review.is_none() && inbox.avatar_binding.is_none());
        assert!(!inbox.auto_speak && !inbox.voice_mode && !inbox.mixed);
    }

    #[test]
    fn malformed_decisions_never_look_like_human_referrals() {
        for (code, label) in [
            ("CHAT_INVALID_FIELDS", "invalid_fields"),
            ("CHAT_INVALID_JSON", "invalid_json"),
            ("CHAT_INVALID_TEXT", "invalid_text"),
            ("CHAT_INVALID_REFERENCE", "invalid_reference"),
            ("CHAT_EMPTY_CONTENT", "invalid_response"),
            ("REPLY_RULE_BLOCKED", "reply_blocked"),
            ("CHAT_NEEDS_HUMAN", "needs_human"),
            ("FAQ_CLARIFY", "needs_clarification"),
        ] {
            assert_eq!(review_failure_state(code), Some(label));
        }
        assert_eq!(review_failure_state("LIVE_REVIEW_STALE"), None);
    }

    #[test]
    fn review_wait_pumps_before_completion_and_stops_without_extra_dispatch() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let stopped = AtomicBool::new(false);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut calls = 0;
        wait_for_review(&rx, &stopped, || {
            calls += 1;
            if calls == 1 {
                tx.try_send(()).unwrap();
            } else {
                stopped.store(true, Ordering::Release);
            }
        });
        assert_eq!(calls, 2);
        tx.try_send(()).unwrap();
        wait_for_review(&rx, &stopped, || panic!("stopped clock dispatched"));
    }

    #[test]
    fn timing_keeps_child_offsets_unknown_and_queue_separate() {
        use std::time::{Instant, Duration};
        let at = Instant::now();
        let ms = Duration::from_millis;
        let t = ReplyTiming::new(7, Some(at), (at + ms(10), at + ms(110)), at + ms(135));
        assert_eq!((t.pending_ms, t.review_ms, t.queue_ms), (Some(10), 100, 25));
        assert!(t.tts_pcm_ms.is_none() && t.device_ms.is_none() && t.terminal_ms.is_none());
    }

    #[test]
    fn review_spacing_only_accelerates_an_idle_burst() {
        assert_eq!(review_spacing(1, 0, false).as_secs(), 5);
        assert_eq!(review_spacing(2, 0, false).as_secs(), 2);
        assert_eq!(review_spacing(2, 0, true).as_secs(), 5);
        assert_eq!(review_spacing(3, 1, false).as_secs(), 5);
        assert_eq!(review_spacing(3, 2, false).as_secs(), 8);
        assert_eq!(review_spacing(3, 4, true).as_secs(), 8);
    }

    #[test]
    fn voice_results_require_completion_and_preserve_source() {
        use ReplyOrigin::*;
        for (origin, expected) in [
            (Faq, "answered"), (Model, "model_answered"),
            (HumanFallback, "human_fallback"), (ModelFallback, "model_fallback"),
            (Thanks, "thanked"), (Welcome, "welcomed"),
        ] {
            let mut receipt = LiveVoiceView { busy: false, completed: true, code: "COMPLETED".into() };
            assert_eq!(origin.result(&receipt), expected);
            receipt.completed = false;
            assert_eq!(origin.result(&receipt), "playback_failed");
            for code in ["SOFTWARE_STOPPED", "CANCELLED"] {
                receipt.code = code.into();
                assert_eq!(origin.result(&receipt), "playback_stopped");
            }
        }
    }

    use super::*;

    #[test]
    #[ignore = "one real configured LLM call; requires explicit acceptance data root"]
    fn configured_chat_decision_once() {
        let root = std::env::var_os("NAI_CHAT_ACCEPTANCE_ROOT").expect("explicit test root");
        let data = open_data_root(Some(root.into())).unwrap();
        let config = active_text_model(&data).unwrap().expect("configured model");
        let op = nai_runtime_core::foundation::Operation::model_task(15000).unwrap();
        let decision = confirmed_faq::semantic::chat(
            config, "早安，主播".into(), vec![], String::new(), String::new(), None, op,
        ).unwrap();
        assert!(matches!(decision, confirmed_faq::semantic::ChatDecision::Reply { .. }));
    }

    #[test]
    #[ignore = "one real configured LLM call for synthetic mixed-mode routing"]
    fn configured_business_reference_once() {
        let root = std::env::var_os("NAI_CHAT_ACCEPTANCE_ROOT").expect("explicit test root");
        let data = open_data_root(Some(root.into())).unwrap();
        let config = active_text_model(&data).unwrap().expect("configured model");
        let op = nai_runtime_core::foundation::Operation::model_task(15000).unwrap();
        let decision = confirmed_faq::semantic::chat(
            config, "请问订单发出后怎么查看快递进度？".into(), vec![], String::new(), String::new(),
            Some(vec!["如何选择衣服尺码？".into(), "发货后如何查询订单物流？".into()]), op,
        ).unwrap();
        assert!(matches!(decision, confirmed_faq::semantic::ChatDecision::Business { id: Some(1) }));
    }

    #[test]
    fn imports_current_model_files_once_and_prefers_sqlite_after_reopen() {
        let root = tempfile::tempdir().unwrap();
        let data = V561DataRoot::open(root.path()).unwrap();
        let legacy = data.resolve("semantic-model.json").unwrap();
        std::fs::write(&legacy, r#"{"base_url":"http://127.0.0.1:11434/v1","model":"first","api_key_ref":"keyring:nai/test","deadline_ms":15000}"#).unwrap();
        let old = text_model_state(&data).unwrap().unwrap();
        assert_eq!(old["models"]["已保存模型"]["model"], "first");
        let mut next = old.clone();
        next["models"]["已保存模型"]["model"] = "database".into();
        persist_setting_state(&data, V561WorkbenchSetting::TextModels, Some(&old), &next).unwrap();
        let tts = data.resolve("tts-settings.json").unwrap();
        std::fs::write(
            &tts,
            r#"{"endpoint":"http://127.0.0.1:50000/v1","provider":{"audiocpp":{"model":"cosyvoice3","voice":"","language":"chinese"}}}"#,
        )
        .unwrap();
        let tts_initial = speech_model_state(&data).unwrap().unwrap();
        assert_eq!(tts_initial["active"], "audiocpp 默认");
        let reopened = V561DataRoot::open(root.path()).unwrap();
        assert_eq!(text_model_state(&reopened).unwrap().unwrap(), next);
        assert_eq!(speech_model_state(&reopened).unwrap().unwrap(), tts_initial);
        assert!(legacy.is_file() && tts.is_file());
    }

    #[test]
    fn stopped_semantic_review_cannot_overwrite_a_later_operation() {
        use nai_runtime_core::foundation::Operation;
        let previous = Operation::model_task(1000).unwrap();
        let next = Operation::model_task(1000).unwrap();
        let mut inbox = LiveInbox {
            semantic: Some((1, previous.clone())),
            ..Default::default()
        };
        inbox.close();
        assert!(previous.check().is_err());
        inbox.semantic = Some((2, next.clone()));
        assert_eq!(inbox.finish_semantic(1), Err("LIVE_REVIEW_STALE"));
        next.check().unwrap();
        assert_eq!(inbox.finish_semantic(2), Ok(()));
        assert!(inbox.semantic.is_none());
    }

    #[test]
    fn inbox_notification_coalesces_and_recovers_from_send_failure() {
        let clock = InboxClock::default();
        clock.notify(|| false);
        clock.notify(|| true);
        assert!(clock.pending.load(std::sync::atomic::Ordering::Acquire));
        clock.notify(|| panic!("duplicate signal while view suspended"));
        clock.pending.store(false, std::sync::atomic::Ordering::Release);
        clock.notify(|| true);
        assert!(clock.pending.load(std::sync::atomic::Ordering::Acquire));
    }

    #[test]
    fn voice_receipt_requires_complete_positive_device_samples() {
        use nai_contracts::studio_audition::{Event as AudioEvent, Kind as AudioKind};
        let mut event = AudioEvent {
            kind: AudioKind::Completed as i32,
            code: "COMPLETED".into(),
            samples: Some(480),
            played_samples: Some(479),
            ..Default::default()
        };
        assert!(!LiveVoiceView::from(event.clone()).completed);
        event.played_samples = Some(480);
        assert!(LiveVoiceView::from(event.clone()).completed);
        event.busy = true;
        assert!(!LiveVoiceView::from(event).completed);
    }

    #[test]
    fn safety_mute_and_takeover_are_independent_and_revoke_active_permit() {
        use super::*;
        let mut inbox = LiveInbox::default();
        let request = request_director_permit(&mut inbox, DirectorTask::Reply, false).unwrap();
        let permit = inbox.director.commit_grant(director_now(), request).unwrap();
        assert_eq!(
            inbox.director.active_permit().map(|active| active.id),
            Some(permit.id)
        );
        let receipt = inbox.apply_safety(LiveSafetyAction::Mute);
        assert_eq!((receipt.muted, receipt.takeover), (true, false));
        assert!(inbox.director.active_permit().is_none());
        assert!(matches!(
            inbox.director.can_grant(director_now(), request),
            Err(DirectorError::Muted)
        ));
        let receipt = inbox.apply_safety(LiveSafetyAction::Takeover);
        assert_eq!((receipt.muted, receipt.takeover), (true, true));

        let mut takeover = LiveInbox::default();
        let receipt = takeover.apply_safety(LiveSafetyAction::Takeover);
        assert_eq!((receipt.muted, receipt.takeover), (false, true));
        assert_eq!(
            request_director_permit(&mut takeover, DirectorTask::Reply, false),
            Err("BUSY".into())
        );
    }

    #[test]
    fn live_inbox_receives_stops_and_excludes_private_rehearsal() {
        let root = tempfile::tempdir().unwrap();
        let live = Live {
            controller: Mutex::default(),
            runtime: PathBuf::new(),
            data: Ok(V561DataRoot::open(root.path()).unwrap()),
            importing: Arc::default(),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        };
        let idle = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert!(!idle.listening && idle.comments.is_empty());
        assert!(!idle.smart_review && !idle.auto_speak);
        assert!(live_inbox_action(&live, LiveInboxAction::EnableAutoSpeak, None, None).is_err());
        assert_eq!(idle.address, "http://127.0.0.1:8796");
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let configured_url = format!("http://{address}");
        assert!(matches!(
            live_inbox_action(&live, LiveInboxAction::ConfigureAddress, None, Some("http://0.0.0.0:18876")),
            Err(reason) if reason == "BRIDGE_ADDRESS_INVALID"
        ));
        let applied = live_inbox_action(
            &live,
            LiveInboxAction::ConfigureAddress,
            None,
            Some(&configured_url),
        )
        .unwrap();
        assert_eq!(applied.address, configured_url);
        *live.live_inbox.lock().unwrap() = LiveInbox::default();
        let started = live_inbox_action(&live, LiveInboxAction::Start, None, None).unwrap();
        assert_eq!(started.address, configured_url);
        assert!(started.listening);
        assert!(matches!(
            live_inbox_action(&live, LiveInboxAction::ConfigureAddress, None, Some("http://127.0.0.1:18876")),
            Err(reason) if reason == "BRIDGE_ADDRESS_ACTIVE"
        ));
        use std::io::Write;
        let send = |body: &str| {
            let mut client = std::net::TcpStream::connect(address).unwrap();
            client
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            write!(client, "POST /api/danmaku HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut response = String::new();
            client.read_to_string(&mut response).unwrap();
            let (_, json) = response.split_once("\r\n\r\n").unwrap();
            serde_json::from_str::<serde_json::Value>(json).unwrap()
        };
        assert_eq!(
            send(r#"{"platform":"抖音","content":"直播页样例"}"#)["queued"],
            true
        );
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let mut event = serde_json::json!({
            "version": 1, "source": "danmaku", "platform": "抖音", "kind": "join",
            "room": "room1", "generation": 1, "event_id": "entry1", "occurred_at_ms": unix,
            "nick": "示例", "uid": "same-viewer"
        });
        assert_eq!(send(&event.to_string())["queued"], true);
        event["kind"] = "gift".into();
        event["event_id"] = "gift1".into();
        event["gift_item"] = "小心心".into();
        event["gift_num"] = 7.into();
        event["settled"] = true.into();
        assert_eq!(send(&event.to_string())["queued"], true);
        assert_eq!(send(&event.to_string())["reason"], "duplicate");
        event["generation"] = 2.into();
        assert_eq!(send(&event.to_string())["reason"], "scope_mismatch");
        let changed_name = serde_json::json!({
            "platform":"抖音", "content":"之后的互动", "nick":"改名",
            "uid":"same-viewer", "room":"room1", "generation":1
        });
        assert_eq!(send(&changed_name.to_string())["queued"], true);
        let other_user = serde_json::json!({
            "platform":"抖音", "content":"之后的互动", "nick":"改名",
            "uid":"other-viewer", "room":"room1", "generation":1
        });
        assert_eq!(send(&other_user.to_string())["queued"], true);
        let connected = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert!(connected.listening);
        assert_eq!(connected.comments[0].event.content, "直播页样例");
        let rows = serde_json::to_value(&connected.comments).unwrap();
        assert_eq!(rows[1]["kind"], "join");
        assert_eq!(rows[2]["gift_num"], 7);
        assert_eq!(rows[3]["previous_activity"]["joins"], 1);
        assert_eq!(rows[3]["previous_activity"]["gift_units"], 7);
        assert!(rows[3].get("uid").is_none());
        assert!(rows[4].get("previous_activity").is_none());

        {
            let mut inbox = live.live_inbox.lock().unwrap();
            inbox.save_conversation_preferences(&live, ConversationPreferences {
                remember_gifters: true,
                ..ConversationPreferences::default()
            }).unwrap();
            inbox.refresh_gift_memory(&live).unwrap();
            assert!(live.data.as_ref().unwrap().workbench_setting(V561WorkbenchSetting::ViewerGiftMemory).unwrap().is_none());
        }
        event["generation"] = 1.into();
        event["event_id"] = "gift-after-opt-in".into();
        assert_eq!(send(&event.to_string())["queued"], true);
        {
            let mut inbox = live.live_inbox.lock().unwrap();
            inbox.refresh_gift_memory(&live).unwrap();
            let data = V561DataRoot::open(root.path()).unwrap();
            let stored = data.workbench_setting(V561WorkbenchSetting::ViewerGiftMemory).unwrap().unwrap();
            let body = stored.to_string();
            assert!(!body.contains("same-viewer") && !body.contains("小心心") && !body.contains("room1"));
            let memory: v561_viewer_memory::GiftMemory = serde_json::from_value(stored).unwrap();
            let now = v561_viewer_memory::wall_time_ms().unwrap();
            assert!(memory.active(&v561_viewer_memory::viewer_key("room1", "same-viewer"), now));
            assert!(!memory.active(&v561_viewer_memory::viewer_key("room2", "same-viewer"), now));
        }
        let faq_path = root.path().join("confirmed-faq.json");
        fs::write(&faq_path, r#"{"version":1,"revision":1,"entries":[{"question":"直播页样例","answer":"测试答复","confirmed":true},{"question":"之后的互动","answer":"第二条答复","confirmed":true}]}"#).unwrap();
        *live.controller.lock().unwrap() = Some(SelectedSession {
            controller: None,
            profile: PathBuf::new(),
            _profile_files: Vec::new(),
            faq: confirmed_faq::load(&faq_path),
            memory: confirmed_faq::Memory::default(),
        });
        live_inbox_action(&live, LiveInboxAction::StartVoice, None, None).unwrap();
        let gift_id = connected.comments[2].event.id;
        let gift = live_inbox_action(&live, LiveInboxAction::PreviewGift, Some(gift_id), None).unwrap();
        let gift_review = gift.review.unwrap();
        assert!(gift_review.gift);
        assert!(gift_review.answer.contains("小心心"));
        assert!(live_inbox_action(&live, LiveInboxAction::PreviewGift, Some(gift_id), None).is_err());
        let enabled_gifts = live_inbox_action(&live, LiveInboxAction::EnableAutoGifts, None, None).unwrap();
        assert!(enabled_gifts.auto_gifts);
        assert!(!advance_auto_social(&live), "must leave the manual gift candidate untouched");
        let disabled_gifts = live_inbox_action(&live, LiveInboxAction::DisableAutoGifts, None, None).unwrap();
        assert!(!disabled_gifts.auto_gifts && disabled_gifts.review.is_some());
        live.live_inbox.lock().unwrap().review = None;
        let join_id = connected.comments[1].event.id;
        let welcome = live_inbox_action(&live, LiveInboxAction::PreviewWelcome, Some(join_id), None).unwrap();
        assert!(welcome.review.as_ref().is_some_and(|review| review.welcome && review.answer.contains("示例")));
        let enabled_welcome = live_inbox_action(&live, LiveInboxAction::EnableAutoWelcome, None, None).unwrap();
        assert!(enabled_welcome.auto_welcome && !enabled_welcome.auto_gifts);
        assert!(!advance_auto_social(&live));
        live_inbox_action(&live, LiveInboxAction::DisableAutoWelcome, None, None).unwrap();
        let enabled_follow = live_inbox_action(&live, LiveInboxAction::EnableAutoFollow, None, None).unwrap();
        assert!(enabled_follow.auto_follow && !enabled_follow.auto_like);
        let enabled_likes = live_inbox_action(&live, LiveInboxAction::EnableAutoLikes, None, None).unwrap();
        assert!(enabled_likes.auto_like && enabled_likes.auto_follow);
        let disabled_follow = live_inbox_action(&live, LiveInboxAction::DisableAutoFollow, None, None).unwrap();
        assert!(!disabled_follow.auto_follow && disabled_follow.auto_like);
        live_inbox_action(&live, LiveInboxAction::DisableAutoLikes, None, None).unwrap();
        live.live_inbox.lock().unwrap().review = None;
        let enabled = live_inbox_action(&live, LiveInboxAction::EnableSmart, None, None).unwrap();
        assert!(enabled.smart_review && !enabled.auto_speak);
        let snapshot = live_inbox_action(&live, LiveInboxAction::Tick, None, None).unwrap();
        assert!(snapshot.review.is_none(), "snapshot must not run a decision");
        tauri::async_runtime::block_on(advance_inbox(&live));
        let reviewed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert_eq!(reviewed.review.as_ref().unwrap().answer, "测试答复");
        assert_eq!(serde_json::to_value(&reviewed.comments).unwrap()[0]["state"], "candidate");
        assert!(reviewed.voice.is_none());
        assert!(reviewed.review.as_ref().unwrap().review_window.is_some());
        pump_ready_voice(&live);
        {
            let mut inbox = live.live_inbox.lock().unwrap();
            assert!(inbox.review.is_some() && inbox.voice.is_none());
            inbox.auto_speak = true;
            inbox.spoken_event = Some((999, ReplyOrigin::Faq));
            dispatch_review(&live, &mut inbox, std::time::Instant::now());
            assert!(inbox.review.is_some() && inbox.voice.is_none());
            inbox.spoken_event = None;
            inbox.auto_speak = false;
        }
        live.live_inbox.lock().unwrap().last_smart_review = None;
        tauri::async_runtime::block_on(advance_smart_review(&live));
        let reviewed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert_eq!(reviewed.queued_reviews, 1);
        assert_eq!(reviewed.review.as_ref().unwrap().answer, "测试答复");
        assert_eq!(serde_json::to_value(&reviewed.comments).unwrap()[3]["state"], "queued_review");
        live.live_inbox.lock().unwrap().review.as_mut().unwrap().event.expires = std::time::Instant::now();
        let promoted = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert_eq!(promoted.queued_reviews, 0);
        assert_eq!(promoted.review.as_ref().unwrap().answer, "第二条答复");
        let disabled = live_inbox_action(&live, LiveInboxAction::DisableSmart, None, None).unwrap();
        assert!(!disabled.smart_review && !disabled.auto_speak && disabled.review.is_none());
        let event = connected.comments[0].event.clone();
        let now = std::time::Instant::now();
        let candidate = LiveReview {
            review_window: None,
            id: 1,
            comment_id: event.id,
            revision: 1,
            answer: "测试答复".into(),
            event,
            round: 2,
            epoch: 3,
            request_sequence: 4,
            voice_only: false,
            semantic_question: None,
            origin: ReplyOrigin::Faq,
            conversation: false,
            gift: false,
            welcome: false,
            follow: false,
            like: false,
            social_members: Vec::new(),
            smart_managed: false,
        };
        assert!(candidate.matches(1, 3, 4, 2, now));
        assert!(!candidate.matches(2, 3, 4, 2, now));
        assert!(!candidate.matches(1, 4, 4, 2, now));
        assert!(!candidate.matches(1, 3, 5, 2, now));
        assert!(!candidate.matches(1, 3, 4, 3, now));
        assert!(!candidate.matches(1, 3, 4, 2, candidate.event.expires));
        live.live_inbox.lock().unwrap().review = Some(candidate);
        live.live_inbox.lock().unwrap().voice_mode = true;
        assert_eq!(
            live_action(&live, |_| panic!("AV callback must not run")),
            Err("LIVE_VOICE_ACTIVE".into())
        );
        live.controller.lock().unwrap().as_mut().unwrap().faq = Ok(confirmed_faq::ConfirmedFaq::default());
        let chat = live_inbox_action(&live, LiveInboxAction::StartChat, None, None).unwrap();
        assert!(chat.conversation && chat.voice_mode && chat.listening);
        assert!(chat.review.is_none() && chat.comments.is_empty());
        assert!(!chat.smart_review && !chat.auto_speak);
        live.controller.lock().unwrap().as_mut().unwrap().faq = confirmed_faq::load(&faq_path);
        let mixed = live_inbox_action(&live, LiveInboxAction::StartMixed, None, None).unwrap();
        assert!(mixed.mixed && mixed.conversation && mixed.voice_mode && !mixed.auto_speak);
        assert_eq!(send(r#"{"platform":"抖音","content":"直播页样例"}"#)["queued"], true);
        live_inbox_action(&live, LiveInboxAction::EnableSmart, None, None).unwrap();
        tauri::async_runtime::block_on(advance_smart_review(&live));
        let mixed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert!(mixed.review.is_some_and(|candidate| !candidate.conversation && candidate.answer == "测试答复"));
        for index in 0..=DirectorPolicy::DEFAULT.spoken_queue_limit {
            let comment = serde_json::json!({
                "platform": "抖音", "content": "直播页样例", "uid": format!("queue-{index}"),
            });
            assert_eq!(send(&comment.to_string())["queued"], true);
            live.live_inbox.lock().unwrap().last_smart_review = None;
            tauri::async_runtime::block_on(advance_smart_review(&live));
        }
        let full = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert!(full.review_queue_full);
        assert_eq!(full.queued_reviews, DirectorPolicy::DEFAULT.spoken_queue_limit);
        let rows = serde_json::to_value(&full.comments).unwrap();
        assert_eq!(rows.as_array().unwrap().last().unwrap()["state"], "pending");
        live.live_inbox.lock().unwrap().review.as_mut().unwrap().event.expires = std::time::Instant::now();
        let freed = live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap();
        assert!(!freed.review_queue_full);
        assert_eq!(freed.queued_reviews, DirectorPolicy::DEFAULT.spoken_queue_limit - 1);
        assert_eq!(freed.review.unwrap().comment_id, full.comments[1].event.id);
        live.live_inbox.lock().unwrap().last_smart_review = None;
        tauri::async_runtime::block_on(advance_smart_review(&live));
        assert!(live_inbox_action(&live, LiveInboxAction::Status, None, None).unwrap().review_queue_full);
        let stopped = live_inbox_action(&live, LiveInboxAction::Stop, None, None).unwrap();
        assert!(
            !stopped.listening
                && !stopped.voice_mode
                && stopped.comments.is_empty()
                && stopped.review.is_none()
                && stopped.queued_reviews == 0
                && !stopped.review_queue_full
        );
        {
            let mut inbox = live.live_inbox.lock().unwrap();
            inbox.conversation = true;
            inbox.smart_review = true;
            inbox.save_conversation_preferences(&live, ConversationPreferences {
                mode: ConversationMode::Mixed,
                persona: "  简洁友好  ".into(),
                remember_gifters: false,
                ..ConversationPreferences::default()
            }).unwrap();
            assert!(!inbox.smart_review);
            let mut reopened = LiveInbox::default();
            reopened.load_conversation_preferences(&live).unwrap();
            let prefs = reopened.conversation_preferences.unwrap();
            assert!(matches!(prefs.mode, ConversationMode::Mixed));
            assert_eq!(prefs.persona, "简洁友好");
            assert!(inbox.save_conversation_preferences(&live, ConversationPreferences {
                mode: ConversationMode::Business,
                persona: "字".repeat(241),
                remember_gifters: false,
                ..ConversationPreferences::default()
            }).is_err());
            inbox.close();
        }
        live.trial.lock().unwrap().enter().unwrap();
        assert!(matches!(
            live_inbox_action(&live, LiveInboxAction::Start, None, None),
            Err(error) if error == "TRIAL_ACTIVE"
        ));
        assert!(
            !live_inbox_action(&live, LiveInboxAction::Stop, None, None)
                .unwrap()
                .listening
        );
    }

    #[test]
    fn narration_splits_on_sentence_marks_and_merges_beyond_limit() {
        assert!(split_narration("  \n ").is_empty());
        assert_eq!(split_narration("只有一句"), vec!["只有一句".to_owned()]);
        assert_eq!(
            split_narration("第一句。第二句！第三句?\n\n第四句；"),
            vec![
                "第一句。".to_owned(),
                "第二句！".to_owned(),
                "第三句?".to_owned(),
                "第四句；".to_owned()
            ]
        );
        let long = "句。".repeat(NARRATION_SENTENCE_LIMIT + 2);
        let split = split_narration(&long);
        assert_eq!(split.len(), NARRATION_SENTENCE_LIMIT);
        assert_eq!(split.last().unwrap().chars().count(), 3 * 2);
    }

    #[test]
    fn narration_waits_for_replies_audit_and_device() {
        let mut inbox = LiveInbox::default();
        assert!(!narration_ready(&inbox, false));
        inbox.narration = Some(Narration {
            sentences: vec!["一句。".into()],
            next: 0,
            current: None,
            failure: None,
            source: NarrationSource::Plain,
        });
        assert!(narration_ready(&inbox, false));
        assert!(!narration_ready(&inbox, true));
        inbox.narration.as_mut().unwrap().failure = Some("TTS_FAILED".into());
        assert!(!narration_ready(&inbox, false));
        inbox.narration.as_mut().unwrap().failure = None;
        inbox.smart_inflight = Some(1);
        assert!(!narration_ready(&inbox, false));
        inbox.smart_inflight = None;
        inbox.queued_reviews.push_back(LiveReview {
            review_window: None,
            id: 1,
            comment_id: 1,
            revision: 1,
            answer: "答复".into(),
            event: v561_danmaku_bridge::Comment::pending(1),
            round: 0,
            epoch: 0,
            request_sequence: 0,
            voice_only: true,
            semantic_question: None,
            origin: ReplyOrigin::Faq,
            conversation: false,
            gift: false,
            welcome: false,
            follow: false,
            like: false,
            social_members: Vec::new(),
            smart_managed: true,
        });
        // A queued review no longer starves the mainline indefinitely; bounded
        // interaction protection is arbitrated by LiveDirector instead.
        assert!(narration_ready(&inbox, false));
    }

    #[test]
    fn begin_audio_validates_text_and_excludes_busy_sessions() {
        let root = tempfile::tempdir().unwrap();
        let live = Live {
            controller: Mutex::default(),
            runtime: PathBuf::new(),
            data: Ok(V561DataRoot::open(root.path()).unwrap()),
            importing: Arc::default(),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        };
        assert_eq!(begin_audio_live(&live, "  ".into()), Err("TEXT_INVALID".into()));
        let oversized = "字".repeat(1025);
        assert_eq!(begin_audio_live(&live, oversized), Err("TEXT_INVALID".into()));
        assert_eq!(
            begin_audio_live(&live, "大家好。".into()),
            Err("CONFIG_REQUIRED".into())
        );
        live.live_inbox.lock().unwrap().narration = Some(Narration {
            sentences: vec!["一句。".into()],
            next: 0,
            current: None,
            failure: None,
            source: NarrationSource::Plain,
        });
        assert_eq!(
            begin_audio_live(&live, "大家好。".into()),
            Err("LIVE_VOICE_ACTIVE".into())
        );
        assert_eq!(
            live_action(&live, |_| panic!("AV callback must not run")),
            Err("LIVE_VOICE_ACTIVE".into())
        );
        live.trial.lock().unwrap().enter().unwrap();
        live.live_inbox.lock().unwrap().narration = None;
        assert_eq!(
            begin_audio_live(&live, "大家好。".into()),
            Err("TRIAL_ACTIVE".into())
        );
        assert_eq!(
            begin_program_live(&live),
            Err("NARRATIVE_REFERENCE_UNAVAILABLE".into())
        );
    }

    #[test]
    fn conversation_defaults_are_mixed_and_auto_fallback() {
        let prefs = ConversationPreferences::default();
        assert!(matches!(prefs.mode, ConversationMode::Mixed));
        assert!(prefs.speak_refusal, "LLM failures must speak a fallback by default");
        let legacy: ConversationPreferences = serde_json::from_str("{}").unwrap();
        assert!(matches!(legacy.mode, ConversationMode::Mixed));
        assert!(legacy.speak_refusal);
    }

    #[test]
    fn llm_failure_stages_refusal_candidate_instead_of_needs_human() {
        let bridge = v561_danmaku_bridge::Bridge::test_bridge(vec![
            v561_danmaku_bridge::Comment::pending(9),
        ]);
        let mut inbox = LiveInbox {
            bridge: Some(bridge),
            conversation_preferences: Some(ConversationPreferences::default()),
            ..Default::default()
        };
        assert!(stage_llm_fallback(&mut inbox, 9, std::time::Instant::now()));
        let review = inbox.review.expect("fallback staged");
        assert_eq!(review.origin, ReplyOrigin::ModelFallback);
        assert_eq!(review.comment_id, 9);
        assert!(review.conversation && review.smart_managed);
        assert_eq!(review.answer, DEFAULT_REFUSAL);
        assert!(inbox.bridge.as_ref().is_some_and(|bridge| bridge.running()));
    }

    #[test]
    fn reply_rules_validate_bounds_and_guard_output() {
        let prefs = ConversationPreferences::default();
        assert!(prefs.reply_permitted(&"字".repeat(96)));
        assert!(prefs.reply_permitted("正常回复"));
        assert_eq!(prefs.refusal_text(), DEFAULT_REFUSAL);

        let limited = ConversationPreferences {
            max_reply_chars: Some(16),
            ..Default::default()
        }
        .normalize()
        .unwrap();
        assert!(limited.reply_permitted(&"字".repeat(16)));
        assert!(!limited.reply_permitted(&"字".repeat(17)));

        let blocked = ConversationPreferences {
            blocked_words: vec![" 加微信 ".into(), "加微信".into(), "刷单".into()],
            ..Default::default()
        }
        .normalize()
        .unwrap();
        assert_eq!(blocked.blocked_words, vec!["加微信".to_owned(), "刷单".to_owned()]);
        assert!(!blocked.reply_permitted("请加微信有优惠"));
        assert!(blocked.blocks("私聊加微信"));
        assert!(!blocked.blocks("正常使用"));

        assert!(ConversationPreferences { max_reply_chars: Some(97), ..Default::default() }.normalize().is_err());
        assert!(ConversationPreferences { max_reply_chars: Some(15), ..Default::default() }.normalize().is_err());
        assert!(ConversationPreferences { rules: "字".repeat(481), ..Default::default() }.normalize().is_err());
        assert!(ConversationPreferences { refusal: "字".repeat(97), ..Default::default() }.normalize().is_err());
        assert!(ConversationPreferences {
            blocked_words: vec!["词".repeat(33)],
            ..Default::default()
        }.normalize().is_err());
        let custom = ConversationPreferences {
            refusal: "稍后请主播解答。".into(),
            speak_refusal: true,
            ..Default::default()
        }
        .normalize()
        .unwrap();
        assert_eq!(custom.refusal_text(), "稍后请主播解答。");
    }

    #[test]
    fn policy_revisions_reject_stale_writes_and_persist() {
        let root = tempfile::tempdir().unwrap();
        let live = Live {
            controller: Mutex::default(),
            runtime: PathBuf::new(),
            data: Ok(V561DataRoot::open(root.path()).unwrap()),
            importing: Arc::default(),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        };
        let mut inbox = LiveInbox::default();
        inbox.bridge_address(&live).unwrap();
        inbox.load_policy_revisions(&live).unwrap();
        let view = live_inbox_view(&inbox, std::time::Instant::now()).unwrap();
        assert_eq!((view.conversation_revision, view.gift_revision), (0, 0));

        // Every save must name the revision its draft was based on.
        assert_eq!(
            inbox.apply_conversation_preferences(&live, ConversationPreferences::default(), None),
            Err("POLICY_REVISION_REQUIRED".into())
        );
        let first = ConversationPreferences {
            mode: ConversationMode::Business,
            ..ConversationPreferences::default()
        };
        assert_eq!(
            inbox.apply_conversation_preferences(&live, first.clone(), Some(0)),
            Ok(1)
        );
        // Saving an identical policy is idempotent and keeps the revision.
        assert_eq!(
            inbox.apply_conversation_preferences(&live, first.clone(), Some(1)),
            Ok(1)
        );
        // A stale draft is refused and cannot overwrite the newer value.
        let second = ConversationPreferences {
            mode: ConversationMode::Chat,
            ..ConversationPreferences::default()
        };
        assert_eq!(
            inbox.apply_conversation_preferences(&live, second.clone(), Some(0)),
            Err("POLICY_REVISION_STALE".into())
        );
        let stored = V561DataRoot::open(root.path())
            .unwrap()
            .workbench_setting(V561WorkbenchSetting::ConversationPreferences)
            .unwrap()
            .unwrap();
        let stored: ConversationPreferences = serde_json::from_value(stored).unwrap();
        assert!(matches!(stored.mode, ConversationMode::Business));
        assert_eq!(
            inbox.apply_conversation_preferences(&live, second, Some(1)),
            Ok(2)
        );

        // The gift policy has its own revision so editing one form never
        // invalidates a draft of the other.
        let policy = v561_gift_thanks::Policy::default();
        assert_eq!(
            inbox.apply_gift_policy(&live, policy.clone(), None),
            Err("POLICY_REVISION_REQUIRED".into())
        );
        assert_eq!(inbox.apply_gift_policy(&live, policy.clone(), Some(0)), Ok(0));
        let changed: v561_gift_thanks::Policy = serde_json::from_value(serde_json::json!({
            "priority_gifts": [],
            "ordinary": "谢谢{昵称}送来的{礼物}！！",
            "priority": "{昵称}，谢谢你送来的{礼物}，这份支持我收到了！"
        }))
        .unwrap();
        assert_eq!(inbox.apply_gift_policy(&live, changed.clone(), Some(0)), Ok(1));
        assert_eq!(inbox.apply_gift_policy(&live, changed.clone(), Some(1)), Ok(1));
        assert_eq!(
            inbox.apply_gift_policy(&live, changed.clone(), Some(0)),
            Err("POLICY_REVISION_STALE".into())
        );
        assert_eq!(inbox.apply_gift_policy(&live, policy.clone(), Some(1)), Ok(2));
        assert_eq!(
            inbox.load_policy_revisions(&live).unwrap(),
            PolicyRevisions { conversation: 2, gift: 2 }
        );

        // A reopened inbox reads the persisted revisions back from the data root.
        let mut reopened = LiveInbox::default();
        assert!(reopened.policy_revisions.is_none());
        assert_eq!(
            reopened.load_policy_revisions(&live).unwrap(),
            PolicyRevisions { conversation: 2, gift: 2 }
        );
        reopened.bridge_address(&live).unwrap();
        let view = live_inbox_view(&reopened, std::time::Instant::now()).unwrap();
        assert_eq!((view.conversation_revision, view.gift_revision), (2, 2));
    }

    #[test]
    fn policy_revision_mode_applies_to_next_decision_without_interrupting_in_flight() {
        let root = tempfile::tempdir().unwrap();
        let live = Live {
            controller: Mutex::default(),
            runtime: PathBuf::new(),
            data: Ok(V561DataRoot::open(root.path()).unwrap()),
            importing: Arc::default(),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        };
        let mut inbox = LiveInbox::default();
        inbox.bridge_address(&live).unwrap();
        inbox.load_conversation_preferences(&live).unwrap();
        inbox.load_policy_revisions(&live).unwrap();
        assert_eq!(
            inbox.conversation_preferences.as_ref().unwrap().mode,
            ConversationMode::Mixed
        );

        // Apply Business before any session runs: there is no routing to change yet.
        let mut applied = inbox.conversation_preferences.clone().unwrap();
        applied.mode = ConversationMode::Business;
        assert_eq!(
            inbox.apply_conversation_preferences(&live, applied.clone(), Some(0)),
            Ok(1)
        );
        assert!(!inbox.conversation && !inbox.mixed);

        // Avatar mode binds its own mixed routing; a saved mode revision must not
        // rewrite that binding.
        inbox.conversation = true;
        inbox.mixed = true;
        inbox.smart_review = true;
        inbox.auto_speak = true;
        let mut chat = applied.clone();
        chat.mode = ConversationMode::Chat;
        assert_eq!(
            inbox.apply_conversation_preferences(&live, chat.clone(), Some(1)),
            Ok(2)
        );
        assert!(inbox.conversation && inbox.mixed);
        assert!(inbox.smart_review && inbox.auto_speak);

        // A live voice session in Chat mode with playback and candidates in flight.
        let candidate = |id: u32, smart_managed: bool, gift: bool| LiveReview {
            review_window: None,
            id,
            comment_id: id,
            revision: 0,
            answer: "测试答复".into(),
            event: v561_danmaku_bridge::Comment::pending(id),
            round: 0,
            epoch: 0,
            request_sequence: 0,
            voice_only: true,
            semantic_question: None,
            origin: ReplyOrigin::Faq,
            conversation: false,
            gift,
            welcome: false,
            follow: false,
            like: false,
            social_members: Vec::new(),
            smart_managed,
        };
        let now = std::time::Instant::now();
        inbox.voice_mode = true;
        inbox.conversation = true;
        inbox.mixed = false;
        inbox.auto_gifts = true;
        inbox.automatic_gift_in_flight = true;
        inbox.automatic_voice = true;
        inbox.spoken_event = Some((7, ReplyOrigin::Faq));
        inbox.recent_chat.push_back("上一轮回答".to_owned());
        inbox.narration = Some(Narration {
            sentences: vec!["讲稿".into()],
            next: 0,
            current: None,
            failure: None,
            source: NarrationSource::Plain,
        });
        inbox.enqueue_smart_review(candidate(11, true, false), now);
        inbox.enqueue_smart_review(candidate(12, true, false), now);
        assert_eq!(inbox.review.as_ref().map(|review| review.id), Some(11));
        assert_eq!(inbox.queued_reviews.len(), 1);
        let request = request_director_permit(&mut inbox, DirectorTask::Reply, true).unwrap();
        let permit = inbox.director.commit_grant(director_now(), request).unwrap();
        let epoch = inbox.director.epoch();

        // Switching to Business is applied to the routing flags for the next
        // judgement; in-flight playback, judged candidates and runtime switches
        // stay exactly as they were.
        let mut business = chat.clone();
        business.mode = ConversationMode::Business;
        assert_eq!(
            inbox.apply_conversation_preferences(&live, business.clone(), Some(2)),
            Ok(3)
        );
        assert!(!inbox.conversation && !inbox.mixed);
        assert!(inbox.voice_mode && inbox.smart_review && inbox.auto_speak);
        assert!(inbox.auto_gifts && inbox.automatic_voice && inbox.automatic_gift_in_flight);
        assert_eq!(inbox.spoken_event, Some((7, ReplyOrigin::Faq)));
        assert_eq!(inbox.review.as_ref().map(|review| review.id), Some(11));
        assert_eq!(inbox.queued_reviews.len(), 1);
        assert_eq!(inbox.recent_chat.len(), 1);
        assert!(inbox.narration.is_some());
        assert_eq!(inbox.director.epoch(), epoch);
        assert_eq!(inbox.director.active_permit().map(|active| active.id), Some(permit.id));

        // A stale draft cannot switch routing or overwrite the persisted mode.
        let mut mixed = business.clone();
        mixed.mode = ConversationMode::Mixed;
        assert_eq!(
            inbox.apply_conversation_preferences(&live, mixed.clone(), Some(2)),
            Err("POLICY_REVISION_STALE".into())
        );
        assert!(!inbox.conversation && !inbox.mixed);
        assert_eq!(
            inbox.load_policy_revisions(&live).unwrap(),
            PolicyRevisions { conversation: 3, gift: 0 }
        );
        let stored = V561DataRoot::open(root.path())
            .unwrap()
            .workbench_setting(V561WorkbenchSetting::ConversationPreferences)
            .unwrap()
            .unwrap();
        let stored: ConversationPreferences = serde_json::from_value(stored).unwrap();
        assert_eq!(stored.mode, ConversationMode::Business);

        // Applying Mixed on the current revision switches routing again without
        // touching the director permit or the in-flight state.
        assert_eq!(
            inbox.apply_conversation_preferences(&live, mixed.clone(), Some(3)),
            Ok(4)
        );
        assert!(inbox.conversation && inbox.mixed);
        assert_eq!(inbox.spoken_event, Some((7, ReplyOrigin::Faq)));
        assert!(inbox.smart_review && inbox.auto_speak && inbox.automatic_voice);
        assert_eq!(inbox.review.as_ref().map(|review| review.id), Some(11));
        assert_eq!(inbox.queued_reviews.len(), 1);
        assert_eq!(inbox.director.epoch(), epoch);
        assert_eq!(inbox.director.active_permit().map(|active| active.id), Some(permit.id));

        // A gift revision clears a pending social preview (stale wording) but
        // never interrupts in-flight playback or the conversation routing.
        inbox.review = Some(candidate(21, false, true));
        let policy = v561_gift_thanks::Policy::default();
        assert_eq!(inbox.apply_gift_policy(&live, policy.clone(), Some(0)), Ok(0));
        let changed: v561_gift_thanks::Policy = serde_json::from_value(serde_json::json!({
            "priority_gifts": [],
            "ordinary": "谢谢{昵称}送来的{礼物}！！",
            "priority": "{昵称}，谢谢你送来的{礼物}，这份支持我收到了！"
        }))
        .unwrap();
        assert_eq!(inbox.apply_gift_policy(&live, changed.clone(), Some(0)), Ok(1));
        assert!(inbox.review.is_none(), "pending social preview must be cleared");
        assert!(inbox.smart_review && inbox.auto_speak && inbox.automatic_voice);
        assert!(inbox.automatic_gift_in_flight && inbox.auto_gifts);
        assert_eq!(inbox.spoken_event, Some((7, ReplyOrigin::Faq)));
        assert!(inbox.conversation && inbox.mixed);
        assert_eq!(inbox.director.epoch(), epoch);
        assert_eq!(inbox.director.active_permit().map(|active| active.id), Some(permit.id));
        assert_eq!(
            inbox.load_policy_revisions(&live).unwrap(),
            PolicyRevisions { conversation: 4, gift: 1 }
        );

        // Changing the host style keeps the documented behavior (pauses smart
        // processing, clears recent chat and smart candidates) and keeps the
        // applied routing mode.
        inbox.review = Some(candidate(31, true, false));
        inbox.queued_reviews.push_back(candidate(32, true, false));
        let mut style = mixed.clone();
        style.persona = "更活泼".into();
        assert_eq!(
            inbox.apply_conversation_preferences(&live, style.clone(), Some(4)),
            Ok(5)
        );
        assert!(!inbox.smart_review && !inbox.auto_speak);
        assert!(!inbox.automatic_voice);
        assert!(inbox.recent_chat.is_empty());
        assert!(inbox.review.is_none() && inbox.queued_reviews.is_empty());
        assert!(inbox.conversation && inbox.mixed);
        assert_eq!(
            inbox.load_policy_revisions(&live).unwrap(),
            PolicyRevisions { conversation: 5, gift: 1 }
        );

        let mut reopened = LiveInbox::default();
        assert_eq!(
            reopened.load_policy_revisions(&live).unwrap(),
            PolicyRevisions { conversation: 5, gift: 1 }
        );
        reopened.load_conversation_preferences(&live).unwrap();
        let prefs = reopened.conversation_preferences.unwrap();
        assert_eq!(prefs.mode, ConversationMode::Mixed);
        assert_eq!(prefs.persona, "更活泼");
    }
}

fn begin_audio_live(live: &Live, text: String) -> Result<(), String> {
    if text.trim().is_empty() || text.chars().count() > 1024 || text.len() > 4096 {
        return Err("TEXT_INVALID".into());
    }
    let sentences = split_narration(&text);
    if sentences.is_empty() {
        return Err("TEXT_INVALID".into());
    }
    begin_narration(live, sentences, NarrationSource::Plain, None)
}

fn begin_program_live(live: &Live) -> Result<(), String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let candidate = next_program_candidate(data)?;
    let cursor = ProgramCursor {
        content_id: candidate.content_id.clone(),
        round: candidate.round,
    };
    begin_narration(
        live,
        candidate.sentences.clone(),
        NarrationSource::Program(cursor),
        Some(candidate),
    )
}

/// 故事段复用讲稿播报槽与 `LiveDirector` 单一许可，与主线内容互斥。
fn begin_story_live(live: &Live, prefetch: StoryPrefetch) -> Result<(), String> {
    if prefetch.sentences.is_empty() {
        return Err("STORY_POSITION_INVALID".into());
    }
    let cursor = StoryCursor {
        branch_id: prefetch.branch_id,
        version: prefetch.version,
        paragraph_index: prefetch.paragraph_index,
        sentence_index: 0,
    };
    begin_narration(
        live,
        prefetch.sentences,
        NarrationSource::Story(cursor),
        None,
    )
}

/// 讲稿槽可启动判据：试音未进行、无在途讲稿/回复、设备不忙且 TTS 配置可用。
fn narration_available(live: &Live) -> Result<(), String> {
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    if trial.opened
        || trial
            .audio
            .as_ref()
            .is_some_and(|audio| audio.status().busy)
    {
        return Err("TRIAL_ACTIVE".into());
    }
    let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    if inbox.voice_mode || inbox.voice_busy() || inbox.narration.is_some() {
        return Err("LIVE_VOICE_ACTIVE".into());
    }
    drop(inbox);
    let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
    if selected
        .controller
        .as_ref()
        .is_some_and(|controller| controller.status().busy)
    {
        return Err("BUSY".into());
    }
    // Fail fast on configuration-level errors; TTS service reachability
    // is exercised by the first narration sentence and reported honestly.
    voice_output(selected)?;
    Ok(())
}

fn begin_narration(
    live: &Live,
    sentences: Vec<String>,
    source: NarrationSource,
    candidate: Option<v561_narrative_library::Candidate>,
) -> Result<(), String> {
    narration_available(live)?;
    let mode = {
        let _trial = live.trial.try_lock().map_err(|_| "BUSY")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        if inbox.voice_mode || inbox.voice_busy() || inbox.narration.is_some() {
            return Err("LIVE_VOICE_ACTIVE".into());
        }
        let _ = inbox.load_conversation_preferences(live);
        inbox
            .conversation_preferences
            .as_ref()
            .map(|prefs| prefs.mode)
            .unwrap_or_default()
    };
    // Danmaku bridge and voice interaction are best-effort: narration must
    // still run when the bridge is not configured, with listening state
    // reported honestly by the inbox view. Start the inbox before installing
    // the narration: on a fresh session with no running bridge, StartVoice
    // closes and restarts the inbox, which otherwise clears the pending
    // narration and candidate (observed on the real host with real TTS).
    let start = match mode {
        ConversationMode::Business => LiveInboxAction::StartVoice,
        ConversationMode::Chat => LiveInboxAction::StartChat,
        ConversationMode::Mixed => LiveInboxAction::StartMixed,
    };
    if live_inbox_action(live, start, None, None).is_ok() {
        let _ = live_inbox_action(live, LiveInboxAction::EnableSmart, None, None);
        let _ = live_inbox_action(live, LiveInboxAction::EnableAutoSpeak, None, None);
    }
    {
        let _trial = live.trial.try_lock().map_err(|_| "BUSY")?;
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        if inbox.voice_busy() || inbox.narration.is_some() {
            return Err("LIVE_VOICE_ACTIVE".into());
        }
        inbox.narration = Some(Narration {
            sentences,
            next: 0,
            current: None,
            failure: None,
            source,
        });
        inbox.program_receipt = None;
        inbox.story_receipt = None;
        inbox.pending_candidate = candidate;
    }
    advance_narration(live)
}

#[tauri::command]
fn v561_live_begin_audio(text: String, live: tauri::State<Live>) -> Result<(), String> {
    begin_audio_live(&live, text)
}

#[tauri::command]
fn v561_live_begin_library(live: tauri::State<Live>) -> Result<(), String> {
    begin_program_live(&live)
}

#[tauri::command]
fn v561_narrative_library(
    request: LibraryRequest,
    live: tauri::State<Live>,
) -> Result<CatalogView, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut library = narrative_library(data)?;
    let view = match request {
        LibraryRequest::List => library.catalog(now),
        LibraryRequest::SetConfig { config } => library.set_config(config)?,
        LibraryRequest::AddReference {
            path,
            authorized_until_ms,
        } => library.add_reference(path, authorized_until_ms, now)?,
        LibraryRequest::RemoveReference { path } => library.remove_reference(&path, now)?,
        LibraryRequest::RelocateReference { from, to } => {
            library.relocate_reference(&from, to, now)?
        }
        LibraryRequest::Refresh => library.refresh(now)?,
        LibraryRequest::Rollback => library.rollback()?,
        LibraryRequest::ClearUnknown => library.clear_unknown()?,
    };
    Ok(view)
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
enum StoryRequest {
    Status,
    SetConfig { config: StoryConfig },
    StartTopic { topic: String },
    ProposePrompt { prompt: String },
    BeginVoteRound { closes_at_ms: u64 },
    CastVote { platform: String, room: String, uid: String, branch_id: String },
    ResolveVote,
    RevokeBranch { branch_id: String },
    RevokeActive,
    GenerateParagraph,
    PreparePrefetch,
    TakePrefetch {
        branch_id: String,
        version: u64,
        #[serde(default)]
        prefetch_epoch: Option<u64>,
    },
    PlayParagraph {
        branch_id: String,
        version: u64,
    },
    CommitPlayed {
        branch_id: String,
        version: u64,
        paragraph_index: usize,
        sentence_index: usize,
    },
    Fallback { reason: String, has_authorized_fallback: bool },
    Rollback,
}

#[derive(serde::Serialize)]
struct StoryResponse {
    view: serde_json::Value,
    outcome: Option<String>,
    sentences: Option<Vec<String>>,
    generator_ready: bool,
    permit_open: bool,
}

#[tauri::command]
fn v561_story_skill(
    request: StoryRequest,
    live: tauri::State<Live>,
) -> Result<StoryResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut story = story_skill(data)?;
    let mut outcome = None;
    let mut sentences = None;
    match request {
        StoryRequest::Status => {}
        StoryRequest::SetConfig { config } => {
            story.set_config(config)?;
        }
        StoryRequest::StartTopic { topic } => {
            story.start_topic(&topic, now)?;
        }
        StoryRequest::ProposePrompt { prompt } => {
            story.propose_prompt(&prompt, now)?;
        }
        StoryRequest::BeginVoteRound { closes_at_ms } => {
            story.begin_vote_round(closes_at_ms, now)?;
        }
        StoryRequest::CastVote {
            platform,
            room,
            uid,
            branch_id,
        } => {
            story.cast_vote(&platform, &room, &uid, &branch_id, now)?;
        }
        StoryRequest::ResolveVote => {
            outcome = Some(match story.resolve_vote(now)? {
                VoteOutcome::Adopted { branch_id } => format!("adopted:{branch_id}"),
                VoteOutcome::Kept { reason } => format!("kept:{reason}"),
            });
        }
        StoryRequest::RevokeBranch { branch_id } => {
            story.revoke_branch(&branch_id, now)?;
        }
        StoryRequest::RevokeActive => {
            story.revoke_active(now)?;
        }
        StoryRequest::GenerateParagraph => {
            sentences = Some(story.generate_paragraph(now)?.sentences);
        }
        StoryRequest::PreparePrefetch => {
            story.prepare_prefetch()?;
        }
        StoryRequest::TakePrefetch {
            branch_id,
            version,
            prefetch_epoch,
        } => {
            if let Some(epoch) = prefetch_epoch {
                let memory = seven_domain_memory(data)?;
                if !memory.prefetch_valid(epoch) {
                    return Err("MEMORY_PREFETCH_INVALID".to_owned());
                }
            }
            sentences = story.take_prefetch(&branch_id, version)?.map(|p| p.sentences);
        }
        StoryRequest::PlayParagraph { branch_id, version } => {
            narration_available(&live)?;
            let prefetch = story
                .take_prefetch(&branch_id, version)?
                .ok_or_else(|| "STORY_STALE_BRANCH".to_owned())?;
            begin_story_live(&live, prefetch)?;
        }
        StoryRequest::CommitPlayed {
            branch_id,
            version,
            paragraph_index,
            sentence_index,
        } => {
            story.commit_played(&branch_id, version, paragraph_index, sentence_index, now)?;
        }
        StoryRequest::Fallback {
            reason,
            has_authorized_fallback,
        } => {
            outcome = Some(
                match story.fallback_on_failure(&reason, has_authorized_fallback)? {
                    FallbackDecision::UseAuthorizedFallback => "authorized_fallback".to_owned(),
                    FallbackDecision::EndGracefully => "end_gracefully".to_owned(),
                },
            );
        }
        StoryRequest::Rollback => {
            story.rollback()?;
        }
    }
    let view = serde_json::to_value(story.view()).map_err(|_| "STORY_IO")?;
    let generator_ready = active_text_model(data).is_ok_and(|config| config.is_some());
    let permit_open = live
        .live_inbox
        .lock()
        .map(|inbox| {
            let now = director_now();
            let probe = DirectorRequest {
                request_id: 0,
                epoch: inbox.director.epoch(),
                task: DirectorTask::Narration,
                has_mainline: true,
                deadline: now + std::time::Duration::from_secs(30),
            };
            inbox.director.can_grant(now, probe).is_ok()
        })
        .unwrap_or(false);
    Ok(StoryResponse {
        view,
        outcome,
        sentences,
        generator_ready,
        permit_open,
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
enum MemoryRequest {
    Status,
    CheckPrefetch {
        epoch: u64,
    },
    Query {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        scope: MemoryScope,
    },
    Summary {
        scope: MemoryScope,
    },
    Remember {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        logical_key: String,
        source: String,
        scope: MemoryScope,
        content: String,
        expires_at_ms: Option<u64>,
    },
    Correct {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        logical_key: String,
        source: String,
        scope: MemoryScope,
        content: String,
        expires_at_ms: Option<u64>,
    },
    Forget {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        logical_key: String,
    },
    TemporaryContext {
        platform: String,
        room: String,
        source: String,
        content: String,
        ttl_ms: u64,
    },
    PurgeExpired,
    RecordPlayedFact {
        program_id: String,
        branch_id: String,
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        source: String,
        version: u64,
        content: String,
    },
    CommitResume {
        program_id: String,
        branch_id: String,
        version: u64,
        sample_offset: u64,
        sentence_index: usize,
        playback_state: String,
        source: String,
    },
    Rollback,
}

#[derive(serde::Serialize)]
struct MemoryResponse {
    view: serde_json::Value,
    prefetch_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    matches: Option<serde_json::Value>,
}

#[tauri::command]
fn v561_memory(request: MemoryRequest, live: tauri::State<Live>) -> Result<MemoryResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut memory = seven_domain_memory(data)?;
    let mut prefetch_valid = true;
    let mut matches = None;
    match request {
        MemoryRequest::Status => {}
        MemoryRequest::CheckPrefetch { epoch } => {
            prefetch_valid = memory.prefetch_valid(epoch);
        }
        MemoryRequest::Query {
            domain,
            platform,
            room,
            uid,
            scope,
        } => {
            let subject = MemorySubject {
                platform,
                room,
                uid,
            };
            matches = Some(
                serde_json::to_value(memory.query(domain, &subject, scope, now))
                    .map_err(|_| "MEMORY_IO")?,
            );
        }
        MemoryRequest::Summary { scope } => {
            matches =
                Some(serde_json::to_value(memory.summary(scope, now)).map_err(|_| "MEMORY_IO")?);
        }
        MemoryRequest::Remember {
            domain,
            platform,
            room,
            uid,
            logical_key,
            source,
            scope,
            content,
            expires_at_ms,
        } => {
            memory.remember(
                v561_seven_domain_memory::MemoryWrite {
                    domain,
                    subject: MemorySubject {
                        platform,
                        room,
                        uid,
                    },
                    logical_key,
                    source,
                    usable_scope: scope,
                    content,
                    expires_at_ms,
                },
                now,
            )?;
        }
        MemoryRequest::Correct {
            domain,
            platform,
            room,
            uid,
            logical_key,
            source,
            scope,
            content,
            expires_at_ms,
        } => {
            memory.correct(
                v561_seven_domain_memory::MemoryWrite {
                    domain,
                    subject: MemorySubject {
                        platform,
                        room,
                        uid,
                    },
                    logical_key,
                    source,
                    usable_scope: scope,
                    content,
                    expires_at_ms,
                },
                now,
            )?;
        }
        MemoryRequest::Forget {
            domain,
            platform,
            room,
            uid,
            logical_key,
        } => {
            memory.forget(
                domain,
                &MemorySubject {
                    platform,
                    room,
                    uid,
                },
                &logical_key,
                now,
            )?;
        }
        MemoryRequest::TemporaryContext {
            platform,
            room,
            source,
            content,
            ttl_ms,
        } => {
            memory.temporary_context(&platform, &room, &source, &content, ttl_ms, now)?;
        }
        MemoryRequest::PurgeExpired => {
            memory.purge_expired(now)?;
        }
        MemoryRequest::RecordPlayedFact {
            program_id,
            branch_id,
            domain,
            platform,
            room,
            uid,
            source,
            version,
            content,
        } => {
            memory.record_played_fact(
                v561_seven_domain_memory::PlayedFact {
                    program_id,
                    branch_id,
                    domain,
                    subject: MemorySubject {
                        platform,
                        room,
                        uid,
                    },
                    source,
                    version,
                    content,
                    at_ms: now,
                },
                now,
            )?;
        }
        MemoryRequest::CommitResume {
            program_id,
            branch_id,
            version,
            sample_offset,
            sentence_index,
            playback_state,
            source,
        } => {
            memory.commit_resume(
                v561_seven_domain_memory::ResumeCursor {
                    program_id,
                    branch_id,
                    version,
                    sample_offset,
                    sentence_index,
                    source,
                    at_ms: now,
                },
                &playback_state,
                now,
            )?;
        }
        MemoryRequest::Rollback => {
            memory.rollback()?;
        }
    }
    Ok(MemoryResponse {
        view: serde_json::to_value(memory.view()).map_err(|_| "MEMORY_IO")?,
        prefetch_valid,
        matches,
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
enum CheckpointRequest {
    Status,
    Prepare {
        task_id: String,
        epoch: u64,
        expected_samples: u64,
    },
    Synthesized {
        task_id: String,
        epoch: u64,
    },
    Sample {
        task_id: String,
        epoch: u64,
        sample_offset: u64,
    },
    DeviceComplete {
        task_id: String,
        epoch: u64,
        confirmed_samples: u64,
    },
    Crash {
        task_id: String,
        point: CrashPoint,
    },
    Restart,
    ResolveUnknown {
        task_id: String,
        disposition: UnknownDisposition,
        verified_samples: Option<u64>,
    },
    Cancel {
        task_id: String,
    },
}

#[derive(serde::Serialize)]
struct CheckpointResponse {
    view: serde_json::Value,
    state: Option<&'static str>,
}

#[tauri::command]
fn v561_playback_checkpoint_command(
    request: CheckpointRequest,
    live: tauri::State<Live>,
) -> Result<CheckpointResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut checkpoint = playback_checkpoint(data)?;
    let state = match request {
        CheckpointRequest::Status => None,
        CheckpointRequest::Prepare {
            task_id,
            epoch,
            expected_samples,
        } => {
            checkpoint.prepare(&task_id, epoch, expected_samples, now)?;
            Some(CheckpointState::Submitted.as_str())
        }
        CheckpointRequest::Synthesized { task_id, epoch } => {
            checkpoint.synthesized(&task_id, epoch, now)?;
            Some(CheckpointState::Submitted.as_str())
        }
        CheckpointRequest::Sample {
            task_id,
            epoch,
            sample_offset,
        } => {
            checkpoint.sample(&task_id, epoch, sample_offset, now)?;
            Some(CheckpointState::Playing.as_str())
        }
        CheckpointRequest::DeviceComplete {
            task_id,
            epoch,
            confirmed_samples,
        } => {
            checkpoint.device_complete(&task_id, epoch, confirmed_samples, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id && record.epoch == epoch)
                .map(|record| record.state.as_str())
        }
        CheckpointRequest::Crash { task_id, point } => {
            checkpoint.crash(&task_id, point, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id)
                .map(|record| record.state.as_str())
        }
        CheckpointRequest::Restart => {
            checkpoint.restart(now)?;
            None
        }
        CheckpointRequest::ResolveUnknown {
            task_id,
            disposition,
            verified_samples,
        } => {
            checkpoint.resolve_unknown(&task_id, disposition, verified_samples, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id)
                .map(|record| record.state.as_str())
        }
        CheckpointRequest::Cancel { task_id } => {
            checkpoint.cancel(&task_id, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id)
                .map(|record| record.state.as_str())
        }
    };
    save_playback_checkpoint(data, &checkpoint)?;
    Ok(CheckpointResponse {
        view: serde_json::to_value(checkpoint.view()).map_err(|_| "CHECKPOINT_IO")?,
        state,
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
enum SafetyRequest {
    Status,
    Begin {
        session_id: String,
        hard_deadline_ms: u64,
        media_lease_ms: u64,
        fault_grace_ms: u64,
        human_exception_timeout_ms: u64,
        call_cap: u64,
        on_timeout: FallbackAction,
        on_budget_exhausted: FallbackAction,
        batch_authorized: bool,
        clock_valid: bool,
        route_ready: bool,
        authorized: bool,
        content_available: bool,
        call_cap_remaining: u64,
    },
    Arm {
        clock_valid: bool,
        route_ready: bool,
        authorized: bool,
        content_available: bool,
        call_cap_remaining: u64,
    },
    Heartbeat,
    Fault {
        kind: FaultKind,
    },
    OpenException,
    Tick,
    Recover {
        epoch: u64,
        clock_valid: bool,
        route_ready: bool,
        authorized: bool,
        content_available: bool,
        call_cap_remaining: u64,
    },
    SpendCall {
        purpose: String,
        kind: SafetyCallKind,
        retry_of: Option<u64>,
    },
    FinishCall {
        call_id: u64,
        status: SafetyCallStatus,
        known_cost_micros: Option<u64>,
    },
}

#[derive(serde::Serialize)]
struct SafetyResponse {
    view: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    call_id: Option<u64>,
}

#[tauri::command]
fn v561_unattended_safety(
    request: SafetyRequest,
    live: tauri::State<Live>,
) -> Result<SafetyResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut safety = unattended_safety(data)?;
    let result = (|| -> std::result::Result<Option<u64>, String> {
        Ok(match request {
            SafetyRequest::Status => None,
            SafetyRequest::Begin {
                session_id,
                hard_deadline_ms,
                media_lease_ms,
                fault_grace_ms,
                human_exception_timeout_ms,
                call_cap,
                on_timeout,
                on_budget_exhausted,
                batch_authorized,
                clock_valid,
                route_ready,
                authorized,
                content_available,
                call_cap_remaining,
            } => {
                safety
                    .begin_session(
                        &session_id,
                        SafetyPolicy {
                            media_lease_ms,
                            fault_grace_ms,
                            human_exception_timeout_ms,
                            call_cap,
                            on_timeout,
                            on_budget_exhausted,
                            batch_authorized,
                        },
                        hard_deadline_ms,
                        PreflightInput {
                            clock_valid,
                            route_ready,
                            authorized,
                            content_available,
                            call_cap_remaining,
                        },
                        now,
                    )
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Arm {
                clock_valid,
                route_ready,
                authorized,
                content_available,
                call_cap_remaining,
            } => {
                safety
                    .arm_public_output(
                        PreflightInput {
                            clock_valid,
                            route_ready,
                            authorized,
                            content_available,
                            call_cap_remaining,
                        },
                        now,
                    )
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Heartbeat => {
                safety.heartbeat(now).map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Fault { kind } => {
                safety.report_fault(kind, now).map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::OpenException => {
                safety
                    .open_human_exception(now)
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Tick => {
                safety.tick(now).map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Recover {
                epoch,
                clock_valid,
                route_ready,
                authorized,
                content_available,
                call_cap_remaining,
            } => {
                safety
                    .recover(
                        PreflightInput {
                            clock_valid,
                            route_ready,
                            authorized,
                            content_available,
                            call_cap_remaining,
                        },
                        epoch,
                        now,
                    )
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::SpendCall {
                purpose,
                kind,
                retry_of,
            } => Some(
                safety
                    .spend_call(&purpose, kind, retry_of, now)
                    .map_err(|code| code.to_owned())?,
            ),
            SafetyRequest::FinishCall {
                call_id,
                status,
                known_cost_micros,
            } => {
                safety
                    .finish_call(call_id, status, known_cost_micros, now)
                    .map_err(|code| code.to_owned())?;
                None
            }
        })
    })();
    let save = save_unattended_safety(data, &safety);
    let call_id = result?;
    save?;
    Ok(SafetyResponse {
        view: serde_json::to_value(safety.view()).map_err(|_| "SAFETY_IO")?,
        call_id,
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
enum EvidenceRequest {
    Status,
    StartSession {
        session_id: String,
        policy_version: u32,
    },
    Terminate {
        reason: String,
    },
    RecordEvent {
        request_id: String,
        stage: TraceStage,
        layer: EvidenceLayer,
        decision: Option<String>,
        detail: String,
        device_samples: Option<u64>,
        failed_at: Option<TraceStage>,
        actor_uid: Option<String>,
        actor_nickname: Option<String>,
        comment_text: Option<String>,
    },
    RecordCall {
        request_id: String,
        layer: EvidenceLayer,
        status: EvidenceCallStatus,
        known_cost_micros: Option<u64>,
    },
    Trace {
        request_id: String,
    },
    ExportRedacted {
        salt: String,
        request_id: Option<String>,
    },
}

#[derive(serde::Serialize)]
struct EvidenceResponse {
    view: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    trace: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    export: Option<serde_json::Value>,
}

#[tauri::command]
fn v561_session_evidence(
    request: EvidenceRequest,
    live: tauri::State<Live>,
) -> Result<EvidenceResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut evidence = session_evidence(data)?;
    let result = (|| -> std::result::Result<(Option<serde_json::Value>, Option<serde_json::Value>), String> {
        let mut trace = None;
        let mut export = None;
        match request {
            EvidenceRequest::Status => {}
            EvidenceRequest::StartSession {
                session_id,
                policy_version,
            } => {
                evidence
                    .start_session(&session_id, policy_version, now)
                    .map_err(|code| code.to_owned())?;
            }
            EvidenceRequest::Terminate { reason } => {
                evidence
                    .terminate_session(&reason, now)
                    .map_err(|code| code.to_owned())?;
            }
            EvidenceRequest::RecordEvent {
                request_id,
                stage,
                layer,
                decision,
                detail,
                device_samples,
                failed_at,
                actor_uid,
                actor_nickname,
                comment_text,
            } => {
                evidence.record_event(EventInput {
                    request_id,
                    stage,
                    layer,
                    decision,
                    detail,
                    device_samples,
                    failed_at,
                    actor_uid,
                    actor_nickname,
                    comment_text,
                    now_ms: now,
                })?;
            }
            EvidenceRequest::RecordCall {
                request_id,
                layer,
                status,
                known_cost_micros,
            } => {
                evidence
                    .record_call(&request_id, layer, status, known_cost_micros, now)
                    .map_err(|code| code.to_owned())?;
            }
            EvidenceRequest::Trace { request_id } => {
                let report = evidence.trace(&request_id)?;
                trace = Some(serde_json::to_value(report).map_err(|_| "EVIDENCE_IO")?);
            }
            EvidenceRequest::ExportRedacted { salt, request_id } => {
                export = Some(
                    evidence
                        .export_redacted(&salt, request_id.as_deref())
                        .map_err(|code| code.to_owned())?,
                );
            }
        }
        Ok((trace, export))
    })();
    let save = save_session_evidence(data, &evidence);
    let (trace, export) = result?;
    save?;
    Ok(EvidenceResponse {
        view: serde_json::to_value(evidence.view()).map_err(|_| "EVIDENCE_IO")?,
        trace,
        export,
    })
}

#[tauri::command]
fn v561_live_safety(
    live: tauri::State<Live>,
    action: LiveSafetyAction,
) -> Result<LiveSafetyReceipt, String> {
    let receipt = {
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.apply_safety(action)
    };
    if let Ok(c) = controller(&live) && c.status().busy {
        c.stop();
    }
    Ok(receipt)
}

#[tauri::command]
fn v561_live_stop(live: tauri::State<Live>) {
    if let Ok(mut inbox) = live.live_inbox.lock() {
        inbox.director.terminate();
    }
    if let Ok(c) = controller(&live) {
        c.stop();
    }
    close_live_inbox(&live);
    if let Ok(mut drill) = live.drill.lock() {
        drill.disable();
    }
    if let Ok(mut guard) = live.controller.try_lock()
        && let Some(selected) = guard.as_mut()
    {
        selected.memory = confirmed_faq::Memory::default();
    }
}
fn load(live: &Live, profile: PathBuf) -> Result<(), String> {
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    if trial.opened
        || trial
            .audio
            .as_ref()
            .is_some_and(|audio| audio.status().busy)
    {
        return Err("TRIAL_ACTIVE".into());
    }
    let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    if inbox.voice_busy() || inbox.narration.is_some() {
        return Err("LIVE_VOICE_ACTIVE".into());
    }
    drop(inbox);
    let data = live.data.as_ref().map_err(Clone::clone)?;
    let logs = data.logs_dir().map_err(|_| "DATA_ROOT_UNAVAILABLE")?;
    let faq = v561_faq_catalog::published(data).map_err(|_| "FAQ_CONFIG_INVALID");
    if controller(live).is_ok_and(|c| c.status().busy) {
        return Err("BUSY".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "CLOCK_FAILED")?
        .as_nanos();
    let mut values = read_setup_config(&profile, 32768).ok_or("CONFIG_INVALID")?;
    let mut profile_files = Vec::new();
    let settings = speech_model_state(data)?;
    let semantic = active_text_model(data)?;
    let cache = data_path(data, "cache")?;
    if let Some(saved) = settings {
        let catalog = v561_tts_settings::Catalog::from_value(saved)?;
        let draft = catalog.active().ok_or("TTS_CONFIG_INVALID")?;
        let voice_only = values.get("avatar_config").is_none_or(serde_json::Value::is_null);
        let speech = v561_tts_settings::staged(&cache, &draft.session_config(voice_only)?)?;
        let object = values.as_object_mut().ok_or("CONFIG_INVALID")?;
        object.insert("tts_config".into(), serde_json::json!(speech.path()));
        profile_files.push(speech);
    }
    let has_semantic = semantic.is_some();
    if let Some(config) = semantic {
        values
            .as_object_mut()
            .ok_or("CONFIG_INVALID")?
            .insert("llm".into(), config.live_value());
    }
    let profile = if !profile_files.is_empty() || has_semantic {
        let snapshot = v561_tts_settings::staged(&cache, &values)?;
        let path = snapshot.path().to_owned();
        profile_files.push(snapshot);
        path
    } else {
        profile
    };
    let configured = values
        .get("avatar_config")
        .and_then(|value| value.as_str())
        .is_some();
    let status = if configured {
        ""
    } else {
        "VIDEO_CONFIG_REQUIRED"
    };
    close_live_inbox(live);
    if let Ok(old) = controller(live) {
        old.shutdown_wait()?;
    }
    let next = if configured {
        let executable = std::env::current_exe().map_err(|_| "PROGRAMS_MISSING")?;
        Some(Arc::new(Controller::new(
            executable.clone(),
            executable,
            profile.clone(),
            logs.join("operator-artifacts")
                .join(format!("session-{stamp}")),
        )?))
    } else {
        let speech = values
            .get("tts_config")
            .and_then(|path| path.as_str())
            .map(PathBuf::from)
            .ok_or("CONFIG_INVALID")?;
        if !speech.is_absolute() || !speech.is_file() {
            return Err("CONFIG_INVALID".into());
        }
        None
    };
    let mut drill = live.drill.lock().map_err(|_| "STATE_FAILED")?;
    drill.disable();
    *live.controller.lock().map_err(|_| "STATE_FAILED")? = Some(SelectedSession {
        controller: next,
        profile,
        _profile_files: profile_files,
        faq,
        memory: confirmed_faq::Memory::default(),
    });
    *live.error.lock().map_err(|_| "STATE_FAILED")? = status.into();
    Ok(())
}

fn read_setup_config(path: &Path, max_bytes: u64) -> Option<serde_json::Value> {
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > max_bytes {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn setup_checks(profile: &Path, check_video: bool) -> Vec<&'static str> {
    let Some(profile) = read_setup_config(profile, 32768) else {
        return vec!["CONFIG_INVALID"];
    };
    let read_config = |field: &str| {
        let value = profile.get(field)?.as_str()?;
        read_setup_config(Path::new(value), 65536)
    };
    let mut issues = Vec::new();
    let speech = read_config("tts_config")
        .and_then(|config| serde_json::from_value::<nai_llm_openai::cosyvoice::Config>(config).ok())
        .ok_or(WorkbenchError::InvalidArgument)
        .and_then(|config| match &config.provider {
            nai_llm_openai::cosyvoice::ProviderSpec::Qwen(qwen) => {
                qwen.check(&config.endpoint, config.deadline_ms)
            }
            nai_llm_openai::cosyvoice::ProviderSpec::Audiocpp(voice) => {
                voice.check(&config.endpoint, config.deadline_ms)
            }
        });
    match speech {
        Ok(()) => {}
        Err(WorkbenchError::InvalidArgument) => issues.push("SETUP_TTS_CONFIG"),
        Err(WorkbenchError::CapabilityUnavailable) => issues.push("SETUP_TTS_OFFLINE"),
        Err(_) => issues.push("SETUP_TTS_HEALTH_INVALID"),
    }
    if !check_video {
        return issues;
    }
    match read_config("avatar_config") {
        Some(config) => {
            let model = config
                .get("model_dir")
                .and_then(|path| path.as_str())
                .map(Path::new);
            if !model.is_some_and(|path| {
                path.is_absolute()
                    && ["Model_Lite", "VAE_LTX"].into_iter().all(|part| {
                        path.join(part)
                            .join("diffusion_pytorch_model.safetensors")
                            .metadata()
                            .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
                    })
            }) {
                issues.push("SETUP_WEIGHTS_MISSING");
            }
        }
        None => issues.push("SETUP_AVATAR_CONFIG"),
    }
    match nai_runtime_core::v561_probe::obs_running() {
        Some(false) => issues.push("SETUP_OBS_STOPPED"),
        None => issues.push("SETUP_OBS_UNKNOWN"),
        Some(true) => {}
    }
    issues
}

#[tauri::command]
async fn v561_live_setup_checks(live: tauri::State<'_, Live>) -> Result<Vec<&'static str>, String> {
    let profile = live
        .controller
        .lock()
        .map_err(|_| "STATE_FAILED")?
        .as_ref()
        .map(|selected| (selected.profile.clone(), selected.controller.is_some()));
    let (profile, check_video) = profile.ok_or_else(|| {
        live.error
            .lock()
            .map(|code| code.clone())
            .unwrap_or_else(|_| "STATE_FAILED".into())
    })?;
    tauri::async_runtime::spawn_blocking(move || setup_checks(&profile, check_video))
        .await
        .map_err(|_| "STATE_FAILED".into())
}
fn find_root(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    for _ in 0..8 {
        if dir.join("scripts/flashhead_stream_worker.py").is_file()
            && dir.join("docs/jjf.jpg").is_file()
        {
            return Some(dir);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}
/// Pick the first Python that can actually run the whole avatar worker. Two
/// dependency layers are checked separately because they fail differently:
/// the wire layer (`google.protobuf`, `numpy`, `soxr`) kills the worker before
/// it can write a startup-failure record, while a missing CUDA torch only
/// shows up as MODEL_PREPARATION_FAILED with the worker log as the sole clue.
/// The repo-local FlashHead venv carries both layers; the worker venv carries
/// only the wire layer, so it must not win just because it is found first.
fn python_imports(python: &Path, code: &str) -> bool {
    std::process::Command::new(python)
        .arg("-c")
        .arg(code)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
fn python_executable(root: &Path) -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(value) = std::env::var_os("NAI_V561_PYTHON") {
        candidates.push(PathBuf::from(value));
    }
    for relative in [
        "target-windows/flashhead-venv/Scripts/python.exe",
        "target-windows/v561-worker-python/Scripts/python.exe",
    ] {
        let candidate = root.join(relative);
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join("python.exe");
            if !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        }
    }
    let mut found_any = false;
    let mut found_wire = false;
    for candidate in candidates {
        if !candidate.is_file() {
            continue;
        }
        found_any = true;
        if !python_imports(
            &candidate,
            "import google.protobuf.internal.builder, numpy, soxr",
        ) {
            continue;
        }
        found_wire = true;
        if !python_imports(&candidate, "import torch") {
            continue;
        }
        if python_imports(&candidate, "import torch; assert torch.cuda.is_available()") {
            return Ok(candidate);
        }
    }
    let code = match (found_any, found_wire) {
        (_, true) => "PYTHON_CUDA_UNAVAILABLE",
        (true, false) => "PYTHON_DEPS_MISSING",
        _ => "PYTHON_MISSING",
    };
    Err(code.into())
}
fn write_json(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|_| "DEFAULT_SERIALIZE_FAILED")?;
    fs::write(path, bytes).map_err(|_| "DEFAULT_WRITE_FAILED".into())
}
fn default_config(live: &Live, only_voice: bool) -> Result<PathBuf, String> {
    default_config_for_portrait(live, only_voice, None, None, CropSetting::default())
}

fn default_config_for_portrait(
    live: &Live,
    only_voice: bool,
    selected_portrait: Option<PathBuf>,
    selected_model: Option<PathBuf>,
    crop: CropSetting,
) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    // Geometry and sentence length are shared by the avatar config, the TTS
    // limits and the prepared-cache budget; keeping them in one place stops the
    // three from drifting apart (a cache sized for 512² silently caps 768²).
    const FRAME_WIDTH: u32 = 768;
    const FRAME_HEIGHT: u32 = 768;
    const FRAME_NUM: u32 = 49;
    const MAX_SAMPLES: u64 = 144_000;
    const SAMPLES_PER_FRAME: u64 = 960;
    let data = live.data.as_ref().map_err(Clone::clone)?;
    if only_voice {
        let tts = data_path(data, "cache/voice-only-tts.json")?;
        let profile = data_path(data, "cache/voice-only-session.json")?;
        if !tts.is_file() {
            write_json(
                &tts,
                &serde_json::json!({
                    "endpoint": "http://127.0.0.1:8080/v1",
                    "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}},
                    "deadline_ms": 45000,
                    "max_samples": 480000,
                    "lookahead": {"max_sentence_samples": 240000, "max_sentences": 8}
                }),
            )?;
        }
        if !profile.is_file() {
            write_json(&profile, &serde_json::json!({"tts_config": tts}))?;
        }
        return Ok(profile);
    }
    let root = find_root(&live.runtime).ok_or("DEFAULT_ASSETS_MISSING")?;
    let python = python_executable(&root)?;

    // FlashHeadPipeline joins `Model_Lite` and `VAE_LTX` onto checkpoint_dir,
    // so this must be the model family root rather than the Lite subfolder.
    let model_dir =
        selected_model.unwrap_or_else(|| root.join("target-windows/models/SoulX-FlashHead-1_3B"));
    let model_lite = model_dir.join("Model_Lite");
    let model_vae = model_dir.join("VAE_LTX");
    let wav2vec_dir = root.join("target-windows/models/wav2vec2-base-960h");
    let portrait = selected_portrait.ok_or("PORTRAIT_MISSING")?;
    if !portrait.is_absolute()
        || !portrait
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["jpg", "jpeg", "png"]
                    .iter()
                    .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            })
        || !fs::symlink_metadata(&portrait)
            .is_ok_and(|info| info.is_file() && info.len() > 0 && info.len() <= 20 * 1024 * 1024)
    {
        return Err("PORTRAIT_MISSING".into());
    }
    // Resident::start requires this exact file name (avatar_stream wire protocol).
    let worker = root.join("scripts/flashhead_stream_worker.py");
    let scripts = root.join("scripts");
    let contracts = root.join("packages/contracts-python/src/generated");
    // FlashHead resolves `flash_head/configs/*.yaml` relative to the worker's
    // working directory, so upstream_dir must be the checked-out upstream
    // package, not the repo's `scripts` (which only holds our glue modules).
    let upstream = root.join("target-windows/flashhead-upstream");
    for (path, code) in [
        (&model_dir, "MODEL_MISSING"),
        (&model_lite, "MODEL_LITE_MISSING"),
        (&model_vae, "MODEL_VAE_MISSING"),
        (&wav2vec_dir, "WAV2VEC_MISSING"),
        (&portrait, "PORTRAIT_MISSING"),
        (&worker, "WORKER_MISSING"),
        (&scripts, "WORKER_DEPS_MISSING"),
        (&contracts, "CONTRACTS_MISSING"),
        (&upstream, "UPSTREAM_MISSING"),
    ] {
        if !path.exists() {
            return Err(code.into());
        }
    }
    let digest = Sha256::digest(fs::read(&portrait).map_err(|_| "PORTRAIT_UNREADABLE")?);
    let portrait_hash = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();

    let avatar_config = data_path(data, "cache/default-avatar.json")?;
    let tts_config = data_path(data, "cache/default-tts.json")?;
    // The worker publishes frames through Python's shared-memory pool, so the
    // copier the engine spawns is the script that maps exactly that flavour;
    // a placeholder file used to sit here and the first frame read failed.
    let mapping_reader = root.join("scripts/avatar_mapping_reader.py");
    if !mapping_reader.is_file() {
        return Err("MAPPING_READER_MISSING".into());
    }
    let temp_dir = data_path(data, "cache/avatar-temp")?;
    fs::create_dir_all(&temp_dir).map_err(|_| "DEFAULT_WRITE_FAILED")?;

    write_json(
        &avatar_config,
        &serde_json::json!({
            "safetensors_backend": "mmap",
            "python": python,
            "upstream_dir": upstream,
            "dependency_dirs": [scripts, contracts],
            "model_dir": model_dir,
            "wav2vec_dir": wav2vec_dir,
            "portrait": portrait,
            "portrait_sha256": portrait_hash,
            "portrait_authorized": true,
            "mapping_reader": mapping_reader,
            "temp_dir": temp_dir,
            "width": FRAME_WIDTH,
            "height": FRAME_HEIGHT,
            "frame_num": FRAME_NUM,
            "seed": 42,
            "face_ratio": crop.face_ratio,
            "timeout_ms": 45000,
            "maintenance_timeout_ms": 240000,
            "warmup_samples": 48000,
            "sample_steps": 4
        }),
    )?;
    write_json(
        &tts_config,
        &serde_json::json!({
            "endpoint": "http://127.0.0.1:50000/v1",
            "provider": {"audiocpp": {"model": "cosyvoice3", "voice": "", "language": "chinese"}},
            "deadline_ms": 30000,
            "max_samples": MAX_SAMPLES
        }),
    )?;

    let profile = data_path(data, "cache/live-session.json")?;
    // The prepared cache holds one sentence per entry, so its byte budget has to
    // cover the largest sentence the TTS surface may return rather than a fixed
    // number chosen for a smaller geometry: at 768² one frame is 2.25 MiB, and a
    // 6s sentence is 150 frames (~338 MiB). A 64 MiB budget fitted only 28
    // frames, so every default sentence died in `Builder::budget` with
    // RESOURCE_EXHAUSTED before playback could begin.
    let frame_bytes = u64::from(FRAME_WIDTH) * u64::from(FRAME_HEIGHT) * 4;
    let sentence_frames = MAX_SAMPLES.div_ceil(SAMPLES_PER_FRAME);
    let sentence_bytes = frame_bytes * sentence_frames + MAX_SAMPLES * 2;
    write_json(
        &profile,
        &serde_json::json!({
            "avatar_config": avatar_config,
            "tts_config": tts_config,
            "worker": worker,
            // The device keeps PCM and video on one gate, so the first block's
            // compute time is what the prefill must absorb: measured 2.1s for
            // the first 1.6s block at 768² on this machine, with later blocks
            // faster than realtime. A 0.1s prefill starved the device on every
            // play (NAI_STREAM_DEVICE_UNDERRUN); 2s completes.
            "prefill_samples": 48000,
            // Warmup must fit the 6s per-sentence bound with margin: the
            // previous sentence rendered at 6.12s with this preset pace and
            // died on the sample cap; 2-char greetings render near-empty
            // (0.1s) and fail the floor instead. 1.64s measured.
            "tts_warmup_text": "大家好，欢迎。",
            "prepared_cache": {
                "max_bytes": sentence_bytes,
                "ttl_ms": 600000,
                "max_entries": 4,
                "max_total_bytes": sentence_bytes * 4,
                "prefetch_max_bytes": frame_bytes * u64::from(FRAME_NUM)
            }
        }),
    )?;
    Ok(profile)
}
#[tauri::command]
async fn v561_live_default_config(
    app: tauri::AppHandle,
    request: v561_visual_settings::Request,
) -> Result<v561_visual_settings::VisualView, String> {
    use tauri::Manager;
    use v561_visual_settings::Request;
    let path = match &request {
        Request::ChooseModel => rfd::AsyncFileDialog::new()
            .set_title("选择 FlashHead 模型目录")
            .pick_folder()
            .await
            .map(|entry| entry.path().to_owned()),
        Request::ImportPortrait { authorized: true } => rfd::AsyncFileDialog::new()
            .set_title("选择已获授权的数字人肖像")
            .add_filter("肖像图片", &["png", "jpg", "jpeg"])
            .pick_file()
            .await
            .map(|entry| entry.path().to_owned()),
        _ => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
        v561_visual_settings::operation(&app.state::<Live>(), request, path)
    })
    .await
    .map_err(|_| "STATE_FAILED")?
}

#[tauri::command]
async fn v561_live_config(
    live: tauri::State<'_, Live>,
    export_examples: Option<bool>,
) -> Result<Option<PathBuf>, String> {
    if export_examples.unwrap_or(false) {
        let Some(folder) = rfd::AsyncFileDialog::new()
            .set_title("选择音画 JSON 示例的保存位置")
            .pick_folder()
            .await
        else {
            return Ok(None);
        };
        let destination = folder.path().join("nai-live-session-examples");
        return tauri::async_runtime::spawn_blocking(move || export_live_examples(destination))
            .await
            .map_err(|_| "CONFIG_EXAMPLE_EXPORT_FAILED")?
            .map(Some);
    }
    if controller(&live).is_ok_and(|c| c.status().busy) {
        return Err("BUSY".into());
    }
    if let Some(path) = rfd::AsyncFileDialog::new()
        .set_title("选择 NAI 音画会话 JSON，例如 live-session.json")
        .add_filter("音画会话 JSON", &["json"])
        .pick_file()
        .await
    {
        load(&live, path.path().to_path_buf())?;
    }
    Ok(None)
}

fn export_live_examples(destination: PathBuf) -> Result<PathBuf, String> {
    const ERROR: &str = "CONFIG_EXAMPLE_EXPORT_FAILED";
    let parent = destination.parent().ok_or(ERROR)?;
    let draft = tempfile::tempdir_in(parent).map_err(|_| ERROR)?;
    for (name, bytes) in [
        (
            "live-session.example.json",
            include_str!("../../../../docs/examples/v561-live-session/live-session.example.json"),
        ),
        (
            "avatar.example.json",
            include_str!("../../../../docs/examples/v561-live-session/avatar.example.json"),
        ),
        (
            "tts-cosyvoice.example.json",
            include_str!("../../../../docs/examples/v561-live-session/tts-cosyvoice.example.json"),
        ),
        (
            "tts-qwen.example.json",
            include_str!("../../../../docs/examples/v561-live-session/tts-qwen.example.json"),
        ),
        (
            "README.md",
            include_str!("../../../../docs/examples/v561-live-session/README.md"),
        ),
    ] {
        fs::write(draft.path().join(name), bytes).map_err(|_| ERROR)?;
    }
    if destination.exists() {
        return Err("CONFIG_EXAMPLE_ALREADY_EXISTS".into());
    }
    // This native command runs on Windows, where rename does not replace directories.
    fs::rename(draft.path(), &destination).map_err(|_| ERROR)?;
    Ok(destination)
}

#[cfg(test)]
mod live_example_tests {
    use super::*;

    #[test]
    fn exports_complete_examples_and_preserves_existing_destination() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("nai-live-session-examples");
        export_live_examples(folder.clone()).unwrap();
        let profile = fs::read(folder.join("live-session.example.json")).unwrap();
        serde_json::from_slice::<nai_workbench_engine::v561_live_control::Profile>(&profile)
            .unwrap();
        assert!(folder.join("README.md").is_file());
        assert!(folder.join("avatar.example.json").is_file());
        assert!(folder.join("tts-cosyvoice.example.json").is_file());
        assert!(folder.join("tts-qwen.example.json").is_file());
        assert_eq!(
            export_live_examples(folder.clone()),
            Err("CONFIG_EXAMPLE_ALREADY_EXISTS".into())
        );
        assert_eq!(
            fs::read(folder.join("live-session.example.json")).unwrap(),
            profile
        );
    }
}

#[tauri::command]
async fn v561_video_catalog(
    request: v561_video_library::Request,
    live: tauri::State<'_, Live>,
) -> Result<v561_video_library::Catalog, String> {
    use v561_video_library::{Request, checked_category};

    let data = live.data.as_ref().map_err(Clone::clone)?;
    let root = data_path(data, "assets/videos")?;
    let data = data.clone();
    let importing = Arc::clone(&live.importing);
    let source = if let Request::Import { category } = &request {
        checked_category(category)?;
        rfd::AsyncFileDialog::new()
            .set_title("选择要复制到视频库的视频")
            .add_filter("视频", &["mp4", "mov", "mkv", "webm"])
            .pick_file()
            .await
            .map(|file| file.path().to_owned())
    } else if matches!(request, Request::AddReference) {
        rfd::AsyncFileDialog::new()
            .set_title("选择视频引用目录")
            .pick_folder()
            .await
            .map(|folder| folder.path().to_owned())
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = importing.try_lock().map_err(|_| "BUSY")?;
        match fs::create_dir(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("VIDEO_LIBRARY_IO".to_owned()),
        }
        v561_video_library::references(&root, &data, request, source)
    })
    .await
    .map_err(|_| "STATE_FAILED")?
}
#[tauri::command]
async fn v561_live_import_knowledge(
    source: String,
    authorized: bool,
    live: tauri::State<'_, Live>,
) -> Result<String, String> {
    use std::path::{Component, Prefix};

    if !authorized {
        return Err("IMPORT_CONFIRM_REQUIRED".into());
    }
    let source = PathBuf::from(source.trim());
    if !source.is_absolute()
        || source.as_os_str().len() > 4096
        || !matches!(
            source.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        )
        || !source
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                ["txt", "md"]
                    .iter()
                    .any(|ext| extension.eq_ignore_ascii_case(ext))
            })
    {
        return Err("IMPORT_SOURCE_INVALID".into());
    }
    let data = live.data.as_ref().map_err(Clone::clone)?.clone();
    let importing = Arc::clone(&live.importing);
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = importing.try_lock().map_err(|_| "BUSY")?;
        data.import_asset(
            V561AssetKind::Knowledge,
            source,
            V561ImportOptions {
                name: None,
                license_note: Some("operator confirmed use in V5.6.1 workbench"),
            },
        )
        .map(|asset| asset.id)
        .map_err(|error| match error {
            V561StoreError::UnsafePath(_) => "IMPORT_PATH_REJECTED",
            _ => "IMPORT_FAILED",
        })
    })
    .await
    .map_err(|_| "STATE_FAILED")?
    .map_err(str::to_owned)
}
fn open_data_root(path: Option<PathBuf>) -> Result<V561DataRoot, String> {
    let path = path
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA").map(|value| PathBuf::from(value).join("nai-v561"))
        })
        .ok_or("DATA_ROOT_UNAVAILABLE")?;
    V561DataRoot::open(path).map_err(|error| match error {
        V561StoreError::IncompatibleDatabase => "DATA_ROOT_INCOMPATIBLE".into(),
        _ => "DATA_ROOT_UNAVAILABLE".into(),
    })
}
/// Independent desktop smoke: exercise the V6 shell's single-data-root
/// initialization without tauri, devices, models or network. Prints a stable
/// readiness line consumed by scripts/test-workbench-desktop.ps1.
fn run_smoke(data_root: Option<PathBuf>) -> Result<(), String> {
    let data = open_data_root(data_root)?;
    let tts = data.resolve("cache/smoke-tts.json").map_err(|_| "DATA_ROOT_UNAVAILABLE")?;
    let session = data.resolve("cache/smoke-session.json").map_err(|_| "DATA_ROOT_UNAVAILABLE")?;
    write_json(&tts, &serde_json::json!({"probe": "voice-only"}))?;
    write_json(&session, &serde_json::json!({"tts_config": tts.to_string_lossy()}))?;
    let read = read_setup_config(&session, 32768).ok_or("CONFIG_INVALID")?;
    if read.get("tts_config").and_then(|v| v.as_str()).is_none() {
        return Err("CONFIG_INVALID".into());
    }
    println!("WORKBENCH_VOICE_SMOKE_READY: data_root=ok config=ok");
    Ok(())
}
fn setup() -> Live {
    let mut runtime = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_default();
    let mut data_root = None;
    let mut profile = None;
    let mut args = std::env::args_os().skip(1);
    let mut arguments_valid = true;
    while let Some(key) = args.next() {
        let Some(value) = args.next() else {
            arguments_valid = false;
            break;
        };
        match key.to_str() {
            Some("--runtime-dir") => runtime = value.into(),
            Some("--data-root") => data_root = Some(value.into()),
            Some("--profile") => profile = Some(PathBuf::from(value)),
            _ => {
                arguments_valid = false;
                break;
            }
        }
    }
    let data = if arguments_valid {
        open_data_root(data_root)
    } else {
        Err("ARGUMENTS_INVALID".into())
    };
    let live = Live {
        controller: Mutex::new(None),
        runtime,
        error: Mutex::new(
            data.as_ref()
                .err()
                .cloned()
                .unwrap_or_else(|| "CONFIG_REQUIRED".into()),
        ),
        data,
        importing: Arc::new(Mutex::new(())),
        trial: Mutex::new(v561_trial::Trial::default()),
        recording: Mutex::new(None),
        live_inbox: Mutex::default(),
        drill: Mutex::default(),
    };
    let Ok(data) = &live.data else { return live };
    if profile.is_none() {
        if let Ok(default) = data.resolve("cache/live-session.json")
            && default.is_file()
        {
            profile = Some(default);
        } else if let Ok(voice) = data.resolve("cache/voice-only-session.json")
            && voice.is_file()
        {
            profile = Some(voice);
        } else {
            match default_config(&live, true) {
                Ok(path) => profile = Some(path),
                Err(code) => *live.error.lock().unwrap() = code,
            }
        }
    }
    if let Some(profile) = profile
        && let Err(e) = load(&live, profile)
    {
        *live.error.lock().unwrap() = e;
    }
    live
}
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args
        .first()
        .is_some_and(|arg| arg == "--private-video-control")
    {
        #[cfg(windows)]
        if args.len() == 4
            && std::env::current_exe().ok().as_deref() == Some(Path::new(&args[2]))
            && nai_workbench_engine::v561_live_control::run(
                Path::new(&args[1]),
                Path::new(&args[2]),
                Path::new(&args[3]),
            )
            .is_ok()
        {
            return;
        }
        std::process::exit(1);
    }
    if args.first().is_some_and(|arg| arg == "--pipe") {
        if nai_public_output_keeper::v561_stream_audio_output::run().is_err() {
            std::process::exit(1);
        }
        return;
    }
    if args.first().is_some_and(|arg| arg == "--smoke") {
        let mut data_root = None;
        let mut rest = args.iter().skip(1);
        let mut valid = true;
        while let Some(key) = rest.next() {
            if key != "--data-root" {
                valid = false;
                break;
            }
            let Some(value) = rest.next() else {
                valid = false;
                break;
            };
            data_root = Some(PathBuf::from(value));
        }
        if !valid || run_smoke(data_root).is_err() {
            std::process::exit(1);
        }
        return;
    }
    if args
        .first()
        .is_some_and(|arg| arg == "--private-audition-control")
    {
        if args.len() != 6
            || args[1] != "--config"
            || args[3] != "--audio-output"
            || args[5] != "--sealed-sentence"
            || std::env::current_exe().ok().as_deref() != Some(Path::new(&args[4]))
        {
            std::process::exit(2);
        }
        if nai_workbench_engine::v561_audition_control::run_with_mode(
            PathBuf::from(&args[2]),
            PathBuf::from(&args[4]),
            true,
        )
        .is_err()
        {
            std::process::exit(1);
        }
        return;
    }
    use tauri::Manager;
    let mut context = tauri::generate_context!("v561-voice/tauri.conf.json");
    let live = setup();
    if let Ok(data) = &live.data
        && let Ok(profile) = data.resolve("cache/v561-voice-webview")
    {
        for window in &mut context.config_mut().app.windows {
            window.data_directory = Some(profile.clone());
        }
    }
    tauri::Builder::default()
        .manage(live)
        .manage(InboxClock::default())
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::Builder::new().name("nai-inbox".into())
                .spawn(move || run_inbox_clock(handle))?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            v561_live_status,
            v561_trial_enter,
            v561_trial_control,
            v561_trial_semantic,
            v561_semantic_settings,
            v561_tts_settings,
            v561_tts_voices,
            v561_voice_library,
            v561_voice_record,
            v561_trial_status,
            v561_live_prepare,
            v561_live_begin_local,
            v561_live_begin_audio,
            v561_live_begin_library,
            v561_narrative_library,
            v561_story_skill,
            v561_memory,
            v561_playback_checkpoint_command,
            v561_unattended_safety,
            v561_session_evidence,
            v561_local_scene,
            v561_live_start,
            v561_live_prepare_content,
            v561_live_play_prepared,
            v561_live_ask,
            v561_faq_preview,
            v561_faq_drill,
            v561_faq_replay,
            v561_chat_config,
            v561_confirmed_faq_catalog,
            v561_live_inbox,
            v561_live_safety,
            v561_live_stop,
            v561_live_config,
            v561_live_default_config,
            v561_live_setup_checks,
            v561_video_catalog,
            v561_live_import_knowledge
        ])
        .build(context)
        .expect("AV workbench initialization")
        .run(|app, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                app.state::<InboxClock>().stopped.store(true, std::sync::atomic::Ordering::Release);
                let live = app.state::<Live>();
                if let Ok(c) = controller(&live) {
                    c.stop();
                }
                close_live_inbox(&live);
            }
        });
}

#[cfg(test)]
mod narrative_library_store_tests {
    use super::*;

    #[test]
    fn sqlite_store_persists_authorization_checkpoint_and_rollback() {
        let root = tempfile::tempdir().unwrap();
        let library = tempfile::tempdir().unwrap();
        fs::write(library.path().join("a.txt"), "第一句。第二句！").unwrap();
        let data = V561DataRoot::open(root.path()).unwrap();
        let mut opened = narrative_library(&data).unwrap();
        opened
            .add_reference(library.path().to_owned(), None, 10)
            .unwrap();
        let candidate = opened.next_candidate(11, 3).unwrap();
        opened.mark_pending(&candidate, 0).unwrap();
        assert_eq!(opened.commit_sentence(12), Ok(None));
        let reopened = V561DataRoot::open(root.path()).unwrap();
        let mut after = narrative_library(&reopened).unwrap();
        let view = after.catalog(13);
        assert_eq!(view.history, 1);
        assert_eq!(view.round, 1);
        assert_eq!(view.checkpoint.unwrap().sentence_index, 1);
        after.rollback().unwrap();
        let rolled = after.catalog(14);
        assert_eq!(rolled.history, 1);
        assert!(rolled.checkpoint.unwrap().unknown);
    }
}

#[cfg(test)]
mod program_checkpoint_tests {
    use super::*;

    fn live_with(data: V561DataRoot) -> Live {
        Live {
            controller: Mutex::default(),
            runtime: PathBuf::new(),
            data: Ok(data),
            importing: Arc::default(),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        }
    }

    #[test]
    fn each_program_sentence_marks_pending_and_keeps_its_candidate() {
        let root = tempfile::tempdir().unwrap();
        let library = tempfile::tempdir().unwrap();
        fs::write(library.path().join("a.txt"), "第一句。第二句！").unwrap();
        fs::write(library.path().join("b.txt"), "第三句。第四句！").unwrap();
        let data = V561DataRoot::open(root.path()).unwrap();
        let mut opened = narrative_library(&data).unwrap();
        opened
            .add_reference(library.path().to_owned(), None, 10)
            .unwrap();
        let candidate = opened.next_candidate(11, 3).unwrap();
        assert_eq!(candidate.sentences.len(), 2);
        let candidate_sentences = candidate.sentences.clone();
        let live = live_with(data);
        let mut inbox = LiveInbox {
            narration: Some(Narration {
                sentences: candidate.sentences.clone(),
                next: 1,
                current: Some(0),
                failure: None,
                source: NarrationSource::Program(ProgramCursor {
                    content_id: candidate.content_id.clone(),
                    round: candidate.round,
                }),
            }),
            pending_candidate: Some(candidate),
            ..Default::default()
        };
        mark_program_pending(&mut inbox, live.data.as_ref().ok(), 0).unwrap();
        inbox.program_receipt = Some(PlaybackState::Complete);
        commit_program_receipt(&live, &mut inbox).unwrap();
        let data = live.data.as_ref().unwrap();
        let first = narrative_library(data).unwrap().catalog(20);
        assert_eq!(first.history, 1);
        let checkpoint = first.checkpoint.unwrap();
        assert_eq!(checkpoint.sentence_index, 1);
        assert!(!checkpoint.pending && !checkpoint.unknown);
        assert!(
            inbox.pending_candidate.is_some(),
            "a content keeps its candidate until its last sentence commits"
        );
        mark_program_pending(&mut inbox, Some(data), 1).unwrap();
        assert!(
            narrative_library(data)
                .unwrap()
                .catalog(21)
                .checkpoint
                .unwrap()
                .pending
        );
        inbox.program_receipt = Some(PlaybackState::Complete);
        commit_program_receipt(&live, &mut inbox).unwrap();
        let second = narrative_library(data).unwrap().catalog(22);
        assert_eq!(second.history, 2);
        let narration = inbox.narration.as_ref().unwrap();
        assert_eq!(narration.sentences.len(), 2);
        assert_ne!(narration.sentences, candidate_sentences);
        assert!(matches!(narration.source, NarrationSource::Program(_)));
        assert_eq!(narration.next, 0);
        assert!(narration.failure.is_none());
    }

    #[test]
    fn program_sentence_without_candidate_refuses_to_start_uncommittable() {
        let mut inbox = LiveInbox {
            narration: Some(Narration {
                sentences: vec!["第一句。".into()],
                next: 0,
                current: None,
                failure: None,
                source: NarrationSource::Program(ProgramCursor {
                    content_id: "c".into(),
                    round: 1,
                }),
            }),
            ..Default::default()
        };
        assert_eq!(
            mark_program_pending(&mut inbox, None, 0),
            Err("NARRATIVE_PENDING_COMMIT".into())
        );
    }
}

#[cfg(test)]
mod p3_interaction_orchestration_tests {
    use super::v561_live_director::Permit;
    use super::*;
    use std::time::Duration;

    fn complete(permit: Permit, samples: u64) -> PlaybackReceipt {
        PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: PlaybackState::Complete,
            played_samples: samples,
            expected_samples: samples,
        }
    }

    #[test]
    fn social_and_reply_contend_for_one_permit_and_mainline_yields_to_nothing() {
        let mut director = LiveDirector::default();
        let mut sequence = 0;
        let now = director_now();
        let social = director_request(
            &mut director,
            &mut sequence,
            DirectorTask::AutoSocial,
            false,
        )
        .unwrap();
        let permit = director.commit_grant(now, social).unwrap();
        assert!(
            director_request(&mut director, &mut sequence, DirectorTask::Reply, false).is_err()
        );
        assert_eq!(director.settle(complete(permit, 120)), Ok(()));

        let reply =
            director_request(&mut director, &mut sequence, DirectorTask::Reply, false).unwrap();
        let permit = director.commit_grant(now, reply).unwrap();
        assert_eq!(permit.task, DirectorTask::Reply);
        assert!(director.settle(complete(permit, 240)).is_ok());

        let mut inbox = LiveInbox {
            director,
            narration: Some(Narration {
                sentences: vec!["主线第一句。".into()],
                next: 0,
                current: None,
                failure: None,
                source: NarrationSource::Plain,
            }),
            ..Default::default()
        };
        let blocked = director_request(
            &mut inbox.director,
            &mut inbox.director_request,
            DirectorTask::AutoSocial,
            true,
        );
        assert_eq!(blocked, Err("BUSY".into()));
        assert!(
            request_director_permit(&mut inbox, DirectorTask::Narration, true).is_ok(),
            "mainline must remain playable when no interaction permit is active"
        );
    }

    #[test]
    fn protection_window_blocks_interaction_requests_from_host_helper() {
        let mut director = LiveDirector::default();
        let mut sequence = 0;
        let base = Duration::from_secs(100);
        for id in 1..=3 {
            let request = DirectorRequest {
                request_id: sequence + 1,
                epoch: director.epoch(),
                task: DirectorTask::Reply,
                has_mainline: false,
                deadline: base
                    + Duration::from_secs(id * 10)
                    + director.policy().candidate_deadline,
            };
            sequence += 1;
            let at = base + Duration::from_secs(id * 10);
            let permit = director.commit_grant(at, request).unwrap();
            assert!(director.settle(complete(permit, 100)).is_ok());
        }
        assert!(director.main_protection_active(base + Duration::from_secs(30)));
        let mut inbox = LiveInbox {
            director,
            director_request: sequence,
            ..Default::default()
        };
        assert_eq!(
            director_request(
                &mut inbox.director,
                &mut inbox.director_request,
                DirectorTask::Reply,
                false,
            ),
            Err("BUSY".into())
        );
        assert_eq!(
            director_request(
                &mut inbox.director,
                &mut inbox.director_request,
                DirectorTask::AutoSocial,
                false,
            ),
            Err("BUSY".into())
        );
        assert!(
            request_director_permit(&mut inbox, DirectorTask::Narration, true).is_ok(),
            "mainline advances during protection"
        );
    }

    #[test]
    fn revocation_and_stale_epoch_block_late_receipts_and_reuse() {
        let mut director = LiveDirector::default();
        let mut sequence = 0;
        let request =
            director_request(&mut director, &mut sequence, DirectorTask::Reply, false).unwrap();
        let permit = director.commit_grant(director_now(), request).unwrap();
        director.set_muted(true);
        assert_eq!(
            director.settle(complete(permit, 120)),
            Err(DirectorError::StaleReceipt)
        );
        assert_eq!(
            director_request(&mut director, &mut sequence, DirectorTask::Reply, false),
            Err("BUSY".into())
        );
        director.set_muted(false);
        let epoch = director.bump_epoch();
        let stale = DirectorRequest {
            request_id: sequence + 1,
            epoch: epoch - 1,
            task: DirectorTask::Reply,
            has_mainline: false,
            deadline: director_now() + director.policy().candidate_deadline,
        };
        assert_eq!(
            director.can_grant(director_now(), stale),
            Err(DirectorError::StaleEpoch)
        );
        assert!(
            director_request(&mut director, &mut sequence, DirectorTask::Reply, false).is_ok(),
            "fresh epoch may speak again"
        );
    }

    #[test]
    fn missing_voice_under_active_permit_marks_unknown_and_blocks_resumption() {
        let mut inbox = LiveInbox {
            narration: Some(Narration {
                sentences: vec!["主线第一句。".into(), "主线第二句。".into()],
                next: 1,
                current: Some(0),
                failure: None,
                source: NarrationSource::Plain,
            }),
            ..Default::default()
        };
        let request = request_director_permit(&mut inbox, DirectorTask::Narration, true).unwrap();
        let permit = inbox
            .director
            .commit_grant(director_now(), request)
            .unwrap();
        assert_eq!(inbox.settle_director(), Some(PlaybackState::Unknown));
        assert!(inbox.director.unknown_position());
        assert_eq!(
            request_director_permit(&mut inbox, DirectorTask::Narration, true),
            Err("BUSY".into())
        );
        let stale = direct_stale_receipt(permit);
        assert_eq!(
            inbox.director.settle(stale),
            Err(DirectorError::StaleReceipt)
        );
    }

    #[test]
    fn sentence_boundary_reply_complete_then_mainline_resumes_at_exact_position() {
        let mut director = LiveDirector::default();
        let mut sequence = 0;
        let now = director_now();
        let reply =
            director_request(&mut director, &mut sequence, DirectorTask::Reply, false).unwrap();
        let permit = director.commit_grant(now, reply).unwrap();
        assert!(director.settle(complete(permit, 4800)).is_ok());
        assert_eq!(director.last_played_sample(), Some(4800));
        assert!(director.active_permit().is_none());

        let mainline =
            director_request(&mut director, &mut sequence, DirectorTask::Narration, true).unwrap();
        let permit = director.commit_grant(now, mainline).unwrap();
        assert_eq!(permit.task, DirectorTask::Narration);
        assert!(director.settle(complete(permit, 9600)).is_ok());
        assert_eq!(director.last_played_sample(), Some(9600));
    }

    fn direct_stale_receipt(permit: Permit) -> PlaybackReceipt {
        PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: PlaybackState::Complete,
            played_samples: 100,
            expected_samples: 100,
        }
    }
}

#[cfg(test)]
mod story_playback_tests {
    use super::*;

    fn seeded_live() -> (tempfile::TempDir, Live) {
        let root = tempfile::tempdir().unwrap();
        let data = V561DataRoot::open(root.path()).unwrap();
        let state = serde_json::json!({
            "schema_version": 1,
            "revision": 1,
            "previous": null,
            "config": {
                "paragraph_min_secs": 20,
                "paragraph_max_secs": 40,
                "sentence_min_secs": 3,
                "sentence_max_secs": 8,
                "chars_per_second": 16
            },
            "topic": "夜航",
            "version": 1,
            "next_request_id": 0,
            "active_branch": "b-1-1",
            "branches": {
                "b-1-1": {
                    "id": "b-1-1",
                    "version": 1,
                    "origin": "topic",
                    "outline": ["第一段"],
                    "paragraphs": [{
                        "index": 0,
                        "sentences": ["第一句。", "第二句。"],
                        "duration_secs": 20,
                        "approved_at_ms": 10
                    }],
                    "revoked": false,
                    "revoked_at_ms": null
                }
            },
            "prefetch": null,
            "in_flight": [],
            "votes": [],
            "vote_round": 0,
            "vote_closes_at_ms": null,
            "history": [],
            "last_failure": null
        });
        assert!(
            data.compare_workbench_setting(V561WorkbenchSetting::StorySkill, None, &state)
                .unwrap()
        );
        let live = Live {
            controller: Mutex::default(),
            runtime: PathBuf::new(),
            data: Ok(data),
            importing: Arc::default(),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        };
        (root, live)
    }

    fn story_narration(sentence_index: usize) -> Narration {
        Narration {
            sentences: vec!["第一句。".into(), "第二句。".into()],
            next: (sentence_index + 1) % 2,
            current: Some(sentence_index),
            failure: None,
            source: NarrationSource::Story(StoryCursor {
                branch_id: "b-1-1".into(),
                version: 1,
                paragraph_index: 0,
                sentence_index,
            }),
        }
    }

    fn cursor(sentence_index: usize) -> StoryCursor {
        StoryCursor {
            branch_id: "b-1-1".into(),
            version: 1,
            paragraph_index: 0,
            sentence_index,
        }
    }

    fn story_inbox(receipt: Option<(StoryCursor, PlaybackState)>) -> LiveInbox {
        LiveInbox {
            narration: Some(story_narration(0)),
            story_receipt: receipt,
            ..Default::default()
        }
    }

    fn history_len(live: &Live) -> usize {
        story_skill(live.data.as_ref().unwrap())
            .unwrap()
            .view()
            .history_len
    }

    #[test]
    fn story_complete_receipt_commits_history_and_ends_after_last_sentence() {
        let (_root, live) = seeded_live();
        let mut inbox = story_inbox(Some((cursor(0), PlaybackState::Complete)));
        commit_story_receipt(&live, &mut inbox).unwrap();
        assert_eq!(history_len(&live), 1);
        let narration = inbox.narration.as_ref().unwrap();
        assert_eq!(narration.failure, None);
        assert_eq!(narration.next, 1);
        match &narration.source {
            NarrationSource::Story(active) => assert_eq!(active.sentence_index, 1),
            _ => panic!("expected story source"),
        }

        inbox.story_receipt = Some((cursor(1), PlaybackState::Complete));
        commit_story_receipt(&live, &mut inbox).unwrap();
        assert_eq!(history_len(&live), 2);
        assert!(inbox.narration.is_none());
    }

    #[test]
    fn story_partial_or_unknown_receipt_never_commits_history() {
        let (_root, live) = seeded_live();
        for state in [PlaybackState::Partial, PlaybackState::Unknown] {
            let mut inbox = story_inbox(Some((cursor(0), state)));
            commit_story_receipt(&live, &mut inbox).unwrap();
            assert_eq!(history_len(&live), 0);
            assert_eq!(
                inbox.narration.as_ref().unwrap().failure.as_deref(),
                Some("STORY_PLAYBACK_INCOMPLETE")
            );
            assert!(inbox.narration.is_some());
        }
    }

    #[test]
    fn story_stale_branch_receipt_is_rejected_without_history() {
        let (_root, live) = seeded_live();
        let stale = StoryCursor {
            branch_id: "b-1-1".into(),
            version: 2,
            paragraph_index: 0,
            sentence_index: 0,
        };
        let mut inbox = LiveInbox {
            narration: Some(Narration {
                sentences: vec!["第一句。".into()],
                next: 0,
                current: Some(0),
                failure: None,
                source: NarrationSource::Story(stale.clone()),
            }),
            story_receipt: Some((stale, PlaybackState::Complete)),
            ..Default::default()
        };
        assert_eq!(
            commit_story_receipt(&live, &mut inbox),
            Err("STORY_STALE_BRANCH".into())
        );
        assert_eq!(history_len(&live), 0);
        assert_eq!(
            inbox.narration.as_ref().unwrap().failure.as_deref(),
            Some("STORY_STALE_BRANCH")
        );
    }

    #[test]
    fn story_playback_excludes_mainline_narration() {
        let (_root, live) = seeded_live();
        live.live_inbox.lock().unwrap().narration = Some(story_narration(0));
        assert_eq!(narration_available(&live), Err("LIVE_VOICE_ACTIVE".into()));
        assert_eq!(
            begin_audio_live(&live, "主线文本。".into()),
            Err("LIVE_VOICE_ACTIVE".into())
        );
        let prefetch = StoryPrefetch {
            branch_id: "b-1-1".into(),
            version: 1,
            paragraph_index: 0,
            sentences: vec!["第一句。".into()],
            duration_secs: 20,
        };
        assert_eq!(
            begin_story_live(&live, prefetch),
            Err("LIVE_VOICE_ACTIVE".into())
        );
        let empty = StoryPrefetch {
            branch_id: "b-1-1".into(),
            version: 1,
            paragraph_index: 0,
            sentences: Vec::new(),
            duration_secs: 20,
        };
        live.live_inbox.lock().unwrap().narration = None;
        assert_eq!(
            begin_story_live(&live, empty),
            Err("STORY_POSITION_INVALID".into())
        );
    }
}

#[cfg(test)]
mod story_prompt_tests {
    use super::*;
    use crate::v561_storytelling_skill::{
        Config as StoryConfig, MemoryStoryStore, StoryGenerator, StorySkill,
    };

    struct PromptFitGenerator {
        chars: usize,
    }

    impl StoryGenerator for PromptFitGenerator {
        fn outline(
            &mut self,
            _topic: &str,
            _version: u64,
        ) -> std::result::Result<Vec<String>, &'static str> {
            Ok(vec!["第一段".to_owned()])
        }

        fn paragraph(
            &mut self,
            _topic: &str,
            _item: &str,
            _index: usize,
            _version: u64,
        ) -> std::result::Result<Vec<String>, &'static str> {
            Ok((0..STORY_PARAGRAPH_SENTENCE_COUNT)
                .map(|_| "字".repeat(self.chars))
                .collect())
        }
    }

    #[test]
    fn story_paragraph_prompt_range_is_accepted_by_default_gate() {
        let prompt = story_paragraph_prompt();
        assert!(prompt.contains(&format!("{STORY_PARAGRAPH_SENTENCE_COUNT} 句")));
        assert!(prompt.contains(&format!(
            "{} 到 {} 个汉字",
            STORY_PARAGRAPH_SENTENCE_MIN_CHARS, STORY_PARAGRAPH_SENTENCE_MAX_CHARS
        )));
        for (chars, expected_secs) in [
            (STORY_PARAGRAPH_SENTENCE_MIN_CHARS, 20_u32),
            (STORY_PARAGRAPH_SENTENCE_MAX_CHARS, 25_u32),
        ] {
            let mut skill = StorySkill::open(
                StoryConfig::default(),
                PromptFitGenerator { chars },
                MemoryStoryStore::default(),
            )
            .unwrap();
            skill.start_topic("夜航故事", 10).unwrap();
            let paragraph = skill.generate_paragraph(20).unwrap();
            assert_eq!(paragraph.sentences.len(), STORY_PARAGRAPH_SENTENCE_COUNT);
            assert_eq!(paragraph.duration_secs, expected_secs);
        }
    }
}
