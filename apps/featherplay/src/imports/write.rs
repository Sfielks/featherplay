//! Makes the playlist of an import, asks how before that, and says what came of it. How far
//! it is stands on the disk before each write, so that nothing is made twice.
use featherplay_controller::playlist_write::{
    self as write, Account, Halt, Listed, MOST, Made, New, Unmade, fitting_name,
};
use featherplay_core::model::{PlaylistId, TrackId};
use featherplay_ytm::PlaylistPrivacy;
use rune::{col, row};
use tokio::sync::oneshot;

use super::*;
use crate::menus;
use crate::playlists::copy::Service;
use crate::ui::parts::choice::{Turn, drawn};
use crate::ui::parts::{Glyph, Say, say, target, words as text};
use crate::ui::tokens::{Type, radius};

/// What is done with a playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Does {
    /// Whatever isn't in it yet goes in. If there is none, it's made first.
    Adds,
    /// A person says that it's there, though no answer came. It's looked for, then the same.
    Finds,
    /// It's only read which songs came.
    Looks {
        /// By a person, who is told what came of it.
        asked: bool,
    },
}

/// The one that is being written.
pub(super) struct Writes {
    /// Dropped when this operation is cut off, even if the same account signs back in.
    _live: Arc<()>,
    pub job: u64,
    list: usize,
    number: u64,
    pub done: usize,
    pub of: usize,
    /// All songs are sent, and it is counted what came.
    pub checks: bool,
    /// How the other playlists of the file make themselves, once it's known whose they are.
    follows: Option<(PlaylistPrivacy, bool)>,
    does: Does,
    /// It made itself, and in what way.
    itself: Option<(PlaylistPrivacy, bool)>,
    /// The playlist is new, and nothing was sent for it yet.
    unsent: bool,
}

impl Writes {
    #[cfg(feature = "probe")]
    pub(super) fn shown(job: u64, done: usize, of: usize, checks: bool) -> Self {
        Self {
            _live: Arc::new(()),
            job,
            list: 0,
            number: 0,
            done,
            of,
            checks,
            follows: None,
            does: Does::Adds,
            itself: None,
            unsent: false,
        }
    }

    pub(super) fn is(&self, job: u64, list: usize) -> bool {
        (self.job, self.list) == (job, list)
    }
}

/// What the form asks for one playlist of an import.
#[derive(Clone, Default)]
pub(crate) struct Making {
    job: u64,
    list: usize,
    ready: usize,
    check: usize,
    missing: usize,
    waits: usize,
    /// The other playlists of the file that aren't made yet.
    others: usize,
    best: bool,
    same: bool,
}

#[derive(Clone, Copy)]
enum Ask {
    Best,
    Same,
}

const BEST: f32 = 74.;
const SAME: f32 = 56.;
const NOTE: f32 = 46.;

/// Another one has to wait.
pub(crate) fn writes(s: &State) -> bool {
    let writes = s.imports.writes.as_ref();
    writes.is_some_and(|w| w.does != Does::Looks { asked: false })
}

/// The same for what a person does: a look that nobody asked for gives way to it.
pub(super) fn busy(s: &mut State) -> bool {
    if !writes(s)
        && let Some(look) = s.imports.writes.take()
    {
        s.imports.looked.remove(&(look.job, look.list));
        changed(s);
    }
    writes(s)
}

impl Making {
    pub(crate) fn place(&self) -> (u64, usize) {
        (self.job, self.list)
    }

    /// The songs it begins with.
    pub(crate) fn starts(&self) -> usize {
        self.wanted().min(MOST)
    }

    fn wanted(&self) -> usize {
        self.ready + if self.best { self.check } else { 0 }
    }

    pub(crate) fn high(&self) -> f32 {
        let part = |there: bool, high| if there { high } else { 0. };
        part(self.check > 0, BEST)
            + part(self.others > 0, SAME)
            + part(self.missing + self.waits > 0, NOTE)
            + part(self.wanted() > MOST, NOTE)
    }

