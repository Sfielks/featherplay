//! Check 1: at rest on every main view and with the song over the library,
//! dark and light, playing nothing and paused, nothing wakes, commits or paints.
use rune::{Runtime, tooling::HeadlessScopeGuard};

use super::super::switches;
use super::{STEP, counting_window, settle};
use crate::{Page, State};

const IDLE_FRAMES: usize = 60;

#[derive(Default)]
struct IdleReport {
    views_checked: usize,
    max_wakes: usize,
    max_commits: u64,
    max_paints: u64,
    max_paint_misses: u64,
    max_active_frames: usize,
}

fn check_at_rest(rt: &mut Runtime<State>, label: &str, report: &mut IdleReport) {
    settle(rt);
    assert!(
        !rt.instances().is_empty(),
        "{label}: expected drawn instances before checking rest"
    );
    assert!(
        rt.stats.commits > 0,
        "{label}: expected at least one commit"
    );
    assert!(rt.paint_count() > 0, "{label}: expected at least one paint");

    let commits_before = rt.stats.commits;
    let paints_before = rt.paint_count();
    let position_before = rt.state.position_ms;
    let mut wakes = 0;
    let mut active_frames = 0;
    let mut paint_misses = 0u64;

    for frame in 1..=IDLE_FRAMES {
        if rt.frame(STEP) {
            active_frames += 1;
        }
        if rt.wake_deadline().is_some() {
            wakes += 1;
        }
        paint_misses += u64::from(rt.frame_cache_counts().paint_misses);
        assert!(
            rt.panic_report().is_none() && !rt.state.quit,
            "{label}: panic or quit on idle frame {frame}"
        );
    }

    let commits = rt.stats.commits - commits_before;
    let paints = rt.paint_count() - paints_before;
    report.views_checked += 1;
    report.max_wakes = report.max_wakes.max(wakes);
    report.max_commits = report.max_commits.max(commits);
    report.max_paints = report.max_paints.max(paints);
    report.max_paint_misses = report.max_paint_misses.max(paint_misses);
    report.max_active_frames = report.max_active_frames.max(active_frames);

    assert_eq!(
        (active_frames, wakes, commits, paints, paint_misses),
        (0, 0, 0, 0, 0),
        "{label}: not at rest over {IDLE_FRAMES} frames (active={active_frames}, wakes={wakes}, commits={commits}, paints={paints}, paint_misses={paint_misses}, next_wake={:?})",
        rt.next_wake()
    );
    assert_eq!(
        rt.state.position_ms, position_before,
        "{label}: position moved while at rest"
    );
}

#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn run_slice(
    dark: bool,
    paused: bool,
    pages: &[Page],
    song_libraries: &[Page],
    stages: &[Page],
    slice_name: &str,
) {
    let _scope = HeadlessScopeGuard::enter();
    let start_page = if paused { "queue" } else { "home" };
    let mut state = super::super::start(start_page, dark).unwrap();
    if paused {
        state.settings.queue_open = false;
        assert!(state.current().is_some());
        assert!(!state.player.as_ref().unwrap().playing);
        assert!(state.position_ms > 0);
    } else {
        assert!(state.current().is_none());
    }
    let mut rt = counting_window(state, (1280., 800.), dark, 1.);
    let mode = format!(
        "{}/{}/{slice_name}",
        if dark { "dark" } else { "light" },
        if paused { "paused" } else { "nothing" }
    );
    let mut report = IdleReport::default();

    for &page in pages {
        switches::visit(&mut rt, page);
        check_at_rest(&mut rt, &format!("{mode} {page:?}"), &mut report);
    }

    for &library in song_libraries {
        for &song in stages {
            switches::visit(&mut rt, library);
            switches::visit(&mut rt, song);
            assert_eq!(rt.state.library(), library);
            check_at_rest(
                &mut rt,
                &format!("{mode} {song:?} over {library:?}"),
                &mut report,
            );
        }
    }

    eprintln!(
        "at_rest {mode}: {} checks, max wakes={}, commits={}, paints={}, paint_misses={}, active_frames={}",
        report.views_checked,
        report.max_wakes,
        report.max_commits,
        report.max_paints,
        report.max_paint_misses,
        report.max_active_frames
    );
}

macro_rules! rest_matrix {
    ($($mod_name:ident $dark:literal $paused:literal;)*) => {$(
        mod $mod_name {
            use super::{Page, run_slice, switches};

            #[test]
            fn main_views_first_half() {
                run_slice($dark, $paused, &switches::PAGES[0..6], &[], &[], "views_a");
            }

            #[test]
            fn main_views_second_half() {
                run_slice($dark, $paused, &switches::PAGES[6..12], &[], &[], "views_b");
            }

            #[test]
            fn now_playing_over_library() {
                run_slice(
                    $dark,
                    $paused,
                    &[],
                    &[Page::Home, Page::List, Page::Settings],
                    &[Page::NowPlaying],
                    "now_playing_over_lib",
                );
            }

            #[test]
            fn lyrics_over_library() {
                run_slice(
                    $dark,
                    $paused,
                    &[],
                    &[Page::Home, Page::List, Page::Settings],
                    &[Page::Lyrics],
                    "lyrics_over_lib",
                );
            }
        }
    )*};
}

rest_matrix! {
    dark_playing_nothing true false;
    light_playing_nothing false false;
    dark_paused true true;
    light_paused false true;
}
