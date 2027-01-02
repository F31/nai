use super::*;

pub(super) fn open_narrative_library(
    data: &DataRoot,
) -> std::result::Result<NarrativeLibrary<SqliteLibraryStore<'_>>, String> {
    NarrativeLibrary::open(SqliteLibraryStore::new(data)).map_err(|code| code.to_owned())
}

pub(super) fn seven_domain_memory(
    data: &DataRoot,
) -> std::result::Result<SevenDomainMemory<SqliteSevenDomainMemoryStore<'_>>, String> {
    SevenDomainMemory::open(SqliteSevenDomainMemoryStore::new(data)).map_err(|code| code.to_owned())
}

pub(super) fn playback_checkpoint(
    data: &DataRoot,
) -> std::result::Result<(PlaybackCheckpoint, Option<serde_json::Value>), String> {
    let stored = data
        .workbench_setting(WorkbenchSetting::PlaybackCheckpoint)
        .map_err(|_| "CHECKPOINT_IO".to_owned())?;
    let expected = stored.clone();
    Ok((
        PlaybackCheckpoint::open(stored).map_err(|code| code.to_owned())?,
        expected,
    ))
}

pub(super) fn save_playback_checkpoint(
    data: &DataRoot,
    expected: Option<&serde_json::Value>,
    checkpoint: &PlaybackCheckpoint,
) -> std::result::Result<(), String> {
    let value = checkpoint.persist().map_err(|code| code.to_owned())?;
    if !data
        .compare_workbench_setting(WorkbenchSetting::PlaybackCheckpoint, expected, &value)
        .map_err(|_| "CHECKPOINT_IO".to_owned())?
    {
        return Err("CHECKPOINT_CONFLICT".to_owned());
    }
    Ok(())
}

pub(super) fn open_unattended_safety(
    data: &DataRoot,
) -> std::result::Result<(UnattendedSafety, Option<serde_json::Value>), String> {
    let stored = data
        .workbench_setting(WorkbenchSetting::UnattendedSafety)
        .map_err(|_| "SAFETY_IO".to_owned())?;
    let expected = stored.clone();
    Ok((
        UnattendedSafety::open(stored).map_err(|code| code.to_owned())?,
        expected,
    ))
}

pub(super) fn save_unattended_safety(
    data: &DataRoot,
    expected: Option<&serde_json::Value>,
    safety: &UnattendedSafety,
) -> std::result::Result<(), String> {
    let value = safety.persist().map_err(|code| code.to_owned())?;
    if !data
        .compare_workbench_setting(WorkbenchSetting::UnattendedSafety, expected, &value)
        .map_err(|_| "SAFETY_IO".to_owned())?
    {
        return Err("SAFETY_CONFLICT".to_owned());
    }
    Ok(())
}

pub(super) fn open_session_evidence(
    data: &DataRoot,
) -> std::result::Result<(SessionEvidence, Option<serde_json::Value>), String> {
    let stored = data
        .workbench_setting(WorkbenchSetting::SessionEvidence)
        .map_err(|_| "EVIDENCE_IO".to_owned())?;
    let expected = stored.clone();
    Ok((
        SessionEvidence::open(stored).map_err(|code| code.to_owned())?,
        expected,
    ))
}

pub(super) fn save_session_evidence(
    data: &DataRoot,
    expected: Option<&serde_json::Value>,
    evidence: &SessionEvidence,
) -> std::result::Result<(), String> {
    let value = evidence.persist().map_err(|code| code.to_owned())?;
    if !data
        .compare_workbench_setting(WorkbenchSetting::SessionEvidence, expected, &value)
        .map_err(|_| "EVIDENCE_IO".to_owned())?
    {
        return Err("EVIDENCE_CONFLICT".to_owned());
    }
    Ok(())
}

/// 故事生成端口：仅使用已激活且已授权的本地/API 文本模型，不编造备用文本。
pub(super) struct ConfiguredStoryGenerator<'a> {
    pub(super) data: &'a DataRoot,
}

pub(super) fn story_model(data: &DataRoot) -> std::result::Result<semantic::Config, &'static str> {
    active_text_model(data)
        .map_err(|_| "STORY_GENERATION_FAILED")?
        .ok_or("STORY_GENERATION_FAILED")
}

pub(super) fn parse_story_items(
    raw: &str,
    key: &str,
) -> std::result::Result<Vec<String>, &'static str> {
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
pub(super) const STORY_PARAGRAPH_SENTENCE_COUNT: usize = 5;
pub(super) const STORY_PARAGRAPH_SENTENCE_MIN_CHARS: usize = 64;
pub(super) const STORY_PARAGRAPH_SENTENCE_MAX_CHARS: usize = 72;

