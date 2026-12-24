//! How the card comes out from behind the bar, how the next message takes the last one's
//! place on it, and how it goes back.

use std::cell::Cell;
use std::rc::Rc;

use super::{Id, Message};
use crate::ui::motion::{Followers, Swell, Tick, Trail, speed};

/// A part has arrived by then, whatever is left of its way.
const ARRIVED: f32 = 0.6;
const THERE: f32 = 10.;
/// What the last message had on the card is gone by then.
const LEFT: f32 = 0.16;
/// How far behind the bar the card begins, and how far back it goes. It is this much
/// smaller there.
const COMES: [f32; 2] = [44., 0.06];
const GOES: [f32; 2] = [36., 0.04];
/// From here on the ground has all of its ink.
const GROUND: f32 = 0.45;
/// What lies on it has its ink from here on, in this much of the way: as it comes, and
/// as it goes.
const WORDS: [[f32; 2]; 2] = [[0.15, 0.3], [GROUND, 0.4]];

/// Of a critically damped spring from rest, after this many seconds.
fn sprung(time: f32, omega: f32) -> f32 {
    let t = omega * time.max(0.);
    1. - (1. + t) * (-t).exp()
}

/// What a card has on it, in the order it is drawn in.
#[derive(Clone, Copy)]
pub(super) enum Part {
    Cover,
    Thing,
    Event,
    Acts,
    /// The tick, or the ring of what is not done yet.
    Mark,
}

const PARTS: [Part; 5] = [
    Part::Cover,
    Part::Thing,
    Part::Event,
    Part::Acts,
    Part::Mark,
];

/// How long one of them is there, and whether it took another one's place.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Arrival {
    age: f32,
    next: bool,
}

impl Default for Arrival {
    fn default() -> Self {
        Self {
            age: THERE,
            next: false,
        }
    }
}

impl Arrival {
    fn ink(self, part: Part) -> f32 {
        let wait = match (self.next, part) {
            (true, Part::Cover | Part::Mark) => 0.,
            // The last words are gone before these can be read.
            (true, _) => 0.045,
            // They come with the card.
            (false, Part::Cover | Part::Acts | Part::Mark) => return 1.,
            (false, _) => 0.03,
        };
        sprung(self.age - wait, speed::MARK)
    }

    fn way(self, part: Part) -> [f32; 2] {
        let left = 1. - self.ink(part);
        match (self.next, part) {
            (true, Part::Cover) => [0., 14. * left],
            (true, Part::Thing | Part::Event) => [0., 8. * left],
            (false, Part::Thing | Part::Event) => [-6. * left, 0.],
            _ => [0.; 2],
        }
    }
}

/// Everything that moves without a new view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Moves {
    shown: f32,
    depth: [f32; 2],
    pub size: [f32; 2],
    lift: f32,
    /// How much of a long work is done.
    ring: f32,
    parts: [Arrival; 5],
    /// The ink the last message's had when they had to go, how far they were from their
    /// place, and since when.
    left: [(f32, f32); 5],
    turned: f32,
    /// How far its tick, its covers and its ring had got.
    stood: ([f32; 2], f32, f32),
}

impl Moves {
    pub fn down(&self) -> f32 {
        self.depth[0] * (1. - self.shown) - self.lift
    }

    pub fn scale(&self) -> f32 {
        1. - self.depth[1] * (1. - self.shown)
    }

    pub fn ground(&self) -> f32 {
        (self.shown / GROUND).clamp(0., 1.)
    }

    /// The page never shows through words that go: they do before the ground fades.
    pub fn words(&self) -> f32 {
        let [from, over] = WORDS[usize::from(self.depth != COMES)];
        ((self.shown - from) / over).clamp(0., 1.)
    }

    pub fn ink(&self, part: Part, last: bool) -> f32 {
        let i = part as usize;
        if last {
            self.left[i].0 * (1. - sprung(self.turned, speed::TOUCH))
        } else {
            self.parts[i].ink(part)
        }
    }

    pub fn way(&self, part: Part, last: bool) -> [f32; 2] {
        let i = part as usize;
        if !last {
            return self.parts[i].way(part);
        }
        let up = match part {
            Part::Acts | Part::Mark => 0.,
            _ => 8.,
        };
        let gone = sprung(self.turned, speed::TOUCH);
        [0., self.left[i].1 * (1. - gone) - up * gone]
    }

    /// How far a ring is filled.
    pub fn ring(&self, last: bool) -> f32 {
        if last { self.stood.2 } else { self.ring }
    }

    /// How far the covers behind the first have come out.
    pub fn spread(&self, last: bool) -> f32 {
        if last {
            return self.stood.1;
        }
        let cover = self.parts[Part::Cover as usize];
        let wait = if cover.next { 0.06 } else { 0.12 };
        sprung(cover.age - wait, speed::MOVE)
    }

    /// The tick's size, and how much of it is drawn.
    pub fn tick(&self, last: bool) -> [f32; 2] {
        if last {
            return self.stood.0;
        }
        let mark = self.parts[Part::Mark as usize];
        let [grows, draws] = if mark.next {
            [0.06, 0.13]
        } else {
            [0.15, 0.23]
        };
        [
            sprung(mark.age - grows, speed::MARK),
            sprung(mark.age - draws, speed::MOVE),
        ]
    }
}

#[derive(Clone)]
pub(super) struct Scene {
    pub id: Id,
    pub message: Rc<Message>,
}

