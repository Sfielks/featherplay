use super::*;

const VISIONOS_URL: &str = "https://r1.example/videoplayback?id=1&c=VISIONOS&clen=5000000";
const TV_URL: &str = "https://r2.example/videoplayback?id=2&c=TVHTML5";

fn stream(url: &str) -> ResolvedStream {
    ResolvedStream {
        url: url.into(),
        mime: "audio/webm".into(),
        itag: 251,
        bitrate_kbps: 130,
        content_length: None,
        expires_at: SystemTime::now() + Duration::from_secs(3600),
        duration: None,
        available_at: None,
        video_title: None,
        first_tag: None,
        loudness_db: None,
        via: crate::Via::NativeTv,
    }
}

fn no_url() -> Result<ResolvedStream, NativeError> {
    Err(NativeError::NoUrl("format 251 has no URL".into()))
}

/// A URL is usable while its client (`c=`) is on; a client that's off says nothing of
/// another's URLs, and a URL that names none stays usable.
#[test]
fn usable_follows_the_urls_client() {
    let h = Clients::load(None);
    assert!(h.usable(VISIONOS_URL));
    h.set_urls_off("VISIONOS", Duration::from_secs(60));
    assert!(!h.usable(VISIONOS_URL));
    assert!(h.usable(TV_URL));
    assert!(h.usable("https://r3.example/videoplayback?id=3"));
}

/// The first URL refused past its first byte puts its client on probation (still on) and
/// raises the epoch, as its visitor is dropped; a second within the window turns it off.
#[test]
fn a_second_refusal_past_the_first_byte_turns_the_client_off() {
    let h = Clients::load(None);
    h.refused_midstream("VISIONOS");
    assert_eq!(h.epoch(), 1);
    assert!(h.on("VISIONOS") && h.on_probation("VISIONOS"));
    h.refused_midstream("VISIONOS");
    assert_eq!(h.epoch(), 2);
    assert!(!h.on("VISIONOS"));
    assert!(h.on("TVHTML5"), "another client stays on");
}

/// On probation, a check that plays ends it; a refused check turns the client off.
#[test]
fn a_check_on_probation_ends_it_or_turns_the_client_off() {
    let h = Clients::load(None);
    h.refused_midstream("VISIONOS");
    h.checked("VISIONOS", Check::Unknown);
    assert!(h.on_probation("VISIONOS"), "no answer: still on probation");
    h.checked("VISIONOS", Check::Plays);
    assert!(h.on("VISIONOS") && !h.on_probation("VISIONOS"));

    let h = Clients::load(None);
    h.refused_midstream("TVHTML5");
    h.checked("TVHTML5", Check::Refused);
    assert!(!h.on("TVHTML5"));
}

/// Refusals at the first byte keep the earlier rule: the first leaves the client on, its
/// next URL checked; the second turns it off.
#[test]
fn a_second_refusal_at_the_first_byte_turns_the_client_off() {
    let h = Clients::load(None);
    h.refused_at_start("VISIONOS");
    assert!(h.on("VISIONOS") && h.on_probation("VISIONOS"));
    assert_eq!(h.epoch(), 0, "nothing went off");
    h.refused_at_start("VISIONOS");
    assert!(!h.on("VISIONOS"));
    assert_eq!(h.epoch(), 1);
}

/// The URLs a dropped visitor got aren't usable any more; other visitors' are.
#[test]
fn a_dropped_visitors_urls_are_not_usable() {
    let h = Clients::load(None);
    let other = "https://r1.example/videoplayback?id=9&c=VISIONOS";
    h.issued(VISIONOS_URL, 1);
    h.issued(other, 2);
    assert_eq!(h.page_of(VISIONOS_URL), Some(1));
    h.drop_page(1);
    assert_eq!(h.epoch(), 1);
    assert!(!h.usable(VISIONOS_URL));
    assert!(h.usable(other));
}

