//! What the catalogue says of a Listen together room's songs. A room sends a video id and
//! the host's words for it. Until the catalogue answers, those words are what's shown, and
//! what the song's lyrics are looked up by; what this PC says in the listener's name
//! (scrobbles and now playing, Discord's status, the statistics) goes by the catalogue's
//! title, artists, album and kind, or not at all. A room's song is told by its type
//! (`VideoType::Room`), which it keeps in the queue and in the saved session, so it goes by
//! the catalogue after the room and a restart too.
//!
//! While the catalogue is out of reach, retry after a rest (`AGAIN`), with the next song,
//! or once the session is back. Only unresolved plays have a deadline.

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime};

use featherplay_core::model::{Track, TrackId, VideoType};
use featherplay_core::player::Listen;

use crate::scrobbler::Heard;

/// Answers kept at most; an older song that plays again is asked about again.
const KEPT: usize = 64;
/// Room for over twelve hours of three-minute songs with both a listen and a scrobble.
const MAX_WAITING: usize = 512;
/// Keep an overnight outage recoverable without waking a paused player indefinitely.
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// How long a catalogue that couldn't be reached is left alone; each time in a row twice as
/// long, up to `AGAIN_MOST`.
const AGAIN: Duration = Duration::from_secs(4);
const AGAIN_MOST: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub(super) struct RoomSongs {
    /// The answers, oldest first. `None`: the catalogue doesn't know it.
    known: VecDeque<(TrackId, Option<Box<Track>>)>,
    asking: Option<TrackId>,
    /// Expiry and play, in retry order (which can differ from arrival order).
    waiting: Vec<(Instant, Waiting)>,
    /// The catalogue couldn't be reached: until then only a song it wasn't asked about is.
    rest: Option<Instant>,
    /// The songs it couldn't be asked about in this rest.
    missed: Vec<TrackId>,
    /// How many rests in a row there were.
    rests: u32,
}

/// Said once the catalogue answers.
#[derive(Debug, PartialEq)]
pub(super) enum Waiting {
    /// With when it started, and the accounts that heard it.
    Scrobble(Track, SystemTime, Heard),
    /// With the account that heard it.
    Listened(Listen, Option<String>),
}

impl Waiting {
    fn id(&self) -> &TrackId {
        match self {
            Waiting::Scrobble(t, ..) => &t.id,
            Waiting::Listened(l, _) => &l.track.id,
        }
    }
}

/// What may be said of a song in the listener's name.
#[derive(Debug, PartialEq)]
pub(super) enum Word<T> {
    Say(T),
    /// The catalogue hasn't answered yet.
    Wait,
    /// It had nothing to say.
    Never,
}

impl RoomSongs {
    fn answer(&self, id: &TrackId) -> Option<Option<&Track>> {
        let (_, song) = self.known.iter().find(|(k, _)| k == id)?;
        Some(song.as_deref())
    }

    /// The catalogue's track for a room's song, once it answered.
    pub fn said(&self, id: &TrackId) -> Option<&Track> {
        self.answer(id)?
    }

    pub fn word<'a>(&'a self, t: &'a Track) -> Word<&'a Track> {
        if t.video_type != VideoType::Room {
            return Word::Say(t);
        }
        match self.answer(&t.id) {
            Some(Some(song)) => Word::Say(song),
            Some(None) => Word::Never,
            None => Word::Wait,
        }
    }

    /// `t`, a room's song as the catalogue has it; the host's while it hasn't.
    pub fn named<'a>(&'a self, t: &'a Track) -> &'a Track {
        match self.said(&t.id) {
            Some(song) if t.video_type == VideoType::Room => song,
            _ => t,
        }
    }

    /// `t` for the queue: in the catalogue's words when they're known already.
    pub fn dress(&self, mut t: Track) -> Track {
        if let Some(song) = self.said(&t.id) {
            t.take_words(song);
        }
        t
    }

    pub fn wait(&mut self, w: Waiting) {
        self.wait_at(w, Instant::now());
    }

    fn wait_at(&mut self, w: Waiting, now: Instant) {
        if self.waiting.len() == MAX_WAITING
            && let Some((oldest, _)) = self
                .waiting
                .iter()
                .enumerate()
                .min_by_key(|(_, (at, _))| *at)
        {
            self.waiting.remove(oldest);
        }
        self.waiting.push((now + MAX_AGE, w));
    }

    /// The statistics were cleared: what waits to go into them goes too.
    pub fn forget_listens(&mut self) {
        self.waiting
            .retain(|(_, w)| matches!(w, Waiting::Scrobble(..)));
    }

