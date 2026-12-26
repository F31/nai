use super::v561_avatar_stage::{CropSetting, DEFAULT_FACE_RATIO, StageResources};
use super::{Live, data_path, find_root, load, python_executable, read_setup_config};
use base64::Engine as _;
use nai_foundation_sqlite::v561::{
    V561AssetKind, V561DataRoot, V561ImportOptions, V561WorkbenchSetting,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Request {
    Read,
    Check { model_dir: Option<PathBuf> },
    ChooseModel,
    Apply { model_dir: Option<PathBuf> },
    ImportPortrait { authorized: bool },
    SelectPortrait { id: String },
    SetCrop { face_ratio: f64 },
}

#[derive(Serialize)]
pub(super) struct VisualView {
    model_dir: Option<PathBuf>,
    manual: bool,
    checks: Option<Vec<Check>>,
    portraits: Vec<Portrait>,
    selected: Option<String>,
    preview: Option<String>,
    applied: bool,
    face_ratio: f64,
    blocker: Option<&'static str>,
}

#[derive(Serialize)]
struct Check {
    label: &'static str,
    error: Option<&'static str>,
}

#[derive(Serialize)]
struct Portrait {
    id: String,
    name: String,
    #[serde(skip_serializing)]
    relative: String,
    #[serde(skip_serializing)]
    hash: String,
}

const MODEL: &str = "video-model-directory.json";
const PORTRAIT: &str = "live-portrait-selection.json";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ModelDirectory {
    directory: Option<PathBuf>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PortraitSelection {
    #[serde(default)]
    id: Option<String>,
    #[serde(default = "default_face_ratio")]
    face_ratio: f64,
}

impl Default for PortraitSelection {
    fn default() -> Self {
        Self {
            id: None,
            face_ratio: DEFAULT_FACE_RATIO,
        }
    }
}

fn default_face_ratio() -> f64 {
    DEFAULT_FACE_RATIO
}

fn legacy_setting<T: serde::de::DeserializeOwned>(
    data: &V561DataRoot,
    name: &str,
) -> Result<Option<T>, String> {
    let path = data_path(data, name)?;
    if !path.exists() {
        return Ok(None);
    }
    let value = read_setup_config(&path, 16384).ok_or("VIDEO_SETTINGS_IO")?;
    serde_json::from_value(value)
        .map(Some)
        .map_err(|_| "VIDEO_SETTINGS_IO".into())
}

fn model_state(data: &V561DataRoot) -> Result<Option<serde_json::Value>, String> {
    super::setting_state(data, V561WorkbenchSetting::VideoModelDirectory, || {
        Ok(legacy_setting::<Option<PathBuf>>(data, MODEL)?
            .map(|directory| serde_json::json!({ "directory": directory })))
    })
}

fn portrait_state(data: &V561DataRoot) -> Result<Option<serde_json::Value>, String> {
    super::setting_state(data, V561WorkbenchSetting::LivePortrait, || {
        Ok(legacy_setting::<String>(data, PORTRAIT)?.map(|id| {
            serde_json::json!({ "id": id, "face_ratio": DEFAULT_FACE_RATIO })
        }))
    })
}

fn selected_id(state: Option<&serde_json::Value>) -> Option<String> {
    state
        .and_then(|value| serde_json::from_value::<PortraitSelection>(value.clone()).ok())
        .and_then(|selection| selection.id)
}

fn selected_selection(state: Option<&serde_json::Value>) -> Result<PortraitSelection, String> {
    state
        .map(|value| serde_json::from_value::<PortraitSelection>(value.clone()))
        .transpose()
        .map_err(|_| "VIDEO_SETTINGS_IO".to_string())
        .map(|selection| selection.unwrap_or_default())
}

fn portraits(data: &V561DataRoot) -> Result<Vec<Portrait>, String> {
    let db = data.open_db().map_err(|_| "PORTRAIT_LIBRARY_IO")?;
    let mut statement = db
        .prepare(
            "SELECT id,name,source_image,source_hash FROM characters
        WHERE license_note=?1 ORDER BY name,id LIMIT 65",
        )
        .map_err(|_| "PORTRAIT_LIBRARY_IO")?;
    let rows = statement
        .query_map(["operator authorized live portrait"], |row| {
            Ok(Portrait {
                id: row.get(0)?,
                name: row.get(1)?,
                relative: row.get(2)?,
                hash: row.get(3)?,
            })
        })
        .map_err(|_| "PORTRAIT_LIBRARY_IO")?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| "PORTRAIT_LIBRARY_IO".into())
}

fn validate_source(path: &Path) -> Result<(), &'static str> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "PORTRAIT_MISSING")?;
    if !path.is_absolute()
        || !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > 20 * 1024 * 1024
    {
        return Err("PORTRAIT_INVALID");
    }
    let mut prefix = [0; 8];
    fs::File::open(path)
        .and_then(|mut image| image.read_exact(&mut prefix))
        .map_err(|_| "PORTRAIT_INVALID")?;
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let valid = match extension.as_str() {
        "png" => prefix == *b"\x89PNG\r\n\x1a\n",
        "jpg" | "jpeg" => prefix.starts_with(&[0xff, 0xd8, 0xff]),
        _ => false,
    };
    if !valid {
        return Err("PORTRAIT_INVALID");
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// 肖像资源检查：路径、格式/大小与内容哈希必须与导入时一致。
fn portrait_problem(data: &V561DataRoot, portrait: &Portrait) -> Option<&'static str> {
    let Ok(path) = data_path(data, &portrait.relative) else {
        return Some("PORTRAIT_MISSING");
    };
    if let Err(code) = validate_source(&path) {
        return Some(code);
    }
    let mut bytes = Vec::new();
    match fs::File::open(&path).and_then(|file| {
        file.take(20 * 1024 * 1024 + 1).read_to_end(&mut bytes)
    }) {
        Ok(_) if bytes.len() <= 20 * 1024 * 1024 && digest(&bytes) == portrait.hash => None,
        Ok(_) => Some("PORTRAIT_CHANGED"),
        Err(_) => Some("PORTRAIT_UNREADABLE"),
    }
}

fn runtime_error(root: Option<&Path>) -> Option<&'static str> {
    let root = root?;
    match python_executable(root) {
        Ok(_) => None,
        Err(error) => Some(match error.as_str() {
            "PYTHON_MISSING" => "PYTHON_MISSING",
            "PYTHON_DEPS_MISSING" => "PYTHON_DEPS_MISSING",
            _ => "PYTHON_CUDA_UNAVAILABLE",
        }),
    }
}

