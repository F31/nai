//! Avatar backend descriptor and process configuration: no model, no
//! interpreter name and no playback grant.
use nai_contracts::workbench::WorkbenchError as Error;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Owner of the avatar rendering backend. The engine never names or locates an
/// interpreter; it launches exactly the declared executable with its entry file.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BackendSpec {
    IsolatedWorker { executable: PathBuf, entry: PathBuf },
}
impl BackendSpec {
    pub fn isolated_worker(&self) -> (&Path, &Path) {
        let BackendSpec::IsolatedWorker { executable, entry } = self;
        (executable, entry)
    }
    fn validate(&self) -> bool {
        let (executable, entry) = self.isolated_worker();
        [executable, entry]
            .iter()
            .all(|p| p.is_absolute() && p.is_file())
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub safetensors_backend: SafetensorsBackend,
    pub backend: BackendSpec,
    pub upstream_dir: PathBuf,
    pub dependency_dirs: Vec<PathBuf>,
    pub model_dir: PathBuf,
    pub wav2vec_dir: PathBuf,
    pub portrait: PathBuf,
    pub portrait_sha256: String,
    pub portrait_authorized: bool,
    pub temp_dir: PathBuf,
    pub width: u32,
    pub height: u32,
    pub frame_num: u32,
    pub seed: u32,
    pub face_ratio: f64,
    pub timeout_ms: u32,
    pub maintenance_timeout_ms: u32,
    pub warmup_samples: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_steps: Option<u32>,
    /// Presentation crop for the native output window and independent OBS.
    /// The model still generates the square source frames in `width`/`height`.
    #[serde(default)]
    pub output_ratio: crate::display::output::OutputRatio,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SafetensorsBackend {
    #[default]
    Mmap,
    Pread,
}
impl Config {
    pub fn validate(&self) -> Result<(), Error> {
        if !self.backend.validate()
            || !self.portrait.is_absolute()
            || !self.portrait.is_file()
            || [
                &self.upstream_dir,
                &self.model_dir,
                &self.wav2vec_dir,
                &self.temp_dir,
            ]
            .iter()
            .any(|p| !p.is_absolute() || !p.is_dir())
            || self.dependency_dirs.is_empty()
            || self.dependency_dirs.len() > 8
            || self
                .dependency_dirs
                .iter()
                .any(|p| !p.is_absolute() || !p.is_dir())
            || !self.portrait_authorized
            || self.portrait_sha256.len() != 64
            || !self
                .portrait_sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || ![self.width, self.height]
                .iter()
                .all(|n| (256..=1024).contains(n) && n.is_multiple_of(32))
            || !(17..=97).contains(&self.frame_num)
            || !self.face_ratio.is_finite()
            || !(1.5..=4.0).contains(&self.face_ratio)
            || !(1000..=45000).contains(&self.timeout_ms)
            || !(1000..=900000).contains(&self.maintenance_timeout_ms)
            || !(1..=144000).contains(&self.warmup_samples)
            || (self.warmup_samples * 25).div_ceil(24000) < u64::from(self.frame_num)
            || self.sample_steps.is_some_and(|s| !(2..=4).contains(&s))
            || crate::display::output::OutputGeometry::for_frame(
                self.width,
                self.height,
                self.output_ratio,
            )
            .is_none()
        {
            return Err(Error::InvalidArgument);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::avatar::envelope;
    use nai_contracts::studio_avatar::Event;
    #[test]
    fn signature_covers_task_and_source_identity() {
        let key = envelope::Key::new(&[7u8; 32]);
        let mut event = Event {
            task_id: 1,
            epoch: 2,
            pcm_sha256: vec![3; 32],
            ..Event::default()
        };
        key.seal(&mut event);
        let signed = event.clone();
        assert_eq!(key.open(&mut event), Ok(()));
        let mut changed = signed.clone();
        changed.task_id = 2;
        assert_eq!(key.open(&mut changed), Err(Error::AuthenticationFailed));
        let mut changed = signed;
        changed.pcm_sha256[0] ^= 1;
        assert_eq!(key.open(&mut changed), Err(Error::AuthenticationFailed));
        let mut frame = Event {
            mapping_name: "wnsm_first".into(),
            frame: Some(nai_contracts::studio_media::FrameRef::default()),
            ..Event::default()
        };
        key.seal(&mut frame);
        frame.mapping_name = "wnsm_other".into();
        assert_eq!(key.open(&mut frame), Err(Error::AuthenticationFailed));
        let mut statistics = Event {
            stats: Some(nai_contracts::studio_avatar::RenderStats::default()),
            ..Event::default()
        };
        key.seal(&mut statistics);
        statistics.stats.as_mut().unwrap().tail_frames = 1;
        assert_eq!(key.open(&mut statistics), Err(Error::AuthenticationFailed));
    }
    #[test]
    fn oversized_control_is_rejected_before_allocation() {
        assert_eq!(
            envelope::read::<Event>(&mut std::io::Cursor::new(16385u32.to_le_bytes())),
            Err(Error::ProtocolError)
        );
    }
    #[test]
    fn truncated_control_is_not_a_receipt() {
        assert_eq!(
            envelope::read::<Event>(&mut std::io::Cursor::new([1u8, 0, 0, 0])),
            Err(Error::IoFailed)
        );
    }
    #[test]
    fn signature_covers_compilation_evidence() {
        let key = envelope::Key::new(&[8; 32]);
        let mut event = Event {
            warmup: Some(Default::default()),
            ..Event::default()
        };
        key.seal(&mut event);
        event.warmup.as_mut().unwrap().generated_kernels = 1;
        assert_eq!(key.open(&mut event), Err(Error::AuthenticationFailed));
    }
    fn base_config(root: &Path) -> Config {
        let portrait = root.join("portrait");
        std::fs::write(&portrait, b"x").unwrap();
        let executable = root.join("worker");
        std::fs::write(&executable, b"x").unwrap();
        let entry = root.join("entry");
        std::fs::write(&entry, b"x").unwrap();
        Config {
            safetensors_backend: Default::default(),
            backend: BackendSpec::IsolatedWorker { executable, entry },
            upstream_dir: root.to_path_buf(),
            dependency_dirs: vec![root.to_path_buf()],
            model_dir: root.to_path_buf(),
            wav2vec_dir: root.to_path_buf(),
            portrait: portrait.clone(),
            portrait_sha256: "0".repeat(64),
            portrait_authorized: true,
            temp_dir: root.to_path_buf(),
            width: 512,
            height: 512,
            frame_num: 41,
            seed: 42,
            face_ratio: 2.8,
            timeout_ms: 45000,
            maintenance_timeout_ms: 240000,
            warmup_samples: 76800,
            sample_steps: None,
            output_ratio: Default::default(),
        }
    }
    #[test]
    fn sample_steps_only_two_through_four_and_roundtrip() {
        let directory = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(directory.path()).unwrap();
        let base = base_config(&root);
        assert!(base.validate().is_ok());
        let json = serde_json::to_string(&base).unwrap();
        assert!(!json.contains("sample_steps"));
        assert!(
            serde_json::from_str::<Config>(&json)
                .unwrap()
                .validate()
                .is_ok()
        );
        for steps in [2u32, 3, 4] {
            let mut config = base.clone();
            config.sample_steps = Some(steps);
            assert!(config.validate().is_ok());
            let back: Config =
                serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
            assert_eq!(back.sample_steps, Some(steps));
        }
        for bad in [0u32, 1, 5, 8] {
            let mut config = base.clone();
            config.sample_steps = Some(bad);
            assert_eq!(config.validate(), Err(Error::InvalidArgument));
        }
    }
    #[test]
    fn backend_descriptor_rejects_the_legacy_interpreter_field_and_non_files() {
        let directory = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(directory.path()).unwrap();
        let base = base_config(&root);
        assert!(base.validate().is_ok());
        let json = serde_json::to_string(&base).unwrap();
        assert!(json.contains(r#""backend":{"kind":"isolated_worker""#));
        assert!(!json.contains(r#""python""#));
        let backend = json.find(r#""backend":"#).unwrap();
        let upstream = json.find(r#","upstream_dir""#).unwrap();
        for bad in [
            r#"{"python":"E:/python.exe"}"#,
            r#"{"kind":"native_rust","executable":"E:/w","entry":"E:/e"}"#,
            r#"{"kind":"isolated_worker","executable":"E:/w"}"#,
            r#"{"kind":"isolated_worker","executable":"E:/w","entry":"E:/e","args":[]}"#,
        ] {
            let replaced = format!("{}{}{}", &json[..backend], bad, &json[upstream..]);
            assert!(
                serde_json::from_str::<Config>(&replaced).is_err(),
                "{bad} must not parse"
            );
        }
        for mutate in 0..3 {
            let mut config = base.clone();
            let BackendSpec::IsolatedWorker { executable, entry } = &mut config.backend;
            match mutate {
                0 => *executable = "relative/worker".into(),
                1 => *entry = root.join("missing-entry"),
                _ => *executable = root.join("missing-executable"),
            }
            assert_eq!(config.validate(), Err(Error::InvalidArgument));
        }
    }
}
