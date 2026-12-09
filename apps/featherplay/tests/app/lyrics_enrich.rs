//! Translate and Romanize: the round buttons beside ⋯ in Now playing's lyrics and their
//! rows in Settings > Lyrics turn the same switches, and the lines under each lyric come and
//! go with them. No network: the enriched snapshot supplies made-up answers.

use featherplay::lyrics::{self, SnapshotLyrics};
use featherplay::offscreen;
use featherplay::pages::settings;
use featherplay::snapshot::Scene;
use featherplay::ui::{LyricsData, Player};
use featherplay_store::{LyricsTranslationTarget, Settings};
use i_slint_core::accessibility::AccessibilityAction;
use i_slint_core::items::AccessibleRole;
use slint::{ComponentHandle, Model};

use crate::support::label;

/// The element labelled `name` with `role`, pressed as a screen reader does (a settings row
/// may be out of view).
fn press_as(scene: &Scene, role: AccessibleRole, name: &str) {
    label::any_where(scene, |item, l| l == name && item.accessible_role() == role)
        .first()
        .unwrap_or_else(|| panic!("no {role:?} says {name:?}"))
        .accessible_action(&AccessibilityAction::Default);
    scene.settle();
}

#[test]
fn the_round_buttons_take_the_lines_under_each_lyric_away_and_back() {
    let scene = Scene::new(1568, 900, true, false).expect("scene");
    let data = scene.ui.global::<LyricsData>();
    scene.play(false).expect("player");
    scene.open("now-playing").expect("now playing");
    data.set_full(true);
    lyrics::show_for_snapshot(&scene.ctx, SnapshotLyrics::Enriched);
    scene.settle();

    let first = "明日へ歩き出す";
    let both = format!("{first}. ashita e arukidasu. I start walking towards tomorrow");
    assert!(
        label::shows(&scene, &both),
        "the line playing has no romanization and English"
    );

    press_as(&scene, AccessibleRole::Button, "Romanize");
    assert!(!data.get_romanization_on() && !settings::lyrics_romanization());
    let english = format!("{first}. I start walking towards tomorrow");
    assert!(label::shows(&scene, &english), "the romanization stayed");

    press_as(&scene, AccessibleRole::Button, "Translate to English");
    assert!(!data.get_translation_on() && !settings::lyrics_translation());
    assert!(label::shows(&scene, first), "the English stayed");
    assert!(
        !data.get_extras(),
        "the lines stay spread apart with nothing under them"
    );

    // Back on, the session's answers return at once.
    press_as(&scene, AccessibleRole::Button, "Translate to English");
    assert!(data.get_translation_on() && settings::lyrics_translation());
    assert!(label::shows(&scene, &english));
}

#[test]
fn the_settings_rows_turn_the_same_switches() {
    let scene = Scene::new(1568, 900, true, false).expect("scene");
    let data = scene.ui.global::<LyricsData>();
    scene.play(false).expect("player");
    scene.open("settings").expect("settings");
    // Lyrics is below the fold: its rows are made a frame or two after the page.
    for _ in 0..8 {
        scene.ui.window().take_snapshot().expect("a frame");
        scene.settle_once();
    }
    scene.settle();

    // The target can be picked before any translation is enabled.
    press_as(&scene, AccessibleRole::Tab, "Brazilian Portuguese");
    assert_eq!(data.get_translation_target(), 1);
    assert!(!data.get_translation_on() && !data.get_translation_loading());

    press_as(&scene, AccessibleRole::Switch, "Translate");
    assert!(data.get_translation_on() && settings::lyrics_translation());
    press_as(&scene, AccessibleRole::Switch, "Romanize");
    assert!(data.get_romanization_on() && settings::lyrics_romanization());
    press_as(&scene, AccessibleRole::Switch, "Translate");
    assert!(!data.get_translation_on() && !settings::lyrics_translation());
    assert_eq!(
        data.get_translation_target(),
        1,
        "Translate kept the chosen language"
    );
    assert!(data.get_romanization_on(), "Romanize kept its own switch");
}

#[test]
fn switching_language_during_playback_replaces_only_the_translation_rows() {
    settings::read_at_start(Settings {
        lyrics_translation_target: LyricsTranslationTarget::BrazilianPortuguese,
        ..Settings::default()
    });
    let scene = Scene::new(1568, 900, true, false).expect("scene");
    scene.sound(true).expect("player");
    scene.open("now-playing").expect("now playing");
    let data = scene.ui.global::<LyricsData>();
    data.set_full(true);
    scene.settle();
    offscreen::freeze_clock();
    lyrics::show_for_snapshot(&scene.ctx, SnapshotLyrics::Enriched);
    assert_eq!(
        data.get_translation_target(),
        0,
        "the fixture starts in English"
    );
    let english = data.get_decorations();
    let count = english.row_count();
    let filled = || {
        english
            .iter()
            .filter(|row| !row.translation.is_empty())
            .count()
    };
    let first_batch = filled();
    assert!(first_batch > 0 && first_batch < count);
    offscreen::advance(crate::support::FRAME_60);
    let before_switch = filled();
    assert!(before_switch > first_batch && before_switch < count);
    let current = data.get_current();
    let progress = data.get_progress();
    let first = english.row_data(0).unwrap();
    data.invoke_pick_translation_target(1);
    assert_eq!(
        (data.get_current(), data.get_progress()),
        (current, progress)
    );
    assert!(!data.get_has_translation() && data.get_has_romanization());
    // Keep the old model alive so a stale timer would still be able to write to it.
    for _ in 0..count {
        offscreen::advance(crate::support::FRAME_60);
    }
    assert_eq!(
        filled(),
        before_switch,
        "the old feed continued after the switch"
    );
    let portuguese: Vec<_> = data.get_decorations().iter().collect();
    assert_eq!(portuguese.len(), count);
    assert!(
        portuguese
            .iter()
            .all(|row| row.translation.is_empty() && !row.romanization.is_empty())
    );
    let current = data.get_current();
    let progress = data.get_progress();
    data.invoke_pick_translation_target(0);
    assert!(data.get_has_translation());
    let restored = data.get_decorations();
    assert_eq!(restored.row_count(), count);
    assert_eq!(restored.row_data(0).unwrap().translation, first.translation);
    for (row, previous) in restored.iter().zip(portuguese) {
        assert!(!row.translation.is_empty());
        assert_eq!(row.romanization, previous.romanization);
    }
    assert!(scene.ui.global::<Player>().get_playing());
    assert_eq!(
        (data.get_current(), data.get_progress()),
        (current, progress)
    );
}

#[test]
fn an_english_song_keeps_its_lines_while_the_translation_is_asked_for() {
    let scene = Scene::new(1568, 900, true, false).expect("scene");
    let data = scene.ui.global::<LyricsData>();
    scene.play(false).expect("player");
    scene.open("now-playing").expect("now playing");
    data.set_full(true);
    // Latin-script lines may already match the target, so keep their spacing while waiting.
    lyrics::show_for_snapshot(&scene.ctx, SnapshotLyrics::Synced);
    data.set_translation_on(true);
    data.set_translation_loading(true);
    scene.settle();
    assert!(!data.get_has_non_latin());
    assert!(!data.get_awaiting_translation() && !data.get_extras());

    // Non-Latin lyrics show placeholders as soon as the translation is pending.
    lyrics::show_for_snapshot(&scene.ctx, SnapshotLyrics::Translating);
    scene.settle();
    assert!(data.get_awaiting_translation() && data.get_extras());
}