    pub(crate) fn covers(&self, s: &State) -> Vec<String> {
        let wish = s
            .imports
            .job(self.job)
            .and_then(|job| job.lists.get(self.list));
        wish.map_or_else(Vec::new, page::covers)
    }

    pub(crate) fn view(&self, s: &State, wide: f32) -> El {
        let look = &s.look;
        let ask = |ask: Ask, name: String, about: String, high: f32, on: bool| {
            let key = match ask {
                Ask::Best => "import-best",
                Ask::Same => "import-same",
            };
            let line = target(look, Say::new(key, &name), true)
                .role("switch")
                .checked(on)
                .description(&about)
                .w_full()
                .h(high)
                .gap(16.)
                .items_start()
                .radius(radius::FIELD)
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .child(say(&name, Type::Button, look.ink).help_when_truncated(&name))
                        .child(
                            text(&about, Type::SecondLine, look.ink2)
                                .max_lines(2)
                                .help_when_truncated(&about)
                                .pt(2.),
                        ),
                )
                .child(drawn(look, Turn::of(s, key, on), true));
            Turn::feels(line, key).on_press(move |s: &mut State| {
                if let Some(making) = crate::playlists::making(s) {
                    match ask {
                        Ask::Best => making.best = !making.best,
                        Ask::Same => making.same = !making.same,
                    }
                }
            })
        };
        let best = (self.check > 0).then(|| {
            let name = trn!(
                "Add the {} unchecked one too" | "Add the {} unchecked ones too" % self.check,
                count(self.check as u64)
            );
            let about = s.tr("Takes the first answer for each. Otherwise they stay in the import.");
            ask(Ask::Best, name, about, BEST, self.best)
        });
        let same = (self.others > 0).then(|| {
            let name = trn!(
                "Do the same for the other one" | "Do the same for the other {n}" % self.others
            );
            let about = s.tr("Each one is created when its songs are found.");
            ask(Ask::Same, name, about, SAME, self.same)
        });
        let note = |line: String| {
            row()
                .h(NOTE)
                .gap(10.)
                .items_start()
                .child(Glyph::Info.el(18., look.ink2))
                .child(
                    text(&line, Type::SecondLine, look.ink)
                        .role("status")
                        .grow(1.)
                        .flex_basis(0.)
                        .min_w(0.)
                        .max_lines(2)
                        .help_when_truncated(&line),
                )
        };
        let more = self.wanted().saturating_sub(MOST);
        let most = (more > 0).then(|| {
            note(trn!(
                "A playlist holds {} songs. The first ones go in, and {} stays in the import."
                    | "A playlist holds {} songs. The first ones go in, and {} stay in the import."
                        % more,
                count(MOST as u64),
                count(more as u64)
            ))
        });
        let away = self.missing + self.waits;
        let away = (away > 0).then(|| {
            let line = if self.waits > 0 {
                trn!(
                    "{} isn't searched or found yet. It stays in the import."
                        | "{} aren't searched or found yet. They stay in the import." % away,
                    count(away as u64)
                )
            } else {
                trn!(
                    "{} wasn't found. It stays in the import."
                        | "{} weren't found. They stay in the import." % away,
                    count(away as u64)
                )
            };
            note(line)
        });
        let base = col().w(wide).children(best).children(same);
        base.children(most).children(away)
    }
}

/// Asks for a name, over the page.
pub(super) fn ask(s: &mut State, tx: &mut Tx) {
    if busy(s) {
        s.mention(s.tr("Wait until the last playlist is made"));
        return;
    }
    let Some((job, list)) = s.imports.shown() else {
        return;
    };
    let wish = &job.lists[list];
    let counts = wish.counts();
    let others = job.lists.iter().enumerate();
    let others = others
        .filter(|(at, other)| *at != list && other.writing.is_none() && other.follows.is_none())
        .count();
    let making = Making {
        job: job.id,
        list,
        ready: counts.ready,
        check: counts.check,
        missing: counts.missing + counts.failed,
        waits: counts.waits,
        others,
        // Without them there would be nothing in it.
        best: counts.ready == 0,
        same: others > 0,
    };
    let name = fitting_name(&wish.name);
    crate::playlists::make_import(s, making, &name, tx);
}

