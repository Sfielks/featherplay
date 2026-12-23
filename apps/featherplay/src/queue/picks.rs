//! Several songs of Up next chosen at once, what the head and the keys do with
//! them, and which row has the focus. Both stay with their songs when the list
//! changes.
use std::collections::BTreeSet;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::QueueAction;
use featherplay_controller::playlist_tools::clicked;
use featherplay_core::model::Track;
use featherplay_core::trn;
use rune::{El, Key, KeyEvent, Mods, Tx, el, row};

use super::panel::HEAD;
use crate::State;
use crate::ui::parts::button::{On, Spot, round};
use crate::ui::parts::{self, Glyph, Inks, Say};
use crate::ui::tokens::Type;

/// The key of a row, by its place.
pub(super) const ROW_KEY: &str = "upcoming-";

#[derive(Default)]
pub(super) struct Picks {
    rows: BTreeSet<usize>,
    /// Where Shift counts from.
    pivot: Option<usize>,
    /// The row with the focus, and whether its ring shows.
    focus: Option<(usize, bool)>,
    /// The list changed under the focus.
    lost: bool,
    moved: Option<Moved>,
}

impl Picks {
    pub(super) fn has(&self, i: usize) -> bool {
        self.rows.contains(&i)
    }

    /// The row and those picked with it.
    pub(super) fn with(&self, i: usize) -> Vec<usize> {
        if self.has(i) {
            self.rows.iter().copied().collect()
        } else {
            vec![i]
        }
    }

    pub(super) fn count(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn clear(&mut self) {
        self.rows.clear();
        self.pivot = None;
    }

    /// The list is another one, but for the rows before `start`, and those from
    /// `end` on, which come last. A song keeps its pick when it is still there.
    /// The edit it came from, when it is one of these rows' own.
    pub(super) fn follow(
        &mut self,
        old: &[Track],
        new: &[Track],
        start: usize,
        end: usize,
    ) -> Option<Moved> {
        let mine = self.moved.take().filter(|m| m.fits(old, new));
        if self.rows.is_empty() && self.focus.is_none() {
            return mine;
        }
        let place = |i: usize| match &mine {
            Some(moved) => Some(moved.place(i)),
            None if i < start => Some(i),
            None if i >= end => Some(i + new.len() - old.len()),
            None => None,
        };
        self.rows = self.rows.iter().filter_map(|&i| place(i)).collect();
        self.pivot = self.pivot.and_then(place);
        if let Some((i, _)) = &mut self.focus {
            // The next one takes the place of a song that is gone.
            *i = place(*i).unwrap_or(start).min(new.len().saturating_sub(1));
            self.lost = true;
        }
        mine
    }
}

/// An edit that is on its way: these rows go together, the first to `to`.
pub(super) struct Moved {
    rows: Vec<usize>,
    to: usize,
}

impl Moved {
    /// The row `from` and those picked with it, dropped on the row `at`.
    pub(super) fn over(rows: Vec<usize>, from: usize, at: usize) -> Self {
        // Past the row it is dropped on when it comes from above.
        let end = if from < at { at + 1 } else { at };
        let to = (0..end).filter(|i| rows.binary_search(i).is_err()).count();
        Self { rows, to }
    }

    fn fits(&self, old: &[Track], new: &[Track]) -> bool {
        let mut rows = self.rows.iter().zip(self.to..);
        old.len() == new.len()
            && rows.all(|(&from, to)| {
                let (old, new) = (old.get(from), new.get(to));
                old.is_some() && old.map(|t| &t.id) == new.map(|t| &t.id)
            })
    }

