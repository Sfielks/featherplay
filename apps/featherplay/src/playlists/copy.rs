//! A playlist copied into a new one of the person's own. While the form asks for the name,
//! the order and who can see it, the list is read to its end: what can't be copied is said
//! before, and a list that did not come whole is not copied. One copy is made at a time.
use std::ops::ControlFlow;

use featherplay_controller::playlist_tools::{PlaylistSort, SortDirection, visible_order};
use featherplay_controller::playlist_write::{self as write, Halt, Made, New, Unmade};
use featherplay_ytm::api::LibraryRead;
use featherplay_ytm::{ApiError, PlaylistPart};
use rune::Tx;

use super::*;
use crate::stats::count;
use crate::ui::parts::Glyph;

mod service;
#[cfg(feature = "probe")]
pub(crate) use service::Book;
pub(crate) use service::Service;
#[cfg(all(test, feature = "probe"))]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Order {
    #[default]
    Same,
    Reversed,
    Title,
    Artist,
}

/// Each with its name and what it means.
pub(super) const ORDERS: [(Order, &str, &str); 4] = [
    (
        Order::Same,
        /* tr */ "Same",
        /* tr */ "The same order as the original.",
    ),
    (
        Order::Reversed,
        /* tr */ "Reversed",
        /* tr */ "The last song first.",
    ),
    (
        Order::Title,
        /* tr */ "Title",
        /* tr */ "By title, A to Z.",
    ),
    (
        Order::Artist,
        /* tr */ "Artist",
        /* tr */ "By artist, A to Z.",
    ),
];

impl Order {
    fn of(self, songs: Vec<Track>) -> Vec<Track> {
        let (sort, dir) = match self {
            Self::Same => return songs,
            Self::Reversed => (PlaylistSort::Custom, SortDirection::Descending),
            Self::Title => (PlaylistSort::Title, SortDirection::Ascending),
            Self::Artist => (PlaylistSort::Artist, SortDirection::Ascending),
        };
        let places = visible_order(&songs, &[], "", sort, dir);
        places.into_iter().map(|i| songs[i].clone()).collect()
    }
}

/// What the form asks about.
pub(super) struct Copy {
    list: PlaylistSummary,
    pub order: Order,
    songs: Songs,
    /// The reading ends once this is gone.
    reads: Arc<()>,
}

enum Songs {
    /// So many have come.
    Come(usize),
    Whole(Box<Playlist>),
    Failed,
}

/// Whether the form can go, and what a press on its main button does then.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ready {
    Waits,
    Yes,
    Again,
}

impl Copy {
    pub(super) fn ready(&self) -> Ready {
        match &self.songs {
            Songs::Whole(p) if !p.tracks.is_empty() => Ready::Yes,
            Songs::Failed => Ready::Again,
            _ => Ready::Waits,
        }
    }

    /// The cover, and which list with how many songs.
    pub(super) fn head(&self) -> (Option<String>, String) {
        let read = match &self.songs {
            Songs::Whole(p) => Some(p),
            _ => None,
        };
        let first = || crate::art::track_url(read?.tracks.first()?).map(|url| url.into_owned());
        let art = self.list.thumbnail.clone().or_else(first);
        let number = match read {
            Some(p) if !p.cut() => Some(p.tracks.len() + p.gone),
            Some(p) => p.summary.count.map(|n| n as usize),
            None => self.list.count.map(|n| n as usize),
        };
        let title = &self.list.title;
        let line = number.map_or_else(
            || title.clone(),
            |n| trn!("{}, {} song" | "{}, {} songs" % n, title, count(n as u64)),
        );
        (art, line)
    }

