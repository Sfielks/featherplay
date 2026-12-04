//! A playlist saved with its page's bookmark, then removed from the library another way (the
//! sidebar's ⋯ › Remove from library), on the offscreen platform with fixture data (the
//! fixtures take every write; nothing goes out): the page shows it unsaved when opened again,
//! and the sidebar doesn't bring it back.

use featherplay::snapshot::Scene;
use featherplay::ui::{PlaylistData, PlaylistMenu, SidebarData, Theme};
use slint::platform::PointerEventButton;
use slint::{ComponentHandle, LogicalPosition, Model};

use crate::support::{click, click_with, label};

/// Whether the sidebar lists playlist `id`.
fn listed(scene: &Scene, id: &str) -> bool {
    let items = scene.ui.global::<SidebarData>().get_items();
    items.iter().any(|i| i.id == id)
}

/// The middle of the first shown element labelled `name` that starts in the sidebar (the
/// sidebar and its menus, not the page beside them).
fn in_sidebar(scene: &Scene, name: &str) -> LogicalPosition {
    let side = scene.ui.global::<Theme>().get_sidebar_w();
    let found = label::shown_where(scene, |item, l| {
        l == name && label::rect(item).min_x() < side
    });
    let c = label::rect(found.first().expect("in the sidebar")).center();
    LogicalPosition::new(c.x, c.y)
}

#[test]
fn a_playlist_removed_elsewhere_stays_removed() {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    let ui = &scene.ui;
    scene.open("playlist-other").expect("playlist");
    scene.settle();
    let data = ui.global::<PlaylistData>();
    let id = data.get_id().to_string();
    assert!(!data.get_saved());
    label::click(&scene, "Save to library");
    scene.settle();
    assert!(data.get_saved());
    // The fixtures' library doesn't list it: the save is laid over the sidebar's list, at
    // its top.
    let first = ui
        .global::<SidebarData>()
        .get_items()
        .row_data(0)
        .expect("an entry");
    assert_eq!(
        first.id, id,
        "the saved playlist isn't first in the sidebar"
    );

    // Removed from the sidebar's menu instead of the bookmark.
    let at = in_sidebar(&scene, &first.title);
    click_with(&scene, at, PointerEventButton::Right);
    assert_eq!(ui.global::<PlaylistMenu>().get_item().id, id);
    click(&scene, in_sidebar(&scene, "Remove from library"));
    scene.settle();
    assert!(
        !listed(&scene, &id),
        "the removed playlist came back in the sidebar"
    );

    // Its page again: the bookmark is empty, so a click saves rather than removes.
    scene.open("playlist-other").expect("playlist");
    scene.settle();
    assert!(!data.get_saved(), "the page still shows it saved");
    assert!(!listed(&scene, &id));
}
