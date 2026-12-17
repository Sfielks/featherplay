//! Two sockets in one room on a real relay: `npm run dev` in `relay/` (a local relay on
//! 127.0.0.1:8787), then this test with `FEATHERPLAY_TEST_RELAY=http://127.0.0.1:8787`.
//! Without it the test says so and passes: it needs node.

use std::time::Duration;

use featherplay_integrations::together::socket::{self, Event, Target};
use featherplay_integrations::together::{ClientMsg, PlayState, RelayMsg, RoomCode, RoomTrack};
use tokio::sync::mpsc;

type Events = mpsc::UnboundedReceiver<Event>;

fn open(relay: &str, target: Target, name: &str) -> (mpsc::UnboundedSender<ClientMsg>, Events) {
    let (out, outbox) = mpsc::unbounded_channel();
    let (tx, events) = mpsc::unbounded_channel();
    tokio::spawn(socket::run(
        relay.into(),
        target,
        name.into(),
        outbox,
        move |e| {
            let _ = tx.send(e);
        },
    ));
    (out, events)
}

/// The next relay message that `pick` takes, skipping the rest.
async fn next<T>(events: &mut Events, pick: impl Fn(RelayMsg) -> Option<T>) -> T {
    let wait = async {
        loop {
            match events.recv().await.expect("the socket ended") {
                Event::Message(m) => {
                    if let Some(t) = pick(*m) {
                        return t;
                    }
                }
                Event::Opened => {}
                other => panic!("the socket ended: {other:?}"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("in time")
}

#[tokio::test]
async fn two_sockets_share_a_room_on_a_local_relay() {
    let Ok(relay) = std::env::var("FEATHERPLAY_TEST_RELAY") else {
        eprintln!("skipped: set FEATHERPLAY_TEST_RELAY to a local relay (relay/: npm run dev)");
        return;
    };
    let (host, mut host_events) = open(&relay, Target::Create, "Ana");
    let welcome = next(&mut host_events, |m| match m {
        RelayMsg::Welcome(w) => Some(w),
        _ => None,
    })
    .await;
    let code = RoomCode::parse(&welcome.code).expect("a code");
    let peek = socket::peek(&relay, &code).await.expect("a peek");
    assert_eq!(peek.host.as_deref(), Some("Ana"));

    let target = Target::Join {
        code,
        host_token: None,
    };
    let (_guest, mut guest_events) = open(&relay, target, "");
    let joined = next(&mut guest_events, |m| match m {
        RelayMsg::Welcome(w) => Some(w),
        _ => None,
    })
    .await;
    let names: Vec<_> = joined.members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Ana", "Guest 2"]);

    let song = RoomTrack {
        id: "dQw4w9WgXcQ".into(),
        title: "Song".into(),
        artists: vec!["Band".into()],
        album: None,
        duration_ms: Some(200_000),
        thumbnail: None,
    };
    host.send(ClientMsg::State(PlayState {
        track: Some(song.clone()),
        position_ms: 4000,
        playing: true,
        up_next: Vec::new(),
    }))
    .unwrap();
    let state = next(&mut guest_events, |m| match m {
        RelayMsg::State(s) => Some(s),
        _ => None,
    })
    .await;
    assert_eq!(state.play.track, Some(song));
    assert_eq!(state.play.position_ms, 4000);

    host.send(ClientMsg::Leave).unwrap();
    let reason = next(&mut guest_events, |m| match m {
        RelayMsg::Ended { reason } => Some(reason),
        _ => None,
    })
    .await;
    assert_eq!(reason, "host_left");
}