/// Answers without URLs for three different songs in a row turn the client off for hours,
/// kept across a restart; the same song again doesn't count, and a stream ends the run.
#[test]
fn answers_without_urls_for_songs_in_a_row_turn_the_client_off_across_restarts() {
    let dir = crate::test_dir("health-no-url");
    let file = dir.join("health.json");
    let h = Clients::load(Some(file.clone()));
    for video in ["a", "a", "b"] {
        h.answered("WEB_EMBEDDED_PLAYER", video, &no_url(), true);
    }
    assert!(h.on("WEB_EMBEDDED_PLAYER"), "two songs");
    h.answered("WEB_EMBEDDED_PLAYER", "c", &no_url(), false);
    assert!(
        h.on("WEB_EMBEDDED_PLAYER"),
        "a song prepared aside doesn't count"
    );
    h.answered("WEB_EMBEDDED_PLAYER", "c", &no_url(), true);
    assert!(!h.on("WEB_EMBEDDED_PLAYER"), "three songs");
    let next = Clients::load(Some(file));
    assert!(!next.on("WEB_EMBEDDED_PLAYER"), "still off after a restart");
    next.route_changed();
    assert!(
        !next.on("WEB_EMBEDDED_PLAYER"),
        "SABR only isn't the route's"
    );

    let h = Clients::load(None);
    h.answered("TVHTML5", "a", &no_url(), true);
    h.answered("TVHTML5", "b", &no_url(), true);
    let stream = Ok(stream(TV_URL));
    h.answered("TVHTML5", "c", &stream, true);
    h.answered("TVHTML5", "d", &no_url(), true);
    assert!(h.on("TVHTML5"), "a stream ended the run");
}

/// When a time off ends, the client is back on probation, and one more failure of the
/// kind that turned it off turns it off again.
#[test]
fn a_client_back_from_a_time_off_is_on_probation_and_one_failure_from_off() {
    let h = Clients::load(None);
    let bot = Err(NativeError::Skip(
        "LOGIN_REQUIRED: Sign in to confirm you're not a bot".into(),
    ));
    for _ in 0..FAILURES {
        h.answered("VISIONOS", "a", &bot, true);
    }
    assert!(!h.on("VISIONOS"));
    h.end_off("VISIONOS");
    assert!(h.on("VISIONOS") && h.on_probation("VISIONOS"));
    h.answered("VISIONOS", "a", &bot, true);
    assert!(!h.on("VISIONOS"), "off again after one failure");

    for video in ["a", "b", "c"] {
        h.answered("WEB_EMBEDDED_PLAYER", video, &no_url(), true);
    }
    h.end_off("WEB_EMBEDDED_PLAYER");
    assert!(h.on("WEB_EMBEDDED_PLAYER"));
    h.answered("WEB_EMBEDDED_PLAYER", "d", &no_url(), true);
    assert!(!h.on("WEB_EMBEDDED_PLAYER"), "off again after one more");
}

/// A route change forgets what the old route's URLs did, the dropped visitors too.
#[test]
fn a_route_change_turns_the_clients_back_on() {
    let h = Clients::load(None);
    h.set_off("VISIONOS", Duration::from_secs(60));
    h.issued(TV_URL, 1);
    h.drop_page(1);
    h.route_changed();
    assert!(h.usable(VISIONOS_URL) && h.usable(TV_URL));
}

/// A client whose answers fail is no longer asked natively, but its URLs, which yt-dlp gets
/// with its own version and visitor, stay usable: a broken native TV request doesn't block
/// yt-dlp's TV URLs.
#[test]
fn failing_answers_stop_the_asking_not_the_urls() {
    let h = Clients::load(None);
    let failed = Err(NativeError::Failed("player API answered 400".into()));
    for video in ["a", "b", "c"] {
        h.answered("TVHTML5", video, &failed, true);
    }
    assert!(!h.on("TVHTML5"), "not asked natively");
    assert!(
        h.urls_on("TVHTML5") && h.usable(TV_URL),
        "its URLs still go"
    );
    assert!(!h.far_check("TVHTML5"));
}

/// A request that got no answer is the connection's doing: a blip failing every resolve
/// at once turns no client off.
#[test]
fn network_errors_dont_count() {
    let h = Clients::load(None);
    let blip = Err(NativeError::Network("player API: connect timed out".into()));
    for video in ["a", "b", "c", "d"] {
        h.answered("VISIONOS", video, &blip, true);
    }
    assert!(h.on("VISIONOS"));
    assert_eq!(h.epoch(), 0);
}

/// The signed-in music web player is left out: its refusals turn nothing off and its URLs
/// stay usable.
#[test]
fn the_signed_in_client_is_not_tracked() {
    let h = Clients::load(None);
    let url = "https://r1.example/videoplayback?id=1&c=WEB_REMIX";
    h.refused_midstream(SIGNED);
    h.refused_midstream(SIGNED);
    h.refused_at_start(SIGNED);
    h.checked(SIGNED, Check::Refused);
    assert!(h.usable(url) && !h.on_probation(SIGNED));
    assert_eq!(h.epoch(), 0);
}

/// A visitor dropped once isn't dropped again: the second time says so and changes nothing.
#[test]
fn a_page_is_dropped_once() {
    let h = Clients::load(None);
    assert!(h.drop_page(3));
    assert!(!h.drop_page(3));
    assert_eq!(h.epoch(), 1);
}

