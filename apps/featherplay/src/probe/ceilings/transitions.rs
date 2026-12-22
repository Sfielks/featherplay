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
fn main_view_pairs_slice(from: Page, targets: &[Page], slice_label: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::super::start("still-queue", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    let mut rt = counting_window(state, (1280., 800.), true, 1.);
    let mut max_frames = 0usize;
    let mut worst = String::new();
    let mut pairs = 0usize;

    for &to in targets.iter().filter(|&&p| p != from) {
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
        "transitions main_pairs[{from:?} {slice_label}]: {pairs} pairs, max={max_frames}/{MAX_FRAMES} frames ({worst})"
    );
}

macro_rules! pair_tests {
    ($($p1:ident $p2:ident $p3:ident $page:ident;)*) => {$(
        #[test]
        fn $p1() {
            main_view_pairs_slice(Page::$page, &switches::PAGES[0..4], "part_1");
        }

        #[test]
        fn $p2() {
            main_view_pairs_slice(Page::$page, &switches::PAGES[4..8], "part_2");
        }

        #[test]
        fn $p3() {
            main_view_pairs_slice(Page::$page, &switches::PAGES[8..12], "part_3");
        }
    )*};
}

pair_tests! {
    pairs_from_home_part_1 pairs_from_home_part_2 pairs_from_home_part_3 Home;
    pairs_from_explore_part_1 pairs_from_explore_part_2 pairs_from_explore_part_3 Explore;
    pairs_from_library_part_1 pairs_from_library_part_2 pairs_from_library_part_3 Library;
    pairs_from_search_part_1 pairs_from_search_part_2 pairs_from_search_part_3 Search;
    pairs_from_playlist_part_1 pairs_from_playlist_part_2 pairs_from_playlist_part_3 List;
    pairs_from_lyrics_part_1 pairs_from_lyrics_part_2 pairs_from_lyrics_part_3 Lyrics;
    pairs_from_settings_part_1 pairs_from_settings_part_2 pairs_from_settings_part_3 Settings;
    pairs_from_account_part_1 pairs_from_account_part_2 pairs_from_account_part_3 Account;
    pairs_from_room_part_1 pairs_from_room_part_2 pairs_from_room_part_3 Room;
    pairs_from_now_playing_part_1 pairs_from_now_playing_part_2 pairs_from_now_playing_part_3 NowPlaying;
    pairs_from_history_part_1 pairs_from_history_part_2 pairs_from_history_part_3 History;
    pairs_from_stats_part_1 pairs_from_stats_part_2 pairs_from_stats_part_3 Stats;
}

fn tap_key(rt: &mut Runtime<State>, event: impl Into<KeyEvent>) {
    let event = event.into();
    rt.key(event.clone());
    rt.key_up(event);
}

#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn run_song_up_and_down(library: Page) {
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

        switches::visit(&mut rt, library);
        settle(&mut rt);

        // Song up via bar-current (opens NowPlaying, or Lyrics if remembered).
        switches::Popup::press(&mut rt, "bar-cover", false);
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

    eprintln!(
        "transitions song_up_and_down[{library:?}]: max={max_frames}/{MAX_FRAMES} frames ({worst})"
    );
}

#[test]
fn song_up_and_down_home() {
    run_song_up_and_down(Page::Home);
}

#[test]
fn song_up_and_down_playlist() {
    run_song_up_and_down(Page::List);
}

