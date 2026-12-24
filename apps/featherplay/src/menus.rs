//! Song and card actions retain the record and login that produced the row.
mod card;
pub(crate) mod opener;
mod popup;
mod song;
#[cfg(all(test, feature = "probe"))]
mod tests;

pub(crate) use card::{Gathered, Many, artist_radio, gather, many, open_card};
use popup::{Anchor, Shown};
pub(crate) use popup::{poll, view as popup};
use song::song;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Action, QueueAction, SharedTracks, UiEvent};
use featherplay_controller::link::{Link, share_link};
use featherplay_controller::place::Place;
use featherplay_core::model::{ArtistRef, LikeStatus, Track, TrackId};
use featherplay_core::queue::EntryId;
use featherplay_ytm::ApiError;
use rune::{El, FocusGroupAxis, Key, Tx, col, row};

use crate::queue::Edit;
use crate::ui::parts::pop::Entry as _;
use crate::ui::{Icon, body, hit, icon_button, muted, scroll, title};
use crate::{Page, State, album_actions, browse, playlists};

#[derive(Default)]
pub(crate) struct Menus {
    pub shortcuts: bool,
    pub album: Option<album_actions::Dialog>,
    pub rating_album: Option<album_actions::Job>,
    /// The menu that is open, and the last one, which may still be on its way
    /// out.
    open: Shown,
    last: Shown,
    pop: crate::ui::parts::pop::Pop,
    picker_return: Option<Box<PickerReturn>>,
    undo_block: Option<(ArtistRef, bool)>,
    saved: HashMap<TrackId, bool>,
    ratings: HashMap<TrackId, LikeStatus>,
    pending: HashMap<TrackId, PendingRating>,
    /// Those whose last answer never came. They can be rated either way.
    lost: HashSet<TrackId>,
    /// How the songs in Up next are rated, of those that are.
    queued: (SharedTracks, HashMap<TrackId, LikeStatus>),
    pub(crate) rated_track: Option<Box<Track>>,
}

// The controller serializes writes per login, identity and track. Menus
// resets on account changes, so only the count and last intent are needed.
struct PendingRating {
    writes: usize,
    latest: LikeStatus,
    /// What the last answer is said of in words.
    told: Option<album_actions::AlbumAction>,
}

/// How a song is rated, as far as that is known. Its heart, the menus, what is
/// dropped and what is picked all go by this.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rated {
    Settled(LikeStatus),
    /// On its way to this, which can still fail.
    Pending(LikeStatus),
    /// An answer was lost. This is how it was before, or what a page has said
    /// since. No song is left out because of it.
    Unknown(LikeStatus),
}

impl Rated {
    fn shown(self) -> LikeStatus {
        let (Self::Settled(like) | Self::Pending(like) | Self::Unknown(like)) = self;
        like
    }
}

impl Menus {
    fn shown(&self) -> &Shown {
        if self.open.song.is_some() || self.open.card.is_some() {
            &self.open
        } else {
            &self.last
        }
    }

    fn rated(&self, track: &Track, current: Option<&Track>) -> Rated {
        if let Some(pending) = self.pending.get(&track.id) {
            return Rated::Pending(pending.latest);
        }
        // Radio can omit ratings. Its default must not hide a rated row.
        let playing = || {
            let current = current.filter(|t| t.id == track.id)?;
            (current.like != LikeStatus::Indifferent).then_some(current.like)
        };
        let known = self.ratings.get(&track.id).copied().or_else(playing);
        let known = known.or_else(|| self.queued.1.get(&track.id).copied());
        let like = known.unwrap_or(track.like);
        if self.lost.contains(&track.id) {
            Rated::Unknown(like)
        } else {
            Rated::Settled(like)
        }
    }

    /// A page that was read again says how those are rated whose answer was lost.
    pub(crate) fn read_again(&mut self, tracks: &[Track], current: Option<&Track>) {
        if self.lost.is_empty() {
            return;
        }
        for track in tracks.iter().filter(|t| self.lost.contains(&t.id)) {
            self.ratings.insert(track.id.clone(), track.like);
        }
        self.project_rating(current);
    }

