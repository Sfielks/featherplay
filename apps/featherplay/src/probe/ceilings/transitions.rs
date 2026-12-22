//! Check 2: every transition comes to rest within 90 frames at 60 fps.
use std::time::{Duration, Instant};

use featherplay_store::ReduceMotion;
use rune::{Key, KeyEvent, Mods, Runtime, tooling::HeadlessScopeGuard};

use super::super::switches;
use super::{POPUPS, STEP, counting_window, settle};
use crate::{Page, State, art, browse, home};

const MAX_FRAMES: usize = 90;

/// Step at 60 fps until the transition rests, waiting for async offline data
/// without charging worker wall time. Returns `Ok(frames)` or `Err(reason)`.
fn try_frames_to_rest(
    rt: &mut Runtime<State>,
    label: &str,
    allow_timed_wake: bool,
) -> Result<usize, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut frames = 0;
    loop {
        let before = rt.stats.commits;
        let moving = rt.frame(STEP);
        assert!(
            rt.panic_report().is_none() && !rt.state.quit,
            "{label}: panic or quit on frame {frames}"
        );
        assert!(
            Instant::now() < deadline,
            "{label}: timed out waiting for data"
        );
        if !art::perf_ready(&rt.state) || rt.state.browse.loading() || rt.state.home.loading() {
            std::thread::park_timeout(Duration::from_millis(1));
            continue;
        }
        let wake_at_rest = match rt.wake_deadline() {
            None => true,
            // An open toast holds a 5-second auto-dismiss timer; its entrance
            // animation itself is done once motion stops and wake is > 1 s away.
            Some(_) if allow_timed_wake => {
                rt.next_wake().is_some_and(|w| w > Duration::from_secs(1))
            }
            Some(_) => false,
        };
        if !moving
            && rt.stats.commits == before
            && rt.frame_cache_counts().paint_misses == 0
            && wake_at_rest
        {
            return Ok(frames);
        }
        frames += 1;
        if frames > MAX_FRAMES {
            return Err(format!(
                "{label}: still active after {MAX_FRAMES} frames at 60 fps (moving={moving}, commits_delta={}, paint_misses={}, next_wake={:?})",
                rt.stats.commits - before,
                rt.frame_cache_counts().paint_misses,
                rt.next_wake()
            ));
        }
    }
}

fn frames_to_rest(rt: &mut Runtime<State>, label: &str, allow_timed_wake: bool) -> usize {
    try_frames_to_rest(rt, label, allow_timed_wake).unwrap_or_else(|e| panic!("{e}"))
}

fn wait_page_loaded(rt: &mut Runtime<State>, page: Page) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while matches!(page, Page::Library | Page::List | Page::Search)
        && !browse::perf_ready(&rt.state).unwrap()
        || matches!(page, Page::Home | Page::Explore) && !home::perf_ready(&rt.state).unwrap()
    {
        assert!(Instant::now() < deadline, "{page:?} never loaded");
        std::thread::park_timeout(Duration::from_millis(1));
        rt.frame(0.);
    }
}

#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn main_view_pairs_from(from: Page) {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::super::start("still-queue", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    let mut rt = counting_window(state, (1280., 800.), true, 1.);
    let mut max_frames = 0usize;
    let mut worst = String::new();
    let mut pairs = 0usize;

    for to in switches::PAGES.into_iter().filter(|&p| p != from) {
        if rt.state.page != to {
            switches::visit(&mut rt, to);
        }
        switches::visit(&mut rt, from);
        let commits_before = rt.stats.commits;
        switches::switch(
            &mut rt,
            switches::Input::Pointer,
            from.is_stage() && to.is_stage(),
        );
        let label = format!("{from:?} -> {to:?}");
        let frames = frames_to_rest(&mut rt, &label, false);
        wait_page_loaded(&mut rt, to);
        assert_eq!(rt.state.page, to, "{label}: wrong destination page");
        assert!(
            rt.stats.commits > commits_before,
            "{label}: switch produced no commit"
        );
        if frames > max_frames {
            max_frames = frames;
            worst = label;
        }
        pairs += 1;
    }
    eprintln!(
        "transitions main_pairs[{from:?}]: {pairs} pairs, max={max_frames}/{MAX_FRAMES} frames ({worst})"
    );
}

macro_rules! pair_tests {
    ($($name:ident $page:ident;)*) => {$(
        #[test]
        fn $name() {
            main_view_pairs_from(Page::$page);
        }
    )*};
}

pair_tests! {
    pairs_from_home Home;
    pairs_from_explore Explore;
    pairs_from_library Library;
    pairs_from_search Search;
    pairs_from_playlist List;
    pairs_from_lyrics Lyrics;
    pairs_from_settings Settings;
    pairs_from_account Account;
    pairs_from_room Room;
    pairs_from_now_playing NowPlaying;
    pairs_from_history History;
    pairs_from_stats Stats;
}

