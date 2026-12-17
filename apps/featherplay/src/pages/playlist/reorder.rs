//! Picking songs on a playlist's page (with its tools, `tools::on`), and moving them on one of
//! the account's own (`TrackList::editable`).
//! A click picks a row, Ctrl+click adds or drops one, Shift+click picks the range from the
//! row clicked last; Esc lets them go, and so does leaving the page or loading it again.
//! Ctrl+A picks them all, and a click on empty space lets them go. Alt+Up and Alt+Down move
//! the picked rows a place, Alt+Home and Alt+End to the top or the end, together and in
//! their order (`key_move`); a drag moves them where it drops them (`drop_picked`).
//!
//! Every move goes through `move_rows`: the list changes at once and the write follows,
//! one at a time in the order they were made. A failed one puts the list back with an
//! error toast, or, with moves made after it, reads the playlist again.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use featherplay_controller::playlist_edit::Moved;
use featherplay_controller::playlist_tools::clicked;
use featherplay_core::model::PlaylistId;
use featherplay_core::tr;
use featherplay_ytm::ApiError;
use featherplay_ytm::convert::bare_playlist_id;
use slint::ComponentHandle;

use super::{OPENED, with_list};
use crate::app::Ctx;
use crate::pages::ahead;
use crate::pages::content::TrackList;
use crate::router::Page;
use crate::ui::{PlaylistData, ReorderKey};

thread_local! {
    /// Where a Shift+click's range starts: the row clicked last.
    static ANCHOR: Cell<Option<usize>> = const { Cell::new(None) };
    static WRITES: RefCell<Writes> = RefCell::default();
}

/// The moves made and not yet written, sent one at a time.
#[derive(Default)]
struct Writes {
    busy: bool,
    queue: VecDeque<Write>,
}

struct Write {
    id: PlaylistId,
    /// The `open` it was made on (`OPENED`): only that list is put back.
    opened: u64,
    moved: Moved,
}

/// A playlist page opens: nothing is picked.
pub fn opened() {
    ANCHOR.set(None);
}

/// The rows shown changed (Find, the sort, a removal): `now` are the ones still picked, and
/// a Shift+click's range starts again.
pub fn repicked(ctx: &Ctx, now: &[bool]) {
    ANCHOR.set(None);
    let count = now.iter().filter(|&&p| p).count();
    let first = now.iter().position(|&p| p);
    let last = now.iter().rposition(|&p| p);
    tell(ctx, count, first.zip(last));
}

/// Where a key moves the rows at `picked` (sorted, not empty) to: `move_rows`'s `before`. A
/// place up is before the row above the first; a place down is after the row below the
/// last. Rows picked apart gather there.
pub fn key_target(picked: &[usize], key: ReorderKey) -> Option<usize> {
    let (first, last) = (picked[0], picked[picked.len() - 1]);
    match key {
        ReorderKey::Up => Some(first.saturating_sub(1)),
        ReorderKey::Down => Some(last + 2),
        ReorderKey::Home => Some(0),
        ReorderKey::End => None,
    }
}

/// The places of the rows picked.
fn picked_rows(l: &TrackList) -> Vec<usize> {
    (0..l.rows.len()).filter(|&i| l.rows.selected(i)).collect()
}

/// Shows `now` as the rows picked; only the rows that change are set. Whether any did.
fn show_picked(l: &TrackList, now: impl Fn(usize) -> bool) -> bool {
    let mut any = false;
    for i in 0..l.rows.len() {
        if l.rows.selected(i) != now(i) {
            l.rows.set_selected(i, now(i));
            any = true;
        }
    }
    any
}

/// Tells the page how many rows are picked, the first and the last (the drag's line and
/// badge read them).
fn tell(ctx: &Ctx, count: usize, ends: Option<(usize, usize)>) {
    let Some(ui) = ctx.window() else {
        return;
    };
    let data = ui.global::<PlaylistData>();
    let (first, last) = ends.map_or((-1, -1), |(a, b)| (a as i32, b as i32));
    data.set_picked_count(count as i32);
    data.set_picked_first(first);
    data.set_picked_last(last);
}

/// The count and the first and last of `picked` (sorted), as `tell` takes them.
fn ends(picked: &[usize]) -> (usize, Option<(usize, usize)>) {
    (
        picked.len(),
        picked.first().zip(picked.last()).map(|(&a, &b)| (a, b)),
    )
}

/// Row `i` clicked, with Ctrl or Shift held or not.
pub fn pick(ctx: &Ctx, i: usize, ctrl: bool, shift: bool) {
    let tools = super::tools::on(ctx);
    let now = with_list(|l| {
        if !tools {
            return None;
        }
        let picked: Vec<bool> = (0..l.rows.len()).map(|k| l.rows.selected(k)).collect();
        let (now, anchor) = clicked(&picked, ANCHOR.get(), i, ctrl, shift);
        ANCHOR.set(anchor);
        show_picked(l, |k| now[k]);
        Some(now)
    });
    if let Some(now) = now.flatten() {
        let count = now.iter().filter(|&&p| p).count();
        let first = now.iter().position(|&p| p);
        let last = now.iter().rposition(|&p| p);
        tell(ctx, count, first.zip(last));
    }
}

/// Ctrl+A: every row picked.
pub fn pick_all(ctx: &Ctx) {
    let tools = super::tools::on(ctx);
    let n = with_list(|l| {
        tools.then(|| {
            show_picked(l, |_| true);
            l.rows.len()
        })
    });
    if let Some(n) = n.flatten() {
        tell(ctx, n, n.checked_sub(1).map(|last| (0, last)));
    }
}

