// featherplay patch: corked playback needs no timing requests. The stream driver
// still watches for disconnects. Capture keeps its original polling schedule.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub(crate) const LATENCY_MAX_INTERVAL: Duration = Duration::from_millis(100);

#[derive(PartialEq)]
enum Poll {
    Paused,
    Waiting,
    Ready,
}

pub(crate) struct LatencyHandle {
    poll: Mutex<Poll>,
    wake: Condvar,
    cancelled: AtomicBool,
}

impl LatencyHandle {
    pub(crate) fn new(paused: bool) -> Arc<Self> {
        Arc::new(Self {
            poll: Mutex::new(if paused { Poll::Paused } else { Poll::Ready }),
            wake: Condvar::new(),
            cancelled: AtomicBool::new(false),
        })
    }

    pub(crate) fn set_paused(&self, paused: bool) {
        *self.poll.lock().unwrap_or_else(|e| e.into_inner()) =
            if paused { Poll::Paused } else { Poll::Ready };
        self.wake.notify_one();
    }

    pub(crate) fn notify(&self) {
        let mut poll = self.poll.lock().unwrap_or_else(|e| e.into_inner());
        // A final callback arriving after cork must not wake the poller.
        if *poll == Poll::Waiting {
            *poll = Poll::Ready;
            self.wake.notify_one();
        }
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.set_paused(false);
    }

    pub(crate) fn wait_for_poll(&self) -> bool {
        let mut poll = self.poll.lock().unwrap_or_else(|e| e.into_inner());
        if *poll == Poll::Waiting {
            (poll, _) = self
                .wake
                .wait_timeout_while(poll, LATENCY_MAX_INTERVAL, |p| *p == Poll::Waiting)
                .unwrap_or_else(|e| e.into_inner());
        }
        poll = self
            .wake
            .wait_while(poll, |p| *p == Poll::Paused)
            .unwrap_or_else(|e| e.into_inner());
        *poll = Poll::Waiting;
        !self.cancelled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, RecvTimeoutError};

    #[test]
    fn paused_playback_ignores_callbacks_until_resume_or_drop() {
        let handle = LatencyHandle::new(true);
        let poller = handle.clone();
        let (tx, rx) = channel();
        let worker = std::thread::spawn(move || {
            while poller.wait_for_poll() {
                poller.set_paused(true);
                tx.send(()).unwrap();
            }
        });
        for _ in 0..2 {
            handle.notify();
            assert_eq!(
                rx.recv_timeout(LATENCY_MAX_INTERVAL * 2),
                Err(RecvTimeoutError::Timeout)
            );
            handle.set_paused(false);
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        handle.cancel();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(RecvTimeoutError::Disconnected)
        );
        worker.join().unwrap();
    }
}
