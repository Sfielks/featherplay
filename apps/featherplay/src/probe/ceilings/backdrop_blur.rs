//! Check 3: at most one backdrop blur drawn in any frame.
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, Mods, Runtime, WheelEvent, tooling::HeadlessScopeGuard};

use super::super::switches::{self, GROWN, POPUPS, Popup};
use super::{STEP, backdrop_blurs, frosted_window, settle};
use crate::State;

const WIDE: (f32, f32) = (1280., 800.);
/// The sidebar is a drawer.
const DRAWER: (f32, f32) = (960., 700.);
/// Up next is a sheet too.
const SHEET: (f32, f32) = (900., 700.);

fn window(page: &str, size: (f32, f32)) -> Runtime<State> {
    frosted_window(super::super::start(page, true).unwrap(), size, true)
}

/// Whether this frame has a blur. Fails when it has two.
fn blurred(rt: &Runtime<State>, what: &str) -> bool {
    let n = backdrop_blurs(rt);
    if n > 1 {
        let all = rt.elements().into_iter();
        let found: Vec<_> = all
            .filter(|e| e.backdrop_blur > 0. && !e.exiting && e.opacity * e.layer_opacity > 0.)
            .map(|e| e.key.unwrap_or(e.path))
            .collect();
        panic!("{what}: {n} blurs in one frame: {found:?}");
    }
    n == 1
}

/// Whether any of these frames has one.
fn step(rt: &mut Runtime<State>, frames: usize, what: &str) -> bool {
    (0..frames).fold(false, |seen, _| {
        rt.frame(STEP);
        blurred(rt, what) | seen
    })
}

fn tap_key(rt: &mut Runtime<State>, event: impl Into<KeyEvent>) {
    let event = event.into();
    rt.key(event.clone());
    rt.key_up(event);
}

#[test]
fn main_views_draw_no_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window("still-queue", WIDE);
    // Up next is glass by itself.
    rt.update(|s, _| {
        s.settings.queue_open = false;
        s.settings.nowplaying_side_open = false;
    });
    for page in switches::PAGES {
        switches::visit(&mut rt, page);
        settle(&mut rt);
        assert!(!rt.instances().is_empty(), "{page:?}: nothing drawn");
        assert_eq!(backdrop_blurs(&rt), 0, "{page:?}");
    }
}

fn check_popups(popups: &[Popup]) {
    let _scope = HeadlessScopeGuard::enter();
    for popup in popups {
        let mut rt = window(popup.page, WIDE);
        blurred(&rt, popup.test);
        popup.open(&mut rt, false);
        let seen = step(&mut rt, 16, popup.test);
        assert!(rt.presented(popup.key).is_some(), "no {}", popup.test);
        assert!(seen, "{} has no blur", popup.test);
        popup.close(&mut rt, false);
        step(&mut rt, 16, popup.test);
    }
}

#[test]
fn menus_draw_at_most_one_backdrop_blur() {
    check_popups(&POPUPS[..5]);
    check_popups(GROWN);
}

#[test]
fn dialogs_and_notes_draw_at_most_one_backdrop_blur() {
    check_popups(&POPUPS[5..]);
}

/// Opened in a narrow window, and one in place of the other.
#[test]
fn the_drawer_and_the_sheet_draw_at_most_one_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window("still-home", SHEET);
    for (first, second) in [("sidebar", "queue"), ("queue", "sidebar")] {
        Popup::press(&mut rt, first, false);
        assert!(step(&mut rt, 24, first), "{first} has no blur");
        tap_key(&mut rt, Key::Escape);
        step(&mut rt, 24, first);
        settle(&mut rt);
        Popup::press(&mut rt, first, false);
        step(&mut rt, 10, first);
        Popup::press(&mut rt, second, false);
        assert!(step(&mut rt, 24, second), "{second} has no blur");
        tap_key(&mut rt, Key::Escape);
        settle(&mut rt);
    }
    rt.update(|s, _| s.confirm_close = true);
    assert!(step(&mut rt, 16, "close dialog"));
}

fn scroll_volume(rt: &mut Runtime<State>) {
    let (x, y) = rt.find("mute").unwrap();
    let turn = WheelEvent::new(0., 60.).notch(true).ticks(Some(1.));
    rt.wheel_event(turn.at(x, y));
}

fn point_at_seek(rt: &mut Runtime<State>) {
    let (x, y) = rt.find("seek").unwrap();
    rt.pointer_move(x, y);
}

#[test]
fn search_and_tips_draw_at_most_one_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window("home", WIDE);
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
        assert!(Instant::now() < deadline, "no search suggestions");
        std::thread::park_timeout(Duration::from_millis(1));
        step(&mut rt, 1, "search");
    }
    assert!(step(&mut rt, 16, "search"), "the suggestions have no blur");
    tap_key(&mut rt, Key::Escape);
    step(&mut rt, 16, "search");

    let mut rt = window("still-now-playing", WIDE);
    point_at_seek(&mut rt);
    step(&mut rt, 16, "seek tip");
    rt.pointer_leave();
    step(&mut rt, 16, "seek tip");
    scroll_volume(&mut rt);
    step(&mut rt, 16, "volume tip");
    point_at_seek(&mut rt);
    step(&mut rt, 16, "both tips");
    rt.pointer_leave();
    settle(&mut rt);
    rt.update(|s, _| s.notice("Test notice"));
    point_at_seek(&mut rt);
    step(&mut rt, 16, "seek tip and notice");
}

#[test]
fn a_notice_under_another_surface_draws_at_most_one_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    for (page, size, opener, key) in [
        ("still-home", WIDE, "more", "bar-popup"),
        ("still-home", DRAWER, "sidebar", "drawer"),
        ("still-home", SHEET, "queue", "queue-panel"),
        ("still-now-playing", WIDE, "now-menu", "dialog-layer"),
    ] {
        let mut rt = window(page, size);
        rt.update(|s, _| s.notice("Test notice"));
        step(&mut rt, 10, "notice");
        // Up next beside the song's page is glass by itself.
        let mut card = rt.elements();
        card.retain(|e| e.path.split('/').any(|part| part == "notice"));
        assert!(!card.is_empty(), "no notice");
        let blurs = card.iter().any(|e| e.backdrop_blur > 0.);
        assert!(!blurs, "the notice has a blur");
        if opener == "now-menu" {
            crate::lyrics::open_song_menu(&mut rt);
        } else {
            Popup::press(&mut rt, opener, false);
        }
        step(&mut rt, 16, opener);
        assert!(rt.presented(key).is_some(), "no {key}");
    }
    let mut rt = window("playlist", WIDE);
    Popup::press(&mut rt, "playlist-pick-0", false);
    assert!(step(&mut rt, 10, "selection"), "the selection has no blur");
    Popup::press(&mut rt, "more", false);
    step(&mut rt, 16, "selection and more");
    assert!(rt.presented("bar-popup").is_some());
}
