//! Listening filters in the player: blocked artists and "Skip explicit songs" are passed
//! over when moving on, as disliked songs are; one started directly still plays.

use featherplay_core::filters::ListenFilters;
use featherplay_core::model::{ArtistRef, Track};
use featherplay_core::player::{Input, Player, Status};

use crate::support::{current, id, ok, prefs, resolves, run, track};

fn by(s: &str, artist: &str) -> Track {
    Track {
        artists: vec![ArtistRef {
            id: None,
            name: artist.into(),
        }],
        ..track(s)
    }
}

fn blocking(artist: &str) -> ListenFilters {
    let mut f = ListenFilters::default();
    f.block(ArtistRef {
        id: None,
        name: artist.into(),
    });
    f
}

fn playing(p: &mut Player, tracks: Vec<Track>, start: usize, radio: bool) {
    let first = tracks[start].id.0.clone();
    run(
        p,
        Input::PlayTracks {
            tracks,
            start,
            radio,
        },
    );
    run(p, ok(&first));
    run(p, Input::AudioStarted);
}

#[test]
fn moving_on_passes_over_a_blocked_artist_and_explicit_songs() {
    let mut p = Player::new(prefs());
    run(
        &mut p,
        Input::SetFilters(ListenFilters {
            skip_explicit: true,
            ..blocking("X")
        }),
    );
    let explicit = Track {
        explicit: true,
        ..track("c")
    };
    playing(
        &mut p,
        vec![track("a"), by("b", "x"), explicit, track("d")],
        0,
        false,
    );
    run(&mut p, Input::AudioEnded);
    assert_eq!(current(&p).as_deref(), Some("d"));
}

#[test]
fn a_blocked_song_started_directly_still_plays() {
    let mut p = Player::new(prefs());
    run(&mut p, Input::SetFilters(blocking("X")));
    let fx = run(
        &mut p,
        Input::PlayTracks {
            tracks: vec![track("a"), by("b", "X")],
            start: 1,
            radio: false,
        },
    );
    assert_eq!(resolves(&fx), ["b"]);
}

#[test]
fn blocking_the_next_tracks_artist_moves_the_preload_on() {
    let mut p = Player::new(prefs());
    playing(&mut p, vec![track("a"), by("b", "X"), track("c")], 0, false);
    let fx = run(&mut p, Input::SetFilters(blocking("X")));
    assert_eq!(resolves(&fx), ["c"]);
    let fx = run(&mut p, Input::SetFilters(ListenFilters::default()));
    assert_eq!(resolves(&fx), ["b"]);
}

/// A radio whose next batch is all blocked doesn't fetch batch after batch: it stops.
#[test]
fn a_radio_of_blocked_songs_stops_after_one_continuation() {
    let mut p = Player::new(prefs());
    run(&mut p, Input::SetFilters(blocking("X")));
    playing(&mut p, vec![track("a")], 0, true);
    run(&mut p, Input::AudioEnded);
    let batch = (0..20).map(|i| by(&format!("x{i}"), "X")).collect();
    let fx = run(&mut p, Input::ContinuationLoaded(id("a"), batch));
    assert_eq!(p.status(), &Status::Idle);
    assert!(
        !fx.iter()
            .any(|e| matches!(e, featherplay_core::player::Effect::FetchContinuation(_))),
        "{fx:?}"
    );
}