#[test]
fn song_up_and_down_settings() {
    run_song_up_and_down(Page::Settings);
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn docked_queue_panels() {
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

        // Docked Up next open and close on library and on song.
        for label in ["docked queue on library", "docked queue on song"] {
            if label.contains("song") {
                switches::Popup::press(&mut rt, "bar-cover", false);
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

    eprintln!("transitions docked_queue_panels: max={max_frames}/{MAX_FRAMES} frames ({worst})");
}

/// Its name, what starts it, the window, and whether the song and Up next are
/// there from the start.
type Movement = (&'static str, &'static str, (f32, f32), bool, bool);

/// A movement builds the view for the press, where it turns and where it rests,
/// however many frames it takes, and once more where the sidebar's labels come
/// or go. Each is opened, closed, opened and turned round halfway.
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn commit_only_where_they_start_turn_and_rest(movements: &[Movement]) {
    const MOST: u64 = 5;
    let _scope = HeadlessScopeGuard::enter();
    let mut over = Vec::new();
    for &(label, key, size, on_song, docked) in movements {
        let mut state = super::super::start("still-home", true).unwrap();
        state.settings.reduce_motion = ReduceMotion::Off;
        state.settings.queue_open = docked;
        state.settings.nowplaying_side_open = docked;
        state.player.as_mut().unwrap().playing = false;
        let mut rt = counting_window(state, size, true, 1.);
        if on_song {
            switches::Popup::press(&mut rt, "bar-current", false);
            frames_to_rest(&mut rt, "open song", false);
        }
        let press = |rt: &mut Runtime<State>, open: bool| {
            if key == "bar-current" && !open {
                tap_key(rt, Key::Escape);
            } else {
                switches::Popup::press(rt, key, false);
            }
        };
        // The covers it shows load once.
        for open in [true, false] {
            press(&mut rt, open);
            frames_to_rest(&mut rt, label, false);
        }
        for (way, open, turned) in [
            ("open", true, None),
            ("close", false, None),
            ("open, turned", true, Some(7)),
        ] {
            let (commits, builds) = (rt.stats.commits, rt.state.scene.builds.get());
            press(&mut rt, open);
            if let Some(frames) = turned {
                for _ in 0..frames {
                    rt.frame(STEP);
                }
                assert!(
                    crate::probe::travels(&rt.state),
                    "{label} {way}: rested early"
                );
                press(&mut rt, !open);
            }
            let frames = frames_to_rest(&mut rt, label, false);
            assert!(frames > 20, "{label} {way}: did not travel");
            let commits = rt.stats.commits - commits;
            let builds = rt.state.scene.builds.get() - builds;
            eprintln!("movement {label} {way}: {commits} commits, {builds} library builds");
            if commits > MOST {
                over.push(format!("{label} {way}: {commits} commits"));
            }
        }
    }
    assert!(over.is_empty(), "built from frame to frame: {over:#?}");
}

#[test]
fn the_song_commits_only_where_it_starts_turns_and_rests() {
    commit_only_where_they_start_turn_and_rest(&[
        ("song", "bar-current", (1280., 800.), false, false),
        (
            "song with Up next",
            "bar-current",
            (1280., 800.),
            false,
            true,
        ),
        ("lyrics", "now-lyrics", (1280., 800.), true, false),
        ("Up next as card", "queue", (1280., 800.), true, false),
    ]);
}

#[test]
fn up_next_and_the_sidebar_commit_only_where_they_start_turn_and_rest() {
    commit_only_where_they_start_turn_and_rest(&[
        ("Up next beside", "queue", (1600., 900.), false, false),
        // The sidebar makes room for it.
        ("Up next for labels", "queue", (1100., 760.), false, false),
        ("Up next as sheet", "queue", (900., 700.), false, false),
        ("sidebar", "sidebar", (1280., 800.), false, false),
        (
            "sidebar over the page",
            "sidebar",
            (960., 700.),
            false,
            false,
        ),
    ]);
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn compact_queue_sheet() {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::super::start("still-home", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    state.settings.queue_open = false;
    if let Some(p) = state.player.as_mut() {
        p.playing = false;
    }
    let mut rt = counting_window(state, (900., 700.), true, 1.);
    assert!(rt.presented("queue-overlay").is_none());
    switches::Popup::press(&mut rt, "queue", false);
    let open = frames_to_rest(&mut rt, "compact queue sheet open", false);
    assert!(open > 0);
    assert!(rt.presented("queue-overlay").is_some());
    tap_key(&mut rt, Key::Escape);
    let close = frames_to_rest(&mut rt, "compact queue sheet close", false);
    assert!(close > 0);
    assert!(rt.presented("queue-overlay").is_none());

    eprintln!(
        "transitions compact_queue_sheet: open={open}/{MAX_FRAMES}, close={close}/{MAX_FRAMES}"
    );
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

#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn run_popups_slice(slice: &[(&str, &switches::Popup)], label: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut max_frames = 0usize;
    let mut worst = String::new();
    let mut record = |name: &str, frames: usize| {
        assert!(frames > 0, "{name}: transition did not animate");
        if frames > max_frames {
            max_frames = frames;
            worst = name.to_owned();
        }
    };

    let mut failures = Vec::new();
    for &(name, popup) in slice.iter().filter(|&&(name, _)| name != "notice") {
        let mut state = super::super::start(popup.page, true).unwrap();
        state.settings.reduce_motion = ReduceMotion::Off;
        if let Some(p) = state.player.as_mut() {
            p.playing = false;
        }
        let mut rt = counting_window(state, (1280., 800.), true, 1.);

        popup.open(&mut rt, false);
        match try_frames_to_rest(&mut rt, &format!("{name} open"), false) {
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

    eprintln!(
        "transitions {label}: max={max_frames}/{MAX_FRAMES} frames ({worst}), failures={failures:?}"
    );
    assert!(
        failures.is_empty(),
        "{label}: popup transitions failed to rest within {MAX_FRAMES} frames: {failures:#?}"
    );
}

#[test]
fn menus_dialogs_and_popups_first_half() {
    run_popups_slice(&POPUPS[..5], "popups_a");
}

#[test]
fn menus_dialogs_and_popups_second_half() {
    run_popups_slice(&POPUPS[5..], "popups_b");
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn search_suggestions_popup() {
    let _scope = HeadlessScopeGuard::enter();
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
    let open = frames_to_rest(&mut rt, "search suggestions open", false);
    tap_key(&mut rt, Key::Escape);
    let close = frames_to_rest(&mut rt, "search suggestions close", false);
    assert!(close > 0);
    assert!(rt.presented("search-panel").is_none());
    eprintln!(
        "transitions search_suggestions: open={open}/{MAX_FRAMES}, close={close}/{MAX_FRAMES}"
    );
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn notice_dismiss_rests_within_90_frames() {
    let _scope = HeadlessScopeGuard::enter();
    let &(_, popup) = POPUPS
        .iter()
        .find(|&&(name, _)| name == "notice")
        .expect("missing notice popup");
    let mut state = super::super::start(popup.page, true).unwrap();
    state.settings.reduce_motion = ReduceMotion::Off;
    if let Some(p) = state.player.as_mut() {
        p.playing = false;
    }
    let mut rt = counting_window(state, (1280., 800.), true, 1.);

    popup.open(&mut rt, false);
    let open_frames = frames_to_rest(&mut rt, "notice open", true);
    assert!(
        rt.presented(popup.key).is_some_and(|(_, o)| o > 0.98),
        "notice: popup did not open"
    );

    popup.close(&mut rt, false);
    let close_frames = frames_to_rest(&mut rt, "notice close", false);
    assert!(
        rt.presented(popup.key).is_none_or(|(_, o)| o == 0.),
        "notice: popup did not close"
    );
    eprintln!(
        "transitions notice: open={open_frames}/{MAX_FRAMES}, close={close_frames}/{MAX_FRAMES}"
    );
}
