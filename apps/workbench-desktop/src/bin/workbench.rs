#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! Current single-room AV entry. No legacy DB or audio-only fallback.
#[cfg(test)]
use nai_composer::conversation::DEFAULT_REFUSAL;
#[cfg(test)]
use nai_composer::narration::NARRATION_SENTENCE_LIMIT;
use nai_composer::{
    conversation::{ConversationMode, ConversationPreferences, PolicyRevisions},
    director_driver::director_request,
    inbox::{
        AutoSocialFailure, AutoSpeakFailure, AvatarBinding, AvatarReply, LiveInboxAction,
        LiveReview, ReviewQueue, SocialKind, auto_social_enable_admission, auto_social_failure,
        auto_speak_failure, avatar_confirm_admission, avatar_enable_admission, chat_review,
        confirm_source_admission, fallback_review, faq_candidate, faq_confirm_admission,
        faq_playing, faq_preview_admission, playback_view, preview_slot, review_action_admission,
        semantic_faq, smart_enable_admission, smart_review_admission, social_answer,
        social_confirm_admission, social_preview, social_preview_admission, start_admission,
        visual_confirm_admission,
    },
    narration::{
        Narration, NarrationSource, NarrationView, ProgramCursor, StoryCursor, split_narration,
    },
    reply::{
        LiveVoiceView, ReplyOrigin, ReplyTiming, active_playback_state, llm_fallback_eligible,
        playback_disposition, review_failure_state, review_spacing, settled_playback_state,
    },
    safety::{LiveSafetyAction, LiveSafetyReceipt},
};
use nai_contracts::identifiers::DATA_ROOT_DIRNAME;
#[cfg(test)]
use nai_contracts::identifiers::{AUDITION_CONTROL_STEM, STREAM_AUDIO_OUTPUT_STEM};
use nai_contracts::studio_live::{Event, Kind};
use nai_contracts::workbench::WorkbenchError;
use nai_studio::{
    avatar_stage,
    avatar_stage::{CropSetting, VisualClock},
    danmaku_bridge, faq as confirmed_faq, gift_thanks,
    live_director::{
        DirectorError, DirectorRequest, DirectorTask, LiveDirector, PlaybackReceipt, PlaybackState,
        director_now,
    },
    narrative_library,
    narrative_library::{CatalogView, NarrativeLibrary, Request as LibraryRequest},
    playback_checkpoint::{CheckpointState, CrashPoint, PlaybackCheckpoint, UnknownDisposition},
    scene,
    session_evidence::{
        CallStatus as EvidenceCallStatus, EventInput, EvidenceLayer, SessionEvidence, TraceStage,
    },
    seven_domain_memory,
    seven_domain_memory::{MemoryDomain, MemoryScope, MemorySubject, SevenDomainMemory},
    storytelling_skill::{
        Config as StoryConfig, FallbackDecision, Prefetch as StoryPrefetch, StoryGenerator,
        StorySkill, VoteOutcome,
    },
    trial,
    unattended_safety::{
        CallKind as SafetyCallKind, CallStatus as SafetyCallStatus, FallbackAction, FaultKind,
        PreflightInput, SafetyPolicy, UnattendedSafety,
    },
    viewer_memory,
};
#[cfg(test)]
use nai_studio::{live_director, storytelling_skill};
use nai_workbench_engine::shell_storage::{
    studio::{
        SqliteLibraryStore, SqliteSevenDomainMemoryStore, SqliteStoryStore, data_path,
        persist_setting_state, setting_state,
    },
    workbench_store::{AssetKind, DataRoot, ImportOptions, StoreError, WorkbenchSetting},
};
use nai_workbench_host::live_supervisor::Controller;
use prost::Message;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

