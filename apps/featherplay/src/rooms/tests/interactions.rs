use featherplay_integrations::together::Member;
use rune::{Env, Key, KeyEvent, Runtime, tooling::HeadlessScopeGuard};

use super::*;

fn press(rt: &mut Runtime<State>, key: Key) {
    let event = KeyEvent::from(key);
    rt.key(event.clone());
    rt.key_up(event);
    rt.frame(0.);
    rt.frame(0.25);
}

fn shows(rt: &Runtime<State>, text: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| !e.exiting && e.text.as_deref() == Some(text))
}

#[test]
fn room_entry_uses_the_saved_name_and_keeps_the_first_preview() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-room", true).unwrap();
    s.settings.listen_together_name = "Alex".into();
    let actions = s.transport.capture_actions();
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(shows(&rt, "Alex"));
    rt.click("room-edit-name");
    assert_eq!(rt.state.rooms.name.as_ref().unwrap().text, "Alex");
    rt.click("room-cancel-name");
    let wrong = "No room with that code. Check it with your friend, or ask for the link.";
    rt.click("room-code");
    press(&mut rt, Key::Text("! ".into()));
    rt.click("room-preview");
    assert!(shows(&rt, wrong) && rt.find("notice").is_none());
    rt.click("room-code");
    press(&mut rt, Key::Text("A".into()));
    assert!(!shows(&rt, wrong));
    rt.update(|s, _| {
        s.rooms
            .lookup(RoomCode::parse("EFGH-4567").unwrap())
            .unwrap();
        s.event(UiEvent::TogetherNotice(Notice::NoRoom));
    });
    rt.frame(0.);
    assert!(shows(&rt, wrong) && rt.find("notice").is_none());
    assert!(rt.find("room-code").is_some());
    rt.update(|s, _| {
        let code = RoomCode::parse("ABCD-2345").unwrap();
        s.rooms.lookup(code.clone()).unwrap();
        for host in ["Ana", "Other"] {
            s.event(UiEvent::TogetherNotice(Notice::Ask(Peek {
                code: code.to_string(),
                host: Some(host.into()),
                members: 2,
                locked: false,
            })));
        }
    });
    rt.frame(0.);
    assert!(!shows(&rt, wrong));
    assert!(shows(&rt, "Join Ana's room?"));
    assert!(shows(
        &rt,
        "2 listening. You'll hear what they play, at the same moment."
    ));
    assert!(shows(&rt, "Alex"));
    assert!(rt.find("room-join").is_some());
    rt.click("room-cancel");
    assert!(rt.find("room-join").is_none());
    assert!(rt.find("room-code").is_some());
    assert!(actions.is_empty());
}

#[test]
fn sharing_waits_for_an_open_room_and_keeps_the_hosts_skip_setting() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-room", true).unwrap();
    s.settings.listen_together_skip_unplayable = true;
    let mut actions = s.transport.capture_actions();
    s.event(UiEvent::Together(Some(room(true, Phase::Connecting))));
    let mut rt = crate::shell::app(s).headless_runtime((1100., 900.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("room-copy").is_none());
    assert!(rt.find("room-reveal").is_none());
    rt.update(|s, _| {
        let mut host = room(true, Phase::Open);
        host.settings.skip_unplayable = s.settings.listen_together_skip_unplayable;
        s.event(UiEvent::Together(Some(host)));
    });
    rt.frame(0.);
    assert!(rt.find_by_role("button", "Copy invite link").is_ok());
    assert!(!rt.state.rooms.show_code);
    rt.click("room-reveal");
    assert!(rt.state.rooms.show_code);
    assert!(
        !shows(&rt, "ABCD-2345"),
        "inspection exposed the secure code"
    );
    rt.click("room-everyone");
    assert!(
        matches!(actions.try_recv().unwrap(), Action::Together(RoomAction::Settings(v))
        if v.control == Control::Everyone && v.skip_unplayable)
    );
    assert!(rt.state.settings.listen_together_everyone);
    assert!(rt.state.settings.listen_together_skip_unplayable);
    rt.click("room");
    assert!(!rt.state.rooms.show_code);
    assert!(rt.state.rooms.view.is_some());
    assert!(actions.is_empty());
}