    fn queue(&mut self, upcoming: &SharedTracks) {
        if self.queued.0 != *upcoming {
            let rated = upcoming
                .iter()
                .filter(|t| t.like != LikeStatus::Indifferent);
            let mut all = HashMap::new();
            for track in rated {
                all.entry(track.id.clone()).or_insert(track.like);
            }
            self.queued = (upcoming.clone(), all);
        }
    }

    // Keep the controller snapshot intact for rollback and queue operations.
    // Only copy the current song while the displayed rating differs.
    fn project_rating(&mut self, current: Option<&Track>) {
        self.rated_track = current.and_then(|track| {
            let like = self.rated(track, current).shown();
            (like != track.like).then(|| {
                let mut shown = Box::new(track.clone());
                shown.like = like;
                shown
            })
        });
    }

    // Restored pages can go straight into the queue. Only confirmed
    // ratings belong in those tracks, even during an optimistic toggle.
    pub(crate) fn apply_confirmed_ratings(&self, tracks: &mut [Track]) {
        if self.ratings.is_empty() {
            return;
        }
        for track in tracks {
            if let Some(&rating) = self.ratings.get(&track.id) {
                track.like = rating;
            }
        }
    }
}

/// The song of a menu is this one of the coming songs, wherever that is by now.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Upcoming {
    id: EntryId,
    play_id: u64,
}

impl Upcoming {
    /// Its place among how many, as long as it is to come.
    fn position(self, s: &State) -> Option<(usize, usize)> {
        let rows = &s.player.as_ref()?.upcoming;
        let row = rows.row(self.id)?;
        (self.play_id == s.transport.catalog.play_id()).then_some((row, rows.len()))
    }
}

struct PickerReturn {
    track: Track,
    source: Arc<Source>,
    anchor: Option<Anchor>,
    upcoming: Option<Upcoming>,
}

fn back_to_song(s: &mut State, tx: &mut Tx) {
    let Some(previous) = s.menus.picker_return.take() else {
        return;
    };
    open(s, previous.track, previous.source);
    if song_open(s) {
        s.menus.open.anchor = previous.anchor;
        s.menus.open.upcoming = previous.upcoming;
        if tx.press_point().is_none() {
            s.menus.pop.by_key();
        }
        tx.focus("song-add", tx.focus_visible());
        tx.scroll_into_view_in("song-actions", "song-add");
    }
}

pub(crate) fn rating(s: &State, t: &Track) -> LikeStatus {
    rated(s, t).shown()
}

pub(crate) fn rated(s: &State, t: &Track) -> Rated {
    let current = s.player.as_ref().and_then(|p| p.current.as_ref());
    s.menus.rated(t, current)
}

pub(crate) fn confirmed_rating(s: &State, id: &TrackId) -> Option<LikeStatus> {
    s.menus.ratings.get(id).copied()
}

/// The answer that this song waits for is said in words, if it is on its way
/// to this.
pub(crate) fn join(
    s: &mut State,
    id: &TrackId,
    to: LikeStatus,
    action: album_actions::AlbumAction,
) -> bool {
    let pending = s.menus.pending.get_mut(id).filter(|p| p.latest == to);
    pending.map(|p| p.told = Some(action)).is_some()
}

fn refresh_rating(s: &mut State, id: &TrackId) {
    if let Some(track) = s.player.as_ref().and_then(|p| p.current.as_ref())
        && track.id == *id
    {
        s.menus.project_rating(Some(track));
    }
}

pub(crate) fn rate(s: &mut State, id: &TrackId, latest: LikeStatus, source: Arc<Source>) -> bool {
    if !account(s, &source, "Sign in to rate songs")
        || !s.send(Action::RateFrom(id.clone(), latest, source))
    {
        return false;
    }
    let writes = s.menus.pending.get(id).map_or(0, |p| p.writes) + 1;
    // Its own heart shows what becomes of it.
    let pending = PendingRating {
        writes,
        latest,
        told: None,
    };
    s.menus.pending.insert(id.clone(), pending);
    refresh_rating(s, id);
    true
}

pub(crate) fn confirm_rating(s: &mut State, id: &TrackId, status: LikeStatus) {
    s.menus.ratings.insert(id.clone(), status);
    s.menus.lost.remove(id);
    if let Some((track, _)) = &mut s.menus.open.song
        && track.id == *id
    {
        track.like = status;
    }
    refresh_rating(s, id);
}

