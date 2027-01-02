use super::avatar_stage::{CropSetting, DEFAULT_FACE_RATIO, StageResources};
use super::{Live, find_root, load, worker_assets_ready, worker_executable};
use base64::Engine as _;
use nai_workbench_engine::display::output::OutputRatio;
use nai_workbench_engine::shell_storage::workbench_store::{
    AssetKind, DataRoot, ImportOptions, PORTRAIT_LICENSE_NOTE, WorkbenchSetting,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Request {
    Read,
    Check { model_dir: Option<PathBuf> },
    ChooseModel,
    Apply { model_dir: Option<PathBuf> },
    ImportPortrait,
    SelectPortrait { id: String },
    DeletePortrait { id: String },
    SetCrop { face_ratio: f64 },
    SetOutputRatio { ratio: OutputRatio },
}

#[derive(Serialize)]
pub(super) struct VisualView {
    model_dir: Option<PathBuf>,
    manual: bool,
    checks: Option<Vec<Check>>,
    portraits: Vec<Portrait>,
    previews: Vec<PortraitPreview>,
    selected: Option<String>,
    preview: Option<String>,
    applied: bool,
    face_ratio: f64,
    output_ratio: OutputRatio,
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
    hash: String,
}

/// Per-portrait thumbnail for the live-desk picker: the same bounded preview
/// the single `preview` field carries, one entry per library portrait.
#[derive(Serialize)]
struct PortraitPreview {
    id: String,
    name: String,
    image: Option<String>,
}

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
    #[serde(default)]
    output_ratio: OutputRatio,
}

impl Default for PortraitSelection {
    fn default() -> Self {
        Self {
            id: None,
            face_ratio: DEFAULT_FACE_RATIO,
            output_ratio: OutputRatio::default(),
        }
    }
}

fn default_face_ratio() -> f64 {
    DEFAULT_FACE_RATIO
}

// 旧文件 video-model-directory.json / live-portrait-selection.json 不再迁移（项目规则：不向前兼容）；
// 两项状态只来自 WorkbenchSetting::{VideoModelDirectory, LivePortrait}。
fn model_state(data: &DataRoot) -> Result<Option<serde_json::Value>, String> {
    super::setting_state(data, WorkbenchSetting::VideoModelDirectory, || Ok(None))
}

fn portrait_state(data: &DataRoot) -> Result<Option<serde_json::Value>, String> {
    super::setting_state(data, WorkbenchSetting::LivePortrait, || Ok(None))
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

fn portraits(data: &DataRoot) -> Result<Vec<Portrait>, String> {
    let db = data.open_db().map_err(|_| "PORTRAIT_LIBRARY_IO")?;
    let mut statement = db
        .prepare(
            "SELECT id,name,source_hash FROM characters
        WHERE license_note=?1 ORDER BY name,id LIMIT 65",
        )
        .map_err(|_| "PORTRAIT_LIBRARY_IO")?;
    let rows = statement
        .query_map([PORTRAIT_LICENSE_NOTE], |row| {
            Ok(Portrait {
                id: row.get(0)?,
                name: row.get(1)?,
                hash: row.get(2)?,
            })
        })
        .map_err(|_| "PORTRAIT_LIBRARY_IO")?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| "PORTRAIT_LIBRARY_IO".into())
}

/// 照片组件错误码 → 界面肖像阻断码。导入、预检、预览与激活共用这一处映射。
pub(super) fn portrait_error(code: &str) -> &'static str {
    match code {
        "PHOTO_MISSING" | "PHOTO_PATH_REJECTED" => "PORTRAIT_MISSING",
        "PHOTO_UNREADABLE" => "PORTRAIT_UNREADABLE",
        "PHOTO_INTEGRITY_FAILED" => "PORTRAIT_CHANGED",
        _ => "PORTRAIT_INVALID",
    }
}

/// 肖像资源检查：内容寻址存储中该哈希的字节仍须是有效 JPEG 且哈希一致。
fn portrait_problem(data: &DataRoot, portrait: &Portrait) -> Option<&'static str> {
    nai_avatar_files::photo::read_stored_photo(data.root(), &portrait.hash)
        .err()
        .map(|code| portrait_error(&code))
}

fn runtime_error(root: Option<&Path>) -> Option<&'static str> {
    let root = root?;
    match worker_executable(root) {
        Ok(_) => None,
        Err(error) => Some(match error.as_str() {
            "PYTHON_MISSING" => "PYTHON_MISSING",
            "PYTHON_DEPS_MISSING" => "PYTHON_DEPS_MISSING",
            "WORKER_MISSING" => "WORKER_MISSING",
            _ => "PYTHON_CUDA_UNAVAILABLE",
        }),
    }
}

