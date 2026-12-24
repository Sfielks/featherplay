//! Songs, albums and playlists that are dragged here from a page: between two
//! songs of Up next, or onto its button and so to the end. The rows make room
//! where they would go. Up next only takes them. What the hand holds, and since
//! when, is for the page to say (`carry.rs`).
use std::ptr;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Gap, QueueAction};
use featherplay_core::model::Track;
use featherplay_core::trn;
use featherplay_ytm::HomeItem;
use rune::{DragPayload, El, PayloadHover, Tx};

use super::panel::{CURRENT, ROW, heads, top};
use super::travel::first_row;
use super::{Telling, room, telling};
use crate::State;
use crate::carry::Carry;
use crate::controls::Message;
use crate::menus::{self, Many};

/// Where a drag from a page is over the list, and where that would put it.
///
/// The place is chosen when the hand moves against the list: when the pointer
/// moves, or the user scrolls the list under it. A list that changes under a
/// hand that rests never chooses another one, whatever lies there then.
pub(super) struct Over {
    /// What the hand holds. Another drag has a place of its own.
    held: DragPayload,
    /// Where the hand is in the window, and below the top of what takes the drop.
    at: (f32, f32),
    y: f32,
    /// The song that plays stands over the list, and is not scrolled with it.
    pinned: bool,
    /// None only when nothing plays or is to come.
    gap: Option<Gap>,
}

fn takes(el: El) -> El {
    el.accepts_payload(|s: &State, held: &DragPayload| {
        let held = held.downcast_ref::<Carry>();
        !s.following()
            && held.is_some_and(|held| !held.items.is_empty() && menus::current(s, &held.source))
    })
}

/// The song that plays, the list and all around it. What is let go on a row takes
/// its place, over the rows it comes next, and below them last.
pub(super) fn on_list(list: El, pinned: bool) -> El {
    takes(list)
        .on_payload_hover(move |s: &mut State, hover: &PayloadHover, tx: &mut Tx| {
            let Some(point) = hover.point().filter(|_| !hover.left()) else {
                let last = s.queue.over.take();
                s.queue.left = last.filter(|_| !tx.is_app_dragging());
                room::open(s, None);
                return;
            };
            let at = (point.window_x, point.window_y);
            let last = s.queue.over.as_ref();
            // It rests. If the list was scrolled, `scrolled` has the place.
            if last.is_some_and(|last| last.at == at) {
                tx.live_only();
                return;
            }
            let gap = place(s, point.y, pinned);
            let same = last.is_some_and(|last| last.gap == gap);
            s.queue.over = Some(Over {
                held: hover.payload().clone(),
                at,
                y: point.y,
                pinned,
                gap,
            });
            if same {
                tx.live_only();
            } else {
                follow(s);
            }
        })
        .on_payload_drop_as(move |s: &mut State, held: &Carry, point, _| {
            let left = s.queue.left.take();
            let last = s.queue.over.take().or(left);
            let at = (point.window_x, point.window_y);
            let rests = |last: &Over| {
                let same = last.held.downcast_ref().is_some_and(|it| ptr::eq(it, held));
                same && last.at == at
            };
            let gap = match last.filter(rests) {
                Some(last) => last.gap,
                None => place(s, point.y, pinned),
            };
            let row = gap.and_then(|gap| row(s, gap));
            room::open(s, row);
            put_items(s, held, gap);
            // The room only stays for songs that are on their way into it.
            room::open(s, None);
        })
}

/// The user scrolled the list under the hand. Whether it is over another place.
pub(super) fn scrolled(s: &mut State) -> bool {
    let Some(over) = &s.queue.over else {
        return false;
    };
    let gap = place(s, over.y, over.pinned);
    let other = over.gap != gap;
    if let Some(over) = &mut s.queue.over {
        over.gap = gap;
    }
    follow(s);
    other
}

/// The room is where the place is now, also in a list that has changed.
pub(super) fn follow(s: &mut State) {
    if let Some(over) = &s.queue.over {
        let row = over.gap.and_then(|gap| row(s, gap));
        room::open(s, row);
    }
}

