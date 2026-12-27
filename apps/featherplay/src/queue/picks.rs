//! Several songs of Up next chosen at once, what the head and the keys do with
//! them, and which row has the focus. Both stay with their songs when the list
//! changes.
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::QueueAction;
use featherplay_controller::playlist_tools::clicked;
use featherplay_core::queue::EntryId;
use featherplay_core::{tr, trn};
use rune::{El, Key, KeyEvent, Mods, Tx, el, row};

use super::panel::HEAD;
use super::song::Song;
use crate::State;
use crate::messages::{self, Message};
use crate::ui::parts::button::{On, Spot, round};
use crate::ui::parts::{Glyph, Inks, Say};
use crate::ui::tokens::Type;

/// The key of a row, by its place.
pub(super) const ROW_KEY: &str = "upcoming-";

#[derive(Default)]
pub(super) struct Picks {
    chosen: HashSet<EntryId>,
    /// Where Shift counts from.
    pivot: Option<EntryId>,
    /// The song with the focus, and whether its ring shows.
    focus: Option<(EntryId, bool)>,
    /// The list changed under the focus.
    lost: bool,
}

impl Picks {
    pub(super) fn has(&self, id: EntryId) -> bool {
        self.chosen.contains(&id)
    }

    pub(super) fn count(&self) -> usize {
        self.chosen.len()
    }

    /// The song and those picked with it.
    pub(super) fn with(&self, id: EntryId) -> usize {
        if self.has(id) { self.count() } else { 1 }
    }

    pub(super) fn clear(&mut self) {
        self.chosen.clear();
        self.pivot = None;
    }

    /// The list is another one. A song keeps its pick and the focus as long as it
    /// is there.
    pub(super) fn follow(&mut self, old: &[EntryId], new: &[EntryId]) {
        if self.chosen.is_empty() && self.focus.is_none() {
            return;
        }
        let there: HashSet<_> = new.iter().collect();
        self.chosen.retain(|id| there.contains(id));
        self.pivot = self.pivot.filter(|id| there.contains(id));
        if let Some((id, _)) = &mut self.focus {
            // The next one that is left takes the place of a song that is gone.
            let from = old.iter().skip_while(|old| *old != id);
            let next = from.chain(new.last()).find(|id| there.contains(id));
            if let Some(&next) = next {
                *id = next;
            }
            self.lost = true;
        }
    }
}

/// Where the rows of a drag go: together, the first to `to`.
pub(super) struct Moved {
    rows: Vec<usize>,
    to: usize,
}

impl Moved {
    /// The row `from` and those picked with it, dropped on the row `at`.
    pub(super) fn over(rows: Vec<usize>, from: usize, at: usize) -> Self {
        // Past the row it is dropped on when it comes from above.
        let end = if from < at { at + 1 } else { at };
        let to = end - rows.partition_point(|&row| row < end);
        Self { rows, to }
    }

    /// The rows between where they are and where they go. No other one moves.
    pub(super) fn rows(&self) -> Range<usize> {
        let (Some(&first), Some(&last)) = (self.rows.first(), self.rows.last()) else {
            return 0..0;
        };
        first.min(self.to)..(last + 1).max(self.to + self.rows.len())
    }

    pub(super) fn place(&self, i: usize) -> usize {
        match self.rows.binary_search(&i) {
            Ok(at) => self.to + at,
            Err(before) if i - before < self.to => i - before,
            Err(before) => i - before + self.rows.len(),
        }
    }
}

/// Songs in the pointer's hand. They are the ones picked when it took hold.
pub(super) struct Drag {
    pub rows: Vec<usize>,
    /// The row it took hold of.
    pub from: usize,
    /// Where the preview was drawn if Escape ends the drag before a drop.
    pub grab: f32,
    pub top: Option<f32>,
}

pub(super) fn drag(s: &State, id: EntryId, tx: &Tx) -> Option<Drag> {
    let player = s.player.as_ref()?;
    let from = player.upcoming.row(id)?;
    let picks = &s.queue.picks;
    let rows = if picks.has(id) {
        let ids = player.upcoming.ids().iter().enumerate();
        let picked = ids.filter(|(_, id)| picks.has(**id));
        picked.map(|(i, _)| i).collect()
    } else {
        vec![from]
    };
    let grab = tx
        .active_app_drag()
        .map_or(super::panel::ROW * 0.5, |drag| drag.grab_offset()[1]);
    Some(Drag {
        rows,
        from,
        grab,
        top: None,
    })
}

