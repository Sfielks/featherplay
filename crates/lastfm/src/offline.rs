//! Scrobbles that failed to send, kept on disk and retried later.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::client::MAX_BATCH;

/// Last.fm rejects scrobbles with timestamps older than this.
const MAX_AGE_S: i64 = 14 * 86_400;

/// The most scrobbles a queue keeps; past it the oldest go. Two months of all-day listening,
/// a few MB of JSON.
pub const MAX_QUEUED: usize = 20_000;

/// One scrobble waiting to be sent. `timestamp` is the UTC Unix time the track started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingScrobble {
    pub artist: String,
    pub track: String,
    pub album: Option<String>,
    pub timestamp: i64,
    pub duration_s: Option<u32>,
    /// The track's video id (ListenBrainz's `origin_url`). Queues saved before it existed
    /// load without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
}

/// An offline scrobble queue, stored as JSON: Last.fm's at `{config}/scrobble-queue.json`,
/// ListenBrainz's at `{config}/listenbrainz-queue.json`. Both keep at most `MAX_QUEUED`;
/// only Last.fm's drops what is older than Last.fm takes (`take_batch`), since ListenBrainz
/// takes listens of any age (`take_batch_any_age`).
#[derive(Debug, Default)]
pub struct OfflineQueue {
    items: Vec<PendingScrobble>,
}

impl OfflineQueue {
    /// Loads the queue from `path`. A missing or unreadable file gives an empty queue.
    pub fn load(path: &Path) -> Self {
        let mut items: Vec<PendingScrobble> = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if items.len() > MAX_QUEUED {
            items.drain(..items.len() - MAX_QUEUED);
            items.shrink_to_fit();
        }
        Self { items }
    }

    /// Queues `s` last; past `MAX_QUEUED` the oldest-queued go.
    pub fn push(&mut self, s: PendingScrobble) {
        self.items.push(s);
        let over = self.items.len().saturating_sub(MAX_QUEUED);
        self.items.drain(..over);
    }

    /// Drops scrobbles older than 14 days at `now` (Unix seconds), then removes and
    /// returns the oldest-queued ones, at most 50.
    pub fn take_batch(&mut self, now: i64) -> Vec<PendingScrobble> {
        self.items
            .retain(|s| now.saturating_sub(s.timestamp) <= MAX_AGE_S);
        self.take_batch_any_age()
    }

    /// Removes and returns the oldest-queued scrobbles, at most 50, whatever their age.
    pub fn take_batch_any_age(&mut self) -> Vec<PendingScrobble> {
        let n = self.items.len().min(MAX_BATCH);
        self.items.drain(..n).collect()
    }

    /// `take_batch` without the taking: the batch stays queued (and saved) until its
    /// reply says it was taken (`remove`).
    pub fn peek_batch(&mut self, now: i64) -> Vec<PendingScrobble> {
        self.items
            .retain(|s| now.saturating_sub(s.timestamp) <= MAX_AGE_S);
        self.peek_batch_any_age()
    }

    /// `take_batch_any_age` without the taking.
    pub fn peek_batch_any_age(&self) -> Vec<PendingScrobble> {
        self.items[..self.items.len().min(MAX_BATCH)].to_vec()
    }

    /// Removes `batch`'s scrobbles (a batch `peek_batch` gave that the service took), where
    /// they are now.
    pub fn remove(&mut self, batch: &[PendingScrobble]) {
        self.items.retain(|s| !batch.contains(s));
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Writes the queue to `path` atomically: a temp file next to it, then a rename.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp_name = path.as_os_str().to_owned();
        tmp_name.push(".tmp");
        let tmp = Path::new(&tmp_name);
        let mut file = fs::File::create(tmp)?;
        (|| {
            let mut writer = io::BufWriter::with_capacity(64 * 1024, &mut file);
            serde_json::to_writer(&mut writer, &self.items)?;
            writer.flush()?;
            drop(writer);
            file.sync_all()?;
            drop(file);
            fs::rename(tmp, path)
        })()
        .inspect_err(|_| {
            let _ = fs::remove_file(tmp);
        })
    }
}
