//! The player bar's visualizer: a tap on the output, and the analysis the window draws from.
//!
//! The tap is one ring per process, as there's one output: the output callback (`Bus::fill`)
//! writes the mix into it as mono, after the equalizer and the compressor and with the volume
//! taken back out, so the picture follows the sound's shape but not the slider. It writes only
//! while the visualizer is on (`set_scope`), and only stores atomics: nothing on the audio thread
//! locks or allocates. A reader may see a few samples of the next block mixed in; for a
//! picture that's harmless.
//!
//! The window reads the ring on its own clock through a `Scope`: the spectrum as bars spaced
//! by pitch with a cap above each (`spectrum`), or the latest stretch of the waveform
//! (`wave`). When the output stops (a pause), the ring stops moving: the bars and caps fall
//! to rest, and the line lies flat.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rustfft::algorithm::Radix4;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftDirection};

/// Frames the ring holds: a power of two, more than one FFT.
const RING: usize = 4096;
/// The FFT's length: about 46 ms at 44.1 kHz, about 21 Hz a bin.
const FFT: usize = 2048;
/// The lowest and highest frequencies the bands cover.
const LOW_HZ: f32 = 40.0;
const HIGH_HZ: f32 = 16_000.0;
/// The level a band shows as empty, and as full, in dB of a full-scale sine.
const FLOOR_DB: f32 = -66.0;
const CEIL_DB: f32 = -6.0;

static SAMPLES: [AtomicU32; RING] = [const { AtomicU32::new(0) }; RING];
/// Frames written since the start, wrapping; the next one goes at `WRITTEN % RING`.
static WRITTEN: AtomicUsize = AtomicUsize::new(0);
static RATE: AtomicU32 = AtomicU32::new(48_000);
static ON: AtomicBool = AtomicBool::new(false);
/// `WRITTEN` when the tap last came on: frames before it are from an earlier play, and read as
/// silence.
static ENABLED_AT: AtomicUsize = AtomicUsize::new(0);
/// The output counts as stopped once nothing new came for this long. An output callback can
/// fill a whole device buffer at once (4,096 frames, about 43 ms at 96 kHz), longer than a
/// frame of the window's clock, so a tick between two callbacks reads the latest samples again
/// rather than silence.
const STOPPED: Duration = Duration::from_millis(150);

/// Turns the tap on or off. Off, the output callback skips it.
pub fn set_scope(on: bool) {
    if on && !ON.load(Ordering::Relaxed) {
        ENABLED_AT.store(WRITTEN.load(Ordering::Acquire), Ordering::Relaxed);
    }
    ON.store(on, Ordering::Relaxed);
}

/// From the output callback: `buf` is interleaved, whole frames of `channels`, after the master
/// bus at volume `gain`.
pub(crate) fn feed(buf: &[f32], channels: usize, gain: f32, rate: u32) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    RATE.store(rate, Ordering::Relaxed);
    // Muted, there's nothing to undo the volume from: the picture rests, as the sound does.
    // Anything above it is undone, however low: the slider's 2 % is a gain of 8e-6 (its cube).
    let undo = if gain > f32::MIN_POSITIVE {
        1.0 / gain
    } else {
        0.0
    };
    let scale = undo / channels as f32;
    let mut at = WRITTEN.load(Ordering::Relaxed);
    for frame in buf.chunks_exact(channels) {
        let mono = frame.iter().sum::<f32>() * scale;
        SAMPLES[at % RING].store(mono.to_bits(), Ordering::Relaxed);
        at = at.wrapping_add(1);
    }
    WRITTEN.store(at, Ordering::Release);
}

/// Reads the ring for the window, on the window's thread. Holds its FFT and buffers, made once,
/// and the bars and caps it showed last, which move from there.
///
/// The motion is Spotifast's player bar (MIT), itself Winamp's classic analyser and scope: a
/// bar jumps up to its band at once and falls at `FALL`; above it a cap hangs for `PEAK_HOLD`,
/// then drops, gathering speed. The line is the raw samples, every `SCOPE_STEP`th, nothing
/// smoothed, so it trembles as Winamp's did.
pub struct Scope {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buf: Vec<Complex32>,
    scratch: Vec<Complex32>,
    samples: Vec<f32>,
    /// The ring's count at the last read, and when it last moved: unchanged for `STOPPED`
    /// means the output stopped.
    seen: usize,
    moved: Option<Instant>,
    levels: Vec<f32>,
    /// Each band's cap, how long it has hung there, and how fast it's falling.
    peaks: Vec<f32>,
    held: Vec<f32>,
    speed: Vec<f32>,
    points: Vec<f32>,
}