    pub(super) fn place(&self, i: usize) -> usize {
        match self.rows.binary_search(&i) {
            Ok(at) => self.to + at,
            Err(before) if i - before < self.to => i - before,
            Err(before) => i - before + self.rows.len(),
        }
    }
}

/// The focus goes with its song.
pub(super) fn poll(s: &mut State, tx: &mut Tx, visible: bool) {
    let coming = coming(s);
    let visible = visible && !s.following();
    let picks = &mut s.queue.picks;
    if !visible {
        *picks = Picks::default();
        return;
    }
    let focused = tx.focused();
    // The head stays while songs are picked, and so does the focus in it.
    if picks.count() > 0 && focused.is_some_and(|key| key.starts_with("picks-")) {
        picks.lost = false;
        return;
    }
    if std::mem::take(&mut picks.lost)
        && coming > 0
        && let Some((i, ring)) = picks.focus
    {
        tx.focus(format!("{ROW_KEY}{i}"), ring);
        return;
    }
    let row = focused.and_then(|key| key.strip_prefix(ROW_KEY));
    let row = row.and_then(|i| i.parse().ok());
    picks.focus = row.map(|i| (i, tx.focus_visible()));
}

fn coming(s: &State) -> usize {
    s.player.as_ref().map_or(0, |p| p.upcoming.len())
}

/// A press with Ctrl or Shift, or Space.
pub(super) fn pick(s: &mut State, i: usize, toggle: bool, range: bool) {
    let len = coming(s);
    if i >= len || s.following() {
        return;
    }
    let picks = &mut s.queue.picks;
    let before: Vec<_> = (0..len).map(|i| picks.has(i)).collect();
    let (now, pivot) = clicked(&before, picks.pivot, i, toggle, range);
    picks.rows = (0..len).filter(|&i| now[i]).collect();
    picks.pivot = pivot;
}

#[derive(Clone, Copy)]
enum Act {
    Next,
    Up,
    Down,
    Remove,
}

fn act(s: &mut State, rows: Vec<usize>, act: Act, source: &Arc<Source>, tx: &mut Tx) {
    let len = coming(s);
    let (Some(&first), Some(&last)) = (rows.first(), rows.last()) else {
        return;
    };
    if last >= len || s.following() {
        return;
    }
    let n = rows.len();
    let to = match act {
        Act::Next => 0,
        Act::Up => first.saturating_sub(1),
        Act::Down => (last + 2 - n).min(len - n),
        Act::Remove => {
            s.edit_queue(QueueAction::Remove(rows), source.clone());
            return;
        }
    };
    if !matches!(act, Act::Next) && last + 1 - first == n && to == first {
        return;
    }
    let from = rows.clone();
    let edit = if matches!(act, Act::Next) {
        QueueAction::PlayNextUpcoming(from)
    } else {
        QueueAction::Move { from, to }
    };
    if s.edit_queue(edit, source.clone()) {
        s.queue.picks.moved = Some(Moved { rows, to });
        let edge = if matches!(act, Act::Down) {
            to + n - 1
        } else {
            to
        };
        s.wheel.stop();
        tx.scroll_into_view(format!("queue-slot-{edge}"));
    }
}

/// A row that was dragged to another place, with those picked with it.
pub(super) fn drop(s: &mut State, from: usize, at: usize, source: &Arc<Source>) -> bool {
    let rows = s.queue.picks.with(from);
    let len = coming(s);
    if rows.last().is_none_or(|&last| last >= len) || at >= len || s.following() {
        return false;
    }
    let moved = Moved::over(rows, from, at);
    let (from, to) = (moved.rows.clone(), moved.to);
    let sent = s.edit_queue(QueueAction::Move { from, to }, source.clone());
    if sent {
        s.queue.picks.moved = Some(moved);
    }
    sent
}

/// What a row of the coming songs does with a key.
pub(super) fn key(
    s: &mut State,
    i: usize,
    source: &Arc<Source>,
    event: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    let shift = event.mods == Mods::SHIFT;
    let up = event.key == Key::Up;
    let step = up || event.key == Key::Down;
    if s.following() {
        return false;
    }
    if step && event.mods == Mods::ALT {
        let rows = s.queue.picks.with(i);
        act(s, rows, if up { Act::Up } else { Act::Down }, source, tx);
    } else if step && shift {
        let to = if up { i.saturating_sub(1) } else { i + 1 };
        if to < coming(s) {
            if s.queue.picks.count() == 0 {
                s.queue.picks.pivot = Some(i);
            }
            pick(s, to, false, true);
            s.wheel.stop();
            tx.scroll_into_view(format!("queue-slot-{to}"));
            tx.focus(format!("{ROW_KEY}{to}"), true);
        }
    } else if matches!(event.key, Key::Delete | Key::Backspace) && event.mods.is_empty() {
        if !tx.key_repeat() {
            let rows = s.queue.picks.with(i);
            act(s, rows, Act::Remove, source, tx);
        }
    } else if event.is_command('a') && !event.mods.shift && !event.mods.alt {
        s.queue.picks.rows = (0..coming(s)).collect();
        s.queue.picks.pivot = None;
    } else {
        return false;
    }
    true
}

/// Escape lets go of the picks before it closes anything.
pub(crate) fn let_go(s: &mut State) -> bool {
    let any = s.queue.picks.count() > 0;
    s.queue.picks.clear();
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
            let rows = s.queue.picks.rows.iter().copied().collect();
            act(s, rows, action, &source, tx);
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
            let first = s.queue.picks.rows.first().copied();
            s.queue.picks.clear();
            if let Some(i) = first
                && tx.focus_visible()
            {
                tx.focus(format!("{ROW_KEY}{i}"), true);
            }
        }),
    ];
    let name = s.tr("Selected songs");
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
            .child(
                parts::say(&count, Type::RowTitle, look.light.ink)
                    .role("status")
                    .label(&count),
            )
            .child(el().grow(1.))
            .children(tools),
    )
}
