//! A middle press chooses one list and, on Home, possibly one shelf.
//! Keep that choice even when the pointer leaves the list to steer it.

use std::{cell::Cell, rc::Rc, time::Duration};

use rune::{Color, El, PointerButton, Tx, WindowPointerKind};

use crate::{State, account, chrome, controls, menus};

type Rail = Rc<dyn Fn(&mut State, f32) -> (bool, bool)>;

struct Press {
    at: [f32; 2],
    rail: Option<Rail>,
    frame: u64,
}

struct Anchor {
    press: Press,
    list: String,
    last: Option<f64>,
}

#[derive(Default)]
pub(super) struct Middle {
    pub(super) pointer: Rc<Pointer>,
    pending: Option<Press>,
    anchor: Option<Anchor>,
    #[cfg(any(test, not(feature = "probe")))]
    consumed: Option<PointerButton>,
}

impl Middle {
    pub(super) fn active(&self) -> bool {
        self.anchor.is_some()
    }

    pub(super) fn moving(&self) -> bool {
        self.active() && self.pointer.speed.get() != [0., 0.]
    }

    pub(super) fn stop(&mut self) {
        self.anchor = None;
        self.pointer.origin.set(None);
        self.pointer.speed.set([0., 0.]);
    }
}

#[derive(Default)]
pub(super) struct Pointer {
    origin: Cell<Option<([f32; 2], bool)>>,
    speed: Cell<[f32; 2]>,
}

impl Pointer {
    // Only the transition from rest needs to start the redraw loop.
    pub(super) fn observe(&self, kind: WindowPointerKind, [x, y]: [f32; 2]) -> bool {
        let Some(([ox, oy], rail)) = self.origin.get() else {
            return false;
        };
        match kind {
            WindowPointerKind::Move => {
                let mut speed = velocity(x - ox, y - oy);
                if !rail {
                    speed[0] = 0.;
                }
                self.speed.replace(speed) == [0., 0.] && speed != [0., 0.]
            }
            WindowPointerKind::Down | WindowPointerKind::Scroll => {
                self.origin.set(None);
                true
            }
            _ => false,
        }
    }
}

// Rune offsets increase toward the bottom and right. Steer on the dominant
// axis only, so horizontal travel along a shelf cannot nudge the page.
fn velocity(x: f32, y: f32) -> [f32; 2] {
    let horizontal = x.abs() > y.abs();
    let delta = if horizontal { x } else { y };
    let d = (delta.abs() - 9.).max(0.);
    let speed = delta.signum() * (d * (4. + 0.045 * d)).min(2400.);
    if horizontal { [speed, 0.] } else { [0., speed] }
}

fn allowed(s: &State, y: f32, tx: &Tx) -> bool {
    (chrome::HEIGHT..s.wheel.bar_top.get()).contains(&y)
        && !s.hidden
        && !s.confirm_close
        && !s.sidebar.open
        && !menus::visible(s)
        && !controls::busy(s)
        && !account::pending(s)
        && tx.focused() != Some("search")
}