/// The card that is drawn.
#[derive(Default)]
pub(super) struct Stage {
    pub now: Option<Scene>,
    /// What it said before, until that has gone.
    pub before: Option<Scene>,
    /// It is there to be used, and not on its way out.
    pub open: bool,
    moves: Moves,
    shown: Swell,
    /// The view sets it too, when the window has another size.
    size: Cell<[Trail; 2]>,
    /// How far above its place at the bar it stands.
    lift: Trail,
    ring: Trail,
    last: f64,
    fresh: bool,
    pub followers: Followers<Moves>,
}

impl Stage {
    pub fn shows(&self) -> Option<Id> {
        self.now.as_ref().filter(|_| self.open).map(|now| now.id)
    }

    pub fn moves(&self) -> Moves {
        Moves {
            size: self.size.get().map(Trail::value),
            lift: self.lift.value(),
            ..self.moves
        }
    }

    pub fn moving(&self) -> bool {
        self.shown.moving()
            || self.ring.moving()
            || self.lift.moving()
            || self.before.is_some()
            || self.size.get().iter().any(|side| side.moving())
            || self.moves.parts.iter().any(|part| part.age < THERE)
    }

    pub fn lift(&mut self, to: f32, now: f64) {
        if self.now.is_none() {
            self.lift.jump(to);
        } else if self.lift.goal() != to {
            self.lift.go(to, speed::MOVE, now);
        }
    }

    /// Without movement, for a window that has another size.
    pub fn fit(&self, size: [f32; 2]) {
        self.size.set(size.map(Trail::at));
    }

    pub fn leave(&mut self) -> bool {
        let was = std::mem::take(&mut self.open);
        if was && !self.shown.moving() {
            self.moves.depth = GOES;
        }
        was
    }

    /// The same message with other words, such as a number that goes on.
    pub fn change(&mut self, message: Rc<Message>, size: [f32; 2], now: f64) -> bool {
        let Some(scene) = &mut self.now else {
            return false;
        };
        if Rc::ptr_eq(&scene.message, &message) {
            return false;
        }
        scene.message = message;
        self.resize(size, now);
        true
    }

    fn resize(&mut self, size: [f32; 2], now: f64) {
        let mut sides = self.size.get();
        for (side, to) in sides.iter_mut().zip(size) {
            side.go(to, speed::MARK, now);
        }
        self.size.set(sides);
        if let Some(share) = self.now.as_ref().and_then(|scene| scene.message.share()) {
            self.ring.go(share, speed::MOVE, now);
        }
    }

    pub fn take(&mut self, next: Scene, size: [f32; 2], now: f64) {
        let share = next.message.share();
        let last = self.now.replace(next);
        self.open = true;
        (self.last, self.fresh) = (now, true);
        let Some(last) = last else {
            self.moves = Moves {
                depth: COMES,
                parts: [Arrival {
                    age: 0.,
                    next: false,
                }; 5],
                ..Moves::default()
            };
            self.before = None;
            self.fit(size);
            self.ring.jump(share.unwrap_or(0.));
            return;
        };
        let kept = self
            .now
            .as_ref()
            .map(|now| now.message.keeps(&last.message));
        let kept = kept.unwrap_or_default();
        let moves = &mut self.moves;
        let ink = PARTS.map(|part| moves.ink(part, false));
        let gone = PARTS.map(|part| moves.ink(part, true));
        let stood = (moves.tick(false), moves.spread(false), moves.ring);
        // Of several in quick order the one that can be read goes, and not one that had
        // hardly come.
        let thing = Part::Thing as usize;
        let older = self.before.is_some() && !kept[thing] && gone[thing] > ink[thing];
        for (i, part) in PARTS.into_iter().enumerate() {
            moves.left[i] = if older {
                (gone[i], moves.way(part, true)[1])
            } else if kept[i] {
                (0., 0.)
            } else {
                (ink[i], moves.way(part, false)[1])
            };
        }
        for (part, _) in moves.parts.iter_mut().zip(kept).filter(|(_, kept)| !kept) {
            *part = Arrival {
                age: 0.,
                next: true,
            };
        }
        moves.turned = 0.;
        if !older {
            moves.stood = stood;
            self.before = Some(last);
        }
        if self.ring.moving() || share.is_some() {
            self.ring.jump(share.unwrap_or(0.));
        }
        self.resize(size, now);
    }

    /// Whether something has gone that the view still has.
    pub fn step(&mut self, tick: Tick, travel: bool) -> bool {
        let mut time = (tick.now - self.last).max(0.) as f32;
        self.last = tick.now;
        if time > 0. && std::mem::take(&mut self.fresh) {
            // The frame that started it may have been a long one.
            time = time.min(1. / 60.);
        }
        let omega = if self.open {
            speed::REVEAL
        } else {
            speed::CLOSE
        };
        self.shown.step(self.open, omega, tick, travel);
        let moves = &mut self.moves;
        moves.shown = self.shown.value();
        for part in &mut moves.parts {
            part.age += time;
            if part.age >= ARRIVED || !travel {
                part.age = THERE;
            }
        }
        moves.turned += time;
        let mut sides = self.size.get();
        for side in &mut sides {
            if !travel {
                side.jump(side.goal());
            } else if side.goal() >= side.value() || moves.turned > 0.05 {
                side.step(tick.now);
            } else {
                // It waits for the words that need the room.
                side.push(0., tick.now);
            }
        }
        self.size.set(sides);
        for trail in [&mut self.ring, &mut self.lift] {
            if travel {
                trail.step(tick.now);
            } else {
                trail.jump(trail.goal());
            }
        }
        moves.ring = self.ring.value();
        let mut gone = false;
        if self.before.is_some() && (moves.turned > LEFT || !travel) {
            self.before = None;
            gone = true;
        }
        if !self.open && !self.shown.moving() && self.now.is_some() {
            (self.now, self.before) = (None, None);
            self.moves = Moves::default();
            gone = true;
        }
        gone
    }
}
