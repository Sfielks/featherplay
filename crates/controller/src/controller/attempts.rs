//! A connection the person can take away: Last.fm, ListenBrainz, the local API's token.
//!
//! Its work goes on after they've moved on, so each attempt has a number, and an answer
//! counts only while no newer attempt or `end` has come. What's done to its secrets runs one
//! after the other in the order it was asked for. A write that has begun can't be called
//! back, so the removal that follows it runs after it and wins.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::keyring::KeyringWork;

#[derive(Clone, Default)]
pub(super) struct Attempts(Arc<Inner>);

#[derive(Default)]
struct Inner {
    /// Counts attempts and ends.
    newest: AtomicU64,
    /// Counts the ends alone.
    ends: AtomicU64,
    secrets: KeyringWork,
}

/// One try at the connection, or one look at it.
#[derive(Clone)]
pub(super) struct Attempt {
    of: Attempts,
    number: u64,
    ends: u64,
}

impl Attempts {
    /// Replaces the attempt under way, if any.
    pub fn begin(&self) -> Attempt {
        self.0.newest.fetch_add(1, Ordering::SeqCst);
        self.look()
    }

    /// The person took the connection away. What it left in the store is for the caller to
    /// remove (`run`).
    pub fn end(&self) {
        self.0.ends.fetch_add(1, Ordering::SeqCst);
        self.0.newest.fetch_add(1, Ordering::SeqCst);
    }

    /// For an answer that must not outlive what comes after it, and replaces nothing.
    pub fn look(&self) -> Attempt {
        Attempt {
            of: self.clone(),
            number: self.0.newest.load(Ordering::SeqCst),
            ends: self.0.ends.load(Ordering::SeqCst),
        }
    }

    /// Runs `job`, which may block, off this thread and after every job given before it.
    pub fn run(&self, job: impl FnOnce() + Send + 'static) {
        self.0.secrets.run(job);
    }

    /// Ready once every job given before this call has run.
    pub fn done(&self) -> impl Future<Output = ()> + use<> {
        self.0.secrets.done()
    }
}

impl Attempt {
    /// Nothing has come after it.
    pub fn is_current(&self) -> bool {
        self.number == self.of.0.newest.load(Ordering::SeqCst)
    }

    /// The person hasn't taken the connection away since. What an attempt had already stored
    /// when another replaced it still counts, until the other one succeeds.
    pub fn stands(&self) -> bool {
        self.ends == self.of.0.ends.load(Ordering::SeqCst)
    }

    /// `Attempts::run` for a write, left out when the attempt isn't the current one by
    /// the time its turn comes.
    pub fn store(&self, write: impl FnOnce() + Send + 'static) {
        let me = self.clone();
        self.of.run(move || {
            if me.is_current() {
                write();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// A store that hangs keeps its own jobs waiting, in order, and no other work.
    #[test]
    fn waiting_jobs_take_no_threads() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(2)
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async {
            let attempts = Attempts::default();
            let (unlock, locked) = std::sync::mpsc::channel::<()>();
            attempts.run(move || {
                let _ = locked.recv();
                panic!("a job that fails holds up none after it");
            });
            let (tx, rx) = std::sync::mpsc::channel();
            for i in 0..5 {
                let tx = tx.clone();
                attempts.run(move || tx.send(i).unwrap());
            }
            drop(tx);
            let other = crate::task::blocking(|| ());
            let other = tokio::time::timeout(Duration::from_secs(2), other).await;
            drop(unlock);
            assert!(other.is_ok(), "the waiting jobs took every thread");
            let ran = crate::task::blocking(move || rx.iter().collect::<Vec<_>>());
            assert_eq!(ran.await.unwrap(), [0, 1, 2, 3, 4]);
        });
    }
}