fn row(s: &State, gap: Gap) -> Option<usize> {
    let player = s.player.as_ref()?;
    gap.row(player.queue.current, |id| player.upcoming.row(id))
}

/// Between this row and the one before it.
fn before(s: &State, i: usize) -> Option<Gap> {
    let player = s.player.as_ref()?;
    let ids = player.upcoming.ids();
    let above = match i.checked_sub(1) {
        Some(i) => ids.get(i).copied(),
        None => player.queue.current,
    };
    let below = ids.get(i).copied();
    (above.is_some() || below.is_some()).then_some(Gap { above, below })
}

/// Where the hand is in the list, this far below the top of what takes the drop.
fn place(s: &State, y: f32, pinned: bool) -> Option<Gap> {
    let player = s.player.as_ref()?;
    let current = if s.current().is_some() { CURRENT } else { 0. };
    if pinned && y < current {
        return before(s, 0);
    }
    let y = y - current - first_row(s);
    let heads = heads(player);
    let (mut i, mut end) = (0, player.upcoming.len());
    while i < end {
        let middle = i.midpoint(end);
        if top(&heads, middle) + ROW <= y {
            i = middle + 1;
        } else {
            end = middle;
        }
    }
    before(s, i)
}

/// What is under the song that plays shows that it takes the drop when there is no
/// row to make room.
pub(super) fn lit(s: &State, list: El) -> El {
    let empty = s.player.as_ref().is_none_or(|p| p.upcoming.is_empty());
    if empty && s.queue.over.is_some() {
        list.radius(12.).fill(s.look.hover)
    } else {
        list
    }
}

/// The button of Up next. What is let go there goes to the end.
pub(crate) fn on_button(s: &State, button: El) -> El {
    let button = if s.queue.on_button {
        button.fill(s.look.tone)
    } else {
        button
    };
    takes(button)
        .on_payload_hover(|s: &mut State, at: &PayloadHover, tx: &mut Tx| {
            let on = !at.left();
            if std::mem::replace(&mut s.queue.on_button, on) == on {
                tx.live_only();
            }
        })
        .on_payload_drop_as(|s: &mut State, held: &Carry, _, _| {
            s.queue.on_button = false;
            put_items(s, held, None);
        })
}

fn put_items(s: &mut State, held: &Carry, gap: Option<Gap>) {
    let song = |item: &HomeItem| match item {
        HomeItem::Track(track) => Some(track.clone()),
        _ => None,
    };
    let songs: Option<Vec<_>> = held.items.iter().map(song).collect();
    let Some(songs) = songs else {
        // They have to be read first.
        return menus::many(s, held.source.clone(), held.items.clone(), Many::Into(gap));
    };
    let name = match &held.items[..] {
        [one] => crate::home::captions(one).0,
        _ => trn!("{n} song" | "{n} songs" % songs.len()),
    };
    put(s, &held.source, songs, &name, gap);
}

/// There is no such place any more. Nothing changed, so an Undo that is offered stays.
pub(crate) fn refused(s: &mut State) {
    s.mention(s.tr(/* tr */ "Up next has changed. Nothing was added"));
}

/// Puts these where they were let go, if there still is such a place.
pub(crate) fn put(
    s: &mut State,
    source: &Arc<Source>,
    songs: Vec<Track>,
    name: &str,
    gap: Option<Gap>,
) {
    if gap.is_some_and(|gap| row(s, gap).is_none()) {
        return refused(s);
    }
    let songs = QueueAction::Insert { tracks: songs, gap };
    if !s.edit_queue(songs, source.clone()) {
        return;
    }
    s.queue.making.wait(s.queue.asked);
    let says = |text: &'static str| s.tr(text).replace("{}", name);
    let plays = s.current().is_none();
    let plays = plays.then(|| Message::new(says("Playing {}")).done());
    let done = telling(s, source, says("Added to queue: {}"));
    s.queue.telling.push(Telling {
        brings: true,
        plays,
        ..done
    });
}

#[cfg(all(test, feature = "probe"))]
mod tests;
