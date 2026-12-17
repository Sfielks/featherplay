//! Find, sort and pick several on a playlist's page (`PlaylistData.tools`), and remove on one
//! of the account's own (`PlaylistData.editable`): someone else's bar offers Play next, Add to
//! queue and Add to playlist instead. The page keeps the whole playlist as loaded (`Whole`); its rows
//! (`TrackList`) show those Find keeps, in the sort's order (`visible_order`), and only that
//! view's own order, whole, lets rows move (`shows_own_order`).
//!
//! Remove takes the picked rows out at once and holds the write while the Undo toast shows
//! (`PlaylistAction::Remove`, with this page's id for it; a hover holds the toast, and the
//! controller's cap, 30 s, is the backstop); Undo, or a write that fails, puts them back
//! where they were (`Removed::put_back`), or reads the playlist again when it can't. The
//! toast going, or leaving the page (`left`), sends a held removal at once.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use featherplay_controller::playlist_edit::{Removed, remove_rows};
use featherplay_controller::playlist_tools::{
    PlaylistSort, SortDirection, repick, shows_own_order, visible_order,
};
use featherplay_controller::stats::Now;
use featherplay_core::model::{PlaylistId, Track, TrackId};
use featherplay_core::text::{folded, found};
use featherplay_core::{tr, trn};
use featherplay_ytm::EntryId;
use featherplay_ytm::PlaylistPrivacy;
use featherplay_ytm::convert::bare_playlist_id;
use slint::{ComponentHandle, Model, ModelExt, ModelRc, SharedString, Timer, TimerMode, VecModel};

use super::{OPENED, reorder, with_list};
use crate::app::Ctx;
use crate::controller::{Action, PlaylistAction, PlaylistEvent, QueueAction};
use crate::pages::ahead;
use crate::pages::content::TrackList;
use crate::router::Page;
use crate::ui::{
    ChoiceMenu, LitRow, LitText, PlaylistData, PlaylistDialog, PlaylistMenu, TrackRow,
};

/// The playlist shown, whole, as loaded: what Find and the sort show a view of.
#[derive(Default)]
struct Whole {
    tracks: Vec<Rc<Track>>,
    entries: Vec<Option<EntryId>>,
    /// When each was added (`None` where the service didn't say), as long as `tracks`.
    added: Vec<Option<u64>>,
    /// The rows shown, as places in `tracks`.
    order: Vec<usize>,
}

/// A removal sent and not yet finished: how to put its rows back.
struct Held {
    id: u64,
    playlist: PlaylistId,
    /// The `open` it was made on (`OPENED`): only that list is put back.
    opened: u64,
    removed: Removed<Rc<Track>>,
}

thread_local! {
    static WHOLE: RefCell<Whole> = RefCell::default();
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(Vec::new()) };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
    static GLIDE: Timer = Timer::default();
    /// Find's view is to be worked out before the next frame (`find_soon`).
    static FIND_DUE: Cell<bool> = const { Cell::new(false) };
    static FIND_RUNS: Cell<u64> = const { Cell::new(0) };
    static LIT_MADE: Cell<u64> = const { Cell::new(0) };
}

/// Once at startup: connect Find, the sort and the selection bar.
pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<PlaylistData>();
    let c = ctx.clone();
    data.on_find_changed(move || find_soon(&c));
    let c = ctx.clone();
    ui.global::<ChoiceMenu>().on_playlist_sort_picked(move |i| {
        if let Some(ui) = c.window() {
            ui.global::<PlaylistData>().set_sort(i);
            reshow(&c);
        }
    });
    let c = ctx.clone();
    data.on_remove_picked(move || remove_picked(&c));
    let c = ctx.clone();
    data.on_play_next_picked(move || play_next_picked(&c, false));
    let c = ctx.clone();
    data.on_queue_picked(move || play_next_picked(&c, true));
    let menu = ui.global::<PlaylistMenu>();
    let c = ctx.clone();
    menu.on_ask_save_queue(move || ask_save_queue(&c));
    let c = ctx.clone();
    menu.on_save_queue(move |name, privacy| save_queue(&c, &name, privacy));
}

/// The page shown has the playlist tools: its rows can be picked.
pub fn on(ctx: &Ctx) -> bool {
    ctx.window()
        .is_some_and(|ui| ui.global::<PlaylistData>().get_tools())
}