/// The key of the row that has the focus once a menu of this song is closed.
pub(crate) fn focus_key(s: &State, id: EntryId) -> Option<String> {
    let rows = &s.player.as_ref()?.upcoming;
    let left = || s.queue.picks.focus.and_then(|(id, _)| rows.row(id));
    let row = rows.row(id).or_else(left)?;
    Some(format!("{ROW_KEY}{row}"))
}

/// The focus goes with its song.
pub(super) fn poll(s: &mut State, tx: &mut Tx, open: bool, listed: bool) {
    if !open || s.following() {
        s.queue.picks = Picks::default();
        return;
    }
    // It comes back from there, and the picks from behind another tab.
    if !listed || crate::menus::of_upcoming(s) {
        return;
    }
    let Some(player) = &s.player else { return };
    let rows = &player.upcoming;
    let picks = &mut s.queue.picks;
    let focused = tx.focused();
    // The head stays while songs are picked, and so does the focus in it.
    if picks.count() > 0 && focused.is_some_and(|key| key.starts_with("picks-")) {
        picks.lost = false;
        return;
    }
    if std::mem::take(&mut picks.lost)
        && let Some((id, ring)) = picks.focus
        && let Some(i) = rows.row(id)
    {
        tx.focus(format!("{ROW_KEY}{i}"), ring);
        return;
    }
    let row = focused.and_then(|key| key.strip_prefix(ROW_KEY));
    let row = row.and_then(|i| rows.ids().get(i.parse::<usize>().ok()?));
    picks.focus = row.map(|id| (*id, tx.focus_visible()));
}

/// A press with Ctrl or Shift, or Space.
pub(super) fn pick(s: &mut State, i: usize, toggle: bool, range: bool) {
    if s.following() {
        return;
    }
    let Some(player) = &s.player else { return };
    let ids = player.upcoming.ids();
    if i >= ids.len() {
        return;
    }
    let picks = &mut s.queue.picks;
    if toggle && !range {
        if !picks.chosen.remove(&ids[i]) {
            picks.chosen.insert(ids[i]);
        }
        picks.pivot = Some(ids[i]);
        return;
    }
    let before: Vec<_> = ids.iter().map(|id| picks.has(*id)).collect();
    let pivot = picks.pivot.and_then(|id| player.upcoming.row(id));
    let (now, pivot) = clicked(&before, pivot, i, toggle, range);
    let chosen = ids.iter().zip(now).filter(|(_, on)| *on);
    picks.chosen = chosen.map(|(id, _)| *id).collect();
    picks.pivot = pivot.map(|i| ids[i]);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    Next,
    Up,
    Down,
    Remove,
}

/// One of these does it for this song, or for all that are picked.
pub(super) fn act(
    s: &mut State,
    one: Option<EntryId>,
    act: Act,
    source: &Arc<Source>,
) -> Option<usize> {
    if s.following() {
        return None;
    }
    let player = s.player.as_ref()?;
    let ids = player.upcoming.ids();
    let picks = &s.queue.picks;
    let on = |id: EntryId| one.map_or_else(|| picks.has(id), |one| one == id);
    let place = |(i, id): (usize, &EntryId)| on(*id).then_some(i);
    let rows: Vec<usize> = ids.iter().enumerate().filter_map(place).collect();
    let (&first, &last) = (rows.first()?, rows.last()?);
    let (n, len) = (rows.len(), ids.len());
    let songs: Vec<_> = rows.iter().map(|&i| ids[i]).collect();
    let to = match act {
        Act::Next => 0,
        Act::Up => first.saturating_sub(1),
        Act::Down => (last + 2 - n).min(len - n),
        Act::Remove => first,
    };
    let edit = match act {
        Act::Next => QueueAction::PlayNextUpcoming(songs),
        Act::Remove => return remove(s, songs, source).then_some(to),
        Act::Up | Act::Down if last + 1 - first == n && to == first => return None,
        Act::Up | Act::Down => QueueAction::Move {
            before: ids.iter().copied().filter(|id| !on(*id)).nth(to),
            rows: songs,
        },
    };
    // Nothing is said where it comes next already.
    let moves = n == 1 && first > 0 && act == Act::Next;
    let next = moves.then(|| player.upcoming[first].clone());
    if !s.edit_queue(edit, source.clone()) {
        return None;
    }
    if n > 1 {
        moved(s, n, source);
    } else if let Some(song) = next {
        super::comes_next(s, &song);
    }
    Some(if act == Act::Down { to + n - 1 } else { to })
}

