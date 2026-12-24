//! Songs, albums and playlists that are dragged here from a page: between two
//! songs of Up next, or onto its button and so to the end. The rows make room
//! where they would go. Up next only takes them. What the hand holds, and since
//! when, is for the page to say (`carry.rs`).
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Gap, QueueAction};
use featherplay_core::model::Track;
use featherplay_core::trn;
use featherplay_ytm::HomeItem;
use rune::{DragPayload, El, PayloadHover, Tx};

use super::panel::{ROW, heads, top};
use super::{room, took};
use crate::State;
use crate::carry::Carry;
use crate::controls::Message;
use crate::menus::{self, Many};

const BUTTON: &str = "queue";

/// What a drag from a page is over, and where that would put it.
pub(super) struct Over {
    /// The element that takes it.
    owner: &'static str,
    /// The end of the queue, if it is no place among the songs.
    gap: Option<Gap>,
    /// Where the pointer was then, and the list it pointed at.
    at: (f32, f32),
    revision: u64,
}

impl Over {
    pub(super) fn list(&self) -> bool {
        self.owner != BUTTON
    }
}

fn takes(
    el: El,
    owner: &'static str,
    gap: impl Fn(&State, f32) -> Option<Gap> + Copy + 'static,
) -> El {
    el.accepts_payload(|s: &State, held: &DragPayload| {
        let held = held.downcast_ref::<Carry>();
        !s.following()
            && held.is_some_and(|held| !held.items.is_empty() && menus::current(s, &held.source))
    })
    .on_payload_hover(move |s: &mut State, at: &PayloadHover, tx: &mut Tx| {
        let mine = s.queue.over.as_ref().filter(|over| over.owner == owner);
        let Some(point) = at.point().filter(|_| !at.left()) else {
            // The next one can have it already.
            if mine.is_some() {
                s.queue.left = s.queue.over.take();
                room::open(s, None);
            }
            return;
        };
        let place = (point.window_x, point.window_y);
        let revision = s.queue.revision;
        // Another list came under a hand that rests. It still means the same.
        if mine.is_some_and(|over| over.at == place && over.revision != revision) {
            tx.live_only();
            return;
        }
        let gap = gap(s, point.y);
        let same = mine.is_some_and(|over| over.gap == gap);
        s.queue.left = None;
        s.queue.over = Some(Over {
            owner,
            gap,
            at: place,
            revision,
        });
        if same {
            tx.live_only();
        } else {
            follow(s);
        }
    })
    .on_payload_drop_as(move |s: &mut State, held: &Carry, point, _| {
        // Let go right after a move, it has left before it comes down here.
        let left = s.queue.left.take();
        let last = s.queue.over.take().or(left);
        let place = (point.window_x, point.window_y);
        let gap = match last.filter(|last| last.owner == owner && last.at == place) {
            Some(last) => last.gap,
            None => gap(s, point.y),
        };
        if owner != BUTTON {
            let row = gap.and_then(|gap| row(s, gap));
            room::open(s, row);
        }
        put_items(s, held, gap);
        // The room only stays for songs that are on their way into it.
        room::open(s, None);
    })
}

/// The room is where the place is now, also in a list that has changed.
pub(super) fn follow(s: &mut State) {
    if let Some(over) = s.queue.over.as_ref().filter(|over| over.list()) {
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

/// The rows. What is let go on one takes its place.
pub(super) fn on_rows(rows: El) -> El {
    takes(rows, "queue-rows", |s, y| {
        let player = s.player.as_ref()?;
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
    })
}

/// What stands over the first row.
pub(super) fn on_first(el: El, owner: &'static str) -> El {
    takes(el, owner, |s, _| before(s, 0))
}

/// All around the rows: after the last one.
pub(super) fn on_rest(s: &State, list: El) -> El {
    const REST: &str = "queue-rest";
    let coming = |s: &State| s.player.as_ref().map_or(0, |p| p.upcoming.len());
    let over = s.queue.over.as_ref().is_some_and(|over| over.owner == REST);
    let list = if over && coming(s) == 0 {
        // There is no row to make room.
        list.radius(12.).fill(s.look.hover)
    } else {
        list
    };
    takes(list, REST, move |s, _| {
        let last = coming(s);
        if last == 0 { None } else { before(s, last) }
    })
}

/// The button of Up next. What is let go there goes to the end.
pub(crate) fn on_button(s: &State, button: El) -> El {
    let over = s.queue.over.as_ref().is_some_and(|over| !over.list());
    let button = if over {
        button.fill(s.look.tone)
    } else {
        button
    };
    takes(button, BUTTON, |_, _| None)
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

/// Puts these where they were let go, or nowhere if there is no such place any
/// more.
pub(crate) fn put(
    s: &mut State,
    source: &Arc<Source>,
    songs: Vec<Track>,
    name: &str,
    gap: Option<Gap>,
) {
    if gap.is_some_and(|gap| row(s, gap).is_none()) {
        let text = s.tr(/* tr */ "Up next has changed. Nothing was added");
        return s.tell(text);
    }
    let plays = s.current().is_some();
    let songs = QueueAction::Insert { tracks: songs, gap };
    if !s.edit_queue(songs, source.clone()) {
        return;
    }
    s.queue.making.wait(s.queue.asked);
    let text = s.tr("Added to queue: {}").replace("{}", name);
    if plays {
        took(s, source, text);
    } else {
        s.tell(Message::new(text).done());
    }
}

#[cfg(all(test, feature = "probe"))]
mod tests;
