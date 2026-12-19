//! The buttons track rows show on hover work, on the offscreen platform (no window is
//! shown): ⋯ opens the song menu and the heart likes an unliked row. `TrackListRow` on the
//! album page, `SongListRow` on a playlist and `SongRow` in both Related panels.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use featherplay::controller::{Action, QueueAction};
use featherplay::offscreen;
use featherplay::snapshot::Scene;
use featherplay::ui::{
    AlbumData, AppWindow, Frame, Nav, NowPlayingData, PageKind, PlaylistData, QueueData, SongMenu,
    Theme, TrackRow,
};
use featherplay::{app, queue_panel, song_menu};
use featherplay_controller::catalog::Source;
use featherplay_controller::fixtures::{FixtureSet, Fixtures};
use featherplay_core::model::LikeStatus;
use slint::platform::PointerEventButton;
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc, VecModel};

use crate::support::label::{self, LogicalRect};
use crate::support::{click, click_with, point};

fn rows() -> ModelRc<TrackRow> {
    let rows: Vec<TrackRow> = ["a", "b", "c"]
        .iter()
        .enumerate()
        .map(|(i, id)| TrackRow {
            id: (*id).into(),
            index: (i + 1).to_string().into(),
            title: format!("Title {id}").into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration: "3:00".into(),
            ..Default::default()
        })
        .collect();
    ModelRc::from(Rc::new(VecModel::from(rows)))
}

/// Where the row of song `id` is, found by its label: "Title <id>" on an album's page, and
/// with the artist after it (`artist`) on a playlist's.
fn row(w: &slint::Window, id: &str, artist: bool) -> LogicalRect {
    let name = if artist {
        format!("Title {id}, Artist")
    } else {
        format!("Title {id}")
    };
    label::rect(&label::find(w, &name).unwrap_or_else(|| panic!("no row {name:?}")))
}

/// Hovers `row` and finds its button labelled `name`, which shows on hover.
fn hover_button(w: &slint::Window, row: LogicalRect, name: &str) -> LogicalRect {
    point(w, LogicalPosition::new(row.center().x, row.center().y));
    let found = label::shown_where(w, |item, l| {
        let r = label::rect(item);
        l == name && r.min_y() >= row.min_y() && r.max_y() <= row.max_y()
    });
    label::rect(
        found
            .first()
            .unwrap_or_else(|| panic!("no {name:?} on the row")),
    )
}

/// Hovers the row, moves onto its ⋯ and clicks it: the menu opens for that row.
fn more_opens_the_menu(w: &slint::Window, menu: &SongMenu, page: &str, artist: bool) {
    let b = row(w, "b", artist);
    let y = b.center().y;
    let button = hover_button(w, b, "More");
    let more = LogicalPosition::new(button.center().x, button.center().y);
    point(w, more);
    click_with(w, more, PointerEventButton::Left);
    assert!(menu.get_open(), "{page}: the ⋯ didn't open the song menu");
    assert_eq!(menu.get_track().id, "b", "{page}");
    // Anchored on the row it came from: an upward menu ends at the row's top, a downward one
    // starts inside the row, at the ⋯ (rows are at most 56 px tall).
    let (top, anchor_y) = (menu.get_anchor_top(), menu.get_anchor_y());
    assert!(
        top <= y && y - top <= 56.0,
        "{page}: menu top {top} isn't row b's (centre {y})"
    );
    assert!(
        anchor_y > y && anchor_y - top <= 56.0,
        "{page}: menu anchor {anchor_y} isn't in row b (centre {y})"
    );
    let x = menu.get_anchor_x();
    assert!(
        (button.min_x()..=button.max_x()).contains(&x),
        "{page}: menu anchor x {x} isn't on the ⋯"
    );
    menu.invoke_close();
}

/// Hovers an unliked row, moves onto its heart and clicks it: `liked` gets the row's index.
fn heart_likes(w: &slint::Window, liked: &Cell<i32>, page: &str, artist: bool) {
    let button = hover_button(w, row(w, "c", artist), "Like");
    let heart = LogicalPosition::new(button.center().x, button.center().y);
    point(w, heart);
    liked.set(-1);
    click_with(w, heart, PointerEventButton::Left);
    assert_eq!(liked.get(), 2, "{page}: the heart didn't like the row");
}

/// One test: the platform can be installed once per process.
#[test]
fn more_and_heart_buttons_work() {
    let _pump = offscreen::install().expect("platform");
    let ui = AppWindow::new().expect("window");
    featherplay::language::apply("");
    ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
    ui.global::<Theme>().set_still(true);
    ui.show().expect("show");
    let w = ui.window();
    let menu = ui.global::<SongMenu>();
    let liked = Rc::new(Cell::new(-1));

    let album = ui.global::<AlbumData>();
    album.set_title("Album".into());
    album.set_tracks(rows());
    ui.global::<Nav>().set_page(PageKind::Album);
    let l = liked.clone();
    album.on_like(move |i| l.set(i));
    more_opens_the_menu(w, &menu, "album (TrackListRow)", false);
    heart_likes(w, &liked, "album (TrackListRow)", false);

    let playlist = ui.global::<PlaylistData>();
    playlist.set_title("Playlist".into());
    playlist.set_tracks(rows());
    ui.global::<Nav>().set_page(PageKind::Playlist);
    let l = liked.clone();
    playlist.on_like(move |i| l.set(i));
    more_opens_the_menu(w, &menu, "playlist (SongListRow)", true);
    heart_likes(w, &liked, "playlist (SongListRow)", true);
}

