//! Public thumbnails only. No account headers or user-provided hosts, and no redirect to
//! an address that `url` wouldn't load itself.

mod cache;
mod flight;

use std::ops::ControlFlow::{Break, Continue};
use std::sync::Arc;
use std::time::Duration;

use featherplay_store::Paths;

use super::super::edge_for;
use super::{Crop, Decoded, Failure, MAX_BYTES, SemaphorePermit, blocking, decode};
use cache::{Cache, Read, file_name};

#[derive(Default)]
pub(crate) struct Disk {
    downloads: flight::Downloads,
    cache: Cache,
}

pub(super) async fn fetch(
    disk: Arc<Disk>,
    url: &str,
    physical: u32,
    crop: Crop,
    permit: SemaphorePermit<'static>,
    online: bool,
) -> Result<Decoded, Failure> {
    let edge = edge_for(physical);
    let Some(url) = super::url::request_url(url, edge, crop) else {
        let long = url.len() > super::url::LONGEST;
        super::url::failed(url, if long { "too long" } else { "refused" });
        return Err(Failure::Refused);
    };
    let path = Paths::resolve().cache.join("covers").join(file_name(&url));
    // Join before checking disk so a second miss cannot race the first write.
    // Only an online miss starts the transfer.
    let flight = online.then(|| disk.downloads.join(url.clone()));
    let cached = blocking(move || {
        let repair = match disk.cache.read(&path, edge, crop) {
            Read::Hit(decoded, bytes) => {
                return Break(Ok(Decoded::new(decoded, &bytes, physical, crop, permit)));
            }
            Read::Refused => return Break(Err(Failure::Refused)),
            Read::Miss => None,
            Read::Repair(ticket) => Some(ticket),
        };
        Continue((disk, path, permit, repair))
    })
    .await
    .map_err(|_| Failure::Retry)?;
    let (disk, path, permit, repair) = match cached {
        Break(result) => return result,
        Continue(miss) => miss,
    };
    let flight = flight.ok_or(Failure::Retry)?;
    let failure = if repair.is_some() {
        Failure::Refused
    } else {
        Failure::Retry
    };
    let bytes = flight
        .receive(move |url| async move {
            if repair.is_some_and(|ticket| !ticket.start()) {
                return None;
            }
            download(url).await
        })
        .await
        .ok_or(failure)?;
    blocking(move || {
        let Some(image) = decode(&bytes, physical, crop, permit) else {
            super::url::failed(&url, &format!("no picture in {} bytes", bytes.len()));
            return Err(failure);
        };
        flight.saved.get_or_init(|| disk.cache.write(&path, &bytes));
        Ok(image)
    })
    .await
    .map_err(|_| failure)?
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
