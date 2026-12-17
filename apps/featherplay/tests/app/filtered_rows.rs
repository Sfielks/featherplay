//! The listening filters (`UiEvent::Filters`): a blocked artist's songs show dimmed in the
//! lists, their rows saying why to screen readers (and on hover), and Settings lists the
//! blocked artist. Offscreen, with the fixture playlist.

use featherplay::app;
use featherplay::controller::UiEvent;
use featherplay::snapshot::Scene;
use featherplay::ui::{PlaylistData, SettingsData, TrackRow};
use featherplay_controller::place::Place;
use featherplay_core::filters::ListenFilters;
use featherplay_core::model::{ArtistId, ArtistRef, PlaylistId};
use i_slint_core::accessibility::AccessibleStringProperty;
use slint::{ComponentHandle, Model};

use crate::support::label;

const WHY: &str = "Skipped: you blocked this artist";

fn description(scene: &Scene, name: &str) -> String {
    label::find(scene, name)
        .unwrap_or_else(|| panic!("no row {name:?} shown"))
        .accessible_string_property(AccessibleStringProperty::Description)
        .unwrap_or_default()
        .to_string()
}

#[test]
fn a_blocked_artists_rows_say_why_and_settings_lists_them() {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    let mix = Place::Playlist(PlaylistId(
        "RDTMAK5uy_FIXTURE_MIX_100000000000000000000".into(),
    ));
    scene.ctx.navigate(mix.into());
    scene.settle();
    let rows = scene.ui.global::<PlaylistData>().get_tracks();
    let row = rows.row_data(1).expect("row");
    let label = |r: &TrackRow| format!("{}, {}", r.title, r.artist);
    let name = label(&row);
    let others: Vec<String> = rows
        .iter()
        .filter(|r| r.artist != row.artist)
        .map(|r| label(&r))
        .take(1)
        .collect();
    assert_eq!(description(&scene, &name), "");

    let artist = ArtistRef {
        id: (!row.artist_id.is_empty()).then(|| ArtistId(row.artist_id.to_string())),
        name: row
            .artist
            .split(", ")
            .next()
            .unwrap_or_default()
            .to_string(),
    };
    app::on_event(UiEvent::Filters(ListenFilters {
        artists: vec![artist],
        skip_explicit: false,
    }));
    scene.settle();
    assert_eq!(description(&scene, &name), WHY);
    for other in &others {
        assert_eq!(description(&scene, other), "", "another artist's song");
    }
    let listed = scene.ui.global::<SettingsData>().get_blocked_artists();
    assert_eq!(listed.row_count(), 1);

    app::on_event(UiEvent::Filters(ListenFilters::default()));
    scene.settle();
    assert_eq!(description(&scene, &name), "");
}