/// Takes these songs out of Up next.
pub(super) fn remove(s: &mut State, songs: Vec<EntryId>, source: &Arc<Source>) -> bool {
    let Some(upcoming) = s.player.as_ref().map(|p| &p.upcoming) else {
        return false;
    };
    let rows = songs.iter().filter_map(|&id| upcoming.row(id));
    let gone: Vec<_> = rows.map(|i| upcoming[i].clone()).collect();
    if gone.is_empty() {
        return false;
    }
    let message = messages::of_songs(s, &gone, None, tr!("Removed from queue")).gone();
    let sent = s.edit_queue(QueueAction::Remove(songs), source.clone());
    if sent {
        super::took(s, source, message);
    }
    sent
}

/// One song goes back the way it came. Several would have to be found again.
fn moved(s: &mut State, n: usize, source: &Arc<Source>) {
    let text = trn!("Moved {n} song" | "Moved {n} songs" % n);
    super::took(s, source, Message::line(text).done());
}

/// The head goes with the picks. The first of them has the focus then.
fn back_to_row(s: &mut State, tx: &mut Tx) {
    let ids = s.player.as_ref().map_or(&[][..], |p| p.upcoming.ids());
    let first = ids.iter().copied().find(|id| s.queue.picks.has(*id));
    if let Some(id) = first {
        hand_on(s, id, tx);
    }
}

/// The button with the focus is about to go: this song has it then, or the one that
/// takes its place.
pub(super) fn hand_on(s: &mut State, id: EntryId, tx: &mut Tx) {
    let row = s.player.as_ref().and_then(|p| p.upcoming.row(id));
    if let Some(i) = row.filter(|_| tx.focus_visible()) {
        s.queue.picks.focus = Some((id, true));
        tx.focus(format!("{ROW_KEY}{i}"), true);
    }
}

/// The same from the keyboard or the head, which keep the songs in sight.
fn act_there(s: &mut State, one: Option<EntryId>, what: Act, source: &Arc<Source>, tx: &mut Tx) {
    if one.is_none() && what == Act::Remove {
        back_to_row(s, tx);
    }
    let one = one.filter(|id| !s.queue.picks.has(*id));
    if let Some(edge) = act(s, one, what, source)
        && what != Act::Remove
    {
        s.wheel.stop();
        tx.scroll_into_view(format!("queue-slot-{edge}"));
    }
}

/// What is dragged was let go over this row.
pub(super) fn drop(s: &mut State, at: usize, source: &Arc<Source>) -> bool {
    let (Some(drag), Some(player)) = (&s.queue.dragging, &s.player) else {
        return false;
    };
    let ids = player.upcoming.ids();
    if drag.rows.last().is_none_or(|&last| last >= ids.len()) || at >= ids.len() || s.following() {
        return false;
    }
    let to = Moved::over(drag.rows.clone(), drag.from, at).to;
    let n = drag.rows.len();
    let rest = (0..ids.len()).filter(|i| drag.rows.binary_search(i).is_err());
    let edit = QueueAction::Move {
        before: rest.skip(to).map(|i| ids[i]).next(),
        rows: drag.rows.iter().map(|&i| ids[i]).collect(),
    };
    let sent = s.edit_queue(edit, source.clone());
    if sent && n > 1 {
        moved(s, n, source);
    }
    sent
}

