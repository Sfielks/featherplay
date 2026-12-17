//! End-to-end controller tests for playlist tools:
//! - Undoable playlist song removal (hold, undo, flush on leaving page, flush on quit,
//!   timer expiry, second removal flushing the previous one, a refused write).
//! - Save queue as playlist (default name from "Playing from", custom name + privacy,
//!   empty queue, signed out).
//! - Selection actions (`PlaylistView::play_selected_next`, `remove_selected` + Undo).

use std::sync::Arc;
use std::time::Duration;

use featherplay_controller::catalog::{Catalog, Source};
use featherplay_controller::controller::{
    Action, Controller, PlayingFrom, PlaylistAction, PlaylistEvent, QueueAction, ResolveFuture,
    TestResolver, UiEvent, UiLink,
};
use featherplay_controller::fixtures::Fixtures;
use featherplay_controller::playlist_tools::{
    PlaylistSort, PlaylistView, SelectMode, SortDirection,
};
use featherplay_core::model::{LikeStatus, PlaylistId, Track, TrackId, VideoType};
use featherplay_store::{Paths, Settings};
use featherplay_ytm::{
    ApiError, EntryId, Playlist, PlaylistPrivacy, PlaylistRemove, PlaylistSummary, YtMusic,
};
use tokio::sync::mpsc;

use crate::test_home;

struct NoopResolver;

impl TestResolver for NoopResolver {
    fn resolve(&self, _: &TrackId) -> ResolveFuture<'_> {
        Box::pin(std::future::pending())
    }
    fn refused(&self, _: &TrackId, _: &str, _: u64) {}
    fn usable(&self, _: &str) -> bool {
        true
    }
    fn health_epoch(&self) -> u64 {
        0
    }
}

fn track(id: &str, title: &str) -> Track {
    Track {
        id: TrackId(id.into()),
        title: title.into(),
        artists: Vec::new(),
        album: None,
        duration: Some(Duration::from_secs(180)),
        video_type: VideoType::Song,
        thumbnail: None,
        like: LikeStatus::Indifferent,
        counterpart: None,
        library: None,
    }
}

fn item(entry: &str, video: &str) -> PlaylistRemove {
    PlaylistRemove {
        entry: EntryId(entry.into()),
        track: TrackId(video.into()),
    }
}

struct Harness {
    _home: crate::TestHome,
    actions: mpsc::UnboundedSender<Action>,
    _commands: mpsc::UnboundedSender<featherplay_integrations::UiCommand>,
    events: mpsc::UnboundedReceiver<UiEvent>,
    thread: std::thread::JoinHandle<()>,
}

impl Harness {
    async fn start(name: &str, source: Source, hold: Option<Duration>) -> Self {
        let home = test_home(name);
        let paths = Paths {
            config: home.join("config"),
            cache: home.join("cache"),
            state: home.join("state"),
        };
        let rt = tokio::runtime::Handle::current();
        let catalog = Catalog::new(rt.clone()).expect("catalog");
        catalog.set(source);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (act_tx, act_rx) = mpsc::unbounded_channel();
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let ui = UiLink {
            commands: cmd_rx,
            controls: cmd_tx.downgrade(),
            actions: act_rx,
            events: Box::new(move |ev| {
                let _ = ev_tx.send(ev);
            }),
            catalog,
        };
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let thread = std::thread::spawn(move || {
            rt.block_on(async move {
                let settings = Settings {
                    autoplay: false,
                    ..Settings::default()
                };
                let mut controller = Controller::start_with_test_resolver(
                    paths,
                    ui,
                    settings,
                    Arc::new(NoopResolver),
                )
                .await
                .expect("start controller");
                if let Some(hold) = hold {
                    controller.set_removal_hold(hold);
                }
                let _ = ready_tx.send(());
                controller.run().await;
            });
        });
        ready_rx.await.expect("controller started");
        Self {
            _home: home,
            actions: act_tx,
            _commands: cmd_tx,
            events: ev_rx,
            thread,
        }
    }

    async fn next_playlist_event(&mut self) -> PlaylistEvent {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match self.events.recv().await.expect("events open") {
                    UiEvent::Playlist(ev) => return ev,
                    _ => continue,
                }
            }
        })
        .await
        .expect("playlist event within timeout")
    }

    async fn quit(self) -> Vec<PlaylistEvent> {
        let _ = self.actions.send(Action::Quit);
        let thread = self.thread;
        tokio::time::timeout(
            Duration::from_secs(3),
            tokio::task::spawn_blocking(move || thread.join().expect("controller thread ok")),
        )
        .await
        .expect("controller quit within timeout")
        .expect("join ok");
        let mut rest = Vec::new();
        let mut events = self.events;
        while let Ok(ev) = events.try_recv() {
            if let UiEvent::Playlist(p) = ev {
                rest.push(p);
            }
        }
        rest
    }
}