fn workers_ready(root: Option<&Path>) -> bool {
    root.is_some_and(|root| {
        root.join("scripts/flashhead_stream_worker.py").is_file()
            && root.join("scripts/avatar_mapping_reader.py").is_file()
            && root
                .join("packages/contracts-python/src/generated")
                .is_dir()
            && root.join("target-windows/flashhead-upstream").is_dir()
    })
}

fn base_resources(live: &Live, model: Option<&Path>) -> StageResources {
    let root = find_root(&live.runtime);
    StageResources {
        model_ready: model.is_some_and(|dir| {
            dir.is_absolute() && dir.join("Model_Lite").is_dir() && dir.join("VAE_LTX").is_dir()
        }),
        wav2vec_ready: root.as_ref().is_some_and(|root| {
            root.join("target-windows/models/wav2vec2-base-960h")
                .is_dir()
        }),
        runtime_error: match root.as_deref() {
            Some(root) => runtime_error(Some(root)),
            None => Some("DEFAULT_ASSETS_MISSING"),
        },
        worker_ready: workers_ready(root.as_deref()),
        portrait_error: None,
    }
}

fn full_resources(
    data: &V561DataRoot,
    live: &Live,
    model: Option<&Path>,
    portrait: Option<&Portrait>,
) -> StageResources {
    let mut resources = base_resources(live, model);
    resources.portrait_error = match portrait {
        Some(portrait) => portrait_problem(data, portrait),
        None => Some("PORTRAIT_MISSING"),
    };
    resources
}

/// 场控预检：五项资源闭世界，任一不足返回首个阻断码；全部通过返回 `None`。
pub(super) fn blocker(live: &Live) -> Option<&'static str> {
    let data = match live.data.as_ref() {
        Ok(data) => data,
        Err(_) => return Some("DATA_ROOT_UNAVAILABLE"),
    };
    let model = match model_state(data) {
        Ok(Some(value)) => serde_json::from_value::<ModelDirectory>(value)
            .ok()
            .and_then(|value| value.directory),
        Ok(None) => None,
        Err(_) => return Some("VIDEO_SETTINGS_IO"),
    };
    let selected = match portrait_state(data) {
        Ok(value) => selected_id(value.as_ref()),
        Err(_) => return Some("VIDEO_SETTINGS_IO"),
    };
    let auto = find_root(&live.runtime)
        .map(|root| root.join("target-windows/models/SoulX-FlashHead-1_3B"));
    let candidates = match portraits(data) {
        Ok(candidates) => candidates,
        Err(_) => return Some("PORTRAIT_LIBRARY_IO"),
    };
    let portrait = selected
        .as_ref()
        .and_then(|id| candidates.iter().find(|item| &item.id == id));
    full_resources(
        data,
        live,
        model.as_deref().or(auto.as_deref()),
        portrait,
    )
    .blocker()
}

