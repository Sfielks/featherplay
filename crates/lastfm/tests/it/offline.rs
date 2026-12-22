use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use featherplay_lastfm::{OfflineQueue, PendingScrobble};

const DAY: i64 = 86_400;

/// A folder of this test's own under `FEATHERPLAY_HOME`, or `CARGO_TARGET_TMPDIR` when unset
/// (so never on C: or in a real profile), removed on drop.
struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::var_os("FEATHERPLAY_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")));
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("test-lastfm-offline-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pending(i: i64, timestamp: i64) -> PendingScrobble {
    PendingScrobble {
        artist: format!("Artist {i}"),
        track: format!("Track {i}"),
        album: None,
        timestamp,
        duration_s: Some(200),
        video_id: None,
    }
}

#[test]
fn offline_drops_old_and_batches_50() {
    let dir = TestDir::new();
    let now = 1_800_000_000;
    let mut queue = OfflineQueue::default();
    for i in 0..120 {
        // Every 12th item is 15 days old: 10 in total.
        let age = if i % 12 == 0 { 15 * DAY } else { DAY };
        queue.push(pending(i, now - age));
    }

    // Round-trip through disk so the batches come from a loaded queue.
    let path = dir.0.join("scrobble-queue.json");
    queue.save(&path).unwrap();
    let mut queue = OfflineQueue::load(&path);
    std::fs::remove_dir_all(&dir.0).unwrap();
    assert_eq!(queue.len(), 120);

    // A damaged saved timestamp must expire without overflowing the age check.
    queue.push(pending(120, i64::MIN));
    let peeked = queue.peek_batch(now);
    queue.push(pending(121, i64::MIN));
    let first = queue.take_batch(now);
    assert_eq!(first, peeked);
    assert_eq!(first.len(), 50);

    let mut returned = first;
    loop {
        let batch = queue.take_batch(now);
        if batch.is_empty() {
            break;
        }
        assert!(batch.len() <= 50);
        returned.extend(batch);
    }
    assert_eq!(returned.len(), 110);
    assert!(returned.iter().all(|s| now - s.timestamp < 14 * DAY));
    assert!(queue.is_empty());
}

#[test]
fn listenbrainz_batches_keep_old_listens_and_the_queue_is_capped() {
    let now = 1_800_000_000;
    let mut queue = OfflineQueue::default();
    queue.push(pending(0, now - 90 * DAY));
    assert_eq!(
        queue.take_batch_any_age().len(),
        1,
        "a 90-day-old listen is kept"
    );

    for i in 0..featherplay_lastfm::MAX_QUEUED as i64 + 5 {
        queue.push(pending(i, now));
    }
    assert_eq!(queue.len(), featherplay_lastfm::MAX_QUEUED);
    assert_eq!(
        queue.take_batch_any_age()[0],
        pending(5, now),
        "the oldest went"
    );
}