/// A playlist page opens: Find is empty, the sort is the playlist's own order, no tools until
/// its first page is in.
pub fn opened(data: &PlaylistData) {
    WHOLE.with_borrow_mut(|w| *w = Whole::default());
    GLIDE.with(Timer::stop);
    data.set_tools(false);
    data.set_find("".into());
    data.set_found("".into());
    data.set_sort(0);
    data.set_own_order(true);
    data.set_lit(ModelRc::default());
    data.set_dates(ModelRc::default());
    data.set_moved(ModelRc::default());
    data.set_gliding(false);
}

/// The first page is in: `l` shows all of it, and it's the whole playlist so far.
pub fn shown(ctx: &Ctx, l: &mut TrackList, added: Vec<Option<u64>>, tools: bool) {
    let n = l.rows.len();
    let mut added = added;
    added.resize(n, None);
    l.added = added.clone();
    // A list read without entries (the recorded fixtures' other lists) has none to a row: Find's
    // view takes one for each.
    l.entries.resize(n, None);
    WHOLE.with_borrow_mut(|w| {
        *w = Whole {
            tracks: l.tracks().clone(),
            entries: l.entries.clone(),
            added,
            order: (0..n).collect(),
        }
    });
    if let Some(ui) = ctx.window() {
        let data = ui.global::<PlaylistData>();
        data.set_tools(tools);
        set_sorts(&data);
    }
}

/// A later page is in: it joins the whole playlist, and the rows when they show it as it is,
/// or the view is worked out again.
pub fn appended(
    ctx: &Rc<Ctx>,
    l: &mut TrackList,
    more: Vec<Track>,
    entries: Vec<Option<EntryId>>,
    added: Vec<Option<u64>>,
) {
    let n = more.len();
    let mut added = added;
    added.resize(n, None);
    let mut entries = entries;
    entries.resize(n, None);
    let own = own_order(ctx);
    let shared = if own {
        let from = l.rows.len();
        l.append(more);
        l.entries.extend(entries.iter().cloned());
        l.added.extend(added.iter().copied());
        l.tracks()[from..].to_vec()
    } else {
        crate::song_menu::share(more)
    };
    WHOLE.with_borrow_mut(|w| {
        let from = w.tracks.len();
        w.tracks.extend(shared);
        w.entries.extend(entries);
        w.added.extend(added);
        if own {
            w.order.extend(from..from + n);
        }
    });
    if let Some(ui) = ctx.window() {
        set_sorts(&ui.global::<PlaylistData>());
    }
    if !own {
        show_view(ctx, l);
    }
}

/// `f` with the whole playlist's songs (the header's count and length).
pub fn with_whole<T>(f: impl FnOnce(&[Rc<Track>]) -> T) -> T {
    WHOLE.with_borrow(|w| f(&w.tracks))
}

/// A copy of the whole playlist: its songs, their entries and dates (kept for Back).
pub fn whole() -> (Vec<Track>, Vec<Option<EntryId>>, Vec<Option<u64>>) {
    WHOLE.with_borrow(|w| {
        let tracks = w.tracks.iter().map(|t| Track::clone(t)).collect();
        (tracks, w.entries.clone(), w.added.clone())
    })
}

/// Rows moved in the playlist's own order (`reorder::move_rows`): the whole playlist is the
/// rows as they are now.
pub fn synced(l: &TrackList) {
    WHOLE.with_borrow_mut(|w| {
        w.tracks = l.tracks().clone();
        w.entries = l.entries.clone();
        w.added = l.added.clone();
        w.order = (0..w.tracks.len()).collect();
    });
}

/// The rows show the playlist's own order, whole (no Find, Custom order): rows can move.
pub fn own_order(ctx: &Ctx) -> bool {
    ctx.window().is_none_or(|ui| {
        let data = ui.global::<PlaylistData>();
        shows_own_order(
            &data.get_find(),
            sort_of(data.get_sort()),
            SortDirection::Ascending,
        )
    })
}

/// The sort pill's orders: Date added only when some song has its date.
fn set_sorts(data: &PlaylistData) {
    let dated = WHOLE.with_borrow(|w| w.added.iter().any(Option::is_some));
    let mut sorts: Vec<SharedString> = vec![
        tr!("Custom order").into(),
        tr!("Title").into(),
        tr!("Artist").into(),
    ];
    if dated {
        sorts.push(tr!("Date added").into());
    }
    if data.get_sorts().row_count() != sorts.len() {
        data.set_sorts(ModelRc::new(VecModel::from(sorts)));
    }
}

