//! Opus in WebM (itag 251). `tone-10s.webm` is a stereo 440 Hz sine, 10 s, with its `Cues`
//! before the first `Cluster` like YouTube's (a `Cluster` per second), made with
//! `ffmpeg -f lavfi -i sine=frequency=440:sample_rate=48000:duration=10 -ac 2 -c:a libopus
//! -b:a 96k -f webm -cluster_time_limit 1000 -cues_to_front 1 tone-10s.webm`.

use std::time::Duration;

use super::{env, fixture, serve};
use crate::decoder::Decoder;

pub(super) const WEBM: &str = "audio/webm; codecs=\"opus\"";
/// The frames ffmpeg decodes from `tone-10s.webm` (`ffmpeg -i tone-10s.webm -f f32le -`), with
/// the pre-skip (312) and the end padding dropped.
const WEBM_FRAMES: i64 = 480_000;
/// One Opus frame, 20 ms at 48 kHz.
const OPUS_FRAME: i64 = 960;
/// 10 ms at 48 kHz.
const TEN_MS: i64 = 480;

/// Decode to the end, saving just the first 100 ms for comparison after a seek.
fn length_and_start(dec: &mut Decoder) -> (usize, Vec<f32>) {
    let start: Vec<_> = dec.by_ref().take(9600).collect();
    assert_eq!(start.len(), 9600);
    (start.len() + dec.by_ref().count(), start)
}

/// Decodes to the end; returns the frames (samples per channel).
fn frames(dec: &mut Decoder) -> i64 {
    let channels = dec.channels().get() as i64;
    dec.by_ref().count() as i64 / channels
}

#[test]
fn webm_first_audio_long_before_the_download_ends() {
    let env = env();
    let mut dec = super::media::first_audio(&env, "tone-10s.webm", WEBM);
    assert_eq!((dec.channels().get(), dec.sample_rate().get()), (2, 48_000));
    // Half a second plays from the first `Cluster`.
    assert_eq!(dec.by_ref().take(48_000).count(), 48_000);
}

#[test]
fn webm_tone_has_the_right_frame_count_and_pitch() {
    let server = serve(fixture("tone-10s.webm"), 1 << 20, Duration::ZERO);
    let env = env();
    let mut dec = env.decoder(&server.url, WEBM);
    assert_eq!(dec.channels().get(), 2);
    let (mut n, mut rising, mut previous) = (0i64, 0, 0.0);
    while let Some(left) = dec.next() {
        dec.next().expect("whole stereo frame");
        if previous < 0.0 && left >= 0.0 {
            rising += 1;
        }
        previous = left;
        n += 1;
    }
    // With the pre-skip left in, it's one Opus frame too many.
    assert!(
        (n - WEBM_FRAMES).abs() < OPUS_FRAME,
        "{n} frames decoded, ffmpeg gives {WEBM_FRAMES}"
    );
    let hz = rising as f64 / (n as f64 / 48_000.0);
    assert!((hz - 440.0).abs() < 2.0, "{hz} Hz");
}

#[test]
fn webm_seek_lands_on_the_target_and_back_to_the_start() {
    let server = serve(fixture("tone-10s.webm"), 1 << 20, Duration::ZERO);
    let env = env();
    let mut dec = env.decoder(&server.url, WEBM);
    let (length, start) = length_and_start(&mut dec);
    let total = length as i64 / 2;
    dec.try_seek(Duration::from_secs(5)).expect("seek");
    let left = frames(&mut dec);
    let landed = total - left;
    assert!(
        (landed - 240_000).abs() <= TEN_MS,
        "landed at frame {landed} for 5 s (240000)"
    );
    dec.try_seek(Duration::ZERO).expect("seek to the start");
    let (again, restarted) = length_and_start(&mut dec);
    assert_eq!(again, length, "a different length from the start");
    assert!(restarted == start, "the start plays differently");
}

#[test]
fn webm_seeks_twice_before_reading_and_past_the_end() {
    let server = serve(fixture("tone-10s.webm"), 1 << 20, Duration::ZERO);
    let env = env();
    let mut dec = env.decoder(&server.url, WEBM);
    let total = frames(&mut dec);
    // A drag across the seek bar: the second seek wins.
    dec.try_seek(Duration::from_secs(8)).expect("seek");
    dec.try_seek(Duration::from_secs(2)).expect("seek back");
    let landed = total - frames(&mut dec);
    assert!(
        (landed - 96_000).abs() <= TEN_MS,
        "landed at frame {landed} for 2 s (96000)"
    );
    dec.try_seek(Duration::from_secs(30))
        .expect("seek past the end");
    assert_eq!(dec.next(), None);
    // So far that its samples can't be counted: the end as well.
    dec.try_seek(Duration::from_secs(1 << 48))
        .expect("seek far past the end");
    assert_eq!(dec.next(), None);
}
