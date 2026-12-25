//! What moves in Settings, with the movement on.

use super::*;

/// A dialog that comes in the same frame has the view built a second time in it.
#[test]
fn a_row_opens_and_closes_as_far_with_a_second_view_in_the_frame() {
    use featherplay_store::Equalizer::{Custom, Treble};

    let _scope = HeadlessScopeGuard::enter();
    let run = |twice: bool| {
        let mut rt = moving(Tab::Sound, |s| {
            s.settings.equalizer = Treble;
            s.settings.equalizer_bands = [2; 5];
        });
        rt.set_viewport((480., 800.), 1.);
        settle(&mut rt);
        let mut highs = Vec::new();
        // Open, closed, and turned round on the way there and on the way back.
        for (turns, to) in [
            (60, Custom),
            (60, Treble),
            (3, Custom),
            (3, Treble),
            (60, Custom),
        ] {
            let views = rt.stats.commits;
            rt.update(|s, _| {
                s.settings.equalizer = to;
                s.confirm_close = twice;
            });
            for n in 0..turns {
                rt.frame(1. / 60.);
                if n == 0 {
                    assert_eq!(rt.stats.commits - views, 1 + u64::from(twice));
                    if twice {
                        rt.update(|s, _| s.confirm_close = false);
                    }
                }
                highs.push(
                    rt.presented("pref-eq-actions-room")
                        .map_or(0., |at| at.0[3]),
                );
            }
            if turns == 60 {
                // The change, the dialog coming and going, and that it is open.
                let views = rt.stats.commits - views;
                assert!(views <= 2 + 2 * u64::from(twice), "{views} views");
                let own = rt.presented("pref-eq-actions").unwrap().0[3];
                assert_eq!(highs.last(), Some(&if to == Custom { own } else { 0. }));
                let views = rt.stats.commits;
                assert!(!rt.frame(0.1) && rt.stats.commits == views, "still at work");
            }
        }
        highs
    };
    let once = run(false);
    assert!(once[0] < 14., "it jumped open to {}", once[0]);
    assert_eq!(once, run(true));
}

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
        // Its right arm goes from an eighth of a turn one way to one the other.
        let pose = rt.presented_pose("pref-Language/arrow").unwrap();
        0.5 + pose.rotation() / std::f32::consts::FRAC_PI_2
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
    // What stays of it while it goes.
    let picture = format!("{}-leaves", form::LIST);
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
            .find(|e| e.key.as_deref() == Some(picture.as_str()))
            .unwrap_or_else(|| panic!("list vanished after {frames} frames"));
        assert!(leaving.opacity * leaving.layer_opacity > 0.);
        let hit =
            rt.core()
                .element_at_with(x + w / 2., y + h / 2., rune::Pick::new().interactive(true));
        assert!(!hit.is_some_and(|e| e.path.contains("pref-Language-1")));
        while rt.frame(FRAME) {}
        assert_eq!(rt.presented_focus_key(), Some(button));
        assert!(rt.elements().iter().all(|e| !e.path.contains(form::LIST)));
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
        s.preferences.wayland = Some(false);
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
