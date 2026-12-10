use nai_foundation_sqlite::v561::{V561DataRoot, V561WorkbenchSetting};
use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const FORMATS: &[&str] = &["mp4", "mov", "mkv", "webm"];
const MAX_CATEGORIES: usize = 64;
const MAX_FILES: usize = 256;
const MAX_BYTES: u64 = 512 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum Request {
    List,
    AddReference,
    RemoveReference { path: PathBuf },
    CreateCategory { category: String },
    Import { category: String },
}

#[derive(serde::Serialize)]
pub(super) struct Category {
    name: String,
    videos: Vec<Video>,
}

#[derive(serde::Serialize)]
struct Video {
    name: String,
    bytes: u64,
}

fn redirected(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

pub(super) fn checked_category(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 40
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
    {
        return Err("VIDEO_CATEGORY_INVALID");
    }
    let upper = name.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "AUX" | "NUL" | "PRN")
        || ["COM", "LPT"].iter().any(|prefix| {
            upper.strip_prefix(prefix).is_some_and(|suffix| {
                suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit()
                    || matches!(suffix, "¹" | "²" | "³")
            })
        })
    {
        return Err("VIDEO_CATEGORY_INVALID");
    }
    Ok(name)
}

fn video_format(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            FORMATS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

fn directory(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "VIDEO_LIBRARY_IO")?;
    if !metadata.is_dir() || redirected(&metadata) {
        return Err("VIDEO_LIBRARY_PATH_REJECTED");
    }
    Ok(())
}

pub(super) fn list(root: &Path) -> Result<Vec<Category>> {
    directory(root)?;
    let mut output = Vec::new();
    for (index, entry) in fs::read_dir(root)
        .map_err(|_| "VIDEO_LIBRARY_IO")?
        .take(MAX_CATEGORIES + 1)
        .enumerate()
    {
        if index == MAX_CATEGORIES {
            return Err("VIDEO_CATEGORY_LIMIT");
        }
        let entry = entry.map_err(|_| "VIDEO_LIBRARY_IO")?;
        let Some(name) = entry
            .file_name()
            .into_string()
            .ok()
            .filter(|s| checked_category(s) == Ok(s.as_str()))
        else {
            continue;
        };
        let path = entry.path();
        if directory(&path).is_err() {
            continue;
        }
        output.push(Category {
            name,
            videos: videos(&path)?,
        });
    }
    output.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(output)
}

fn videos(path: &Path) -> Result<Vec<Video>> {
    let mut videos = Vec::new();
    for (index, entry) in fs::read_dir(path)
        .map_err(|_| "VIDEO_LIBRARY_IO")?
        .take(MAX_FILES + 1)
        .enumerate()
    {
        if index == MAX_FILES {
            return Err("VIDEO_FILE_LIMIT");
        }
        let entry = entry.map_err(|_| "VIDEO_LIBRARY_IO")?;
        if !video_format(&entry.path()) {
            continue;
        }
        let metadata = fs::symlink_metadata(entry.path()).map_err(|_| "VIDEO_LIBRARY_IO")?;
        if metadata.is_file() && !redirected(&metadata) {
            videos.push(Video {
                name: entry.file_name().to_string_lossy().into_owned(),
                bytes: metadata.len(),
            });
        }
    }
    videos.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(videos)
}

pub(super) fn create_category(root: &Path, category: &str) -> Result<()> {
    directory(root)?;
    let path = root.join(checked_category(category)?);
    require_slot(root, MAX_CATEGORIES, "VIDEO_CATEGORY_LIMIT")?;
    fs::create_dir(path).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => "VIDEO_CATEGORY_EXISTS",
        _ => "VIDEO_LIBRARY_IO",
    })
}

pub(super) fn import(root: &Path, category: &str, source: &Path) -> Result<()> {
    directory(root)?;
    let target = root.join(checked_category(category)?);
    directory(&target)?;
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| name.len() <= 240 && !name.contains(':'))
        .ok_or("VIDEO_FILE_INVALID")?;
    if !source.is_absolute() || !video_format(source) {
        return Err("VIDEO_FILE_INVALID");
    }
    let metadata = fs::symlink_metadata(source).map_err(|_| "VIDEO_LIBRARY_IO")?;
    if !metadata.is_file() || redirected(&metadata) {
        return Err("VIDEO_FILE_INVALID");
    }
    if metadata.len() == 0 || metadata.len() > MAX_BYTES {
        return Err("VIDEO_FILE_SIZE");
    }
    require_slot(&target, MAX_FILES, "VIDEO_FILE_LIMIT")?;
    let input = File::open(source).map_err(|_| "VIDEO_LIBRARY_IO")?;
    let mut draft = tempfile::NamedTempFile::new_in(&target).map_err(|_| "VIDEO_LIBRARY_IO")?;
    let copied =
        io::copy(&mut input.take(MAX_BYTES + 1), &mut draft).map_err(|_| "VIDEO_LIBRARY_IO")?;
    if copied != metadata.len() || copied > MAX_BYTES {
        return Err("VIDEO_FILE_SIZE");
    }
    draft.flush().map_err(|_| "VIDEO_LIBRARY_IO")?;
    draft.as_file().sync_all().map_err(|_| "VIDEO_LIBRARY_IO")?;
    draft
        .persist_noclobber(target.join(name))
        .map_err(|error| match error.error.kind() {
            io::ErrorKind::AlreadyExists => "VIDEO_FILE_EXISTS",
            _ => "VIDEO_LIBRARY_IO",
        })?;
    Ok(())
}