/// Esc, or a click on empty space: lets the picked rows go. Whether there were any.
pub fn unpick(ctx: &Ctx) -> bool {
    ANCHOR.set(None);
    let Some(any) = with_list(|l| show_picked(l, |_| false)) else {
        return false;
    };
    tell(ctx, 0, None);
    any
}

/// A drag starts on row `i`: a picked row takes the rows picked with it; any other is
/// picked alone, as a click would.
pub fn drag_start(ctx: &Ctx, i: usize) {
    let picked = with_list(|l| l.rows.selected(i));
    if picked == Some(false) {
        pick(ctx, i, false, false);
    }
}

/// The rows dragged are dropped before row `slot`, or past the last at the end.
pub fn drop_picked(ctx: &Rc<Ctx>, slot: usize) {
    let Some((picked, n)) = with_list(|l| (picked_rows(l), l.rows.len())) else {
        return;
    };
    if !picked.is_empty() {
        move_rows(ctx, &picked, (slot < n).then_some(slot));
    }
}

/// Alt+Up, Alt+Down, Alt+Home or Alt+End: the picked rows move, and the list scrolls to
/// show them.
pub fn key_move(ctx: &Rc<Ctx>, key: ReorderKey) {
    let picked = with_list(|l| picked_rows(l)).unwrap_or_default();
    if picked.is_empty() {
        return;
    }
    if let (Some((first, last)), Some(ui)) = (
        move_rows(ctx, &picked, key_target(&picked, key)),
        ctx.window(),
    ) {
        let data = ui.global::<PlaylistData>();
        data.set_reveal_first(first as i32);
        data.set_reveal_last(last as i32);
        data.set_revealed(data.get_revealed().wrapping_add(1));
    }
}

/// Moves the rows at `picked` (sorted) of the playlist shown together, in their order, to
/// right before the row at `before`, or to the end with `None` (`playlist_edit::move_rows`):
/// the one way rows move, by key or by drag. The list changes at once; the write goes after
/// the ones before it. Returns where the rows moved are now, the first and the last, or
/// `None` when nothing moved.
pub fn move_rows(ctx: &Rc<Ctx>, picked: &[usize], before: Option<usize>) -> Option<(usize, usize)> {
    let ui = ctx.window()?;
    let id = PlaylistId(ui.global::<PlaylistData>().get_id().to_string());
    let (moved, now) = with_list(|l| {
        // While later pages still arrive, the end shown isn't the playlist's: nothing goes
        // there yet.
        let n = l.rows.len();
        let to_end = before.is_none_or(|b| (b..n).all(|k| picked.binary_search(&k).is_ok()));
        // Sorted or found, the rows shown aren't the playlist's order.
        if !l.editable || (l.arriving.is_some() && to_end) || !super::tools::own_order(ctx) {
            return None;
        }
        let moved = l.move_rows(picked, before)?;
        super::tools::synced(l);
        let now = picked_rows(l);
        ANCHOR.set(now.first().copied());
        Some((moved, now))
    })
    .flatten()?;
    let (count, at) = ends(&now);
    tell(ctx, count, at);
    // Back to the page shows it as it is now, read again.
    ahead::forget_playlist(&id);
    let opened = OPENED.with(Cell::get);
    WRITES.with_borrow_mut(|w| w.queue.push_back(Write { id, opened, moved }));
    write_next(ctx);
    at
}

/// Sends the oldest move not written yet, unless one is on its way.
fn write_next(ctx: &Rc<Ctx>) {
    let next = WRITES.with_borrow_mut(|w| {
        if w.busy {
            return None;
        }
        let next = w.queue.pop_front();
        w.busy = next.is_some();
        next
    });
    let Some(write) = next else { return };
    let (id, moves) = (write.id.clone(), write.moved.moves.clone());
    ctx.load(
        move |source| async move { source.move_in_playlist(&id, &moves).await },
        move |ctx, _, result| {
            let later = WRITES.with_borrow_mut(|w| {
                w.busy = false;
                // The moves after a failed one were made on a list the service doesn't
                // have: they're dropped, and the list is read again.
                let later = result.is_err() && !w.queue.is_empty();
                if result.is_err() {
                    w.queue.clear();
                }
                later
            });
            if let Err(e) = result {
                failed(ctx, &write, later, &e);
            }
            write_next(ctx);
        },
    );
}

/// A move's write failed: the list shown goes back as the service has it, and a toast says
/// so.
fn failed(ctx: &Rc<Ctx>, write: &Write, later: bool, e: &ApiError) {
    let shown = matches!(ctx.current_page(), Page::Playlist { id }
        if bare_playlist_id(&id.0) == bare_playlist_id(&write.id.0));
    if shown && OPENED.with(Cell::get) == write.opened {
        let back = (!later && super::tools::own_order(ctx))
            .then(|| {
                with_list(|l| {
                    let back = l.put_back(&write.moved);
                    if back {
                        super::tools::synced(l);
                    }
                    back.then(|| picked_rows(l))
                })
            })
            .flatten()
            .flatten();
        if let Some(picked) = back {
            let (count, at) = ends(&picked);
            tell(ctx, count, at);
        } else {
            ctx.show_current();
        }
    }
    ctx.toast_error(&crate::playlist_menu::failure_text(
        tr!("Couldn't reorder the playlist."),
        e,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_the_picked_rows_a_place_or_to_either_end() {
        assert_eq!(key_target(&[2, 3], ReorderKey::Up), Some(1));
        assert_eq!(key_target(&[0, 3], ReorderKey::Up), Some(0));
        assert_eq!(key_target(&[2, 3], ReorderKey::Down), Some(5));
        assert_eq!(key_target(&[2, 3], ReorderKey::Home), Some(0));
        assert_eq!(key_target(&[2, 3], ReorderKey::End), None);
    }
}
