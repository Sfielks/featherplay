//! Syncing lyrics by tapping (the lyrics menu's "Sync by tapping"): in the mode a click on a
//! line says it starts now instead of playing from it; two taps far apart fit the lines'
//! offset and speed, kept for the song; Done ends the mode and clicks play from a line again.
//! A version's lines shown untimed because they were timed for the original show timed in the
//! mode, and stay timed once tapped. On the offscreen platform with a fixture LRCLIB record,
//! paused, on a frozen clock; no window is shown.

use std::time::{Duration, Instant};

use featherplay::offscreen;
use featherplay::snapshot::Scene;
use featherplay::ui::{LyricsData, LyricsMenu, LyricsState, Player};
use featherplay_store::{LyricsChoice, LyricsChoices, Paths};
use i_slint_core::accessibility::AccessibilityAction;
use i_slint_core::items::AccessibleRole;
use slint::ComponentHandle;

use crate::lyrics_view::advance_ms;
use crate::support::label::{self, ItemRc};
use crate::support::own_home;

/// A record of 30 lines, one every 6 s from 0:10 ("Line 1 sung here" at 0:10, line 10 at
/// 1:04), for the fixture song (6:07).
fn fixture_lyrics() {
    let mut synced = String::new();
    let mut plain = String::new();
    for i in 0..30u32 {
        let secs = 10 + i * 6;
        let text = format!("Line {} sung here", i + 1);
        synced.push_str(&format!("[{:02}:{:02}.00] {text}\n", secs / 60, secs % 60));
        plain.push_str(&text);
        plain.push('\n');
    }
    let record = serde_json::json!({
        "id": 97, "name": "Taps", "trackName": "Taps", "artistName": "Fixture",
        "albumName": "Fixture", "duration": 367.0, "instrumental": false,
        "plainLyrics": plain, "syncedLyrics": synced,
    });
    let file = own_home().join("lyrics-taps.json");
    std::fs::create_dir_all(own_home()).expect("home");
    std::fs::write(&file, record.to_string()).expect("lyrics file");
    // SAFETY: set before the scene starts any other thread.
    unsafe { std::env::set_var("FEATHERPLAY_FIXTURE_LYRICS", file) };
}

/// Now playing's full lyrics view, paused, on a frozen clock, in `state`.
fn scene(state: LyricsState) -> Scene {
    let scene = Scene::new(1280, 800, true, true).expect("scene");
    scene.sound(false).expect("player");
    scene.open("now-playing").expect("now playing");
    scene.settle();
    let data = scene.ui.global::<LyricsData>();
    data.invoke_toggle_view();
    scene.settle();
    assert_eq!(data.get_state(), state);
    offscreen::freeze_clock();
    scene
}

/// The visible buttons whose accessible label is `name`.
fn find(scene: &Scene, name: &str) -> Vec<ItemRc> {
    label::shown_where(scene, |item, l| {
        l == name && item.accessible_role() == AccessibleRole::Button
    })
}

fn press(scene: &Scene, name: &str) {
    let found = find(scene, name);
    assert_eq!(found.len(), 1, "{} visible say {name:?}", found.len());
    found[0].accessible_action(&AccessibilityAction::Default);
    scene.run_queued();
    advance_ms(scene, 300);
}

/// The lyrics menu open, and "Sync by tapping" in it pressed.
fn start_tapping(scene: &Scene) {
    let menu = scene.ui.global::<LyricsMenu>();
    scene.ui.window().take_snapshot().expect("frame");
    menu.set_open_asked(menu.get_open_asked() + 1);
    advance_ms(scene, 400);
    assert!(menu.get_open(), "the ⋯ didn't open the menu");
    press(scene, "Sync by tapping");
    assert!(!menu.get_open(), "the menu stayed open");
    assert!(scene.ui.global::<LyricsData>().get_tap_mode());
}

/// Plays from `secs` into the song (paused: the clock moves at once).
fn seek_to(scene: &Scene, secs: f32) {
    let player = scene.ui.global::<Player>();
    player.invoke_seek(secs / player.get_duration_s());
    scene.run_queued();
    advance_ms(scene, 1_000);
}

fn position(scene: &Scene) -> f32 {
    scene.ui.global::<Player>().get_position_s()
}

