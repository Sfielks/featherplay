use featherplay_store::LibraryList;
use featherplay_ytm::HomeItem;
use rune::{Runtime, tooling::HeadlessScopeGuard};

use super::super::tests::own_list as list;
use super::*;
use crate::probe::press;

const TICK: f64 = 1. / 60.;

/// The menu of the second song to come, for an account with this many playlists of its own.
fn menu(own: usize, width: f32) -> Runtime<State> {
    let mut s = crate::probe::start("queue", true).unwrap();
    let names = [
        "Autumn", "Bridges", "Coffee", "Dusk", "Early", "Fog", "Garden",
    ];
    let lists = names[..own]
        .iter()
        .map(|name| HomeItem::Playlist(list(name)));
    crate::home::library(
        &mut s.home,
        &lists.collect::<Vec<_>>(),
        LibraryList::Playlists,
    );
    let mut rt = crate::probe::reduced(s, (width, 760.));
    rt.update(|s, tx| {
        // Whatever the page reads later is not what this account has.
        let song = s.player.as_ref().unwrap().upcoming[1].clone();
        super::super::open(s, song, s.source());
        let at = rune::PointerPress { x: 200., y: 60. };
        super::super::anchor_at(s, tx, at);
    });
    rt.frame(0.3);
    rt.frame(0.);
    rt
}

fn middle(rt: &Runtime<State>, key: &str) -> [f32; 2] {
    let [x, y, w, h] = rt.presented(key).unwrap_or_else(|| panic!("no {key}")).0;
    [x + w * 0.5, y + h * 0.5]
}

/// The pointer goes there in a straight line. Whether the menu was open in every frame of it,
/// and in none.
fn go(rt: &mut Runtime<State>, from: [f32; 2], to: [f32; 2], seconds: f64) -> (bool, bool) {
    let n = (seconds / TICK).round().max(1.) as usize;
    let seen: Vec<_> = (1..=n)
        .map(|i| {
            let k = i as f32 / n as f32;
            rt.pointer_move(
                from[0] + (to[0] - from[0]) * k,
                from[1] + (to[1] - from[1]) * k,
            );
            rt.frame(TICK);
            is_open(rt)
        })
        .collect();
    (seen.iter().all(|&open| open), !seen.contains(&true))
}

fn stay(rt: &mut Runtime<State>, seconds: f64) {
    for _ in 0..(seconds / TICK).round() as usize {
        rt.frame(TICK);
    }
}

fn is_open(rt: &Runtime<State>) -> bool {
    rt.state.menus.aside.open
}

/// With the pointer resting on its row.
fn opened(own: usize) -> Runtime<State> {
    let mut rt = menu(own, 1100.);
    let [x, y] = middle(&rt, ROW);
    rt.pointer_move(x, y);
    stay(&mut rt, 0.25);
    assert!(is_open(&rt), "it did not open");
    rt.frame(0.);
    rt
}

fn written(s: &State, name: &str) -> Vec<String> {
    let lists = s.transport.catalog.fixtures().unwrap();
    let added = lists.added(&PlaylistId(format!("PL{name}")));
    added.into_iter().map(|id| id.0).collect()
}

#[test]
fn crossing_the_row_opens_nothing_and_resting_on_it_does() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = menu(7, 1100.);
    let (top, low) = (middle(&rt, "song-next"), middle(&rt, "menu-copy"));
    for seconds in [0.25, 0.5, 0.9] {
        assert!(go(&mut rt, top, low, seconds).1, "crossed in {seconds} s");
        assert!(go(&mut rt, low, top, seconds).1);
    }
    let [x, y] = middle(&rt, ROW);
    // Leave diagonally before it opens. There is no side menu to aim for.
    rt.pointer_move(x, y);
    rt.frame(TICK);
    rt.pointer_move(x * 0.9, y * 0.9);
    stay(&mut rt, 0.5);
    assert!(!is_open(&rt));
    assert!(rt.state.menus.aside.aim.until.is_none());
    // A hand is never quite still.
    for i in 0..30 {
        rt.pointer_move(x + (i % 2) as f32, y);
        rt.frame(TICK);
    }
    assert!(is_open(&rt), "resting did not open it");
    let keys = |rt: &Runtime<State>| {
        let there = |key: &String| rt.presented(key).is_some();
        rt.state
            .menus
            .aside
            .choices(&rt.state)
            .iter()
            .filter(|(key, _)| there(key))
            .count()
    };
    rt.frame(0.);
    assert_eq!(keys(&rt), 7, "five of them, a new one, and all");

    // The row moves out from under a stationary pointer.
    let mut rt = menu(7, 840.);
    rt.set_viewport((840., 410.), 1.);
    rt.frame(0.);
    let [x, y] = middle(&rt, "song-actions");
    rt.wheel(x, y, -220.);
    stay(&mut rt, 0.5);
    let [x, y] = middle(&rt, ROW);
    rt.pointer_move(x, y);
    stay(&mut rt, 0.05);
    assert!(rt.state.menus.aside.aim.due().is_some());
    rt.wheel(x, y, 220.);
    stay(&mut rt, 0.5);
    assert!(!is_open(&rt), "opened after scrolling away");
}

