//! Listening to one song beside the queue, through the real `Controller` and two voices
//! without sound, from the local server of `midstream_refusal`.
use std::sync::Arc;
use std::time::Duration;

use featherplay_controller::controller::Action;

use crate::midstream_refusal::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_queue_waits_at_its_place_while_another_song_is_listened_to() {
    let data = padded_frag_m4a();
    let len = data.len() as u64;
    let server = StreamServer::start(data, true, Some("nothing"));
    let resolver = Arc::new(FakeResolver::new(server.base.clone(), len));
    let h = Harness::start("aside", resolver).await;
    let send = |action| h.actions.send(action).unwrap();
    let plays = |id: &str| {
        let state = h.latest_state();
        state.is_some_and(|s| s.audible && s.current.is_some_and(|t| t.id.0 == id))
    };
    let sounds = |id: &str| {
        let aside = h.asides.lock().unwrap().last().cloned().flatten();
        aside.is_some_and(|a| a.sounds && a.track.id.0 == id)
    };
    let over = || h.asides.lock().unwrap().last() == Some(&None);

    send(Action::Play {
        tracks: vec![track("song-a"), track("song-b")],
        start: 0,
        radio: false,
    });
    wait_until("song-a", || plays("song-a")).await;
    send(Action::Listen(track("one")));
    wait_until("one beside it", || sounds("one")).await;
    let held = h.latest_state().unwrap();
    assert!(!held.playing && !held.audible);
    let upcoming: Vec<_> = held.upcoming.iter().map(|t| t.id.0.clone()).collect();
    assert_eq!(upcoming, ["song-b"]);
    // Straight on to another one.
    send(Action::Listen(track("two")));
    wait_until("two beside it", || sounds("two")).await;
    assert!(!h.latest_state().unwrap().playing);

    send(Action::ListenedEnough);
    wait_until("song-a again", || plays("song-a") && over()).await;
    let again = h.latest_state().unwrap();
    let step = again.position.abs_diff(held.position);
    assert!(step < Duration::from_millis(700), "{step:?} away");

    // Something else that is asked for ends it.
    send(Action::Listen(track("one")));
    wait_until("one once more", || sounds("one")).await;
    send(Action::Next);
    wait_until("song-b", || plays("song-b") && over()).await;
    // What stood still before stands still after.
    send(Action::Toggle);
    wait_until("a pause", || !h.latest_state().unwrap().playing).await;
    send(Action::Listen(track("two")));
    wait_until("two once more", || sounds("two")).await;
    send(Action::ListenedEnough);
    wait_until("quiet", over).await;
    assert!(!h.latest_state().unwrap().playing);
    // It never was in the queue.
    let ids = |s: &str| ["song-a", "song-b"].contains(&s);
    assert!(
        h.states()
            .iter()
            .all(|(_, s)| s.current.as_ref().is_none_or(|t| ids(&t.id.0)))
    );
    h.quit().await;
}
