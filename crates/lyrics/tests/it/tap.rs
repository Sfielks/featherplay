//! Lyrics synced by tapping (`tap::fit`) on a real drift: "Aurora Vip", whose LRCLIB record
//! carries the original's timing (about 4.6 % faster, 2 s early at the first line and 10 s
//! at the last), and its own timing, both with placeholder words.

use std::time::Duration;

use featherplay_lyrics::lrc;
use featherplay_lyrics::tap::{
    MAX_SPEED, MIN_SPEED, NEAR_SPEEDS, SPAN_FOR_SPEED, Tap, Timing, fit,
};
use proptest::prelude::*;

const GET_AURORA_VIP: &str = include_str!("../fixtures/lrclib_get_aurora_vip.json");
const AURORA_VIP_OWN_TIMING: &str = include_str!("../fixtures/aurora_vip_own_timing.lrc");

/// The sung lines' starts (stamped blank lines left out).
fn starts(text: &str) -> Vec<Duration> {
    lrc::parse(text)
        .expect("synced lines")
        .into_iter()
        .filter(|l| !l.text.trim().is_empty())
        .map(|l| l.start)
        .collect()
}

#[test]
fn two_taps_on_the_vip_fit_its_drift_over_the_whole_song() {
    let record: serde_json::Value = serde_json::from_str(GET_AURORA_VIP).expect("json");
    let copied = starts(record["syncedLyrics"].as_str().expect("synced"));
    let own = starts(AURORA_VIP_OWN_TIMING);
    assert_eq!(copied.len(), own.len());
    // The two reference lines the desync notes name: the first (静かな世界で, 0:12.48 in the
    // record, sung at 0:14.43) and 全て忘れそう (3:01.05, sung at 3:11.42), each tapped as
    // it's heard. Lines 1 and 22.
    let taps = [
        Tap {
            lyric: copied[0],
            song: own[0],
        },
        Tap {
            lyric: copied[21],
            song: own[21],
        },
    ];
    let t = fit(&taps, 1.0).expect("a fit");
    assert!((1.04..1.06).contains(&t.speed), "{t:?}");
    let off: Vec<f64> = copied
        .iter()
        .zip(&own)
        .map(|(c, o)| (t.to_song(*c).as_secs_f64() - o.as_secs_f64()).abs())
        .collect();
    let mean = off.iter().sum::<f64>() / off.len() as f64;
    let within = off.iter().filter(|o| **o <= 0.5).count();
    // The VIP's own timing is one source's (NetEase), a line or two a second off its
    // neighbours' pace; the fit is within half a second over the song, on most lines.
    assert!(mean <= 0.5, "{mean:.2} s off on average: {off:.2?}");
    assert!(
        within * 4 >= off.len() * 3,
        "{within} of {} lines within 0.5 s: {off:.2?}",
        off.len()
    );
    // Untapped, the same lines were up to 10 s early; one tap leaves the drift.
    let one = fit(&taps[..1], 1.0).expect("a fit");
    let worst = copied
        .iter()
        .zip(&own)
        .map(|(c, o)| (one.to_song(*c).as_secs_f64() - o.as_secs_f64()).abs())
        .fold(0.0, f64::max);
    assert!(worst > 5.0, "one tap can't fix a drift: {worst:.2} s");
}

proptest! {
    /// Any taps give a timing within bounds, and never panic.
    #[test]
    fn any_taps_fit_within_bounds(
        taps in prop::collection::vec((0_u64..600_000, 0_u64..600_000), 1..12),
        speed in 0.5_f64..2.0,
    ) {
        let taps: Vec<Tap> = taps
            .into_iter()
            .map(|(l, s)| Tap { lyric: Duration::from_millis(l), song: Duration::from_millis(s) })
            .collect();
        let t = fit(&taps, speed).expect("a fit");
        prop_assert!((MIN_SPEED..=MAX_SPEED).contains(&t.speed));
    }

    /// Taps on lyrics played at a speed within bounds and an offset give that timing back,
    /// to within a millisecond's rounding at each tap.
    #[test]
    fn exact_taps_give_their_timing_back(
        speed in NEAR_SPEEDS,
        offset_ms in -20_000_i64..20_000,
        lyrics in prop::collection::vec(30_000_u64..300_000, 2..8),
    ) {
        let truth = Timing { speed, offset_ms };
        let mut lyrics = lyrics;
        lyrics.sort_unstable();
        let span = lyrics[lyrics.len() - 1] - lyrics[0];
        prop_assume!(span >= SPAN_FOR_SPEED.as_millis() as u64);
        let taps: Vec<Tap> = lyrics
            .iter()
            .map(|l| {
                let lyric = Duration::from_millis(*l);
                Tap { lyric, song: truth.to_song(lyric) }
            })
            .collect();
        let t = fit(&taps, 1.0).expect("a fit");
        for tap in &taps {
            let off = t.to_song(tap.lyric).as_millis() as i64 - tap.song.as_millis() as i64;
            prop_assert!(off.abs() <= 2, "{off} ms off: {t:?} vs {truth:?}");
        }
    }
}
