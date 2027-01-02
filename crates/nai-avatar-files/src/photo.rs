//! Single photo policy and content-addressed store for avatar portraits.
//!
//! Accepted photos are bounded JPEG files (framing and dimensions valid,
//! `1..=MAX_PHOTO_BYTES` bytes) stored as `avatar-photos/<sha256>.jpg`.
//! Header inspection is not decoding or an authorization; a decoder must still
//! validate all pixels in an isolated, resource-limited context.
//!
//! Error codes: `PHOTO_PATH_REJECTED` (bad path argument), `PHOTO_IDENTITY_REJECTED`
//! (bad digest argument), `PHOTO_MISSING` (no stored photo), `PHOTO_INVALID` /
//! `PHOTO_DIMENSIONS_REJECTED` (bytes rejected by [`inspect_jpeg`]),
//! `PHOTO_SIZE_REJECTED` (empty or above [`MAX_PHOTO_BYTES`]), `PHOTO_UNREADABLE`,
//! `PHOTO_STORE_FAILED` and `PHOTO_INTEGRITY_FAILED` (stored bytes differ from
//! their digest).
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

pub const MAX_PHOTO_BYTES: usize = 8 * 1024 * 1024;
const MAX_DIMENSION: u32 = 4096;
const MAX_PIXELS: u64 = 16 * 1024 * 1024;

fn check_digest(digest: &str) -> Result<(), String> {
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("PHOTO_IDENTITY_REJECTED".into());
    }
    Ok(())
}

/// Absolute path of a stored photo. Validates the digest only; the file is not
/// read here.
pub fn stored_photo_path(root: &Path, digest: &str) -> Result<PathBuf, String> {
    check_digest(digest)?;
    Ok(root.join("avatar-photos").join(format!("{digest}.jpg")))
}

fn stored_error(code: String) -> String {
    match code.as_str() {
        "AVATAR_SIZE_REJECTED" => "PHOTO_SIZE_REJECTED".into(),
        "AVATAR_READ_FAILED" => "PHOTO_UNREADABLE".into(),
        "AVATAR_STORE_FAILED" => "PHOTO_STORE_FAILED".into(),
        // A missing directory or entry is absence, not corruption.
        _ => "PHOTO_MISSING".into(),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PhotoMetadata {
    pub width: u32,
    pub height: u32,
    pub sha256: String,
}

/// Checks bounded JPEG framing and dimensions only; a decoder must still
/// validate all pixels in an isolated, resource-limited context.
pub fn inspect_jpeg(data: &[u8]) -> Result<PhotoMetadata, &'static str> {
    if data.len() < 8 || data.len() > MAX_PHOTO_BYTES || !data.starts_with(&[0xff, 0xd8]) {
        return Err("PHOTO_INVALID");
    }
    // Some legitimate JPEGs carry trailing metadata. Bound it, and never
    // interpret it as an authorization or decoded image.
    let end = data
        .windows(2)
        .rposition(|w| w == [0xff, 0xd9])
        .and_then(|n| n.checked_add(2))
        .ok_or("PHOTO_INVALID")?;
    if data.len() - end > 4096 || end < 8 {
        return Err("PHOTO_INVALID");
    }
    let mut i = 2usize;
    let mut dimensions = None;
    let mut found_scan = false;
    while i < end - 2 {
        if data[i] != 0xff {
            return Err("PHOTO_INVALID");
        }
        while i < end - 2 && data[i] == 0xff {
            i += 1;
        }
        if i >= end - 2 {
            return Err("PHOTO_INVALID");
        }
        let marker = data[i];
        i += 1;
        if marker == 0xda {
            if i.checked_add(2).filter(|n| *n <= end - 2).is_none() {
                return Err("PHOTO_INVALID");
            }
            let scan_length = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
            if scan_length < 6
                || i.checked_add(scan_length)
                    .filter(|n| *n < end - 2)
                    .is_none()
            {
                return Err("PHOTO_INVALID");
            }
            found_scan = true;
            break;
        }
        if marker == 0x01 {
            continue;
        }
        if marker == 0 || marker == 0xd8 || marker == 0xd9 || (0xd0..=0xd7).contains(&marker) {
            return Err("PHOTO_INVALID");
        }
        if i.checked_add(2).filter(|n| *n <= end - 2).is_none() {
            return Err("PHOTO_INVALID");
        }
        let length = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if length < 2 || i.checked_add(length).filter(|n| *n <= end - 2).is_none() {
            return Err("PHOTO_INVALID");
        }
        if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
            if dimensions.is_some() || length < 8 {
                return Err("PHOTO_INVALID");
            }
            let precision = data[i + 2];
            let height = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
            let width = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            let components = data[i + 7] as usize;
            if precision != 8
                || components == 0
                || components > 4
                || length != 8 + 3 * components
                || width == 0
                || height == 0
                || width > MAX_DIMENSION
                || height > MAX_DIMENSION
                || u64::from(width) * u64::from(height) > MAX_PIXELS
            {
                return Err("PHOTO_DIMENSIONS_REJECTED");
            }
            dimensions = Some((width, height));
        }
        i += length;
    }
    let (width, height) = dimensions.ok_or("PHOTO_INVALID")?;
    if !found_scan {
        return Err("PHOTO_INVALID");
    }
    Ok(PhotoMetadata {
        width,
        height,
        sha256: Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    })
}

