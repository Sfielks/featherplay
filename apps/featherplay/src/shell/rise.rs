//! A page comes from the side that the chosen ground of the sidebar went to.
//! Page entry moves only the content. The header, scroll geometry and
//! player bar remain fixed. A live translation also moves hit testing
//! without asking the catalog to rebuild on each animation frame.
use std::{cell::Cell, rc::Rc, time::Duration};

use rune::{Live, Tx, WakeKey};

use crate::{
    Page, State, menus,
    ui::motion::{Arrival, Motion, speed},
};

const DISTANCE: f32 = 12.;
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
    /// Settings, or the music, taking the place of the other. The ink of all
    /// that is beside and over the page comes with it.
    pub(super) visit: Arrival,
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
            visit: Arrival::default(),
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
    /// `from` is the page of the library, which the song may cover.
    pub fn visit(&mut self, from: Page, to: Page) {
        if (to == Page::Settings) != (from == Page::Settings) {
            self.visit.start([0.; 2], speed::MARK);
        }
    }

    /// The page stands otherwise now, and its ink arrives.
    pub(super) fn appear(&mut self) {
        self.finish();
        self.visit.start([0.; 2], speed::MARK);
    }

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
            self.visit.land();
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
    if s.rise.visit.moving() {
        if s.hidden || s.wheel.reduced.get() {
            s.rise.visit.land();
        } else if s.rise.visit.step((&*tx).into()) {
            tx.wake_after(Duration::ZERO);
        }
    }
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
        // On a visit the page has the ink of all that comes with it.
        rise.ink.jump(rise.visit.moving());
        rise.held = None;
    }
    // It may also be turned on while the page is under way.
    if reduced {
        rise.arrival.jump(true);
    }
    rise.ink.step(true, (&*tx).into());
    rise.opacity.set(rise.ink.value().max(Arrival::LEAST));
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
fn page_rises_and_stops_for_reduced_motion() {
    use rune::{Runtime, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let window = || {
        let state = crate::probe::start("home", true).unwrap();
        crate::browse::tests::window(state, (1280., 800.))
    };
    let y = |rt: &Runtime<State>| rt.presented("page-content").unwrap().0[1];
    let on_time = {
        let mut rt = window();
        let top = y(&rt);
        rt.click("library");
        rt.frame(1. / 60.);
        y(&rt) - top
    };
    assert!(on_time > 0. && on_time < DISTANCE, "{on_time} left");
    let mut rt = window();
    let top = y(&rt);
    rt.click("library");
    assert_eq!(rt.state.page, Page::Library);
    assert!((y(&rt) - top - DISTANCE).abs() < 0.1);
    let head = rt.presented("page-header").unwrap().0;
    // A late first frame costs no more of the way than one on time.
    rt.frame(0.25);
    let first = y(&rt) - top;
    assert!((first - on_time).abs() < 0.1, "{first} left, not {on_time}");
    rt.frame(0.05);
    let later = y(&rt) - top;
    assert!(later > 0. && later < 0.8 * first, "{later} left");
    assert_eq!(rt.presented("page-header").unwrap().0, head);
    rt.frame(0.45);
    assert_eq!(y(&rt), top);
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    rt.click("back");
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(y(&rt), rt.presented("page-header").unwrap().0[3]);
    assert!(!rt.state.rise.arrival.moving());
    rt.click("settings");
    assert!(!rt.state.rise.visit.moving());
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn settings_and_its_sections_come_in_and_can_be_turned_round() {
    use rune::{Runtime, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let state = crate::probe::start("home", true).unwrap();
    let mut rt = crate::browse::tests::window(state, (1280., 800.));
    let y = |rt: &Runtime<State>, key: &str| rt.presented(key).unwrap().0[1];
    let (top, player) = (
        y(&rt, "page-content"),
        rt.presented("player-bar").unwrap().0,
    );
    // By hand, since a click plays its movement to the end.
    let press = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
    };
    press(&mut rt, "settings");
    assert_eq!(rt.state.page, Page::Settings);
    let moved = y(&rt, "page-content");
    assert_eq!(
        rt.presented("player-bar").unwrap().0,
        player,
        "the player stays"
    );
    rt.frame(0.6);
    let there = y(&rt, "page-content");
    assert!(
        moved > there + 4. && moved < there + DISTANCE,
        "{moved} {there}"
    );
    assert!(!rt.animating());

    press(&mut rt, "preferences-tab-4");
    let below = y(&rt, "preferences-section");
    // Turned round on its way, it goes on from where it is.
    press(&mut rt, "preferences-tab-3");
    let turned = y(&rt, "preferences-section");
    rt.frame(0.6);
    let there = y(&rt, "preferences-section");
    press(&mut rt, "preferences-tab-2");
    let above = y(&rt, "preferences-section");
    rt.frame(0.6);
    assert!(
        below > there + 2. && above < there - 2.,
        "{below} {above} {there}"
    );
    assert!(turned > there && turned < below, "{below} {turned} {there}");
    assert!(!rt.animating(), "nothing moves at rest");

    press(&mut rt, "back");
    let moved = y(&rt, "page-content");
    rt.frame(0.6);
    assert_eq!(rt.state.page, Page::Home);
    assert!(
        moved < top - 2. && y(&rt, "page-content") == top,
        "{moved} {top}"
    );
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

#[cfg(all(test, feature = "probe"))]
#[test]
fn arrival_starts_from_zero_instead_of_jumping_four_frames_at_240hz() {
    use rune::{Runtime, tooling::HeadlessScopeGuard};

    const FRAME: f64 = 1. / 240.;
    let _scope = HeadlessScopeGuard::enter();
    let state = crate::probe::start("library", true).unwrap();
    let mut rt = crate::browse::tests::window(state, (1280., 800.));
    rt.frame(0.5);
    let click = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.);
    };

    // Entering Settings triggers Arrival::start via s.rise.visit.
    click(&mut rt, "settings");
    assert_eq!(rt.state.page, Page::Settings);
    let f0 = rt.presented("page-over").unwrap().1;
    assert!(f0 <= 0.01, "page-over jumped on frame 0: {f0}");
    rt.frame(FRAME);
    let f1 = rt.presented("page-over").unwrap().1;
    assert!(
        f1 > f0 && f1 < 0.05,
        "page-over first 240 Hz step out of range: {f0} -> {f1}"
    );

    // Switching Settings sections also uses Arrival::start.
    rt.frame(0.6);
    click(&mut rt, "preferences-tab-4");
    let sf0 = rt.presented("preferences-section").unwrap().1;
    assert!(sf0 <= 0.01, "preferences-section jumped on frame 0: {sf0}");
    rt.frame(FRAME);
    let sf1 = rt.presented("preferences-section").unwrap().1;
    assert!(
        sf1 > sf0 && sf1 < 0.05,
        "preferences-section first 240 Hz step out of range: {sf0} -> {sf1}"
    );
}