    /// What is to be known before the copy. It always has its line.
    pub(super) fn note(&self) -> (Glyph, String) {
        match &self.songs {
            Songs::Come(0) => (Glyph::Note, tr!("Reading the songs…").into()),
            Songs::Come(n) => (Glyph::Note, tr!("Reading the songs… {}", count(*n as u64))),
            Songs::Failed => (
                Glyph::Info,
                tr!("Couldn't read all of the playlist.").into(),
            ),
            Songs::Whole(p) if p.tracks.is_empty() => {
                (Glyph::Info, tr!("There are no songs to copy.").into())
            }
            Songs::Whole(p) if p.cut() => {
                let read = count((p.tracks.len() + p.gone) as u64);
                let line = match p.summary.count {
                    Some(all) => tr!(
                        "Only the first {} of {} songs can be copied.",
                        read,
                        count(u64::from(all))
                    ),
                    None => tr!("Only the first {} songs can be copied.", read),
                };
                (Glyph::Info, line)
            }
            Songs::Whole(p) if p.gone > 0 => {
                let line = trn!(
                    "{n} song no longer plays. It is left out."
                        | "{n} songs no longer play. They are left out." % p.gone
                );
                (Glyph::Note, line)
            }
            Songs::Whole(_) => (Glyph::Check, tr!("All songs can be copied.").into()),
        }
    }
}

/// Whether a playlist can be copied. The episodes of a podcast are not songs.
pub(crate) fn offered(id: &PlaylistId) -> bool {
    !podcast_playlist(&id.0)
}

/// Asks how, over the page. The form comes out of the pressed entry of a menu, whose shade
/// may still be there, and goes back into the menu's own button.
pub(crate) fn ask(
    s: &mut State,
    tx: &mut Tx,
    source: Arc<Source>,
    list: PlaylistSummary,
    (back, shaded): (Option<String>, bool),
) {
    if s.playlists.copying.is_some() {
        s.mention(s.tr("Wait until the last copy is done"));
        return;
    }
    if !menus::account(s, &source, "Sign in to add songs to your playlists") {
        return;
    }
    let id = bare_playlist_id(&list.id.0);
    let mine = list.owned
        || s.playlists.created.iter().any(|made| same(made, &list.id))
        || s.home.sidebar_playlist(id).is_some_and(|(_, owned)| owned);
    let name = write::fitting_name(&list.title);
    let name = if mine {
        // The end of a long name makes room for the word.
        let kept: String = name.chars().take(write::NAME - 20).collect();
        write::fitting_name(&tr!("{} copy", kept.trim_end()))
    } else {
        name
    };
    s.playlists.sheet.grow_from_menu(back, shaded, tx);
    let copy = Copy {
        list,
        order: Order::Same,
        songs: Songs::Come(0),
        reads: Arc::default(),
    };
    show(s, source, Mode::Copy(Box::new(copy)), &name);
    read(s);
}

/// The one that is asked about.
pub(super) fn asked(s: &State) -> Option<&Copy> {
    match &s.playlists.dialog.as_ref()?.mode {
        Mode::Copy(copy) => Some(copy),
        _ => None,
    }
}

fn asked_mut(s: &mut State) -> Option<&mut Copy> {
    match &mut s.playlists.dialog.as_mut()?.mode {
        Mode::Copy(copy) => Some(copy),
        _ => None,
    }
}

pub(super) fn put_in_order(s: &mut State, order: Order) {
    if let Some(copy) = asked_mut(s) {
        copy.order = order;
    }
}