/// The form is answered.
pub(crate) fn begin(s: &mut State, of: &Making, name: String, privacy: PlaylistPrivacy) {
    if busy(s) {
        return;
    }
    let Some(job) = s.imports.job_mut(of.job) else {
        return;
    };
    let wish = &mut job.lists[of.list];
    if wish.writing.is_some() {
        return;
    }
    if of.best {
        wish.take_first();
    }
    if wish.counts().ready == 0 {
        return;
    }
    wish.begin(name, privacy);
    changed(s);
    start(s, of.job, of.list, Does::Adds);
    if let Some(writes) = s.imports.writes.as_mut().filter(|_| of.same) {
        writes.follows = Some((privacy, of.best));
    }
}

/// After a search or a writing: what waited for it.
pub(super) fn next(s: &mut State) {
    follow(s);
    look(s);
}

/// Reads the next playlist of which nobody knows yet what came. Each one once, until there is
/// a new chance.
pub(super) fn look(s: &mut State) {
    if s.imports.writes.is_some() || !s.signed_in || s.imports.whose.is_none() {
        return;
    }
    let i = &s.imports;
    let mine = i.jobs.iter().filter(|job| job.owner == i.whose);
    let mut lists = mine.flat_map(|job| {
        let lists = job.lists.iter().enumerate();
        lists.map(|(at, wish)| ((job.id, at), wish))
    });
    let next = lists.find(|(place, wish)| wish.unseen() && !i.looked.contains(place));
    if let Some(((id, list), _)) = next {
        s.imports.looked.insert((id, list));
        start(s, id, list, Does::Looks { asked: false });
    }
}

/// The next playlist that was to make itself, once its songs are found. Only in the account
/// that was asked for it, and not while a person is asked about it.
pub(super) fn follow(s: &mut State) {
    if s.imports.writes.is_some() || !s.signed_in {
        return;
    }
    let Some(whose) = s.imports.whose.clone() else {
        return learn(s);
    };
    let asked = crate::playlists::asks_import(s);
    let mine = |job: &&mut Job| job.owner.as_ref() == Some(&whose);
    for job in s.imports.jobs.iter_mut().filter(mine) {
        for (list, wish) in job.lists.iter_mut().enumerate() {
            let open = asked == Some((job.id, list));
            if open || wish.writing.is_some() || wish.counts().waits > 0 {
                continue;
            }
            let Some((privacy, best)) = wish.follows.take() else {
                continue;
            };
            if best {
                wish.take_first();
            }
            if wish.counts().ready > 0 {
                wish.begin(fitting_name(&wish.name), privacy);
                let id = job.id;
                changed(s);
                start(s, id, list, Does::Adds);
                if let Some(writes) = &mut s.imports.writes {
                    writes.itself = Some((privacy, best));
                }
                return;
            }
        }
    }
}

/// Whatever isn't in the playlist yet goes in, or it is looked again what is.
pub(super) fn go_on(s: &mut State) {
    let shown = s.imports.shown().map(|(job, list)| (job.id, list));
    if let Some((id, list)) = shown {
        rest(s, id, list);
    }
}

fn rest(s: &mut State, id: u64, list: usize) {
    if busy(s) {
        s.mention(s.tr("Wait until the last playlist is made"));
        return;
    }
    let job = s.imports.job_mut(id);
    let Some(wish) = job.and_then(|job| job.lists.get_mut(list)) else {
        return;
    };
    if wish.go_on() {
        start(s, id, list, Does::Adds);
    } else {
        save(s, id, Unkept::List(list));
        changed(s);
    }
}

