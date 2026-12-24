//! Serialize writes per song, login and identity, including album actions.
use std::collections::{HashMap, VecDeque, hash_map::Entry};
use std::sync::Arc;

use featherplay_core::model::{LikeStatus, TrackId};
use featherplay_ytm::Identity;

use super::{Controller, Msg};
use crate::catalog::Source;

const ALBUM_CONCURRENCY: usize = 3;

type Key = (Option<(u64, Identity)>, TrackId);

pub(super) struct Rating {
    pub source: Arc<Source>,
    pub id: TrackId,
    pub status: LikeStatus,
    pub album: bool,
    generation: u64,
}

impl Rating {
    fn key(&self) -> Key {
        let login = match self.source.as_ref() {
            Source::Live(api) => Some((api.session_number(), api.identity().clone())),
            _ => None,
        };
        (login, self.id.clone())
    }
}

#[derive(Default)]
pub(super) struct Ratings {
    // Each occupied key has one write in flight or reserved in album_ready.
    waiting: HashMap<Key, VecDeque<Rating>>,
    generation: u64,
    album_ready: VecDeque<Rating>,
    album_running: usize,
    album_remaining: usize,
}

impl Ratings {
    pub(super) fn song(
        &mut self,
        source: Arc<Source>,
        id: TrackId,
        status: LikeStatus,
    ) -> Option<Rating> {
        self.enqueue(Rating {
            source,
            id,
            status,
            album: false,
            generation: self.generation,
        })
    }

    // Reserve every song at confirmation. A later click on e.g. song four
    // must wait even while the first three slots are still occupied.
    pub(super) fn album(
        &mut self,
        source: Arc<Source>,
        ids: Vec<TrackId>,
        status: LikeStatus,
    ) -> Vec<Rating> {
        if self.album_remaining != 0 {
            return Vec::new();
        }
        self.album_remaining = ids.len();
        let mut writes = Vec::new();
        for id in ids {
            writes.extend(self.enqueue(Rating {
                source: source.clone(),
                id,
                status,
                album: true,
                generation: self.generation,
            }));
        }
        self.fill_album(&mut writes);
        writes
    }

    fn enqueue(&mut self, rating: Rating) -> Option<Rating> {
        match self.waiting.entry(rating.key()) {
            Entry::Vacant(slot) => {
                slot.insert(VecDeque::new());
                self.ready(rating)
            }
            Entry::Occupied(mut slot) => {
                slot.get_mut().push_back(rating);
                None
            }
        }
    }

    fn ready(&mut self, rating: Rating) -> Option<Rating> {
        if rating.album {
            self.album_ready.push_back(rating);
            None
        } else {
            Some(rating)
        }
    }

    fn release(&mut self, rating: &Rating) -> Option<Rating> {
        let key = rating.key();
        match self.waiting.get_mut(&key)?.pop_front() {
            Some(next) => self.ready(next),
            None => {
                self.waiting.remove(&key);
                None
            }
        }
    }

    fn fill_album(&mut self, writes: &mut Vec<Rating>) {
        while self.album_running < ALBUM_CONCURRENCY {
            let Some(next) = self.album_ready.pop_front() else {
                break;
            };
            self.album_running += 1;
            writes.push(next);
        }
    }

    // A failure or account change cancels only unstarted album entries.
    // Previously accepted song clicks retain their original login and order.
    fn cancel_album(&mut self, writes: &mut Vec<Rating>) {
        if self.album_remaining == self.album_running {
            return;
        }
        self.album_remaining = self.album_running;
        for queue in self.waiting.values_mut() {
            queue.retain(|r| !r.album);
        }
        while let Some(rating) = self.album_ready.pop_front() {
            writes.extend(self.release(&rating));
        }
    }

    // An expired login cannot service any further writes. Keep requests
    // from a different session independent, even when they share a key.
    pub(super) fn expired(&mut self) {
        for queue in self.waiting.values_mut() {
            queue.retain(|r| r.generation != self.generation);
        }
        self.cancel_album(&mut Vec::new());
    }

    pub(super) fn finished(&mut self, rating: &Rating, success: bool) -> Vec<Rating> {
        let mut writes = Vec::new();
        if rating.album && self.current(rating) {
            self.album_remaining -= 1;
            self.album_running -= 1;
            if !success {
                self.cancel_album(&mut writes);
            }
        }
        writes.extend(self.release(rating));
        self.fill_album(&mut writes);
        writes
    }

