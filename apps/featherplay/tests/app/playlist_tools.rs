//! One of the account's own playlists' tools, on the offscreen platform with fixture data (no
//! window is shown, nothing goes out): Find keeps the rows holding what's typed and says how
//! many; a sort orders the view only and turns dragging off; the selection bar's Remove takes
//! the picked rows out at once and its toast's Undo puts them back, for as long as the toast
//! shows; a toast waiting behind the selection bar starts its time when it shows; Up next's
//! Save names the playlist from "Playing from" and sends the save.

use std::time::Duration;

use featherplay::controller::{Action, PlaylistAction, PlaylistEvent, UiEvent};
use featherplay::snapshot::Scene;
use featherplay::ui::{ChoiceMenu, PlaylistData, PlaylistDialog, PlaylistMenu, Toast};
use featherplay::{app, offscreen, toast};
use featherplay_ytm::PlaylistPrivacy;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};

use crate::support::{self, label};

/// The fixtures' own playlist (the library's first), its keys in the window.
fn own_playlist() -> Scene {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    scene.open("playlist").expect("playlist");
    scene.settle();
    scene
        .ui
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    assert!(scene.ui.global::<PlaylistData>().get_tools());
    scene
}

/// The ids of the rows shown, in order.
fn ids(scene: &Scene) -> Vec<String> {
    let tracks = scene.ui.global::<PlaylistData>().get_tracks();
    tracks.iter().map(|r| r.id.to_string()).collect()
}

/// Moves the frozen clock on by `ms`, the answers run as the event loop does.
fn wait(scene: &Scene, ms: u64) {
    for _ in 0..ms / 100 {
        offscreen::advance(Duration::from_millis(100));
        scene.run_queued();
    }
}

/// The held removal the window sent since the last look: its id and songs.
fn removal(scene: &Scene) -> (u64, Vec<featherplay_ytm::PlaylistRemove>) {
    scene
        .take_actions()
        .into_iter()
        .find_map(|a| match a {
            Action::Playlist(PlaylistAction::Remove { id, items, .. }) => Some((id, items)),
            _ => None,
        })
        .expect("a held removal")
}

fn flushed(actions: &[Action]) -> bool {
    (actions.iter()).any(|a| matches!(a, Action::Playlist(PlaylistAction::FlushRemoval(_))))
}

/// Clicks row `i`, with Ctrl held when `ctrl`.
fn click_row(scene: &Scene, i: usize, ctrl: bool) {
    let row = (scene.ui.global::<PlaylistData>().get_tracks())
        .row_data(i)
        .expect("row");
    let at = label::centre(scene, &format!("{}, {}", row.title, row.artist));
    let w = scene.ui.window();
    if ctrl {
        w.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
    }
    support::click(scene, at);
    if ctrl {
        w.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
    }
}

#[test]
fn find_keeps_the_rows_holding_the_words_and_ctrl_f_takes_the_keys() {
    let scene = own_playlist();
    let data = scene.ui.global::<PlaylistData>();
    let all = ids(&scene);
    let w = scene.ui.window();
    w.dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    w.dispatch_event(WindowEvent::KeyPressed { text: "f".into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: "f".into() });
    w.dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    for c in "Discovery".chars() {
        w.dispatch_event(WindowEvent::KeyPressed {
            text: c.to_string().into(),
        });
        w.dispatch_event(WindowEvent::KeyReleased {
            text: c.to_string().into(),
        });
    }
    scene.settle();
    assert_eq!(data.get_find(), "Discovery", "Ctrl+F put the keys in Find");
    let kept = ids(&scene);
    assert!(!kept.is_empty() && kept.len() < all.len(), "{kept:?}");
    assert!(kept.iter().all(|id| all.contains(id)));
    assert_eq!(data.get_found(), format!("{} of {}", kept.len(), all.len()));
    assert!(!data.get_own_order(), "found rows can't be dragged");
    // The words light where a row shows them.
    let lit = data.get_lit();
    assert_eq!(lit.row_count(), kept.len());
    assert!(
        lit.iter().all(|r| [r.title.hit, r.artist.hit, r.album.hit]
            .iter()
            .any(|h| h.to_lowercase() == "discovery")),
        "nothing lit"
    );

    // Nothing holds it: the list stays, and Find with it.
    data.set_find("zzzz nothing".into());
    data.invoke_find_changed();
    scene.settle();
    assert!(ids(&scene).is_empty());
    assert!(label::find(&scene, "Find in playlist").is_some());

    label::press(&scene, "Clear filter");
    assert_eq!(ids(&scene), all);
    assert_eq!(data.get_lit().row_count(), 0);
    assert!(data.get_own_order());
}