/// The same commands work on one row and on the selection in the header.
/// Only row commands first have to bring their song into view.
pub(super) fn key(
    s: &mut State,
    row: Option<(usize, EntryId)>,
    source: &Arc<Source>,
    event: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    enum Command {
        Edit(Act),
        Extend(usize, EntryId),
        All,
    }
    if s.player.is_none() || s.following() {
        return false;
    }
    let up = event.key == Key::Up;
    let step = up || event.key == Key::Down;
    let command = if step && event.mods == Mods::ALT {
        Command::Edit(if up { Act::Up } else { Act::Down })
    } else if step
        && event.mods == Mods::SHIFT
        && let Some((i, id)) = row
    {
        Command::Extend(if up { i.saturating_sub(1) } else { i + 1 }, id)
    } else if matches!(event.key, Key::Delete | Key::Backspace) && event.mods.is_empty() {
        if tx.key_repeat() {
            return true;
        }
        Command::Edit(Act::Remove)
    } else if crate::shell::primary(event) && event.is_command('a') {
        Command::All
    } else if event.key == Key::Escape && event.mods.is_empty() && s.queue.picks.count() > 0 {
        if row.is_none() {
            back_to_row(s, tx);
        }
        s.queue.picks.clear();
        return true;
    } else {
        return false;
    };
    let source = source.clone();
    let run = move |s: &mut State, tx: &mut Tx| {
        let Some(player) = &s.player else { return };
        match command {
            Command::Edit(act) => {
                act_there(s, row.map(|(_, id)| id), act, &source, tx);
            }
            Command::Extend(to, id) => {
                if to >= player.upcoming.len() {
                    return;
                }
                if s.queue.picks.count() == 0 {
                    s.queue.picks.pivot = Some(id);
                }
                pick(s, to, false, true);
                s.wheel.stop();
                tx.scroll_into_view(super::panel::upcoming_slot(to));
                tx.focus(format!("{ROW_KEY}{to}"), true);
            }
            Command::All => {
                s.queue.picks.chosen = player.upcoming.ids().iter().copied().collect();
                s.queue.picks.pivot = None;
            }
        }
    };
    if let Some((i, id)) = row {
        Song::Upcoming(i, id).key(tx, run);
    } else {
        run(s, tx);
    }
    true
}

/// Escape lets go of the picks before it closes anything, if they are to be seen.
pub(crate) fn let_go(s: &mut State) -> bool {
    let any = s.queue.picks.count() > 0 && super::listed(s);
    if any {
        s.queue.picks.clear();
    }
    any
}

/// In place of the head while songs are picked.
pub(super) fn head(s: &State, source: &Arc<Source>) -> Option<El> {
    let n = s.queue.picks.count();
    if n == 0 {
        return None;
    }
    let look = &s.look;
    let count = trn!("{n} selected" | "{n} selected" % n);
    let button = |key: &str, name: &'static str, glyph: Glyph| {
        let name = s.tr(name);
        round(
            look,
            Inks::lit(look),
            Spot::Row,
            Say::new(key, &name),
            glyph,
            On::Never,
        )
    };
    let does = |action: Act| {
        let source = source.clone();
        move |s: &mut State, tx: &mut Tx| {
            act_there(s, None, action, &source, tx);
        }
    };
    let tools = [
        button("picks-next", "Play next", Glyph::First).on_press(does(Act::Next)),
        button("picks-up", "Move up", Glyph::Rise).on_press(does(Act::Up)),
        button("picks-down", "Move down", Glyph::Fall).on_press(does(Act::Down)),
        button("picks-remove", "Remove from queue", Glyph::Bin).on_press(does(Act::Remove)),
        button(
            "picks-clear",
            /* tr */ "Clear the selection",
            Glyph::Close,
        )
        .on_press(|s: &mut State, tx: &mut Tx| {
            back_to_row(s, tx);
            s.queue.picks.clear();
        }),
    ];
    let name = s.tr("Selected songs");
    let source = source.clone();
    Some(
        row()
            .key("queue-picks")
            .w_full()
            .h(HEAD)
            .pl(8.)
            .gap(2.)
            .center_y()
            .role("toolbar")
            .label(name)
            .on_key_preview(move |s: &mut State, event, tx| key(s, None, &source, event, tx))
            .child(
                crate::ui::figures::label(&count, Type::RowTitle, look.light.ink)
                    .role("status")
                    .label(&count),
            )
            .child(el().grow(1.))
            .children(tools),
    )
}
