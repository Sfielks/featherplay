//! Check 1: at rest on every main view and with the song over the library,
//! dark and light, playing nothing and paused, nothing wakes, commits or paints.
use rune::{Runtime, tooling::HeadlessScopeGuard};

use super::super::switches::{self, PAGES};
use super::{STEP, counting_window, settle};
use crate::{Page, State};

const IDLE_FRAMES: usize = 60;

fn check_at_rest(rt: &mut Runtime<State>, label: &str) {
    settle(rt);
    assert!(!rt.instances().is_empty(), "{label}: nothing drawn");
    let count = |rt: &Runtime<State>| (rt.stats.commits, rt.paint_count(), rt.state.position_ms);
    let before = count(rt);
    for frame in 1..=IDLE_FRAMES {
        let moving = rt.frame(STEP);
        let painted = rt.frame_cache_counts().paint_misses;
        assert!(
            !moving && painted == 0 && rt.wake_deadline().is_none() && count(rt) == before,
            "{label}: not at rest in frame {frame}: moving {moving}, {painted} painted, \
             wake {:?}, commits, paints and position {:?} after {before:?}",
            rt.next_wake(),
            count(rt),
        );
        assert!(rt.panic_report().is_none() && !rt.state.quit, "{label}");
    }
}

fn check_views(dark: bool, paused: bool) {
    let _scope = HeadlessScopeGuard::enter();
    let start = if paused { "queue" } else { "home" };
    let mut state = super::super::start(start, dark).unwrap();
    state.settings.queue_open = false;
    assert_eq!(state.current().is_some(), paused);
    assert_eq!(state.position_ms > 0, paused);
    assert!(!state.player.as_ref().is_some_and(|p| p.playing));
    let mut rt = counting_window(state, (1280., 800.), dark, 1.);
    for page in PAGES {
        switches::visit(&mut rt, page);
        check_at_rest(&mut rt, &format!("{page:?}"));
    }
    for library in [Page::Home, Page::List, Page::Settings] {
        for song in [Page::NowPlaying, Page::Lyrics] {
            switches::visit(&mut rt, library);
            switches::visit(&mut rt, song);
            assert_eq!(rt.state.library(), library);
            check_at_rest(&mut rt, &format!("{song:?} over {library:?}"));
        }
    }
}

#[test]
fn dark_with_nothing_to_play() {
    check_views(true, false);
}

#[test]
fn light_with_nothing_to_play() {
    check_views(false, false);
}

#[test]
fn dark_and_paused() {
    check_views(true, true);
}

#[test]
fn light_and_paused() {
    check_views(false, true);
}