// Play, Enqueue and Undo can receive the bar's optimistic copy. A rejected
// write must never make it back into the queue via one of those actions.
pub(crate) fn queue_rating(s: &State, track: &Track) -> LikeStatus {
    if let Some(status) = confirmed_rating(s, &track.id) {
        return status;
    }
    if let Some(current) = s.player.as_ref().and_then(|p| p.current.as_ref())
        && current.id == track.id
        && s.menus.pending.contains_key(&track.id)
    {
        return current.like;
    }
    track.like
}

pub(crate) fn open(s: &mut State, mut track: Track, source: Arc<Source>) {
    close(s);
    if !current(s, &source) {
        return;
    }
    track.like = queue_rating(s, &track);
    if let Some(&saved) = s.menus.saved.get(&track.id)
        && let Some(library) = &mut track.library
    {
        Arc::make_mut(library).saved = saved;
    }
    s.wheel.stop();
    s.menus.pop.restart(s.wheel.reduced.get());
    s.menus.open.song = Some((track, source));
}

pub(crate) fn anchor(s: &mut State, tx: &mut Tx) {
    let button = tx.focused().map(str::to_owned);
    anchor_to(s, tx, button.map(|key| (key.clone(), key)));
}

/// The button of the song menu that the picker was opened from.
pub(crate) fn picker_button(s: &State) -> Option<String> {
    match &s.menus.picker_return.as_ref()?.anchor {
        Some(Anchor::Button { key, .. }) => Some(key.clone()),
        _ => None,
    }
}

fn anchor_to(s: &mut State, tx: &mut Tx, button: Option<(String, String)>) {
    if popup_open(s) {
        s.menus.open.anchor = button.map(|(key, back)| Anchor::Button { key, back });
        again(s);
        // A modal normally takes the first live action. After clicking,
        // Down should select that action and Enter alone should do nothing.
        if tx.press_point().is_some() {
            tx.focus("actions-panel", false);
        } else {
            s.menus.pop.open(true, false);
        }
    }
}

pub(crate) fn anchor_at(s: &mut State, tx: &mut Tx, at: rune::PointerPress) {
    // Menu and Shift+F10 also dispatch to on_secondary_press. A real right
    // click can leave keyboard focus on an entirely different row.
    if tx.press_activation().is_none() && !tx.touch_tap() && tx.focus_visible() {
        anchor(s, tx);
    } else if popup_open(s) {
        s.menus.open.anchor = Some(Anchor::Point(at));
        again(s);
        tx.focus("actions-panel", false);
    }
}

/// The same menu at the same place, before it had gone, goes on from there.
fn again(s: &mut State) {
    let (open, last) = (&s.menus.open, &s.menus.last);
    let song = |shown: &Shown| shown.song.as_ref().map(|(track, _)| track.id.clone());
    let same = match (&open.card, &last.card) {
        (Some(card), Some(last)) => card.item == last.item,
        (None, None) => song(open).is_some() && song(open) == song(last),
        _ => false,
    };
    let there = match (&open.anchor, &last.anchor) {
        (Some(Anchor::Button { key, .. }), Some(Anchor::Button { key: last, .. })) => key == last,
        (Some(Anchor::Point(at)), Some(Anchor::Point(last))) => {
            (at.x - last.x).abs().max((at.y - last.y).abs()) < 4.
        }
        _ => false,
    };
    if same && there {
        s.menus.pop.resume(s.wheel.reduced.get());
    }
}

pub(crate) fn open_upcoming(s: &mut State, track: Track, source: Arc<Source>, id: EntryId) {
    open(s, track, source);
    s.menus.open.upcoming = Some(Upcoming {
        id,
        play_id: s.transport.catalog.play_id(),
    });
}

/// The menu of one of the coming songs is open.
pub(crate) fn of_upcoming(s: &State) -> bool {
    s.menus.open.upcoming.is_some() || s.menus.picker_return.is_some()
}

pub(crate) fn song_open(s: &State) -> bool {
    s.menus.open.song.is_some() && !playlists::dialog_open(s) && s.menus.undo_block.is_none()
}

pub(crate) fn popup_open(s: &State) -> bool {
    song_open(s) || s.menus.open.card.is_some()
}