/// How fast a bar falls, in heights a second: Winamp's twelve sixteenths of a row a sixtieth
/// of a second, over fifteen rows.
const FALL: f32 = 0.75 / 15.0 * 60.0;
/// How long a cap hangs above its bar before it drops, and how fast it then falls, in heights
/// a second squared.
const PEAK_HOLD: f32 = 0.35;
const PEAK_GRAVITY: f32 = 2.4;
/// The line reads every seventh sample, as Winamp's scope did; louder than half full scale
/// reaches the bar's edge.
const SCOPE_STEP: usize = 7;
const SCOPE_GAIN: f32 = 2.0;
/// Below this a bar or a cap is at rest.
const REST: f32 = 0.01;

impl Default for Scope {
    fn default() -> Self {
        Scope::new()
    }
}

impl Scope {
    pub fn new() -> Scope {
        // Radix-4 alone, scalar: the planner would bring every SIMD algorithm into the exe
        // (about 0.8 MB) for one 2,048-point FFT 30 times a second, a few microseconds each.
        let fft: Arc<dyn Fft<f32>> = Arc::new(Radix4::new(FFT, FftDirection::Forward));
        let scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        // Hann: keeps a loud band from smearing over its quiet neighbours.
        let window = (0..FFT)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
            .collect();
        Scope {
            fft,
            window,
            buf: vec![Complex32::default(); FFT],
            scratch,
            samples: vec![0.0; FFT],
            seen: WRITTEN.load(Ordering::Relaxed),
            moved: None,
            levels: Vec::new(),
            peaks: Vec::new(),
            held: Vec::new(),
            speed: Vec::new(),
            points: Vec::new(),
        }
    }

    /// The latest `n` frames (at most `FFT`) into `samples`; false when nothing new came for
    /// `STOPPED` (the output stopped), and then they're silence. Frames from before the tap
    /// came on are silence too.
    fn read(&mut self, n: usize) -> bool {
        self.read_at(n, Instant::now())
    }

    fn read_at(&mut self, n: usize, now: Instant) -> bool {
        let n = n.min(FFT);
        let written = WRITTEN.load(Ordering::Acquire);
        if written != self.seen {
            self.seen = written;
            self.moved = Some(now);
        }
        let fresh = self
            .moved
            .is_some_and(|t| now.saturating_duration_since(t) < STOPPED);
        let out = &mut self.samples[..n];
        if !fresh {
            out.fill(0.0);
            return false;
        }
        // Only what was written since the tap came on: the rest of the ring is older.
        let since = written.wrapping_sub(ENABLED_AT.load(Ordering::Relaxed));
        let old = n.saturating_sub(since);
        out[..old].fill(0.0);
        let start = written.wrapping_sub(n);
        for (i, s) in out.iter_mut().enumerate().skip(old) {
            *s = f32::from_bits(SAMPLES[start.wrapping_add(i) % RING].load(Ordering::Relaxed));
        }
        true
    }

    /// Moves `bands` bars (at most 128) and their caps on by `elapsed` seconds toward the
    /// latest spectrum, spaced by pitch, low to high (`levels`, `peaks`). True while any bar or
    /// cap shows.
    pub fn spectrum(&mut self, bands: usize, elapsed: f32) -> bool {
        let bands = bands.min(128);
        for v in [
            &mut self.levels,
            &mut self.peaks,
            &mut self.held,
            &mut self.speed,
        ] {
            v.resize(bands, 0.0);
        }
        let mut target = [0.0f32; 128];
        let target = &mut target[..bands];
        if self.read(FFT) {
            for ((c, &s), &w) in self.buf.iter_mut().zip(&self.samples).zip(&self.window) {
                *c = Complex32::new(s * w, 0.0);
            }
            self.fft
                .process_with_scratch(&mut self.buf, &mut self.scratch);
            let rate = RATE.load(Ordering::Relaxed).max(8_000) as f32;
            bands_from(&self.buf[..FFT / 2], rate, target);
        }
        step(
            target,
            elapsed.clamp(0.0, 0.25),
            &mut self.levels,
            [&mut self.peaks, &mut self.held, &mut self.speed],
        )
    }