/// Read a user-selected photo file under the photo policy. The path must be
/// absolute and name a regular file without following a symlink; bytes are
/// read bounded and inspected by [`inspect_jpeg`].
pub fn read_photo_file(path: &Path) -> Result<(Vec<u8>, PhotoMetadata), String> {
    if !path.is_absolute() {
        return Err("PHOTO_PATH_REJECTED".into());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|_| "PHOTO_MISSING")?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err("PHOTO_INVALID".into());
    }
    if metadata.len() == 0 || metadata.len() > MAX_PHOTO_BYTES as u64 {
        return Err("PHOTO_SIZE_REJECTED".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| "PHOTO_UNREADABLE")?
        .take(MAX_PHOTO_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "PHOTO_UNREADABLE")?;
    if bytes.is_empty() || bytes.len() > MAX_PHOTO_BYTES {
        return Err("PHOTO_SIZE_REJECTED".into());
    }
    let meta = inspect_jpeg(&bytes).map_err(str::to_owned)?;
    Ok((bytes, meta))
}

/// Read a content-addressed stored photo under a held root handle.
/// Header validation is not full image decoding or an authorization.
pub fn read_stored_photo(
    root: &std::path::Path,
    digest: &str,
) -> Result<(Vec<u8>, PhotoMetadata), String> {
    check_digest(digest)?;
    let directory = crate::SelectedDirectory::open(root)
        .and_then(|base| base.child("avatar-photos"))
        .map_err(|_| "PHOTO_MISSING".to_owned())?;
    let bytes = directory
        .read(&format!("{digest}.jpg"), MAX_PHOTO_BYTES)
        .map_err(stored_error)?;
    let meta = inspect_jpeg(&bytes).map_err(str::to_owned)?;
    if meta.sha256 != digest {
        return Err("PHOTO_INTEGRITY_FAILED".into());
    }
    Ok((bytes, meta))
}

