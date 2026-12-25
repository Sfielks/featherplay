//! Public thumbnails only. No account headers or user-provided hosts, and no redirect to
//! an address that `url` wouldn't load itself.

mod flight;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use featherplay_store::{Paths, read_sealed, write_sealed};
use sha2::{Digest, Sha256};

use super::super::edge_for;
use super::{Crop, Decoded, MAX_BYTES, SemaphorePermit, blocking, decode};

const DISK_CAP: u64 = 200 * 1024 * 1024;
const REFRESH: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Default)]
pub(crate) struct Disk {
    downloads: flight::Downloads,
    // Only blocking jobs take this lock. A size estimate avoids retaining
    // thousands of filenames or rescanning the directory on each insertion.
    size: Mutex<Option<u64>>,
}

pub(super) async fn fetch(
    disk: Arc<Disk>,
    url: &str,
    physical: u32,
    crop: Crop,
    permit: SemaphorePermit<'static>,
    online: bool,
) -> Option<Decoded> {
    let edge = edge_for(physical);
    let Some(url) = super::url::request_url(url, edge, crop) else {
        let long = url.len() > super::url::LONGEST;
        super::url::failed(url, if long { "too long" } else { "refused" });
        return None;
    };
    let path = Paths::resolve().cache.join("covers").join(file_name(&url));
    // Join before checking disk so a second miss cannot race the first write.
    // Only an online miss starts the transfer.
    let flight = online.then(|| disk.downloads.join(url.clone()));
    let cached = blocking(move || {
        if let Ok(bytes) = read_sealed(&path, MAX_BYTES)
            && let Some(decoded) = super::decode_crop(&bytes, edge, crop)
        {
            touch(&path);
            return Ok(Decoded::new(decoded, &bytes, physical, crop, permit));
        }
        Err((path, permit))
    })
    .await
    .ok()?;
    let (path, permit) = match cached {
        Ok(image) => return Some(image),
        Err(miss) => miss,
    };
    let flight = flight?;
    let bytes = flight.receive(download).await?;
    blocking(move || {
        let Some(image) = decode(&bytes, physical, crop, permit) else {
            super::url::failed(&url, &format!("no picture in {} bytes", bytes.len()));
            return None;
        };
        flight.saved.get_or_init(|| disk.write(&path, &bytes));
        Some(image)
    })
    .await
    .ok()?
}

async fn download(url: String) -> Option<Vec<u8>> {
    match transfer(&url).await {
        Ok(bytes) => Some(bytes),
        Err(why) => {
            super::url::failed(&url, &why);
            None
        }
    }
}

/// The picture's bytes, or why they didn't come: words for the log, without the address.
async fn transfer(url: &str) -> Result<Vec<u8>, String> {
    let mut response = get(url).await?;
    if response.status().is_redirection() {
        // A mix whose songs have no picture is sent to a plain one on another host.
        let to = response.headers().get("location");
        let to = to.and_then(|to| response.url().join(to.to_str().ok()?).ok());
        let to = to.filter(|to| super::url::ours(to.as_str()));
        response = get(to.ok_or("sent elsewhere")?.as_str()).await?;
    }
    let size = response.content_length().unwrap_or_default();
    if !response.status().is_success() {
        return Err(format!("status {}", response.status().as_u16()));
    }
    let large = || format!("over {MAX_BYTES} bytes");
    if size > MAX_BYTES as u64 {
        return Err(large());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    while let Some(chunk) = response.chunk().await.map_err(broke)? {
        if chunk.len() > MAX_BYTES - bytes.len() {
            return Err(large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn get(url: &str) -> Result<reqwest::Response, String> {
    let request = featherplay_proxy::shared_api_client().get(url);
    let request = request.header("user-agent", "featherplay");
    let answer = request.timeout(Duration::from_secs(15)).send().await;
    answer.map_err(broke)
}

fn broke(e: reqwest::Error) -> String {
    let late = e.is_timeout();
    if late { "timed out" } else { "no connection" }.into()
}

// Keep the names used by the existing cache.
fn file_name(url: &str) -> String {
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

impl Disk {
    fn write(&self, path: &Path, bytes: &[u8]) {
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