pub(crate) fn root(root: El, s: &State, width: f32) -> El {
    // The passive observer supplies the coordinates, never the hit test.
    // Rune offers Linux primary selection paste before bubbling on_button.
    let root = root
        .on_any_press(|s: &mut State, button, p, tx| {
            controls::pressed(s, [p.window_x, p.window_y]);
            let start = button == PointerButton::Middle
                && !s.wheel.middle.active()
                && allowed(s, p.window_y, tx);
            s.wheel.middle.pending = start.then(|| Press {
                at: [p.window_x, p.window_y],
                rail: None,
                frame: tx.frame_id(),
            });
            if s.wheel.middle.active() {
                s.wheel.middle.stop();
            } else {
                tx.live_only();
            }
        })
        .on_button(|s: &mut State, button, tx| {
            if button != PointerButton::Middle {
                return false;
            }
            // Suppress Rune's default autoscroll outside eligible lists.
            s.wheel.middle.pending = None;
            tx.live_only();
            true
        });
    let Some(anchor) = &s.wheel.middle.anchor else {
        return root;
    };
    let [x, y] = anchor.press.at;
    let t = &s.theme;
    let (fill, edge) = if t.themed {
        (t.raised, t.dim)
    } else if t.dark {
        (Color::srgb(0x1F1F1F), Color::srgb(0x909090))
    } else {
        (Color::srgb(0xFFFFFF), Color::srgb(0x6B6B6B))
    };
    static GLYPH: rune::Icon = rune::Icon {
        name: "featherplay-autoscroll",
        view: 20.,
        body: r#"<path fill="currentColor" d="M7 5L10 1L13 5Z M7 15L10 19L13 15Z M5 7L1 10L5 13Z M15 7L19 10L15 13Z"/><circle fill="currentColor" cx="10" cy="10" r="2"/>"#,
    };
    root.child(
        rune::row()
            .key("autoscroll-marker")
            .absolute((x - 15.).clamp(0., (width - 30.).max(0.)), y - 15.)
            .size(30., 30.)
            .center()
            .radius(15.)
            .fill(fill)
            .border(1., edge)
            .wheel_passes_below()
            .child(rune::icon(&GLYPH, 20.).color(t.text)),
    )
}

pub(crate) fn rail(view: El, shift: impl Fn(&mut State, f32) -> (bool, bool) + 'static) -> El {
    let shift: Rail = Rc::new(shift);
    view.on_button(move |s: &mut State, button, _| {
        if button == PointerButton::Middle
            && let Some(p) = &mut s.wheel.middle.pending
        {
            p.rail = Some(shift.clone());
        }
        false // The containing list owns vertical travel.
    })
}

pub(super) fn list(view: El, key: &str) -> El {
    let key = key.to_owned();
    view.on_button(move |s: &mut State, button, tx| {
        if button != PointerButton::Middle {
            return false;
        }
        if let Some(press) = s.wheel.middle.pending.take()
            && press.frame == tx.frame_id()
        {
            s.wheel.stop();
            s.wheel.rested();
            tx.stop_scroll(&key);
            s.wheel
                .middle
                .pointer
                .origin
                .set(Some((press.at, press.rail.is_some())));
            s.wheel.middle.anchor = Some(Anchor {
                press,
                list: key.clone(),
                last: None,
            });
        } else {
            tx.live_only();
        }
        true
    })
}

// Never repay a stalled frame with a jump through the list.
fn step_time(last: &mut Option<f64>, now: f64) -> f32 {
    let previous = last.replace(now).unwrap_or(now);
    (now - previous).clamp(0., 0.05) as f32
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(anchor) = &s.wheel.middle.anchor else {
        return false;
    };
    if s.wheel.middle.pointer.origin.get().is_none() || !allowed(s, anchor.press.at[1], tx) {
        s.wheel.middle.stop();
        return true;
    }
    let [vx, vy] = s.wheel.middle.pointer.speed.get();
    let anchor = s.wheel.middle.anchor.as_mut().unwrap();
    if vy == 0. && vx == 0. {
        anchor.last = None;
        return false;
    }
    tx.wake_after(Duration::ZERO);
    let dt = step_time(&mut anchor.last, tx.clock());
    if dt == 0. {
        return false;
    }
    if vx != 0.
        && let Some(shift) = anchor.press.rail.clone()
    {
        let (moved, layout) = shift(s, vx * dt);
        if !moved {
            s.wheel.middle.pointer.speed.set([0., 0.]);
        }
        return layout;
    }
    let key = anchor.list.clone();
    let dy = vy * dt;
    super::manual_scroll(s, &key, tx);
    tx.scroll_by_f64(&key, None, Some(f64::from(dy)));
    // A clamped list needs no more frames until the next pointer move.
    // Keep the marker armed, just as when resting over its center.
    tx.read_scroll_offset(key, |s: &mut State, pos, tx| {
        let pointer = &s.wheel.middle.pointer;
        let dy = pointer.speed.get()[1];
        if pos
            .is_none_or(|p| (dy < 0. && p.offset[1] <= 0.) || (dy > 0. && p.offset[1] >= p.max[1]))
        {
            pointer.speed.set([0., 0.]);
        }
        tx.live_only();
    });
    false
}

