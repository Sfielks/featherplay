//! What moves in Settings, with the movement on.

use super::*;

const FRAME: f64 = 1. / 60.;

fn moving(tab: Tab, set: impl FnOnce(&mut State)) -> Runtime<State> {
    let mut rt = window(|s| {
        s.settings.reduce_motion = ReduceMotion::Off;
        s.preferences.tab = tab;
        set(s);
    });
    // The page comes in by itself first, and `frame` does not count that.
    for _ in 0..60 {
        rt.frame(FRAME);
    }
    while rt.frame(FRAME) {}
    rt
}

/// A press while something moves. `click` would let it come to rest first.
fn tap(rt: &mut Runtime<State>, key: &str) {
    let [x, y, w, h] = rt.presented(key).unwrap().0;
    let (x, y) = (x + w / 2., y + h / 2.);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
}

/// The arrow turns back while the list goes, whatever closes it.
#[test]
fn an_arrow_turns_back_with_its_list() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = moving(Tab::General, |_| {});
    let turned = |rt: &Runtime<State>| {
        let pose = rt.presented_pose("pref-Language/arrow").unwrap();
        pose.rotation().abs() / std::f32::consts::PI
    };
    for how in ["outside", "after the press", "answer"] {
        tap(&mut rt, "pref-Language");
        while rt.frame(FRAME) {}
        assert!((turned(&rt) - 1.).abs() < 0.01, "{}", turned(&rt));
        match how {
            "outside" => {
                rt.pointer_down(640., 8.);
                rt.pointer_up(640., 8.);
            }
            // In a window the list is closed by a poll that no input belongs to.
            "after the press" => rt.update(|s, tx| {
                s.post().send(form::close_list);
                tx.live_only();
            }),
            _ => tap(&mut rt, "pref-Language-1"),
        }
        let mut between = 0;
        while rt.frame(FRAME) {
            between += usize::from((0.1..0.9).contains(&turned(&rt)));
        }
        assert!(between > 1, "{how}: {between} frames on the way");
        assert!(turned(&rt) < 0.01, "{}", turned(&rt));
    }
}

#[test]
fn a_list_dismissed_while_opening_returns_focus_and_takes_no_press() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = moving(Tab::General, |_| {});
    let button = "pref-Language";
    for frames in [5, 10, 60] {
        tap(&mut rt, button);
        for _ in 0..frames {
            rt.frame(FRAME);
        }
        let [x, y, w, h] = rt.presented("pref-Language-1").unwrap().0;
        rt.pointer_down(640., 8.);
        rt.pointer_up(640., 8.);
        // The modal posts the dismissal. Check the first frame that applies it.
        for _ in 0..3 {
            rt.frame(FRAME);
            if rt.state.preferences.dropdown.is_none() {
                break;
            }
        }
        assert!(rt.state.preferences.dropdown.is_none());
        let leaving = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(form::LIST) && e.exiting)
            .unwrap_or_else(|| panic!("list vanished after {frames} frames"));
        assert!(leaving.opacity * leaving.layer_opacity > 0.);
        let hit =
            rt.core()
                .element_at_with(x + w / 2., y + h / 2., rune::Pick::new().interactive(true));
        assert!(!hit.is_some_and(|e| e.path.contains("pref-Language-1")));
        while rt.frame(FRAME) {}
        assert_eq!(rt.presented_focus_key(), Some(button));
        assert!(
            rt.elements()
                .iter()
                .all(|e| e.key.as_deref() != Some(form::LIST))
        );
    }

    // Escape closes it as well, and it goes in the same way.
    tap(&mut rt, button);
    settle(&mut rt);
    assert!(rt.find(form::LIST).is_some());
    rt.key(Key::Escape.into());
    rt.key_up(Key::Escape.into());
    rt.frame(FRAME);
    assert!(rt.state.preferences.dropdown.is_none());
    assert_eq!(rt.presented_focus_key(), Some(button));
    while rt.frame(FRAME) {}
    assert!(rt.presented(form::LIST).is_none());
}

#[test]
fn the_keys_stay_while_their_group_closes_and_turn_from_where_they_are() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = moving(Tab::Keyboard, |s| {
        s.settings.hotkeys = Some(editor::default_keys());
    });
    let switch = "pref-Global hotkeys";
    let below = row("Quick search from anywhere");
    let at = |rt: &Runtime<State>| rt.presented(&below).unwrap().0[1];
    let open = at(&rt);
    let all = open - rt.presented(&row("Play or pause")).unwrap().0[1];
    assert!(all > 100.);
    let next = row("Next");
    let read = |rt: &Runtime<State>| {
        let said = format!("{:?}", rt.accessibility_tree());
        said.matches("Previous").count()
    };
    let every = read(&rt);
    let tall = |rt: &Runtime<State>| rt.presented(&next).unwrap().0[3];
    let whole = tall(&rt);
    let quick = |rt: &Runtime<State>| {
        let tree = rt.accessibility_tree();
        let mut nodes = tree.nodes.iter().map(|(_, node)| node);
        let key = nodes.find(|node| node.author_id() == Some("pref-Quick search"));
        key.unwrap().value().map(str::to_owned)
    };
    assert_eq!(quick(&rt).as_deref(), Some(Settings::QUICK_SEARCH_KEY));

    tap(&mut rt, switch);
    let mut now = open;
    for _ in 0..60 {
        rt.frame(FRAME);
        let then = at(&rt);
        assert!(
            then <= now + 0.5 && now - then < all * 0.3,
            "{now} to {then}"
        );
        now = then;
        assert_eq!(tall(&rt), whole, "a row changes as it goes");
        if now < open - all * 0.4 {
            break;
        }
        assert!(rt.find(&next).is_some(), "gone at {now} of {open}");
    }
    assert!(now < open - all * 0.4 && now > open - all, "at {now}");
    tap(&mut rt, switch);
    rt.frame(FRAME);
    assert!((at(&rt) - now).abs() < all * 0.2, "{now} to {}", at(&rt));
    while rt.frame(FRAME) {}
    assert_eq!(at(&rt), open);
    assert!(rt.presented(&next).is_some());

    // Closed, none of them can be reached.
    tap(&mut rt, switch);
    while rt.frame(FRAME) {}
    assert!((open - all - at(&rt)).abs() < 1.);
    assert!(read(&rt) < every, "a closed row is still read");
    assert_eq!(quick(&rt).as_deref(), Some(Settings::QUICK_SEARCH_KEY));
}

#[test]
fn a_section_that_comes_goes_on_from_where_it_is_and_rests_while_hidden() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = moving(Tab::General, |_| {});
    let body = |tab: Tab| format!("preferences-body-{}", tab as usize);
    let left = |s: &State| s.preferences.arrival.left()[1].abs();
    tap(&mut rt, &format!("preferences-tab-{}", Tab::Sound as usize));
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    let was = left(&rt.state);
    assert!(was > 0.5, "{was}");
    tap(&mut rt, &format!("preferences-tab-{}", Tab::Look as usize));
    rt.frame(FRAME);
    assert!(left(&rt.state) <= was, "{was} to {}", left(&rt.state));
    assert!(rt.find(&body(Tab::Look)).is_some());

    rt.update(|s, _| s.desktop.hidden = true);
    rt.frame(FRAME);
    assert_eq!(left(&rt.state), 0., "it steps while nobody sees it");
}