/// Write an exact snapshot photo set into a new destination-owned directory.
/// A failed destination is incomplete and must not be treated as a backup.
pub fn copy_stored_photos<F: Fn() -> Result<(), String>>(
    source: &std::path::Path,
    destination: &std::path::Path,
    digests: &[String],
    check: F,
) -> Result<(), String> {
    check()?;
    if digests.len() > 1024 {
        return Err("PHOTO_SIZE_REJECTED".into());
    }
    let src = std::fs::canonicalize(source).map_err(|_| "PHOTO_PATH_REJECTED")?;
    let dst = std::fs::canonicalize(destination).map_err(|_| "PHOTO_PATH_REJECTED")?;
    if src == dst || src.starts_with(&dst) {
        return Err("PHOTO_PATH_REJECTED".into());
    }
    let mut unique = std::collections::BTreeSet::new();
    for digest in digests {
        check()?;
        if !unique.insert(digest) {
            return Err("PHOTO_IDENTITY_REJECTED".into());
        }
        read_stored_photo(source, digest)?;
    }
    if digests.is_empty() {
        return check();
    }
    let photo_root =
        std::fs::canonicalize(source.join("avatar-photos")).map_err(|_| "PHOTO_PATH_REJECTED")?;
    if photo_root.starts_with(&dst) || dst.starts_with(&photo_root) {
        return Err("PHOTO_PATH_REJECTED".into());
    }
    let target = crate::SelectedDirectory::open(destination)
        .and_then(|base| base.create_child("avatar-photos"))
        .map_err(|_| "PHOTO_STORE_FAILED".to_owned())?;
    for digest in digests {
        check()?;
        let (bytes, _) = read_stored_photo(source, digest)?;
        target.write_new(&format!("{digest}.jpg"), &bytes)?;
        check()?;
        read_stored_photo(destination, digest)?;
    }
    check()
}

