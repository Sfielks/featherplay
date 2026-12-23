//! A menu, or a small panel, that grows out of what was pressed. It is one
//! surface: a list that opens from a row of it takes its place, and it goes to
//! that one's size.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use rune::{El, Tx};

use super::opening::{Opening, Parts, Surface, between};
use crate::ui::motion::{Followers, Swell, Tick, speed};

pub(crate) const CORNER: f32 = 16.;
/// The side of what it starts as.
const SEED: f32 = 36.;

/// From this width on it has room for names, and its rows come out of nothing
/// over this much above its lower edge.
const NAMES: f32 = 150.;
const FOOT: f32 = 14.;

/// What it grows out of, for a button or a cover at this place.
pub(crate) fn seed([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    // A row begins with its cover.
    let middle = if w > 3. * h { h * 0.5 } else { w * 0.5 };
    [x + middle - SEED * 0.5, y + (h - SEED) * 0.5, SEED, SEED]
}

/// The rectangles it goes between.
#[derive(Clone, Copy, Default)]
struct Places {
    from: [f32; 4],
    /// The one it had before it took another list's size.
    was: [f32; 4],
    to: [f32; 4],
}

impl Places {
    /// Where it will be, and where it is.
    fn at(self, at: &At) -> [[f32; 4]; 2] {
        let to = between(self.was, self.to, at.turn);
        [to, between(self.from, to, at.open[0])]
    }
}

#[derive(Clone, Copy, PartialEq)]
struct At {
    open: [f32; 2],
    turn: f32,
}

#[derive(Default)]
pub(crate) struct Pop {
    opening: Opening,
    /// From one list's size to the next one's.
    turn: Swell,
    places: Rc<Cell<Places>>,
    followers: Followers<At>,
    parts: Parts,
}

impl Pop {
    fn at(&self) -> At {
        At {
            open: self.opening.at(),
            turn: self.turn.value(),
        }
    }

    /// For the names and the ends of its rows.
    pub(crate) fn parts(&self) -> &Parts {
        &self.parts
    }

    fn follow(&self) {
        let at = self.at();
        let [to, now] = self.places.get().at(&at);
        self.parts.fit(now[2], to[2], NAMES);
        self.followers.at(&at);
    }

    /// Whether any of it can be seen.
    pub(crate) fn shown(&self) -> bool {
        self.opening.open() || self.opening.moving()
    }

    /// Another one takes its place, out of something else.
    pub(crate) fn restart(&mut self, reduced: bool) {
        *self = Self::default();
        self.open(false, reduced);
    }

    /// Whoever opens it by the keyboard has it at once. With reduced motion
    /// only its words come in.
    pub(crate) fn open(&mut self, at_once: bool, reduced: bool) {
        if at_once {
            self.opening.jump(true);
        } else if reduced {
            self.opening.step(true, Tick::NONE, true);
        }
        if at_once || reduced {
            // It has no size to come from.
            self.turn.step(true, 0., Tick::NONE, false);
        }
    }

    /// Another list takes its place, from the size that it has now.
    pub(crate) fn turn(&mut self) {
        let mut places = self.places.get();
        places.was = between(places.was, places.to, self.turn.value());
        self.places.set(places);
        self.turn = Swell::default();
        self.opening.reink();
    }

    /// What it holds is this large. Until that is known it is not to be seen.
    pub(crate) fn fits(&self, to: [f32; 4]) {
        let mut places = self.places.get();
        if places.to != to {
            places.to = to;
            self.places.set(places);
            self.follow();
        }
    }

    /// Follow what is asked for. True once it has gone, and its view can go too.
    pub(crate) fn poll(&mut self, open: bool, tx: &mut Tx, reduced: bool) -> bool {
        let (was, shown) = (self.at(), self.shown());
        let tick: Tick = (&*tx).into();
        let keys = tx.focus_visible();
        if open && !self.opening.open() {
            self.turn.step(true, 0., tick, false);
        }
        self.opening.step(open, tick, reduced);
        if shown || open {
            self.turn.step(true, speed::REVEAL, tick, !reduced && !keys);
        }
        if self.opening.moving() || self.turn.moving() && self.shown() {
            tx.wake_after(Duration::ZERO);
        }
        let at = self.at();
        if at != was {
            self.follow();
        }
        shown && !self.shown()
    }

    /// `ground` has its colour, edge and shadow. `inside` lies as it will be at
    /// `rest`, in a layer as large as the window.
    pub(crate) fn view(
        &self,
        window: (f32, f32),
        from: Option<[f32; 4]>,
        rest: [f32; 2],
        ground: El,
        inside: El,
    ) -> El {
        let mut places = self.places.get();
        // What it came out of may have gone before it has.
        places.from = from.unwrap_or(places.from);
        self.places.set(places);
        self.followers.clear();
        let (held, there) = (self.places.clone(), self.places.clone());
        Surface {
            followers: &self.followers,
            now: self.at(),
            window,
            corner: CORNER,
            size: |at: &At| at.open[0],
            ink: |at: &At| at.open[1],
            rect: move |at: &At| held.get().at(at)[1],
            // It rides with the left and the upper edge.
            place: move |at: &At| {
                let places = there.get();
                let [_, now] = places.at(at);
                [0, 1].map(|i| rest[i] + now[i] - places.to[i])
            },
            rest,
            soft: [0., FOOT],
        }
        .view(ground, inside)
    }
}
