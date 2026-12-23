//! The ways from section to section, out of the search and to keys that work in
//! any app.

use featherplay_controller::controller::{Action, ListenBrainzStatus, TogetherAction};

use super::*;

fn tab_key(tab: Tab) -> String {
    format!("preferences-tab-{}", tab as usize)
}

#[test]
fn a_section_opens_the_same_way_from_the_list_the_menu_and_its_key() {
    let _scope = HeadlessScopeGuard::enter();
    for (width, way) in [(1280., "list"), (1280., "key"), (720., "menu")] {
        let mut rt = sized(width, |_| {});
        look_for(&mut rt, "crossfade");
        assert_eq!(rt.scroll_offset_f64(FILTERED), Some((0., 0.)), "{way}");
        match way {
            "list" => rt.click(&tab_key(Tab::Sound)),
            "menu" => {
                rt.click(frame::PICKER);
                settle(&mut rt);
                rt.click(&format!("preferences-pick-{}", Tab::Sound as usize));
            }
            _ => press(
                &mut rt,
                KeyEvent {
                    key: Key::Text("2".into()),
                    mods: Mods::ALT,
                },
            ),
        }
        settle(&mut rt);
        assert_eq!(rt.state.preferences.search.text, "", "{way}");
        assert_eq!(rt.state.preferences.tab, Tab::Sound, "{way}");
        assert!(rt.presented("pref-Mono").is_some(), "{way}");
    }
}

#[test]
fn every_section_of_the_menu_is_reached_in_a_low_window() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-settings", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::On;
    let mut rt = crate::shell::app(s).headless_runtime((480., 400.), Env::new(true, 1.));
    rt.frame(0.);
    settle(&mut rt);
    rt.update(|_, tx| tx.focus(frame::PICKER, true));
    settle(&mut rt);
    press(&mut rt, Key::Down);
    press(&mut rt, Key::End);
    let last = format!("preferences-pick-{}", Tab::About as usize);
    assert_eq!(rt.presented_focus_key(), Some(last.as_str()));
    let [_, y, _, h] = rt.presented(&last).unwrap().0;
    assert!(y > 0. && y + h < 400., "at {y}");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.preferences.tab, Tab::About);
}

#[test]
fn the_focus_goes_back_to_where_it_was() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| s.preferences.tab = Tab::About);
    let focus = |rt: &Runtime<State>| rt.presented_focus_key().unwrap_or_default().to_owned();

    // The list folds away and comes back.
    rt.update(|_, tx| tx.focus(tab_key(Tab::About), true));
    settle(&mut rt);
    let fold = || KeyEvent {
        key: Key::Command('b'),
        mods: Mods::CTRL,
    };
    press(&mut rt, fold());
    assert_eq!(focus(&rt), frame::PICKER);
    press(&mut rt, fold());
    assert_eq!(focus(&rt), tab_key(Tab::About));

    // A press in the search, and Escape.
    open(&mut rt, Tab::Playback);
    rt.update(|_, tx| tx.focus("pref-SponsorBlock", true));
    settle(&mut rt);
    rt.click("preferences-search");
    settle(&mut rt);
    press(&mut rt, Key::Text("mono".into()));
    press(&mut rt, Key::Escape);
    assert_eq!(focus(&rt), "pref-SponsorBlock");

    // Too few letters for a search have no first result to go to.
    rt.click("preferences-search");
    press(&mut rt, Key::Text("mo".into()));
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Down);
    assert_eq!(focus(&rt), tab_key(Tab::Playback));

    // The licences are a list and no row.
    rt.update(|s, _| search(s, "Licences".into()));
    settle(&mut rt);
    assert_eq!(focus(&rt), row("Licences"));
    let [_, y, ..] = rt.presented(&row("Licences")).unwrap().0;
    assert!((0. ..700.).contains(&y), "at {y}");
}

#[test]
fn keys_that_another_app_has_can_be_corrected() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| {
        s.settings.hotkeys = None;
        s.settings.quick_search = false;
        s.settings.quick_search_key = "nonsense".into();
        s.preferences.taken = vec!["Ctrl+Alt+Space".into(), Settings::QUICK_SEARCH_KEY.into()];
    });
    open(&mut rt, Tab::Keyboard);
    let shown = |rt: &Runtime<State>| format!("{:?}", rt.accessibility_tree());
    let j = |mods| KeyEvent {
        key: Key::Command('j'),
        mods,
    };
    let two = Mods {
        ctrl: true,
        alt: true,
        ..Mods::default()
    };
    for (switch, row, why, mods) in [
        ("Global hotkeys", "Play or pause", "one of these keys", two),
        (
            "Quick search from anywhere",
            "Quick search",
            "Another app already uses Ctrl",
            Mods { shift: true, ..two },
        ),
    ] {
        rt.update(|_, tx| tx.scroll_key_to(super::row(switch), 100.));
        settle(&mut rt);
        rt.click(&format!("pref-{switch}"));
        settle(&mut rt);
        assert!(shown(&rt).contains(why), "{switch}");
        let keys = format!("pref-{row}");
        rt.update(|_, tx| tx.focus(keys.as_str(), true));
        settle(&mut rt);
        press(&mut rt, Key::Enter);
        assert!(
            rt.state.preferences.hushed,
            "our own keys would answer first"
        );
        press(&mut rt, j(mods));
        assert!(!rt.state.preferences.hushed);
        assert!(!shown(&rt).contains(why), "{switch}");
    }
    let p = &rt.state.settings;
    assert_eq!(p.hotkeys.as_ref().unwrap().play_pause, "Ctrl+Alt+J");
    assert_eq!(p.quick_search_key, "Ctrl+Alt+Shift+J");
}

#[test]
fn a_token_and_the_defaults_for_rooms_are_changed_in_place() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| {
        s.preferences.services.brainz = Some(ListenBrainzStatus::SignedIn);
    });
    let mut actions = rt.state.transport.capture_actions();
    open(&mut rt, Tab::Scrobbling);
    rt.update(|_, tx| tx.scroll_key_to("pref-brainz-change", 300.));
    settle(&mut rt);
    rt.click("pref-brainz-change");
    settle(&mut rt);
    press(&mut rt, Key::Text("another".into()));
    press(&mut rt, Key::Enter);
    let sent: Vec<_> = std::iter::from_fn(|| actions.try_recv().ok())
        .filter(|a| !matches!(a, Action::Prepare(_)))
        .map(|a| format!("{a:?}"))
        .collect();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].contains("ListenbrainzSave"), "{sent:?}");

    open(&mut rt, Tab::Playback);
    for key in [
        format!("pref-{}-1", table::ROOM_CONTROL),
        format!("pref-{}", table::ROOM_SKIP),
    ] {
        rt.update(|_, tx| tx.scroll_key_to(key.as_str(), 300.));
        settle(&mut rt);
        rt.click(&key);
        settle(&mut rt);
    }
    let rooms = std::iter::from_fn(|| actions.try_recv().ok()).filter_map(|a| match a {
        Action::Together(TogetherAction::Settings(value)) => Some(value),
        _ => None,
    });
    let last = rooms.last().unwrap();
    assert!(last.skip_unplayable && !last.locked);
    assert!(rt.state.settings.listen_together_everyone);
    assert!(rt.state.settings.listen_together_skip_unplayable);
}