pub(crate) fn visible(s: &State) -> bool {
    s.menus.shortcuts
        || s.menus.album.is_some()
        || s.menus.open.song.is_some()
        || s.menus.open.card.is_some()
        || s.menus.undo_block.is_some()
        || playlists::dialog_open(s)
}

pub(crate) fn close(s: &mut State) -> bool {
    s.menus.picker_return = None;
    let list = playlists::close(s);
    let menu = leave(s);
    let album = s.menus.album.take();
    let undo = s.menus.undo_block.take();
    std::mem::take(&mut s.menus.shortcuts)
        || list
        || menu.is_some()
        || album.is_some()
        || undo.is_some()
}

pub(crate) fn event(s: &mut State, ev: &UiEvent) {
    match ev {
        UiEvent::Player(player) => {
            s.menus.queue(&player.upcoming);
            s.menus.project_rating(player.current.as_ref());
        }
        UiEvent::Together(_) => card::dismiss_if_empty(s),
        UiEvent::AlbumRating {
            id,
            result,
            finished,
        } => {
            if s.menus.rating_album.is_some() {
                match result {
                    Ok(status) => confirm_rating(s, id, *status),
                    Err(ApiError::Network(_) | ApiError::Parse(_)) => {
                        s.menus.lost.insert(id.clone());
                    }
                    Err(_) => {}
                }
            }
            album_actions::progress(s, result.as_ref().err(), *finished);
        }
        UiEvent::RatingResult(id, status) => {
            let mut told = None;
            if let Some(pending) = s.menus.pending.get_mut(id) {
                pending.writes -= 1;
                if pending.writes == 0 {
                    told = pending.told;
                    s.menus.pending.remove(id);
                }
            }
            if let Some(status) = status {
                confirm_rating(s, id, *status);
            } else {
                s.menus.lost.insert(id.clone());
                refresh_rating(s, id);
            }
            if let Some(action) = told {
                album_actions::answered(s, action, status.is_some());
            }
        }
        UiEvent::Account { .. }
        | UiEvent::AskIdentity
        | UiEvent::Identity(_)
        | UiEvent::Unreachable => {
            s.menus = Menus::default();
        }
        _ => {}
    }
}

pub(crate) fn current(s: &State, source: &Source) -> bool {
    (!cfg!(feature = "probe") || matches!(source, Source::Fixtures(_)))
        && s.transport.catalog.accepts_write(source)
}

pub(crate) fn account(s: &mut State, source: &Source, reason: &'static str) -> bool {
    if matches!(source, Source::Unreachable) {
        s.notice(s.tr("Can't reach the music service. Check the connection, then try again."));
        return false;
    }
    if !s.signed_in || !source.signed_in() {
        s.notice(s.tr(reason));
        s.navigate(Page::Account);
        return false;
    }
    current(s, source)
}

// Both checks matter. The service must see the original identity even when a
// switch happens after dispatch, and a late reply must leave the new UI alone.
pub(crate) fn request<
    T: Send + 'static,
    F: Future<Output = Result<T, ApiError>> + Send + 'static,
>(
    s: &State,
    source: Arc<Source>,
    work: impl FnOnce(Arc<Source>) -> F + Send + 'static,
    done: impl FnOnce(&mut State, Result<T, ApiError>) + Send + 'static,
) {
    if !current(s, &source) {
        return;
    }
    let post = s.post();
    let catalog = s.transport.catalog.clone();
    s.transport.runtime.spawn(async move {
        if catalog.accepts_write(&source) {
            let result = work(source.clone()).await;
            post.send(move |s: &mut State| {
                if current(s, &source) {
                    done(s, result);
                }
            });
        }
    });
}

pub(crate) fn failure(s: &mut State, what: &'static str, e: &ApiError) {
    let advice = match e {
        ApiError::AuthExpired | ApiError::SignInRequired => "{} Sign in again, then try once more.",
        ApiError::Network(_) => "{} Check the connection, then try again.",
        ApiError::NotFound | ApiError::Parse(_) => "{} The music service said no.",
    };
    s.notice(s.tr(advice).replace("{}", &s.tr(what)));
}