fn require_slot(path: &Path, limit: usize, code: &'static str) -> Result<()> {
    let mut entries = fs::read_dir(path).map_err(|_| "VIDEO_LIBRARY_IO")?;
    if entries.nth(limit - 1).is_some() {
        return Err(code);
    }
    Ok(())
}

const MAX_REFERENCES: usize = 8;
const MAX_SCAN_ENTRIES: usize = 2000;
const MAX_DEPTH: usize = 12;

#[derive(serde::Serialize)]
pub(super) struct Catalog {
    pub categories: Vec<Category>,
    pub references: Vec<Reference>,
}

#[derive(serde::Serialize)]
pub(super) struct Reference {
    path: PathBuf,
    entries: Vec<ReferenceEntry>,
    status: Option<&'static str>,
}

#[derive(serde::Serialize)]
struct ReferenceEntry {
    relative: PathBuf,
    bytes: Option<u64>,
}

fn scan(root: &Path) -> Reference {
    let mut result = Reference {
        path: root.to_owned(),
        entries: Vec::new(),
        status: None,
    };
    if directory(root).is_err() {
        result.status = Some("VIDEO_REFERENCE_UNAVAILABLE");
        return result;
    }
    let mut remaining = MAX_SCAN_ENTRIES;
    let mut pending = vec![(root.to_owned(), 0)];
    while let Some((parent, depth)) = pending.pop() {
        let Ok(children) = fs::read_dir(&parent) else {
            result.status = Some("VIDEO_REFERENCE_UNAVAILABLE");
            continue;
        };
        for child in children {
            if remaining == 0 {
                result.status = Some("VIDEO_REFERENCE_SCAN_LIMIT");
                return result;
            }
            remaining -= 1;
            let Ok(child) = child else {
                result.status = Some("VIDEO_REFERENCE_UNAVAILABLE");
                continue;
            };
            let path = child.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                result.status = Some("VIDEO_REFERENCE_UNAVAILABLE");
                continue;
            };
            if redirected(&meta) {
                continue;
            }
            if let Ok(relative) = path.strip_prefix(root) {
                if meta.is_dir() {
                    result.entries.push(ReferenceEntry {
                        relative: relative.to_owned(),
                        bytes: None,
                    });
                    if depth < MAX_DEPTH {
                        pending.push((path, depth + 1));
                    } else {
                        result.status = Some("VIDEO_REFERENCE_SCAN_LIMIT");
                    }
                } else if meta.is_file() && video_format(&path) {
                    result.entries.push(ReferenceEntry {
                        relative: relative.to_owned(),
                        bytes: Some(meta.len()),
                    });
                }
            }
        }
    }
    result.entries.sort_by(|a, b| a.relative.cmp(&b.relative));
    result
}

const LEGACY_REFERENCES: &str = "assets/video-references.json";

#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct SavedReferences {
    paths: Vec<PathBuf>,
}

fn check_paths(paths: &[PathBuf]) -> Result<()> {
    if paths.len() > MAX_REFERENCES
        || paths
            .iter()
            .any(|path| !path.is_absolute() || path.as_os_str().len() > 4096)
    {
        return Err("VIDEO_LIBRARY_IO");
    }
    Ok(())
}

