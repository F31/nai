#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! Current single-room AV entry. No legacy DB or audio-only fallback.
use nai_contracts::v561_live::{Event, Kind};
use nai_contracts::workbench::WorkbenchError;
use nai_foundation_sqlite::v561::{V561AssetKind, V561DataRoot, V561ImportOptions, V561StoreError};
use nai_workbench_host::v561_live::Controller;
use prost::Message;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

fn data_path(data: &V561DataRoot, path: &str) -> Result<PathBuf, String> {
    data.resolve(path)
        .map_err(|_| "DATA_ROOT_UNAVAILABLE".into())
}
struct Live {
    controller: Mutex<Option<(Arc<Controller>, PathBuf)>>,
    runtime: PathBuf,
    data: Result<V561DataRoot, String>,
    importing: Arc<Mutex<()>>,
    error: Mutex<String>,
}
fn controller(live: &Live) -> Result<Arc<Controller>, String> {
    live.controller
        .lock()
        .map_err(|_| "STATE_FAILED")?
        .as_ref()
        .map(|(controller, _)| Arc::clone(controller))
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
    controller(&live)?.prepare()
}
#[tauri::command]
fn v561_live_begin_local(text: String, live: tauri::State<Live>) -> Result<(), String> {
    controller(&live)?.begin_local(text)
}
#[tauri::command]
fn v561_live_start(text: String, live: tauri::State<Live>) -> Result<(), String> {
    controller(&live)?.start(text)
}
#[tauri::command]
fn v561_live_prepare_content(text: String, live: tauri::State<Live>) -> Result<(), String> {
    controller(&live)?.prepare_content(text)
}
#[tauri::command]
fn v561_live_play_prepared(
    text: String,
    obs: Option<bool>,
    live: tauri::State<Live>,
) -> Result<(), String> {
    let controller = controller(&live)?;
    if obs.unwrap_or(false) {
        controller.play_prepared_obs(text)
    } else {
        controller.play_prepared(text)
    }
}
#[tauri::command]
fn v561_live_ask(question: String, live: tauri::State<Live>) -> Result<(), String> {
    controller(&live)?.ask(question)
}
#[tauri::command]
fn v561_live_stop(live: tauri::State<Live>) {
    if let Ok(c) = controller(&live) {
        c.stop();
    }
}
fn load(live: &Live, profile: PathBuf) -> Result<(), String> {
    let data = live.data.as_ref().map_err(Clone::clone)?;
    let logs = data.logs_dir().map_err(|_| "DATA_ROOT_UNAVAILABLE")?;
    if controller(live).is_ok_and(|c| c.status().busy) {
        return Err("BUSY".into());
    }
    if let Ok(old) = controller(live) {
        old.shutdown_wait()?;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "CLOCK_FAILED")?
        .as_nanos();
    let next = Controller::new(
        live.runtime.join("v561_live_control.exe"),
        live.runtime.join("nai-v561-stream-audio-output.exe"),
        profile.clone(),
        logs.join("operator-artifacts")
            .join(format!("session-{stamp}")),
    )?;
    *live.controller.lock().map_err(|_| "STATE_FAILED")? = Some((Arc::new(next), profile));
    *live.error.lock().map_err(|_| "STATE_FAILED")? = String::new();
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

fn setup_checks(profile: &Path) -> Vec<&'static str> {
    let Some(profile) = read_setup_config(profile, 32768) else {
        return vec!["CONFIG_INVALID"];
    };
    let read_config = |field: &str| {
        let value = profile.get(field)?.as_str()?;
        read_setup_config(Path::new(value), 65536)
    };
    let mut issues = Vec::new();
    let speech = read_config("tts_config")
        .and_then(|config| config.get("endpoint")?.as_str().map(str::to_owned))
        .ok_or(WorkbenchError::InvalidArgument)
        .and_then(|endpoint| nai_llm_openai::cosyvoice::probe_health(&endpoint));
    match speech {
        Ok(false) => {}
        Ok(true) => issues.push("SETUP_TTS_BUSY"),
        Err(WorkbenchError::InvalidArgument) => issues.push("SETUP_TTS_CONFIG"),
        Err(WorkbenchError::CapabilityUnavailable) => issues.push("SETUP_TTS_OFFLINE"),
        Err(_) => issues.push("SETUP_TTS_HEALTH_INVALID"),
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
        .map(|(_, profile)| profile.clone());
    let profile = profile.ok_or_else(|| {
        live.error
            .lock()
            .map(|code| code.clone())
            .unwrap_or_else(|_| "STATE_FAILED".into())
    })?;
    tauri::async_runtime::spawn_blocking(move || setup_checks(&profile))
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
fn reference_wav(path: &Path, source: &Path) -> Result<(), String> {
    if source.is_file() {
        fs::copy(source, path).map_err(|_| "DEFAULT_WRITE_FAILED")?;
        return Ok(());
    }
    // One second of 24 kHz mono silence; a technical reference, not a licensed voice.
    let samples = 24_000u32;
    let data_len = samples * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&samples.to_le_bytes());
    wav.extend_from_slice(&(samples * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend(vec![0u8; data_len as usize]);
    fs::write(path, wav).map_err(|_| "DEFAULT_WRITE_FAILED".into())
}
fn default_config(live: &Live) -> Result<PathBuf, String> {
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
    let root = find_root(&live.runtime).ok_or("DEFAULT_ASSETS_MISSING")?;
    let python = python_executable(&root)?;

    // FlashHeadPipeline joins `Model_Lite` and `VAE_LTX` onto checkpoint_dir,
    // so this must be the model family root rather than the Lite subfolder.
    let model_dir = root.join("target-windows/models/SoulX-FlashHead-1_3B");
    let model_lite = model_dir.join("Model_Lite");
    let model_vae = model_dir.join("VAE_LTX");
    let wav2vec_dir = root.join("target-windows/models/wav2vec2-base-960h");
    let portrait = root.join("docs/jjf.jpg");
    // Resident::start requires this exact file name (avatar_stream wire protocol).
    let worker = root.join("scripts/flashhead_stream_worker.py");
    let scripts = root.join("scripts");
    let contracts = root.join("packages/contracts-python/src/generated");
    // FlashHead resolves `flash_head/configs/*.yaml` relative to the worker's
    // working directory, so upstream_dir must be the checked-out upstream
    // package, not the repo's `scripts` (which only holds our glue modules).
    let upstream = root.join("target-windows/flashhead-upstream");
    let source_wav = root.join("target-windows/v561-qwen-restart-check.wav");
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
    let reference_file = data_path(data, "cache/default-reference.wav")?;
    fs::create_dir_all(&temp_dir).map_err(|_| "DEFAULT_WRITE_FAILED")?;
    reference_wav(&reference_file, &source_wav)?;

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
            "face_ratio": 2.0,
            "timeout_ms": 45000,
            "maintenance_timeout_ms": 240000,
            "warmup_samples": 48000,
            "sample_steps": 4
        }),
    )?;
    write_json(
        &tts_config,
        &serde_json::json!({
            "endpoint": "http://127.0.0.1:50000/inference_zero_shot",
            "reference_file": reference_file,
            "prompt_text": "你好，这是数字人直播。<|endofprompt|>",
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
            "tts_warmup_text": "你好，这是数字人直播。",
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
fn v561_live_default_config(live: tauri::State<'_, Live>) -> Result<(), String> {
    let profile = default_config(&live)?;
    load(&live, profile)
}
#[tauri::command]
async fn v561_live_config(live: tauri::State<'_, Live>) -> Result<(), String> {
    if controller(&live).is_ok_and(|c| c.status().busy) {
        return Err("BUSY".into());
    }
    if let Some(path) = rfd::AsyncFileDialog::new()
        .set_title("选择本机音画装配配置")
        .add_filter("音画配置", &["json"])
        .pick_file()
        .await
    {
        load(&live, path.path().to_path_buf())?;
    }
    Ok(())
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
    };
    let Ok(data) = &live.data else { return live };
    if profile.is_none() {
        if let Ok(default) = data.resolve("cache/live-session.json")
            && default.is_file()
        {
            profile = Some(default);
        } else {
            match default_config(&live) {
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
        .invoke_handler(tauri::generate_handler![
            v561_live_status,
            v561_live_prepare,
            v561_live_begin_local,
            v561_live_start,
            v561_live_prepare_content,
            v561_live_play_prepared,
            v561_live_ask,
            v561_live_stop,
            v561_live_config,
            v561_live_default_config,
            v561_live_setup_checks,
            v561_live_import_knowledge
        ])
        .build(context)
        .expect("AV workbench initialization")
        .run(|app, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) && let Ok(c) = controller(&app.state::<Live>())
            {
                c.stop();
            }
        });
}