pub(crate) fn choice(s: &State, key: &str, label: &str) -> El {
    hit(&s.theme, key, label).h(36.).px(10.).w_full().child(
        body(&s.theme, label)
            .min_w(0.)
            .grow(1.)
            .help_when_truncated(label),
    )
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn shortened_menu_choice_keeps_the_artist_name() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

    const LABEL: &str = "Go to artist · A collaboration with a very long artist name";
    let _scope = HeadlessScopeGuard::enter();
    let state = crate::probe::start("still-queue", true).unwrap();
    let mut rt = Runtime::new(
        state,
        |s, _| col().w_full().child(choice(s, "artist", LABEL)),
        (220., 48.),
        Env::new(true, 1.5),
    );
    rt.frame(0.);
    let elements = rt.elements();
    let label = elements
        .iter()
        .find(|e| e.text.as_deref() == Some(LABEL))
        .unwrap();
    assert!(label.text_cut);
    assert_eq!(label.help.as_deref(), Some(LABEL));
    assert!(rt.find_by_role("button", LABEL).is_ok());
}

pub(crate) fn copy(s: &State, link: Link) -> El {
    choice(s, "menu-copy", &s.tr("Copy link")).on_entry(move |s: &mut State, tx: &mut Tx| {
        copy_link(s, tx, &link);
    })
}

fn copy_link(s: &mut State, tx: &mut Tx, link: &Link) {
    close(s);
    if !cfg!(feature = "probe") {
        tx.copy_then(share_link(link), |s: &mut State, result, _| {
            s.notice(s.tr(if result.is_ok() {
                "Link copied"
            } else {
                "Couldn't copy the link."
            }));
        });
    }
}

pub(crate) fn menu_step(event: &rune::KeyEvent, at: Option<usize>, count: usize) -> Option<usize> {
    use rune::Mods;
    if count == 0 {
        return None;
    }
    Some(match (&event.key, event.mods) {
        (Key::Tab, Mods::SHIFT) | (Key::Up, Mods::NONE) => {
            at.filter(|&i| i > 0).unwrap_or(count) - 1
        }
        (Key::Down | Key::Tab, Mods::NONE) => at.map_or(0, |i| (i + 1) % count),
        (Key::Home, Mods::NONE) => 0,
        (Key::End, Mods::NONE) => count - 1,
        _ => return None,
    })
}

pub(crate) fn frame(s: &State, width: f32, heading: &str, height: f32, contents: El) -> El {
    let t = &s.theme;
    let from_song =
        contents.key_ref() == Some("playlist-destinations") && s.menus.picker_return.is_some();
    let mut dismiss = icon_button(t, "actions-dismiss", &s.tr("Close"), Icon::Close, false)
        .on_press(|s: &mut State| {
            close(s);
        });
    let contents = match contents.key_ref() {
        Some("album-actions" | "playlist-actions") => {
            // Rune starts on the first enabled action and skips disabled
            // rating or pin commands as the active account changes.
            dismiss = dismiss.tab_index(-1);
            contents
                .focus_group()
                .focus_group_axis(FocusGroupAxis::Vertical)
                .focus_group_wrap(true)
        }
        _ => contents,
    };
    let mut panel = col()
        .key("actions-panel")
        .role("dialog")
        .label(heading)
        .w(width.min(376.))
        .h(height)
        .shrink()
        .min_h(0.)
        .px(14.)
        .py(14.)
        .gap(10.)
        .radius(16.)
        .fill(t.menu().unwrap_or(t.panel))
        .border(1., t.border)
        .child(
            row()
                .center_y()
                .gap(8.)
                .children(from_song.then(|| {
                    icon_button(t, "picker-back", &s.tr("Back"), Icon::Back, false)
                        .on_press(back_to_song)
                }))
                .child(title(t, heading, 18.).grow(1.).min_w(0.).help(heading))
                .child(dismiss),
        )
        .child(contents);
    if from_song {
        panel = panel
            .on_key_preview(|s: &mut State, event, tx| {
                if event.key == Key::Escape {
                    back_to_song(s, tx);
                    true
                } else {
                    playlists::step_picker(s, event, tx)
                }
            })
            .on_unmount(|s: &mut State, _| {
                if !playlists::dialog_open(s) {
                    s.menus.picker_return = None;
                }
            });
    }
    crate::frosted::Surface::Dialog.apply(s, panel)
}