pub(super) fn references(
    root: &Path,
    data: &V561DataRoot,
    request: Request,
    selected: Option<PathBuf>,
) -> std::result::Result<Catalog, String> {
    let key = V561WorkbenchSetting::VideoReferences;
    let original = super::setting_state(data, key, || {
        let legacy = super::data_path(data, LEGACY_REFERENCES)?;
        if !legacy.exists() {
            return Ok(None);
        }
        let value = super::read_setup_config(&legacy, 65536).ok_or("VIDEO_LIBRARY_IO")?;
        let paths: Vec<PathBuf> = serde_json::from_value(value).map_err(|_| "VIDEO_LIBRARY_IO")?;
        check_paths(&paths)?;
        Ok(Some(serde_json::json!({"paths": paths})))
    })?;
    let mut paths = original
        .clone()
        .map(serde_json::from_value::<SavedReferences>)
        .transpose()
        .map_err(|_| "VIDEO_LIBRARY_IO")?
        .unwrap_or_default()
        .paths;
    check_paths(&paths)?;
    let updated = match request {
        Request::List => false,
        Request::CreateCategory { category } => {
            create_category(root, &category)?;
            false
        }
        Request::Import { category } => {
            if let Some(source) = selected {
                import(root, &category, &source)?;
            }
            false
        }
        Request::AddReference => {
            if let Some(path) = selected {
                directory(&path)?;
                let path = fs::canonicalize(path).map_err(|_| "VIDEO_REFERENCE_UNAVAILABLE")?;
                #[cfg(windows)]
                if !matches!(path.components().next(), Some(std::path::Component::Prefix(p)) if
                    matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
                {
                    return Err("VIDEO_LIBRARY_PATH_REJECTED".into());
                }
                if path.as_os_str().len() > 4096
                    || paths.len() >= MAX_REFERENCES && !paths.contains(&path)
                {
                    return Err("VIDEO_REFERENCE_LIMIT".into());
                }
                if !paths.contains(&path) {
                    paths.push(path);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        Request::RemoveReference { path } => {
            let before = paths.len();
            paths.retain(|saved| *saved != path);
            before != paths.len()
        }
    };
    if updated {
        let saved =
            super::persist_setting_state(data, key, original.as_ref(), &SavedReferences { paths })?;
        paths = serde_json::from_value::<SavedReferences>(saved)
            .map_err(|_| "VIDEO_LIBRARY_IO")?
            .paths;
        check_paths(&paths)?;
    }
    Ok(Catalog {
        categories: list(root)?,
        references: paths.iter().map(|path| scan(path)).collect(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_into_category_and_preserves_existing_destination() {
        let root = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let file = source.path().join("介绍.MP4");
        fs::write(&file, b"original").unwrap();
        create_category(root.path(), "产品介绍").unwrap();
        assert_eq!(
            create_category(root.path(), "产品介绍"),
            Err("VIDEO_CATEGORY_EXISTS")
        );
        import(root.path(), "产品介绍", &file).unwrap();
        let categories = list(root.path()).unwrap();
        assert_eq!(categories[0].videos[0].name, "介绍.MP4");
        assert_eq!(categories[0].videos[0].bytes, 8);
        fs::write(&file, b"changed").unwrap();
        assert_eq!(
            import(root.path(), "产品介绍", &file),
            Err("VIDEO_FILE_EXISTS")
        );
        assert_eq!(
            fs::read(root.path().join("产品介绍/介绍.MP4")).unwrap(),
            b"original"
        );
        assert_eq!(fs::read(file).unwrap(), b"changed");
    }

    #[test]
    fn rejects_unsafe_names_and_out_of_bounds_files() {
        let root = tempfile::tempdir().unwrap();
        for name in ["../escape", "a/b", "a\\b", "COM1", "NUL", ""] {
            assert_eq!(
                create_category(root.path(), name),
                Err("VIDEO_CATEGORY_INVALID")
            );
        }
        create_category(root.path(), "分类").unwrap();
        let source = root.path().join("empty.mp4");
        File::create(&source).unwrap();
        assert_eq!(import(root.path(), "分类", &source), Err("VIDEO_FILE_SIZE"));
        assert!(list(root.path()).unwrap()[0].videos.is_empty());
    }

    #[test]
    fn persists_reference_and_lists_nested_videos_without_copying() {
        let data = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let library = data.path().join("videos");
        fs::create_dir(&library).unwrap();
        let database = V561DataRoot::open(data.path()).unwrap();
        fs::create_dir(source.path().join("课程")).unwrap();
        fs::write(source.path().join("课程/演示.mp4"), b"fixture").unwrap();
        fs::write(source.path().join("课程/备注.txt"), b"text").unwrap();
        references(
            &library,
            &database,
            Request::AddReference,
            Some(source.path().to_owned()),
        )
        .unwrap();
        let reopened = V561DataRoot::open(data.path()).unwrap();
        let catalog = references(&library, &reopened, Request::List, None).unwrap();
        let item = &catalog.references[0];
        assert_eq!(item.entries.len(), 2);
        assert_eq!(item.entries[0].bytes, None);
        assert_eq!(item.entries[1].bytes, Some(7));
        assert!(catalog.categories.is_empty());
        let cleared = references(
            &library,
            &reopened,
            Request::RemoveReference {
                path: item.path.clone(),
            },
            None,
        )
        .unwrap();
        assert!(cleared.references.is_empty());
        let legacy = database.resolve(LEGACY_REFERENCES).unwrap();
        fs::write(&legacy, serde_json::to_vec(&[source.path()]).unwrap()).unwrap();
        let reopened = V561DataRoot::open(data.path()).unwrap();
        assert!(
            references(&library, &reopened, Request::List, None)
                .unwrap()
                .references
                .is_empty()
        );
        assert!(legacy.is_file());
        assert!(source.path().join("课程/演示.mp4").is_file());
    }
}
