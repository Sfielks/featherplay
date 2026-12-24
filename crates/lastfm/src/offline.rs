//! Scrobbles that failed to send, kept as JSON (the controller's file) and retried later.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::client::MAX_BATCH;

/// Last.fm rejects scrobbles with timestamps older than this.
const MAX_AGE_S: i64 = 14 * 86_400;

/// The most scrobbles a queue keeps; past it the oldest go. Two months of all-day listening,
/// a few MB of JSON.
pub const MAX_QUEUED: usize = 20_000;

/// One scrobble waiting to be sent. `timestamp` is the UTC Unix time the track started.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    /// The service's name for the account that heard it; `None` while it isn't known, and in
    /// queues saved before it existed. On each scrobble, since an older version reads the
    /// file as a list of nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl PendingScrobble {
    /// The same listen, whether or not its account's name was known yet.
    fn same(&self, other: &Self) -> bool {
        self.listen() == other.listen()
    }

    fn listen(&self) -> (i64, &str, &str, Option<&str>) {
        let video = self.video_id.as_deref();
        (self.timestamp, &self.track, &self.artist, video)
    }

    /// Whether it may go out for `account`, the one connected now (`None`: its name isn't
    /// known). Without a name it's nobody's when it was heard before `since`.
    pub fn is_for(&self, account: Option<&str>, since: Option<i64>) -> bool {
        match (self.account.as_deref(), account) {
            (None, _) => since.is_none_or(|t| self.timestamp >= t),
            (Some(theirs), Some(account)) => theirs == account,
            (Some(_), None) => true,
        }
    }
}

/// An offline scrobble queue, stored as JSON: Last.fm's at `{config}/scrobble-queue.json`,
/// ListenBrainz's at `{config}/listenbrainz-queue.json`. Both keep at most `MAX_QUEUED`;
/// only Last.fm's drops what is older than Last.fm takes (`take_batch`), since ListenBrainz
/// takes listens of any age (`take_batch_any_age`).
#[derive(Debug, Default, Serialize)]
#[serde(transparent)]
pub struct OfflineQueue {
    items: Vec<PendingScrobble>,
}

impl OfflineQueue {
    /// The queue in a file's bytes, and how many of its entries couldn't be read, which are
    /// left out. An error, when the file isn't a list at all, says where without its contents.
    pub fn from_json(bytes: &[u8]) -> Result<(Self, usize), serde_json::Error> {
        let (items, skipped) = match serde_json::from_slice::<Vec<PendingScrobble>>(bytes) {
            Ok(items) => (items, 0),
            // One bad entry fails the whole list: each on its own then.
            Err(_) => {
                let entries: Vec<serde_json::Value> = serde_json::from_slice(bytes)?;
                let all = entries.len();
                let items: Vec<_> = entries
                    .into_iter()
                    .filter_map(|e| serde_json::from_value(e).ok())
                    .collect();
                let skipped = all - items.len();
                (items, skipped)
            }
        };
        let mut queue = Self { items };
        queue.cap();
        Ok((queue, skipped))
    }

    /// Queues `other`'s scrobbles last, but for those already here, which take the account's
    /// name from it when they have none.
    pub fn append(&mut self, other: OfflineQueue) {
        let here: HashMap<_, _> = (0..)
            .zip(&self.items)
            .map(|(i, s): (usize, _)| (s.listen(), i))
            .collect();
        let places: Vec<_> = other
            .items
            .iter()
            .map(|s| here.get(&s.listen()).copied())
            .collect();
        for (s, place) in other.items.into_iter().zip(places) {
            match place {
                Some(i) if self.items[i].account.is_none() => self.items[i].account = s.account,
                Some(i) if s.account.is_none() || s.account == self.items[i].account => {}
                _ => self.items.push(s),
            }
        }
        self.cap();
    }

    /// The queue as `account`'s, connected now: what isn't for it goes (`is_for`), and what
    /// has no name gets its own. Whether that changed anything.
    pub fn claim(&mut self, account: Option<&str>, since: Option<i64>) -> bool {
        let before = self.items.len();
        self.items.retain(|s| s.is_for(account, since));
        let mut changed = self.items.len() != before;
        if let Some(account) = account {
            for s in self.items.iter_mut().filter(|s| s.account.is_none()) {
                s.account = Some(account.to_string());
                changed = true;
            }
        }
        changed
    }

    /// Some of it is a named account's.
    pub fn named(&self) -> bool {
        self.items.iter().any(|s| s.account.is_some())
    }

    fn cap(&mut self) {
        let over = self.items.len().saturating_sub(MAX_QUEUED);
        if over > 0 {
            self.items.drain(..over);
            self.items.shrink_to_fit();
        }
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
        self.items.retain(|s| !batch.iter().any(|b| b.same(s)));
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
