//! Check 6: cost of keeping the library mounted and hidden under the song
//! during 10 seconds of playback (Home, a long playlist and Settings).
use featherplay_store::ReduceMotion;
use rune::tooling::HeadlessScopeGuard;

use super::super::switches;
use super::{STEP, attach_demo_track, counting_window, library_nodes, play_ten_seconds, settle};
use crate::{Page, scene};

const START_MS: u64 = 22_000;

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

    let (nodes, covers) = library_nodes(&rt);
    assert!(
        nodes > 0 && (covers > 0 || !expect_library_art),
        "{label}: {covers} covers"
    );

    // Raise the song over the library and settle until fully covered. Only
    // the press and what comes of it build the page.
    let builds = |rt: &rune::Runtime<crate::State>| rt.state.scene.builds.get();
    let before = builds(&rt);
    switches::Popup::press(&mut rt, "bar-cover", false);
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

    let library = |rt: &rune::Runtime<crate::State>| {
        let memo = &rt.core().commit.memo.entries;
        memo.get("library-view").map(|entry| entry.built.id)
    };
    let kept = library(&rt);
    assert!(
        kept.is_some(),
        "{label}: the library is not kept once covered"
    );
    play_ten_seconds(&mut rt, START_MS, label, |rt| {
        assert!(
            library(rt) == kept,
            "{label}: the library was built while covered"
        );
    });
    assert!(library_nodes(&rt).0 > 0, "{label}: the library is gone");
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
