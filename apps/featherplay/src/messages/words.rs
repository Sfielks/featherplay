//! What is said about songs and what stands for them: a name, and what happened to it.
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::QueueAction;
use featherplay_core::model::Track;
use featherplay_core::text::plain;
use featherplay_core::{tr, trn};
use featherplay_ytm::HomeItem;

use super::Message;
use crate::State;
use crate::ui::parts::Glyph;

/// One song by its title, and several by the name they have together or by how many they
/// are.
pub(crate) fn songs(s: &State, songs: &[Track], name: Option<&str>, event: &str) -> Message {
    let n = songs.len();
    let message = match (songs, name) {
        (_, Some(name)) => {
            let event = trn!("{}, {n} song" | "{}, {n} songs" % n, event);
            Message::of(plain(name), event)
        }
        ([song], None) => Message::of(plain(&song.display_title()), event),
        _ => Message::of(trn!("{n} song" | "{n} songs" % n), event),
    };
    message.done().songs(s, songs)
}

/// A card's name, with its picture.
pub(crate) fn card(s: &State, item: &HomeItem, event: impl Into<String>) -> Message {
    let message = Message::of(crate::home::captions(item).0, event).done();
    match item {
        HomeItem::Track(track) => message.songs(s, [track]),
        HomeItem::Album(a) => message.covers(s, [a.thumbnail.as_deref()]),
        HomeItem::Playlist(p) => message.playlist(s, &p.id, p.thumbnail.as_deref()),
        HomeItem::Artist(a) => message.artist(s, a.thumbnail.as_deref()),
    }
}

/// Puts songs into Up next. What is said of it once they are there takes them out again.
pub(crate) fn queue(
    s: &mut State,
    edit: QueueAction,
    name: Option<&str>,
    notes: &[String],
    source: Arc<Source>,
) -> bool {
    let (tracks, event) = match &edit {
        QueueAction::PlayNext(track) => (std::slice::from_ref(track), tr!("Playing next")),
        QueueAction::PlayNextAll(tracks) => (&tracks[..], tr!("Playing next")),
        QueueAction::Enqueue(tracks) | QueueAction::Insert { tracks, .. } => {
            (&tracks[..], tr!("Added to queue"))
        }
        _ => return s.edit_queue(edit, source),
    };
    let says = |event| songs(s, tracks, name, event).notes(notes);
    let plays = s.current().is_none().then(|| says(tr!("Playing")));
    let done = says(event);
    crate::queue::add(s, edit, source, done, plays)
}

impl Message {
    /// Distinguish retries for different songs going to the same playlist.
    pub(crate) fn adding(mut self, songs: &[Track]) -> Self {
        if let Some(first) = songs.first() {
            self.thing = format!("{} · {}", self.thing, plain(&first.display_title()));
        }
        let n = songs.len();
        if n > 1 {
            self.thing = trn!("{}, {n} song" | "{}, {n} songs" % n, self.thing);
        }
        self
    }

    pub(crate) fn playlist(
        self,
        s: &State,
        id: &featherplay_core::model::PlaylistId,
        image: Option<&str>,
    ) -> Self {
        use featherplay_ytm::convert::bare_playlist_id;
        let bare = bare_playlist_id(&id.0);
        let page = crate::browse::playlist(s).filter(|p| bare_playlist_id(&p.summary.id.0) == bare);
        let cover = page.and_then(|p| p.summary.thumbnail.as_deref());
        let saved = s.home.playlist_detail(bare).0;
        let mut message = self;
        for url in [image, cover, saved].into_iter().flatten() {
            message = message.covers(s, [Some(url)]);
            if !message.covers.is_empty() {
                return message;
            }
        }
        let songs = s.browse.covers.held(bare);
        message.covers(s, songs.iter().map(|url| Some(url.as_str())))
    }

    /// An artist's picture is round.
    pub(crate) fn artist(self, s: &State, picture: Option<&str>) -> Self {
        let mut message = self.covers(s, [picture]);
        if message.covers.is_empty() {
            message.glyph = Glyph::Artist;
        }
        message.round()
    }

    /// What else there is to say of it.
    pub(crate) fn and(mut self, note: &str) -> Self {
        self.event = Some(match self.event {
            Some(event) => format!("{event}. {note}"),
            None => note.to_owned(),
        });
        self
    }

    pub(crate) fn notes(self, notes: &[String]) -> Self {
        notes.iter().fold(self, |message, note| message.and(note))
    }
}