/// 模型偶尔把多句合并进一个数组元素；按句末标点做确定性切句，
/// 仅归一化输出形状，句长与总时长仍由 StorySkill::validate_candidates 严格判定。
pub(super) fn normalize_story_sentences(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let mut start = 0;
        let mut parts = Vec::new();
        for (idx, ch) in item.char_indices() {
            if matches!(ch, '。' | '！' | '？' | '；' | '!' | '?') {
                let end = idx + ch.len_utf8();
                let sentence = item[start..end].trim();
                if !sentence.is_empty() {
                    parts.push(sentence.to_owned());
                }
                start = end;
            }
        }
        let tail = item[start..].trim();
        if !tail.is_empty() {
            parts.push(tail.to_owned());
        }
        // 纯标点归一化：补齐缺失的句末中文句号以稳定 TTS 句间停顿，
        // 不改动任何文字内容；句长与总时长仍由 StorySkill::validate_candidates 判定。
        for mut part in parts {
            if !part.ends_with(['。', '！', '？', '；', '!', '?']) {
                part.push('。');
            }
            out.push(part);
        }
    }
    out
}

pub(super) fn story_paragraph_prompt() -> String {
    format!(
        "你是直播故事电台的撰稿人。只输出 JSON 对象 {{\"sentences\":[\"...\"]}}，按给定段落标题原创一段 20 到 40 秒中文口播：严格输出 {count} 句，不多不少。硬性格式：sentences 数组恰好 {count} 个字符串元素，每个元素只放 1 句且必须以中文句号「。」结束，句末句号不可省略，禁止把多句合并进同一元素，也禁止把一句拆成多个元素；每句 {min} 到 {max} 个汉字（不含标点），整段 {total_min} 到 {total_max} 个汉字，下限不可少于，必须写满；不得编造业务事实、价格或承诺；不要输出 JSON 以外的文字。",
        count = STORY_PARAGRAPH_SENTENCE_COUNT,
        min = STORY_PARAGRAPH_SENTENCE_MIN_CHARS,
        max = STORY_PARAGRAPH_SENTENCE_MAX_CHARS,
        total_min = STORY_PARAGRAPH_SENTENCE_COUNT * STORY_PARAGRAPH_SENTENCE_MIN_CHARS,
        total_max = STORY_PARAGRAPH_SENTENCE_COUNT * STORY_PARAGRAPH_SENTENCE_MAX_CHARS,
    )
}

impl StoryGenerator for ConfiguredStoryGenerator<'_> {
    fn outline(
        &mut self,
        topic: &str,
        version: u64,
    ) -> std::result::Result<Vec<String>, &'static str> {
        let config = story_model(self.data)?;
        let system = "你是直播故事电台的大纲编辑。只输出 JSON 对象 {\"items\":[\"...\"]}，给出 3 到 8 个中文段落标题，内容原创、不含未确认业务事实。不要输出其它文字。".to_owned();
        let input = serde_json::json!({"topic": topic, "branch_version": version}).to_string();
        let proxy = proxy_setting(self.data).map_err(|_| "STORY_GENERATION_FAILED")?;
        let raw = semantic::story_completion(config, system, input, proxy)?;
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
            "requirements": {
                "sentences": STORY_PARAGRAPH_SENTENCE_COUNT,
                "hanzi_per_sentence_min": STORY_PARAGRAPH_SENTENCE_MIN_CHARS,
                "hanzi_per_sentence_max": STORY_PARAGRAPH_SENTENCE_MAX_CHARS,
                "total_hanzi_min": STORY_PARAGRAPH_SENTENCE_COUNT * STORY_PARAGRAPH_SENTENCE_MIN_CHARS,
                "sentence_ending": "。",
            },
        })
        .to_string();
        let proxy = proxy_setting(self.data).map_err(|_| "STORY_GENERATION_FAILED")?;
        let raw = semantic::story_completion(config, system, input, proxy)?;
        let sentences = normalize_story_sentences(parse_story_items(&raw, "sentences")?);
        #[cfg(debug_assertions)]
        if std::env::var_os("NAI_TRACE_STORY").is_some() {
            eprintln!(
                "STORY_PARAGRAPH sentences={} char_lens={:?}",
                sentences.len(),
                sentences
                    .iter()
                    .map(|s| s.chars().count())
                    .collect::<Vec<_>>()
            );
        }
        Ok(sentences)
    }
}