/// A person wants to know now which songs came.
pub(super) fn check_now(s: &mut State) {
    looks(s, Does::Looks { asked: true });
}

/// A person says that the playlist without an answer is there. It is looked for, and whatever
/// it lacks goes in.
pub(super) fn is_there(s: &mut State) {
    looks(s, Does::Finds);
}

fn looks(s: &mut State, does: Does) {
    let shown = s.imports.shown().map(|(job, list)| (job.id, list));
    if let Some((id, list)) = shown {
        if busy(s) {
            s.mention(s.tr("Wait until the last playlist is made"));
        } else {
            start(s, id, list, does);
        }
    }
}

/// A person looked, and there is no such playlist.
pub(super) fn not_there(s: &mut State) {
    if page::change_shown(s, Wish::unmade).is_some() {
        changed(s);
    }
}

pub(super) fn open_made(s: &mut State) {
    let id = s.imports.wish().and_then(Wish::playlist);
    if let Some(id) = id.cloned() {
        crate::browse::open_place(s, featherplay_controller::place::Place::Playlist(id));
    }
}

/// Another account. What came so far is kept with the one it was made for.
pub(super) fn cut_off(s: &mut State) {
    let Some(writes) = s.imports.writes.take() else {
        return;
    };
    s.worked();
    if let Some(job) = s.imports.job_mut(writes.job).filter(|_| writes.unsent) {
        let wish = &mut job.lists[writes.list];
        wish.unmade();
        wish.follows = writes.itself;
        save(s, writes.job, Unkept::List(writes.list));
    }
}

/// The account, with every step on the disk before it is taken.
struct Kept {
    live: std::sync::Weak<()>,
    service: Service,
    post: crate::state::Post,
    number: u64,
}

impl Kept {
    /// Whose sign-in this is. Unless that account may go on with the import, and that is on
    /// the disk, nothing is written.
    async fn claim(&self, makes: bool) -> Result<Option<Vec<PlaylistId>>, Stop> {
        let whose = self.service.whose().await.map_err(Stop::Failed)?;
        let before = if makes {
            self.playlists(None).await.map_err(Stop::Failed)?
        } else {
            None
        };
        let (tell, told) = oneshot::channel();
        let number = self.number;
        self.post.send(move |s: &mut State| {
            let Some(writes) = s.imports.writes.as_mut().filter(|w| w.number == number) else {
                return;
            };
            let (id, list, follows) = (writes.job, writes.list, writes.follows.take());
            let looks = matches!(writes.does, Does::Looks { .. });
            // Only now: a late answer is about the account of before.
            s.imports.whose = Some(whose.clone());
            let Some(job) = s.imports.job_mut(id) else {
                return;
            };
            if job.owner.as_ref().is_some_and(|owner| *owner != whose) {
                _ = tell.send(Err(Stop::Another));
                return;
            }
            if makes {
                let Some(writing) = job.lists[list].writing.as_mut() else {
                    return;
                };
                writing.before.clone_from(&before);
            }
            let new = job.owner.replace(whose).is_none() || follows.is_some();
            if follows.is_some() {
                for (at, other) in job.lists.iter_mut().enumerate() {
                    if at != list && other.writing.is_none() {
                        other.follows = follows;
                    }
                }
            }
            if let Some(writes) = &mut s.imports.writes {
                writes.unsent = false;
            }
            if looks && !new {
                _ = tell.send(Ok(None));
                return;
            }
            let what = if new { Unkept::All } else { Unkept::List(list) };
            save_then(s, id, what, move |kept| {
                _ = tell.send(if kept { Ok(before) } else { Err(Stop::Unkept) });
            });
        });
        // Nobody answers once another account is there.
        told.await.unwrap_or(Err(Stop::Another))
    }
}

