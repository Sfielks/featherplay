//! What the catalogue says of a Listen together room's songs. A room sends a video id and
//! the host's words for it, and those words are only shown, and only until the catalogue
//! answers: what this PC says in the listener's name (scrobbles and now playing, Discord's
//! status, the statistics) goes by the catalogue's title, artists, album and kind, or not at
//! all. A room's song is told by its type (`VideoType::Room`), which it keeps in the queue and
//! in the saved session, so it goes by the catalogue after the room and a restart too.

use std::collections::VecDeque;
use std::time::SystemTime;

use featherplay_core::model::{Track, TrackId, VideoType};
use featherplay_core::player::Listen;

/// Answers kept at most; an older song that plays again is asked about again.
const KEPT: usize = 64;

#[derive(Default)]
pub(super) struct RoomSongs {
    /// The answers, oldest first. `None`: the catalogue doesn't know it, or didn't answer.
    known: VecDeque<(TrackId, Option<Box<Track>>)>,
    asking: Option<TrackId>,
    waiting: Vec<Waiting>,
}

/// Said once the catalogue answers.
#[derive(Debug, PartialEq)]
pub(super) enum Waiting {
    Scrobble(Track, SystemTime),
    Listened(Listen),
}

impl Waiting {
    fn id(&self) -> &TrackId {
        match self {
            Waiting::Scrobble(t, _) => &t.id,
            Waiting::Listened(l) => &l.track.id,
        }
    }
}

/// What may be said of a song in the listener's name.
#[derive(Debug, PartialEq)]
pub(super) enum Word<'a> {
    Say(&'a Track),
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

    pub fn word<'a>(&'a self, t: &'a Track) -> Word<'a> {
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
        self.waiting.push(w);
    }

    /// The song to ask the catalogue about now: one something waits for, else the first of
    /// `songs` it wasn't asked about. `None` while it's being asked.
    pub fn ask<'a>(&mut self, songs: impl Iterator<Item = &'a Track>) -> Option<TrackId> {
        if self.asking.is_some() {
            return None;
        }
        let waits = self.waiting.first().map(Waiting::id);
        let id = waits.cloned().or_else(|| {
            songs
                .filter(|t| t.video_type == VideoType::Room)
                .find(|t| self.answer(&t.id).is_none())
                .map(|t| t.id.clone())
        })?;
        self.asking = Some(id.clone());
        Some(id)
    }

    /// The catalogue's answer about `id`; what waited for it.
    pub fn learn(&mut self, id: &TrackId, song: Option<Track>) -> Vec<Waiting> {
        self.asking = None;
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
        let (theirs, rest) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|w| w.id() == id);
        self.waiting = rest;
        theirs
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
        let (a, b, own) = (room("a"), room("b"), track("own"));
        assert_eq!(s.word(&own), Word::Say(&own));
        assert_eq!(s.ask([&own].into_iter()), None, "the catalogue's already");
        assert_eq!(s.ask([&own, &a].into_iter()), Some(a.id.clone()));
        assert_eq!(s.ask([&b].into_iter()), None, "one at a time");
        assert_eq!(s.word(&a), Word::Wait);
        s.wait(Waiting::Scrobble(b.clone(), SystemTime::UNIX_EPOCH));
        let song = Track {
            video_type: VideoType::UserVideo,
            ..track("a")
        };
        assert!(s.learn(&a.id, Some(song.clone())).is_empty());
        assert_eq!(s.word(&a), Word::Say(&song));
        let dressed = s.dress(a.clone());
        assert_eq!(dressed.title, song.title);
        assert_eq!(dressed.video_type, VideoType::Room);

        assert_eq!(s.ask([&a].into_iter()), Some(b.id.clone()));
        assert_eq!(s.learn(&b.id, None).len(), 1);
        assert_eq!(s.word(&b), Word::Never);
        assert_eq!(s.ask([&a, &b].into_iter()), None);
    }
}