/// The keys of the window that work now, what each does, and whether that is
/// about what plays.
pub(crate) fn shortcuts(s: &State) -> impl Iterator<Item = (String, String, bool)> {
    [
        ("Ctrl+K", /* tr */ "Search", false),
        ("Ctrl+F", /* tr */ "Find", false),
        ("Ctrl+B", /* tr */ "Toggle sidebar", false),
        ("Ctrl+M", /* tr */ "Mini player", true),
        ("Space", /* tr */ "Play or pause", true),
        ("← / →", /* tr */ "Seek 5 seconds", true),
        ("Ctrl+← / →", /* tr */ "Previous or next song", true),
        ("↑ / ↓", /* tr */ "Volume", true),
        ("Ctrl+S", /* tr */ "Shuffle", true),
        ("Ctrl+R", /* tr */ "Repeat", true),
        ("Ctrl+L", /* tr */ "Lyrics", true),
        ("U", /* tr */ "Up next", true),
        ("F", /* tr */ "Now playing", true),
        ("W", /* tr */ "Words alone", true),
        ("T", /* tr */ "Translate", true),
        ("Ctrl+Shift+L", /* tr */ "Desktop lyrics", true),
        ("Ctrl+= / - / 0", /* tr */ "Lyrics text size", true),
        ("Ctrl+Shift+= / -", /* tr */ "Zoom in or out", false),
        ("Ctrl+Shift+0", /* tr */ "Reset zoom to 100%", false),
        (
            "Ctrl+A",
            /* tr */ "Select all songs in a playlist",
            false,
        ),
        ("Ctrl+Z", /* tr */ "Undo", false),
        (
            "Alt+↑ / ↓",
            /* tr */ "Move selected songs up or down",
            false,
        ),
        (
            "Alt+Home / End",
            /* tr */ "Move selection to top or bottom",
            false,
        ),
        (
            "Alt+1 … 0 / -",
            /* tr */ "Open a section of Settings",
            false,
        ),
        ("Alt+←", /* tr */ "Back", false),
        ("Alt+→", /* tr */ "Forward", false),
        (
            /* tr */ "Esc",
            /* tr */ "Clear selection, close or go back",
            false,
        ),
        #[cfg(target_os = "linux")]
        ("Ctrl+Q", /* tr */ "Quit", false),
        ("Ctrl+/", /* tr */ "Keyboard shortcuts", false),
    ]
    .into_iter()
    .filter(|(keys, ..)| match *keys {
        "Ctrl+L" | "W" | "T" | "Ctrl+= / - / 0" => s.settings.lyrics,
        "Ctrl+Shift+L" => crate::lyrics::desktop_offered(s),
        _ => true,
    })
    .map(|(keys, does, playing)| (s.tr(keys), s.tr(does), playing))
}

pub(crate) fn panel(s: &State, width: f32) -> Option<El> {
    if s.menus.shortcuts {
        let t = &s.theme;
        let mut list = scroll("shortcut-list").gap(5.);
        for (binding, action, _) in shortcuts(s) {
            list = list.child(
                row()
                    .w_full()
                    .h(28.)
                    .gap(8.)
                    .center_y()
                    .child(
                        body(t, &action)
                            .min_w(0.)
                            .grow(1.)
                            .help_when_truncated(action),
                    )
                    .child(muted(t, &binding).shrink_by(0.)),
            );
        }
        return Some(frame(s, width, &s.tr("Keyboard shortcuts"), 520., list));
    }
    if let Some((artist, blocked)) = &s.menus.undo_block {
        let msg = if *blocked {
            "Blocked {}. Their songs are skipped."
        } else {
            "Unblocked {}."
        };
        let undo = choice(s, "menu-undo-block", &s.tr("Undo")).on_press(|s: &mut State| {
            if let Some((artist, blocked)) = s.menus.undo_block.take() {
                s.send(Action::BlockArtist(artist, !blocked));
            }
        });
        return Some(frame(
            s,
            width,
            &s.tr(msg).replace("{}", &artist.name),
            112.,
            undo,
        ));
    }
    album_actions::panel(s, width).or_else(|| playlists::panel(s, width))
}

