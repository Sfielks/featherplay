//! Rows of Up next make room for songs that come, close over ones that went,
//! and give way to one that is dragged. The list is laid out as it will be and
//! its rows ride there.
use rune::{El, Tx, el};

use super::panel::{ROW, heads, top};
use super::picks::Moved;
use super::song::ghost;
use crate::State;
use crate::ui::motion::{Followers, Swell, Tick, speed};
use featherplay_core::model::Track;

/// The room is this far open before a song shows in it, so that no two covers
/// lie on each other.
const CLEAR: f32 = 36. / 48.;
/// More rows than this only travel the last part of their way.
const MOST: usize = 2;
/// A list that has not changed by then will not, in seconds.
const ANSWER: f64 = 1.;

/// How far the room is open, the ink of what is new, the ink of what went, and
/// how far the rows are on their way aside.
type At = [f32; 4];

#[derive(Default)]
pub(super) struct Making {
    /// The first row that is new, or the first below a gap.
    at: usize,
    /// How many are new. None of them when there is a gap.
    new: usize,
    /// How far the rows below start from their places.
    from: f32,
    gone: Vec<Track>,
    room: Swell,
    ink: Swell,
    out: Swell,
    active: bool,
    aside: Aside,
    followers: Followers<At>,
}

/// Where the rows are while one is dragged, and until the list has changed.
#[derive(Default)]
struct Aside {
    /// The rows that are dragged. They are in the pointer's hand.
    lifted: Vec<usize>,
    /// The row they are over.
    over: Option<usize>,
    /// How far each row is from its place, and how far it will be.
    from: Vec<f32>,
    to: Vec<f32>,
    k: Swell,
    /// Since when a drop waits for the list to change.
    dropped: Option<f64>,
}

impl Aside {
    fn on(&self) -> bool {
        !self.to.is_empty()
    }

    fn now(&self, i: usize) -> f32 {
        match (self.from.get(i), self.to.get(i)) {
            (Some(from), Some(to)) => from + (to - from) * self.k.value(),
            _ => 0.,
        }
    }

    /// Go to other places from where they are.
    fn go(&mut self, to: Vec<f32>) {
        self.from = (0..to.len()).map(|i| self.now(i)).collect();
        self.to = to;
        self.k = Swell::default();
    }
}

impl Making {
    /// The rows from `start` to `end` became those from `start` to `new`.
    pub(super) fn changed(&mut self, start: usize, old: &[Track], end: usize, new: usize) {
        // Anything but songs that came or went is there at once, and so is the
        // first list there is.
        let (new, gone) = (new - start, end - start);
        self.active = !old.is_empty() && (new == 0) != (gone == 0);
        self.at = start;
        self.new = new;
        self.from = gone.min(MOST) as f32 * ROW - new.min(MOST) as f32 * ROW;
        self.gone = if self.active {
            old[start..end].iter().take(MOST).cloned().collect()
        } else {
            Vec::new()
        };
        self.room = Swell::default();
        self.ink = Swell::default();
        self.out = Swell::default();
    }

    /// The list is another one. What was dropped goes on to its place in it.
    pub(super) fn landed(&mut self, moved: Option<&Moved>, old: &[usize], new: &[usize]) {
        let aside = std::mem::take(&mut self.aside);
        let Some(moved) = moved.filter(|_| aside.dropped.is_some()) else {
            return;
        };
        let mut from = vec![0.; aside.to.len()];
        for i in 0..from.len() {
            let to = moved.place(i);
            from[to] = aside.now(i) + top(old, i) - top(new, to);
        }
        self.aside.to = vec![0.; from.len()];
        self.aside.from = from;
    }

    /// Nothing is dragged any more. What was dropped waits for the list.
    pub(super) fn release(&mut self) {
        let aside = &mut self.aside;
        if aside.dropped.is_none() && !aside.lifted.is_empty() {
            *aside = Aside {
                from: (0..aside.to.len()).map(|i| aside.now(i)).collect(),
                to: vec![0.; aside.to.len()],
                ..Aside::default()
            };
        }
    }

    fn now(&self) -> At {
        let k = self.aside.k.value();
        [self.room.value(), self.ink.value(), self.out.value(), k]
    }

    /// Before a view of the list.
    pub(super) fn drawn(&self) {
        self.followers.clear();
    }

    /// Whether this row is one that rides. The name of a part over the first
    /// of them stays where it is.
    pub(super) fn first(&self, i: usize) -> bool {
        i == self.at + self.new
    }

    /// Whether the songs that went were below this row, the last of all.
    pub(super) fn last(&self, i: usize, count: usize) -> bool {
        self.at == count && i + 1 == count
    }

    pub(super) fn ride(&self, i: usize, el: El) -> El {
        let below = self.at + self.new;
        if !self.active || i < self.at {
            return el;
        }
        if i < below {
            let ink = self.followers.live(&self.now(), |at| at[1]);
            return el.live_opacity(&ink);
        }
        let from = self.from;
        let way = self
            .followers
            .live(&self.now(), move |at| [0., from * (1. - at[0])]);
        el.live_offset(&way)
    }