fn activate(
    live: &Live,
    data: &V561DataRoot,
    portrait: &Portrait,
    model: Option<PathBuf>,
    crop: CropSetting,
) -> Result<(), String> {
    let path = data_path(data, &portrait.relative)?;
    validate_source(&path)?;
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|file| file.take(20 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|_| "PORTRAIT_UNREADABLE")?;
    if bytes.len() > 20 * 1024 * 1024 || digest(&bytes) != portrait.hash {
        return Err("PORTRAIT_CHANGED".into());
    }
    let profile = super::default_config_for_portrait(live, false, Some(path), model, crop)?;
    load(live, profile)
}

fn checks(live: &Live, model: Option<&Path>) -> Vec<Check> {
    let resources = base_resources(live, model);
    vec![
        Check {
            label: "FlashHead 模型权重",
            error: (!resources.model_ready).then_some("MODEL_MISSING"),
        },
        Check {
            label: "Wav2Vec2 权重",
            error: (!resources.wav2vec_ready).then_some("WAV2VEC_MISSING"),
        },
        Check {
            label: "运行环境",
            error: resources.runtime_error,
        },
        Check {
            label: "视频工作进程",
            error: (!resources.worker_ready).then_some("WORKER_DEPS_MISSING"),
        },
    ]
}

fn preview(data: &V561DataRoot, portrait: &Portrait) -> Option<String> {
    let path = data_path(data, &portrait.relative).ok()?;
    validate_source(&path).ok()?;
    let file = fs::File::open(&path).ok()?;
    let max = 512 * 1024;
    if file.metadata().ok()?.len() > max {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > max || digest(&bytes) != portrait.hash {
        return None;
    }
    let kind = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpeg"
    };
    Some(format!(
        "data:image/{kind};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

pub(super) fn operation(
    live: &Live,
    request: Request,
    picked: Option<PathBuf>,
) -> Result<VisualView, String> {
    let data = live.data.as_ref().map_err(Clone::clone)?;
    let _guard = live.importing.try_lock().map_err(|_| "BUSY")?;
    if matches!(
        &request,
        Request::Apply { .. } | Request::SelectPortrait { .. } | Request::SetCrop { .. }
    ) {
        if super::controller(live).is_ok_and(|controller| controller.status().busy) {
            return Err("BUSY".into());
        }
        let trial = live.trial.try_lock().map_err(|_| "BUSY")?;
        if trial.opened
            || trial
                .audio
                .as_ref()
                .is_some_and(|audio| audio.status().busy)
        {
            return Err("TRIAL_ACTIVE".into());
        }
    }
    let model_state_value = model_state(data)?;
    let portrait_state_before = portrait_state(data)?;
    let mut manual = model_state_value
        .clone()
        .map(serde_json::from_value::<ModelDirectory>)
        .transpose()
        .map_err(|_| "VIDEO_SETTINGS_IO")?
        .and_then(|value| value.directory);
    let mut selection = selected_selection(portrait_state_before.as_ref())?;
    let mut selected = selection.id.clone();
    let mut face_ratio = CropSetting::new(selection.face_ratio)
        .map_err(|_| "VIDEO_SETTINGS_IO")?
        .face_ratio;
    let auto = find_root(&live.runtime)
        .map(|root| root.join("target-windows/models/SoulX-FlashHead-1_3B"));
    let mut candidates = portraits(data)?;
    let mut report = None;
    let mut applied = false;
    let mut blocked: Option<&'static str> = None;
    match request {
        Request::Read => {}
        Request::ChooseModel => {
            if picked.is_some() {
                manual = picked;
            }
        }
        Request::Check { model_dir } => {
            let items = checks(live, model_dir.as_deref().or(auto.as_deref()));
            blocked = items.iter().find_map(|item| item.error);
            report = Some(items);
            manual = model_dir;
        }
        Request::Apply { model_dir } => {
            let items = checks(live, model_dir.as_deref().or(auto.as_deref()));
            blocked = items.iter().find_map(|item| item.error);
            if blocked.is_none() {
                let crop = CropSetting::new(face_ratio)?;
                if let Some(portrait) = candidates
                    .iter()
                    .find(|item| Some(&item.id) == selected.as_ref())
                {
                    activate(live, data, portrait, model_dir.clone(), crop)?;
                    applied = true;
                }
                super::persist_setting_state(
                    data,
                    V561WorkbenchSetting::VideoModelDirectory,
                    model_state_value.as_ref(),
                    &ModelDirectory {
                        directory: model_dir.clone(),
                    },
                )?;
            }
            manual = model_dir;
            report = Some(items);
        }
        Request::ImportPortrait { authorized } => {
            if !authorized {
                return Err("IMPORT_CONFIRM_REQUIRED".into());
            }
            if let Some(path) = picked {
                if candidates.len() >= 64 {
                    return Err("PORTRAIT_LIMIT".into());
                }
                validate_source(&path)?;
                data.import_asset(
                    V561AssetKind::Portrait,
                    path,
                    V561ImportOptions {
                        name: None,
                        license_note: Some("operator authorized live portrait"),
                    },
                )
                .map_err(|_| "PORTRAIT_LIBRARY_IO")?;
                candidates = portraits(data)?;
            }
        }
        Request::SelectPortrait { id } => {
            if let Some(portrait) = candidates.iter().find(|item| item.id == id) {
                let crop = CropSetting::new(face_ratio)?;
                let effective_model = manual.clone().or(auto.clone());
                blocked = full_resources(data, live, effective_model.as_deref(), Some(portrait))
                    .blocker();
                if blocked.is_none() {
                    activate(live, data, portrait, effective_model, crop)?;
                    applied = true;
                }
                selection = PortraitSelection {
                    id: Some(id.clone()),
                    face_ratio: crop.face_ratio,
                };
                super::persist_setting_state(
                    data,
                    V561WorkbenchSetting::LivePortrait,
                    portrait_state_before.as_ref(),
                    &selection,
                )?;
                selected = Some(id);
            } else {
                return Err("PORTRAIT_MISSING".into());
            }
        }
        Request::SetCrop {
            face_ratio: requested,
        } => {
            let crop = CropSetting::new(requested)?;
            let portrait = selected
                .as_ref()
                .and_then(|id| candidates.iter().find(|item| &item.id == id));
            let effective_model = manual.clone().or(auto.clone());
            blocked =
                full_resources(data, live, effective_model.as_deref(), portrait).blocker();
            if blocked.is_none()
                && let Some(portrait) = portrait
            {
                activate(live, data, portrait, effective_model, crop)?;
                applied = true;
            }
            selection = PortraitSelection {
                id: selected.clone(),
                face_ratio: crop.face_ratio,
            };
            super::persist_setting_state(
                data,
                V561WorkbenchSetting::LivePortrait,
                portrait_state_before.as_ref(),
                &selection,
            )?;
            face_ratio = crop.face_ratio;
        }
    }
    let preview = candidates
        .iter()
        .find(|item| Some(&item.id) == selected.as_ref())
        .and_then(|portrait| preview(data, portrait));
    Ok(VisualView {
        manual: manual.is_some(),
        model_dir: manual.or(auto),
        checks: report,
        portraits: candidates,
        selected,
        preview,
        applied,
        face_ratio,
        blocker: blocked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn test_live(workspace: &Path) -> Live {
        Live {
            controller: Mutex::new(None),
            runtime: workspace.to_owned(),
            data: Ok(V561DataRoot::open(workspace.join("data")).unwrap()),
            importing: Arc::new(Mutex::new(())),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        }
    }

    fn write_png(workspace: &Path, name: &str, pixel: u8) -> PathBuf {
        let path = workspace.join(name);
        let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[pixel, 0, 0])
            .unwrap();
        path
    }

    #[test]
    fn video_model_auto_choice_wins_over_old_manual_path_after_reopen() {
        let root = tempfile::tempdir().unwrap();
        let data = V561DataRoot::open(root.path()).unwrap();
        let legacy = data.resolve(MODEL).unwrap();
        fs::write(&legacy, serde_json::to_vec(&root.path()).unwrap()).unwrap();
        let imported = model_state(&data).unwrap().unwrap();
        assert_eq!(
            imported["directory"],
            serde_json::to_value(root.path()).unwrap()
        );
        super::super::persist_setting_state(
            &data,
            V561WorkbenchSetting::VideoModelDirectory,
            Some(&imported),
            &ModelDirectory { directory: None },
        )
        .unwrap();
        let reopened = V561DataRoot::open(root.path()).unwrap();
        assert!(model_state(&reopened).unwrap().unwrap()["directory"].is_null());
        assert!(legacy.is_file());
    }

    #[test]
    fn authorized_portraits_can_be_saved_and_switched_before_video_is_configured() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let first = write_png(workspace.path(), "first.png", 32);
        let second = write_png(workspace.path(), "second.png", 64);
        assert_eq!(
            operation(
                &live,
                Request::ImportPortrait { authorized: false },
                Some(first.clone())
            )
            .err()
            .as_deref(),
            Some("IMPORT_CONFIRM_REQUIRED")
        );
        operation(
            &live,
            Request::ImportPortrait { authorized: true },
            Some(first),
        )
        .unwrap();
        let result = operation(
            &live,
            Request::ImportPortrait { authorized: true },
            Some(second),
        )
        .unwrap();
        assert_eq!(result.portraits.len(), 2);
        for portrait in result.portraits {
            let selected = operation(
                &live,
                Request::SelectPortrait {
                    id: portrait.id.clone(),
                },
                None,
            )
            .unwrap();
            assert_eq!(selected.selected, Some(portrait.id));
            assert!(!selected.applied);
            // 资源不足时显式返回首个阻断码，而不是静默 applied=false。
            assert_eq!(selected.blocker, Some("MODEL_MISSING"));
            assert_eq!(selected.face_ratio, 2.0);
            assert!(
                selected
                    .preview
                    .unwrap()
                    .starts_with("data:image/png;base64,")
            );
            let reopened_data = V561DataRoot::open(workspace.path().join("data")).unwrap();
            assert_eq!(
                selected_id(portrait_state(&reopened_data).unwrap().as_ref()).as_deref(),
                selected.selected.as_deref()
            );
            let reopened = operation(&live, Request::Read, None).unwrap();
            assert_eq!(reopened.selected, selected.selected);
        }
    }

    #[test]
    fn crop_is_validated_persisted_and_reopened_with_selected_portrait() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let portrait = write_png(workspace.path(), "portrait.png", 96);
        operation(
            &live,
            Request::ImportPortrait { authorized: true },
            Some(portrait),
        )
        .unwrap();
        let id = operation(&live, Request::Read, None)
            .unwrap()
            .portraits
            .first()
            .unwrap()
            .id
            .clone();
        let selected = operation(&live, Request::SelectPortrait { id: id.clone() }, None).unwrap();
        assert_eq!(selected.blocker, Some("MODEL_MISSING"));

        let cropped = operation(&live, Request::SetCrop { face_ratio: 2.6 }, None).unwrap();
        assert_eq!(cropped.face_ratio, 2.6);
        assert_eq!(cropped.selected, Some(id.clone()));
        assert_eq!(cropped.blocker, Some("MODEL_MISSING"));
        assert!(!cropped.applied);

        for boundary in [1.5, 4.0] {
            let result = operation(&live, Request::SetCrop { face_ratio: boundary }, None).unwrap();
            assert_eq!(result.face_ratio, boundary);
        }
        let settled = operation(&live, Request::SetCrop { face_ratio: 3.2 }, None).unwrap();
        assert_eq!(settled.face_ratio, 3.2);

        for invalid in [1.49, 4.01, f64::NAN, f64::INFINITY] {
            assert_eq!(
                operation(&live, Request::SetCrop { face_ratio: invalid }, None)
                    .err()
                    .as_deref(),
                Some("PORTRAIT_CROP_INVALID")
            );
        }

        let reopened_data = V561DataRoot::open(workspace.path().join("data")).unwrap();
        let stored = selected_selection(portrait_state(&reopened_data).unwrap().as_ref()).unwrap();
        assert_eq!(stored.id.as_deref(), Some(id.as_str()));
        assert_eq!(stored.face_ratio, 3.2);
        let reopened = operation(&live, Request::Read, None).unwrap();
        assert_eq!(reopened.face_ratio, 3.2);
        assert_eq!(reopened.blocker, None);
    }

    #[test]
    fn preflight_reports_first_missing_resource_without_running_assets() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        assert_eq!(blocker(&live), Some("MODEL_MISSING"));
        let portrait = write_png(workspace.path(), "portrait.png", 128);
        operation(
            &live,
            Request::ImportPortrait { authorized: true },
            Some(portrait),
        )
        .unwrap();
        assert_eq!(blocker(&live), Some("MODEL_MISSING"));
    }

    #[test]
    fn legacy_portrait_selection_imports_with_default_crop() {
        let root = tempfile::tempdir().unwrap();
        let data = V561DataRoot::open(root.path()).unwrap();
        let legacy = data.resolve(PORTRAIT).unwrap();
        fs::write(&legacy, serde_json::to_vec("portrait-1").unwrap()).unwrap();
        let state = portrait_state(&data).unwrap().unwrap();
        assert_eq!(state["id"], "portrait-1");
        assert_eq!(state["face_ratio"], 2.0);
        let selection = selected_selection(Some(&state)).unwrap();
        assert_eq!(selection.id.as_deref(), Some("portrait-1"));
        assert_eq!(selection.face_ratio, 2.0);
    }
}