fn fixtures() -> Source {
    Source::Fixtures(Arc::new(Fixtures::load().expect("fixtures")))
}

#[tokio::test]
async fn hold_and_undo_cancels_removal_without_sending() {
    let mut h = Harness::start("pt-undo", fixtures(), Some(Duration::from_secs(60))).await;
    let pl = PlaylistId("PLmine".into());
    let items = vec![item("e1", "v1"), item("e2", "v2")];
    h.actions
        .send(Action::Playlist(PlaylistAction::Remove {
            playlist: pl.clone(),
            items: items.clone(),
        }))
        .unwrap();

    let id = match h.next_playlist_event().await {
        PlaylistEvent::PendingRemoval(Some(state)) => {
            assert_eq!(state.playlist, pl);
            assert_eq!(state.count, 2);
            state.id
        }
        other => panic!("expected PendingRemoval(Some), got {other:?}"),
    };

    h.actions
        .send(Action::Playlist(PlaylistAction::UndoRemoval(Some(id))))
        .unwrap();
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::PendingRemoval(None)
    );
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::RemovalUndone {
            id,
            playlist: pl,
            items,
        }
    );

    // Quitting now must not send anything because Undo cancelled the held removal.
    let tail = h.quit().await;
    assert!(
        tail.is_empty(),
        "undone removal should not flush on quit: {tail:?}"
    );
}

/// A refused write hands back the removal's id, items and error, for the page to put the
/// rows back and say so.
#[tokio::test]
async fn a_refused_removal_reports_its_rows_and_error() {
    let guest = Source::SignedOut(YtMusic::guest().expect("guest"));
    let mut h = Harness::start("pt-refused", guest, Some(Duration::from_secs(60))).await;
    let pl = PlaylistId("PLmine".into());
    let items = vec![item("e1", "v1")];
    h.actions
        .send(Action::Playlist(PlaylistAction::Remove {
            playlist: pl.clone(),
            items: items.clone(),
        }))
        .unwrap();
    let PlaylistEvent::PendingRemoval(Some(state)) = h.next_playlist_event().await else {
        panic!("expected PendingRemoval(Some)");
    };
    h.actions
        .send(Action::Playlist(PlaylistAction::FlushRemoval(None)))
        .unwrap();
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::PendingRemoval(None)
    );
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::RemovalFinished {
            id: state.id,
            playlist: pl,
            items,
            error: Some(ApiError::SignInRequired),
        }
    );
    h.quit().await;
}

#[tokio::test]
async fn leaving_the_page_flushes_only_that_playlists_removal() {
    let mut h = Harness::start("pt-flush", fixtures(), Some(Duration::from_secs(60))).await;
    let pl = PlaylistId("PLmine".into());
    let items = vec![item("e1", "v1")];
    h.actions
        .send(Action::Playlist(PlaylistAction::Remove {
            playlist: pl.clone(),
            items: items.clone(),
        }))
        .unwrap();

    let id = match h.next_playlist_event().await {
        PlaylistEvent::PendingRemoval(Some(state)) => state.id,
        other => panic!("expected PendingRemoval(Some), got {other:?}"),
    };

    // Flushing a different playlist leaves this one held.
    h.actions
        .send(Action::Playlist(PlaylistAction::FlushRemoval(Some(
            PlaylistId("PLother".into()),
        ))))
        .unwrap();
    // Leaving this playlist flushes it immediately.
    h.actions
        .send(Action::Playlist(PlaylistAction::FlushRemoval(Some(
            pl.clone(),
        ))))
        .unwrap();

    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::PendingRemoval(None)
    );
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::RemovalFinished {
            id,
            playlist: pl,
            items,
            error: None,
        }
    );
    h.quit().await;
}

#[tokio::test]
async fn closing_the_app_flushes_pending_removal_before_exit() {
    let mut h = Harness::start("pt-quit", fixtures(), Some(Duration::from_secs(60))).await;
    let pl = PlaylistId("PLmine".into());
    let items = vec![item("e1", "v1")];
    h.actions
        .send(Action::Playlist(PlaylistAction::Remove {
            playlist: pl.clone(),
            items: items.clone(),
        }))
        .unwrap();

    let id = match h.next_playlist_event().await {
        PlaylistEvent::PendingRemoval(Some(state)) => state.id,
        other => panic!("expected PendingRemoval(Some), got {other:?}"),
    };

    let tail = h.quit().await;
    assert_eq!(
        tail,
        vec![
            PlaylistEvent::PendingRemoval(None),
            PlaylistEvent::RemovalFinished {
                id,
                playlist: pl,
                items,
                error: None,
            },
        ]
    );
}

