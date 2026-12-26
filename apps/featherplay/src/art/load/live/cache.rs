//! File operations for public covers, on the blocking pool.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use featherplay_store::{read_sealed, write_sealed};
use image::RgbaImage;
use sha2::{Digest, Sha256};

use crate::art::load::{Crop, MAX_BYTES, decode_crop};

const DISK_CAP: u64 = 200 * 1024 * 1024;
const REFRESH: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Default)]
pub(super) struct Cache {
    // Only blocking jobs take this lock. A size estimate avoids retaining
    // thousands of filenames or rescanning the directory on each insertion.
    size: Mutex<Option<u64>>,
}

pub(super) enum Read {
    Hit(RgbaImage, Vec<u8>),
    Miss,
}

impl Cache {
    pub(super) fn read(&self, path: &Path, edge: u32, crop: Crop) -> Read {
        if let Ok(bytes) = read_sealed(path, MAX_BYTES)
            && let Some(decoded) = decode_crop(&bytes, edge, crop)
        {
            touch(path);
            return Read::Hit(decoded, bytes);
        }
        Read::Miss
    }

    pub(super) fn write(&self, path: &Path, bytes: &[u8]) {
        let Some(dir) = path.parent() else { return };
        let mut size = self.size.lock().unwrap_or_else(|e| e.into_inner());
        // A cover can be fetched again, so it isn't forced to the disk: one a
        // power loss cut short reads as a miss.
        if write_sealed(path, bytes).is_err() {
            return;
        }
        if let Some(total) = size.as_mut() {
            *total = total.saturating_add(bytes.len() as u64);
            if *total <= DISK_CAP {
                return;
            }
        }
        *size = prune(dir);
    }
}

// Keep the names used by the existing cache.
pub(super) fn file_name(url: &str) -> String {
    let digest = Sha256::digest(url.as_bytes());
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("{hex}.img")
}

fn touch(path: &Path) {
    if let Ok(time) = fs::metadata(path).and_then(|m| m.modified())
        && time.elapsed().is_ok_and(|age| age >= REFRESH)
        && let Ok(file) = fs::OpenOptions::new().write(true).open(path)
    {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn prune(dir: &Path) -> Option<u64> {
    let mut files = Vec::<(SystemTime, u64, PathBuf)>::new();
    let mut size = 0u64;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name();
        let Some(hash) = name.to_str().and_then(|s| s.strip_suffix(".img")) else {
            continue;
        };
        if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() {
            size = size.saturating_add(meta.len());
            files.push((
                meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                meta.len(),
                entry.path(),
            ));
        }
    }
    if size > DISK_CAP {
        files.sort_unstable_by_key(|file| file.0);
        for (_, bytes, path) in files {
            if fs::remove_file(path).is_ok() {
                size -= bytes;
            }
            if size <= DISK_CAP / 10 * 9 {
                break;
            }
        }
    }
    Some(size)
}

#[test]
fn a_broken_entry_gets_one_repair_without_touching_its_neighbour() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::default();
    let path = dir.path().join(file_name("one"));
    let other = dir.path().join(file_name("two"));
    cache.write(&path, b"broken");
    cache.write(&other, b"untouched");
    assert_eq!(read_sealed(&path, MAX_BYTES).unwrap(), b"broken");
    assert!(matches!(cache.read(&path, 120, Crop::Square), Read::Miss));
    assert!(!path.exists());
    assert_eq!(read_sealed(&other, MAX_BYTES).unwrap(), b"untouched");

    cache.write(&path, b"broken again");
    assert!(!matches!(cache.read(&path, 120, Crop::Video), Read::Miss));
    assert_eq!(read_sealed(&path, MAX_BYTES).unwrap(), b"broken again");

    let mut image = std::io::Cursor::new(Vec::new());
    RgbaImage::new(32, 32)
        .write_to(&mut image, image::ImageFormat::Png)
        .unwrap();
    cache.write(&path, image.get_ref());
    let Read::Hit(pixels, bytes) = cache.read(&path, 120, Crop::Square) else {
        panic!("lost a good replacement");
    };
    assert_eq!(pixels.dimensions(), (32, 32));
    assert_eq!(bytes, image.into_inner());
}