// The cancelling click must not play the song underneath. Native hosts can
// consume it before widget routing, including its matching release.
#[cfg(any(test, not(feature = "probe")))]
pub(crate) fn event(s: &mut State, event: &rune::WindowEvent, tx: &mut Tx) -> bool {
    use rune::{LogicalKey, WindowEvent};
    let middle = &mut s.wheel.middle;
    if let WindowEvent::PointerButton {
        button, pressed, ..
    } = event
        && middle.consumed == Some(*button)
    {
        middle.consumed = None;
        if !pressed {
            tx.live_only();
            return true;
        }
    }
    if !middle.active() {
        // Consume both edges. Like Alt+Left/Right, a release navigates once,
        // even when the press began outside the window.
        let WindowEvent::PointerButton {
            button: button @ (PointerButton::Back | PointerButton::Forward),
            pressed,
            ..
        } = event
        else {
            return false;
        };
        if *pressed || !s.ready() || s.confirm_close || crate::controls::busy(s) {
            tx.live_only();
        } else if *button == PointerButton::Back {
            s.back();
        } else if !crate::menus::visible(s) {
            s.forward();
        }
        return true;
    }
    let consume = match event {
        WindowEvent::PointerButton {
            button,
            pressed: true,
            ..
        } => {
            middle.consumed = Some(*button);
            true
        }
        WindowEvent::Key(key) if matches!(&key.logical_key, LogicalKey::Named(k) if k == "Escape") => {
            true
        }
        WindowEvent::PointerLeft { .. }
        | WindowEvent::Wheel { .. }
        | WindowEvent::Focused(false)
        | WindowEvent::Resized { .. }
        | WindowEvent::ScaleFactorChanged { .. }
        | WindowEvent::Occluded(true) => false,
        _ => return false,
    };
    if consume {
        middle.stop();
    } else {
        middle.pointer.origin.set(None);
        tx.request_poll();
    }
    consume
}

#[test]
fn rests_and_accelerates_on_one_axis() {
    assert_eq!(velocity(8., -9.), [0., 0.]);
    let slow = velocity(4., 25.);
    assert!(slow[0] == 0. && slow[1] > 0.);
    assert!(velocity(2., 100.)[1] > slow[1]);
    assert_eq!(velocity(-25., 6.), [-slow[1], 0.]);
    assert_eq!(velocity(25., 25.), slow);
    assert_eq!(velocity(0., -2000.), [0., -2400.]);
    let mut last = None;
    assert_eq!(step_time(&mut last, 1.), 0.);
    assert_eq!(step_time(&mut last, 2.), 0.05);
    assert_eq!(step_time(&mut last, 2.01), 0.01);
}

