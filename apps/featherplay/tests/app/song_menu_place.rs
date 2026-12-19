//! The song menu's placement and links to the selected song's pages, offscreen.

use featherplay::controller::Action;
use featherplay::offscreen;
use featherplay::snapshot::Scene;
use featherplay::ui::{
    AppWindow, CardItem, Frame, ItemKind, ItemMenu, Nav, PageKind, PlayOn, Player, QueueData,
    SettingsData, SongMenu, Theme, TrackRow,
};
use slint::{ComponentHandle, LogicalPosition, Model};

use crate::support::{self, click, label};

/// The panel swallows clicks on its padding; a click anywhere else closes the menu. So a
/// click 3 px inside the panel's left edge, at `y`, tells whether the panel covers `y`.
/// The menu is opened at 480 (the anchor's bottom), its anchor's top at `top`.
fn panel_covers(w: &slint::Window, menu: &SongMenu, row: &TrackRow, top: f32, y: f32) -> bool {
    menu.invoke_show(row.clone(), 1000.0, 480.0, top);
    click(w, LogicalPosition::new(1003.0, y));
    let open = menu.get_open();
    menu.invoke_close();
    open
}

#[test]
fn the_menu_flips_up_rather_than_run_into_the_bar() {
    let _pump = offscreen::install().expect("platform");
    let ui = AppWindow::new().expect("window");
    ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
    ui.global::<Theme>().set_still(true);
    ui.show().expect("show");
    let w = ui.window();
    let menu = ui.global::<SongMenu>();
    let row = TrackRow {
        id: "a".into(),
        title: "Title".into(),
        artist: "Artist".into(),
        ..Default::default()
    };

    // At 900 px the floating bar starts at 802. Opened at 480, the 396 px menu would end at 876,
    // so it goes above the anchor instead (84 to 480) and leaves the bar alone.
    assert!(
        !panel_covers(w, &menu, &row, 480.0, 845.0),
        "the menu runs into the bottom bar"
    );
    assert!(
        panel_covers(w, &menu, &row, 480.0, 300.0),
        "the menu didn't flip above its anchor"
    );

    // Opened from a row's ⋯ (the row from 424 to 480), it ends at the row's top (28 to 424)
    // and leaves the row, its ⋯ and its duration uncovered.
    assert!(
        !panel_covers(w, &menu, &row, 424.0, 450.0),
        "the flipped menu covers its own row"
    );
    assert!(
        panel_covers(w, &menu, &row, 424.0, 300.0),
        "the flipped menu isn't above its row"
    );
}

#[test]
fn menus_opened_near_the_right_edge_clear_the_window_buttons() {
    let scene = Scene::new(1100, 800, true, false).unwrap();
    let ui = &scene.ui;
    let w = ui.window();
    let frame = ui.global::<Frame>();
    frame.set_own_bar(true);
    ui.show().unwrap();
    let theme = ui.global::<Theme>();
    let check = |name| {
        scene.settle();
        let panel = label::rect(&label::find(w, name).unwrap());
        assert!(panel.min_y() < theme.get_top_bar_h());
        assert!(panel.max_x() <= 1100.0 - theme.get_caption_strip());
    };
    let song = ui.global::<SongMenu>();
    song.invoke_show(TrackRow::default(), 1050.0, 380.0, 340.0);
    check("Song menu");
    song.invoke_close();

    let release = ui.global::<ItemMenu>();
    let card = CardItem {
        kind: ItemKind::Album,
        artist_id: "UCartist".into(),
        ..Default::default()
    };
    release.invoke_show(card, false, 1050.0, 380.0, 340.0);
    check("Album menu");
    frame.set_own_bar(false);
    scene.settle();
    let panel = label::rect(&label::find(w, "Album menu").unwrap());
    assert_eq!(panel.max_x(), 1050.0);
}

