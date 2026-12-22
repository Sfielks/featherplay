//! Check 6: cost of keeping the library mounted and hidden under the song
//! during 10 seconds of playback (Home, a long playlist and Settings).
use featherplay_store::ReduceMotion;
use rune::tooling::HeadlessScopeGuard;

use super::super::switches;
use super::{
    STEP, attach_demo_track, counting_window, set_song_ms, settle, start_playing, subtree_stats,
};
use crate::{Page, scene};

const PLAYBACK_FRAMES: usize = 600;
const START_MS: u64 = 22_000;

#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn measure_covered(
    start_page: &str,
    expected_library: Page,
    label: &str,
    expect_library_art: bool,
) {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::super::start(start_page, true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    state.settings.queue_open = false;
    state.settings.nowplaying_side_open = false;
    if state.current().is_none() {
        attach_demo_track(&mut state, START_MS);
    } else if let Some(p) = state.player.as_mut() {
        p.playing = false;
    }

    let mut rt = counting_window(state, (1280., 800.), true, 1.);
    assert_eq!(rt.state.page, expected_library);

    let before_cover = subtree_stats(&rt, Some("library-layer"));
    assert!(
        before_cover.nodes > 0,
        "{label}: library-layer had no nodes before covering"
    );
    if expect_library_art {
        assert!(
            before_cover.artwork_count > 0 && before_cover.artwork_bytes > 0,
            "{label}: expected decoded covers in library-layer before covering"
        );
    }

    // Raise the song over the library and settle until fully covered. Only
    // the press and what comes of it build the page.
    let builds = |rt: &rune::Runtime<crate::State>| rt.state.scene.builds.get();
    let before = builds(&rt);
    switches::Popup::press(&mut rt, "bar-current", false);
    let mut frames = 0;
    while frames == 0 || rt.state.scene.moving() {
        rt.frame(STEP);
        frames += 1;
    }
    let opening = builds(&rt) - before;
    settle(&mut rt);
    let before = builds(&rt);
    for width in 1..=20 {
        rt.set_viewport((1280. + width as f32, 800. - width as f32), 1.);
        rt.frame(STEP);
    }
    let resized = builds(&rt) - before;
    rt.set_viewport((1280., 800.), 1.);
    settle(&mut rt);
    eprintln!(
        "covered_library {label}: {opening} builds in {frames} frames of opening, {resized} in 20 frames of a covered resize"
    );
    assert!(
        frames > 20,
        "{label}: the song did not rise: {frames} frames"
    );
    assert!(
        opening <= 3,
        "{label}: {opening} builds while the song opened"
    );
    assert_eq!(resized, 0, "{label}: built while resizing under the song");
    assert_eq!(rt.state.page, Page::NowPlaying);
    assert_eq!(rt.state.library(), expected_library);
    assert_eq!(rt.state.scene.place(), scene::Place::Whole);
    let lib_el = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("library-layer"))
        .expect("library-layer left the tree");
    assert_eq!(lib_el.rect[2], 0., "{label}: library-layer is not hidden");

    let library_memo_id = |rt: &rune::Runtime<crate::State>| {
        rt.core()
            .commit
            .memo
            .entries
            .get("library-view")
            .map(|e| e.built.id)
    };

    // Run 10 seconds of playback while covered.
    let started = start_playing(&mut rt, START_MS);
    let commits_before = rt.stats.commits;
    let rebuilds_before = rt.stats.rebuilds;
    let paints_before = rt.paint_count();
    let pos_before = rt.state.position_ms;
    let (memo_hits_before, memo_misses_before) = rt.core().commit.memo_counts();
    let mut last_memo_id =
        library_memo_id(&rt).expect("library-view should be memoized once covered");
    let mut last_commit = commits_before;
    let mut library_builds = 0u64;
    let mut total_paint_misses = 0u64;

    for frame in 1..=PLAYBACK_FRAMES {
        let target_ms = START_MS + ((frame as f64) * 1000. / 60.).round() as u64;
        set_song_ms(&mut rt, started, target_ms);
        rt.frame(STEP);
        assert!(rt.panic_report().is_none() && !rt.state.quit);
        total_paint_misses += u64::from(rt.frame_cache_counts().paint_misses);
        if rt.stats.commits > last_commit {
            last_commit = rt.stats.commits;
            match library_memo_id(&rt) {
                Some(id) if id == last_memo_id => {}
                Some(id) => {
                    last_memo_id = id;
                    library_builds += 1;
                }
                None => {
                    library_builds += 1;
                }
            }
        }
    }

    let covered = subtree_stats(&rt, Some("library-layer"));
    let atlas_bytes = rt.core().images.resident_bytes();
    let commits = rt.stats.commits - commits_before;
    let rebuilds = rt.stats.rebuilds - rebuilds_before;
    let paints = rt.paint_count() - paints_before;
    let (memo_hits_after, memo_misses_after) = rt.core().commit.memo_counts();
    let memo_hits = memo_hits_after - memo_hits_before;
    let memo_misses = memo_misses_after - memo_misses_before;
    let advanced_ms = rt.state.position_ms.saturating_sub(pos_before);

    eprintln!(
        "covered_library {label}: nodes_kept={}, art_held={} ({} B, {:.2} MiB; atlas {:.2} MiB), library_builds={library_builds}/0, memo_hits={memo_hits}, memo_misses={memo_misses}, commits={commits}, rebuilds={rebuilds}, paints={paints}, paint_misses={total_paint_misses}, advanced_ms={advanced_ms}",
        covered.nodes,
        covered.artwork_count,
        covered.artwork_bytes,
        covered.artwork_bytes as f64 / (1024. * 1024.),
        atlas_bytes as f64 / (1024. * 1024.),
    );

    assert!(
        advanced_ms >= 9_500,
        "{label}: playback only advanced {advanced_ms} ms"
    );
    assert!(
        commits >= 9,
        "{label}: expected playback clock commits while covered, got {commits}"
    );
    assert!(covered.nodes > 0, "{label}: library nodes disappeared");
    assert_eq!(
        library_builds, 0,
        "{label}: library view was built {library_builds} times while covered"
    );
}

#[test]
fn home_under_the_song() {
    measure_covered("still-home", Page::Home, "home", true);
}

#[test]
fn long_playlist_under_the_song() {
    measure_covered("long-playlist", Page::List, "long_playlist", true);
}

#[test]
fn settings_under_the_song() {
    measure_covered("still-settings", Page::Settings, "settings", false);
}
