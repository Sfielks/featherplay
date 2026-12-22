//! A song's lyrics choices (the timing nudge, the speed synced by tapping, a pick),
//! remembered per song: `{config}/lyrics.json`.

use featherplay_store::lyrics_choices::{
    CAP, LyricsChoice, LyricsChoices, LyricsPick, MAX_OFFSET_MS, MAX_SPEED, MIN_SPEED, SPEED_STEP,
};
use proptest::prelude::*;

use crate::home::TestHome;

fn nudge(ms: i32) -> LyricsChoice {
    LyricsChoice {
        nudge_ms: ms,
        ..LyricsChoice::default()
    }
}

#[test]
fn choices_load_back_by_video_id_and_the_defaults_forget_a_song() {
    let home = TestHome::new("lyrics-choices-round-trip");
    let mut choices = LyricsChoices::load(&home.paths());
    assert_eq!(choices.get("vid-a"), LyricsChoice::default());
    let picked = LyricsChoice {
        nudge_ms: 500,
        speed: 1.0458,
        tapped: true,
        pick: Some(LyricsPick::Lrclib {
            id: 7,
            synced: Some("[00:01.00]One".into()),
            plain: None,
            lyricsfile: Some("version: '1.0'".into()),
        }),
    };
    choices.set("vid-a", picked.clone());
    choices.set(
        "vid-b",
        LyricsChoice {
            pick: Some(LyricsPick::None),
            ..LyricsChoice::default()
        },
    );
    choices.save().expect("save");
    let mut back = LyricsChoices::load(&home.paths());
    assert_eq!(back.get("vid-a"), picked);
    assert_eq!(back.get("vid-b").pick, Some(LyricsPick::None));

    back.set("vid-a", LyricsChoice::default());
    back.save().expect("save");
    let text = std::fs::read_to_string(home.paths().config.join("lyrics.json")).expect("file");
    assert!(
        !text.contains("vid-a"),
        "a song back at the defaults is forgotten: {text}"
    );
}

#[test]
fn past_the_cap_the_oldest_change_goes() {
    let home = TestHome::new("lyrics-choices-cap");
    let mut choices = LyricsChoices::load(&home.paths());
    for i in 0..CAP {
        choices.set(&format!("vid-{i}"), nudge(500));
    }
    // Changed again: now the newest.
    choices.set("vid-0", nudge(-500));
    choices.set("vid-new", nudge(500));
    assert_eq!(choices.get("vid-0").nudge_ms, -500);
    assert_eq!(choices.get("vid-1"), LyricsChoice::default());
    assert_eq!(choices.get("vid-new").nudge_ms, 500);
}

#[test]
fn a_hand_edited_or_newer_file_loads_what_it_can_and_never_fails() {
    let home = TestHome::new("lyrics-choices-lenient");
    let file = home.paths().config.join("lyrics.json");
    std::fs::create_dir_all(home.paths().config).expect("config");
    std::fs::write(
        &file,
        r#"{"songs": [
            {"id": "far", "nudge_ms": 999999, "speed": 7},
            {"id": "slow", "speed": 0.1, "tapped": "yes"},
            {"id": "odd", "speed": "fast", "tapped": true},
            {"id": "text", "nudge_ms": "soon", "pick": {"kind": "none"}},
            {"id": "newer", "nudge_ms": -500, "pick": {"kind": "musixmatch", "ref": 3}},
            {"nudge_ms": 500},
            42
        ]}"#,
    )
    .expect("write");
    let choices = LyricsChoices::load(&home.paths());
    assert_eq!(choices.get("far").nudge_ms, MAX_OFFSET_MS, "clamped");
    assert_eq!(choices.get("far").speed, MAX_SPEED, "clamped");
    assert_eq!(choices.get("slow").speed, MIN_SPEED, "clamped");
    assert!(!choices.get("slow").tapped, "not a bool: not tapped");
    assert_eq!(choices.get("odd").speed, 1.0, "not a number: on speed");
    assert!(choices.get("odd").tapped);
    assert_eq!(choices.get("text").nudge_ms, 0);
    assert_eq!(choices.get("text").pick, Some(LyricsPick::None));
    assert_eq!(
        choices.get("newer"),
        nudge(-500),
        "a pick it doesn't know is none"
    );

    // Not JSON at all: no choices.
    std::fs::write(&file, "garbage {").expect("write");
    assert_eq!(
        LyricsChoices::load(&home.paths()).get("far"),
        LyricsChoice::default()
    );
}