pub(super) fn open_story_skill(
    data: &DataRoot,
) -> std::result::Result<StorySkill<ConfiguredStoryGenerator<'_>, SqliteStoryStore<'_>>, String> {
    StorySkill::open(
        StoryConfig::default(),
        ConfiguredStoryGenerator { data },
        SqliteStoryStore::new(data),
    )
    .map_err(|code| code.to_owned())
}

pub(super) fn text_model_state(data: &DataRoot) -> Result<Option<serde_json::Value>, String> {
    use semantic::{Catalog, Config};
    setting_state(data, WorkbenchSetting::TextModels, || {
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

pub(super) fn speech_model_state(data: &DataRoot) -> Result<Option<serde_json::Value>, String> {
    setting_state(data, WorkbenchSetting::SpeechModels, || {
        let path = data_path(data, "tts-settings.json")?;
        if !path.is_file() {
            return Ok(None);
        }
        let catalog = tts_settings::Catalog::from_value(
            read_setup_config(&path, 180_000).ok_or("TTS_CONFIG_INVALID")?,
        )?;
        serde_json::to_value(catalog)
            .map(Some)
            .map_err(|_| "TTS_CONFIG_INVALID".into())
    })
}

pub(super) fn active_text_model(data: &DataRoot) -> Result<Option<semantic::Config>, String> {
    text_model_state(data)?
        .map(semantic::Catalog::from_value)
        .transpose()
        .map(|catalog| catalog.and_then(|catalog| catalog.active().cloned()))
        .map_err(str::to_owned)
}

/// Saved ASR catalog (model config →「ASR 语音模型」). No legacy-file import:
/// the tab starts empty and falls back to the text-model gateway until the
/// operator saves an ASR entry.
pub(super) fn asr_model_state(data: &DataRoot) -> Result<Option<serde_json::Value>, String> {
    setting_state(data, WorkbenchSetting::AsrModels, || Ok(None))
}

pub(super) fn active_asr_model(data: &DataRoot) -> Result<Option<asr_settings::Config>, String> {
    asr_model_state(data)?
        .map(asr_settings::Catalog::from_value)
        .transpose()
        .map(|catalog| catalog.and_then(|catalog| catalog.active().cloned()))
        .map_err(str::to_owned)
}

/// Explicit proxy for external requests, read from the network-proxy
/// setting row. `None` when disabled or unset.
pub(super) fn proxy_setting(data: &DataRoot) -> std::result::Result<Option<String>, String> {
    let stored = setting_state(data, WorkbenchSetting::NetworkProxy, || Ok(None))?;
    let Some(value) = stored else {
        return Ok(None);
    };
    let state: crate::proxy::State =
        serde_json::from_value(value).map_err(|_| "PROXY_URL_INVALID".to_owned())?;
    Ok(state.proxy())
}

pub(super) async fn network_proxy(
    live: tauri::State<'_, Live>,
    request: crate::proxy::Action,
) -> Result<Option<serde_json::Value>, String> {
    let data = live.data.as_ref().map_err(Clone::clone)?;
    match request {
        crate::proxy::Action::Read => {
            let stored = setting_state(data, WorkbenchSetting::NetworkProxy, || Ok(None))?;
            Ok(Some(stored.unwrap_or(
                serde_json::json!({"enabled": false, "url": ""}),
            )))
        }
        crate::proxy::Action::Save { enabled, url } => {
            let state = crate::proxy::State { enabled, url };
            state.validate().map_err(str::to_owned)?;
            let stored = setting_state(data, WorkbenchSetting::NetworkProxy, || Ok(None))?;
            let saved = persist_setting_state(
                data,
                WorkbenchSetting::NetworkProxy,
                stored.as_ref(),
                &state,
            )?;
            Ok(Some(saved))
        }
    }
}

pub(super) async fn tts_settings(
    live: tauri::State<'_, Live>,
    request: tts_settings::Action,
) -> Result<tts_settings::Catalog, String> {
    use tts_settings::{Action, Catalog};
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
        WorkbenchSetting::SpeechModels,
        stored.as_ref(),
        &catalog,
    )?;
    Catalog::from_value(saved).map_err(str::to_owned)
}

pub(super) async fn tts_voices(request: tts_settings::Draft) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || request.list_voices())
        .await
        .map_err(|_| "TTS_CONFIG_IO")?
        .map_err(str::to_owned)
}

