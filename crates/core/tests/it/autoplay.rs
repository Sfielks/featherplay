//! What happens when a list (not a radio) runs out: autoplay continues into a radio of its
//! last track, or the list restarts from the top.

use featherplay_core::model::{RepeatMode, Track};
use featherplay_core::player::{Effect, Input, ListEnd, More, PlaybackPrefs, Player, Status};

use crate::support::{current, id, ok, track, tracks, upcoming};

fn prefs(list_end: ListEnd) -> PlaybackPrefs {
    PlaybackPrefs {
        list_end,
        ..crate::support::prefs()
    }
}

fn list(ids: &[&str], start: usize) -> Input {
    Input::PlayTracks {
        tracks: tracks(ids),
        start,
        radio: false,
    }
}

fn fetches(fx: &[Effect]) -> Vec<String> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::FetchContinuation(id) => Some(id.0.clone()),
            _ => None,
        })
        .collect()
}

/// A player in `list_end` mode, playing `ids` (a list) from `start`, audible.
fn playing(list_end: ListEnd, ids: &[&str], start: usize) -> (Player, Vec<Effect>) {
    let mut p = Player::new(prefs(list_end));
    let mut fx = p.handle(list(ids, start));
    fx.extend(p.handle(ok(ids[start])));
    fx.extend(p.handle(Input::AudioStarted));
    (p, fx)
}

#[test]
fn a_list_asks_for_autoplay_five_songs_before_its_end() {
    let (mut p, fx) = playing(ListEnd::Autoplay, &["a", "b", "c", "d", "e", "f", "g"], 0);
    assert!(fetches(&fx).is_empty());
    let fx = p.handle(Input::Next);
    assert_eq!(fetches(&fx), ["g"]);
}

#[test]
fn a_list_asks_for_autoplay_only_once() {
    let (mut p, mut fx) = playing(ListEnd::Autoplay, &["a", "b", "c"], 0);
    fx.extend(p.handle(Input::Next));
    fx.extend(p.handle(Input::Previous));
    fx.extend(p.handle(Input::Next));
    assert_eq!(fetches(&fx), ["c"]);
}

/// Next, or the end, on the last song of a list, by the list-end setting: autoplay goes on
/// into its radio (here already loaded), Restart to the top, Stop stays.
#[test]
fn the_last_song_of_a_list_leads_on_by_the_setting() {
    use Input::{AudioEnded, Next};
    let cases = [
        ("autoplay, Next", ListEnd::Autoplay, Next, "x"),
        ("autoplay, the end", ListEnd::Autoplay, AudioEnded, "x"),
        ("restart, Next", ListEnd::Restart, Next, "a"),
        ("restart, the end", ListEnd::Restart, AudioEnded, "a"),
        ("stop, Next", ListEnd::Stop, Next, "c"),
    ];
    for (case, list_end, input, want) in cases {
        let (mut p, fx) = playing(list_end, &["a", "b", "c"], 2);
        let autoplay = list_end == ListEnd::Autoplay;
        if autoplay {
            assert_eq!(fetches(&fx), ["c"], "{case}");
            p.handle(Input::ContinuationLoaded(id("c"), tracks(&["x", "y"])));
            assert_eq!(upcoming(&p), ["x", "y"], "{case}");
            assert_eq!(p.queue().autoplay_start(), Some(0), "{case}");
        } else {
            assert!(fetches(&fx).is_empty(), "{case}: fetched autoplay");
        }
        assert!(
            !p.queue().current_is_autoplay(),
            "{case}: still in the list"
        );
        p.handle(input);
        assert_eq!(current(&p).as_deref(), Some(want), "{case}");
        assert_eq!(p.queue().current_is_autoplay(), autoplay, "{case}");
        assert!(p.wants_play(), "{case}: plays on");
    }
}

#[test]
fn next_while_autoplay_is_on_its_way_waits_for_it() {
    let (mut p, _) = playing(ListEnd::Autoplay, &["a", "b", "c"], 2);
    p.handle(Input::Next);
    assert_eq!(p.status(), &Status::Loading);
    p.handle(Input::ContinuationLoaded(id("c"), tracks(&["x"])));
    assert_eq!(current(&p).as_deref(), Some("x"));
}

#[test]
fn a_failed_autoplay_leaves_the_end_as_it_was() {
    let (mut p, _) = playing(ListEnd::Autoplay, &["a", "b", "c"], 2);
    p.handle(Input::ContinuationLoaded(id("c"), Vec::new()));
    let fx = p.handle(Input::Next);
    assert_eq!((current(&p).as_deref(), fetches(&fx).len()), (Some("c"), 0));
}

