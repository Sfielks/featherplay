//! Check 4: at most 12 view commits in 10 seconds of playback with the song
//! in the bar, over the window, and with synced lyrics.
use featherplay_store::ReduceMotion;
use rune::tooling::HeadlessScopeGuard;

use super::{STEP, counting_window, set_song_ms, start_playing};
use crate::Page;

const PLAYBACK_FRAMES: usize = 600;
const START_MS: u64 = 22_050;
const COMMIT_LIMIT: u64 = 12;

#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn run_playback_10s(start_page: &str, expected_page: Page, label: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::super::start(start_page, true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    state.settings.lyrics_word_timed = true;
    // Pause the frozen snapshot so the initial window settles (the playing wave
    // in Up next animates at 30 Hz whenever `playing` is true).
    if let Some(p) = state.player.as_mut() {
        p.playing = false;
    }
    let mut rt = counting_window(state, (1280., 800.), true, 1.);
    assert_eq!(rt.state.page, expected_page);

    let started = start_playing(&mut rt, START_MS);
    let commits_before = rt.stats.commits;
    let rebuilds_before = rt.stats.rebuilds;
    let paints_before = rt.paint_count();
    let pos_before = rt.state.position_ms;

    let mut last_commit = commits_before;
    let mut commit_frames = Vec::new();
    for frame in 1..=PLAYBACK_FRAMES {
        let target_ms = START_MS + ((frame as f64) * 1000. / 60.).round() as u64;
        set_song_ms(&mut rt, started, target_ms);
        rt.frame(STEP);
        assert!(rt.panic_report().is_none() && !rt.state.quit);
        if rt.stats.commits > last_commit {
            let delta = rt.stats.commits - last_commit;
            last_commit = rt.stats.commits;
            commit_frames.push((frame, rt.state.position_ms, delta));
        }
    }

    let commits = rt.stats.commits - commits_before;
    let rebuilds = rt.stats.rebuilds - rebuilds_before;
    let paints = rt.paint_count() - paints_before;
    let advanced_ms = rt.state.position_ms.saturating_sub(pos_before);
    eprintln!(
        "playback {label}: commits={commits}/{COMMIT_LIMIT}, rebuilds={rebuilds}, paints={paints}, advanced_ms={advanced_ms}, at={commit_frames:?}"
    );

    assert!(
        advanced_ms >= 9_500,
        "{label}: playback only advanced {advanced_ms} ms"
    );
    assert!(
        commits >= 9,
        "{label}: expected the 1 s clock to commit at least 9 times, got {commits}"
    );
    assert!(
        commits <= COMMIT_LIMIT,
        "{label}: {commits} view commits in 10 s, limit {COMMIT_LIMIT} (rebuilds={rebuilds}, paints={paints})"
    );
}

#[test]
fn song_in_the_bar_commits_at_most_12_times_in_10_seconds() {
    run_playback_10s("still-home", Page::Home, "song_in_bar");
}

#[test]
fn song_over_the_window_commits_at_most_12_times_in_10_seconds() {
    run_playback_10s("still-now-playing", Page::NowPlaying, "song_over_window");
}

#[test]
fn synced_lyrics_commits_at_most_12_times_in_10_seconds() {
    run_playback_10s("still-lyrics", Page::Lyrics, "synced_lyrics");
}