mod asr_settings;
mod chat;
mod faq_catalog;
mod proxy;
#[cfg(test)]
mod same_room_acceptance;
#[path = "faq/semantic.rs"]
mod semantic;
mod stage_mirror;
mod tts_settings;
mod video_library;
mod visual_settings;
mod voice_library;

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
    data: Result<DataRoot, String>,
    importing: Arc<Mutex<()>>,
    trial: Mutex<trial::Trial>,
    recording: Mutex<Option<nai_workbench_host::voice_recorder::Recorder>>,
    live_inbox: Mutex<LiveInbox>,
    error: Mutex<String>,
    drill: Mutex<
        confirmed_faq::drill::Drill<nai_workbench_host::live_supervisor::AutomaticReplyTicket>,
    >,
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
fn trial_enter(live: tauri::State<Live>) -> Result<u32, String> {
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
fn trial_status(live: tauri::State<Live>, epoch: u32) -> Result<Vec<u8>, String> {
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

#[path = "commands/runtime.rs"]
mod runtime_commands;
use runtime_commands::*;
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
fn live_status(live: tauri::State<Live>) -> Vec<u8> {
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
fn live_prepare(live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, Controller::prepare)
}
#[tauri::command]
fn live_begin_local(text: String, live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, |controller| controller.begin_local(text))
}

#[tauri::command]
fn local_scene(
    request: scene::Action,
    live: tauri::State<Live>,
) -> Result<scene::Response, String> {
    use scene::{Action, Draft, MAX_SCENES, Response, Summary, file_name};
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
fn live_start(text: String, live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, |controller| controller.start(text))
}
#[tauri::command]
fn live_prepare_content(text: String, live: tauri::State<Live>) -> Result<(), String> {
    live_action(&live, |controller| controller.prepare_content(text))
}
#[tauri::command]
fn live_play_prepared(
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
fn faq_preview(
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
fn chat_config(
    request: chat::Action,
    live: tauri::State<Live>,
) -> Result<Option<chat::Draft>, String> {
    use chat::Action;
    match request {
        Action::Check { draft } => {
            draft.check()?;
            Ok(Some(draft))
        }
        Action::Read { platform } => {
            chat::read(live.data.as_ref().map_err(Clone::clone)?, platform)
        }
        Action::Save { draft } => {
            let data = live.data.as_ref().map_err(Clone::clone)?;
            let saved = chat::save(data, draft)?;
            if saved.platform() == chat::Platform::Douyin {
                close_live_inbox(&live);
            }
            Ok(Some(saved))
        }
    }
}

#[tauri::command]
fn confirmed_faq_catalog(
    request: faq_catalog::Action,
    live: tauri::State<Live>,
) -> Result<faq_catalog::View, String> {
    let data = live.data.as_ref().map_err(Clone::clone)?;
    if !matches!(request, faq_catalog::Action::Publish { .. }) {
        return faq_catalog::apply(data, request).map(|(view, _)| view);
    }
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
    let mut selected = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    if trial.opened
        || trial
            .audio
            .as_ref()
            .is_some_and(|audio| audio.status().busy)
        || inbox.voice_busy()
        || inbox.bridge.as_ref().is_some_and(|bridge| bridge.running())
        || selected
            .as_ref()
            .and_then(|profile| profile.controller.as_ref())
            .is_some_and(|controller| controller.status().busy)
    {
        return Err("FAQ_PUBLISH_ACTIVE".into());
    }
    let (view, activated) = faq_catalog::apply(data, request)?;
    if let (Some(selected), Some(faq)) = (selected.as_mut(), activated) {
        selected.faq = Ok(faq);
        selected.memory = confirmed_faq::Memory::default();
    }
    Ok(view)
}

#[tauri::command]
fn faq_replay(
    raw: String,
    live: tauri::State<Live>,
) -> Result<Vec<confirmed_faq::fixture::Outcome>, String> {
    let guard = live.controller.lock().map_err(|_| "STATE_FAILED")?;
    let selected = guard.as_ref().ok_or("CONFIG_REQUIRED")?;
    let faq = selected.faq.as_ref().map_err(|error| *error)?;
    confirmed_faq::fixture::replay(&raw, faq).map_err(str::to_owned)
}

#[tauri::command]
fn faq_drill(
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
            nai_workbench_host::live_supervisor::AutomaticReplyTicket::new,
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

/// Ask the live digital human a question. With `audio`, the base64 16 kHz mono
/// WAV clip is transcribed first through the active text model's gateway and
/// the transcript becomes the question; returns the transcript (or `None` for
/// a typed question). Both paths share the same interruption rules.
#[tauri::command]
async fn live_ask(
    question: String,
    audio: Option<String>,
    confirmed_faq: Option<bool>,
    participant: Option<String>,
    live: tauri::State<'_, Live>,
) -> Result<Option<String>, String> {
    let transcript = match audio {
        Some(audio) if !audio.is_empty() => {
            let data = live.data.as_ref().map_err(Clone::clone)?.clone();
            let text = tauri::async_runtime::spawn_blocking(move || transcribe_clip(&data, &audio))
                .await
                .map_err(|_| "STATE_FAILED")??;
            if text.trim().is_empty() {
                return Err("VOICE_TRANSCRIBE_EMPTY".into());
            }
            Some(text)
        }
        _ => None,
    };
    let question = transcript.clone().unwrap_or(question);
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
    })?;
    Ok(transcript)
}
fn voice_output(
    selected: &SelectedSession,
) -> Result<nai_workbench_host::audition_supervisor::Controller, String> {
    let config = read_setup_config(&selected.profile, 32768)
        .and_then(|profile| profile.get("tts_config")?.as_str().map(PathBuf::from))
        .ok_or("CONFIG_INVALID")?;
    // Acceptance harnesses run under libtest, so current_exe() cannot serve
    // --private-audition-control; the real engine/audio programs come from an
    // operator-provided directory instead (same sealed-sentence wire shape).
    #[cfg(test)]
    if let Some(programs) = std::env::var_os("NAI_SAME_ROOM_PROGRAMS").map(PathBuf::from) {
        let suffix = std::env::consts::EXE_SUFFIX;
        return nai_workbench_host::audition_supervisor::Controller::new_private_trial(
            programs.join(format!("{AUDITION_CONTROL_STEM}{suffix}")),
            programs.join(format!("{STREAM_AUDIO_OUTPUT_STEM}{suffix}")),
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
    nai_workbench_host::audition_supervisor::Controller::new_embedded_trial(executable, config)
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

#[path = "inbox_runtime.rs"]
mod inbox_runtime;
use inbox_runtime::*;

#[tauri::command]
fn story_skill(request: StoryRequest, live: tauri::State<Live>) -> Result<StoryResponse, String> {
    domain_commands::story_skill(request, live)
}
#[tauri::command]
fn memory(request: MemoryRequest, live: tauri::State<Live>) -> Result<MemoryResponse, String> {
    domain_commands::memory(request, live)
}
#[tauri::command]
fn playback_checkpoint_command(
    request: CheckpointRequest,
    live: tauri::State<Live>,
) -> Result<CheckpointResponse, String> {
    domain_commands::playback_checkpoint_command(request, live)
}
#[tauri::command]
fn unattended_safety(
    request: SafetyRequest,
    live: tauri::State<Live>,
) -> Result<SafetyResponse, String> {
    domain_commands::unattended_safety(request, live)
}
#[tauri::command]
async fn tts_settings(
    live: tauri::State<'_, Live>,
    request: tts_settings::Action,
) -> Result<tts_settings::Catalog, String> {
    runtime_commands::tts_settings(live, request).await
}
#[tauri::command]
async fn tts_voices(request: tts_settings::Draft) -> Result<Vec<String>, String> {
    runtime_commands::tts_voices(request).await
}
#[tauri::command]
async fn voice_library(
    live: tauri::State<'_, Live>,
    request: voice_library::Request,
) -> Result<voice_library::LibraryView, String> {
    runtime_commands::voice_library(live, request).await
}
#[tauri::command]
fn voice_record(
    live: tauri::State<'_, Live>,
    action: VoiceRecordAction,
) -> Result<serde_json::Value, String> {
    runtime_commands::voice_record(live, action)
}
#[tauri::command]
async fn semantic_settings(
    live: tauri::State<'_, Live>,
    request: semantic::Settings,
) -> Result<Option<serde_json::Value>, String> {
    runtime_commands::semantic_settings(live, request).await
}

#[tauri::command]
async fn asr_settings(
    live: tauri::State<'_, Live>,
    request: asr_settings::Settings,
) -> Result<Option<serde_json::Value>, String> {
    runtime_commands::asr_settings(live, request).await
}

#[tauri::command]
async fn network_proxy(
    live: tauri::State<'_, Live>,
    request: proxy::Action,
) -> Result<Option<serde_json::Value>, String> {
    runtime_commands::network_proxy(live, request).await
}
#[tauri::command]
async fn trial_semantic(
    live: tauri::State<'_, Live>,
    epoch: u32,
    question: String,
) -> Result<Option<semantic::Match>, String> {
    runtime_commands::trial_semantic(live, epoch, question).await
}
#[tauri::command]
async fn trial_control(
    live: tauri::State<'_, Live>,
    epoch: u32,
    action: String,
    text: Option<String>,
    request: Option<u32>,
    participant: Option<String>,
) -> Result<String, String> {
    runtime_commands::trial_control(live, epoch, action, text, request, participant).await
}
#[tauri::command]
async fn live_setup_checks(live: tauri::State<'_, Live>) -> Result<Vec<&'static str>, String> {
    setup::live_setup_checks(live).await
}
#[tauri::command]
async fn live_default_config(
    app: tauri::AppHandle,
    request: visual_settings::Request,
) -> Result<visual_settings::VisualView, String> {
    setup::live_default_config(app, request).await
}
#[tauri::command]
async fn live_config(
    live: tauri::State<'_, Live>,
    export_examples: Option<bool>,
) -> Result<Option<PathBuf>, String> {
    setup::live_config(live, export_examples).await
}
#[tauri::command]
async fn video_catalog(
    request: video_library::Request,
    live: tauri::State<'_, Live>,
) -> Result<video_library::Catalog, String> {
    setup::video_catalog(request, live).await
}
#[tauri::command]
async fn live_import_knowledge(
    source: String,
    authorized: bool,
    live: tauri::State<'_, Live>,
) -> Result<String, String> {
    setup::live_import_knowledge(source, authorized, live).await
}

#[cfg(test)]
#[path = "tests/live_inbox_tests.rs"]
mod live_inbox_tests;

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
    // Guard before resolving the candidate: `next_program_candidate` refreshes
    // and persists the narrative library, so a rejected start must not write.
    // The entry guard intentionally skips the slot-occupancy check: narration
    // keeps `voice_mode` on while it runs, so checking it here would mask the
    // library's own `NARRATIVE_UNKNOWN_POSITION` / `NARRATIVE_REFERENCE_UNAVAILABLE`.
    narration_entry_available(live)?;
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
    narration_slot_check(live, true)
}

/// 启动前置：试音未进行且控制器/TTS 配置可用；不检查讲稿槽占用，
/// 供 `begin_program_live` 在解析讲述库之前只拒绝确定的前置错误，
/// 不遮蔽 `NARRATIVE_UNKNOWN_POSITION` / `NARRATIVE_REFERENCE_UNAVAILABLE`。
fn narration_entry_available(live: &Live) -> Result<(), String> {
    narration_slot_check(live, false)
}

fn narration_slot_check(live: &Live, require_idle: bool) -> Result<(), String> {
    let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
    if trial.opened
        || trial
            .audio
            .as_ref()
            .is_some_and(|audio| audio.status().busy)
    {
        return Err("TRIAL_ACTIVE".into());
    }
    if require_idle {
        let inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        if inbox.voice_mode || inbox.voice_busy() || inbox.narration.is_some() {
            return Err("LIVE_VOICE_ACTIVE".into());
        }
    }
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
    candidate: Option<narrative_library::Candidate>,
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
    let start = LiveInboxAction::start_for(mode);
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
fn live_begin_audio(text: String, live: tauri::State<Live>) -> Result<(), String> {
    begin_audio_live(&live, text)
}

#[tauri::command]
fn live_begin_library(live: tauri::State<Live>) -> Result<(), String> {
    begin_program_live(&live)
}

#[tauri::command]
fn narrative_library(
    request: LibraryRequest,
    live: tauri::State<Live>,
) -> Result<CatalogView, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut library = open_narrative_library(data)?;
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

#[path = "commands/domain.rs"]
mod domain_commands;
use domain_commands::*;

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

/// Applies one evidence action against the data root. Read-only actions
/// (`status`, `trace`, `export-redacted`) never touch SQLite; mutating
/// actions persist with the snapshot read at entry as their CAS baseline.
fn apply_session_evidence(
    data: &DataRoot,
    request: EvidenceRequest,
    now: u64,
) -> Result<EvidenceResponse, String> {
    let read_only = matches!(
        &request,
        EvidenceRequest::Status
            | EvidenceRequest::Trace { .. }
            | EvidenceRequest::ExportRedacted { .. }
    );
    let (mut evidence, expected) = open_session_evidence(data)?;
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
    let save = if read_only {
        Ok(())
    } else {
        save_session_evidence(data, expected.as_ref(), &evidence)
    };
    let (trace, export) = result?;
    save?;
    Ok(EvidenceResponse {
        view: serde_json::to_value(evidence.view()).map_err(|_| "EVIDENCE_IO")?,
        trace,
        export,
    })
}

#[tauri::command]
fn session_evidence(
    request: EvidenceRequest,
    live: tauri::State<Live>,
) -> Result<EvidenceResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    apply_session_evidence(data, request, wall_clock_ms())
}

#[tauri::command]
fn live_safety(
    live: tauri::State<Live>,
    action: LiveSafetyAction,
) -> Result<LiveSafetyReceipt, String> {
    let receipt = {
        let mut inbox = live.live_inbox.lock().map_err(|_| "STATE_FAILED")?;
        inbox.apply_safety(action)
    };
    if let Ok(c) = controller(&live)
        && !matches!(action, LiveSafetyAction::Resume)
        && c.status().busy
    {
        c.stop();
    }
    Ok(receipt)
}

#[tauri::command]
fn live_stop(live: tauri::State<Live>) {
    if let Ok(mut recording) = live.recording.lock() {
        recording.take();
    }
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
#[path = "setup.rs"]
mod setup;
use setup::*;
fn open_data_root(path: Option<PathBuf>) -> Result<DataRoot, String> {
    let path = path
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|value| PathBuf::from(value).join(DATA_ROOT_DIRNAME))
        })
        .ok_or("DATA_ROOT_UNAVAILABLE")?;
    DataRoot::open(path).map_err(|error| match error {
        StoreError::IncompatibleDatabase => "DATA_ROOT_INCOMPATIBLE".into(),
        _ => "DATA_ROOT_UNAVAILABLE".into(),
    })
}
/// Independent desktop smoke: exercise the V6 shell's single-data-root
/// initialization without tauri, devices, models or network. Prints a stable
/// readiness line consumed by scripts/test-workbench-desktop.ps1.
fn run_smoke(data_root: Option<PathBuf>) -> Result<(), String> {
    let data = open_data_root(data_root)?;
    let tts = data
        .resolve("cache/smoke-tts.json")
        .map_err(|_| "DATA_ROOT_UNAVAILABLE")?;
    let session = data
        .resolve("cache/smoke-session.json")
        .map_err(|_| "DATA_ROOT_UNAVAILABLE")?;
    write_json(&tts, &serde_json::json!({"probe": "voice-only"}))?;
    write_json(
        &session,
        &serde_json::json!({"tts_config": tts.to_string_lossy()}),
    )?;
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
        trial: Mutex::new(trial::Trial::default()),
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
        {
            let current = std::env::current_exe().ok();
            if args.len() == 4 && current.as_deref() == Some(Path::new(&args[2])) {
                match nai_workbench_engine::live::control::run(
                    Path::new(&args[1]),
                    Path::new(&args[2]),
                    Path::new(&args[3]),
                ) {
                    Ok(()) => return,
                    Err(code) => eprintln!("[private-video-control] control::run failed: {code}"),
                }
            } else {
                eprintln!(
                    "[private-video-control] identity mismatch: argc={} current_exe={:?} declared={:?}",
                    args.len(),
                    current,
                    args.get(2)
                );
            }
        }
        std::process::exit(1);
    }
    if args.first().is_some_and(|arg| arg == "--pipe") {
        if nai_public_output_keeper::stream_audio_output::run().is_err() {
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
        if nai_workbench_engine::live::audition_control::run_with_mode(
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
    let mut context = tauri::generate_context!("workbench/tauri.conf.json");
    // The mirror channel must exist before `setup()` loads the session
    // profile: the loader patches the profile's mirror field, and a channel
    // created only inside the builder's setup closure would be invisible to
    // it — the field would be stripped and the engine would never publish.
    stage_mirror::install();
    let live = setup();
    // The main window is built in setup so WebView2 can receive explicit
    // browser args; config-declared windows have no such field.
    context.config_mut().app.windows.clear();
    // The stage mirror channel must exist before any session profile is
    // written, so the engine can open it for writing in every session. The
    // `stage://` custom protocol serves the newest mirror JPEG for polling.
    tauri::Builder::default()
        .manage(live)
        .manage(InboxClock::default())
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("nai-inbox".into())
                .spawn(move || run_inbox_clock(handle))?;
            stage_mirror::install();
            let state = app.state::<Live>();
            let profile = state
                .data
                .as_ref()
                .ok()
                .and_then(|data| data.resolve("cache/workbench-webview").ok())
                .map(|path| plain_path(&path));
            let mut builder = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("workbench.html".into()),
            )
            .title("nai · 夜航工作台")
            .inner_size(960.0, 680.0)
            .min_inner_size(680.0, 520.0);
            if let Some(profile) = profile.clone() {
                builder = builder.data_directory(profile);
            }
            #[cfg(windows)]
            if std::env::var_os("NAI_WEBVIEW2_KEEP_SANDBOX").is_none() {
                // Preserve wry's default disabled features when overriding args.
                // This maintenance profile cannot spawn a sandboxed renderer;
                // set NAI_WEBVIEW2_KEEP_SANDBOX=1 to restore the default.
                builder = builder.additional_browser_args(
                    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --no-sandbox",
                );
            }
            builder.build()?;
            // The standalone stage window is created hidden up front with the
            // same webview environment as the main window: a WebView2 browser
            // process cannot be joined with different browser arguments, so the
            // frontend only shows/hides this window instead of creating one.
            let stage_builder = tauri::WebviewWindowBuilder::new(
                app,
                "stage",
                tauri::WebviewUrl::App("workbench.html#mirror".into()),
            )
            .title("nai · 独立舞台")
            .inner_size(480.0, 560.0)
            .min_inner_size(240.0, 200.0)
            .visible(false);
            let stage_window = if let Some(profile) = profile.clone() {
                stage_builder.data_directory(profile)
            } else {
                stage_builder
            };
            #[cfg(windows)]
            let stage_window = if std::env::var_os("NAI_WEBVIEW2_KEEP_SANDBOX").is_none() {
                stage_window.additional_browser_args(
                    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --no-sandbox",
                )
            } else {
                #[allow(unused_mut)]
                let stage_window = stage_window;
                stage_window
            };
            if let Ok(stage) = stage_window.build() {
                let stage_clone = stage.clone();
                // Closing the standalone stage hides it; reopening just shows
                // the same window, so the webview environment never changes.
                stage.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                        stage_clone.hide().ok();
                        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                            api.prevent_close();
                        }
                    }
                });
            } else {
                eprintln!("[stage-mirror] standalone stage window unavailable");
            }
            // Frontend fallback for the menu entry: when the JS window API
            // cannot resolve the pre-created webview, the desktop process
            // still owns it, so showing stays a desktop-side action.
            {
                use tauri::Listener;
                let stage_handle = app.handle().clone();
                app.listen("stage-show", move |_| {
                    if let Some(stage) = stage_handle.get_webview_window("stage") {
                        stage.show().ok();
                    } else {
                        eprintln!("[stage-mirror] stage-show ignored: window unavailable");
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            live_status,
            trial_enter,
            trial_control,
            trial_semantic,
            semantic_settings,
            asr_settings,
            network_proxy,
            tts_settings,
            tts_voices,
            voice_library,
            voice_record,
            trial_status,
            live_prepare,
            live_begin_local,
            live_begin_audio,
            live_begin_library,
            narrative_library,
            story_skill,
            memory,
            playback_checkpoint_command,
            unattended_safety,
            session_evidence,
            local_scene,
            live_start,
            live_prepare_content,
            live_play_prepared,
            live_ask,
            faq_preview,
            faq_drill,
            faq_replay,
            chat_config,
            confirmed_faq_catalog,
            live_inbox,
            live_safety,
            live_stop,
            live_config,
            live_default_config,
            live_setup_checks,
            video_catalog,
            live_import_knowledge
        ])
        .register_uri_scheme_protocol("stage", |_context, request| {
            // The workbench origin polls this protocol from fetch and <img>;
            // without the CORS header the cross-origin fetch is blocked.
            let frame = || {
                tauri::http::Response::builder()
                    .header("access-control-allow-origin", "*")
                    .header("cache-control", "no-store")
            };
            // `stage://status` is a diagnostic probe: where the frame chain
            // stops (engine frames seen, encoder spawn failures, JPEG out).
            let path = request.uri().path().to_owned();
            if path.ends_with("/status") {
                let diagnosis = stage_mirror::status();
                let body = format!(
                    "{{\"channel\":{},\"framesSeen\":{},\"encoderFailures\":{},\"outputFrames\":{},\"epochs\":{}}}",
                    diagnosis.channel,
                    diagnosis.frames_seen,
                    diagnosis.encoder_failures,
                    diagnosis.output_frames,
                    diagnosis.epochs,
                );
                return frame()
                    .status(200)
                    .header("content-type", "application/json")
                    .body(body.into_bytes())
                    .unwrap_or_else(|error| {
                        eprintln!("[stage-mirror] status response error: {error}");
                        tauri::http::Response::builder()
                            .status(500)
                            .body(Vec::new())
                            .expect("stage status fallback response")
                    });
            }
            match stage_mirror::latest_jpeg() {
                Some(jpeg) => frame()
                    .status(200)
                    .header("content-type", "image/jpeg")
                    .body(jpeg),
                None => frame().status(204).body(Vec::new()),
            }
            .unwrap_or_else(|error| {
                eprintln!("[stage-mirror] frame response error: {error}");
                tauri::http::Response::builder()
                    .status(500)
                    .body(Vec::new())
                    .expect("stage frame fallback response")
            })
        })
        .build(context)
        .expect("AV workbench initialization")
        .run(|app, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                app.state::<InboxClock>()
                    .stopped
                    .store(true, std::sync::atomic::Ordering::Release);
                let live = app.state::<Live>();
                if let Ok(c) = controller(&live) {
                    c.stop();
                }
                close_live_inbox(&live);
            }
        });
}