    /// The songs that went, on their way out, this far below the top.
    pub(super) fn gone(&self, s: &State, y: f32) -> Option<El> {
        if !self.active || self.gone.is_empty() {
            return None;
        }
        let ink = self.followers.live(&self.now(), |at| 1. - at[2]);
        let rows = self.gone.iter().enumerate().map(|(i, track)| {
            el().absolute(0., y + i as f32 * ROW)
                .w_full()
                .child(ghost(s, track))
        });
        Some(
            el().absolute(0., 0.)
                .w_full()
                .inert()
                .a11y_hidden()
                .live_opacity(&ink)
                .children(rows),
        )
    }

    /// Whether a dragged song is over this row.
    pub(super) fn aims(&self, i: usize) -> bool {
        self.aside.over == Some(i)
    }

    /// A row that gives way, or one that is dragged.
    pub(super) fn aside(&self, i: usize, el: El) -> El {
        let aside = &self.aside;
        if !aside.on() {
            return el;
        }
        let of = |rows: &[f32]| rows.get(i).copied().unwrap_or_default();
        let (from, to) = (of(&aside.from), of(&aside.to));
        let held = aside.dropped.is_none() && aside.lifted.binary_search(&i).is_ok();
        let el = el.opacity(if held { 0. } else { 1. });
        if from == 0. && to == 0. {
            return el;
        }
        let way = self
            .followers
            .live(&self.now(), move |at| [0., from + (to - from) * at[3]]);
        el.live_offset(&way)
    }
}

/// How far each row is from its place once these are where they go.
fn ways(s: &State, moved: Option<&Moved>) -> Vec<f32> {
    let Some(player) = &s.player else {
        return Vec::new();
    };
    let count = player.upcoming.len();
    let Some(moved) = moved else {
        return vec![0.; count];
    };
    let heads = heads(player);
    let way = |i| top(&heads, moved.place(i)) - top(&heads, i);
    (0..count).map(way).collect()
}

/// The dragged songs are over this row, or over none.
pub(super) fn aim(s: &mut State, over: Option<usize>) {
    let Some(from) = s.queue.dragging else { return };
    // The row it was dropped on is left only after that.
    if s.queue.making.aside.dropped.is_some() {
        return;
    }
    let lifted = s.queue.picks.with(from);
    let moved = over.map(|at| Moved::over(lifted.clone(), from, at));
    let to = ways(s, moved.as_ref());
    let aside = &mut s.queue.making.aside;
    aside.lifted = lifted;
    aside.over = over;
    aside.go(to);
}

/// They were let go over the row they were last over, with the pointer this far
/// below its top. They go from there to their place.
pub(super) fn rest(s: &mut State, from: usize, y: f32, tx: &Tx) {
    let heads = s.player.as_deref().map(heads).unwrap_or_default();
    let aside = &mut s.queue.making.aside;
    let Some(over) = aside.over else { return };
    let held = tx
        .active_app_drag()
        .map_or(ROW * 0.5, |drag| drag.grab_offset()[1]);
    let way = top(&heads, over) + y - held - top(&heads, from);
    aside.go(aside.to.clone());
    for &i in &aside.lifted {
        if let Some(at) = aside.from.get_mut(i) {
            *at = way;
        }
    }
    aside.dropped = Some(tx.clock());
}

/// The drag is over, wherever that was.
pub(super) fn let_go(s: &mut State) {
    s.queue.making.release();
    s.queue.dragging = None;
}

pub(super) fn poll(s: &mut State, tx: &mut Tx, visible: bool) {
    let reduced = s.wheel.reduced.get();
    let dragging = s.queue.dragging.is_some();
    let making = &mut s.queue.making;
    if !making.active && !making.aside.on() {
        return;
    }
    let tick: Tick = (&*tx).into();
    let travel = visible && !reduced;
    let mut moving = false;
    if making.active {
        making.room.step(true, speed::MOVE, tick, travel);
        let clear = making.new > 0 && making.room.value() >= CLEAR;
        making.ink.step(clear, speed::MARK, tick, visible);
        making.out.step(true, speed::TOUCH, tick, visible);
        let inking = making.new > 0 && making.ink.value() < 1.;
        making.active = making.room.moving() || making.out.moving() || inking;
        moving = making.active;
    }
    let aside = &mut making.aside;
    if aside.on() {
        aside.k.step(true, speed::MOVE, tick, travel);
        moving |= aside.k.moving();
        if let Some(at) = aside.dropped {
            if tx.clock() - at < ANSWER {
                tx.wake_after(std::time::Duration::from_secs_f64(ANSWER));
            } else {
                // Nothing came of it.
                aside.dropped = None;
                aside.go(vec![0.; aside.to.len()]);
                aside.k.step(true, speed::MOVE, tick, travel);
                moving = true;
            }
        } else if !dragging && !aside.k.moving() {
            // The rows still follow it, to where they are now.
            *aside = Aside {
                k: std::mem::take(&mut aside.k),
                ..Aside::default()
            };
        }
    }
    making.followers.at(&making.now());
    if moving {
        tx.wake_after(std::time::Duration::ZERO);
    }
}