fn tap_key(rt: &mut Runtime<State>, event: impl Into<KeyEvent>) {
    let event = event.into();
    rt.key(event.clone());
    rt.key_up(event);
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn song_up_and_down_and_panels() {
    let _scope = HeadlessScopeGuard::enter();
    let mut max_frames = 0usize;
    let mut worst = String::new();
    let mut record = |label: &str, frames: usize| {
        assert!(frames > 0, "{label}: transition did not animate");
        if frames > max_frames {
            max_frames = frames;
            worst = label.to_owned();
        }
    };

    for dark in [true, false] {
        let mut state = super::super::start("still-queue", dark).unwrap();
        state.settings.reduce_motion = ReduceMotion::Off;
        state.settings.queue_open = false;
        state.settings.nowplaying_side_open = false;
        let mut rt = counting_window(state, (1280., 800.), dark, 1.);

        for library in [Page::Home, Page::List, Page::Settings] {
            switches::visit(&mut rt, library);
            settle(&mut rt);

            // Song up via bar-current (opens NowPlaying, or Lyrics if remembered).
            switches::Popup::press(&mut rt, "bar-current", false);
            let f = frames_to_rest(&mut rt, "song up", false);
            assert!(rt.state.page.is_stage());
            assert!(rt.presented("now-field").is_some());
            record(&format!("song up ({library:?}, dark={dark})"), f);

            // Switch between Cover and Lyrics, and back again.
            let first_stage = rt.state.page;
            let other_stage = if first_stage == Page::NowPlaying {
                Page::Lyrics
            } else {
                Page::NowPlaying
            };
            switches::Popup::press(&mut rt, "now-lyrics", false);
            let f = frames_to_rest(&mut rt, "stage toggle 1", false);
            assert_eq!(rt.state.page, other_stage);
            record(
                &format!("{first_stage:?}->{other_stage:?} ({library:?}, dark={dark})"),
                f,
            );

            switches::Popup::press(&mut rt, "now-lyrics", false);
            let f = frames_to_rest(&mut rt, "stage toggle 2", false);
            assert_eq!(rt.state.page, first_stage);
            record(
                &format!("{other_stage:?}->{first_stage:?} ({library:?}, dark={dark})"),
                f,
            );

            // Song down via Escape.
            tap_key(&mut rt, Key::Escape);
            let f = frames_to_rest(&mut rt, "song down (Escape)", false);
            assert_eq!(rt.state.page, library);
            assert!(rt.presented("now-field").is_none());
            record(&format!("song down Escape ({library:?}, dark={dark})"), f);

            // Song up straight to Lyrics via Ctrl+L, then down via song-back.
            tap_key(
                &mut rt,
                KeyEvent {
                    key: Key::Command('l'),
                    mods: Mods::CMD,
                },
            );
            let f = frames_to_rest(&mut rt, "song up Ctrl+L", false);
            assert_eq!(rt.state.page, Page::Lyrics);
            record(&format!("song up Ctrl+L ({library:?}, dark={dark})"), f);

            switches::Popup::press(&mut rt, "song-back", false);
            let f = frames_to_rest(&mut rt, "song down song-back", false);
            assert_eq!(rt.state.page, library);
            record(&format!("song down button ({library:?}, dark={dark})"), f);
        }

        // Docked Up next open and close on library and on song.
        for label in ["docked queue on library", "docked queue on song"] {
            if label.contains("song") {
                switches::Popup::press(&mut rt, "bar-current", false);
                frames_to_rest(&mut rt, "open song for dock", false);
            }
            switches::Popup::press(&mut rt, "queue", false);
            let f = frames_to_rest(&mut rt, &format!("{label} open"), false);
            assert!(rt.state.queue_visible());
            record(&format!("{label} open (dark={dark})"), f);

            switches::Popup::press(&mut rt, "queue", false);
            let f = frames_to_rest(&mut rt, &format!("{label} close"), false);
            assert!(!rt.state.queue_visible());
            record(&format!("{label} close (dark={dark})"), f);
        }
    }

    // Compact Up next sheet in a narrow window.
    let mut state = super::super::start("still-home", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    state.settings.queue_open = false;
    if let Some(p) = state.player.as_mut() {
        p.playing = false;
    }
    let mut rt = counting_window(state, (900., 700.), true, 1.);
    assert!(rt.presented("queue-overlay").is_none());
    switches::Popup::press(&mut rt, "queue", false);
    let f = frames_to_rest(&mut rt, "compact queue sheet open", false);
    assert!(rt.presented("queue-overlay").is_some());
    record("compact queue sheet open", f);
    tap_key(&mut rt, Key::Escape);
    let f = frames_to_rest(&mut rt, "compact queue sheet close", false);
    assert!(rt.presented("queue-overlay").is_none());
    record("compact queue sheet close", f);

    eprintln!("transitions song_and_panels: max={max_frames}/{MAX_FRAMES} frames ({worst})");
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn sidebar_and_drawer() {
    let _scope = HeadlessScopeGuard::enter();
    let mut max_frames = 0usize;
    let mut worst = String::new();
    let mut record = |label: &str, frames: usize| {
        assert!(frames > 0, "{label}: transition did not animate");
        if frames > max_frames {
            max_frames = frames;
            worst = label.to_owned();
        }
    };

    // Wide sidebar collapse and expand.
    let mut state = super::super::start("still-home", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    state.settings.sidebar_collapsed = false;
    let mut rt = counting_window(state, (1280., 800.), true, 1.);
    switches::Popup::press(&mut rt, "sidebar", false);
    let f = frames_to_rest(&mut rt, "sidebar collapse", false);
    assert!(rt.state.settings.sidebar_collapsed);
    record("sidebar collapse", f);

    switches::Popup::press(&mut rt, "sidebar", false);
    let f = frames_to_rest(&mut rt, "sidebar expand", false);
    assert!(!rt.state.settings.sidebar_collapsed);
    record("sidebar expand", f);

    // Narrow drawer open and close (both Escape and scrim).
    let mut state = super::super::start("still-home", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    let mut rt = counting_window(state, (960., 700.), true, 1.);
    switches::Popup::press(&mut rt, "sidebar", false);
    let f = frames_to_rest(&mut rt, "drawer open", false);
    assert!(rt.state.sidebar.open && rt.presented("drawer").is_some());
    record("drawer open", f);

    tap_key(&mut rt, Key::Escape);
    let f = frames_to_rest(&mut rt, "drawer close (Escape)", false);
    assert!(!rt.state.sidebar.open && rt.presented("drawer").is_none());
    record("drawer close (Escape)", f);

    switches::Popup::press(&mut rt, "sidebar", false);
    frames_to_rest(&mut rt, "drawer reopen", false);
    rt.pointer_down(700., 350.);
    rt.pointer_up(700., 350.);
    let f = frames_to_rest(&mut rt, "drawer close (scrim)", false);
    assert!(!rt.state.sidebar.open && rt.presented("drawer").is_none());
    record("drawer close (scrim)", f);

    eprintln!("transitions sidebar_and_drawer: max={max_frames}/{MAX_FRAMES} frames ({worst})");
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn menus_dialogs_and_popups() {
    let _scope = HeadlessScopeGuard::enter();
    let mut max_frames = 0usize;
    let mut worst = String::new();
    let mut record = |label: &str, frames: usize| {
        assert!(frames > 0, "{label}: transition did not animate");
        if frames > max_frames {
            max_frames = frames;
            worst = label.to_owned();
        }
    };

    let mut failures = Vec::new();
    for &(name, popup) in POPUPS {
        let mut state = super::super::start(popup.page, true).unwrap();
        state.settings.reduce_motion = ReduceMotion::Off;
        if let Some(p) = state.player.as_mut() {
            p.playing = false;
        }
        let mut rt = counting_window(state, (1280., 800.), true, 1.);
        let timed = name == "notice";

        popup.open(&mut rt, false);
        match try_frames_to_rest(&mut rt, &format!("{name} open"), timed) {
            Ok(f) => {
                assert!(
                    rt.presented(popup.key).is_some_and(|(_, o)| o > 0.98),
                    "{name}: popup did not open"
                );
                record(&format!("{name} open"), f);
            }
            Err(e) => failures.push(e),
        }

        popup.close(&mut rt, false);
        match try_frames_to_rest(&mut rt, &format!("{name} close"), false) {
            Ok(f) => {
                assert!(
                    rt.presented(popup.key).is_none_or(|(_, o)| o == 0.),
                    "{name}: popup did not close"
                );
                record(&format!("{name} close"), f);
            }
            Err(e) => failures.push(e),
        }
    }

    // Search suggestions popover open and close.
    let mut state = super::super::start("home", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    let mut rt = counting_window(state, (1280., 800.), true, 1.);
    tap_key(
        &mut rt,
        KeyEvent {
            key: Key::Command('k'),
            mods: Mods::CMD,
        },
    );
    tap_key(&mut rt, Key::Text("d".into()));
    let deadline = Instant::now() + Duration::from_secs(10);
    while rt.presented("search-panel").is_none() {
        assert!(
            Instant::now() < deadline,
            "search suggestions never arrived"
        );
        std::thread::park_timeout(Duration::from_millis(1));
        rt.frame(STEP);
    }
    match try_frames_to_rest(&mut rt, "search suggestions open", false) {
        Ok(f) => record("search suggestions open", f.max(1)),
        Err(e) => failures.push(e),
    }

    tap_key(&mut rt, Key::Escape);
    match try_frames_to_rest(&mut rt, "search suggestions close", false) {
        Ok(f) => {
            assert!(rt.presented("search-panel").is_none());
            record("search suggestions close", f);
        }
        Err(e) => failures.push(e),
    }

    eprintln!(
        "transitions menus_popups: max={max_frames}/{MAX_FRAMES} frames ({worst}), failures={failures:?}"
    );
    assert!(
        failures.is_empty(),
        "popup transitions failed to rest within {MAX_FRAMES} frames: {failures:#?}"
    );
}
