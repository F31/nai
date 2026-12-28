//! 夜航工作台 SQLite 端口实现。
//!
//! `crates/nai-studio` 定义 `*Store` 端口，这里提供唯一具体存储实现；
//! 桌面壳只做装配，不再内联 SQLite 适配类型。

use crate::v561::{V561DataRoot, V561WorkbenchSetting};
use nai_studio::{
    narrative_library::LibraryStore,
    seven_domain_memory::MemoryStore as SevenDomainMemoryStore,
    storytelling_skill::StoryStore,
};
use std::path::PathBuf;

pub fn data_path(data: &V561DataRoot, path: &str) -> Result<PathBuf, String> {
    data.resolve(path)
        .map_err(|_| "DATA_ROOT_UNAVAILABLE".into())
}

pub fn setting_state(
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

pub fn persist_setting_state(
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

pub struct SqliteLibraryStore<'a> {
    data: &'a V561DataRoot,
}

impl<'a> SqliteLibraryStore<'a> {
    pub fn new(data: &'a V561DataRoot) -> Self {
        Self { data }
    }
}

impl LibraryStore for SqliteLibraryStore<'_> {
    fn load(&self) -> Result<Option<serde_json::Value>, &'static str> {
        self.data
            .workbench_setting(V561WorkbenchSetting::NarrativeLibrary)
            .map_err(|_| "NARRATIVE_IO")
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value, &'static str> {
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

pub struct SqliteSevenDomainMemoryStore<'a> {
    data: &'a V561DataRoot,
}

impl<'a> SqliteSevenDomainMemoryStore<'a> {
    pub fn new(data: &'a V561DataRoot) -> Self {
        Self { data }
    }
}

impl SevenDomainMemoryStore for SqliteSevenDomainMemoryStore<'_> {
    fn load(&self) -> Result<Option<serde_json::Value>, &'static str> {
        self.data
            .workbench_setting(V561WorkbenchSetting::SevenDomainMemory)
            .map_err(|_| "MEMORY_IO")
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value, &'static str> {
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

pub struct SqliteStoryStore<'a> {
    data: &'a V561DataRoot,
}

impl<'a> SqliteStoryStore<'a> {
    pub fn new(data: &'a V561DataRoot) -> Self {
        Self { data }
    }
}

impl StoryStore for SqliteStoryStore<'_> {
    fn load(&self) -> Result<Option<serde_json::Value>, &'static str> {
        self.data
            .workbench_setting(V561WorkbenchSetting::StorySkill)
            .map_err(|_| "STORY_IO")
    }

    fn save_if_revision(
        &mut self,
        expected: Option<&serde_json::Value>,
        value: &serde_json::Value,
    ) -> Result<serde_json::Value, &'static str> {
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