#[cfg(test)]
#[path = "tests/narrative_library_store_tests.rs"]
mod narrative_library_store_tests;

/// Strip the Windows verbatim prefix before handing a path to WebView2.
/// `DataRoot::resolve` canonicalizes for containment checks; WebView2's
/// sandboxed renderer cannot start when its user-data directory is `\\?\...`.
#[cfg(windows)]
fn plain_path(path: &std::path::Path) -> std::path::PathBuf {
    let value = path.to_string_lossy();
    if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        std::path::PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = value.strip_prefix(r"\\?\") {
        std::path::PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

#[cfg(not(windows))]
fn plain_path(path: &std::path::Path) -> std::path::PathBuf {
    path.to_path_buf()
}

#[cfg(test)]
mod plain_path_tests {
    use super::plain_path;
    use std::path::Path;

    #[test]
    fn strips_verbatim_prefixes() {
        assert_eq!(
            plain_path(Path::new(
                r"\\?\C:\Users\32791\AppData\Local\nai-workbench\cache\workbench-webview"
            )),
            Path::new(r"C:\Users\32791\AppData\Local\nai-workbench\cache\workbench-webview")
        );
        assert_eq!(
            plain_path(Path::new(r"\\?\UNC\host\share\profile")),
            Path::new(r"\\host\share\profile")
        );
        assert_eq!(plain_path(Path::new(r"C:\plain")), Path::new(r"C:\plain"));
    }
}

#[cfg(test)]
#[path = "tests/program_checkpoint_tests.rs"]
mod program_checkpoint_tests;

#[cfg(test)]
#[path = "tests/p3_interaction_orchestration_tests.rs"]
mod p3_interaction_orchestration_tests;

#[cfg(test)]
#[path = "tests/story_playback_tests.rs"]
mod story_playback_tests;

#[cfg(test)]
#[path = "tests/story_prompt_tests.rs"]
mod story_prompt_tests;

#[cfg(test)]
#[path = "tests/session_evidence_tests.rs"]
mod session_evidence_tests;