#[test]
fn the_way_to_it_keeps_it_open_and_any_other_row_closes_it() {
    let _scope = HeadlessScopeGuard::enter();
    for last in [format!("{LIST}PLAutumn"), ALL.to_owned()] {
        for seconds in [0.2, 0.6, 1.8] {
            let mut rt = opened(7);
            let from = middle(&rt, ROW);
            let to = middle(&rt, &last);
            assert!(go(&mut rt, from, to, seconds).0, "to {last} in {seconds} s");
            stay(&mut rt, 1.);
            assert!(is_open(&rt), "it went under the pointer");
            // From there to a row that isn't its own.
            let away = middle(&rt, "song-next");
            rt.pointer_move(away[0], away[1]);
            rt.frame(TICK);
            assert!(!is_open(&rt));
        }
    }
    // Straight up, which is not the way.
    let mut rt = opened(7);
    let [x, y] = middle(&rt, ROW);
    let up = middle(&rt, "song-like");
    assert!(!go(&mut rt, [x, y], [x, up[1]], 0.2).0);
    assert!(!is_open(&rt));
    // On the way, but it stops at another row.
    let mut rt = opened(7);
    let below = middle(&rt, "song-speakers");
    let near = rt.presented("actions-panel").unwrap().0;
    let there = [near[0] + near[2] - 12., below[1]];
    rt.pointer_move(there[0], there[1]);
    stay(&mut rt, 0.2);
    assert!(is_open(&rt) && rt.state.menus.aside.aimed_at());
    stay(&mut rt, 0.2);
    assert!(!is_open(&rt), "that row is what it means");
}

#[test]
fn a_deleted_shortcut_does_not_hand_its_press_to_the_next_playlist() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = opened(3);
    let [x, y] = middle(&rt, "aside-list-PLAutumn");
    let next = middle(&rt, "aside-list-PLBridges");
    rt.pointer_move(x, y);
    rt.update(|s, _| {
        s.browse.saves.edit("PLAutumn", None);
        crate::home::playlist_changed(s, &PlaylistId("PLAutumn".into()), None);
    });
    rt.frame(0.);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert!(is_open(&rt));
    assert!(written(&rt.state, "Bridges").is_empty());
    assert!(written(&rt.state, "Autumn").is_empty());
    assert_eq!(middle(&rt, "aside-list-PLAutumn"), [x, y]);
    assert!(rt.find_by_role("menuitem", "Autumn").unwrap().disabled);
    assert_eq!(middle(&rt, "aside-list-PLBridges"), next);
    press(&mut rt, Key::Home);
    assert_eq!(rt.presented_focus_key(), Some("aside-list-PLBridges"));
}

#[test]
fn a_ticked_one_takes_nothing_and_another_takes_the_song_the_menu_is_of() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = opened(7);
    let song = rt.state.menus.open.song.as_ref().unwrap().0.id.clone();
    crate::playlists::marks::has(&mut rt.state, "PLBridges");
    rt.update(|_, _| {});
    rt.frame(0.);
    let ticked = |name| rt.presented(&format!("{LIST}PL{name}-tick")).unwrap().1 > 0.5;
    assert_eq!(
        ["Autumn", "Bridges", "Coffee"].map(ticked),
        [false, true, false]
    );
    let spoken = rt.find_by_role("menuitem", "Bridges, already added");
    assert!(spoken.is_ok());
    rt.click(&format!("{LIST}PLBridges"));
    assert!(is_open(&rt), "another can't be chosen");
    assert!(written(&rt.state, "Bridges").is_empty());
    assert!(marks::tells(&rt.state, &PlaylistId("PLBridges".into())));
    // Up next goes on under the menu, and another song is there now.
    rt.update(|s, _| {
        let player = s.player.as_mut().unwrap();
        let rest: Vec<_> = player.upcoming.iter().skip(2).cloned().collect();
        player.upcoming = rest.into();
        let mut others = s.player.as_deref().unwrap().clone();
        others.current = others.upcoming.first().cloned();
        s.event(featherplay_controller::controller::UiEvent::Player(
            Box::new(others),
        ));
    });
    rt.frame(0.);
    rt.click(&format!("{LIST}PLAutumn"));
    assert!(!super::super::visible(&rt.state));
    crate::probe::wait(&mut rt.state, |s| Ok(s.said().is_some())).unwrap();
    assert_eq!(written(&rt.state, "Autumn"), [song.0]);
    // It is the likeliest one from now on, before the first of the library.
    let first = rt.state.home.own_playlists(1, true).0;
    assert_eq!(first[0].title, "Autumn");
}

