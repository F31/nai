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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PortraitSelection {
    id: String,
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
        Ok(legacy_setting::<String>(data, PORTRAIT)?.map(|id| serde_json::json!({ "id": id })))
    })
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

fn validate_source(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "PORTRAIT_MISSING")?;
    if !path.is_absolute()
        || !metadata.is_file()
        || metadata.len() == 0
        || metadata.len() > 20 * 1024 * 1024
    {
        return Err("PORTRAIT_INVALID".into());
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
        return Err("PORTRAIT_INVALID".into());
    }
    Ok(())
}

fn activate(
    live: &Live,
    data: &V561DataRoot,
    portrait: &Portrait,
    model: Option<PathBuf>,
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
    let profile = super::default_config_for_portrait(live, false, Some(path), model)?;
    load(live, profile)
}

fn checks(live: &Live, model: Option<&Path>) -> Vec<Check> {
    let root = find_root(&live.runtime);
    let environment = root
        .as_deref()
        .ok_or("DEFAULT_ASSETS_MISSING")
        .and_then(|root| {
            python_executable(root)
                .map(|_| ())
                .map_err(|error| match error.as_str() {
                    "PYTHON_MISSING" => "PYTHON_MISSING",
                    "PYTHON_DEPS_MISSING" => "PYTHON_DEPS_MISSING",
                    _ => "PYTHON_CUDA_UNAVAILABLE",
                })
        });
    let workers_ok = root.as_ref().is_some_and(|root| {
        root.join("scripts/flashhead_stream_worker.py").is_file()
            && root.join("scripts/avatar_mapping_reader.py").is_file()
            && root
                .join("packages/contracts-python/src/generated")
                .is_dir()
            && root.join("target-windows/flashhead-upstream").is_dir()
    });
    vec![
        Check {
            label: "FlashHead 模型权重",
            error: (!model.is_some_and(|dir| {
                dir.is_absolute() && dir.join("Model_Lite").is_dir() && dir.join("VAE_LTX").is_dir()
            }))
            .then_some("MODEL_MISSING"),
        },
        Check {
            label: "Wav2Vec2 权重",
            error: (!root.is_some_and(|root| {
                root.join("target-windows/models/wav2vec2-base-960h")
                    .is_dir()
            }))
            .then_some("WAV2VEC_MISSING"),
        },
        Check {
            label: "运行环境",
            error: environment.err(),
        },
        Check {
            label: "视频工作进程",
            error: (!workers_ok).then_some("WORKER_DEPS_MISSING"),
        },
    ]
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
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
        Request::Apply { .. } | Request::SelectPortrait { .. }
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
    let model = model_state(data)?;
    let portrait_state_before = portrait_state(data)?;
    let mut manual = model
        .clone()
        .map(serde_json::from_value::<ModelDirectory>)
        .transpose()
        .map_err(|_| "VIDEO_SETTINGS_IO")?
        .and_then(|value| value.directory);
    let mut selected = portrait_state_before
        .clone()
        .map(serde_json::from_value::<PortraitSelection>)
        .transpose()
        .map_err(|_| "VIDEO_SETTINGS_IO")?
        .map(|value| value.id);
    let auto = find_root(&live.runtime)
        .map(|root| root.join("target-windows/models/SoulX-FlashHead-1_3B"));
    let mut candidates = portraits(data)?;
    let mut report = None;
    let mut applied = false;
    match request {
        Request::Read => {}
        Request::ChooseModel => {
            if picked.is_some() {
                manual = picked;
            }
        }
        Request::Check { model_dir } => {
            report = Some(checks(live, model_dir.as_deref().or(auto.as_deref())));
            manual = model_dir;
        }
        Request::Apply { model_dir } => {
            let items = checks(live, model_dir.as_deref().or(auto.as_deref()));
            if items.iter().all(|item| item.error.is_none()) {
                if let Some(portrait) = candidates
                    .iter()
                    .find(|item| Some(&item.id) == selected.as_ref())
                {
                    activate(live, data, portrait, model_dir.clone())?;
                    applied = true;
                }
                super::persist_setting_state(
                    data,
                    V561WorkbenchSetting::VideoModelDirectory,
                    model.as_ref(),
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
                if model.is_some() {
                    activate(live, data, portrait, manual.clone())?;
                    applied = true;
                }
                super::persist_setting_state(
                    data,
                    V561WorkbenchSetting::LivePortrait,
                    portrait_state_before.as_ref(),
                    &PortraitSelection { id: id.clone() },
                )?;
                selected = Some(id);
            } else {
                return Err("PORTRAIT_MISSING".into());
            }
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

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
        let live = Live {
            controller: Mutex::new(None),
            runtime: workspace.path().to_owned(),
            data: Ok(V561DataRoot::open(workspace.path().join("data")).unwrap()),
            importing: Arc::new(Mutex::new(())),
            trial: Mutex::default(),
            live_inbox: Mutex::default(),
            error: Mutex::default(),
            drill: Mutex::default(),
            recording: Mutex::default(),
        };
        let create = |name: &str, pixel: u8| {
            let path = workspace.path().join(name);
            let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), 1, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[pixel, 0, 0])
                .unwrap();
            path
        };
        let first = create("first.png", 32);
        let second = create("second.png", 64);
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
            assert!(
                selected
                    .preview
                    .unwrap()
                    .starts_with("data:image/png;base64,")
            );
            let reopened_data = V561DataRoot::open(workspace.path().join("data")).unwrap();
            assert_eq!(
                portrait_state(&reopened_data).unwrap().unwrap()["id"],
                selected.selected.as_deref().unwrap()
            );
            let reopened = operation(&live, Request::Read, None).unwrap();
            assert_eq!(reopened.selected, selected.selected);
        }
    }
}
