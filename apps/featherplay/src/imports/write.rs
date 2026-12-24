//! Makes the playlist of an import, asks how before that, and says what came of it. How far
//! it is stands on the disk before each write, so that nothing is made twice.
use featherplay_controller::playlist_write::{
    self as write, Account, Halt, Made, New, Unmade, fitting_name,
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

/// The one that is being written.
pub(super) struct Writes {
    pub job: u64,
    list: usize,
    number: u64,
    pub done: usize,
    pub of: usize,
    /// All songs are sent, and it is counted what came.
    pub checks: bool,
}

impl Writes {
    #[cfg(feature = "probe")]
    pub(super) fn shown(job: u64, done: usize, of: usize, checks: bool) -> Self {
        Self {
            job,
            list: 0,
            number: 0,
            done,
            of,
            checks,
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

impl Making {
    /// The songs it begins with.
    pub(crate) fn starts(&self) -> usize {
        self.ready + if self.best { self.check } else { 0 }
    }

    pub(crate) fn high(&self) -> f32 {
        let part = |there: bool, high| if there { high } else { 0. };
        part(self.check > 0, BEST)
            + part(self.others > 0, SAME)
            + part(self.missing + self.waits > 0, NOTE)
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
                "Add the {n} unchecked one too" | "Add the {n} unchecked ones too" % self.check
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
        let away = self.missing + self.waits;
        let note = (away > 0).then(|| {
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
        });
        col().w(wide).children(best).children(same).children(note)
    }
}

/// Asks for a name, over the page.
pub(super) fn ask(s: &mut State, tx: &mut Tx) {
    if s.imports.writes.is_some() {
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
        missing: counts.missing,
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
    let whose = account(s);
    let Some(job) = s.imports.job_mut(of.job) else {
        return;
    };
    if of.same {
        for (at, other) in job.lists.iter_mut().enumerate() {
            if at != of.list && other.writing.is_none() {
                other.follows = Some((privacy, of.best));
            }
        }
    }
    let wish = &mut job.lists[of.list];
    if of.best {
        wish.take_first();
    }
    if wish.counts().ready == 0 {
        return;
    }
    wish.begin(name, privacy, whose);
    changed(s);
    start(s, of.job, of.list);
}

/// The next playlist that was to make itself, once its songs are found.
pub(super) fn follow(s: &mut State) {
    if s.imports.writes.is_some() || !s.signed_in {
        return;
    }
    let whose = account(s);
    for job in &mut s.imports.jobs {
        for (list, wish) in job.lists.iter_mut().enumerate() {
            if wish.writing.is_some() || wish.counts().waits > 0 {
                continue;
            }
            let Some((privacy, best)) = wish.follows.take() else {
                continue;
            };
            if best {
                wish.take_first();
            }
            if wish.counts().ready > 0 {
                let name = fitting_name(&wish.name);
                wish.begin(name, privacy, whose);
                let id = job.id;
                changed(s);
                start(s, id, list);
                return;
            }
        }
    }
}

/// The songs that were found since the playlist was made.
pub(super) fn add_new(s: &mut State) {
    let shown = s.imports.shown().map(|(job, list)| (job.id, list));
    if let Some((id, list)) = shown
        && s.imports.writes.is_none()
        && s.imports.wish_mut().is_some_and(Wish::add_new)
    {
        start(s, id, list);
    }
}

pub(super) fn go_on(s: &mut State) {
    let shown = s.imports.shown().map(|(job, list)| (job.id, list));
    if let Some((id, list)) = shown {
        rest(s, id, list);
    }
}

fn rest(s: &mut State, id: u64, list: usize) {
    if s.imports.writes.is_some() {
        s.mention(s.tr("Wait until the last playlist is made"));
        return;
    }
    let wish = s
        .imports
        .job_mut(id)
        .and_then(|job| job.lists.get_mut(list));
    let made = wish.and_then(|wish| wish.writing.as_mut()?.made.as_mut());
    if let Some(made) = made {
        made.again();
        start(s, id, list);
    }
}

/// A person looked, and there is no such playlist.
pub(super) fn not_there(s: &mut State) {
    let id = s.imports.shown().map(|(job, _)| job.id);
    if let Some(wish) = s.imports.wish_mut() {
        wish.unmade();
        changed(s);
    }
    if let Some(id) = id {
        save(s, id);
    }
}

pub(super) fn open_made(s: &mut State) {
    let whose = account(s);
    let id = s.imports.wish().and_then(|wish| wish.playlist(&whose));
    if let Some(id) = id.cloned() {
        crate::browse::open_place(s, featherplay_controller::place::Place::Playlist(id));
    }
}

/// Another account. What came so far is kept with the one it was made for.
pub(super) fn cut_off(s: &mut State) {
    if s.imports.writes.take().is_some() {
        s.worked();
    }
}

/// The account, with every step on the disk before it is taken.
struct Kept {
    service: Service,
    post: crate::state::Post,
    number: u64,
}

impl Account for Kept {
    fn may(&self) -> bool {
        self.service.may()
    }
    async fn named(&self, name: &str) -> Result<Option<Vec<PlaylistId>>, ApiError> {
        self.service.named(name).await
    }
    async fn create(&self, new: &New, songs: &[TrackId]) -> Result<PlaylistId, ApiError> {
        self.service.create(new, songs).await
    }
    async fn append(&self, list: &PlaylistId, songs: &[TrackId]) -> Result<usize, ApiError> {
        self.service.append(list, songs).await
    }
    async fn count(&self, list: &PlaylistId) -> Result<usize, ApiError> {
        self.service.count(list).await
    }
    async fn keep(&self, made: &Made) {
        let (tell, kept) = oneshot::channel();
        let (number, made) = (self.number, made.clone());
        self.post.send(move |s: &mut State| {
            if let Some((id, wish)) = written(s, number) {
                wish.came(made);
                save_then(s, id, move || _ = tell.send(()));
            }
        });
        // Nobody answers once another account is there, and then `may` says no.
        let _ = kept.await;
    }
    async fn pause(&self, time: Duration) {
        self.service.pause(time).await;
    }
}

fn written(s: &mut State, number: u64) -> Option<(u64, &mut Wish)> {
    let writes = s.imports.writes.as_ref().filter(|w| w.number == number)?;
    let (id, list) = (writes.job, writes.list);
    Some((id, s.imports.job_mut(id)?.lists.get_mut(list)?))
}

type End = Result<(Made, Result<Option<usize>, Halt>), Unmade>;

/// Writes what isn't in the playlist yet, and makes that first if there is none.
fn start(s: &mut State, id: u64, list: usize) {
    let source = s.source();
    let writing = s
        .imports
        .job(id)
        .and_then(|job| job.lists[list].writing.clone());
    let Some(writing) = writing else { return };
    if !menus::account(s, &source, "Sign in to add songs to your playlists") {
        if writing.made.is_none()
            && let Some(job) = s.imports.job_mut(id)
        {
            job.lists[list].unmade();
        }
        return;
    }
    let number = s.imports.next_number();
    s.imports.writes = Some(Writes {
        job: id,
        list,
        number,
        done: writing.made.as_ref().map_or(0, |made| made.sent),
        of: writing.new.songs.len(),
        checks: false,
    });
    let (tell, kept) = oneshot::channel();
    save_then(s, id, move || _ = tell.send(()));
    changed(s);
    let account = Kept {
        service: Service::new(s, &source),
        post: s.post(),
        number,
    };
    let post = s.post();
    let work = move |_| async move {
        // That it was asked for stands on the disk before anybody is asked.
        let _ = kept.await;
        let say = |done: usize, checks: bool| {
            post.send(move |s: &mut State| {
                let writes = s.imports.writes.as_mut().filter(|w| w.number == number);
                if let Some(writes) = writes {
                    (writes.done, writes.checks) = (done, checks);
                    changed(s);
                }
            });
        };
        let mut made = match writing.made {
            Some(made) => made,
            None => match write::create(&account, &writing.new).await {
                Ok(made) => made,
                Err(unmade) => return Ok(Err(unmade)),
            },
        };
        account.keep(&made).await;
        say(made.sent, false);
        let songs = &writing.new.songs;
        let rest = write::write_rest(&account, &mut made, songs, |n| say(n, false)).await;
        let end = match rest {
            Ok(()) => {
                say(made.sent, true);
                Ok(write::count(&account, &made).await)
            }
            Err(Halt::Unclear) => {
                say(made.sent, true);
                let there = write::count(&account, &made).await;
                // What is missing in it can't be told, so nothing more is added.
                made.sent = songs.len();
                Ok(there)
            }
            Err(halt) => Err(halt),
        };
        Ok(Ok((made, end)))
    };
    menus::request(s, source, work, move |s, end: Result<End, ApiError>| {
        if let Ok(end) = end {
            ended(s, number, end);
        }
    });
}

fn ended(s: &mut State, number: u64, end: End) {
    let Some(writes) = s.imports.writes.take_if(|w| w.number == number) else {
        return;
    };
    let (id, list) = (writes.job, writes.list);
    let here = s.library() == Page::Import
        && !s.page.is_stage()
        && s.imports
            .shown()
            .is_some_and(|(job, at)| (job.id, at) == (id, list));
    let Some(job) = s.imports.job_mut(id) else {
        return;
    };
    let wish = &mut job.lists[list];
    let name = wish.name.clone();
    let songs: Vec<_> = wish.songs.iter().filter_map(Item::track).cloned().collect();
    let about = |s: &State, line: String| Message::of(name.as_str(), line).songs(s, &songs);
    match end {
        Err(Unmade::Failed(e)) => {
            wish.unmade();
            menus::failure(s, "Couldn't create the playlist.", &e);
        }
        Err(Unmade::Unsure) => {
            // The page says it at length.
            if !here {
                let line = s.tr("No answer came. Look in your library.");
                let message = about(s, line).failed();
                s.tell(message.act(s.tr("Open import"), move |s: &mut State| show(s, id, list)));
            }
        }
        Ok((_, Err(Halt::Failed(ApiError::NotFound)))) => {
            wish.unmade();
            let line = s.tr("This playlist isn't in your library any more");
            let message = about(s, line).failed();
            s.tell(message);
        }
        Ok((made, end)) => {
            wish.came(made.clone());
            if let (Some(writing), Ok(there)) = (&mut wish.writing, &end) {
                writing.counted = *there;
            }
            let writing = wish.writing.as_ref();
            let ids = writing.map_or_else(Vec::new, |w| w.new.songs.clone());
            let all = ids.len();
            let part = |n: usize| words::part(n, all);
            let told = match &end {
                Ok(there) => {
                    let line = match there {
                        Some(n) if *n < all => tr!("In your library, {} songs", part(*n)),
                        _ => trn!(
                            "In your library, {} song" | "In your library, {} songs" % all,
                            count(all as u64)
                        ),
                    };
                    let list_id = made.id.clone();
                    let undo = move |s: &mut State| take_back(s, id, list, &list_id);
                    about(s, line).done().act(s.tr("Undo"), undo)
                }
                Err(e) => {
                    let line = tr!("Only {} songs are in it", part(made.sent));
                    let message = about(s, line).failed();
                    match e {
                        Halt::Failed(e) if menus::signed_out(e) => menus::sign_in(s, message),
                        _ => message
                            .act(s.tr("Add the rest"), move |s: &mut State| rest(s, id, list)),
                    }
                }
            };
            let ids = ids.into_iter().take(made.sent);
            crate::playlists::imported(s, made.id, ids, told);
        }
    }
    save(s, id);
    changed(s);
    follow(s);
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
            save(s, id);
            changed(s);
        }
    });
}
