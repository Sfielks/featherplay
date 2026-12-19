//! The keyboard through the in-window menus (`MenuKeys` in ui/menu_keys.slint), on the
//! offscreen platform with fixture data (no window is shown): opened from its button by
//! Enter, a menu gives its first live row the keys; Up, Down, Tab, Home and End move over the
//! rows that show and can be picked, wrapping at the ends; Enter picks; Escape closes it and
//! the keys go back to the button. The song menu (from Now playing's ⋯, Block artist too),
//! the album menu (a `MenuPanel` menu, from the album header's ⋯) and the Play on popup (from
//! the bar).

use featherplay::controller::Action;
use featherplay::snapshot::Scene;
use featherplay::ui::{
    AlbumMenu, CardItem, ItemKind, ItemMenu, Nav, PageKind, PlayOn, Player, QueueData,
    SettingsData, SongMenu, Together,
};
use i_slint_core::accessibility::AccessibleStringProperty;
use i_slint_core::input::FocusReason;
use i_slint_core::item_tree::{ItemRc, ParentItemTraversalMode};
use i_slint_core::items::FocusScope;
use i_slint_core::window::WindowInner;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};
use std::ops::ControlFlow;

use crate::support::label;

fn tap(scene: &Scene, key: Key) {
    let text = SharedString::from(key);
    let w = scene.ui.window();
    w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    w.dispatch_event(WindowEvent::KeyReleased { text });
    scene.settle();
}

/// The label a screen reader gives the element with the keys: its own or its nearest
/// labelled parent's.
fn focused(scene: &Scene) -> String {
    let Some(item) = WindowInner::from_pub(scene.ui.window())
        .focus_item
        .borrow()
        .upgrade()
    else {
        return String::new();
    };
    let mut at = Some(item);
    while let Some(i) = at {
        if let Some(l) = i.accessible_string_property(AccessibleStringProperty::Label)
            && !l.is_empty()
        {
            return l.to_string();
        }
        at = i.parent_item(ParentItemTraversalMode::StopAtPopups);
    }
    String::new()
}