/// Nobody presses anything when the answer comes, and Rune shows such a change at once.
#[test]
fn the_tick_comes_in_with_the_answer() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = opened(7);
    rt.set_system_reduced_motion(false);
    stay(&mut rt, 0.5);
    let ink = |rt: &Runtime<State>| rt.presented(&format!("{LIST}PLBridges-tick")).unwrap().1;
    let places = |rt: &Runtime<State>| {
        ["Autumn", "Bridges", "Coffee"].map(|name| rt.presented(&format!("{LIST}PL{name}")))
    };
    let (before, rows) = (ink(&rt), places(&rt));
    rt.state
        .post()
        .send(|s: &mut State| crate::playlists::marks::has(s, "PLBridges"));
    rt.frame(TICK);
    rt.frame(TICK);
    let coming = ink(&rt);
    assert!(before < coming && coming < 0.9, "{before} {coming}");
    stay(&mut rt, 0.5);
    assert_eq!(ink(&rt), 1.);
    assert_eq!(places(&rt), rows, "the order is that of the menu's opening");
}

#[test]
fn keys_go_in_and_come_back_to_the_row() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = menu(7, 1100.);
    rt.update(|_, tx| tx.focus(ROW, true));
    rt.frame(0.);
    for (enter, leave) in [(Key::Right, Key::Left), (Key::Enter, Key::Escape)] {
        press(&mut rt, enter);
        assert_eq!(rt.presented_focus_key(), Some("aside-list-PLAutumn"));
        press(&mut rt, leave.clone());
        assert_eq!(rt.presented_focus_key(), Some(ROW), "after {leave:?}");
        assert!(!is_open(&rt) && super::super::song_open(&rt.state));
    }
    press(&mut rt, Key::Right);
    for (key, to) in [
        (Key::Up, ALL),
        (Key::Home, "aside-list-PLAutumn"),
        (Key::End, ALL),
        (Key::Down, "aside-list-PLAutumn"),
        (Key::Text("d".into()), "aside-list-PLDusk"),
        (Key::Text("n".into()), NEW),
    ] {
        press(&mut rt, key);
        assert_eq!(rt.presented_focus_key(), Some(to));
    }
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Escape);
    assert!(!super::super::visible(&rt.state));
}

#[test]
fn a_narrow_window_has_the_dialog_and_few_playlists_have_no_way_to_all() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = menu(3, 780.);
    let [x, y] = middle(&rt, ROW);
    rt.pointer_move(x, y);
    stay(&mut rt, 0.5);
    assert!(!is_open(&rt));
    rt.click(ROW);
    assert!(playlists::dialog_open(&rt.state));
    for (own, high) in [(0, 52.), (3, 181.), (6, 301.), (7, 297.)] {
        let rt = opened(own);
        let high_now = rt.presented(PANEL).unwrap().0[3];
        assert_eq!((high_now, rt.find(ALL).is_some()), (high, own == 7));
    }
}

#[test]
fn the_shortcuts_keep_the_focus_in_view_on_resize() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = menu(7, 1100.);
    rt.update(|_, tx| tx.focus(ROW, true));
    rt.frame(0.);
    press(&mut rt, Key::Right);
    press(&mut rt, Key::End);
    rt.settle_all();
    rt.set_viewport((1100., 400.), 1.);
    rt.frame(0.);
    rt.settle_all();
    assert_eq!(rt.presented_focus_key(), Some(ALL));
    let [_, top, _, high] = rt.presented(SCROLL).unwrap().0;
    let [_, y, _, h] = rt.presented(ALL).unwrap().0;
    assert!(y >= top && y + h <= top + high, "{y}+{h} in {top}+{high}");
}