/// Install a private, content-addressed source photo. Existing bytes are never
/// overwritten; a failed write can leave a rejected partial file for inspection.
pub fn store_photo(root: &std::path::Path, bytes: &[u8]) -> Result<PhotoMetadata, String> {
    let meta = inspect_jpeg(bytes).map_err(str::to_owned)?;
    let base = crate::SelectedDirectory::open(root).map_err(|_| "PHOTO_STORE_FAILED")?;
    let photos = match base.child("avatar-photos") {
        Ok(d) => d,
        Err(_) => base
            .create_child("avatar-photos")
            .map_err(|_| "PHOTO_STORE_FAILED")?,
    };
    let name = format!("{}.jpg", meta.sha256);
    if photos.write_new(&name, bytes).is_err() {
        let (existing, _) = read_stored_photo(root, &meta.sha256)?;
        if existing != bytes {
            return Err("PHOTO_INTEGRITY_FAILED".into());
        }
    }
    let (_, observed) = read_stored_photo(root, &meta.sha256)?;
    if observed != meta {
        return Err("PHOTO_INTEGRITY_FAILED".into());
    }
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut v = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8];
        v.extend(height.to_be_bytes());
        v.extend(width.to_be_bytes());
        v.extend([
            1, 1, 0x11, 0, 0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, 0, 0xff, 0xd9,
        ]);
        v
    }
    #[test]
    fn jpeg_header_limits_and_corruption_are_rejected() {
        let good = jpeg(640, 480);
        let p = inspect_jpeg(&good).unwrap();
        assert_eq!((p.width, p.height), (640, 480));
        assert_eq!(p.sha256.len(), 64);
        assert!(inspect_jpeg(b"not jpeg").is_err());
        assert!(inspect_jpeg(&jpeg(4097, 20)).is_err());
        assert!(inspect_jpeg(&jpeg(0, 20)).is_err());
        let mut bad = good.clone();
        bad[5] = 255;
        assert!(inspect_jpeg(&bad).is_err());
        assert!(inspect_jpeg(&good[..good.len() - 2]).is_err());
        assert!(inspect_jpeg(&vec![0; MAX_PHOTO_BYTES + 1]).is_err());
        let mut trailing = good.clone();
        trailing.extend([0u8; 24]);
        assert!(inspect_jpeg(&trailing).is_ok());
        trailing.extend(vec![0u8; 4097]);
        assert!(inspect_jpeg(&trailing).is_err());
        let mut scan = good.clone();
        let at = scan.windows(2).position(|w| w == [0xff, 0xda]).unwrap();
        scan[at + 2] = 255;
        assert!(inspect_jpeg(&scan).is_err());
    }
    #[test]
    fn picked_photo_file_is_bounded_absolute_jpeg_only() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("portrait.jpg");
        let bytes = jpeg(640, 480);
        std::fs::write(&good, &bytes).unwrap();
        let (read, meta) = read_photo_file(&good).unwrap();
        assert_eq!(read, bytes);
        assert_eq!((meta.width, meta.height), (640, 480));
        assert_eq!(
            stored_photo_path(dir.path(), &meta.sha256).unwrap(),
            dir.path()
                .join("avatar-photos")
                .join(format!("{}.jpg", meta.sha256))
        );
        assert_eq!(
            stored_photo_path(dir.path(), "not-a-digest").unwrap_err(),
            "PHOTO_IDENTITY_REJECTED"
        );
        let relative = std::path::Path::new("portrait.jpg");
        assert_eq!(
            read_photo_file(relative).unwrap_err(),
            "PHOTO_PATH_REJECTED"
        );
        assert_eq!(
            read_photo_file(&dir.path().join("absent.jpg")).unwrap_err(),
            "PHOTO_MISSING"
        );
        let png = dir.path().join("portrait.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\nnot a jpeg").unwrap();
        assert_eq!(read_photo_file(&png).unwrap_err(), "PHOTO_INVALID");
        let empty = dir.path().join("empty.jpg");
        std::fs::write(&empty, []).unwrap();
        assert_eq!(read_photo_file(&empty).unwrap_err(), "PHOTO_SIZE_REJECTED");
        let oversized = dir.path().join("oversized.jpg");
        let mut big = bytes.clone();
        big.resize(MAX_PHOTO_BYTES + 1, 0);
        std::fs::write(&oversized, &big).unwrap();
        assert_eq!(
            read_photo_file(&oversized).unwrap_err(),
            "PHOTO_SIZE_REJECTED"
        );
        assert_eq!(read_photo_file(dir.path()).unwrap_err(), "PHOTO_INVALID");
        let stored = store_photo(dir.path(), &bytes).unwrap();
        assert_eq!(stored, meta);
        assert_eq!(read_stored_photo(dir.path(), &meta.sha256).unwrap().1, meta);
        assert_eq!(
            read_stored_photo(dir.path(), &"0".repeat(64)).unwrap_err(),
            "PHOTO_MISSING"
        );
    }
    #[test]
    #[ignore = "explicit local user-provided photo only; header probe is not a decoder"]
    fn local_photo_header_probe() {
        let path = std::path::PathBuf::from(
            std::env::var_os("NAI_LOCAL_PHOTO_PROBE").expect("explicit path"),
        );
        let parent = path.parent().unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        let bytes = crate::SelectedDirectory::open(parent)
            .unwrap()
            .read(name, MAX_PHOTO_BYTES)
            .unwrap();
        let meta = inspect_jpeg(&bytes).unwrap();
        assert!(meta.width > 0 && meta.height > 0);
        let isolated = tempfile::tempdir().unwrap();
        let stored = store_photo(isolated.path(), &bytes).unwrap();
        assert_eq!(stored, meta);
        assert_eq!(store_photo(isolated.path(), &bytes).unwrap(), meta);
        assert_eq!(
            read_stored_photo(isolated.path(), &meta.sha256).unwrap().0,
            bytes
        );
        let backup = tempfile::tempdir().unwrap();
        copy_stored_photos(
            isolated.path(),
            backup.path(),
            std::slice::from_ref(&meta.sha256),
            || Ok(()),
        )
        .unwrap();
        assert_eq!(
            read_stored_photo(backup.path(), &meta.sha256).unwrap().0,
            bytes
        );
        eprintln!(
            "local JPEG header and isolated storage/backup: {}x{}; {} bytes",
            meta.width,
            meta.height,
            bytes.len()
        );
    }
}