#[test]
fn a_sort_orders_the_view_only_and_keeps_the_picks() {
    let scene = own_playlist();
    let data = scene.ui.global::<PlaylistData>();
    let all = ids(&scene);
    click_row(&scene, 0, false);
    let first = all[0].clone();

    // Title, from the pill's menu.
    label::press(&scene, "Sort by");
    assert!(scene.ui.global::<ChoiceMenu>().get_open());
    scene.ui.global::<ChoiceMenu>().invoke_pick(1, false);
    scene.settle();
    let titles: Vec<String> = (data.get_tracks().iter())
        .map(|r| r.title.to_lowercase())
        .collect();
    let mut sorted = titles.clone();
    sorted.sort();
    assert_eq!(titles, sorted);
    assert!(!data.get_own_order(), "sorted rows can't be dragged");
    let picked: Vec<String> = (data.get_tracks().iter())
        .filter(|r| r.selected)
        .map(|r| r.id.to_string())
        .collect();
    assert_eq!(picked, [first], "the same song stays picked");

    // Alt+Down moves nothing while sorted: the rows stay as they are.
    let before = ids(&scene);
    data.invoke_move_picked(featherplay::ui::ReorderKey::Down);
    scene.settle();
    assert_eq!(ids(&scene), before);

    // Back to Custom order: the playlist's own order, draggable again.
    label::press(&scene, "Sort by");
    scene.ui.global::<ChoiceMenu>().invoke_pick(0, false);
    scene.settle();
    assert_eq!(ids(&scene), all);
    assert!(data.get_own_order());
}

#[test]
fn remove_takes_the_picked_rows_out_and_undo_puts_them_back() {
    let scene = own_playlist();
    let data = scene.ui.global::<PlaylistData>();
    let all = ids(&scene);
    click_row(&scene, 1, false);
    click_row(&scene, 3, true);
    scene.settle();
    assert!(
        label::find(&scene, "2 selected").is_some(),
        "the selection bar"
    );

    scene.take_actions();
    label::press(&scene, "Remove");
    let gone = [all[1].clone(), all[3].clone()];
    let left: Vec<String> = all
        .iter()
        .filter(|id| !gone.contains(id))
        .cloned()
        .collect();
    assert_eq!(ids(&scene), left, "the rows went at once");
    assert_eq!(data.get_picked_count(), 0);
    let (id, items) = scene
        .take_actions()
        .into_iter()
        .find_map(|a| match a {
            Action::Playlist(PlaylistAction::Remove { id, items, .. }) => Some((id, items)),
            _ => None,
        })
        .expect("a held removal");
    let sent: Vec<String> = items.iter().map(|i| i.track.0.clone()).collect();
    assert_eq!(sent, gone);
    let toast = scene.ui.global::<Toast>();
    assert!(toast.get_open() && toast.get_text().starts_with("Removed 2 songs"));
    assert_eq!(toast.get_action(), "Undo");

    // Undo asks the controller, which says it's undone: the rows come back in place.
    toast.invoke_action_clicked();
    let undo = scene.take_actions();
    assert!(
        undo.iter().any(|a| matches!(
            a,
            Action::Playlist(PlaylistAction::UndoRemoval(Some(u))) if *u == id
        )),
        "{undo:?}"
    );
    let playlist = featherplay_core::model::PlaylistId(data.get_id().to_string());
    app::on_event(UiEvent::Playlist(PlaylistEvent::RemovalUndone {
        id,
        playlist,
        items,
    }));
    scene.settle();
    assert_eq!(ids(&scene), all);
}

#[test]
fn save_names_the_playlist_from_playing_from_and_sends_it() {
    let scene = own_playlist();
    scene.play(false).expect("the radio playing");
    scene.settle();
    let menu = scene.ui.global::<PlaylistMenu>();
    scene.take_actions();
    menu.invoke_ask_save_queue();
    scene.settle();
    assert_eq!(menu.get_dialog(), PlaylistDialog::SaveQueue);
    assert!(!menu.get_draft().is_empty(), "named from Playing from");
    assert!(menu.get_queue_songs() > 0);
    label::press(&scene, "Unlisted");
    assert_eq!(menu.get_privacy(), 1);
    label::press(&scene, "Save");
    let saved = scene.take_actions().into_iter().find_map(|a| match a {
        Action::Playlist(PlaylistAction::SaveQueueAsPlaylist { title, privacy }) => {
            Some((title, privacy))
        }
        _ => None,
    });
    assert_eq!(
        saved,
        Some((
            Some(menu.get_draft().to_string()),
            PlaylistPrivacy::Unlisted
        ))
    );
    assert_eq!(menu.get_dialog(), PlaylistDialog::None);
}