    pub fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The song to ask the catalogue about now: one something waits for, else the first of
    /// `songs` it wasn't asked about. `None` while it's being asked.
    pub fn ask<'a>(
        &mut self,
        songs: impl Iterator<Item = &'a Track>,
        now: Instant,
    ) -> Option<TrackId> {
        self.waiting.retain(|(expires, _)| *expires > now);
        if self.rest.is_some_and(|until| until <= now) {
            self.rest = None;
            self.missed.clear();
        }
        if self.asking.is_some() {
            return None;
        }
        let waits = self.waiting.first().filter(|_| self.rest.is_none());
        let id = waits.map(|(_, w)| w.id().clone()).or_else(|| {
            songs
                .filter(|t| t.video_type == VideoType::Room && !self.missed(&t.id))
                .find(|t| self.answer(&t.id).is_none())
                .map(|t| t.id.clone())
        })?;
        self.asking = Some(id.clone());
        Some(id)
    }

    /// The catalogue's answer about `id`; what waited for it.
    pub fn learn(&mut self, id: &TrackId, song: Option<Track>) -> Vec<Waiting> {
        self.asking = None;
        self.reachable();
        let song = song.map(|mut t| {
            // Known beyond this login, and the room's id is the one that plays.
            t.clear_account_data();
            t.counterpart = None;
            Box::new(t)
        });
        self.known.push_back((id.clone(), song));
        if self.known.len() > KEPT {
            self.known.pop_front();
        }
        let now = Instant::now();
        self.waiting
            .extract_if(.., |(_, w)| w.id() == id)
            .filter_map(|(expires, w)| (expires > now).then_some(w))
            .collect()
    }

    /// The catalogue couldn't be reached about `id`.
    pub fn miss(&mut self, id: &TrackId, now: Instant) {
        self.asking = None;
        self.missed.push(id.clone());
        // Another one's turn next, should it be this song that fails.
        self.waiting.sort_by_key(|(_, w)| w.id() == id);
        if self.rest.is_none() {
            let rest = AGAIN.saturating_mul(2u32.saturating_pow(self.rests));
            self.rest = Some(now + rest.min(AGAIN_MOST));
            self.rests = self.rests.saturating_add(1);
        }
    }

    /// The catalogue couldn't be reached about `id` the last time.
    pub fn missed(&self, id: &TrackId) -> bool {
        self.missed.contains(id)
    }

    /// The catalogue answers again, or may (the session is back): no rest.
    pub fn reachable(&mut self) {
        self.rest = None;
        self.missed.clear();
        self.rests = 0;
    }

    /// Wake for the next retry or an earlier expiry. A paused player with nothing waiting sleeps.
    pub fn due(&self, playing: bool) -> Option<Instant> {
        let retry = self.rest.filter(|_| playing || self.waits())?;
        Some(self.waiting.iter().fold(retry, |due, (at, _)| due.min(*at)))
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::*;
    use crate::controller::tests::track;

    fn room(id: &str) -> Track {
        Track {
            title: "The host's words".into(),
            video_type: VideoType::Room,
            ..track(id)
        }
    }

    /// Each song is asked about once, one at a time, one that something waits for first; an
    /// answer lets go what waited for it.
    #[test]
    fn a_rooms_song_is_asked_about_once_and_said_by_the_answer() {
        let mut s = RoomSongs::default();
        let now = Instant::now();
        let (a, b, own) = (room("a"), room("b"), track("own"));
        assert_eq!(s.word(&own), Word::Say(&own));
        assert_eq!(
            s.ask([&own].into_iter(), now),
            None,
            "the catalogue's already"
        );
        assert_eq!(s.ask([&own, &a].into_iter(), now), Some(a.id.clone()));
        assert_eq!(s.ask([&b].into_iter(), now), None, "one at a time");
        assert_eq!(s.word(&a), Word::Wait);
        s.wait(Waiting::Scrobble(
            b.clone(),
            SystemTime::UNIX_EPOCH,
            Heard::default(),
        ));
        let song = Track {
            video_type: VideoType::UserVideo,
            ..track("a")
        };
        assert!(s.learn(&a.id, Some(song.clone())).is_empty());
        assert_eq!(s.word(&a), Word::Say(&song));
        let dressed = s.dress(a.clone());
        assert_eq!(dressed.title, song.title);
        assert_eq!(dressed.video_type, VideoType::Room);

        assert_eq!(s.ask([&a].into_iter(), now), Some(b.id.clone()));
        assert_eq!(s.learn(&b.id, None).len(), 1);
        assert_eq!(s.word(&b), Word::Never);
        assert_eq!(s.ask([&a, &b].into_iter(), now), None);
    }

    #[test]
    fn a_long_outage_keeps_only_recent_room_plays() {
        let mut s = RoomSongs::default();
        let start = Instant::now();
        let known = room("known");
        s.learn(&known.id, Some(track("known")));
        for n in 0..=MAX_WAITING {
            let now = start + Duration::from_secs(n as u64);
            if n == MAX_WAITING {
                let id = s.ask(std::iter::empty(), now).unwrap();
                s.miss(&id, now);
            }
            s.wait_at(
                Waiting::Scrobble(
                    room(&n.to_string()),
                    SystemTime::UNIX_EPOCH,
                    Heard::default(),
                ),
                now,
            );
        }
        let retry = s.due(false).unwrap();
        assert_eq!(s.ask(std::iter::empty(), retry), Some(room("1").id));
        assert_eq!(s.learn(&room("1").id, Some(track("1"))).len(), 1);
        assert!(s.learn(&room("0").id, Some(track("0"))).is_empty());
        assert_eq!(s.waiting.len(), MAX_WAITING - 1);
        assert_eq!(s.word(&known), Word::Say(&track("known")));
    }

    #[test]
    fn a_paused_room_stops_retrying_after_a_day() {
        let mut s = RoomSongs::default();
        let a = room("a");
        let start = Instant::now();
        s.wait_at(
            Waiting::Scrobble(a.clone(), SystemTime::UNIX_EPOCH, Heard::default()),
            start,
        );
        let mut now = start;
        while now < start + MAX_AGE {
            assert_eq!(s.ask(std::iter::empty(), now), Some(a.id.clone()));
            s.miss(&a.id, now);
            let next = s.due(false).unwrap();
            assert!(next > now);
            now = next;
        }
        assert_eq!(now, start + MAX_AGE);
        assert_eq!(s.ask(std::iter::empty(), now), None);
        assert!(!s.waits());
        assert_eq!(s.due(false), None);
    }

    /// A catalogue out of reach is asked about each song once, then left alone for longer and
    /// longer, and only a song that plays or something that waits wakes for it. One song
    /// that keeps failing doesn't keep the others back.
    #[test]
    fn a_catalogue_out_of_reach_is_asked_again_after_a_rest() {
        let mut s = RoomSongs::default();
        let (a, b) = (room("a"), room("b"));
        let start = Instant::now();
        assert_eq!(s.due(true), None);
        assert_eq!(s.ask([&a].into_iter(), start), Some(a.id.clone()));
        s.miss(&a.id, start);
        assert_eq!(s.word(&a), Word::Wait, "not that it doesn't know the song");
        assert!(s.missed(&a.id));
        assert_eq!(s.due(false), None, "paused, nothing waits");
        assert_eq!(s.due(true), Some(start + AGAIN));
        for t in [&a, &b] {
            s.wait(Waiting::Scrobble(
                t.clone(),
                SystemTime::UNIX_EPOCH,
                Heard::default(),
            ));
        }
        assert_eq!(s.due(false), Some(start + AGAIN));
        assert_eq!(s.ask([&a].into_iter(), start), None, "it rests");
        assert_eq!(s.ask([&a, &b].into_iter(), start), Some(b.id.clone()));
        s.miss(&b.id, start);
        assert_eq!(s.ask([&a, &b].into_iter(), start), None);

        let mut now = start;
        let mut last = Duration::ZERO;
        for turn in 0..12 {
            let due = s.due(false).expect("something waits");
            assert!(due - now >= last, "never sooner than the last time");
            last = due - now;
            now = due;
            let id = s.ask(std::iter::empty(), now).expect("the rest is over");
            assert_eq!(id.0, ["a", "b"][turn % 2], "in turn");
            s.miss(&id, now);
        }
        assert_eq!(last, AGAIN_MOST);

        s.reachable();
        assert_eq!(s.due(true), None);
        assert_eq!(s.ask(std::iter::empty(), now), Some(a.id.clone()));
        assert_eq!(s.learn(&a.id, Some(track("a"))).len(), 1);
        assert_eq!(s.ask(std::iter::empty(), now), Some(b.id.clone()));
        assert_eq!(s.learn(&b.id, None).len(), 1);
        assert!(!s.waits());
    }
}
