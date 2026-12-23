//! A page comes from the side that the chosen ground of the sidebar went to.
//! Page entry moves only the content. The header, scroll geometry and
//! player bar remain fixed. A live translation also moves hit testing
//! without asking the catalog to rebuild on each animation frame.
use std::{cell::Cell, rc::Rc, time::Duration};

use rune::{Live, Tx, WakeKey};

use crate::{
    Page, State, menus,
    ui::motion::{Motion, speed},
};

const DISTANCE: f32 = 12.;
/// Below this Rune gives an element no presses.
const LEAST: f32 = 0.002;
/// Rune does not report a release the system swallows, as it may after a
/// window drag. The page must not stay short of its place for that.
const LONGEST_HOLD: f64 = 1.;
const HOLD: WakeKey = WakeKey::new(u64::from_be_bytes(*b"risehold"));

pub(crate) struct Rise {
    pub(super) translation: Live<[f32; 2]>,
    pub(super) opacity: Live<f32>,
    pending: bool,
    /// Where the last page is in the sidebar, and the side this one is on.
    last: u8,
    side: f32,
    /// Open while the page is in its place.
    arrival: Motion,
    ink: Motion,
    /// Whether a mouse button is down, from the window's pointer events.
    pub(crate) button: Rc<Cell<bool>>,
    /// When the page stopped for it.
    held: Option<f64>,
    /// Whether a wake is set for the end of the longest hold.
    timed: bool,
}

impl Default for Rise {
    fn default() -> Self {
        let there = |pace| {
            let mut there = Motion::paced(pace, pace);
            there.jump(true);
            there
        };
        Self {
            translation: Live::new([0.; 2]),
            opacity: Live::new(1.),
            pending: false,
            last: 0,
            side: 1.,
            arrival: there(speed::MOVE),
            ink: there(speed::MARK),
            button: Rc::default(),
            held: None,
            timed: false,
        }
    }
}

/// The order of the sidebar. A page that is not in it lies after the pages.
fn rank(page: Page, liked: bool) -> u8 {
    match page {
        Page::Home => 0,
        Page::Explore => 1,
        Page::Library => 2,
        Page::History => 3,
        Page::Stats => 4,
        Page::List if liked => 5,
        Page::Settings => 7,
        Page::Account => 8,
        _ => 6,
    }
}

impl Rise {
    pub fn enter(&mut self, from: Page, to: Page, liked: bool) {
        let to_rank = rank(to, liked);
        let last = std::mem::replace(&mut self.last, to_rank);
        if from != to || to == Page::List {
            self.pending = true;
            self.side = if to_rank < last { -1. } else { 1. };
        }
    }

    pub(super) fn keyboard(&mut self, repeated: bool) {
        // A held shortcut must not stack entries or repeatedly bump
        // the page back to its start.
        let rising = DISTANCE * (1. - self.arrival.value()) > 1.;
        if self.pending && (repeated || rising) {
            self.finish();
        }
    }