fn sort_of(i: i32) -> PlaylistSort {
    match i {
        1 => PlaylistSort::Title,
        2 => PlaylistSort::Artist,
        3 => PlaylistSort::DateAdded,
        _ => PlaylistSort::Custom,
    }
}

/// Find or the sort changed: the rows show the view again.
fn reshow(ctx: &Rc<Ctx>) {
    FIND_RUNS.set(FIND_RUNS.get() + 1);
    with_list(|l| show_view(ctx, l));
}

/// Find's text changed: the view is worked out once the keys already waiting are in (a timer
/// of no delay, run before the next frame), so keys that come faster than a view of a
/// 5,000-song playlist is worked out cost one run, not one each. Not on a page opened since.
fn find_soon(ctx: &Rc<Ctx>) {
    if FIND_DUE.replace(true) {
        return;
    }
    let (c, opened) = (ctx.clone(), OPENED.with(Cell::get));
    Timer::single_shot(Duration::ZERO, move || {
        FIND_DUE.set(false);
        if OPENED.with(Cell::get) == opened {
            reshow(&c);
        }
    });
}

/// How many times Find or the sort worked the view out, and how many rows' matches were lit
/// (`lit_rows`), so far; for tests.
#[doc(hidden)]
pub fn find_counts() -> (u64, u64) {
    (FIND_RUNS.get(), LIT_MADE.get())
}

/// The rows show what Find keeps of the whole playlist, in the sort's order; the songs picked
/// that still show stay picked.
fn show_view(ctx: &Ctx, l: &mut TrackList) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<PlaylistData>();
    let (find, sort) = (data.get_find(), sort_of(data.get_sort()));
    let picked: Vec<bool> = (0..l.rows.len()).map(|i| l.rows.selected(i)).collect();
    let (tracks, entries, added, total, before, order) = WHOLE.with_borrow_mut(|w| {
        let order = visible_order(&w.tracks, &w.added, &find, sort, SortDirection::Ascending);
        let before = std::mem::replace(&mut w.order, order.clone());
        (
            order
                .iter()
                .map(|&i| w.tracks[i].clone())
                .collect::<Vec<_>>(),
            order.iter().map(|&i| w.entries[i].clone()).collect(),
            order.iter().map(|&i| w.added[i]).collect::<Vec<_>>(),
            w.tracks.len(),
            before,
            order,
        )
    });
    let now = repick(&before, &picked, &order);
    for i in ctx.with_player(|s| l.replace(tracks, s)) {
        l.need_cover(&ctx.covers, i);
    }
    l.entries = entries;
    l.added = added;
    for (i, &p) in now.iter().enumerate() {
        if p {
            l.rows.set_selected(i, true);
        }
    }
    reorder::repicked(ctx, &now);
    data.set_found(if find.trim().is_empty() {
        "".into()
    } else {
        tr!("{} of {}", order.len(), total).into()
    });
    data.set_lit(if find.trim().is_empty() {
        ModelRc::default()
    } else {
        lit_rows(&data.get_tracks(), &find)
    });
    data.set_own_order(shows_own_order(&find, sort, SortDirection::Ascending));
    data.set_dates(if sort == PlaylistSort::DateAdded {
        let today = Now::current().today();
        let dates: Vec<SharedString> = (l.added.iter())
            .map(|a| a.map(|t| day_label(t, today)).unwrap_or_default().into())
            .collect();
        ModelRc::new(VecModel::from(dates))
    } else {
        ModelRc::default()
    });
}

/// Find's match in each row's title, artist line and album, to light: worked out for a row
/// when Slint asks for it (the rows on screen), from the row as it shows, and again when the
/// row changes. Lighting every match at each key made 5,000 rows and 15,000 strings for the
/// first letter typed on a 5,000-song playlist (2026-12-17).
fn lit_rows(rows: &ModelRc<TrackRow>, find: &str) -> ModelRc<LitRow> {
    let words: Vec<Vec<char>> = find
        .split_whitespace()
        .map(|w| folded(w).collect())
        .collect();
    let lit = move |text: &str| {
        let span = (words.iter())
            .filter_map(|w| found(text, w))
            .min_by_key(|r| r.start);
        span.map_or_else(LitText::default, |r| LitText {
            before: text[..r.start].into(),
            hit: text[r.clone()].into(),
            after: text[r.end..].into(),
        })
    };
    ModelRc::new(rows.clone().map(move |r: TrackRow| {
        LIT_MADE.set(LIT_MADE.get() + 1);
        LitRow {
            title: lit(&r.title),
            artist: lit(&r.artist),
            album: lit(&r.album),
        }
    }))
}

