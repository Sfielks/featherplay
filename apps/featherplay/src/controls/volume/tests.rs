use rune::{
    Cursor, Env, KeyEvent, Mods, Runtime, TouchPhase, WheelEvent, tooling::HeadlessScopeGuard,
};

use super::hand::{BUTTON, SLIDER};
use super::*;

fn window() -> Runtime<State> {
    let mut s = crate::probe::start("still-home", true).unwrap();
    s.settings.volume_step = 5;
    s.player.as_mut().unwrap().volume = 0.5;
    let mut rt = crate::shell::app(s).headless_runtime((1100., 680.), Env::new(true, 1.));
    rt.frame(0.);
    rt.settle_all();
    rt
}

#[derive(Clone, Copy)]
enum Do {
    Over,
    Away,
    /// A click on the button.
    Press,
    /// Take the button this far, and hold it there.
    Pull(f32, f32),
    /// Let it go there.
    LetGo(f32, f32),
    /// A finger, on the button for this long or beside the bar's buttons.
    Finger(f64),
    Beside,
    Wheel(f32),
    Focus,
    Key(fn() -> KeyEvent),
    /// Take the slider at this share of its line.
    Grab(f32),
    Wait(f64),
}

fn run(rt: &mut Runtime<State>, step: Do) {
    let (x, y) = rt.find(BUTTON).unwrap();
    match step {
        Do::Over => rt.pointer_move(x, y),
        Do::Away => rt.pointer_move(500., 300.),
        Do::Press => {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }
        Do::Pull(dx, dy) => {
            rt.pointer_down(x, y);
            rt.pointer_move(x + dx, y + dy);
        }
        Do::LetGo(dx, dy) => rt.pointer_up(x + dx, y + dy),
        Do::Finger(time) => {
            let now = rt.clock();
            rt.touch(1, TouchPhase::Started, x, y, now);
            run(rt, Do::Wait(time));
            rt.touch(1, TouchPhase::Ended, x, y, now + time);
        }
        Do::Beside => {
            let now = rt.clock();
            rt.touch(1, TouchPhase::Started, 550., 676., now);
            rt.touch(1, TouchPhase::Ended, 550., 676., now);
        }
        Do::Wheel(by) => rt.wheel_event(WheelEvent::new(0., by).precise(true).at(x, y)),
        Do::Focus => rt.update(|_, tx| tx.focus(BUTTON, true)),
        Do::Key(event) => {
            rt.key(event());
            rt.key_up(event());
        }
        Do::Grab(at) => {
            let [x, y, w, h] = rt.presented(SLIDER).unwrap().0;
            // Its lower end lies 10 above the foot, and the line is 140 long.
            let (x, y) = (x + w * 0.5, y + h - 10. - at * 140.);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
        }
        Do::Wait(time) => {
            for _ in 0..(time / 0.05).round() as usize {
                rt.frame(0.05);
            }
        }
    }
    rt.frame(0.);
}

#[test]
fn the_capsule_opens_stays_and_closes_by_what_the_hand_does() {
    use Do::{Away, Beside, Finger, Focus, Grab, LetGo, Over, Press, Pull, Wait, Wheel};
    const UP: Do = Do::Key(|| rune::Key::Up.into());
    const SMALL: Do = Do::Key(|| KeyEvent {
        key: rune::Key::Up,
        mods: Mods::SHIFT,
    });
    const PAGE: Do = Do::Key(|| rune::Key::PageDown.into());
    const TAB: Do = Do::Key(|| rune::Key::Tab.into());
    const ESCAPE: Do = Do::Key(|| rune::Key::Escape.into());
    const ENTER: Do = Do::Key(|| rune::Key::Enter.into());
    const NONE: Option<&str> = None;
    type Case = (
        &'static str,
        &'static [Do],
        bool,
        (u8, bool),
        Option<&'static str>,
    );
    // What the hand does, whether the capsule is open after it, the level that
    // shows and whether it is muted, and what has the focus.
    #[rustfmt::skip]
    let cases: &[Case] = &[
        ("passes", &[Over, Wait(0.2), Away, Wait(0.5)], false, (50, false), NONE),
        ("rests", &[Over, Wait(0.3)], true, (50, false), NONE),
        ("has just left", &[Over, Wait(0.3), Away, Wait(0.35)], true, (50, false), NONE),
        ("has left", &[Over, Wait(0.3), Away, Wait(0.45)], false, (50, false), NONE),
        ("mutes", &[Over, Press], true, (50, true), NONE),
        ("mutes twice", &[Over, Press, Press], true, (50, false), NONE),
        ("wheels", &[Over, Wheel(60.), Away, Wait(1.4)], true, (55, false), NONE),
        ("has wheeled", &[Over, Wheel(60.), Away, Wait(1.8)], false, (55, false), NONE),
        ("pulls to the right", &[Over, Pull(29., 9.), LetGo(29., 9.)], true, (70, false), NONE),
        ("pulls up out of a mute", &[Over, Press, Pull(3., -29.), LetGo(3., -29.)], true, (70, false), NONE),
        ("gives a pull up", &[Over, Pull(-29., 0.), ESCAPE, LetGo(0., 0.)], true, (50, false), NONE),
        ("gives one up in a mute", &[Over, Press, Pull(29., 0.), ESCAPE, LetGo(0., 0.)], true, (50, true), NONE),
        ("taps with a finger", &[Finger(0.1), Wait(2.)], true, (50, true), NONE),
        ("rests a finger", &[Finger(0.4), Wait(2.)], true, (50, false), NONE),
        ("taps beside it", &[Finger(0.4), Beside], false, (50, false), NONE),
        ("comes by the keyboard", &[Focus, Wait(2.)], true, (50, false), Some(BUTTON)),
        ("goes in", &[Focus, TAB, SMALL, PAGE, Wait(2.)], true, (41, false), Some(SLIDER)),
        ("goes on", &[Focus, TAB, TAB, Wait(0.1)], false, (50, false), Some("bar-lyrics")),
        ("escapes", &[Focus, TAB, ESCAPE, Wait(0.3)], false, (50, false), Some(BUTTON)),
        ("steps out of a mute", &[Focus, ENTER, UP], true, (5, false), Some(BUTTON)),
        ("holds the line", &[Over, Wait(0.6), Grab(0.8), Wait(2.)], true, (80, false), NONE),
        ("gives a drag up", &[Over, Wait(0.6), Grab(0.8), ESCAPE], true, (50, false), NONE),
    ];
    let _scope = HeadlessScopeGuard::enter();
    for &(what, steps, open, level, focus) in cases {
        let mut rt = window();
        for &step in steps {
            run(&mut rt, step);
        }
        let s = &rt.state;
        assert_eq!(s.controls.volume_popup.open(), open, "{what}");
        let shows = (sliders::kept(s) * 100.).round() as u8;
        assert_eq!((shows, sliders::muted(s)), level, "{what}");
        // No pointer lies over the number while a hand moves it.
        let hidden = rt.cursor() == Cursor::Hidden;
        assert_eq!(hidden, s.controls.volume_drag.is_some(), "{what}");
        if focus.is_some() {
            assert_eq!(rt.presented_focus_key(), focus, "{what}");
        }
    }
}

