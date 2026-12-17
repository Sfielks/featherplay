//! Find on a 5,000-song playlist, on the offscreen platform with fixture data (nothing goes
//! out): the page is the fixtures' own playlist grown to 5,000 songs (shown again through
//! Back, as the page kept it), read without entries as the fixtures' other lists are.

use std::time::{Duration, Instant};

use featherplay::offscreen;
use featherplay::pages::ahead::{self, Answer};
use featherplay::pages::playlist::tools;
use featherplay::snapshot::Scene;
use featherplay::ui::PlaylistData;
use featherplay_core::model::{PlaylistId, Track, TrackId};
use featherplay_ytm::{Playlist, PlaylistSummary};
use slint::{ComponentHandle, Model};

use crate::support::FRAME_60;

const SONGS: usize = 5000;

/// The fixtures' own playlist page showing `SONGS` songs: its songs over and over, each with
/// its own id and number in the title.
fn big_playlist() -> Scene {
    let scene = Scene::new(1280, 800, true, true).expect("scene");
    scene.open("playlist").expect("playlist");
    scene.settle();
    let data = scene.ui.global::<PlaylistData>();
    assert!(data.get_tools());
    let page = scene.ctx.current_page();
    let (some, ..) = tools::whole();
    let tracks: Vec<Track> = (0..SONGS)
        .map(|i| {
            let mut t = some[i % some.len()].clone();
            t.id = TrackId(format!("{}-{i}", t.id.0));
            t.title = format!("{} {i}", t.title);
            t
        })
        .collect();
    let summary = PlaylistSummary {
        id: PlaylistId(data.get_id().to_string()),
        title: "Five thousand".into(),
        author: None,
        count: Some(SONGS as u32),
        views: None,
        avatar: None,
        thumbnail: None,
        owned: true,
    };
    let whole = Playlist {
        summary,
        tracks,
        pages: 1,
        // Read without entries: Find took one for each row and stopped the app (2026-12-17).
        entries: Vec::new(),
        added: Vec::new(),
        editable: true,
        saved: None,
    };
    ahead::showing(&page, Answer::Playlist(Ok((whole, None))), ahead::changes());
    scene.open("home").expect("home");
    scene.settle();
    scene.ctx.back();
    scene.settle();
    assert_eq!(
        data.get_tracks().row_count(),
        SONGS,
        "the page shows them all"
    );
    offscreen::freeze_clock();
    scene
}

/// One frame: the clock on, the timers due run, the window drawn.
fn frame(scene: &Scene) {
    offscreen::advance(FRAME_60);
    scene.run_queued();
    offscreen::present(scene.ui.window()).expect("present");
}

/// Types `text` into Find a key at a time, a frame after each: the time each key took, to its
/// frame drawn.
fn type_keys(scene: &Scene, text: &str) -> Vec<Duration> {
    let data = scene.ui.global::<PlaylistData>();
    let mut typed = String::new();
    let mut took = Vec::new();
    for c in text.chars() {
        typed.push(c);
        let t = Instant::now();
        data.set_find(typed.as_str().into());
        data.invoke_find_changed();
        frame(scene);
        took.push(t.elapsed());
    }
    took
}

/// Find's runs and the rows lit since `from` (`tools::find_counts`).
fn counted(from: (u64, u64)) -> (u64, u64) {
    let (runs, lit) = tools::find_counts();
    (runs - from.0, lit - from.1)
}

/// Two keys before a frame (typed faster than the view is worked out) run Find once, and
/// only the rows Slint makes are lit: a frame lights the rows on screen, not the 5,000 that
/// hold the first letter. A row far down is lit when it's asked for.
#[test]
fn a_burst_of_keys_runs_find_once_and_lights_only_the_rows_shown() {
    let scene = big_playlist();
    let data = scene.ui.global::<PlaylistData>();
    frame(&scene);

    let from = tools::find_counts();
    data.set_find("e".into());
    data.invoke_find_changed();
    frame(&scene);
    let (runs, lit) = counted(from);
    let all = data.get_tracks().row_count();
    eprintln!("MEASURE e: {runs} run(s), {lit} rows lit, {all} rows shown");
    assert_eq!(runs, 1);
    assert!(all > SONGS / 2, "most songs hold an e: {all}");
    assert!(lit <= 60, "{lit} rows lit for a frame of {all}");

    let from = tools::find_counts();
    data.set_find("t".into());
    data.invoke_find_changed();
    data.set_find("th".into());
    data.invoke_find_changed();
    frame(&scene);
    let (runs, lit) = counted(from);
    let shown = data.get_tracks().row_count();
    eprintln!("MEASURE t, th: {runs} run(s), {lit} rows lit, {shown} rows shown");
    assert_eq!(runs, 1, "two keys before a frame ran Find {runs} times");
    assert!(lit <= 60, "{lit} rows lit for a frame of {shown}");
    assert!(shown > 0 && shown < all, "{shown} rows hold th");
    assert_eq!(data.get_found(), format!("{shown} of {SONGS}"));

    let lit = data.get_lit();
    assert_eq!(lit.row_count(), shown);
    let last = lit.row_data(shown - 1).expect("the last row's match");
    assert!(
        [last.title.hit, last.artist.hit, last.album.hit]
            .iter()
            .any(|h| h.to_lowercase() == "th"),
        "the last row isn't lit"
    );
}

/// The time a key takes, to its frame drawn, on 5,000 songs (printed; a measurement).
#[test]
#[ignore = "a measurement"]
fn measure_find_on_5000_rows() {
    let scene = big_playlist();
    frame(&scene);
    eprintln!("MEASURE find e: {:?}", type_keys(&scene, "e"));
    eprintln!("MEASURE find the: {:?}", type_keys(&scene, "the"));
}