#[test]
fn song_links_fit_between_dislike_and_add_to_playlist_at_minimum_size() {
    let pump = offscreen::install().expect("platform");
    let ui = AppWindow::new().expect("window");
    featherplay::language::apply("");
    let w = ui.window();
    offscreen::resize(w, 480, 600);
    ui.global::<Theme>().set_still(true);
    ui.global::<Nav>().set_page(PageKind::Library);
    ui.show().expect("show");
    pump.once();

    let menu = ui.global::<SongMenu>();
    menu.set_library(1);

    let rect = |name: &str| {
        label::rect(
            &label::find(w, name).unwrap_or_else(|| panic!("nothing visible says {name:?}")),
        )
    };

    for (artist, album) in [("", ""), ("UCa", ""), ("", "MPREb_x"), ("UCa", "MPREb_x")] {
        let row = TrackRow {
            id: "selected".into(),
            title: "Selected song".into(),
            artist_id: artist.into(),
            album_id: album.into(),
            ..Default::default()
        };

        menu.invoke_show(row, 400.0, 460.0, 460.0);
        pump.once();

        assert_eq!(label::shows(w, "Go to artist"), !artist.is_empty());
        assert_eq!(label::shows(w, "Go to album"), !album.is_empty());

        // With Play on… and Listen together… the rows give up a few pixels at this size, and
        // stay a comfortable target.
        assert!(rect("Copy link").height() >= 30.0);
        let mut end = rect("Dislike").max_y();

        if !artist.is_empty() {
            assert!(rect("Go to artist").min_y() > end);
            end = rect("Go to artist").max_y();
        }

        if !album.is_empty() {
            assert!(rect("Go to album").min_y() >= end);
            end = rect("Go to album").max_y();
        }

        // Exactly one divider before the playlist action, even with neither link.
        assert_eq!(rect("Add to playlist").min_y() - end, 9.0);
        menu.invoke_close();
        pump.once();
    }

    // Play counts can arrive after the menu opens. Keep both ends above the bar.
    menu.invoke_show(menu.get_track(), 400.0, 460.0, 460.0);
    menu.set_stats_line("Played twice".into());
    pump.once();

    let panel = rect("Song menu");
    assert!(panel.min_y() >= 8.0 && panel.max_y() <= 502.0);
    assert!(rect("Selected song").max_y() <= rect("Play next").min_y());
    assert!(rect("Copy link").max_y() <= rect("Played twice").min_y());
    assert!(rect("Played twice").max_y() <= panel.max_y());

    label::click(w, "Add to playlist");
    pump.once();
    assert!(menu.get_choosing());
    assert!(!label::shows(w, "Go to artist"));
    assert!(!label::shows(w, "Go to album"));

    label::click(w, "Add to playlist");
    pump.once();
    assert!(!menu.get_choosing());
    assert!(label::shows(w, "Go to album"));
}

#[test]
fn song_links_open_the_selected_queue_rows_pages_without_playing_it() {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    scene.open("library").expect("library");
    scene.sound(true).expect("playing");
    scene.settle();
    let nav = scene.ui.global::<Nav>();
    let menu = scene.ui.global::<SongMenu>();
    let player = scene.ui.global::<Player>();
    let playing = player.get_track_id();
    let queue = scene.ui.global::<QueueData>();
    let mut row = queue.get_upcoming().row_data(0).expect("next song");
    row.artist_id = "UCselected".into();
    row.album_id = "MPREb_selected".into();
    scene.take_actions();

    menu.invoke_show_queue_item(row.clone(), 0, 1000.0, 300.0, 300.0);
    label::click(&scene, "Go to artist");
    assert!(!menu.get_open());
    assert_eq!(nav.get_page(), PageKind::Artist);
    assert_eq!(nav.get_page_id(), row.artist_id);
    // On that artist's page, Go to artist would lead nowhere new.
    menu.invoke_show_queue_item(row.clone(), 0, 1000.0, 300.0, 300.0);
    assert!(!label::shows(&scene, "Go to artist"));
    assert!(label::shows(&scene, "Go to album"));
    menu.invoke_close();
    scene.settle();
    nav.invoke_back();
    assert_eq!(nav.get_page(), PageKind::Library);

    menu.invoke_show_queue_item(row.clone(), 0, 1000.0, 300.0, 300.0);
    label::act(&scene, "Go to album");
    assert!(!menu.get_open());
    assert_eq!(nav.get_page(), PageKind::Album);
    assert_eq!(nav.get_page_id(), row.album_id);
    // On that album's page, Go to album would lead nowhere new.
    menu.invoke_show_queue_item(row.clone(), 0, 1000.0, 300.0, 300.0);
    assert!(!label::shows(&scene, "Go to album"));
    assert!(label::shows(&scene, "Go to artist"));
    menu.invoke_close();
    scene.settle();
    assert_eq!(player.get_track_id(), playing);
    assert!(player.get_playing());
    assert_eq!(queue.get_upcoming().row_data(0).unwrap().id, row.id);
    assert!(!scene.take_actions().iter().any(|a| matches!(
        a,
        Action::Play { .. }
            | Action::Toggle
            | Action::Queue(_)
            | Action::PlayNext(_)
            | Action::AddToQueue(_)
            | Action::Radio(_)
    )));
}

/// A zoom change closes the menus and popups open then: they were placed for the old zoom
/// (the song menu keeps the window coordinates it opened at), and reopened they sit at their
/// button again. The zoom set as Rust sets it (Settings, or the keys).
#[test]
fn a_zoom_change_closes_the_menus_and_popups() {
    let _pump = offscreen::install().expect("platform");
    let ui = AppWindow::new().expect("window");
    ui.window().set_size(slint::LogicalSize::new(1280.0, 900.0));
    ui.global::<Theme>().set_still(true);
    ui.show().expect("show");
    let w = ui.window();
    let menu = ui.global::<SongMenu>();
    let settings = ui.global::<SettingsData>();
    let play_on = ui.global::<PlayOn>();
    settings.set_zoom(100);
    support::run_for(w, 100);
    let row = TrackRow {
        id: "a".into(),
        title: "Title".into(),
        ..Default::default()
    };
    menu.invoke_show(row, 400.0, 300.0, 300.0);
    play_on.set_open(true);
    support::run_for(w, 100);
    assert!(menu.get_open() && play_on.get_open());
    settings.set_zoom(110);
    support::run_for(w, 100);
    assert!(
        !menu.get_open(),
        "the song menu stayed open through the zoom"
    );
    assert!(!play_on.get_open(), "Play on stayed open through the zoom");
}