#[tokio::test]
async fn hold_timer_expiry_and_second_removal_send_as_expected() {
    let mut h = Harness::start("pt-timer", fixtures(), Some(Duration::from_millis(60))).await;
    let pl = PlaylistId("PLmine".into());

    // First removal expires on its own timer.
    h.actions
        .send(Action::Playlist(PlaylistAction::Remove {
            playlist: pl.clone(),
            items: vec![item("e1", "v1")],
        }))
        .unwrap();
    let id1 = match h.next_playlist_event().await {
        PlaylistEvent::PendingRemoval(Some(state)) => state.id,
        other => panic!("expected PendingRemoval(Some), got {other:?}"),
    };
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::PendingRemoval(None)
    );
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::RemovalFinished {
            id: id1,
            playlist: pl.clone(),
            items: vec![item("e1", "v1")],
            error: None,
        }
    );

    // Starting a second removal while one is held flushes the previous immediately.
    h.actions
        .send(Action::Playlist(PlaylistAction::Remove {
            playlist: pl.clone(),
            items: vec![item("e2", "v2")],
        }))
        .unwrap();
    let id2 = match h.next_playlist_event().await {
        PlaylistEvent::PendingRemoval(Some(state)) => state.id,
        other => panic!("expected PendingRemoval(Some), got {other:?}"),
    };
    h.actions
        .send(Action::Playlist(PlaylistAction::Remove {
            playlist: pl.clone(),
            items: vec![item("e3", "v3")],
        }))
        .unwrap();

    let mut saw_pending_3 = false;
    let mut saw_finished_2 = false;
    let mut saw_finished_3 = false;
    while !(saw_pending_3 && saw_finished_2 && saw_finished_3) {
        match h.next_playlist_event().await {
            PlaylistEvent::PendingRemoval(Some(state)) if state.id > id2 => {
                saw_pending_3 = true;
            }
            PlaylistEvent::RemovalFinished {
                id, error: None, ..
            } if id == id2 => {
                saw_finished_2 = true;
            }
            PlaylistEvent::RemovalFinished {
                id, error: None, ..
            } if id > id2 => {
                saw_finished_3 = true;
            }
            PlaylistEvent::PendingRemoval(None) => {}
            other => panic!("unexpected event: {other:?}"),
        }
    }
    h.quit().await;
}

#[tokio::test]
async fn save_queue_defaults_name_from_playing_from_and_checks_empty_and_signed_out() {
    let mut h = Harness::start("pt-save-queue", fixtures(), None).await;

    // Empty queue fails cleanly without a write.
    h.actions
        .send(Action::Playlist(PlaylistAction::SaveQueueAsPlaylist {
            title: None,
            privacy: PlaylistPrivacy::Private,
        }))
        .unwrap();
    match h.next_playlist_event().await {
        PlaylistEvent::QueueSaved {
            title,
            count,
            result: Err(ApiError::Parse(_)),
        } => {
            assert_eq!(title, "Queue");
            assert_eq!(count, 0);
        }
        other => panic!("expected empty-queue error, got {other:?}"),
    }

    // Play 3 tracks from index 1 ("Late night drive") -> queue has 2 tracks (current + 1 upcoming).
    h.actions
        .send(Action::Queue(QueueAction::PlayFrom {
            tracks: vec![track("t0", "Past"), track("t1", "Now"), track("t2", "Next")],
            start: 1,
            radio: false,
            from: PlayingFrom::named("Late night drive"),
        }))
        .unwrap();

    // Blank/None title defaults from "Playing from".
    h.actions
        .send(Action::Playlist(PlaylistAction::SaveQueueAsPlaylist {
            title: Some("   ".into()),
            privacy: PlaylistPrivacy::Private,
        }))
        .unwrap();
    match h.next_playlist_event().await {
        PlaylistEvent::QueueSaved {
            title,
            count,
            result: Ok(id),
        } => {
            assert_eq!(title, "Late night drive");
            assert_eq!(count, 2);
            assert!(!id.0.is_empty());
        }
        other => panic!("expected default-named QueueSaved, got {other:?}"),
    }

    // Explicit custom title + Unlisted privacy.
    h.actions
        .send(Action::Playlist(PlaylistAction::SaveQueueAsPlaylist {
            title: Some("Road trip".into()),
            privacy: PlaylistPrivacy::Unlisted,
        }))
        .unwrap();
    match h.next_playlist_event().await {
        PlaylistEvent::QueueSaved {
            title,
            count,
            result: Ok(_),
        } => {
            assert_eq!(title, "Road trip");
            assert_eq!(count, 2);
        }
        other => panic!("expected custom QueueSaved, got {other:?}"),
    }
    h.quit().await;

    // Signed out reports SignInRequired.
    let guest = Source::SignedOut(YtMusic::guest().expect("guest"));
    let mut h = Harness::start("pt-save-signed-out", guest, None).await;
    h.actions
        .send(Action::Play {
            tracks: vec![track("t1", "Now")],
            start: 0,
            radio: false,
        })
        .unwrap();
    h.actions
        .send(Action::Playlist(PlaylistAction::SaveQueueAsPlaylist {
            title: Some("Mine".into()),
            privacy: PlaylistPrivacy::Private,
        }))
        .unwrap();
    match h.next_playlist_event().await {
        PlaylistEvent::QueueSaved {
            result: Err(ApiError::SignInRequired),
            ..
        } => {}
        other => panic!("expected SignInRequired, got {other:?}"),
    }
    h.quit().await;
}

