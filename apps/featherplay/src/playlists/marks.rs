//! Which playlists have the songs that are about to be added, and what a press on one of
//! them does. Whatever shows the playlists asks here.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use featherplay_ytm::{Added, ApiError, Holds, PlaylistRemove};

use super::*;

/// The service tells of a change some ten seconds late. Until then what was done here counts.
const LATE: Duration = Duration::from_secs(60);
/// How long a row says that it has the songs.
const TOLD: f64 = 2.5;
const WAKE: rune::WakeKey = rune::WakeKey::new(u64::from_be_bytes(*b"marktold"));

#[derive(Default)]
pub(crate) struct Marks {
    source: Weak<Source>,
    ids: Vec<TrackId>,
    /// The number of the question. An answer to an earlier one marks nothing.
    asked: u64,
    found: HashMap<String, Holds>,
    /// How often a row changed, for lists that keep theirs.
    seen: u64,
    done: Vec<Done>,
    /// The playlist whose row says that it has them, and until when.
    told: Option<(String, f64)>,
}

/// A song that was put into a playlist here, or taken out again.
struct Done {
    list: String,
    track: TrackId,
    there: bool,
    at: Instant,
}

impl Marks {
    /// For another account. The numbers go on.
    pub(super) fn cleared(&self) -> Self {
        Self {
            asked: self.asked.wrapping_add(1),
            seen: self.seen,
            ..Self::default()
        }
    }

    pub(super) fn note(
        &mut self,
        list: &PlaylistId,
        tracks: impl IntoIterator<Item = TrackId>,
        there: bool,
    ) {
        let list = bare_playlist_id(&list.0);
        self.done.retain(|done| done.at.elapsed() < LATE);
        for track in tracks {
            self.done.retain(|d| d.list != list || d.track != track);
            self.done.push(Done {
                list: list.to_owned(),
                track,
                there,
                at: Instant::now(),
            });
        }
    }

    #[cfg(all(test, feature = "probe"))]
    pub(super) fn asked(&self) -> u64 {
        self.asked
    }

    pub(crate) fn several(&self) -> bool {
        self.ids.len() > 1
    }

    /// This one was pressed, and says why nothing was done.
    pub(crate) fn tells(&self, list: &PlaylistId) -> bool {
        let list = bare_playlist_id(&list.0);
        self.told.as_ref().is_some_and(|(told, _)| told == list)
    }

    pub(crate) fn seen(&self) -> u64 {
        self.seen
    }

    /// What this playlist has of the songs that were asked about, as far as that is known.
    pub(crate) fn of(&self, list: &PlaylistId) -> Option<Holds> {
        let list = bare_playlist_id(&list.0);
        let done = |track: &TrackId| {
            let mut done = self.done.iter();
            let done = done.find(|d| d.list == list && d.track == *track)?;
            (done.at.elapsed() < LATE).then_some(done.there)
        };
        let known: Vec<_> = self.ids.iter().map(done).collect();
        let answer = self.found.get(list).copied();
        if known.is_empty() || known.iter().all(Option::is_none) {
            return answer;
        }
        // The answer is right about the others when it is all or nothing.
        let there = |known: &Option<bool>| {
            known.or((answer != Some(Holds::Some)).then_some(answer.is_some()))
        };
        let there: Vec<_> = known.iter().map(there).collect();
        if there.iter().all(|t| *t == Some(true)) {
            Some(Holds::All)
        } else if there.iter().all(|t| *t == Some(false)) {
            None
        } else {
            Some(Holds::Some)
        }
    }
}

/// Asks once which playlists have these songs. Nothing is said when no answer comes.
pub(crate) fn ask(s: &mut State, source: &Arc<Source>, ids: &[TrackId]) {
    let marks = &mut s.playlists.marks;
    marks.asked = marks.asked.wrapping_add(1);
    marks.source = Arc::downgrade(source);
    marks.ids = ids.to_vec();
    marks.found.clear();
    marks.told = None;
    let asked = marks.asked;
    if ids.is_empty() || !s.signed_in || !source.signed_in() {
        return;
    }
    let ids = ids.to_vec();
    let work = move |src: Arc<Source>| async move { src.playlists_with(&ids).await };
    menus::request(s, source.clone(), work, move |s, result| {
        answered(s, asked, result)
    });
}

pub(super) fn answered(
    s: &mut State,
    asked: u64,
    result: Result<Vec<(PlaylistId, Holds)>, ApiError>,
) {
    let found = match result {
        Ok(found) if s.playlists.marks.asked == asked => found,
        Ok(_) => return,
        Err(e) => return log::info!("no marks for playlists: {e}"),
    };
    let marks = &mut s.playlists.marks;
    let found = found.into_iter();
    let found = found.map(|(id, holds)| (bare_playlist_id(&id.0).to_owned(), holds));
    marks.found = found.collect();
    marks.seen += 1;
    s.answered = true;
}

/// A row says that it has the songs only for a while.
pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let marks = &mut s.playlists.marks;
    let Some((_, until)) = marks.told else {
        return false;
    };
    if tx.clock() < until {
        tx.wake_at_key(WAKE, until);
        return false;
    }
    marks.told = None;
    marks.seen += 1;
    tx.animated();
    true
}