fn related_menu(page: &str) {
    let scene = Scene::new(1280, 960, true, false).expect("scene");
    scene.play(false).expect("player");
    scene.open(page).expect("page");
    let ui = &scene.ui;
    ui.global::<Frame>().set_queue_open(page != "now-playing");
    ui.show().expect("show");
    scene.settle();

    // Scene plays the entire fixture radio and Home remembers songs too. Give Related
    // the other set so neither Up next nor a page can supply the song to the menu.
    let catalog = &scene.ctx.catalog;
    let set = if catalog.fixtures().expect("fixtures").is_demo() {
        FixtureSet::Recorded
    } else {
        FixtureSet::Demo
    };
    let fixtures = Fixtures::load_set(set).expect("related fixtures");
    let radio = fixtures.radio().expect("radio");
    let mut expected = radio[1].clone();
    catalog.set(Source::Fixtures(Arc::new(fixtures)));
    let data = ui.global::<NowPlayingData>();
    data.set_tab(1);
    data.invoke_tab_selected(1);
    scene.settle();
    let row = data.get_related().row_data(1).expect("second related song");
    assert_eq!(row.id, expected.id.0.as_str());
    assert!(queue_panel::upcoming_track(&row.id).is_none());
    assert!(song_menu::find(&row.id).is_none());

    let w = ui.window();
    let menu = ui.global::<SongMenu>();
    let name = format!("{}, {}", row.title, row.artist);
    scene.take_actions();
    click_with(w, label::centre(w, &name), PointerEventButton::Right);
    scene.settle();
    assert!(menu.get_open());
    assert_eq!(menu.get_track().id, row.id);
    assert_eq!(menu.get_queue_index(), -1);
    let first = data.get_related().row_data(0).unwrap();
    assert!(song_menu::find(&first.id).is_none());
    label::click(w, "Play next");
    let actions = scene.take_actions();
    assert!(!actions.iter().any(|a| matches!(a, Action::Queue(_))));
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::PlayNext(t) if t == &expected))
    );

    // The cached radio still has the old rating when the menu opens again.
    expected.like = if row.liked {
        LikeStatus::Dislike
    } else {
        LikeStatus::Like
    };
    song_menu::remember_rating(&expected.id, expected.like);
    let bounds = label::rect(&label::find(w, &name).expect("related row"));
    let more = hover_button(w, bounds, "More").center();
    click(w, LogicalPosition::new(more.x, more.y));
    scene.settle();
    assert!(menu.get_open());
    assert_eq!(menu.get_track().id, row.id);
    assert_eq!(menu.get_queue_index(), -1);
    assert_eq!(menu.get_track().liked, !row.liked);
    label::click(w, "Add to queue");
    let actions = scene.take_actions();
    assert!(!actions.iter().any(|a| matches!(a, Action::Queue(_))));
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::AddToQueue(t) if t == &expected))
    );

    // Both the row and its cover still play the radio from the selected song.
    for target in [name, format!("Play {}", row.title)] {
        label::click(w, &target);
        assert!(!menu.get_open());
        assert!(scene.take_actions().iter().any(|a| matches!(
            a,
            Action::Queue(QueueAction::PlayFrom { tracks, start: 1, radio: true, .. })
                if tracks[1].id == expected.id
        )));
    }

    // A restored queue can know a rating that neither the radio nor a page has.
    // Play next from Related still adds a song rather than moving the queued row.
    let (index, mut queued) = radio
        .into_iter()
        .enumerate()
        .find(|(i, t)| *i != 1 && t.like == LikeStatus::Indifferent)
        .expect("another unrated song");
    let overlap = data.get_related().row_data(index).unwrap();
    assert_eq!(overlap.id, queued.id.0.as_str());
    queued.like = LikeStatus::Like;
    let mut player = scene.ctx.player().unwrap();
    let mut upcoming = player.upcoming.to_vec();
    upcoming.push(queued.clone());
    player.upcoming = upcoming.into();
    app::show_player(&scene.ctx, player);
    scene.settle();
    assert!(song_menu::find(&overlap.id).is_none());
    scene.take_actions();
    data.invoke_related_menu(overlap.clone(), 100.0, 100.0, 100.0);
    scene.settle();
    assert!(menu.get_open());
    assert!(menu.get_track().liked);
    assert_eq!(menu.get_queue_index(), -1);
    label::click(w, "Play next");
    let actions = scene.take_actions();
    assert!(!actions.iter().any(|a| matches!(a, Action::Queue(_))));
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::PlayNext(t) if t == &queued))
    );
    song_menu::remember_rating(&queued.id, LikeStatus::Indifferent);
    data.invoke_related_menu(overlap, 100.0, 100.0, 100.0);
    assert!(menu.get_open());
    assert!(!menu.get_track().liked);
    menu.invoke_close();

    // Even a valid queue id is stale here. A remembered song also needs a current seed.
    let other = ui.global::<QueueData>().get_upcoming().row_data(0).unwrap();
    data.invoke_related_menu(other, 0.0, 0.0, 0.0);
    assert!(!menu.get_open());
    data.invoke_related_menu(TrackRow::default(), 0.0, 0.0, 0.0);
    assert!(!menu.get_open());
    scene.play(true).expect("idle");
    data.invoke_related_menu(row, 0.0, 0.0, 0.0);
    assert!(!menu.get_open());
}

#[test]
fn related_menu_on_now_playing() {
    related_menu("now-playing");
}

#[test]
fn related_menu_in_the_side_panel() {
    related_menu("settings");
}