fn workers_ready(root: Option<&Path>) -> bool {
    root.is_some_and(worker_assets_ready)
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
    data: &DataRoot,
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
    full_resources(data, live, model.as_deref().or(auto.as_deref()), portrait).blocker()
}

fn activate(
    live: &Live,
    data: &DataRoot,
    portrait: &Portrait,
    model: Option<PathBuf>,
    crop: CropSetting,
    output_ratio: OutputRatio,
) -> Result<(), String> {
    nai_avatar_files::photo::read_stored_photo(data.root(), &portrait.hash)
        .map_err(|code| portrait_error(&code))?;
    let path = nai_avatar_files::photo::stored_photo_path(data.root(), &portrait.hash)
        .map_err(|code| portrait_error(&code))?;
    let profile =
        super::default_config_for_portrait(live, false, Some(path), model, crop, output_ratio)?;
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

fn preview(data: &DataRoot, portrait: &Portrait) -> Option<String> {
    let (bytes, _) =
        nai_avatar_files::photo::read_stored_photo(data.root(), &portrait.hash).ok()?;
    let max = 512 * 1024;
    if bytes.len() > max {
        return None;
    }
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

pub(super) fn operation(
    live: &Live,
    request: Request,
    picked: Option<Vec<PathBuf>>,
) -> Result<VisualView, String> {
    let data = live.data.as_ref().map_err(Clone::clone)?;
    let _guard = live.importing.try_lock().map_err(|_| "BUSY")?;
    if matches!(
        &request,
        Request::Apply { .. }
            | Request::SelectPortrait { .. }
            | Request::DeletePortrait { .. }
            | Request::SetCrop { .. }
            | Request::SetOutputRatio { .. }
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
    let mut output_ratio = selection.output_ratio;
    let auto = find_root(&live.runtime)
        .map(|root| root.join("target-windows/models/SoulX-FlashHead-1_3B"));
    let mut candidates = portraits(data)?;
    let mut report = None;
    let mut applied = false;
    let mut blocked: Option<&'static str> = None;
    match request {
        Request::Read => {}
        Request::ChooseModel => {
            manual = picked.and_then(|paths| paths.into_iter().next());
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
                    activate(live, data, portrait, model_dir.clone(), crop, output_ratio)?;
                    applied = true;
                }
                super::persist_setting_state(
                    data,
                    WorkbenchSetting::VideoModelDirectory,
                    model_state_value.as_ref(),
                    &ModelDirectory {
                        directory: model_dir.clone(),
                    },
                )?;
            }
            manual = model_dir;
            report = Some(items);
        }
        Request::ImportPortrait => {
            if let Some(paths) = picked {
                if candidates.len() + paths.len() > 64 {
                    return Err("PORTRAIT_LIMIT".into());
                }
                for path in &paths {
                    nai_avatar_files::photo::read_photo_file(path)
                        .map_err(|code| portrait_error(&code))?;
                    data.import_asset(
                        AssetKind::Portrait,
                        path,
                        ImportOptions {
                            name: None,
                            license_note: Some(PORTRAIT_LICENSE_NOTE),
                        },
                    )
                    .map_err(|_| "PORTRAIT_LIBRARY_IO")?;
                }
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
                    activate(live, data, portrait, effective_model, crop, output_ratio)?;
                    applied = true;
                }
                selection = PortraitSelection {
                    id: Some(id.clone()),
                    face_ratio: crop.face_ratio,
                    output_ratio,
                };
                super::persist_setting_state(
                    data,
                    WorkbenchSetting::LivePortrait,
                    portrait_state_before.as_ref(),
                    &selection,
                )?;
                selected = Some(id);
            } else {
                return Err("PORTRAIT_MISSING".into());
            }
        }
        Request::DeletePortrait { id } => {
            if !candidates.iter().any(|item| item.id == id) {
                return Err("PORTRAIT_MISSING".into());
            }
            if !data
                .remove_portrait(&id)
                .map_err(|_| "PORTRAIT_LIBRARY_IO")?
            {
                return Err("PORTRAIT_MISSING".into());
            }
            candidates = portraits(data)?;
            if selected.as_deref() == Some(id.as_str()) {
                selected = None;
                selection = PortraitSelection {
                    id: None,
                    face_ratio,
                    output_ratio,
                };
                super::persist_setting_state(
                    data,
                    WorkbenchSetting::LivePortrait,
                    portrait_state_before.as_ref(),
                    &selection,
                )?;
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
            blocked = full_resources(data, live, effective_model.as_deref(), portrait).blocker();
            if blocked.is_none()
                && let Some(portrait) = portrait
            {
                activate(live, data, portrait, effective_model, crop, output_ratio)?;
                applied = true;
            }
            selection = PortraitSelection {
                id: selected.clone(),
                face_ratio: crop.face_ratio,
                output_ratio,
            };
            super::persist_setting_state(
                data,
                WorkbenchSetting::LivePortrait,
                portrait_state_before.as_ref(),
                &selection,
            )?;
            face_ratio = crop.face_ratio;
        }
        Request::SetOutputRatio { ratio } => {
            let portrait = selected
                .as_ref()
                .and_then(|id| candidates.iter().find(|item| &item.id == id));
            let effective_model = manual.clone().or(auto.clone());
            blocked = full_resources(data, live, effective_model.as_deref(), portrait).blocker();
            if blocked.is_none()
                && let Some(portrait) = portrait
            {
                let crop = CropSetting::new(face_ratio)?;
                activate(live, data, portrait, effective_model, crop, ratio)?;
                applied = true;
            }
            selection = PortraitSelection {
                id: selected.clone(),
                face_ratio,
                output_ratio: ratio,
            };
            super::persist_setting_state(
                data,
                WorkbenchSetting::LivePortrait,
                portrait_state_before.as_ref(),
                &selection,
            )?;
            output_ratio = ratio;
        }
    }
    let previews = candidates
        .iter()
        .map(|portrait| PortraitPreview {
            id: portrait.id.clone(),
            name: portrait.name.clone(),
            image: preview(data, portrait),
        })
        .collect();
    let preview = candidates
        .iter()
        .find(|item| Some(&item.id) == selected.as_ref())
        .and_then(|portrait| preview(data, portrait));
    Ok(VisualView {
        manual: manual.is_some(),
        model_dir: manual.or(auto),
        checks: report,
        portraits: candidates,
        previews,
        selected,
        preview,
        applied,
        face_ratio,
        output_ratio,
        blocker: blocked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::{Arc, Mutex},
    };

    fn test_live(workspace: &Path) -> Live {
        // Isolate the discovered root from the developer machine's real model
        // and Python assets: when TEMP lives inside the checkout, an upward
        // find_root would otherwise bind these fixture tests to real hardware.
        let runtime = workspace.join("runtime");
        fs::create_dir_all(runtime.join("scripts")).unwrap();
        fs::create_dir_all(runtime.join("docs")).unwrap();
        fs::write(runtime.join("docs/jjf.jpg"), b"").unwrap();
        fs::write(
            runtime.join("scripts/avatar-backend.json"),
            r#"{"schema":"nai.avatar-backend.v1","isolated_worker":{"entry":"scripts/flashhead_stream_worker.py","executable":{"candidates":[],"path_names":[],"probe_args":["-c"],"wire_probe":"","runtime_probe":"","accelerator_probe":""}}}"#,
        )
        .unwrap();
        Live {
            controller: Mutex::new(None),
            runtime,
            data: Ok(DataRoot::open(workspace.join("data")).unwrap()),
            importing: Arc::new(Mutex::new(())),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        }
    }

    fn write_jpeg(workspace: &Path, name: &str, width: u16, height: u16) -> PathBuf {
        let path = workspace.join(name);
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8];
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes.extend([
            1, 1, 0x11, 0, 0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0, 0xff, 0xd9,
        ]);
        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn legacy_manual_path_is_not_migrated_and_auto_choice_persists_after_reopen() {
        let root = tempfile::tempdir().unwrap();
        let data = DataRoot::open(root.path()).unwrap();
        let legacy = data.resolve("video-model-directory.json").unwrap();
        fs::write(&legacy, serde_json::to_vec(&root.path()).unwrap()).unwrap();
        // 旧文件还在磁盘上，但不再被读入：初始状态为空，只能走新的设置记录。
        assert!(model_state(&data).unwrap().is_none());
        assert!(legacy.is_file());
        super::super::persist_setting_state(
            &data,
            WorkbenchSetting::VideoModelDirectory,
            None,
            &ModelDirectory { directory: None },
        )
        .unwrap();
        let reopened = DataRoot::open(root.path()).unwrap();
        assert!(model_state(&reopened).unwrap().unwrap()["directory"].is_null());
        assert!(legacy.is_file());
    }

    #[test]
    fn portraits_can_be_saved_switched_and_deleted_before_video_is_configured() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let first = write_jpeg(workspace.path(), "first.jpg", 32, 32);
        let second = write_jpeg(workspace.path(), "second.jpg", 64, 64);
        operation(&live, Request::ImportPortrait, Some(vec![first])).unwrap();
        let result = operation(&live, Request::ImportPortrait, Some(vec![second])).unwrap();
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
            assert_eq!(selected.selected, Some(portrait.id.clone()));
            assert!(!selected.applied);
            // 资源不足时显式返回首个阻断码，而不是静默 applied=false。
            assert_eq!(selected.blocker, Some("MODEL_MISSING"));
            assert_eq!(selected.face_ratio, 2.0);
            assert!(
                selected
                    .preview
                    .unwrap()
                    .starts_with("data:image/jpeg;base64,")
            );
            let thumbnail = selected
                .previews
                .iter()
                .find(|item| item.id == portrait.id)
                .unwrap_or_else(|| panic!("previews must cover every portrait"));
            assert_eq!(thumbnail.name, portrait.name);
            assert!(
                thumbnail
                    .image
                    .as_deref()
                    .unwrap_or_default()
                    .starts_with("data:image/jpeg;base64,")
            );
            let reopened_data = DataRoot::open(workspace.path().join("data")).unwrap();
            assert_eq!(
                selected_id(portrait_state(&reopened_data).unwrap().as_ref()).as_deref(),
                selected.selected.as_deref()
            );
            let reopened = operation(&live, Request::Read, None).unwrap();
            assert_eq!(reopened.selected, selected.selected);
        }
    }

    #[test]
    fn delete_portrait_removes_card_clears_selection_and_drops_photo() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let first = write_jpeg(workspace.path(), "first.jpg", 32, 32);
        let second = write_jpeg(workspace.path(), "second.jpg", 64, 64);
        let result = operation(&live, Request::ImportPortrait, Some(vec![first, second])).unwrap();
        let data = live.data.as_ref().unwrap();
        let photos = data.root().join("avatar-photos");
        assert_eq!(fs::read_dir(&photos).unwrap().count(), 2);
        let selected_id = result.portraits[0].id.clone();
        let kept_id = result.portraits[1].id.clone();
        operation(
            &live,
            Request::SelectPortrait {
                id: selected_id.clone(),
            },
            None,
        )
        .unwrap();
        let deleted = operation(
            &live,
            Request::DeletePortrait {
                id: selected_id.clone(),
            },
            None,
        )
        .unwrap();
        assert_eq!(deleted.selected, None);
        assert_eq!(deleted.preview, None);
        assert_eq!(deleted.portraits.len(), 1);
        assert_eq!(deleted.portraits[0].id, kept_id);
        assert_eq!(fs::read_dir(&photos).unwrap().count(), 1);
        let reopened_data = DataRoot::open(workspace.path().join("data")).unwrap();
        let stored = selected_selection(portrait_state(&reopened_data).unwrap().as_ref()).unwrap();
        assert_eq!(stored.id, None);
        assert_eq!(
            operation(
                &live,
                Request::DeletePortrait {
                    id: "portrait-unknown".into(),
                },
                None,
            )
            .err()
            .as_deref(),
            Some("PORTRAIT_MISSING")
        );
        let empty = operation(&live, Request::DeletePortrait { id: kept_id }, None).unwrap();
        assert!(empty.portraits.is_empty());
        assert!(empty.previews.is_empty());
        assert_eq!(fs::read_dir(&photos).unwrap().count(), 0);
    }

    #[test]
    fn output_ratio_persists_with_selection_and_rejects_unknown_values() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let portrait = write_jpeg(workspace.path(), "portrait.jpg", 96, 96);
        operation(&live, Request::ImportPortrait, Some(vec![portrait])).unwrap();
        let id = operation(&live, Request::Read, None)
            .unwrap()
            .portraits
            .first()
            .unwrap()
            .id
            .clone();
        let selected = operation(&live, Request::SelectPortrait { id: id.clone() }, None).unwrap();
        assert_eq!(selected.output_ratio, OutputRatio::Landscape);
        let switched = operation(
            &live,
            Request::SetOutputRatio {
                ratio: OutputRatio::Portrait,
            },
            None,
        )
        .unwrap();
        assert_eq!(switched.output_ratio, OutputRatio::Portrait);
        assert_eq!(switched.selected, Some(id.clone()));
        assert_eq!(switched.blocker, Some("MODEL_MISSING"));
        assert!(!switched.applied);
        let reopened_data = DataRoot::open(workspace.path().join("data")).unwrap();
        let stored = selected_selection(portrait_state(&reopened_data).unwrap().as_ref()).unwrap();
        assert_eq!(stored.output_ratio, OutputRatio::Portrait);
        let reopened = operation(&live, Request::Read, None).unwrap();
        assert_eq!(reopened.output_ratio, OutputRatio::Portrait);
        let back = operation(
            &live,
            Request::SetOutputRatio {
                ratio: OutputRatio::Landscape,
            },
            None,
        )
        .unwrap();
        assert_eq!(back.output_ratio, OutputRatio::Landscape);
        assert!(
            serde_json::from_value::<Request>(serde_json::json!({
                "action": "set_output_ratio", "ratio": "square"
            }))
            .is_err()
        );
    }

    #[test]
    fn crop_is_validated_persisted_and_reopened_with_selected_portrait() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let portrait = write_jpeg(workspace.path(), "portrait.jpg", 96, 96);
        operation(&live, Request::ImportPortrait, Some(vec![portrait])).unwrap();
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
            let result = operation(
                &live,
                Request::SetCrop {
                    face_ratio: boundary,
                },
                None,
            )
            .unwrap();
            assert_eq!(result.face_ratio, boundary);
        }
        let settled = operation(&live, Request::SetCrop { face_ratio: 3.2 }, None).unwrap();
        assert_eq!(settled.face_ratio, 3.2);

        for invalid in [1.49, 4.01, f64::NAN, f64::INFINITY] {
            assert_eq!(
                operation(
                    &live,
                    Request::SetCrop {
                        face_ratio: invalid
                    },
                    None
                )
                .err()
                .as_deref(),
                Some("PORTRAIT_CROP_INVALID")
            );
        }

        let reopened_data = DataRoot::open(workspace.path().join("data")).unwrap();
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
        let portrait = write_jpeg(workspace.path(), "portrait.jpg", 128, 128);
        operation(&live, Request::ImportPortrait, Some(vec![portrait])).unwrap();
        assert_eq!(blocker(&live), Some("MODEL_MISSING"));
    }

    #[test]
    fn png_portrait_is_rejected_with_the_invalid_code() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let png = workspace.path().join("portrait.png");
        fs::write(&png, b"\x89PNG\r\n\x1a\nnot a jpeg").unwrap();
        assert_eq!(
            operation(&live, Request::ImportPortrait, Some(vec![png]))
                .err()
                .as_deref(),
            Some("PORTRAIT_INVALID")
        );
        assert!(
            operation(&live, Request::Read, None)
                .unwrap()
                .portraits
                .is_empty()
        );
    }

    #[test]
    fn one_pick_can_import_several_portraits_and_select_any_of_them() {
        let workspace = tempfile::tempdir().unwrap();
        let live = test_live(workspace.path());
        let batch: Vec<_> = ["a.jpg", "b.jpg", "c.jpg"]
            .iter()
            .enumerate()
            .map(|(index, name)| write_jpeg(workspace.path(), name, 32 + index as u16, 32))
            .collect();
        let result = operation(&live, Request::ImportPortrait, Some(batch)).unwrap();
        assert_eq!(result.portraits.len(), 3);
        // 批量导入不自动改选当前肖像，仍由网格显式选择。
        assert_eq!(result.selected, None);
        for portrait in &result.portraits {
            let picked = operation(
                &live,
                Request::SelectPortrait {
                    id: portrait.id.clone(),
                },
                None,
            )
            .unwrap();
            assert_eq!(picked.selected, Some(portrait.id.clone()));
        }
        // 超出 64 张上限时显式拒绝。
        let filler: Vec<_> = (result.portraits.len()..65)
            .map(|index| write_jpeg(workspace.path(), &format!("fill-{index}.jpg"), 32, 32))
            .collect();
        assert_eq!(
            operation(&live, Request::ImportPortrait, Some(filler))
                .err()
                .as_deref(),
            Some("PORTRAIT_LIMIT")
        );
    }

    #[test]
    fn legacy_portrait_selection_file_is_rejected_not_migrated() {
        let root = tempfile::tempdir().unwrap();
        let data = DataRoot::open(root.path()).unwrap();
        let legacy = data.resolve("live-portrait-selection.json").unwrap();
        fs::write(&legacy, serde_json::to_vec("portrait-1").unwrap()).unwrap();
        assert!(portrait_state(&data).unwrap().is_none());
        assert!(legacy.is_file());
    }
}