pub(super) async fn voice_library(
    live: tauri::State<'_, Live>,
    request: voice_library::Request,
) -> Result<voice_library::LibraryView, String> {
    use voice_library::Request;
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
        voice_library::handle(&data, request, source).map_err(str::to_owned)
    })
    .await
    .map_err(|_| "VOICE_LIBRARY_IO")?
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum VoiceRecordAction {
    Start,
    Stop,
    AskStart,
    AskStop,
    AskCancel,
    /// Poll-only: the current input peak since the previous poll. Always
    /// succeeds so a stale frontend cannot wedge the meter.
    Level,
}

/// Decode one recorded question clip and run bounded speech-to-text through
/// the active text model's gateway. Malformed uploads are rejected before any
/// network call; the base64 payload never enters logs.
pub(super) fn transcribe_clip(data: &DataRoot, audio: &str) -> Result<String, String> {
    use base64::Engine as _;
    let limit = nai_workbench_host::llm_provider::AUDIO_MAX_BYTES;
    let max_chars = limit.div_ceil(3).saturating_mul(4).saturating_add(4);
    if audio.is_empty() || audio.len() > max_chars {
        return Err("VOICE_AUDIO_INVALID".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(audio.as_bytes())
        .map_err(|_| "VOICE_AUDIO_INVALID")?;
    if bytes.len() < 44
        || bytes.len() > limit
        || &bytes[0..4] != b"RIFF"
        || &bytes[8..12] != b"WAVE"
    {
        return Err("VOICE_AUDIO_INVALID".into());
    }
    let proxy = proxy_setting(data)?;
    // Prefer the dedicated ASR model (「ASR 语音模型」页签); without a saved
    // ASR entry, fall back to the text-model gateway (fixed whisper-1).
    if let Some(config) = active_asr_model(data)? {
        return config.transcribe(&bytes, proxy).map_err(str::to_owned);
    }
    let config = active_text_model(data)?.ok_or("LLM_NOT_CONFIGURED")?;
    config.transcribe(&bytes, proxy).map_err(str::to_owned)
}

/// Bounded microphone recording: `Start`/`Stop` capture a voice-cloning clip
/// (≤ 60 s, 16 kHz mono WAV staged under the data root); `AskStart`/`AskStop`
/// capture one live question while the digital human is playing prepared
/// content, and `AskCancel` drops an in-flight capture without using it.
/// Recording never auto-starts.
pub(super) fn voice_record(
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
            let recorder =
                nai_workbench_host::voice_recorder::start_default().map_err(str::to_owned)?;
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
            let clip = recorder.stop().map_err(str::to_owned)?;
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let path = data_path(data, "cache/voice-recording.wav")?;
            std::fs::write(&path, &clip.wav_bytes).map_err(|_| "VOICE_LIBRARY_IO")?;
            Ok(serde_json::json!({
                "duration_ms": clip.duration_ms,
                "overflowed": overflowed,
                "audio": base64::engine::general_purpose::STANDARD.encode(&clip.wav_bytes),
            }))
        }
        VoiceRecordAction::AskStart => {
            if live.trial.try_lock().map_err(|_| "BUSY")?.opened {
                return Err("TRIAL_ACTIVE".into());
            }
            {
                let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
                if inbox.voice_mode || inbox.voice_busy() || inbox.narration.is_some() {
                    return Err("LIVE_VOICE_ACTIVE".into());
                }
            }
            let mut slot = live.recording.lock().map_err(|_| "STATE_FAILED")?;
            if slot.is_some() {
                return Err("BUSY".into());
            }
            let recorder =
                nai_workbench_host::voice_recorder::start_default().map_err(str::to_owned)?;
            *slot = Some(recorder);
            Ok(serde_json::json!({"recording": true}))
        }
        VoiceRecordAction::AskStop => {
            let recorder = live
                .recording
                .lock()
                .map_err(|_| "STATE_FAILED")?
                .take()
                .ok_or("VOICE_RECORD_NOT_STARTED")?;
            let overflowed = recorder.overflowed();
            let clip = recorder.stop().map_err(str::to_owned)?;
            Ok(serde_json::json!({
                "duration_ms": clip.duration_ms,
                "overflowed": overflowed,
                "audio": base64::engine::general_purpose::STANDARD.encode(&clip.wav_bytes),
            }))
        }
        VoiceRecordAction::AskCancel => {
            let mut slot = live.recording.lock().map_err(|_| "STATE_FAILED")?;
            if slot.take().is_none() {
                return Err("VOICE_RECORD_NOT_STARTED".into());
            }
            Ok(serde_json::json!({"recording": false}))
        }
        VoiceRecordAction::Level => {
            let slot = live.recording.lock().map_err(|_| "STATE_FAILED")?;
            match slot.as_ref() {
                Some(recorder) => Ok(serde_json::json!({
                    "recording": true,
                    "peak": recorder.input_peak(),
                })),
                None => Ok(serde_json::json!({"recording": false, "peak": null})),
            }
        }
    }
}

