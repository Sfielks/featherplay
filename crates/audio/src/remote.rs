//! The mix for a speaker on the network ("Play on speakers"): instead of a device, the
//! engine's output is a thread that runs the master bus in real time and hands the result,
//! 16-bit stereo PCM at 44.1 kHz, to whoever listens (the speakers crate's HTTP stream).
//! Everything before the bus applies as on a device: the equalizer, the compressor, the
//! volume, crossfades, Skip silence, and the controller's seeks and SponsorBlock skips.
//!
//! The pace is the clock's, as a device's would be, but only while someone listens: with no
//! listener the mix stands still, so the music waits for the speaker to connect. A listener
//! that reads slower than real time holds the mix back instead of losing samples (the
//! channel is bounded), and the time it fell behind is not made up in a burst afterwards.
//! While the output is stopped (`STOP_AFTER` into a pause) the thread sleeps and sends
//! nothing, waking only to play again: the controller pauses the speaker meanwhile, and sets
//! the stream again on the play if the speaker dropped its connection.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use featherplay_core::sync::LockExt;
use tokio::sync::mpsc;

use crate::dsp::Bus;
use crate::mix::MixerSource;

/// The stream's sample rate: CD audio's, the one every renderer takes.
pub const REMOTE_RATE: u32 = 44_100;
/// The stream's channels: stereo.
pub const REMOTE_CHANNELS: u16 = 2;

/// How long one step of the pump is; also the size of each chunk a listener gets.
const STEP: Duration = Duration::from_millis(40);
/// Frames in one step.
const STEP_FRAMES: usize = (REMOTE_RATE as usize) * 40 / 1000;
/// Chunks waiting for a listener at most: two seconds.
const QUEUED: usize = 50;
/// Frames owed at most while the listener lags; the rest of the lag is dropped from the
/// clock, not sent in a burst.
const MAX_OWED: f64 = (REMOTE_RATE / 4) as f64;

/// Where the mix goes while playing on a speaker. Cloning it shares it.
#[derive(Clone, Default)]
pub struct RemoteOut {
    listener: Arc<Mutex<Option<mpsc::Sender<Bytes>>>>,
}

impl std::fmt::Debug for RemoteOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RemoteOut")
    }
}

impl RemoteOut {
    pub fn new() -> RemoteOut {
        RemoteOut::default()
    }

    /// A new listener: chunks of interleaved 16-bit little-endian stereo samples at
    /// `REMOTE_RATE`. It replaces the one before, whose channel closes.
    pub fn listen(&self) -> mpsc::Receiver<Bytes> {
        let (tx, rx) = mpsc::channel(QUEUED);
        *self.listener.lock_or_recover() = Some(tx);
        rx
    }

    /// Someone listens: the speaker holds the stream's connection.
    pub fn listening(&self) -> bool {
        self.sender().is_some()
    }

    /// The listener, while its receiver is still there.
    fn sender(&self) -> Option<mpsc::Sender<Bytes>> {
        let mut l = self.listener.lock_or_recover();
        if l.as_ref().is_some_and(mpsc::Sender::is_closed) {
            *l = None;
        }
        l.clone()
    }
}

/// The thread that pulls the mix for a `RemoteOut`; stops when dropped.
pub(crate) struct Pump {
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Pump {
    /// Pulls `source` through `bus` (stereo at `REMOTE_RATE`) for `out`'s listener.
    pub fn start(out: RemoteOut, mut source: MixerSource, mut bus: Bus) -> Pump {
        let playing = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (playing.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("featherplay-remote".into())
            .spawn(move || {
                let mut samples = vec![0i16; 2 * STEP_FRAMES];
                let mut last = Instant::now();
                let mut owed = 0.0;
                while !s.load(Ordering::Relaxed) {
                    if !p.load(Ordering::Relaxed) {
                        // Stopped: no wakeups until `set_playing(true)` or the drop unparks
                        // it (a spurious wake loops back here), and no lag owed for the pause.
                        std::thread::park();
                        last = Instant::now();
                        owed = 0.0;
                        continue;
                    }
                    let now = Instant::now();
                    match out.sender() {
                        None => owed = 0.0,
                        Some(tx) => {
                            owed = (owed + (now - last).as_secs_f64() * f64::from(REMOTE_RATE))
                                .min(MAX_OWED);
                            while owed >= 1.0 && tx.capacity() > 0 {
                                let n = (owed as usize).min(STEP_FRAMES);
                                let block = &mut samples[..2 * n];
                                bus.fill(|b| source.fill(b), block);
                                if tx.try_send(le_bytes(block)).is_err() {
                                    break;
                                }
                                owed -= n as f64;
                            }
                        }
                    }
                    last = now;
                    std::thread::sleep(STEP);
                }
            })
            .ok();
        Pump {
            playing,
            stop,
            thread,
        }
    }

    pub fn set_playing(&self, on: bool) {
        self.playing.store(on, Ordering::Relaxed);
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }
}

impl Drop for Pump {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
        // As a device's stream: once dropped, nothing reads the mix any more.
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Samples as little-endian bytes, the order a WAV file keeps them in.
fn le_bytes(samples: &[i16]) -> Bytes {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Bytes::from(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_listener_replaces_the_old_one() {
        let out = RemoteOut::new();
        let mut first = out.listen();
        let _second = out.listen();
        assert!(first.try_recv().is_err());
        assert!(first.is_closed(), "the first listener's channel closed");
        assert!(out.sender().is_some());
    }

    #[test]
    fn a_dropped_listener_is_forgotten() {
        let out = RemoteOut::new();
        drop(out.listen());
        assert!(out.sender().is_none());
    }

    #[test]
    fn samples_go_out_little_endian() {
        assert_eq!(&le_bytes(&[1, -2])[..], &[1, 0, 0xfe, 0xff]);
    }
}