/// Reads the list for the open form.
pub(super) fn read(s: &mut State) {
    let Some(source) = s.playlists.dialog.as_ref().map(|d| d.source.clone()) else {
        return;
    };
    let Some(copy) = asked_mut(s) else { return };
    copy.songs = Songs::Come(0);
    copy.reads = Arc::default();
    let (id, reads) = (copy.list.id.clone(), Arc::downgrade(&copy.reads));
    let post = s.post();
    // An answer to a form that is closed, or to an earlier try, is for nobody.
    let to = move |s: &mut State, reads: &Weak<()>, songs| {
        let copy = asked_mut(s).filter(|copy| Arc::as_ptr(&copy.reads) == reads.as_ptr());
        if let Some(copy) = copy {
            copy.songs = songs;
            s.answered = true;
        }
    };
    let part = reads.clone();
    let work = move |src: Arc<Source>| async move {
        let (mut whole, rest) = src.playlist_first(&id).await?;
        let Some(rest) = rest else { return Ok(whole) };
        let come = |n| {
            let part = part.clone();
            post.send(move |s: &mut State| to(s, &part, Songs::Come(n)));
        };
        come(whole.tracks.len());
        let each = |next| {
            if let PlaylistPart::More {
                tracks,
                entries,
                added,
                gone,
            } = next
            {
                whole.tracks.extend(tracks);
                whole.entries.extend(entries);
                whole.added.extend(added);
                whole.gone += gone;
            }
            come(whole.tracks.len());
            if part.strong_count() > 0 {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        };
        whole.pages = src.playlist_rest(rest, each).await?;
        Ok(whole)
    };
    menus::request(s, source, work, move |s, result| {
        let songs = match result {
            Ok(mut p) => {
                // What is being taken out of it here is not copied.
                let catalog = &s.transport.catalog;
                let before = p.tracks.len();
                catalog.drop_removed(&p.summary.id, &mut p.tracks, &mut p.entries, &mut p.added);
                let out = (before - p.tracks.len()) as u32;
                p.summary.count = p.summary.count.map(|n| n.saturating_sub(out));
                Songs::Whole(Box::new(p))
            }
            Err(e) => {
                log::warn!("a playlist wasn't read for a copy: {e}");
                Songs::Failed
            }
        };
        to(s, &reads, songs);
    });
}

/// One copy, also for another try.
struct Job {
    source: Arc<Source>,
    art: Option<String>,
    new: New,
    songs: Vec<Track>,
}

/// The form is answered.
pub(super) fn begin(
    s: &mut State,
    source: Arc<Source>,
    copy: Copy,
    name: String,
    privacy: PlaylistPrivacy,
) {
    let art = copy.head().0;
    let Songs::Whole(list) = copy.songs else {
        return;
    };
    let songs = copy.order.of(list.tracks);
    let new = New {
        name,
        privacy,
        songs: songs.iter().map(|song| song.id.clone()).collect(),
    };
    let job = Job {
        source,
        art,
        new,
        songs,
    };
    start(s, Arc::new(job), None);
}

fn message(s: &State, job: &Job, event: String) -> Message {
    Message::of(job.new.name.as_str(), event).covers(s, [job.art.as_deref()])
}

/// `done` songs are in. None is the look at what came, for which the last twentieth of the
/// line is kept: with a song that isn't available it takes a while.
fn say(s: &mut State, job: &Job, done: Option<usize>) {
    let of = job.songs.len();
    let event = match done {
        Some(n) => tr!("Copying… {} of {}", count(n as u64), count(of as u64)),
        None => tr!("Checking the playlist…").into(),
    };
    let message = message(s, job, event).part(19 * done.unwrap_or(of), 20 * of);
    s.tell(message);
}

type End = Result<(Made, Result<Option<usize>, Halt>), Unmade>;

/// `made` is there already, with the first of the songs.
fn start(s: &mut State, job: Arc<Job>, made: Option<Made>) {
    if s.playlists.copying.is_some() {
        s.mention(s.tr("Wait until the last copy is done"));
        return;
    }
    s.playlists.revision = s.playlists.revision.wrapping_add(1);
    let number = s.playlists.revision;
    if !menus::account(s, &job.source, "Sign in to add songs to your playlists") {
        return;
    }
    s.playlists.copying = Some(number);
    say(s, &job, Some(made.as_ref().map_or(0, |made| made.sent)));
    let (post, of) = (s.post(), job.clone());
    let service = Service::new(s, &job.source);
    let work = move |_| async move {
        let each = |done| {
            let of = of.clone();
            post.send(move |s: &mut State| {
                if s.playlists.copying == Some(number) {
                    say(s, &of, done);
                }
            });
        };
        let mut made = match made {
            Some(made) => made,
            None => match write::create(&service, &of.new).await {
                Ok(made) => made,
                Err(unmade) => return Ok(Err(unmade)),
            },
        };
        each(Some(made.sent));
        let songs = &of.new.songs;
        let rest = write::write_rest(&service, &mut made, songs, |n| each(Some(n))).await;
        let end = match rest {
            Ok(()) => {
                each(None);
                Ok(write::count(&service, &made).await)
            }
            Err(halt) => Err(halt),
        };
        Ok(Ok((made, end)))
    };
    menus::request(
        s,
        job.source.clone(),
        work,
        move |s, end: Result<End, ApiError>| {
            if s.playlists.copying == Some(number)
                && let Ok(end) = end
            {
                s.playlists.copying = None;
                s.worked();
                ended(s, job, end);
            }
        },
    );
}

fn ended(s: &mut State, job: Arc<Job>, end: End) {
    let (made, end) = match end {
        Ok(made) => made,
        Err(Unmade::Failed(e)) => {
            let again = move |s: &mut State| start(s, job.clone(), None);
            menus::failure_again(s, "Couldn't create the playlist.", &e, again);
            return;
        }
        Err(Unmade::Unsure) => {
            // Another try could make a second one.
            let line = s.tr("No answer came. Look in your library before you copy it again.");
            let message = message(s, &job, line).failed();
            let look = |s: &mut State| s.navigate(Page::Library);
            s.tell(message.act(s.tr("Library"), look));
            return;
        }
    };
    let ids = job.new.songs[..made.sent].iter().cloned();
    s.playlists.marks.came(&made.id, ids);
    let all = job.songs.len();
    let part = |n: usize| (count(n as u64), count(all as u64));
    let undo = {
        let (job, id) = (job.clone(), made.id.clone());
        move |s: &mut State| take_back(s, &job, id.clone())
    };
    let id = made.id.clone();
    let told = match end {
        Ok(there) => {
            let event = match there {
                None => tr!("In your library").to_owned(),
                Some(n) if n < all => {
                    let (n, of) = part(n);
                    tr!("In your library, {} of {} songs", n, of)
                }
                Some(_) => trn!(
                    "In your library, {} song" | "In your library, {} songs" % all,
                    count(all as u64)
                ),
            };
            let message = message(s, &job, event).done();
            message.act(s.tr("Undo"), undo)
        }
        Err(Halt::Failed(e)) => {
            let (n, of) = part(made.sent);
            let line = tr!("Only {} of {} songs are in it", n, of);
            let message = message(s, &job, line).failed();
            if menus::signed_out(&e) {
                menus::sign_in(s, message)
            } else {
                message.act(s.tr("Add the rest"), move |s: &mut State| {
                    start(s, job.clone(), Some(made.clone()));
                })
            }
        }
        Err(Halt::Unclear) => {
            let line = s.tr("Some of its songs are missing");
            let message = message(s, &job, line).failed();
            message.act(s.tr("Undo"), undo)
        }
    };
    created(s, id, told);
}

/// The playlist goes again.
fn take_back(s: &mut State, job: &Arc<Job>, id: PlaylistId) {
    let (list, job) = (id.clone(), job.clone());
    let work = move |src: Arc<Source>| async move { src.delete_playlist(&list).await };
    menus::request(s, job.source.clone(), work, move |s, result| match result {
        Ok(()) => {
            s.playlists.created.remove(&id);
            dialog::gone(s, &dialog::named(&id.0, &job.new.name));
            let line = menus::in_library(false).to_owned();
            let message = message(s, &job, line).gone();
            s.tell(message);
        }
        Err(e) => menus::failure(s, "Couldn't delete the playlist.", &e),
    });
}

/// For pictures: the form as it is after this much of the list came.
#[cfg(feature = "probe")]
pub(super) fn preview(s: &mut State, source: Arc<Source>, list: PlaylistSummary, what: &str) {
    let Source::Fixtures(fixtures) = &*source else {
        return;
    };
    let Ok(mut whole) = fixtures.playlist(&list.id) else {
        return;
    };
    let mut copy = Copy {
        order: Order::Same,
        songs: Songs::Come(0),
        reads: Arc::default(),
        list,
    };
    match what {
        "gone" => whole.gone = 3,
        "long" => {
            let songs = whole.tracks.clone();
            whole.tracks = songs.into_iter().cycle().take(5000).collect();
            (whole.pages, whole.summary.count) = (50, Some(7240));
        }
        "none" => whole.tracks.clear(),
        _ => {}
    }
    copy.songs = match what {
        "reads" => Songs::Come(1200),
        "failed" => Songs::Failed,
        _ => Songs::Whole(Box::new(whole)),
    };
    let name = copy.list.title.clone();
    show(s, source, Mode::Copy(Box::new(copy)), &name);
}