    /// The bars, from 0 to 1, as `spectrum` last left them.
    pub fn levels(&self) -> &[f32] {
        &self.levels
    }

    /// Where each bar's cap hangs, from 0 to 1.
    pub fn peaks(&self) -> &[f32] {
        &self.peaks
    }

    /// The latest stretch of the waveform as `points` values from -1 to 1 (`points` times
    /// `SCOPE_STEP` frames, at most `FFT`). True while sound comes out.
    pub fn wave(&mut self, points: usize) -> (&[f32], bool) {
        let points = points.min(FFT / SCOPE_STEP);
        self.points.resize(points, 0.0);
        let fresh = self.read(points * SCOPE_STEP);
        for (i, p) in self.points.iter_mut().enumerate() {
            *p = (self.samples[i * SCOPE_STEP] * SCOPE_GAIN).clamp(-1.0, 1.0);
        }
        (&self.points, fresh)
    }
}

/// One step of the bars and their caps toward `target` over `elapsed` seconds. True while any
/// shows.
fn step(
    target: &[f32],
    elapsed: f32,
    levels: &mut [f32],
    [peaks, held, speed]: [&mut Vec<f32>; 3],
) -> bool {
    let mut showing = false;
    for (i, (level, &t)) in levels.iter_mut().zip(target).enumerate() {
        *level = (*level - FALL * elapsed).max(t);
        if *level < REST {
            *level = 0.0;
        }
        if *level >= peaks[i] {
            peaks[i] = *level;
            held[i] = 0.0;
            speed[i] = 0.0;
        } else if held[i] < PEAK_HOLD {
            held[i] += elapsed;
        } else {
            speed[i] += PEAK_GRAVITY * elapsed;
            peaks[i] = (peaks[i] - speed[i] * elapsed).max(*level);
        }
        if peaks[i] < REST {
            peaks[i] = 0.0;
        }
        showing |= *level > 0.0 || peaks[i] > 0.0;
    }
    showing
}

