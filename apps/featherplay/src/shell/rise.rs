//! Page entry moves only the content. The header, scroll geometry and
//! player bar remain fixed. A live translation also moves hit testing
//! without asking the catalog to rebuild on each animation frame.
use rune::{Live, Tx};

use crate::{Page, State, menus, ui::motion::EASE_OUT};

const TIME: f64 = 0.2;
const DISTANCE: f32 = 8.;

pub(crate) struct Rise {
    pub(super) translation: Live<[f32; 2]>,
    pending: bool,
    start: Option<f64>,
}

impl Default for Rise {
    fn default() -> Self {
        Self {
            translation: Live::new([0.; 2]),
            pending: false,
            start: None,
        }
    }
}

impl Rise {
    pub fn enter(&mut self, from: Page, to: Page) {
        if from != to || to == Page::List {
            self.pending = true;
        }
    }

    pub(super) fn keyboard(&mut self, repeated: bool) {
        // A held shortcut must not stack entries or repeatedly bump
        // the page back down eight points.
        if self.pending && (repeated || self.start.is_some()) {
            self.finish();
        }
    }

    fn finish(&mut self) {
        self.pending = false;
        self.start = None;
        self.translation.set([0.; 2]);
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) {
    if !s.rise.pending && s.rise.start.is_none() {
        return;
    }
    if s.hidden || s.wheel.reduced.get() || s.page.is_stage() || menus::visible(s) {
        s.rise.finish();
        return;
    }
    let rise = &mut s.rise;
    let now = tx.clock();
    if std::mem::take(&mut rise.pending) {
        rise.start = Some(now);
    }
    if let Some(start) = rise.start {
        let t = (now - start) / TIME;
        if t >= 1. {
            rise.finish();
        } else {
            rise.translation
                .set([0., DISTANCE * (1. - EASE_OUT.eval(t as f32))]);
            tx.wake_after(std::time::Duration::ZERO);
        }
    }
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn page_rises_under_a_fixed_header_and_stops_for_reduced_motion() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let state = crate::probe::start("home", true).unwrap();
    let mut rt = crate::shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    let y = |rt: &Runtime<State>| rt.presented("page-content").unwrap().0[1];
    let top = y(&rt);
    let search = rt.presented("search").unwrap().0;
    rt.click("settings");
    assert_eq!(rt.state.page, Page::Settings);
    assert!((y(&rt) - top - DISTANCE).abs() < 0.1);
    rt.frame(TIME / 4.);
    let expected = top + DISTANCE * (1. - EASE_OUT.eval(0.25));
    assert!((y(&rt) - expected).abs() < 0.1);
    assert_eq!(rt.presented("search").unwrap().0, search);
    rt.frame(0.16);
    assert_eq!(y(&rt), top);
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    rt.click("library");
    assert_eq!(rt.state.page, Page::Library);
    assert_eq!(y(&rt), top);
    assert!(rt.state.rise.start.is_none());
}