#[derive(Clone, Copy)]
enum Pick {
    Play,
    Next,
    Upcoming(Edit),
    Queue,
    Radio,
    Rate(LikeStatus),
    Add,
    Save,
    Artist(usize),
    Album,
    Block(bool),
    Speakers,
    Room,
    Search,
    Copy,
}

fn block_artist(s: &mut State, artist: ArtistRef, on: bool) {
    if s.filters.blocks(&artist) != on && s.send(Action::BlockArtist(artist.clone(), on)) {
        s.menus.undo_block = Some((artist, on));
    }
}

/// Close the menu of a song or a card, which stays to be seen as it goes.
fn leave(s: &mut State) -> Option<Shown> {
    let open = std::mem::take(&mut s.menus.open);
    if open.song.is_none() && open.card.is_none() {
        return None;
    }
    // A closing menu must not own the next wheel gesture.
    s.wheel.stop();
    s.menus.last = open.clone();
    Some(open)
}

fn apply(s: &mut State, tx: &mut Tx, pick: Pick) {
    let Some(Shown {
        song: Some((t, origin)),
        anchor,
        upcoming,
        ..
    }) = leave(s)
    else {
        return;
    };
    if !current(s, &origin) {
        return;
    }
    if s.following() && matches!(pick, Pick::Play | Pick::Next | Pick::Queue | Pick::Radio) {
        crate::rooms::blocked_pick(s);
        return;
    }
    match pick {
        Pick::Copy => copy_link(s, tx, &Link::Track(t.id)),
        Pick::Upcoming(edit) => {
            if upcoming.is_some_and(|row| row.position(s).is_some()) {
                edit.apply(s, &origin);
            }
        }
        Pick::Play => {
            s.play_tracks(vec![t], 0, origin);
        }
        Pick::Next => {
            s.edit_queue(QueueAction::PlayNext(t), origin);
        }
        Pick::Queue => {
            s.edit_queue(QueueAction::Enqueue(vec![t]), origin);
        }
        Pick::Radio => {
            s.play_radio(&t, origin);
        }
        Pick::Rate(status) => {
            s.rate(&t, status, origin);
        }
        Pick::Add => {
            playlists::add(s, origin.clone(), vec![t.id.clone()]);
            if playlists::dialog_open(s) {
                s.menus.picker_return = Some(Box::new(PickerReturn {
                    track: t,
                    source: origin,
                    anchor,
                    upcoming,
                }));
                tx.focus("picker-back", tx.focus_visible());
            }
        }
        Pick::Save => {
            if let Some(toggle) = t.library
                && account(s, &origin, "Sign in to save songs to your library")
            {
                let saved = !toggle.saved;
                request(
                    s,
                    origin,
                    move |src| async move { src.song_library(toggle.token()).await },
                    move |s, result| match result {
                        Ok(()) => {
                            s.menus.saved.insert(t.id.clone(), saved);
                            if let Some((open, _)) = &mut s.menus.open.song
                                && open.id == t.id
                                && let Some(toggle) = &mut open.library
                            {
                                Arc::make_mut(toggle).saved = saved;
                            }
                            let msg = if saved {
                                "Saved {} to your library"
                            } else {
                                "Removed {} from your library"
                            };
                            s.notice(s.tr(msg).replace("{}", &t.title));
                            if s.library() == Page::Library {
                                browse::refresh(s);
                            }
                        }
                        Err(e) => failure(s, /* tr */ "Couldn't update your library.", &e),
                    },
                );
            }
        }
        Pick::Artist(i) => {
            if let Some(id) = t.artists.get(i).and_then(|artist| artist.id.clone()) {
                browse::open_place(s, Place::Artist(id));
            }
        }
        Pick::Album => {
            if let Some(album) = t.album {
                browse::open_place(s, Place::Album(album.id));
            }
        }
        Pick::Block(on) => {
            if let Some(artist) = t.artists.into_iter().next() {
                block_artist(s, artist, on);
            }
        }
        Pick::Speakers => crate::controls::play_on(s),
        Pick::Room => s.navigate(Page::Room),
        Pick::Search => {
            let artist = t.artists.first().map_or("", |a| &a.name);
            browse::search(s, format!("{} {}", artist, t.title));
        }
    }
}