/// The playing song's choices as saved (they're written off the UI thread).
fn saved(scene: &Scene, ok: impl Fn(&LyricsChoice) -> bool) -> LyricsChoice {
    let id = scene
        .ctx
        .player()
        .and_then(|s| s.current)
        .expect("a song")
        .id;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let choice = LyricsChoices::load(&Paths::resolve()).get(&id.0);
        if ok(&choice) || Instant::now() > until {
            return choice;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn two_taps_far_apart_fit_the_lines_and_the_fit_is_kept_for_the_song() {
    fixture_lyrics();
    let scene = scene(LyricsState::Synced);
    let data = scene.ui.global::<LyricsData>();
    start_tapping(&scene);
    assert_eq!(find(&scene, "Done").len(), 1, "no Done in the mode");
    assert_eq!(
        data.get_tap_fit(),
        "Two lines far apart fix lyrics that drift"
    );

    // Line 1 (0:10) heard at 0:12: a click marks it and plays on from where it is.
    seek_to(&scene, 12.02);
    let first = f64::from(position(&scene));
    press(&scene, "Line 1 sung here");
    assert!(
        (f64::from(position(&scene)) - first).abs() < 0.01,
        "the tap played from the line: {}",
        position(&scene)
    );
    assert_eq!(data.get_tap_fit(), "2 s later · on speed");
    assert_eq!(data.get_current(), 0);

    // Line 10 (1:04) heard at 1:10, 54 s of lyrics later: the lines drift, 7 % slower.
    seek_to(&scene, 70.02);
    let second = f64::from(position(&scene));
    press(&scene, "Line 10 sung here");
    let speed = (second - first) / 54.0;
    let offset = first - speed * 10.0;
    assert_eq!(data.get_tap_fit(), "2 s later · 7 % slower");
    assert!(data.get_timing_moved());
    assert!(
        data.get_credit()
            .ends_with(" · synced by tapping for this song"),
        "{}",
        data.get_credit()
    );

    // Done: the mode ends, the fit stays and is kept for the song.
    press(&scene, "Done");
    assert!(!data.get_tap_mode());
    let choice = saved(&scene, |c| c.tapped);
    assert!(choice.tapped, "not kept: {choice:?}");
    assert!(
        (choice.speed - speed).abs() < 0.0001,
        "{choice:?} vs {speed}"
    );
    assert!(
        (f64::from(choice.nudge_ms) - offset * 1000.0).abs() <= 2.0,
        "{choice:?} vs {offset}"
    );

    // The lines follow the fit: line 20 (2:04) shows from 2:14.4, not 2:04.
    seek_to(&scene, 130.0);
    assert_eq!(data.get_current(), 18, "line 19 (1:58) shows from 2:08");
    seek_to(&scene, 135.0);
    assert_eq!(data.get_current(), 19);
    // A click plays from a line again, at its fitted start.
    press(&scene, "Line 20 sung here");
    let fitted = 124.0 * speed + offset;
    assert!(
        (f64::from(position(&scene)) - fitted).abs() < 0.1,
        "{} vs {fitted}",
        position(&scene)
    );

    // Reset (the menu's, in the timing row): on time again, nothing kept.
    data.invoke_reset_timing();
    advance_ms(&scene, 300);
    assert_eq!(data.get_timing(), "On time");
    let choice = saved(&scene, |c| *c == LyricsChoice::default());
    assert_eq!(choice, LyricsChoice::default());
}

#[test]
fn a_versions_untimed_lines_show_timed_once_synced_by_tapping() {
    fixture_lyrics();
    // SAFETY: set before the scene starts any other thread.
    unsafe { std::env::set_var("FEATHERPLAY_FIXTURE_COPIED_TIMING", "1") };
    let scene = scene(LyricsState::Plain);
    let data = scene.ui.global::<LyricsData>();
    assert!(data.get_retimable());

    // In the mode the copied timing shows; Done without a tap puts the words back untimed.
    start_tapping(&scene);
    assert_eq!(data.get_state(), LyricsState::Synced);
    press(&scene, "Done");
    assert_eq!(data.get_state(), LyricsState::Plain);

    // Tapped, they stay timed, with the fit, kept for the song.
    start_tapping(&scene);
    seek_to(&scene, 12.02);
    let heard = f64::from(position(&scene));
    press(&scene, "Line 1 sung here");
    press(&scene, "Done");
    assert_eq!(data.get_state(), LyricsState::Synced);
    assert_eq!(data.get_current(), 0);
    let choice = saved(&scene, |c| c.tapped);
    let offset = (heard - 10.0) * 1000.0;
    assert!(
        choice.tapped && (f64::from(choice.nudge_ms) - offset).abs() <= 1.0,
        "{choice:?} vs {offset}"
    );
}

#[test]
fn tapping_ends_when_the_full_view_leaves_the_screen_and_keeps_the_taps() {
    fixture_lyrics();
    let scene = scene(LyricsState::Synced);
    let data = scene.ui.global::<LyricsData>();

    // Another page: the mode ends as on Done, the tap kept for the song.
    start_tapping(&scene);
    seek_to(&scene, 12.02);
    press(&scene, "Line 1 sung here");
    scene.open("home").expect("home");
    advance_ms(&scene, 300);
    assert!(!data.get_tap_mode(), "still tapping on another page");
    assert!(saved(&scene, |c| c.tapped).tapped, "the tap wasn't kept");

    // Back on the full view, then the cover view: it ends too.
    scene.open("now-playing").expect("now playing");
    scene.settle();
    assert!(data.get_shown(), "Now playing didn't open on the lyrics");
    start_tapping(&scene);
    data.invoke_toggle_view();
    advance_ms(&scene, 300);
    assert!(!data.get_tap_mode(), "still tapping on the cover view");
}

/// Better lyrics coming late (a word-timed source's) while syncing by tapping wait for Done:
/// the lines being tapped stay under the taps, and the new ones show after.
#[test]
fn lyrics_coming_late_while_tapping_wait_for_done() {
    fixture_lyrics();
    let scene = scene(LyricsState::Synced);
    let data = scene.ui.global::<LyricsData>();

    start_tapping(&scene);
    seek_to(&scene, 12.02);
    press(&scene, "Line 1 sung here");
    featherplay::lyrics::late_answer_for_test(&scene.ctx, &["Late one", "Late two", "Late three"]);
    advance_ms(&scene, 300);
    assert!(data.get_tap_mode());
    assert!(
        label::shows(&scene, "Line 1 sung here") && !label::shows(&scene, "Late one"),
        "the late lines replaced the ones being tapped"
    );
    assert_eq!(featherplay::lyrics::synced_lines().len(), 30);

    press(&scene, "Done");
    assert!(!data.get_tap_mode());
    assert!(
        label::shows(&scene, "Late one"),
        "the late lines didn't come in on Done"
    );
    assert_eq!(featherplay::lyrics::synced_lines().len(), 3);
}
