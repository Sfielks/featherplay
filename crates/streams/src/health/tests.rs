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
    h.set_off("VISIONOS", Duration::from_secs(60));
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