#[cfg(feature = "probe")]
#[test]
fn middle_click_scrolls_the_original_list_even_over_the_bar() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("long-playlist", true).unwrap();
    let mut rt = crate::shell::app(s).headless_runtime((1100., 800.), Env::new(true, 1.));
    rt.frame(0.);
    let click = |rt: &mut Runtime<State>, y| {
        rt.pointer_move(490., y);
        rt.button_down(490., y, PointerButton::Middle);
        rt.button_up(490., y, PointerButton::Middle);
        rt.frame(0.);
    };
    // Let the page finish its eight-point entrance.
    rt.frame(0.02);
    rt.frame(0.5);
    click(&mut rt, 760.);
    assert!(!rt.state.wheel.middle.active());
    click(&mut rt, 410.);
    assert!(rt.find("autoscroll-marker").is_some());
    assert!(rt.state.wheel.held());
    let key = rt.state.wheel.middle.anchor.as_ref().unwrap().list.clone();
    assert!(key.starts_with("browse-"));
    let [_, top, _, height] = rt.presented(&key).unwrap().0;
    assert_eq!(
        top + height,
        rt.presented("player-bar").unwrap().0[1],
        "rows must reach the top of the player bar before being clipped"
    );
    let y = |rt: &Runtime<State>| rt.scroll_offset_f64(&key).unwrap().1;
    let start = y(&rt);
    rt.pointer_move(487., 419.);
    rt.frame(1.);
    assert_eq!(y(&rt), start);
    rt.pointer_move(490., 760.);
    rt.frame(0.);
    rt.frame(0.05);
    assert!((y(&rt) - start - 120.).abs() < 0.01, "{}", y(&rt));
    rt.pointer_move(490., 410.);
    rt.frame(0.1);
    let stopped = y(&rt);
    rt.frame(1.);
    assert_eq!(y(&rt), stopped);
    assert!(rt.state.wheel.held());
    assert!(!rt.state.wheel.scrolling(), "resting in the dead zone");
    rt.frame(0.5);
    assert_eq!(rt.wake_deadline(), None, "no periodic prepare while idle");
    rt.pointer_move(490., 10.);
    rt.frame(0.);
    for _ in 0..10 {
        rt.frame(0.05);
    }
    assert_eq!(y(&rt), 0.);
    assert!(rt.state.wheel.held());
    assert!(!rt.state.wheel.scrolling(), "the upper edge is at rest");
    rt.frame(0.5);
    assert_eq!(rt.wake_deadline(), None);
    rt.pointer_move(490., 760.);
    rt.frame(0.);
    rt.frame(0.05);
    assert!(y(&rt) > 0., "steering away must wake the list");
    click(&mut rt, 410.);
    assert!(rt.find("autoscroll-marker").is_none());
    assert!(!rt.state.wheel.held());
    click(&mut rt, 410.);
    assert!(rt.state.wheel.middle.active());
    // Headless input skips native interception. Exercise both halves of
    // the click the host must consume to avoid playing the song underneath.
    for pressed in [true, false] {
        let button = rune::WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed,
            position: Some((490., 410.)),
            mods: rune::Mods::default(),
        };
        rt.update(|s, tx| assert!(event(s, &button, tx)));
        rt.frame(0.);
        assert!(!rt.state.wheel.middle.active());
    }
    assert!(rt.find("autoscroll-marker").is_none());
    click(&mut rt, 410.);
    assert!(rt.state.wheel.middle.active());
    rt.update(|s, _| s.navigate(crate::Page::Home));
    rt.frame(0.);
    assert!(!rt.state.wheel.middle.active());
}

#[cfg(feature = "probe")]
#[test]
fn middle_click_steers_the_shelf_without_moving_the_page_until_a_wheel_turn() {
    use rune::{Env, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("home", true).unwrap();
    let mut rt = crate::shell::app(s).headless_runtime((980., 1440.), Env::new(true, 1.));
    rt.frame(0.);
    // The demo album shelf has six cards, more than fit here.
    let (x, y) = rt.find("home-card-2-0").unwrap();
    rt.pointer_move(x, y);
    rt.button_down(x, y, PointerButton::Middle);
    rt.button_up(x, y, PointerButton::Middle);
    rt.frame(0.);
    rt.pointer_move(x + 300., y - 150.);
    rt.frame(0.);
    rt.frame(0.025);
    let dx = x - rt.find("home-card-2-0").unwrap().0;
    assert!((dx - 60.).abs() < 0.1, "{dx}");
    assert_eq!(rt.scroll_offset_f64("home-feed").unwrap().1, 0.);
    rt.wheel_event(rune::WheelEvent::new(0., -60.).at(x, y));
    rt.frame(0.);
    assert!(!rt.state.wheel.middle.active());
}