#[test]
fn a_song_on_speed_writes_no_speed_and_an_old_file_reads_as_on_speed() {
    let home = TestHome::new("lyrics-choices-speed-keys");
    let mut choices = LyricsChoices::load(&home.paths());
    choices.set("nudged", nudge(500));
    choices.save().expect("save");
    let file = home.paths().config.join("lyrics.json");
    let text = std::fs::read_to_string(&file).expect("file");
    assert!(
        !text.contains("speed") && !text.contains("tapped"),
        "defaults aren't written, so builds before them read the same file: {text}"
    );
    // A file from before the speed: on speed, not tapped.
    std::fs::write(&file, r#"{"songs": [{"id": "old", "nudge_ms": 1500}]}"#).expect("write");
    let old = LyricsChoices::load(&home.paths()).get("old");
    assert_eq!(old, nudge(1500));
}

proptest! {
    /// Any choice within the bounds is read back as it was saved, its speed to
    /// `SPEED_STEP`.
    #[test]
    fn choices_round_trip_through_the_file(
        nudge_ms in -MAX_OFFSET_MS..=MAX_OFFSET_MS,
        speed in prop_oneof![Just(1.0), MIN_SPEED..=MAX_SPEED],
        tapped in any::<bool>(),
        none in any::<bool>(),
    ) {
        let home = TestHome::new("lyrics-choices-proptest");
        let choice = LyricsChoice {
            nudge_ms,
            speed,
            tapped,
            pick: none.then_some(LyricsPick::None),
        };
        let mut choices = LyricsChoices::load(&home.paths());
        choices.set("vid", choice.clone());
        choices.save().expect("save");
        let back = LyricsChoices::load(&home.paths()).get("vid");
        prop_assert!((back.speed - speed).abs() <= SPEED_STEP / 2.0 + 1e-12);
        prop_assert_eq!(back.clone(), choices.get("vid"));
        prop_assert_eq!(back, LyricsChoice { speed: choices.get("vid").speed, ..choice });
    }

    /// Any JSON value in the new keys reads as some choice within the bounds.
    #[test]
    fn any_speed_or_tapped_value_reads_within_bounds(
        speed in prop_oneof![
            any::<f64>().prop_map(|f| serde_json::json!(f)),
            any::<i64>().prop_map(|n| serde_json::json!(n)),
            ".*".prop_map(|s| serde_json::json!(s)),
            Just(serde_json::Value::Null),
        ],
        tapped in prop_oneof![
            any::<bool>().prop_map(|b| serde_json::json!(b)),
            any::<i64>().prop_map(|n| serde_json::json!(n)),
            Just(serde_json::Value::Null),
        ],
    ) {
        let home = TestHome::new("lyrics-choices-proptest-lenient");
        std::fs::create_dir_all(home.paths().config).expect("config");
        let file = serde_json::json!({"songs": [{"id": "x", "speed": speed, "tapped": tapped}]});
        std::fs::write(home.paths().config.join("lyrics.json"), file.to_string()).expect("write");
        let got = LyricsChoices::load(&home.paths()).get("x");
        prop_assert!((MIN_SPEED..=MAX_SPEED).contains(&got.speed));
    }
}

#[test]
fn a_damaged_choices_file_is_kept_aside_before_the_next_save() {
    let home = TestHome::new("lyrics-broken");
    let paths = home.paths();
    std::fs::create_dir_all(&paths.config).unwrap();
    std::fs::write(paths.config.join("lyrics.json"), b"{\"songs\": [").unwrap();

    let mut choices = LyricsChoices::load(&paths);
    assert!(choices.is_empty());
    choices.set("a", nudge(200));
    choices.save().unwrap();
    let kept = crate::home::named(&paths.config, "lyrics.json.broken-");
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read(&kept[0]).unwrap(), b"{\"songs\": [");
}