impl Account for Kept {
    fn may(&self) -> bool {
        self.live.upgrade().is_some() && self.service.may()
    }
    async fn playlists(&self, name: Option<&str>) -> Result<Option<Vec<PlaylistId>>, ApiError> {
        self.service.playlists(name).await
    }
    async fn create(&self, new: &New, songs: &[TrackId]) -> Result<PlaylistId, ApiError> {
        self.service.create(new, songs).await
    }
    async fn append(&self, list: &PlaylistId, songs: &[TrackId]) -> Result<usize, ApiError> {
        self.service.append(list, songs).await
    }
    async fn songs(&self, list: &PlaylistId) -> Result<Listed, ApiError> {
        self.service.songs(list).await
    }
    async fn keep(&self, made: &Made) -> bool {
        let (tell, kept) = oneshot::channel();
        let (number, made) = (self.number, made.clone());
        self.post.send(move |s: &mut State| {
            if let Some((id, list)) = written(s, number, made) {
                save_then(s, id, Unkept::List(list), move |ok| _ = tell.send(ok));
            }
        });
        kept.await.unwrap_or(false)
    }
    async fn pause(&self, time: Duration) {
        self.service.pause(time).await;
    }
}

fn written(s: &mut State, number: u64, made: Made) -> Option<(u64, usize)> {
    let writes = s.imports.writes.as_ref().filter(|w| w.number == number)?;
    let (id, list) = (writes.job, writes.list);
    s.imports.job_mut(id)?.lists.get_mut(list)?.came(made);
    Some((id, list))
}

/// Why nothing was written.
enum Stop {
    /// No answer to whose sign-in this is, or to where the playlist is.
    Failed(ApiError),
    Unmade(Unmade),
    /// The import is another account's.
    Another,
    /// It isn't on the disk.
    Unkept,
    /// The playlist that a person says is there wasn't found.
    Nowhere,
}

/// How far it came, and why it stopped before the end.
type End = Result<(Made, Option<Halt>), Stop>;

fn start(s: &mut State, id: u64, list: usize, does: Does) {
    let source = s.source();
    let writing = s
        .imports
        .job(id)
        .and_then(|job| job.lists[list].writing.clone());
    let Some(writing) = writing else { return };
    let makes = writing.made.is_none() && does == Does::Adds;
    let quiet = does == Does::Looks { asked: false };
    if quiet && !source.signed_in() {
        return;
    }
    if !quiet && !menus::account(s, &source, "Sign in to add songs to your playlists") {
        if makes && let Some(job) = s.imports.job_mut(id) {
            job.lists[list].unmade();
        }
        return;
    }
    let number = s.imports.next_number();
    let live = Arc::new(());
    let operation = Arc::downgrade(&live);
    s.imports.writes = Some(Writes {
        _live: live,
        job: id,
        list,
        number,
        done: writing.made.as_ref().map_or(0, |made| made.sent),
        of: writing.new.songs.len(),
        checks: does != Does::Adds || writing.made.as_ref().is_some_and(|made| made.unseen),
        follows: None,
        does,
        itself: None,
        unsent: makes,
    });
    // Its rows are closed now.
    if s.imports
        .shown()
        .is_some_and(|(job, at)| (job.id, at) == (id, list))
    {
        listen::ends(s);
        s.imports.page.close_all();
    }
    changed(s);
    let account = Kept {
        live: operation,
        service: Service::new(s, &source),
        post: s.post(),
        number,
    };
    let post = s.post();
    let work = move |_| async move {
        let say = |done: usize, checks: bool| {
            post.send(move |s: &mut State| {
                let writes = s.imports.writes.as_mut().filter(|w| w.number == number);
                if let Some(writes) = writes {
                    (writes.done, writes.checks) = (done, checks);
                    changed(s);
                }
            });
        };
        let before = match account.claim(makes).await {
            Ok(before) => before,
            Err(stop) => return Ok(Err(stop)),
        };
        let songs = &writing.new.songs;
        let made = match writing.made {
            Some(mut made) if matches!(does, Does::Looks { .. }) => {
                let read = write::check(&account, &mut made, songs).await;
                return Ok(Ok((made, read.err().map(Halt::Failed))));
            }
            Some(made) => Ok(made),
            None if does == Does::Finds => {
                match write::find(&account, &writing.new, writing.before.as_deref()).await {
                    Ok(made) => made.ok_or(Stop::Nowhere),
                    Err(e) => Err(Stop::Failed(e)),
                }
            }
            None => write::create_after(&account, &writing.new, before.as_deref())
                .await
                .map_err(Stop::Unmade),
        };
        let mut made = match made {
            Ok(made) => made,
            Err(stop) => return Ok(Err(stop)),
        };
        if !account.keep(&made).await {
            return Ok(Ok((made, Some(Halt::Unkept))));
        }
        say(made.sent, false);
        let rest = write::write_rest(&account, &mut made, songs, |n| say(n, false)).await;
        let halt = rest.err();
        if halt
            .as_ref()
            .is_none_or(|halt| made.unseen && refusal(halt))
        {
            say(made.sent, true);
            // Without an answer it stays unseen, and is read again at the next chance.
            if let Err(e) = write::check(&account, &mut made, songs).await {
                log::warn!("a new playlist wasn't read: {e}");
            }
        }
        Ok(Ok((made, halt)))
    };
    menus::request(s, source, work, move |s, end: Result<End, ApiError>| {
        if let Ok(end) = end {
            ended(s, number, end);
        }
    });
}