#[test]
fn room_button_stays_beside_navigation_and_clear_of_the_window_controls() {
    let _scope = HeadlessScopeGuard::enter();
    for (page, width, system, folded) in [
        ("still-home", 860., false, true),
        ("still-home", 1100., true, false),
        ("still-now-playing", 1100., false, false),
        ("still-now-playing", 1568., true, true),
    ] {
        let mut s = crate::probe::start(page, true).unwrap();
        s.settings.system_title_bar = system;
        s.settings.sidebar_collapsed = folded;
        s.settings.queue_open = true;
        s.settings.nowplaying_side_open = true;
        s.event(UiEvent::Together(Some(room(false, Phase::Open))));
        let _actions = s.transport.capture_actions();
        let mut rt = crate::shell::app(s).headless_runtime((width, 760.), Env::new(true, 1.));
        rt.frame(0.);
        // The narrow queue is a sheet whose backdrop consumes all header presses.
        assert_eq!(rt.state.queue_visible(), width > 860.);
        let (back, button) = if rt.state.page.is_stage() {
            ("song-back", "song-room")
        } else {
            ("back", "room")
        };
        let [x, _, w, _] = rt.presented(button).unwrap().0;
        let [back, _, bw, _] = rt.presented(back).unwrap().0;
        let right = rt.presented("caption").map_or(width, |(rect, _)| rect[0]);
        assert!(back + bw <= x && x + w <= right);
        rt.click(button);
        assert_eq!(rt.state.page, Page::Room);
    }
}

#[test]
fn full_room_keyboard_reveals_end_and_the_last_guest_in_a_short_window() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-home", true).unwrap();
    let mut host = room(true, Phase::Open);
    host.members.truncate(1);
    host.members.extend((1..10).map(|i| Member {
        id: format!("g{i}"),
        name: format!("Guest {i}"),
        host: false,
    }));
    s.event(UiEvent::Together(Some(host)));
    let mut actions = s.transport.capture_actions();
    let mut rt = crate::shell::app(s).headless_runtime((1100., 600.), Env::new(true, 1.));
    rt.frame(0.);
    rt.update(|_, tx| tx.focus("room", true));
    press(&mut rt, Key::Enter);
    let focused = |rt: &Runtime<State>, name| {
        let button = rt.find_by_role("button", name).unwrap();
        let [_, top, _, height] = rt.presented("room-page").unwrap().0;
        let [_, y, _, h] = button.rect;
        assert!(
            button.focused && h > 0. && y >= top && y + h <= top + height,
            "{name} at {y} + {h}, focused {:?}",
            rt.presented_focus_key()
        );
    };
    focused(&rt, "Copy invite link");
    press(&mut rt, Key::End);
    focused(&rt, "End the room");
    press(&mut rt, Key::Up);
    focused(&rt, "Remove Guest 9");
    press(&mut rt, Key::Down);
    focused(&rt, "End the room");
    press(&mut rt, Key::Up);
    press(&mut rt, Key::Up);
    focused(&rt, "Remove Guest 8");
    // A replacement row must never inherit the departed listener's action.
    let mut changed = rt.state.rooms.view.clone().unwrap();
    changed.members.remove(8);
    rt.state
        .post()
        .send(move |s| s.event(UiEvent::Together(Some(changed))));
    rt.frame(0.);
    rt.frame(0.25);
    focused(&rt, "Copy invite link");
    press(&mut rt, Key::End);
    press(&mut rt, Key::Up);
    focused(&rt, "Remove Guest 9");
    assert!(actions.is_empty());
    press(&mut rt, Key::Enter);
    assert!(
        matches!(actions.try_recv().unwrap(), Action::Together(RoomAction::Remove(id)) if id == "g9")
    );
    focused(&rt, "Copy invite link");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(rt.presented_focus_key(), Some("room"));
    assert!(actions.is_empty());
}