/// When a song was added (`at`, seconds since 1970), as the Date added column says it:
/// "Today", "Yesterday", "3 days ago" within a week, then the day.
fn day_label(at: u64, today: i64) -> String {
    let day = i64::try_from(at / 86_400).unwrap_or(i64::MAX);
    match today - day {
        ..=0 => tr!("Today").into(),
        1 => tr!("Yesterday").into(),
        n @ 2..=6 => trn!("{n} day ago" | "{n} days ago" % n),
        _ => crate::pages::stats::date(day),
    }
}

/// The places in the whole playlist of the rows picked, in the order shown.
fn picked_places(l: &TrackList) -> Vec<usize> {
    WHOLE.with_borrow(|w| {
        (0..l.rows.len())
            .filter(|&i| l.rows.selected(i))
            .filter_map(|i| w.order.get(i).copied())
            .collect()
    })
}

/// The songs picked, in the order shown (the selection bar's Add to playlist).
pub fn picked_ids() -> Vec<TrackId> {
    with_list(|l| {
        let tracks = l.tracks();
        (0..l.rows.len())
            .filter(|&i| l.rows.selected(i))
            .map(|i| tracks[i].id.clone())
            .collect()
    })
    .unwrap_or_default()
}

/// The selection bar's Play next: the songs picked, in the order shown, after the one playing;
/// or its Add to queue (`queue`), at the end of Up next.
fn play_next_picked(ctx: &Rc<Ctx>, queue: bool) {
    let tracks: Vec<Track> = with_list(|l| {
        let tracks = l.tracks();
        (0..l.rows.len())
            .filter(|&i| l.rows.selected(i))
            .map(|i| Track::clone(&tracks[i]))
            .collect()
    })
    .unwrap_or_default();
    if tracks.is_empty() {
        return;
    }
    let songs = crate::pages::content::songs(tracks.len());
    reorder::unpick(ctx);
    if queue {
        ctx.send(Action::Queue(QueueAction::Enqueue(tracks)));
        ctx.toast(&tr!("Added to queue: {}", songs));
    } else {
        ctx.send(Action::Queue(QueueAction::PlayNextAll(tracks)));
        ctx.toast(&tr!("Playing next: {}", songs));
    }
}

/// The selection bar's Remove: the rows go at once, the toast offers Undo, and the write
/// waits in the controller until the toast goes.
fn remove_picked(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<PlaylistData>();
    let playlist = PlaylistId(data.get_id().to_string());
    let title = data.get_title().to_string();
    let Some(places) = with_list(|l| picked_places(l)) else {
        return;
    };
    let removed = WHOLE.with_borrow_mut(|w| {
        let Whole {
            tracks,
            entries,
            added,
            ..
        } = &mut *w;
        remove_rows(tracks, entries, added, &places, |t| t.id.clone())
    });
    let Some(removed) = removed else { return };
    let id = NEXT_ID.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    let n = removed.items.len();
    let flush = Some(playlist.clone());
    ctx.send(Action::Playlist(PlaylistAction::Remove {
        id,
        playlist: playlist.clone(),
        items: removed.items.clone(),
    }));
    ahead::forget_playlist(&playlist);
    HELD.with_borrow_mut(|h| {
        h.push(Held {
            id,
            playlist,
            opened: OPENED.with(Cell::get),
            removed,
        })
    });
    reorder::unpick(ctx);
    rows_changed(ctx);
    // A narrow window's toast leaves the playlist's name out, as the selection bar its labels.
    let w = ui.window();
    let narrow = w.size().width as f32 / w.scale_factor() < 640.0;
    let text = if title.is_empty() || narrow {
        trn!("Removed {n} song" | "Removed {n} songs" % n)
    } else {
        trn!("Removed {n} song from {title}" | "Removed {n} songs from {title}" % n)
            .replace("{title}", &title)
    };
    crate::toast::show_until(
        ctx,
        &text,
        tr!("Undo"),
        move |c| c.send(Action::Playlist(PlaylistAction::UndoRemoval(Some(id)))),
        // Unless a later removal took its place (the controller sent this one then).
        move |c| {
            if HELD.with_borrow(|h| h.last().map(|h| h.id)) == Some(id) {
                c.send(Action::Playlist(PlaylistAction::FlushRemoval(flush)));
            }
        },
    );
}

