use super::*;
use nai_workbench_engine::display::output::OutputRatio;
use serde::Deserialize;

pub(super) fn load(live: &Live, profile: PathBuf) -> Result<(), String> {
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
    let faq = faq_catalog::published(data).map_err(|_| "FAQ_CONFIG_INVALID");
    if controller(live).is_ok_and(|c| c.status().busy) {
        return Err("BUSY".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "CLOCK_FAILED")?
        .as_nanos();
    let mut values = read_setup_config(&profile, 32768).ok_or("CONFIG_INVALID")?;
    // Session profiles written before the stage mirror round lack the desktop-
    // owned channel name, and an existing profile is never regenerated: the
    // engine would silently skip frame publication and the stage would fall
    // back to the preview forever. Patch the file in place whenever the
    // recorded channel is missing or stale (the channel is recreated with a
    // new pid on every desktop launch).
    let channel = stage_mirror::channel_name();
    {
        let object = values.as_object_mut().ok_or("CONFIG_INVALID")?;
        let mut dirty = false;
        // Only patch the mirror field when the desktop channel exists: `None`
        // here means the channel was not created yet (an ordering regression
        // upstream), and rewriting the field to absent would silently disable
        // mirroring.
        let recorded = object.get("mirror").and_then(|value| value.as_str());
        if let Some(name) = channel.as_deref()
            && recorded != Some(name)
        {
            object.insert("mirror".into(), serde_json::json!(name));
            dirty = true;
        }
        // The engine's native output window is the fallback display only: the
        // workbench stage windows are the primary ones. Profiles written before
        // the flag existed are patched to hide the window as well (it stays the
        // render target); failure is tolerable, one session at a time.
        if object
            .get("hide_output_window")
            .and_then(|value| value.as_bool())
            != Some(true)
        {
            object.insert("hide_output_window".into(), serde_json::json!(true));
            dirty = true;
        }
        // The engine reads the on-disk file, so patches have to land there even
        // when no snapshot rewrite happens below.
        if dirty && let Ok(text) = serde_json::to_string(&values) {
            let _ = std::fs::write(&profile, text);
        }
    }
    let mut profile_files = Vec::new();
    let settings = speech_model_state(data)?;
    let semantic = active_text_model(data)?;
    let cache = data_path(data, "cache")?;
    if let Some(saved) = settings {
        let catalog = tts_settings::Catalog::from_value(saved)?;
        let draft = catalog.active().ok_or("TTS_CONFIG_INVALID")?;
        let voice_only = values
            .get("avatar_config")
            .is_none_or(serde_json::Value::is_null);
        let speech = tts_settings::staged(&cache, &draft.session_config(voice_only)?)?;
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
        let snapshot = tts_settings::staged(&cache, &values)?;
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

pub(super) fn read_setup_config(path: &Path, max_bytes: u64) -> Option<serde_json::Value> {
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

pub(super) fn setup_checks(profile: &Path, check_video: bool) -> Vec<&'static str> {
    let Some(profile) = read_setup_config(profile, 32768) else {
        return vec!["CONFIG_INVALID"];
    };
    let read_config = |field: &str| {
        let value = profile.get(field)?.as_str()?;
        read_setup_config(Path::new(value), 65536)
    };
    let mut issues = Vec::new();
    let speech = read_config("tts_config")
        .and_then(|config| {
            serde_json::from_value::<nai_workbench_host::tts_provider::Config>(config).ok()
        })
        .ok_or(WorkbenchError::InvalidArgument)
        .and_then(|config| nai_workbench_host::tts_provider::check_config(&config));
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
    match nai_runtime_core::dependency_probe::obs_running() {
        Some(false) => issues.push("SETUP_OBS_STOPPED"),
        None => issues.push("SETUP_OBS_UNKNOWN"),
        Some(true) => {}
    }
    issues
}

pub(super) async fn live_setup_checks(
    live: tauri::State<'_, Live>,
) -> Result<Vec<&'static str>, String> {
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
const BACKEND_DESCRIPTOR: &str = "scripts/avatar-backend.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BackendDescriptor {
    schema: String,
    isolated_worker: IsolatedWorkerDescriptor,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IsolatedWorkerDescriptor {
    entry: String,
    executable: ExecutableDescriptor,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecutableDescriptor {
    env: Option<String>,
    candidates: Vec<String>,
    path_names: Vec<String>,
    probe_args: Vec<String>,
    wire_probe: String,
    runtime_probe: String,
    accelerator_probe: String,
}
pub(super) struct WorkerRuntime {
    pub executable: PathBuf,
    pub entry: PathBuf,
}
fn read_backend_descriptor(root: &Path) -> Option<BackendDescriptor> {
    let bytes = fs::read(root.join(BACKEND_DESCRIPTOR)).ok()?;
    if bytes.len() > 8192 {
        return None;
    }
    let descriptor: BackendDescriptor = serde_json::from_slice(&bytes).ok()?;
    (descriptor.schema == "nai.avatar-backend.v1").then_some(descriptor)
}
fn relative_path(root: &Path, value: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    if path.as_os_str().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return None;
    }
    Some(root.join(path))
}
/// Probe the declared isolated runtime in one bounded interpreter process.
/// The three layers fail differently: the wire layer (`google.protobuf`,
/// `numpy`, `soxr`) kills the worker before it can write a startup-failure
/// record, while a missing CUDA torch only shows up as
/// MODEL_PREPARATION_FAILED with the worker log as the sole clue. The
/// repo-local FlashHead venv carries both layers; the worker venv carries only
/// the wire layer, so it must not win because it is found first. Each candidate
/// runs in a single hidden interpreter (no console window, one import cost)
/// that reports which layer passed.
fn probe_layers(
    executable: &Path,
    args: &[String],
    wire: &str,
    runtime: &str,
    accelerator: &str,
) -> (bool, bool, bool) {
    let literal = |code: &str| serde_json::to_string(code).unwrap_or_else(|_| "\"\"".into());
    let mut script = String::from(
        "def _p(c):\n    try:\n        exec(compile(c, '<nai-probe>', 'exec'), {'__name__': 'nai_probe'})\n        return True\n    except BaseException:\n        return False\n",
    );
    script.push_str(&format!("w = _p({})\n", literal(wire)));
    script.push_str(&format!("r = w and _p({})\n", literal(runtime)));
    script.push_str(&format!("a = r and _p({})\n", literal(accelerator)));
    script.push_str("print(('1' if w else '0') + ('1' if r else '0') + ('1' if a else '0'))\n");
    // Probe in the same isolated environment as the avatar worker: an Explorer
    // or shell-launched desktop process may carry PYTHONHOME/PYTHONPATH/user
    // variables that break imports here while the sealed worker still works.
    let mut command = std::process::Command::new(executable);
    command.env_clear();
    for name in [
        "SystemRoot",
        "WINDIR",
        "PATH",
        "CUDA_PATH",
        "CUDA_HOME",
        "TEMP",
        "TMP",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, plain_path(Path::new(&value)));
        }
    }
    command
        .args(args)
        .arg(script)
        .env("PYTHONUTF8", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("PYTHONFAULTHANDLER", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: python.exe is a console-subsystem program, so
        // without this flag every probe flashes a console window on the
        // operator's desktop while switching portraits.
        command.creation_flags(0x08000000);
    }
    let output = match command.output() {
        Ok(output) if output.status.success() => output,
        _ => return (false, false, false),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let verdict = text.lines().rev().find(|line| {
        line.len() >= 3
            && line
                .bytes()
                .take(3)
                .all(|byte| byte == b'0' || byte == b'1')
    });
    match verdict {
        Some(line) => (
            line.starts_with('1'),
            line[1..].starts_with('1'),
            line[2..].starts_with('1'),
        ),
        None => (false, false, false),
    }
}

/// Successful probes are cached per process, keyed by the resolution inputs
/// (root, env override, descriptor fields, PATH). Switching portraits used to
/// re-run every probe twice per click; the interpreter only needs to be found
/// once, and a stale path is re-resolved when it disappears.
fn probe_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, PathBuf>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, PathBuf>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn resolve_executable(root: &Path, spec: &ExecutableDescriptor) -> Result<PathBuf, String> {
    let env_value = spec.env.as_deref().and_then(std::env::var_os);
    let path_value = std::env::var_os("PATH");
    let key = format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        root,
        env_value,
        spec.candidates,
        spec.path_names,
        spec.probe_args,
        spec.wire_probe,
        spec.runtime_probe,
        spec.accelerator_probe,
        path_value
    );
    if let Ok(cache) = probe_cache().lock()
        && let Some(found) = cache.get(&key)
        && found.is_file()
    {
        return Ok(found.clone());
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(value) = &env_value {
        candidates.push(PathBuf::from(value));
    }
    for relative in &spec.candidates {
        let Some(candidate) = relative_path(root, relative) else {
            continue;
        };
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    if let Some(paths) = &path_value {
        for dir in std::env::split_paths(paths) {
            for name in &spec.path_names {
                let candidate = dir.join(name);
                if !candidates.contains(&candidate) {
                    candidates.push(candidate);
                }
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
        let (wire, runtime, accelerator) = probe_layers(
            &candidate,
            &spec.probe_args,
            &spec.wire_probe,
            &spec.runtime_probe,
            &spec.accelerator_probe,
        );
        eprintln!(
            "[avatar-probe] candidate={} wire={wire} runtime={runtime} accelerator={accelerator}",
            candidate.display()
        );
        if !wire {
            continue;
        }
        found_wire = true;
        if !runtime {
            continue;
        }
        if accelerator {
            if let Ok(mut cache) = probe_cache().lock() {
                cache.insert(key, candidate.clone());
            }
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
pub(super) fn worker_runtime(root: &Path) -> Result<WorkerRuntime, String> {
    let descriptor = read_backend_descriptor(root).ok_or("WORKER_MISSING")?;
    let isolated = &descriptor.isolated_worker;
    let entry = relative_path(root, &isolated.entry).ok_or("WORKER_MISSING")?;
    Ok(WorkerRuntime {
        executable: resolve_executable(root, &isolated.executable)?,
        entry,
    })
}
pub(super) fn worker_executable(root: &Path) -> Result<PathBuf, String> {
    worker_runtime(root).map(|runtime| runtime.executable)
}
pub(super) fn worker_assets_ready(root: &Path) -> bool {
    let Some(descriptor) = read_backend_descriptor(root) else {
        return false;
    };
    relative_path(root, &descriptor.isolated_worker.entry).is_some_and(|path| path.is_file())
        && root
            .join("packages/contracts-python/src/generated")
            .is_dir()
        && root.join("target-windows/flashhead-upstream").is_dir()
}
pub(super) fn find_root(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    for _ in 0..8 {
        if dir.join(BACKEND_DESCRIPTOR).is_file() && dir.join("docs/jjf.jpg").is_file() {
            return Some(dir);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}
pub(super) fn write_json(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|_| "DEFAULT_SERIALIZE_FAILED")?;
    fs::write(path, bytes).map_err(|_| "DEFAULT_WRITE_FAILED".into())
}
pub(super) fn default_config(live: &Live, only_voice: bool) -> Result<PathBuf, String> {
    default_config_for_portrait(
        live,
        only_voice,
        None,
        None,
        CropSetting::default(),
        OutputRatio::default(),
    )
}

pub(super) fn default_config_for_portrait(
    live: &Live,
    only_voice: bool,
    selected_portrait: Option<PathBuf>,
    selected_model: Option<PathBuf>,
    crop: CropSetting,
    output_ratio: OutputRatio,
) -> Result<PathBuf, String> {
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
        let tts = plain_path(&data_path(data, "cache/voice-only-tts.json")?);
        let profile = plain_path(&data_path(data, "cache/voice-only-session.json")?);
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
    let runtime = worker_runtime(&root)?;

    // FlashHeadPipeline joins `Model_Lite` and `VAE_LTX` onto checkpoint_dir,
    // so this must be the model family root rather than the Lite subfolder.
    let model_dir =
        selected_model.unwrap_or_else(|| root.join("target-windows/models/SoulX-FlashHead-1_3B"));
    let model_lite = model_dir.join("Model_Lite");
    let model_vae = model_dir.join("VAE_LTX");
    let wav2vec_dir = root.join("target-windows/models/wav2vec2-base-960h");
    let portrait = selected_portrait.ok_or("PORTRAIT_MISSING")?;
    let portrait_hash = nai_avatar_files::photo::read_photo_file(&portrait)
        .map_err(|code| super::visual_settings::portrait_error(&code).to_owned())?
        .1
        .sha256;
    let worker = runtime.entry;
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
    // Every path written into a worker/session config is exported to the
    // isolated Python process and its native toolchains (MSVC/Triton). A `\\?\`
    // verbatim path from DataRoot::resolve makes cl.exe fail with C1083, so
    // strip it at the config boundary rather than only on selected variables.
    let avatar_config = plain_path(&data_path(data, "cache/default-avatar.json")?);
    let tts_config = plain_path(&data_path(data, "cache/default-tts.json")?);
    let temp_dir = plain_path(&data_path(data, "cache/avatar-temp")?);
    fs::create_dir_all(&temp_dir).map_err(|_| "DEFAULT_WRITE_FAILED")?;

    write_json(
        &avatar_config,
        &serde_json::json!({
            "safetensors_backend": "mmap",
            "backend": {
                "kind": "isolated_worker",
                "executable": plain_path(&runtime.executable),
                "entry": plain_path(&worker),
            },
            "upstream_dir": plain_path(&upstream),
            "dependency_dirs": [plain_path(&scripts), plain_path(&contracts)],
            "model_dir": plain_path(&model_dir),
            "wav2vec_dir": plain_path(&wav2vec_dir),
            "portrait": plain_path(&portrait),
            "portrait_sha256": portrait_hash,
            "portrait_authorized": true,
            "temp_dir": temp_dir,
            "width": FRAME_WIDTH,
            "height": FRAME_HEIGHT,
            "frame_num": FRAME_NUM,
            "seed": 42,
            "face_ratio": crop.face_ratio,
            "output_ratio": output_ratio,
            "timeout_ms": 45000,
            // First startup compiles Triton inference kernels (minutes); the
            // compile cache persists, so later sessions fit far shorter. 4
            // minutes cancelled mid-compile on first-run machines.
            "maintenance_timeout_ms": 900000,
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

    let profile = plain_path(&data_path(data, "cache/live-session.json")?);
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
            // The desktop-owned stage mirror channel; the engine publishes every
            // presented frame here so the stage and the standalone stage window
            // can show the live output. Absent when the channel is unavailable.
            "mirror": stage_mirror::channel_name(),
            // The workbench stage windows are the displays: create the engine's
            // native output window (it stays the render target) but never show it.
            "hide_output_window": true,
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
/// Strip the Windows verbatim prefix so exported config paths stay usable by
/// native toolchains spawned inside the worker.
#[cfg(windows)]
fn plain_path(path: &std::path::Path) -> std::path::PathBuf {
    let value = path.to_string_lossy();
    let stripped = if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        value
            .strip_prefix(r"\\?\")
            .map(str::to_owned)
            .unwrap_or_else(|| value.into_owned())
    };
    std::path::PathBuf::from(stripped)
}

#[cfg(not(windows))]
fn plain_path(path: &std::path::Path) -> std::path::PathBuf {
    path.to_path_buf()
}

pub(super) async fn live_default_config(
    app: tauri::AppHandle,
    request: visual_settings::Request,
) -> Result<visual_settings::VisualView, String> {
    use tauri::Manager;
    use visual_settings::Request;
    let paths = match &request {
        Request::ChooseModel => rfd::AsyncFileDialog::new()
            .set_title("选择 FlashHead 模型目录")
            .pick_folder()
            .await
            .map(|entry| vec![entry.path().to_owned()]),
        Request::ImportPortrait => rfd::AsyncFileDialog::new()
            .set_title("选择数字人肖像（JPG，可多选）")
            .add_filter("肖像图片", &["jpg", "jpeg"])
            .pick_files()
            .await
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| entry.path().to_owned())
                    .collect()
            }),
        _ => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
        visual_settings::operation(&app.state::<Live>(), request, paths)
    })
    .await
    .map_err(|_| "STATE_FAILED")?
}

pub(super) async fn live_config(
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

pub(super) fn export_live_examples(destination: PathBuf) -> Result<PathBuf, String> {
    const ERROR: &str = "CONFIG_EXAMPLE_EXPORT_FAILED";
    let parent = destination.parent().ok_or(ERROR)?;
    let draft = tempfile::tempdir_in(parent).map_err(|_| ERROR)?;
    for (name, bytes) in [
        (
            "live-session.example.json",
            include_str!("../../../../docs/examples/live-session/live-session.example.json"),
        ),
        (
            "avatar.example.json",
            include_str!("../../../../docs/examples/live-session/avatar.example.json"),
        ),
        (
            "tts-cosyvoice.example.json",
            include_str!("../../../../docs/examples/live-session/tts-cosyvoice.example.json"),
        ),
        (
            "tts-qwen.example.json",
            include_str!("../../../../docs/examples/live-session/tts-qwen.example.json"),
        ),
        (
            "README.md",
            include_str!("../../../../docs/examples/live-session/README.md"),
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
#[path = "tests/live_example_tests.rs"]
mod live_example_tests;

pub(super) async fn video_catalog(
    request: video_library::Request,
    live: tauri::State<'_, Live>,
) -> Result<video_library::Catalog, String> {
    use video_library::{Request, checked_category};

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
        video_library::references(&root, &data, request, source)
    })
    .await
    .map_err(|_| "STATE_FAILED")?
}
pub(super) async fn live_import_knowledge(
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
            AssetKind::Knowledge,
            source,
            ImportOptions {
                name: None,
                license_note: Some("operator confirmed use in V5.6.1 workbench"),
            },
        )
        .map(|asset| asset.id)
        .map_err(|error| match error {
            StoreError::UnsafePath(_) => "IMPORT_PATH_REJECTED",
            _ => "IMPORT_FAILED",
        })
    })
    .await
    .map_err(|_| "STATE_FAILED")?
    .map_err(str::to_owned)
}