    pub(super) fn album_finished(&self) -> bool {
        self.album_remaining == 0
    }

    pub(super) fn account_changed(&mut self) -> Vec<Rating> {
        let mut writes = Vec::new();
        self.cancel_album(&mut writes);
        self.album_running = 0;
        self.album_remaining = 0;
        self.generation += 1;
        writes
    }

    pub(super) fn current(&self, rating: &Rating) -> bool {
        self.generation == rating.generation
    }
}

impl Controller {
    /// Let pending clicks (especially Undo) follow their in-flight predecessor
    /// before the session is saved. Share the room leave deadline and never
    /// start another album track on the way out.
    pub(super) async fn finish_ratings(&mut self, by: std::time::Instant) {
        if self.ratings.waiting.is_empty() {
            return;
        }
        let mut clicks = Vec::new();
        self.ratings.cancel_album(&mut clicks);
        for click in clicks {
            self.send_rating(click);
        }
        while !self.ratings.waiting.is_empty() && std::time::Instant::now() < by {
            match tokio::time::timeout_at(by.into(), self.rx.recv()).await {
                Ok(Some(msg @ (Msg::Rated(..) | Msg::TogetherFilled(..)))) => self.message(msg),
                Ok(Some(_)) => continue,
                _ => break,
            }
        }
        if !self.ratings.waiting.is_empty() {
            log!("quit: rating requests still pending");
        }
    }