/// The whole playlist changed (a removal, or its rows back): the rows and the header follow,
/// the rows that moved gliding from where they were.
fn rows_changed(ctx: &Rc<Ctx>) {
    let before: Vec<*const Track> =
        with_list(|l| l.tracks().iter().map(Rc::as_ptr).collect()).unwrap_or_default();
    let moved = with_list(|l| {
        show_view(ctx, l);
        moved_rows(&before, &l.tracks())
    });
    if let Some(ui) = ctx.window() {
        WHOLE.with_borrow(|w| super::set_meta(&ui, &w.tracks));
        glide(&ui.global::<PlaylistData>(), moved.unwrap_or_default());
    }
}

/// How many places up each row in `now` moved from where it was in `before` (a row new to
/// the list, 0).
fn moved_rows(before: &[*const Track], now: &[Rc<Track>]) -> Vec<i32> {
    let was: std::collections::HashMap<*const Track, usize> =
        before.iter().enumerate().map(|(i, &t)| (t, i)).collect();
    let place = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
    (now.iter().enumerate())
        .map(|(j, t)| was.get(&Rc::as_ptr(t)).map_or(0, |&i| place(i) - place(j)))
        .collect()
}

/// The rows start where they were (`moved`) and glide to their places, from now on the
/// animation clock (`Theme.t-rows`); one timer ends it.
fn glide(data: &PlaylistData, moved: Vec<i32>) {
    if moved.iter().all(|&m| m == 0) {
        return;
    }
    let now = i_slint_core::animations::current_tick().as_millis();
    data.set_moved(ModelRc::new(VecModel::from(moved)));
    data.set_glide_from(i64::try_from(now).unwrap_or(i64::MAX));
    data.set_gliding(true);
    GLIDE.with(|t| {
        t.start(TimerMode::SingleShot, GLIDE_FOR, || {
            if let Some(ui) = Ctx::get().and_then(|c| c.window()) {
                let data = ui.global::<PlaylistData>();
                data.set_gliding(false);
                data.set_moved(ModelRc::default());
            }
        });
    });
}

/// Past the rows' glide (`Theme.t-rows`, 150 ms), with a frame to spare.
const GLIDE_FOR: Duration = Duration::from_millis(170);

/// Leaving the playlist page: a removal held for it goes out now, and the page's whole-list
/// buffers are dropped so they don't stay in memory while another page shows.
pub fn left(ctx: &Ctx) {
    let held = HELD.with_borrow(|h| h.last().map(|h| h.playlist.clone()));
    if let Some(playlist) = held {
        ctx.send(Action::Playlist(PlaylistAction::FlushRemoval(Some(
            playlist,
        ))));
    }
    WHOLE.with_borrow_mut(|w| *w = Whole::default());
    GLIDE.with(Timer::stop);
    if let Some(ui) = ctx.window() {
        let data = ui.global::<PlaylistData>();
        data.set_lit(ModelRc::default());
        data.set_dates(ModelRc::default());
        data.set_moved(ModelRc::default());
        data.set_gliding(false);
    }
}

/// What the controller says of a removal or of saving the queue.
pub fn event(ctx: &Rc<Ctx>, event: PlaylistEvent) {
    match event {
        PlaylistEvent::PendingRemoval(_) => {}
        PlaylistEvent::RemovalUndone { id, .. } => {
            put_back(ctx, id);
        }
        PlaylistEvent::RemovalFinished { id, error, .. } => match error {
            None => {
                HELD.with_borrow_mut(|h| h.retain(|h| h.id != id));
            }
            Some(e) => {
                put_back(ctx, id);
                ctx.toast_error(&crate::playlist_menu::failure_text(
                    tr!("Couldn't remove the songs."),
                    &e,
                ));
            }
        },
        PlaylistEvent::QueueSaved {
            title,
            count,
            result,
        } => match result {
            Ok(id) => {
                crate::playlist_menu::made(ctx, &id, &title, count);
                let view = id.clone();
                let text = trn!("Saved {n} song to {title}" | "Saved {n} songs to {title}" % count)
                    .replace("{title}", &crate::ui_bridge::shown(&title));
                crate::toast::show_with(ctx, &text, tr!("View"), move |c| {
                    c.navigate(Page::Playlist { id: view.clone() });
                });
            }
            Err(e) => ctx.toast_error(&crate::playlist_menu::failure_text(
                tr!("Couldn't save the queue."),
                &e,
            )),
        },
    }
}