#[test]
fn repeat_all_restarts_the_list_without_autoplay() {
    let mut p = Player::new(prefs(ListEnd::Autoplay));
    p.handle(Input::SetRepeat(RepeatMode::All));
    let fx = p.handle(list(&["a", "b", "c"], 2));
    assert!(fetches(&fx).is_empty());
}

#[test]
fn switching_to_repeat_all_or_restart_drops_unplayed_autoplay_songs() {
    for (case, input) in [
        ("repeat all", Input::SetRepeat(RepeatMode::All)),
        ("restart", Input::SetPrefs(prefs(ListEnd::Restart))),
    ] {
        let (mut p, _) = playing(ListEnd::Autoplay, &["a", "b", "c"], 2);
        p.handle(Input::ContinuationLoaded(id("c"), tracks(&["x", "y"])));
        assert_eq!(upcoming(&p), ["x", "y"], "{case}: before the switch");
        p.handle(input);
        assert!(upcoming(&p).is_empty(), "{case}: autoplay songs left");
        assert_eq!(p.ahead(1), [id("a")], "{case}");
    }
}

#[test]
fn shuffle_asks_for_autoplay_after_the_last_song_it_will_play() {
    let mut p = Player::new(prefs(ListEnd::Autoplay));
    p.handle(Input::SetShuffle(true));
    let mut fx = p.handle(list(&["a", "b", "c", "d"], 0));
    let first = current(&p).unwrap_or_default();
    fx.extend(p.handle(ok(&first)));
    fx.extend(p.handle(Input::AudioStarted));
    fx.extend(p.handle(Input::Next));
    let last = upcoming(&p).last().cloned();
    assert_eq!(fetches(&fx), Vec::from_iter(last));
}

#[test]
fn a_radio_continues_whatever_the_list_end_setting() {
    let mut p = Player::new(prefs(ListEnd::Restart));
    let fx = p.handle(Input::PlayTracks {
        tracks: tracks(&["a", "b"]),
        start: 0,
        radio: true,
    });
    assert_eq!(fetches(&fx), ["b"]);
}

/// Clear undone: the songs are back, the list's late page behind the rest of the list, and
/// once it was undone it cannot be again.
#[test]
fn a_cleared_queue_comes_back_with_its_late_page() {
    let mut player = Player::new(prefs(ListEnd::Stop));
    player.handle(Input::PlayTracks {
        tracks: tracks(&["a", "b", "c"]),
        start: 0,
        radio: false,
    });
    player.handle(Input::Enqueue(tracks(&["last"])));
    player.handle(Input::ClearUpcoming);
    player.handle(Input::ExtendList {
        tracks: tracks(&["d", "e"]),
        mix: false,
    });
    assert!(player.queue().upcoming().is_empty());
    player.handle(Input::UndoUpcoming);
    let back = ["b", "c", "d", "e", "last"];
    assert_eq!(upcoming(&player), back);
    player.handle(Input::UndoUpcoming);
    assert_eq!(upcoming(&player), back);

    // Another list has nothing of this one's.
    player.handle(Input::ClearUpcoming);
    player.handle(Input::PlayTracks {
        tracks: tracks(&["x", "y"]),
        start: 0,
        radio: false,
    });
    player.handle(Input::UndoUpcoming);
    assert_eq!(upcoming(&player), ["y"]);
}

/// Songs that could not be had are asked for again only when the user says so.
#[test]
fn a_continuation_that_failed_is_asked_for_again_on_request() {
    let mut p = Player::new(prefs(ListEnd::Stop));
    p.handle(Input::PlayTracks {
        tracks: tracks(&["a"]),
        start: 0,
        radio: true,
    });
    assert_eq!(p.more(), More::Loading);
    p.handle(Input::ContinuationLoaded(id("a"), Vec::new()));
    assert_eq!(p.more(), More::Failed);
    let asked = p.handle(Input::RetryContinuation);
    assert_eq!(fetches(&asked), ["a"]);
    assert_eq!(p.more(), More::Loading);
    let page: Vec<Track> = (0..9).map(|i| track(&format!("n{i}"))).collect();
    p.handle(Input::ContinuationLoaded(id("a"), page));
    assert_eq!(p.more(), More::Nothing);
}