/// Puts these songs into a playlist, those that it does not have. Whether something is done:
/// a playlist that has them all only says so in its row, and another can be chosen.
pub(crate) fn press(
    s: &mut State,
    tx: &mut Tx,
    source: Arc<Source>,
    to: (PlaylistId, String),
    songs: Vec<Track>,
) -> bool {
    let marks = &s.playlists.marks;
    let asked = marks.source.ptr_eq(&Arc::downgrade(&source)) && marks.ids == ids(&songs);
    match marks.of(&to.0).filter(|_| asked) {
        Some(Holds::All) => {
            tx.announce(tr!("Already in {}", to.1), rune::LiveRegion::Polite);
            let list = bare_playlist_id(&to.0.0).to_owned();
            let marks = &mut s.playlists.marks;
            marks.told = Some((list, tx.clock() + TOLD));
            marks.seen += 1;
            false
        }
        Some(Holds::Some) => {
            write(s, source, to, songs, Vec::new(), true);
            true
        }
        None => {
            put(s, source, to, songs, Vec::new());
            true
        }
    }
}

pub(super) fn ids(songs: &[Track]) -> Vec<TrackId> {
    songs.iter().map(|song| song.id.clone()).collect()
}

/// To the end of an own playlist, from where Undo takes them out again.
/// `notes` says what is missing of them.
pub(crate) fn put(
    s: &mut State,
    source: Arc<Source>,
    to: (PlaylistId, String),
    songs: Vec<Track>,
    notes: Vec<String>,
) {
    write(s, source, to, songs, notes, false);
}

/// `missing` reads the playlist first and leaves out what it has. The service takes all of a
/// request or, when it has one of the songs, nothing.
fn write(
    s: &mut State,
    source: Arc<Source>,
    to: (PlaylistId, String),
    songs: Vec<Track>,
    notes: Vec<String>,
    missing: bool,
) {
    if songs.is_empty() || !menus::account(s, &source, "Sign in to add songs to your playlists") {
        return;
    }
    let (list, all) = (to.0.clone(), ids(&songs));
    let work = move |src: Arc<Source>| async move {
        let mut ids = all;
        if missing {
            let there = src.playlist(&list).await?;
            let there: HashSet<_> = there.tracks.iter().map(|t| &t.id).collect();
            ids.retain(|id| !there.contains(id));
            if ids.is_empty() {
                return Ok((ids, Added::There));
            }
        }
        let added = src.add_to_playlist(&list, &ids).await?;
        Ok((ids, added))
    };
    menus::request(s, source.clone(), work, move |s, result| match result {
        Ok((asked, Added::Entries(added))) => {
            told(
                s,
                source,
                to,
                songs,
                &arrived(&asked, added),
                &asked,
                &notes,
            );
        }
        Ok((_, Added::There)) if songs.len() > 1 && !missing => {
            write(s, source, to, songs, notes, true);
        }
        Ok((_, Added::There)) => {
            s.playlists.marks.note(&to.0, ids(&songs), true);
            let event = tr!("Already in {}", to.1);
            s.mention(messages::of_songs(s, &songs, None, &event));
        }
        Err(e) => {
            let again = move |s: &mut State| {
                let (source, to) = (source.clone(), to.clone());
                write(s, source, to, songs.clone(), notes.clone(), missing);
            };
            menus::failure_again(s, /* tr */ "Couldn't add to playlist.", &e, again);
        }
    });
}

/// `added` came of those that were `asked` for. The other songs were there.
fn told(
    s: &mut State,
    source: Arc<Source>,
    (id, name): (PlaylistId, String),
    songs: Vec<Track>,
    added: &[PlaylistRemove],
    asked: &[TrackId],
    notes: &[String],
) {
    refresh(s, &id);
    let (songs, there): (Vec<_>, Vec<_>) =
        songs.into_iter().partition(|song| asked.contains(&song.id));
    let marks = &mut s.playlists.marks;
    marks.note(&id, added.iter().map(|entry| entry.track.clone()), true);
    marks.note(&id, ids(&there), true);
    let (n, of) = (added.len(), asked.len());
    let event = tr!("Saved to {}", name);
    let mut message = if n == of {
        messages::of_songs(s, &songs, None, &event)
    } else {
        let came = |song: &&Track| added.iter().any(|entry| entry.track == song.id);
        let message = Message::of(tr!("{} of {} songs", n, of), event);
        message.songs(s, songs.iter().filter(came))
    };
    if !there.is_empty() {
        let n = there.len();
        message = message.and(&trn!(
            "{n} song was already there" | "{n} songs were already there" % n
        ));
    }
    message = notes
        .iter()
        .fold(message, |message, note| message.and(note));
    if !added.is_empty() {
        let added = added.to_vec();
        message = message.act(s.tr("Undo"), move |s: &mut State| {
            let to = (id.clone(), name.clone());
            take_out(s, source.clone(), to, added.clone(), songs.clone());
        });
    }
    s.tell(message);
}

/// These have the songs, as if the service had said so.
#[cfg(feature = "probe")]
pub(super) fn preview(s: &mut State, found: Vec<(PlaylistId, Holds)>) {
    answered(s, s.playlists.marks.asked, Ok(found));
}