/// Back from a time off for refused URLs, one refused check turns them off again at once,
/// however long ago the refusals that turned them off were; a check that plays ends it.
#[test]
fn a_refused_check_after_a_time_off_for_refusals_turns_the_urls_off_again() {
    let h = Clients::load(None);
    h.set_urls_off("VISIONOS", REFUSED_FOR);
    h.end_off("VISIONOS");
    assert!(h.urls_on("VISIONOS") && h.on_probation("VISIONOS"));
    h.checked("VISIONOS", Check::Refused);
    assert!(!h.urls_on("VISIONOS"), "off again after one refused check");

    let h = Clients::load(None);
    h.set_urls_off("VISIONOS", REFUSED_FOR);
    h.end_off("VISIONOS");
    h.checked("VISIONOS", Check::Plays);
    h.refused_at_start("VISIONOS");
    assert!(h.urls_on("VISIONOS"), "a check that played ended it");
}

/// A client whose URLs are off has its URLs read past the first MiB; one that plays turns
/// them back on (the URL yt-dlp gave was the only route left).
#[test]
fn a_far_check_that_plays_turns_the_urls_back_on() {
    let h = Clients::load(None);
    h.set_urls_off("TVHTML5", REFUSED_FOR);
    assert!(h.far_check("TVHTML5") && !h.usable(TV_URL));
    h.checked("TVHTML5", Check::Refused);
    assert!(!h.usable(TV_URL), "still off");
    h.checked("TVHTML5", Check::Plays);
    assert!(h.usable(TV_URL) && !h.far_check("TVHTML5"));
}

/// The save makes its folder, and leaves no temporary file behind.
#[test]
fn the_save_makes_its_folder() {
    let dir = crate::test_dir("health-save");
    let file = dir.join("resolver").join("health.json");
    let h = Clients::load(Some(file.clone()));
    for video in ["a", "b", "c"] {
        h.answered("WEB_EMBEDDED_PLAYER", video, &no_url(), true);
    }
    assert!(file.is_file());
    let names: Vec<_> = std::fs::read_dir(file.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["health.json"]);
}

/// A bad entry is skipped, the others kept; a file that isn't an object, or is too big,
/// gives nothing.
#[test]
fn a_saved_file_is_read_leniently() {
    let saved = parse_saved(
        r#"{"WEB_EMBEDDED_PLAYER": 1900000000, "TVHTML5": "soon", "VISIONOS": -1,
            "../x": 5, "": 5, "ANDROID": 1.5, "IOS": null}"#,
    );
    assert_eq!(saved, [("WEB_EMBEDDED_PLAYER".to_string(), 1_900_000_000)]);
    assert!(parse_saved("[1, 2]").is_empty());
    assert!(parse_saved(r#"{"VISIONOS": 1"#).is_empty(), "cut short");

    let dir = crate::test_dir("health-big");
    let file = dir.join("health.json");
    let pad = " ".repeat(SAVED_MAX as usize);
    std::fs::write(
        &file,
        format!(r#"{{"WEB_EMBEDDED_PLAYER": 1900000000}}{pad}"#),
    )
    .unwrap();
    assert!(read_saved(&file).is_empty());
}

mod props {
    use proptest::prelude::*;
    use serde_json::{Map, Value};

    use super::super::{SAVED_CLIENTS, parse_saved};
    use crate::lenient::test_support::{arb_json_value, arb_tricky_string};

    fn arb_name() -> impl Strategy<Value = String> {
        "[A-Z][A-Z0-9_]{0,20}"
    }

    proptest! {
        /// Whatever is mixed in, the valid entries come back as they were saved, and no
        /// other: a bad entry costs only itself.
        #[test]
        fn valid_entries_survive_any_junk(
            valid in prop::collection::btree_map(arb_name(), any::<u64>(), 0..SAVED_CLIENTS / 2),
            junk in prop::collection::vec((arb_tricky_string(), arb_json_value()), 0..8),
        ) {
            let mut map = Map::new();
            for (name, value) in junk {
                // A junk entry under a valid name with a number would be a valid one.
                if !value.is_u64() {
                    map.insert(name, value);
                }
            }
            for (name, until) in &valid {
                map.insert(name.clone(), Value::from(*until));
            }
            let mut got = parse_saved(&Value::Object(map).to_string());
            got.sort();
            let want: Vec<(String, u64)> = valid.into_iter().collect();
            prop_assert_eq!(got, want);
        }

        /// Any text at all reads as some entries, never a panic, and never more than
        /// `SAVED_CLIENTS`.
        #[test]
        fn any_text_reads(text in any::<String>()) {
            prop_assert!(parse_saved(&text).len() <= SAVED_CLIENTS);
        }
    }
}
