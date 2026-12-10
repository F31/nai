use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const INVALID: &str = "SCENE_INVALID";
const IO: &str = "SCENE_IO";
const MAX_FILE_BYTES: u64 = 8192;
pub(super) const MAX_SCENES: u8 = 8;

pub(super) fn file_name(slot: u8) -> Result<String, &'static str> {
    match slot {
        1 => Ok("local-scene.json".into()),
        2..=MAX_SCENES => Ok(format!("local-scene-{slot}.json")),
        _ => Err(INVALID),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", tag = "action", deny_unknown_fields)]
pub(super) enum Action {
    List,
    Read {
        slot: u8,
    },
    Save {
        slot: u8,
        title: String,
        script: String,
    },
    Start {
        slot: u8,
    },
    Copy {
        slot: u8,
    },
}

#[derive(Serialize)]
pub(super) struct Summary {
    pub slot: u8,
    pub title: String,
}

#[derive(Default, Serialize)]
pub(super) struct Response {
    pub scenes: Vec<Summary>,
    pub selected: Option<u8>,
    pub draft: Option<Draft>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    version: u32,
    pub title: String,
    pub script: String,
    output: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    faq_revision: Option<u32>,
    auto_reply: bool,
}

impl Draft {
    pub fn new(title: String, script: String, faq_revision: Option<u32>) -> Self {
        Self {
            version: 1,
            title,
            script,
            output: "local".into(),
            faq_revision,
            auto_reply: false,
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.version != 1
            || self.title.trim().is_empty()
            || self.title.chars().count() > 64
            || self.script.trim().is_empty()
            || self.script.chars().count() > 1024
            || self.output != "local"
            || self.faq_revision == Some(0)
            || self.auto_reply
        {
            return Err(INVALID);
        }
        Ok(())
    }

    pub fn check_faq(&self, revision: Option<u32>) -> Result<(), &'static str> {
        if self.faq_revision != revision {
            return Err("SCENE_FAQ_CHANGED");
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Option<Self>, &'static str> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(IO),
        };
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| IO)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(INVALID);
        }
        let draft: Self = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
        draft.validate()?;
        Ok(Some(draft))
    }

    pub fn save(&self, path: &Path) -> Result<(), &'static str> {
        self.stage(path)?.persist(path).map_err(|_| IO)?;
        Ok(())
    }

    fn stage(&self, path: &Path) -> Result<tempfile::NamedTempFile, &'static str> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| INVALID)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(INVALID);
        }
        let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or(IO)?).map_err(|_| IO)?;
        file.write_all(&bytes).map_err(|_| IO)?;
        file.as_file().sync_all().map_err(|_| IO)?;
        Ok(file)
    }

    pub fn copy_to_free_slot(
        mut self,
        path: impl Fn(u8) -> Result<PathBuf, String>,
    ) -> Result<(u8, Self), String> {
        self.title = format!(
            "{}（副本）",
            self.title.chars().take(60).collect::<String>()
        );
        for slot in 1..=MAX_SCENES {
            let destination = path(slot)?;
            if destination.exists() {
                continue;
            }
            match self.stage(&destination)?.persist_noclobber(destination) {
                Ok(_) => return Ok((slot, self)),
                Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(IO.into()),
            }
        }
        Err("SCENE_LIMIT".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_preserves_saved_script_and_rejects_changed_faq() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("local-scene.json");
        assert!(Draft::load(&path).unwrap().is_none());
        let draft = Draft::new("测试".into(), "这是第一句。".into(), Some(2));
        draft.save(&path).unwrap();
        assert!(
            Draft::new("".into(), "替换".into(), Some(3))
                .save(&path)
                .is_err()
        );
        let restored = Draft::load(&path).unwrap().unwrap();
        assert_eq!(restored.script, "这是第一句。");
        assert!(restored.check_faq(Some(2)).is_ok());
        assert_eq!(restored.check_faq(Some(3)), Err("SCENE_FAQ_CHANGED"));
        Draft::new("测试".into(), "更新后的讲稿。".into(), None)
            .save(&path)
            .unwrap();
        assert_eq!(
            Draft::load(&path).unwrap().unwrap().script,
            "更新后的讲稿。"
        );
    }

    #[test]
    fn copy_keeps_source_and_revision_and_refuses_to_overwrite_a_full_collection() {
        let root = tempfile::tempdir().unwrap();
        let path = |slot| Ok(root.path().join(file_name(slot)?));
        let first = path(1).unwrap();
        Draft::new("原场次".into(), "原讲稿".into(), Some(2))
            .save(&first)
            .unwrap();
        let source = || Draft::load(&first).unwrap().unwrap();
        let (slot, copied) = source().copy_to_free_slot(path).unwrap();
        assert_eq!(slot, 2);
        assert_eq!(copied.title, "原场次（副本）");
        assert!(copied.check_faq(Some(2)).is_ok());
        Draft::new("副本".into(), "新讲稿".into(), None)
            .save(&path(slot).unwrap())
            .unwrap();
        assert_eq!(source().script, "原讲稿");
        assert_eq!(
            Draft::load(&path(slot).unwrap()).unwrap().unwrap().script,
            "新讲稿"
        );
        for expected in 3..=MAX_SCENES {
            assert_eq!(source().copy_to_free_slot(path).unwrap().0, expected);
        }
        assert!(matches!(source().copy_to_free_slot(path), Err(error) if error == "SCENE_LIMIT"));
        assert!(file_name(0).is_err());
        assert!(file_name(9).is_err());
    }
}