/// Gives the keys to the button labelled `name` as Tab would.
fn tab_to(scene: &Scene, name: &str) {
    let button = label::find(scene, name).unwrap_or_else(|| panic!("no {name:?} shown"));
    let mut scope: Option<ItemRc> = None;
    button.visit_descendants(|item| {
        if item.downcast::<FocusScope>().is_some() {
            scope = Some(item.clone());
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });
    let scope = scope.unwrap_or_else(|| panic!("{name:?} isn't a tab stop"));
    WindowInner::from_pub(scene.ui.window()).set_focus_item(
        &scope,
        true,
        FocusReason::TabNavigation,
    );
    scene.settle();
    assert_eq!(focused(scene), name);
}

/// The rows the keys visit from the first, Down by Down, until they wrap.
fn walk(scene: &Scene) -> Vec<String> {
    let first = focused(scene);
    let mut seen = vec![first.clone()];
    for _ in 0..40 {
        tap(scene, Key::DownArrow);
        let now = focused(scene);
        if now == first {
            return seen;
        }
        seen.push(now);
    }
    panic!("the keys never wrapped: {seen:?}");
}

fn playing() -> Scene {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    scene.play(false).expect("player");
    scene.settle();
    scene
}

#[test]
fn the_song_menu_moves_skips_picks_and_gives_the_keys_back() {
    let scene = playing();
    scene.open("now-playing").expect("now playing");
    scene.settle();
    let menu = scene.ui.global::<SongMenu>();

    tab_to(&scene, "More");
    tap(&scene, Key::Return);
    assert!(menu.get_open(), "Enter on ⋯");
    assert_eq!(focused(&scene), "Play next");

    // Every row that shows, in order, and none that's hidden.
    let rows = walk(&scene);
    let mut want = vec!["Play next", "Add to queue"];
    want.push(if menu.get_track().liked {
        "Remove like"
    } else {
        "Like"
    });
    want.push("Dislike");
    if menu.get_show_artist() {
        want.push("Go to artist");
    }
    if !menu.get_block_name().is_empty() {
        want.push(if menu.get_artist_blocked() {
            "Unblock artist"
        } else {
            "Block artist"
        });
    }
    if menu.get_show_album() {
        want.push("Go to album");
    }
    want.extend([
        "Add to playlist",
        "Start radio",
        "Play on…",
        "Listen together…",
    ]);
    match menu.get_library() {
        1 => want.push("Save to library"),
        2 => want.push("Remove from library"),
        _ => {}
    }
    want.push("Copy link");
    assert_eq!(rows, want);

    // Up from the first wraps to the last; Home, Tab and Shift+Tab.
    tap(&scene, Key::UpArrow);
    assert_eq!(focused(&scene), "Copy link");
    tap(&scene, Key::Home);
    assert_eq!(focused(&scene), "Play next");
    tap(&scene, Key::Tab);
    assert_eq!(focused(&scene), "Add to queue");
    tap(&scene, Key::Backtab);
    assert_eq!(focused(&scene), "Play next");
    tap(&scene, Key::End);
    assert_eq!(focused(&scene), "Copy link");

    // Escape closes it and the keys are on ⋯ again.
    tap(&scene, Key::Escape);
    assert!(!menu.get_open(), "Escape");
    assert_eq!(focused(&scene), "More");

    // Add to playlist goes into the list and Escape comes back to its row; Enter on Add to
    // queue picks it, and the keys come back.
    tap(&scene, Key::Return);
    assert!(menu.get_open(), "Enter again");
    while focused(&scene) != "Add to playlist" {
        tap(&scene, Key::DownArrow);
    }
    if menu.get_signed_in() {
        tap(&scene, Key::Return);
        assert!(menu.get_choosing());
        assert_eq!(focused(&scene), "Add to playlist", "the list's Back row");
        tap(&scene, Key::DownArrow);
        assert_eq!(focused(&scene), "New playlist…");
        tap(&scene, Key::Escape);
        assert!(menu.get_open() && !menu.get_choosing());
        // The keys wait on the menu; the next steps from Add to playlist.
        assert_eq!(focused(&scene), "Song menu");
        tap(&scene, Key::DownArrow);
        assert_eq!(focused(&scene), "Start radio");
    }
    tap(&scene, Key::Home);
    assert_eq!(focused(&scene), "Play next", "Home, back from the list");
    tap(&scene, Key::DownArrow);
    assert_eq!(focused(&scene), "Add to queue");
    scene.take_actions();
    tap(&scene, Key::Return);
    assert!(!menu.get_open(), "Enter picks");
    assert!(!scene.take_actions().is_empty(), "Add to queue did nothing");
    assert_eq!(focused(&scene), "More");
}

#[test]
fn block_artist_is_reached_by_down_and_picked_by_enter() {
    let scene = playing();
    scene.open("now-playing").expect("now playing");
    scene.settle();
    let menu = scene.ui.global::<SongMenu>();

    tab_to(&scene, "More");
    tap(&scene, Key::Return);
    assert!(menu.get_open(), "Enter on ⋯");
    let name = menu.get_block_name().to_string();
    assert!(
        !name.is_empty(),
        "the playing song names no artist to block"
    );
    assert!(!menu.get_artist_blocked());
    // Down by Down from Play next, after Dislike and Go to artist.
    let mut seen = vec![focused(&scene)];
    while seen.last().map(String::as_str) != Some("Block artist") {
        assert!(seen.len() < 20, "Down never reached Block artist: {seen:?}");
        tap(&scene, Key::DownArrow);
        seen.push(focused(&scene));
    }
    assert!(seen.iter().any(|r| r == "Dislike"), "{seen:?}");

    scene.take_actions();
    tap(&scene, Key::Return);
    assert!(!menu.get_open(), "Enter picks");
    let blocked: Vec<_> = scene
        .take_actions()
        .into_iter()
        .filter_map(|a| match a {
            Action::BlockArtist(artist, on) => Some((artist.name, on)),
            _ => None,
        })
        .collect();
    assert_eq!(blocked, [(name, true)]);
    assert_eq!(focused(&scene), "More");
}

#[test]
fn a_mouse_open_shows_no_ring_until_a_key() {
    let scene = playing();
    scene.open("now-playing").expect("now playing");
    scene.settle();
    let menu = scene.ui.global::<SongMenu>();
    label::click(&scene, "More");
    scene.settle();
    assert!(menu.get_open());
    // No row has the keys; Down gives them to the first.
    assert_eq!(focused(&scene), "Song menu");
    tap(&scene, Key::DownArrow);
    assert_eq!(focused(&scene), "Play next");
    tap(&scene, Key::Escape);
    assert!(!menu.get_open());
    assert_eq!(focused(&scene), "More");
}

#[test]
fn release_menu_links_to_another_artist_without_changing_playback() {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    scene.open("library").expect("library");
    scene.sound(true).expect("playing");
    scene.settle();
    let menu = scene.ui.global::<ItemMenu>();
    let nav = scene.ui.global::<Nav>();
    let player = scene.ui.global::<Player>();
    let queue = scene.ui.global::<QueueData>();
    let upcoming = || {
        queue
            .get_upcoming()
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>()
    };
    let playing = player.get_track_id();
    let before = upcoming();
    scene.take_actions();

    let open = |artist: &str| {
        let card = CardItem {
            kind: ItemKind::Album,
            id: "MPREb_release".into(),
            artist_id: artist.into(),
            ..Default::default()
        };
        menu.invoke_show(card, false, 600.0, 300.0, 300.0);
        scene.settle();
        tap(&scene, Key::End);
        assert_eq!(focused(&scene), "Copy link");
        tap(&scene, Key::UpArrow);
        assert_eq!(focused(&scene), "Pin");
        tap(&scene, Key::UpArrow);
    };
    open("");
    assert_eq!(focused(&scene), "Add to queue");
    tap(&scene, Key::Escape);

    open("UCselected");
    assert_eq!(focused(&scene), "Go to artist");
    tap(&scene, Key::Return);
    assert!(!menu.get_open());
    assert_eq!(nav.get_page(), PageKind::Artist);
    assert_eq!(nav.get_page_id(), "UCselected");
    assert_eq!(player.get_track_id(), playing);
    assert!(player.get_playing());
    assert_eq!(upcoming(), before);
    assert!(!scene.take_actions().iter().any(|a| matches!(
        a,
        Action::Play { .. }
            | Action::Toggle
            | Action::Queue(_)
            | Action::PlayNext(_)
            | Action::AddToQueue(_)
            | Action::Radio(_)
    )));

    // On the artist's own page the keys skip the link again.
    open("UCselected");
    assert_eq!(focused(&scene), "Add to queue");
    tap(&scene, Key::Escape);
    open("UCanother");
    assert_eq!(focused(&scene), "Go to artist");
}

#[test]
fn the_album_menu_moves_and_gives_the_keys_back() {
    let scene = playing();
    scene.open("album").expect("album");
    scene.settle();
    let menu = scene.ui.global::<AlbumMenu>();
    assert!(!menu.get_busy());

    tab_to(&scene, "More");
    tap(&scene, Key::Return);
    assert!(menu.get_open(), "Enter on ⋯");
    assert_eq!(focused(&scene), "Like all songs");
    let pin = if menu.get_pinned() { "Unpin" } else { "Pin" };
    assert_eq!(
        walk(&scene),
        [
            "Like all songs",
            "Remove likes",
            "Dislike all songs",
            "Remove dislikes",
            pin,
            "Copy link"
        ]
    );
    tap(&scene, Key::End);
    assert_eq!(focused(&scene), "Copy link");
    tap(&scene, Key::Escape);
    assert!(!menu.get_open(), "Escape");
    assert_eq!(focused(&scene), "More");

    // Pin by Enter: it closes, pinned, and the keys come back.
    tap(&scene, Key::Return);
    tap(&scene, Key::End);
    tap(&scene, Key::UpArrow);
    assert_eq!(focused(&scene), pin);
    tap(&scene, Key::Return);
    assert!(!menu.get_open(), "Enter picks");
    assert_eq!(focused(&scene), "More");
}

#[test]
fn the_play_on_popup_skips_rows_that_cant_be_picked() {
    let scene = playing();
    let popup = scene.ui.global::<PlayOn>();
    tab_to(&scene, "Play on");
    tap(&scene, Key::Return);
    assert!(popup.get_open(), "Enter on Play on");
    // This PC's devices, as the popup lists them once open.
    let devices: Vec<String> = scene
        .ui
        .global::<SettingsData>()
        .get_devices()
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert!(devices.len() >= 2, "{devices:?}");
    assert_eq!(focused(&scene), devices[0]);

    // With rooms out of reach, Start a room and Join a room show dimmed and the keys pass them.
    scene.ui.global::<Together>().set_available(false);
    scene.settle();
    tap(&scene, Key::UpArrow);
    assert_eq!(
        &focused(&scene),
        devices.last().unwrap(),
        "Up from the first wraps past the dimmed rooms"
    );
    scene.ui.global::<Together>().set_available(true);
    scene.settle();
    tap(&scene, Key::End);
    assert_eq!(focused(&scene), "Join a room");

    tap(&scene, Key::Escape);
    assert!(!popup.get_open(), "Escape");
    assert_eq!(focused(&scene), "Play on");

    // Enter on the second device picks it; the keys come back.
    tap(&scene, Key::Return);
    tap(&scene, Key::DownArrow);
    assert_eq!(focused(&scene), devices[1]);
    tap(&scene, Key::Return);
    assert!(!popup.get_open(), "Enter picks");
    assert_eq!(scene.ui.global::<SettingsData>().get_device_index(), 1);
    assert_eq!(focused(&scene), "Play on");
}