/// There is a view when it starts, when it turns and when it has gone. The
/// frames between them only move what the last view drew. The number is at a
/// new level at once, and the knob on its way there.
#[test]
fn the_capsule_moves_without_a_new_view() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window();
    let views = |rt: &mut Runtime<State>, frames: usize| {
        let before = rt.stats.commits;
        for _ in 0..frames {
            rt.frame(1. / 60.);
        }
        rt.stats.commits - before
    };
    // The covers of the page come from other threads.
    let mut quiet = 0;
    for _ in 0..500 {
        let still = views(&mut rt, 1) == 0 && crate::art::perf_ready(&rt.state);
        quiet = if still { quiet + 1 } else { 0 };
        if quiet == 40 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(quiet, 40);
    // Whatever the controller says builds a view, whenever it comes.
    let (_controller, silence) = std::sync::mpsc::channel();
    rt.state.transport.events = silence;
    run(&mut rt, Do::Focus);
    let line = rt.presented(SLIDER).unwrap().0;
    assert_eq!(views(&mut rt, 5), 0);
    let half = rt.state.controls.volume_popup.opening().at()[0];
    assert!(half > 0.1 && half < 0.99, "{half}");
    assert_eq!(rt.presented(SLIDER).unwrap().0, line);
    rt.key(rune::Key::Escape.into());
    rt.frame(0.);
    assert_eq!(views(&mut rt, 3), 0);
    assert!(rt.state.controls.volume_popup.opening().at()[0] < half);
    assert!(views(&mut rt, 30) <= 1);
    assert!(rt.find(SLIDER).is_none());

    run(&mut rt, Do::Over);
    run(&mut rt, Do::Wait(0.6));
    // The wheel leads to 55 in its own time.
    let (x, y) = rt.find(BUTTON).unwrap();
    rt.wheel_event(WheelEvent::new(0., 60.).ticks(Some(1.)).at(x, y));
    rt.frame(1. / 60.);
    let elements = rt.elements();
    let mut told = elements.iter().filter(|e| e.path.contains(SLIDER));
    assert!(told.any(|e| e.text.as_deref() == Some("55")));
    let knob = rt.state.controls.level.value();
    assert!(knob < 0.54, "{knob}");
    for _ in 0..30 {
        rt.frame(1. / 60.);
    }
    assert_eq!(rt.state.controls.level.value(), sliders::level(&rt.state));
    // Mute crosses over in the same view. The knob stays.
    run(&mut rt, Do::Press);
    assert_eq!(views(&mut rt, 2), 0);
    let off = rt.state.controls.off.value();
    assert!(off > 0. && off < 1., "{off}");
    assert_eq!(rt.state.controls.level.value(), sliders::kept(&rt.state));
}

/// The player answers a mute after the hand has gone on. That is news of the mute, and
/// not of the level that was set since.
#[test]
fn a_late_answer_leaves_the_newer_level_alone() {
    use featherplay_controller::controller::UiEvent;
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window();
    let (_none, silence) = std::sync::mpsc::channel();
    let held = std::mem::replace(&mut rt.state.transport.events, silence);
    let answer = |level: f32| {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < end {
            if let Ok(UiEvent::Player(p)) = held.recv_timeout(std::time::Duration::from_millis(50))
                && (p.volume * 100.).round() == level
            {
                return UiEvent::Player(p);
            }
        }
        panic!("the player never said {level}");
    };
    run(&mut rt, Do::Press);
    let mute = answer(0.);
    run(&mut rt, Do::Focus);
    run(&mut rt, Do::Key(|| rune::Key::Up.into()));
    assert_eq!(sliders::level(&rt.state), 0.05);
    rt.update(|s, _| s.event(mute));
    assert_eq!(sliders::level(&rt.state), 0.05);
    assert!(!sliders::muted(&rt.state));
    // The one to this level, and what others set later, count.
    run(&mut rt, Do::Wait(1.2));
    let mut last = answer(5.);
    if let UiEvent::Player(p) = &mut last {
        p.volume = 0.3;
    }
    rt.update(|s, _| s.event(last));
    assert_eq!(sliders::level(&rt.state), 0.3);
}