#[tokio::test]
async fn selection_play_next_and_optimistic_remove_with_undo_work_with_controller() {
    let mut h = Harness::start("pt-select-flow", fixtures(), Some(Duration::from_secs(60))).await;

    let playlist = Playlist {
        summary: PlaylistSummary {
            id: PlaylistId("PLmine".into()),
            title: "Mix".into(),
            author: None,
            count: Some(3),
            views: None,
            avatar: None,
            thumbnail: None,
            owned: true,
        },
        tracks: vec![track("a", "Zeta"), track("b", "Alpha"), track("c", "Mid")],
        pages: 1,
        entries: vec![
            Some(EntryId("e0".into())),
            Some(EntryId("e1".into())),
            Some(EntryId("e2".into())),
        ],
        added: vec![Some(10), Some(20), Some(30)],
        editable: true,
        saved: None,
    };

    let mut view = PlaylistView::new(playlist);
    view.set_sort(PlaylistSort::Title, SortDirection::Ascending);
    // Display order: b ("Alpha"), c ("Mid"), a ("Zeta").
    view.click(0, SelectMode::Single);
    view.click(1, SelectMode::Range);

    // Seed queue with track "now", then send Play Next for the selection [b, c].
    h.actions
        .send(Action::Play {
            tracks: vec![track("now", "Now"), track("tail", "Tail")],
            start: 0,
            radio: false,
        })
        .unwrap();
    h.actions
        .send(view.play_selected_next().expect("play next"))
        .unwrap();

    let upcoming = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let UiEvent::Player(state) = h.events.recv().await.expect("events open") {
                let ids: Vec<String> = state.upcoming.iter().map(|t| t.id.0.clone()).collect();
                if ids == ["b", "c", "tail"] {
                    return ids;
                }
            }
        }
    })
    .await
    .expect("upcoming updated with selected tracks");
    assert_eq!(upcoming, ["b", "c", "tail"]);

    // Optimistically remove selection -> view shows only "a" at once, controller holds it.
    let (removed, action) = view.remove_selected().expect("remove");
    assert_eq!(view.total_len(), 1);
    assert_eq!(view.visible_track(0).unwrap().id.0, "a");
    h.actions.send(action).unwrap();
    let id = match h.next_playlist_event().await {
        PlaylistEvent::PendingRemoval(Some(s)) => s.id,
        other => panic!("expected PendingRemoval, got {other:?}"),
    };

    // Undo restores "b" and "c" in place.
    h.actions
        .send(Action::Playlist(PlaylistAction::UndoRemoval(Some(id))))
        .unwrap();
    assert_eq!(
        h.next_playlist_event().await,
        PlaylistEvent::PendingRemoval(None)
    );
    assert!(matches!(
        h.next_playlist_event().await,
        PlaylistEvent::RemovalUndone { id: got, .. } if got == id
    ));
    assert!(view.restore_removed(removed));
    assert_eq!(view.total_len(), 3);
    assert_eq!(
        view.visible_tracks()
            .iter()
            .map(|t| t.id.0.as_str())
            .collect::<Vec<_>>(),
        ["b", "c", "a"]
    );

    h.quit().await;
}