pub(super) async fn semantic_settings(
    live: tauri::State<'_, Live>,
    request: semantic::Settings,
) -> Result<Option<serde_json::Value>, String> {
    use semantic::{Catalog, Settings};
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
            let proxy = proxy_setting(data)?;
            tauri::async_runtime::spawn_blocking(move || config.test_model(proxy))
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
        WorkbenchSetting::TextModels,
        stored.as_ref(),
        &catalog,
    )?;
    Ok(Some(Catalog::from_value(saved)?.view()))
}

pub(super) async fn asr_settings(
    live: tauri::State<'_, Live>,
    request: asr_settings::Settings,
) -> Result<Option<serde_json::Value>, String> {
    use asr_settings::{Catalog, Settings};
    let data = live.data.as_ref().map_err(Clone::clone)?;
    if let Settings::Check { ref name } | Settings::TestModel { ref name } = request {
        let catalog = asr_model_state(data)?
            .map(Catalog::from_value)
            .transpose()?
            .unwrap_or_default();
        let config = catalog.get(name).cloned().ok_or("ASR_MODEL_NAME_INVALID")?;
        if matches!(request, Settings::Check { .. }) {
            config.check_credential()?;
        } else {
            let proxy = proxy_setting(data)?;
            tauri::async_runtime::spawn_blocking(move || config.test_model(proxy))
                .await
                .map_err(|_| "LLM_REQUEST_FAILED")??;
        }
        return Ok(None);
    }
    let _guard = live.importing.try_lock().map_err(|_| "BUSY")?;
    let stored = asr_model_state(data)?;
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
    let saved =
        persist_setting_state(data, WorkbenchSetting::AsrModels, stored.as_ref(), &catalog)?;
    Ok(Some(Catalog::from_value(saved)?.view()))
}

pub(super) fn trial_semantic_config(
    live: &Live,
    selected: &SelectedSession,
) -> Result<semantic::Config, String> {
    use semantic;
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

pub(super) async fn trial_semantic(
    live: tauri::State<'_, Live>,
    epoch: u32,
    question: String,
) -> Result<Option<semantic::Match>, String> {
    use semantic;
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
    let proxy = proxy_setting(live.data.as_ref().map_err(Clone::clone)?)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        semantic::search(config, question, candidates, worker, proxy)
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

pub(super) fn stage_bridge_reply(
    trial: &mut trial::Trial,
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

pub(super) async fn preview_bridge_reply(
    live: &Live,
    epoch: u32,
    request: u32,
) -> Result<String, String> {
    use semantic;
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
    let proxy = proxy_setting(live.data.as_ref().map_err(Clone::clone)?)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        semantic::search(config, question, candidates, worker, proxy)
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

pub(super) async fn trial_control(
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
                .is_some_and(danmaku_bridge::Bridge::running)
            {
                let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
                let address = inbox.bridge_address(&live)?;
                let log = bridge_log(&live);
                danmaku_bridge::log_line(log.as_ref(), "command: trial_control bridge_start");
                trial.bridge = Some(danmaku_bridge::Bridge::start_with(address, false, log)?);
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
                        .is_some_and(danmaku_bridge::Bridge::running)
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
            trial.audio = Some(Box::new(audio));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_story_sentences_splits_merged_elements_without_inventing_text() {
        assert_eq!(
            normalize_story_sentences(vec!["第一句。第二句！第三句？".into()]),
            vec!["第一句。", "第二句！", "第三句？"]
        );
        assert_eq!(
            normalize_story_sentences(vec!["  第一句。  ".into(), "第二句。".into()]),
            vec!["第一句。", "第二句。"]
        );
        assert_eq!(
            normalize_story_sentences(vec![
                "没有句末标点的第一句".into(),
                "第二句，也没有句号".into()
            ]),
            vec!["没有句末标点的第一句。", "第二句，也没有句号。"]
        );
        assert_eq!(
            normalize_story_sentences(vec!["   ".into()]),
            Vec::<String>::new()
        );
    }
}