/// The service said no to the songs, and not to the account.
fn refusal(halt: &Halt) -> bool {
    matches!(halt, Halt::Failed(e) if e.refused() && !menus::signed_out(e))
}

fn ended(s: &mut State, number: u64, end: End) {
    let Some(writes) = s.imports.writes.take_if(|w| w.number == number) else {
        return;
    };
    let (id, list, does) = (writes.job, writes.list, writes.does);
    let quiet = does == Does::Looks { asked: false };
    let here = s.library() == Page::Import
        && !s.page.is_stage()
        && s.imports
            .shown()
            .is_some_and(|(job, at)| (job.id, at) == (id, list));
    let Some(job) = s.imports.job_mut(id) else {
        return;
    };
    let wish = &mut job.lists[list];
    let makes = does == Does::Adds && wish.playlist().is_none();
    let name = wish.name.clone();
    let songs: Vec<_> = wish.songs.iter().filter_map(Item::track).cloned().collect();
    let about = |s: &State, line: String| Message::of(name.as_str(), line).songs(s, &songs);
    // Whatever stopped it before the create, there is no playlist.
    if makes
        && end
            .as_ref()
            .is_err_and(|stop| !matches!(stop, Stop::Unmade(Unmade::Unsure)))
    {
        wish.unmade();
    }
    match end {
        Err(_) if quiet => {}
        Err(Stop::Failed(e) | Stop::Unmade(Unmade::Failed(e))) => {
            let what = if makes {
                /* tr */
                "Couldn't create the playlist."
            } else {
                /* tr */
                "Couldn't add the songs."
            };
            s.tell(menus::failed(s, &name, &s.tr(what), &e));
        }
        Err(Stop::Unmade(Unmade::Unsure)) => {
            // The page says it at length.
            if !here {
                let line = s.tr("The music service didn't answer. Look in your library.");
                let message = about(s, line).failed();
                s.tell(message.act(s.tr("Open import"), move |s: &mut State| show(s, id, list)));
            }
        }
        Err(Stop::Another) => s.mention(s.tr("This import belongs to another account")),
        Err(Stop::Unkept) => {
            let line = s.tr("The import can't be saved on this PC, so nothing was written.");
            let message = about(s, line).failed();
            s.tell(message);
        }
        Err(Stop::Nowhere) => {
            let line = s.tr("Couldn't confirm which playlist was created. Check your library or make a new playlist.");
            let message = about(s, line).failed();
            s.tell(message);
        }
        // A new one can take a while to show, so only a person's look says that it's gone.
        Ok((_, Some(Halt::Failed(ApiError::NotFound)))) if !quiet => {
            wish.unmade();
            let line = s.tr("This playlist isn't in your library any more");
            let message = about(s, line).failed();
            s.tell(message);
        }
        Ok((made, halt)) => {
            wish.came(made.clone());
            if let Some(writing) = &mut wish.writing
                && !matches!(does, Does::Looks { .. })
            {
                writing.refused = halt.as_ref().is_some_and(refusal);
            }
            let there = wish.songs.iter().filter(|item| item.added);
            let ids: Vec<_> = there
                .filter_map(Item::track)
                .map(|t| t.id.clone())
                .collect();
            let (whole, unseen) = (wish.lacks() == Some(0), wish.unseen());
            if unseen {
                // This was a chance too.
                s.imports.looked.insert((id, list));
            }
            let told = if quiet && (whole || unseen) {
                None
            } else if whole {
                let line = trn!(
                    "In your library, {} song" | "In your library, {} songs" % ids.len(),
                    count(ids.len() as u64)
                );
                let list_id = made.id.clone();
                let undo = move |s: &mut State| take_back(s, id, list, &list_id);
                Some(about(s, line).done().act(s.tr("Undo"), undo))
            } else if let (Does::Looks { .. }, true, Some(Halt::Failed(e))) = (does, unseen, &halt)
            {
                s.tell(menus::failed(
                    s,
                    &name,
                    tr!("Couldn't check the playlist."),
                    e,
                ));
                None
            } else {
                let line = match &halt {
                    Some(Halt::Unkept) => {
                        s.tr("The import can't be saved on this PC, so the rest wasn't added.")
                    }
                    _ => match s.imports.job(id).map(|job| stand(s, job, list)) {
                        Some(Stand::Unseen) => s.tr("In your library, but not checked yet"),
                        now => {
                            let (n, of) = match now {
                                Some(Stand::Half(n, of)) => (n, of),
                                _ => (ids.len(), songs.len()),
                            };
                            let (n, of) = (count(n as u64), count(of as u64));
                            tr!("Only {} of {} songs are in it", n, of)
                        }
                    },
                };
                let message = about(s, line).failed();
                Some(match &halt {
                    Some(Halt::Failed(e)) if menus::signed_out(e) => menus::sign_in(s, message),
                    _ => message.act(s.tr("Open import"), move |s: &mut State| show(s, id, list)),
                })
            };
            // Until the last batch is checked the import page is the place to
            // see progress or resume it, even across a restart.
            let new = whole.then_some((name.as_str(), made.has));
            crate::playlists::imported(s, made.id, ids.into_iter(), new, told);
        }
    }
    save(s, id, Unkept::List(list));
    changed(s);
    next(s);
}

fn show(s: &mut State, id: u64, list: usize) {
    s.imports.at.insert(id, list);
    open_job(s, id, false);
}

/// The playlist goes again. The import has its songs still.
fn take_back(s: &mut State, id: u64, list: usize, made: &PlaylistId) {
    let wish = s.imports.job(id).and_then(|job| job.lists.get(list));
    let name = wish.map_or_else(String::new, |wish| wish.name.clone());
    let made = made.clone();
    crate::playlists::unimport(s, made.clone(), name, move |s: &mut State| {
        let wish = s
            .imports
            .job_mut(id)
            .and_then(|job| job.lists.get_mut(list));
        let whose = |w: &&mut Wish| {
            let writing = w.writing.as_ref().and_then(|w| w.made.as_ref());
            writing.is_some_and(|there| there.id == made)
        };
        if let Some(wish) = wish.filter(whose) {
            wish.unmade();
            save(s, id, Unkept::List(list));
            changed(s);
        }
    });
}