/// Sums the FFT's `bins` (the first half) at `rate` into `out`, each band a slice of the range
/// from `LOW_HZ` to `HIGH_HZ` equal in pitch, as levels from 0 to 1.
fn bands_from(bins: &[Complex32], rate: f32, out: &mut [f32]) {
    let n = out.len();
    if n == 0 {
        return;
    }
    let hz_per_bin = rate / FFT as f32;
    let ratio = (HIGH_HZ / LOW_HZ).powf(1.0 / n as f32);
    // A full-scale sine through the Hann window peaks at FFT / 4 in its bin.
    let full = FFT as f32 / 4.0;
    let mut lo_hz = LOW_HZ;
    for level in out.iter_mut() {
        let hi_hz = lo_hz * ratio;
        let peak = if hi_hz - lo_hz < hz_per_bin {
            // Narrower than a bin (the bass): read between the two nearest at its middle, so
            // neighbouring bars don't show one bin twice.
            let at = ((lo_hz * hi_hz).sqrt() / hz_per_bin).min((bins.len() - 2) as f32);
            let (i, f) = (at as usize, at.fract());
            bins[i].norm() * (1.0 - f) + bins[i + 1].norm() * f
        } else {
            let lo = ((lo_hz / hz_per_bin) as usize).min(bins.len() - 1);
            let hi = ((hi_hz / hz_per_bin).ceil() as usize).clamp(lo + 1, bins.len());
            // The loudest bin in the band: a band of many bins isn't louder for being wide.
            bins[lo..hi].iter().map(|c| c.norm()).fold(0.0f32, f32::max)
        } / full;
        let db = 20.0 * peak.max(1e-9).log10();
        *level = ((db - FLOOR_DB) / (CEIL_DB - FLOOR_DB)).clamp(0.0, 1.0);
        lo_hz = hi_hz;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: f32, amp: f32) -> Vec<Complex32> {
        let window: Vec<f32> = (0..FFT)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
            .collect();
        let mut buf: Vec<Complex32> = (0..FFT)
            .map(|i| {
                let s = amp * (std::f32::consts::TAU * hz * i as f32 / rate).sin();
                Complex32::new(s * window[i], 0.0)
            })
            .collect();
        Radix4::new(FFT, FftDirection::Forward).process(&mut buf);
        buf
    }

    #[test]
    fn a_tone_lights_its_own_band_and_not_the_far_ones() {
        let rate = 48_000.0;
        let mut bands = [0.0; 24];
        bands_from(&sine(1_000.0, rate, 0.5)[..FFT / 2], rate, &mut bands);
        let loudest =
            bands.iter().enumerate().fold(
                (0, 0.0),
                |(bi, bv), (i, &v)| if v > bv { (i, v) } else { (bi, bv) },
            );
        // 1 kHz is log(1000/40) / log(16000/40) of the way along: band 12 of 24.
        assert!((11..=13).contains(&loudest.0), "{bands:?}");
        assert!(loudest.1 > 0.8, "{bands:?}");
        assert!(bands[0] < 0.2 && bands[23] < 0.2, "{bands:?}");
    }

    #[test]
    fn a_bar_falls_at_once_and_its_cap_hangs_then_drops() {
        let mut levels = vec![0.0];
        let (mut peaks, mut held, mut speed) = (vec![0.0], vec![0.0], vec![0.0]);
        step(
            &[1.0],
            0.0,
            &mut levels,
            [&mut peaks, &mut held, &mut speed],
        );
        assert_eq!((levels[0], peaks[0]), (1.0, 1.0));
        // A tenth of a second of silence: the bar falls at `FALL`, the cap still hangs.
        step(
            &[0.0],
            0.1,
            &mut levels,
            [&mut peaks, &mut held, &mut speed],
        );
        assert!((levels[0] - (1.0 - FALL * 0.1)).abs() < 1e-6, "{levels:?}");
        assert_eq!(peaks[0], 1.0);
        // Past the hold the cap drops, never below its bar, and both come to rest.
        let mut showing = true;
        for _ in 0..200 {
            showing = step(
                &[0.0],
                1.0 / 30.0,
                &mut levels,
                [&mut peaks, &mut held, &mut speed],
            );
            assert!(peaks[0] >= levels[0]);
        }
        assert!(!showing && peaks[0] == 0.0);
    }

    #[test]
    fn the_bass_bars_dont_repeat_a_bin() {
        let rate = 48_000.0;
        let mut bands = [0.0; 75];
        bands_from(&sine(60.0, rate, 0.5)[..FFT / 2], rate, &mut bands);
        assert!(
            bands[..10].windows(2).all(|w| w[0] != w[1]),
            "{:?}",
            &bands[..10]
        );
    }

    #[test]
    fn a_low_volume_is_taken_back_out() {
        // 2 % on the slider: a gain of 0.02 cubed. The tap sees the sound as at full volume.
        let gain = 0.02f32.powi(3);
        set_scope(true);
        let mut scope = Scope::new();
        let frames: Vec<f32> = (0..FFT)
            .flat_map(|i| {
                let s = 0.5 * (std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0).sin();
                [s * gain, s * gain]
            })
            .collect();
        feed(&frames, 2, gain, 48_000);
        assert!(scope.read(FFT));
        let peak = scope.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.01, "{peak}");
    }

    #[test]
    fn a_tick_between_two_callbacks_reads_the_latest_sound_again() {
        set_scope(true);
        let mut scope = Scope::new();
        let t0 = Instant::now();
        feed(&[0.25; 2 * FFT], 2, 1.0, 48_000);
        assert!(scope.read_at(FFT, t0));
        // No callback since: within `STOPPED` the same samples, not silence.
        assert!(scope.read_at(FFT, t0 + Duration::from_millis(40)));
        assert!(scope.samples.iter().all(|&s| s == 0.25));
        // Nothing for longer: the output stopped.
        assert!(!scope.read_at(FFT, t0 + STOPPED + Duration::from_millis(1)));
        assert!(scope.samples.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn frames_from_before_the_tap_came_on_are_silence() {
        set_scope(true);
        feed(&[0.5; 2 * FFT], 2, 1.0, 48_000);
        set_scope(false);
        set_scope(true);
        let mut scope = Scope::new();
        // One short callback since it came back on: the rest of the window is the old play's.
        feed(&[0.25; 2 * 64], 2, 1.0, 48_000);
        assert!(scope.read_at(FFT, Instant::now()));
        assert!(scope.samples[..FFT - 64].iter().all(|&s| s == 0.0));
        assert!(scope.samples[FFT - 64..].iter().all(|&s| s == 0.25));
    }

    #[test]
    fn silence_shows_nothing() {
        let mut bands = [1.0; 16];
        bands_from(&vec![Complex32::default(); FFT / 2], 44_100.0, &mut bands);
        assert!(bands.iter().all(|&b| b == 0.0));
    }
}