    fn finish(&mut self) {
        self.pending = false;
        self.arrival.jump(true);
        self.ink.jump(true);
        self.translation.set([0.; 2]);
        self.opacity.set(1.);
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) {
    let hold = step(s, tx);
    if let Some(left) = hold {
        tx.wake_after_key(HOLD, Duration::from_secs_f64(left));
    } else if s.rise.timed {
        tx.cancel_wake(HOLD);
    }
    s.rise.timed = hold.is_some();
}

/// Move the page, or say how long it still waits for a held button.
fn step(s: &mut State, tx: &mut Tx) -> Option<f64> {
    if !s.rise.pending && !s.rise.arrival.moving() && !s.rise.ink.moving() {
        return None;
    }
    if s.hidden || s.page.is_stage() || menus::visible(s) {
        s.rise.finish();
        return None;
    }
    // With reduced motion the page fades in where it is.
    let reduced = s.wheel.reduced.get();
    let rise = &mut s.rise;
    let now = tx.clock();
    if std::mem::take(&mut rise.pending) {
        rise.arrival.jump(false);
        rise.ink.jump(false);
        rise.held = None;
    }
    // It may also be turned on while the page is under way.
    if reduced {
        rise.arrival.jump(true);
    }
    rise.ink.step(true, (&*tx).into());
    rise.opacity.set(rise.ink.value().max(LEAST));
    if rise.ink.moving() {
        tx.wake_after(Duration::ZERO);
    }
    // Wait out a held button. A row must not leave from under the pointer
    // between the press and its release.
    if !reduced && rise.button.get() {
        let left = LONGEST_HOLD - (now - *rise.held.get_or_insert(now));
        if left > 0. {
            rise.arrival.hold();
            return Some(left);
        }
    } else {
        rise.held = None;
    }
    rise.arrival.step(true, (&*tx).into());
    let left = DISTANCE * rise.side * (1. - rise.arrival.value());
    rise.translation.set([0., left]);
    if rise.arrival.moving() {
        tx.wake_after(Duration::ZERO);
    }
    None
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn page_rises_under_a_fixed_header_and_stops_for_reduced_motion() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let window = || {
        let state = crate::probe::start("home", true).unwrap();
        let mut rt = crate::shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
        rt.frame(0.);
        rt
    };
    let y = |rt: &Runtime<State>| rt.presented("page-content").unwrap().0[1];
    let on_time = {
        let mut rt = window();
        let top = y(&rt);
        rt.click("settings");
        rt.frame(1. / 60.);
        y(&rt) - top
    };
    assert!(on_time > 0. && on_time < DISTANCE, "{on_time} left");
    let mut rt = window();
    let top = y(&rt);
    let back = rt.presented("back").unwrap().0;
    rt.click("settings");
    assert_eq!(rt.state.page, Page::Settings);
    assert!((y(&rt) - top - DISTANCE).abs() < 0.1);
    // A late first frame costs no more of the way than one on time.
    rt.frame(0.25);
    let first = y(&rt) - top;
    assert!((first - on_time).abs() < 0.1, "{first} left, not {on_time}");
    rt.frame(0.05);
    let later = y(&rt) - top;
    assert!(later > 0. && later < 0.8 * first, "{later} left");
    assert_eq!(rt.presented("back").unwrap().0, back);
    rt.frame(0.45);
    assert_eq!(y(&rt), top);
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    rt.click("library");
    assert_eq!(rt.state.page, Page::Library);
    assert_eq!(y(&rt), top);
    assert!(!rt.state.rise.arrival.moving());
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_page_waits_for_a_held_button_and_goes_on_from_there() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let state = crate::probe::start("library", true).unwrap();
    let mut rt = crate::shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
    let y = |rt: &Runtime<State>| rt.presented("page-content").unwrap().0[1];
    let steps = |rt: &mut Runtime<State>, n: usize| {
        for _ in 0..n {
            rt.frame(1. / 60.);
        }
    };
    rt.frame(0.);
    let first = y(&rt);
    steps(&mut rt, 5);
    let (px, py) = rt.find("library-albums").unwrap();
    rt.pointer_down(px, py);
    let held = y(&rt);
    assert!(held < first && held > first - DISTANCE + 1., "{held}");
    steps(&mut rt, 20);
    assert_eq!(y(&rt), held);
    // Away from the button, so the release changes nothing else.
    rt.pointer_move(px, py + 300.);
    rt.pointer_up(px, py + 300.);
    rt.frame(0.2);
    assert!(
        (y(&rt) - held).abs() < 1.,
        "jumped from {held} to {}",
        y(&rt)
    );
    while rt.state.rise.arrival.moving() {
        steps(&mut rt, 1);
    }
    assert_eq!(y(&rt), first - DISTANCE);
    steps(&mut rt, 2);
    assert_eq!(rt.wake_deadline(), None, "the hold outlives the press");

    // A release the window never hears about.
    rt.state.rise.enter(Page::Home, Page::Library, false);
    rt.update(|_, _| ());
    steps(&mut rt, 5);
    rt.pointer_down(px, py);
    let held = y(&rt);
    assert!(held > first - DISTANCE + 1., "{held}");
    steps(&mut rt, 50);
    assert_eq!(y(&rt), held);
    steps(&mut rt, 45);
    assert_eq!(y(&rt), first - DISTANCE);
    assert!(!rt.state.rise.arrival.moving());
}