#[test]
fn undo_works_while_its_toast_shows_and_the_toast_going_sends_the_removal() {
    let scene = own_playlist();
    let data = scene.ui.global::<PlaylistData>();
    let toast = scene.ui.global::<Toast>();
    let all = ids(&scene);
    offscreen::freeze_clock();
    click_row(&scene, 1, false);
    scene.take_actions();
    label::press(&scene, "Remove");
    let (id, items) = removal(&scene);

    // Hovered, the toast stays past its 5 s, and the removal stays held.
    support::point(&scene, label::centre(&scene, &toast.get_text()));
    wait(&scene, 6_000);
    assert!(toast.get_open(), "a hovered toast stays");
    assert!(
        !flushed(&scene.take_actions()),
        "nothing sent while it shows"
    );
    toast.invoke_action_clicked();
    let undo = scene.take_actions();
    assert!(
        undo.iter().any(|a| matches!(
            a,
            Action::Playlist(PlaylistAction::UndoRemoval(Some(u))) if *u == id
        )),
        "{undo:?}"
    );
    assert!(!flushed(&undo), "Undo sends nothing: {undo:?}");
    let playlist = featherplay_core::model::PlaylistId(data.get_id().to_string());
    app::on_event(UiEvent::Playlist(PlaylistEvent::RemovalUndone {
        id,
        playlist: playlist.clone(),
        items,
    }));
    scene.settle();
    assert_eq!(ids(&scene), all);

    // Left alone, the toast goes after its 5 s and the removal goes out with it.
    support::point(&scene, support::away(&scene));
    click_row(&scene, 2, false);
    label::press(&scene, "Remove");
    removal(&scene);
    support::point(&scene, support::away(&scene));
    wait(&scene, 4_000);
    assert!(toast.get_open());
    assert!(!flushed(&scene.take_actions()));
    wait(&scene, 1_500);
    assert!(!toast.get_open(), "the toast went");
    let sent = scene.take_actions();
    assert!(
        sent.iter().any(|a| matches!(
            a,
            Action::Playlist(PlaylistAction::FlushRemoval(Some(p))) if *p == playlist
        )),
        "{sent:?}"
    );
}

#[test]
fn a_toast_behind_the_selection_bar_starts_its_time_when_it_shows() {
    let scene = own_playlist();
    let toast = scene.ui.global::<Toast>();
    offscreen::freeze_clock();
    click_row(&scene, 1, false);
    scene.settle();
    assert!(scene.ui.global::<PlaylistData>().get_picking());
    toast::show(&scene.ctx, "Added to queue: Da Funk");
    wait(&scene, 5_000);
    assert!(toast.get_open(), "its 3 s don't run behind the bar");

    label::press(&scene, "Clear selection");
    wait(&scene, 2_500);
    assert!(toast.get_open(), "its 3 s start when it shows");
    wait(&scene, 1_000);
    assert!(!toast.get_open());
}

#[test]
fn removed_rows_close_their_gap_and_undo_opens_it_again() {
    let scene = own_playlist();
    // Motion on, as the app runs (the scene starts still, for renders).
    let theme = scene.ui.global::<featherplay::ui::Theme>();
    theme.set_still(false);
    theme.set_motion(true);
    let data = scene.ui.global::<PlaylistData>();
    let row_y = |i: usize| {
        let row = data.get_tracks().row_data(i).expect("row");
        label::rect(&label::find(&scene, &format!("{}, {}", row.title, row.artist)).expect("row"))
            .origin
            .y
    };
    let place = row_y(1);
    let below = row_y(2);
    offscreen::freeze_clock();
    click_row(&scene, 1, false);
    support::run_for(scene.ui.window(), 300);
    scene.take_actions();
    label::press(&scene, "Remove");
    let (id, items) = removal(&scene);
    // The row under the one removed starts where it was, then glides up into its place.
    support::run_for(scene.ui.window(), 16);
    let mid = row_y(1);
    assert!(mid > place && mid < below, "{place} < {mid} < {below}");
    support::run_for(scene.ui.window(), 300);
    assert_eq!(row_y(1), place);

    // Undo: it starts at the place it took, and glides down to make room.
    let playlist = featherplay_core::model::PlaylistId(data.get_id().to_string());
    app::on_event(UiEvent::Playlist(PlaylistEvent::RemovalUndone {
        id,
        playlist,
        items,
    }));
    scene.run_queued();
    support::run_for(scene.ui.window(), 16);
    let mid = row_y(2);
    assert!(mid > place && mid < below, "{place} < {mid} < {below}");
    support::run_for(scene.ui.window(), 300);
    assert_eq!(row_y(2), below);
}