#[test]
fn it_lies_beside_the_menu_and_above_the_player() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = menu(7, 840.);
    rt.set_viewport((840., 410.), 1.);
    rt.frame(0.);
    rt.update(|s, tx| open(s, tx, true));
    rt.frame(0.);
    let [_, y, _, h] = rt.presented(PANEL).unwrap().0;
    assert!(
        y + h <= rt.state.wheel.bar_top.get() - 8.,
        "bottom {}",
        y + h
    );
    press(&mut rt, Key::End);
    assert_eq!(rt.presented_focus_key(), Some(ALL));
    stay(&mut rt, 0.4);
    let [_, last, _, height] = rt.presented(ALL).unwrap().0;
    assert!(last >= y && last + height <= y + h);

    let row = |y: f32| [y, 36.];
    let menu = [100., 60., 256., 600.];
    let at = |menu, y, high, window| {
        let ([x, y, ..], edge) = place(menu, row(y), HIGH, high, 668., window);
        (x, y, edge)
    };
    assert_eq!(at(menu, 200., 297., 1100.), (362., 190., 356.));
    // Its lower edge is that of the menu, not behind the player.
    assert_eq!(at(menu, 600., 297., 1100.), (362., 363., 356.));
    // On the left where the right has no room.
    let far = [700., 60., 256., 600.];
    assert_eq!(at(far, 200., 297., 1100.), (438., 190., 700.));
    // It is higher than the menu, and level with its row.
    let small = [100., 60., 256., 200.];
    assert_eq!(at(small, 150., 297., 1100.), (362., 140., 356.));
}

#[test]
fn what_songs_were_added_to_comes_before_what_was_played() {
    let mut s = crate::probe::start("queue", true).unwrap();
    let mut lists = ["Autumn", "Bridges", "Coffee"].map(list);
    lists[1].owned = false;
    let lists = lists.map(HomeItem::Playlist);
    crate::home::library(&mut s.home, &lists, LibraryList::Playlists);
    let names = |s: &State| {
        let (lists, whole) = s.home.own_playlists(9, true);
        assert!(whole);
        let names = lists.into_iter().map(|list| list.title);
        names.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(names(&s), "Autumn Coffee", "one belongs to somebody else");
    let add = |s: &mut State, name: &str| {
        crate::home::filled(s, &PlaylistId(format!("VLPL{name}")), name);
    };
    add(&mut s, "Coffee");
    crate::playlists::confirmed(&mut s, &PlaylistId("PLNew".into()), "New", true, None, [])
        .unwrap();
    add(&mut s, "Bridges");
    assert_eq!(names(&s), "New Coffee Autumn");
    crate::home::playlist_changed(&mut s, &PlaylistId("PLNew".into()), None);
    assert_eq!(names(&s), "Coffee Autumn");
}

/// The way begins at the row and is as high as the menu where that begins.
#[test]
fn the_way_is_a_wedge_to_both_corners() {
    let to = [362., 190., 256., 297.];
    let from = [300., 218.];
    for (at, on) in [
        ([330., 230.], true),
        ([355., 470.], true),
        ([355., 520.], false),
        ([300., 260.], false),
        ([200., 218.], false),
        ([345., 150.], false),
    ] {
        assert_eq!(on_way(from, to, at), on, "{at:?}");
        // The same to the left.
        let turned = [900. - to[0] - to[2], to[1], to[2], to[3]];
        assert_eq!(
            on_way([900. - from[0], from[1]], turned, [900. - at[0], at[1]]),
            on
        );
    }
}

/// The song menu of `menu`, with its movement, in the frame that asked for it.
fn moving(at: Option<(f32, f32)>) -> Runtime<State> {
    let mut s = crate::probe::start("queue", true).unwrap();
    s.settings.reduce_motion = featherplay_store::ReduceMotion::Off;
    let mut rt = crate::probe::mount(s, (1100., 760.));
    crate::probe::ceilings::settle(&mut rt);
    if let Some((x, y)) = at {
        rt.pointer_move(x, y);
    }
    rt.update(|s, tx| {
        let song = s.player.as_ref().unwrap().upcoming[1].clone();
        super::super::open(s, song, s.source());
        let at = rune::PointerPress { x: 200., y: 60. };
        super::super::anchor_at(s, tx, at);
    });
    rt.frame(0.);
    rt
}

/// Both menus take a press for the entry that comes to lie there, from their first frame on.
#[test]
fn a_quick_press_takes_the_entry_that_will_be_there() {
    let _scope = HeadlessScopeGuard::enter();
    let press = |rt: &mut Runtime<State>, (x, y): (f32, f32)| {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.);
    };
    let mut rt = moving(None);
    stay(&mut rt, 0.6);
    let row = rt.find(ROW).unwrap();
    press(&mut rt, row);
    stay(&mut rt, 0.6);
    let new = rt.find(NEW).unwrap();
    for frames in 0..9 {
        // Open the menu right under the pointer for the first press.
        let mut rt = moving((frames == 0).then_some(row));
        stay(&mut rt, f64::from(frames) * TICK);
        press(&mut rt, row);
        assert!(is_open(&rt), "the menu after {frames} frames");
        stay(&mut rt, f64::from(frames) * TICK);
        press(&mut rt, new);
        assert!(
            playlists::sheet::asked(&rt.state),
            "the one beside it after {frames} frames"
        );
    }
}
