//! The player bar's visualizer: a tap on the output, and the analysis the window draws from.
//!
//! The tap is one ring per process, as there's one output: the output callback (`Bus::fill`)
//! writes the mix into it as mono, after the equalizer and the compressor and with the volume
//! taken back out, so the picture follows the sound's shape but not the slider. It writes only
//! while the visualizer is on (`set_scope`), and only stores atomics: nothing on the audio thread
//! locks or allocates. A reader may see a few samples of the next block mixed in; for a
//! picture that's harmless.
//!
//! The window reads the ring on its own clock through a `Scope`: the spectrum as bands
//! spaced by pitch (`spectrum`), or the latest stretch of the waveform (`wave`). When the
//! output stops (a pause), the ring stops moving and both ease back to rest.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

/// Frames the ring holds: a power of two, more than one FFT.
const RING: usize = 4096;
/// The FFT's length: about 46 ms at 44.1 kHz, about 21 Hz a bin.
const FFT: usize = 2048;
/// The waveform's stretch: about 23 ms at 44.1 kHz, a period of anything above 43 Hz.
const WAVE: usize = 1024;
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

/// Turns the tap on or off. Off, the output callback skips it.
pub fn set_scope(on: bool) {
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
    let undo = if gain > 1e-4 { 1.0 / gain } else { 0.0 };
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
/// and what it showed last, which it eases from.
pub struct Scope {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buf: Vec<Complex32>,
    scratch: Vec<Complex32>,
    samples: Vec<f32>,
    /// The ring's count at the last read: unchanged means the output stopped.
    seen: usize,
    levels: Vec<f32>,
    points: Vec<f32>,
}

impl Default for Scope {
    fn default() -> Self {
        Scope::new()
    }
}

impl Scope {
    pub fn new() -> Scope {
        let fft = FftPlanner::new().plan_fft_forward(FFT);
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
            levels: Vec::new(),
            points: Vec::new(),
        }
    }

    /// The latest `samples.len()` frames into `samples`; false when nothing new came since the
    /// last read (the output stopped), and then they're silence.
    fn read(&mut self, n: usize) -> bool {
        let written = WRITTEN.load(Ordering::Acquire);
        let fresh = written != self.seen;
        self.seen = written;
        let out = &mut self.samples[..n];
        if !fresh {
            out.fill(0.0);
            return false;
        }
        let start = written.wrapping_sub(n);
        for (i, s) in out.iter_mut().enumerate() {
            *s = f32::from_bits(SAMPLES[start.wrapping_add(i) % RING].load(Ordering::Relaxed));
        }
        true
    }

    /// The spectrum as `bands` levels from 0 to 1, low to high, spaced by pitch; they rise at
    /// once and fall back gently. True while any shows above rest.
    pub fn spectrum(&mut self, bands: usize) -> (&[f32], bool) {
        self.levels.resize(bands, 0.0);
        let fresh = self.read(FFT);
        let mut target = [0.0f32; 128];
        let target = &mut target[..bands.min(128)];
        if fresh {
            for ((c, &s), &w) in self.buf.iter_mut().zip(&self.samples).zip(&self.window) {
                *c = Complex32::new(s * w, 0.0);
            }
            self.fft
                .process_with_scratch(&mut self.buf, &mut self.scratch);
            let rate = RATE.load(Ordering::Relaxed).max(8_000) as f32;
            bands_from(&self.buf[..FFT / 2], rate, target);
        }
        let mut moving = false;
        for (l, &t) in self.levels.iter_mut().zip(target.iter()) {
            *l = if t > *l {
                *l + (t - *l) * 0.7
            } else {
                (*l * 0.86 - 0.006).max(t)
            };
            moving |= *l > 0.002;
        }
        (&self.levels, moving)
    }

    /// The latest stretch of the waveform as `points` values from -1 to 1. True while any
    /// shows away from the middle.
    pub fn wave(&mut self, points: usize) -> (&[f32], bool) {
        self.points.resize(points, 0.0);
        self.read(WAVE);
        let per = (WAVE / points.max(1)).max(1);
        let mut moving = false;
        for (i, p) in self.points.iter_mut().enumerate() {
            let chunk = &self.samples[(i * per).min(WAVE)..((i + 1) * per).min(WAVE)];
            // The chunk's sample farthest from zero, so a peak isn't averaged away.
            let peak = chunk
                .iter()
                .copied()
                .fold(0.0f32, |a, s| if s.abs() > a.abs() { s } else { a });
            let target = peak.clamp(-1.0, 1.0);
            *p += (target - *p) * 0.6;
            moving |= p.abs() > 0.002;
        }
        (&self.points, moving)
    }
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
        let lo = ((lo_hz / hz_per_bin) as usize).min(bins.len() - 1);
        let hi = ((hi_hz / hz_per_bin).ceil() as usize).clamp(lo + 1, bins.len());
        // The loudest bin in the band: a band of many bins isn't louder for being wide.
        let peak = bins[lo..hi].iter().map(|c| c.norm()).fold(0.0f32, f32::max) / full;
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
        FftPlanner::new().plan_fft_forward(FFT).process(&mut buf);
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
    fn silence_shows_nothing() {
        let mut bands = [1.0; 16];
        bands_from(&vec![Complex32::default(); FFT / 2], 44_100.0, &mut bands);
        assert!(bands.iter().all(|&b| b == 0.0));
    }
}