    pub(super) fn send_rating(&self, rating: Rating) {
        let tx = self.tx.clone();
        crate::task::spawn_detached(async move {
            let result = rating.source.rate(&rating.id, rating.status).await;
            let _ = tx.send(Msg::Rated(Box::new(rating), result));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LikeStatus::{Dislike, Indifferent, Like};

    #[cfg(feature = "test-support")]
    async fn with_fixtures(name: &str) -> (crate::TestHome, Controller, Arc<Source>) {
        use crate::fixtures::{FixtureSet, Fixtures};
        let home = crate::test_home(name);
        let c = super::super::tests::offline(featherplay_store::Paths::from_home(&home)).await;
        let source = Source::Fixtures(Arc::new(Fixtures::load_set(FixtureSet::Demo).unwrap()));
        c.ui.catalog.set(source.clone());
        (home, c, Arc::new(source))
    }

    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn quit_finishes_the_undo_queued_behind_a_dislike() {
        use crate::controller::{Action, UiEvent};
        let (_home, mut c, source) = with_fixtures("quit-ratings").await;
        let (tx, rx) = std::sync::mpsc::channel();
        c.ui.events = Box::new(move |event| {
            if let UiEvent::RatingResult(_, status) = event {
                tx.send(status).unwrap();
            }
        });
        for status in [Dislike, Indifferent] {
            c.action(Action::RateFrom(
                TrackId("a".into()),
                status,
                source.clone(),
            ));
        }
        c.quit().await;
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [Some(Dislike), Some(Indifferent)]
        );
    }

    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn expired_song_cancels_the_waiting_album_before_dispatch() {
        let (_home, mut c, source) = with_fixtures("expired-ratings").await;
        let id = TrackId("a".into());
        let first = c.ratings.song(source.clone(), id.clone(), Like).unwrap();
        assert!(c.ratings.album(source, vec![id], Dislike).is_empty());
        c.message(Msg::Rated(
            Box::new(first),
            Err(featherplay_ytm::ApiError::AuthExpired),
        ));
        assert!(c.ratings.waiting.is_empty(), "sent a write after expiry");
    }

    fn login(label: &str) -> Arc<Source> {
        Arc::new(Source::Live(
            featherplay_ytm::YtMusic::resume(
                &format!("SAPISID={label};"),
                &Identity::default(),
                "1.20261101.01.00",
            )
            .unwrap(),
        ))
    }

    #[tokio::test]
    async fn undo_waits_for_the_dislike_but_another_song_does_not() {
        let mut ratings = Ratings::default();
        let api = login("first");
        let id = TrackId("a".into());
        let first = ratings.song(api.clone(), id.clone(), Dislike).unwrap();
        assert!(ratings.song(api.clone(), id.clone(), Indifferent).is_none());
        assert!(ratings.song(api.clone(), id, Like).is_none());
        let other = ratings.song(api, TrackId("b".into()), Like).unwrap();
        assert!(ratings.finished(&other, true).is_empty());
        let undo = ratings.finished(&first, true).pop().unwrap();
        assert_eq!(undo.status, Indifferent);
        let last = ratings.finished(&undo, true).pop().unwrap();
        assert_eq!(last.status, Like);
        assert!(ratings.finished(&last, true).is_empty());
        assert!(ratings.waiting.is_empty());
    }

    #[tokio::test]
    async fn switching_away_and_back_preserves_write_order_but_invalidates_old_replies() {
        let mut ratings = Ratings::default();
        let api = login("first");
        let Source::Live(client) = api.as_ref() else {
            unreachable!()
        };
        let other = Arc::new(Source::Live(
            client
                .as_identity(&Identity::new(0, Some("123")).unwrap())
                .unwrap(),
        ));
        let id = TrackId("a".into());
        let first = ratings.song(api.clone(), id.clone(), Dislike).unwrap();
        assert!(ratings.account_changed().is_empty());
        let second = ratings.song(other, id.clone(), Like).unwrap();
        assert!(ratings.account_changed().is_empty());
        let third = ratings.song(login("second"), id.clone(), Like).unwrap();
        assert!(ratings.account_changed().is_empty());
        assert!(ratings.song(api, id, Indifferent).is_none());
        assert!(ratings.finished(&second, true).is_empty());
        assert!(ratings.finished(&third, true).is_empty());
        assert!(!ratings.current(&first));
        let newest = ratings.finished(&first, true).pop().unwrap();
        assert!(ratings.current(&newest));
        assert_eq!(newest.status, Indifferent);
        assert!(ratings.finished(&newest, true).is_empty());
    }

    #[tokio::test]
    async fn album_waits_for_both_song_clicks_and_reserves_later_tracks() {
        let api = login("first");
        let mut ratings = Ratings::default();
        let ids: Vec<_> = (0..5).map(|i| TrackId(i.to_string())).collect();
        let first = ratings.song(api.clone(), ids[0].clone(), Like).unwrap();
        assert!(
            ratings
                .song(api.clone(), ids[0].clone(), Indifferent)
                .is_none()
        );
        let mut active = ratings.album(api.clone(), ids.clone(), Like);
        assert_eq!(active.len(), 3);
        assert!(active.iter().all(|r| r.id != ids[0]));
        assert!(ratings.song(api, ids[4].clone(), Dislike).is_none());
        let second = ratings.finished(&first, true).pop().unwrap();
        assert_eq!(second.status, Indifferent);
        assert!(ratings.finished(&second, true).is_empty());
        let fourth = ratings
            .finished(&active.pop().unwrap(), true)
            .pop()
            .unwrap();
        assert_eq!(fourth.id, ids[4]);
        let album = ratings
            .finished(&active.pop().unwrap(), true)
            .pop()
            .unwrap();
        assert!(album.album);
        assert_eq!((album.id.clone(), album.status), (ids[0].clone(), Like));
        let click = ratings.finished(&fourth, true).pop().unwrap();
        assert_eq!((click.id.clone(), click.status), (ids[4].clone(), Dislike));
        for write in [album, active.pop().unwrap(), click] {
            assert!(ratings.finished(&write, true).is_empty());
        }
        assert!(ratings.album_finished() && ratings.waiting.is_empty());
    }

    #[tokio::test]
    async fn failed_or_cancelled_album_releases_only_individual_writes() {
        for switch in [false, true] {
            let api = login("first");
            let mut ratings = Ratings::default();
            let ids: Vec<_> = (0..6).map(|i| TrackId(i.to_string())).collect();
            let first = ratings.song(api.clone(), ids[0].clone(), Like).unwrap();
            let mut active = ratings.album(api.clone(), ids.clone(), Dislike);
            assert!(ratings.song(api, ids[5].clone(), Indifferent).is_none());
            let mut waiting = if switch {
                ratings.account_changed()
            } else {
                ratings.finished(&active.pop().unwrap(), false)
            };
            assert_eq!(waiting.len(), 1);
            let click = waiting.pop().unwrap();
            assert_eq!(click.id, ids[5]);
            assert!(!click.album);
            assert_eq!(ratings.current(&click), !switch);
            for write in active.into_iter().chain([first, click]) {
                assert!(ratings.finished(&write, true).is_empty());
            }
            assert!(ratings.album_finished() && ratings.waiting.is_empty());
        }
    }
}