/// Removal `id` was undone or refused: its rows go back on the page it was made on, if it's
/// still showing; or the playlist is read again when they can't find their place.
fn put_back(ctx: &Rc<Ctx>, id: u64) {
    let Some(held) = HELD.with_borrow_mut(|h| {
        let i = h.iter().position(|h| h.id == id)?;
        Some(h.remove(i))
    }) else {
        return;
    };
    ahead::forget_playlist(&held.playlist);
    let shown = matches!(ctx.current_page(), Page::Playlist { id }
        if bare_playlist_id(&id.0) == bare_playlist_id(&held.playlist.0));
    if !shown || OPENED.with(Cell::get) != held.opened {
        return;
    }
    let back = WHOLE.with_borrow_mut(|w| {
        let Whole {
            tracks,
            entries,
            added,
            ..
        } = &mut *w;
        held.removed.put_back(tracks, entries, added)
    });
    if back {
        rows_changed(ctx);
    } else {
        ctx.show_current();
    }
}

/// Up next's Save: the dialog, named from "Playing from".
fn ask_save_queue(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let Some((name, count)) = ctx.with_player(|s| {
        s.filter(|s| s.queue_savable()).map(|s| {
            let name = featherplay_controller::controller::default_queue_playlist_name(
                &s.queue.playing_from,
            );
            (name, usize::from(s.current.is_some()) + s.upcoming.len())
        })
    }) else {
        return;
    };
    let menu = ui.global::<PlaylistMenu>();
    let name = if name == "Queue" {
        tr!("Up next").to_string()
    } else {
        name
    };
    menu.set_draft(crate::ui_bridge::shown(&name));
    menu.set_queue_songs(i32::try_from(count).unwrap_or(i32::MAX));
    menu.set_privacy(0);
    menu.set_dialog(PlaylistDialog::SaveQueue);
}

/// The Save dialog's Save: the controller makes the playlist and says when it's done.
fn save_queue(ctx: &Rc<Ctx>, name: &str, privacy: i32) {
    if let Some(ui) = ctx.window() {
        ui.global::<PlaylistMenu>().invoke_close_dialog();
    }
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let privacy = match privacy {
        1 => PlaylistPrivacy::Unlisted,
        2 => PlaylistPrivacy::Public,
        _ => PlaylistPrivacy::Private,
    };
    ctx.send(Action::Playlist(PlaylistAction::SaveQueueAsPlaylist {
        title: Some(name.to_string()),
        privacy,
    }));
}

/// `--snapshot tools-*`: Find holding text (`find`), sorted by Date added (`sorted`), rows
/// picked (`picked`; on someone else's playlist, `readonly`), rows removed (`removed`), Up
/// next's Save (`save`); the sort's menu open (`sort-menu`) is snapshot.rs's.
pub fn show_for_snapshot(ctx: &Rc<Ctx>, which: &str) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<PlaylistData>();
    match which {
        "find" => {
            data.set_find("discovery".into());
            reshow(ctx);
        }
        "sorted" => {
            data.set_sort(3);
            reshow(ctx);
        }
        "picked" | "removed" | "readonly" => {
            for (i, ctrl) in [(1, false), (2, true), (4, true)] {
                reorder::pick(ctx, i, ctrl, false);
            }
            if which == "removed" {
                remove_picked(ctx);
            }
        }
        "save" => ask_save_queue(ctx),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_added_reads_as_days_within_a_week_then_as_the_day() {
        let today = 20_000;
        let at = |day: i64| (day * 86_400 + 3_600) as u64;
        assert_eq!(day_label(at(today), today), "Today");
        assert_eq!(day_label(at(today - 1), today), "Yesterday");
        assert_eq!(day_label(at(today - 3), today), "3 days ago");
        assert_eq!(
            day_label(at(today - 30), today),
            crate::pages::stats::date(today - 30)
        );
    }
}
