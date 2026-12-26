//! A menu, or a small panel, that grows out of what was pressed. It is one
//! surface: a list that opens from a row of it takes its place, and it goes to
//! that one's size.

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::{BoolHandler, El, PointerButton, PointerEvent, Tx, el};

use super::opening::{Opening, Parts, Surface, between, there, uncovered};
use super::picture::Lists;
use super::rows::Rows;
use crate::State;
use crate::ui::motion::{Followers, Swell, Tick, speed};

pub(crate) const CORNER: f32 = 16.;
/// The side of what it starts as.
const SEED: f32 = 36.;

/// On its way out it has room for names down to this width, and its rows go into nothing
/// over this much above its lower edge.
const NAMES: f32 = 150.;
const FOOT: f32 = 14.;

/// What it grows out of, for a button or a cover at this place.
pub(crate) fn seed([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    // A row begins with its cover.
    let middle = if w > 3. * h { h * 0.5 } else { w * 0.5 };
    [x + middle - SEED * 0.5, y + (h - SEED) * 0.5, SEED, SEED]
}

/// The left edge of a panel of this size and place. One that would cover what it came out of
/// goes beside that, where the window has the room.
pub(crate) fn beside(panel: [f32; 4], from: [f32; 4], window: f32) -> f32 {
    let ([left, top, wide, high], [x, y, w, h]) = (panel, from);
    let covers = left < x + w && left + wide > x && top < y + h && top + high > y;
    let fits = |left: &f32| *left >= 8. && left + wide + 8. <= window;
    let places = covers.then_some([x + w, x - wide]);
    let place = places.into_iter().flatten().find(fits);
    place.unwrap_or(left)
}

/// The most that lies between the presses of a double click, as Rune counts them: to
/// each side, and all round for a finger.
pub(crate) const APART: f32 = 4.;
const FINGERS: f32 = 40.;

/// The presses of the pointer in the main window, counted in runs: a double click is one.
#[derive(Default)]
pub(crate) struct Presses {
    /// Where and when the last one went down.
    last: Cell<Option<(PointerButton, PointerEvent, f64)>>,
    first: Cell<Option<Instant>>,
    run: Cell<u64>,
    /// The run that brought what a menu shows now. A key has none.
    brought: Cell<Option<u64>>,
    /// What the button was for that the last one went down on.
    aimed: Cell<Option<u64>>,
}

impl Presses {
    /// The rest of the double click that opened a dialog is not an answer.
    pub(crate) fn opened(&self) {
        self.brought.set(Some(self.run.get()));
    }

    /// A key closed what they had opened, so the next one is for itself.
    pub(crate) fn closed(&self) {
        self.brought.set(None);
    }

    /// When a press was made, in seconds. The clock is that of the frame that takes it, so two
    /// presses can seem a frame further apart than they were. Without a window there is no other.
    fn time(&self, arrived: Option<Instant>, clock: f64) -> f64 {
        let Some(at) = arrived else { return clock };
        let first = self.first.get().unwrap_or(at);
        self.first.set(Some(first));
        at.saturating_duration_since(first).as_secs_f64()
    }

    fn down(&self, button: PointerButton, at: PointerEvent, now: f64, interval: f64) {
        let last = self.last.replace(Some((button, at, now)));
        let goes_on = last.is_some_and(|(before, was, then)| {
            let (x, y) = (at.window_x - was.window_x, at.window_y - was.window_y);
            let near = if at.touch() {
                x.hypot(y) <= FINGERS
            } else {
                x.abs().max(y.abs()) <= APART
            };
            near && before == button && was.touch() == at.touch() && now - then <= interval
        });
        if !goes_on {
            self.run.set(self.run.get() + 1);
        }
    }
}

/// Counts the presses for all of the window, also while a menu keeps them from the rest.
pub(crate) fn watch() -> El {
    el().key("presses")
        .absolute(0., 0.)
        .size(0., 0.)
        .modal_exempt(true)
        .on_any_press(|s: &mut State, button, at, tx| {
            crate::preferences::announcement::input(s, tx);
            let now = s.presses.time(tx.input_time(), tx.clock());
            s.presses.down(button, at, now, tx.double_click_interval());
            s.held.pressed();
            tx.live_only();
        })
}

/// What an entry does. An entry can come to lie where a menu was opened, or where
/// another list was. The rest of the double click that brought it is not for it. Any
/// other press is, however soon.
pub(crate) trait Entry {
    fn on_entry(self, act: impl Fn(&mut State, &mut Tx) + 'static) -> El;
}

impl Entry for El {
    fn on_entry(self, act: impl Fn(&mut State, &mut Tx) + 'static) -> El {
        self.on_press(move |s: &mut State, tx: &mut Tx| {
            if meant(s, tx) {
                act(s, tx);
            }
        })
    }
}

/// A button or a row that can come to be for something else while the pointer is down on it,
/// such as the place of the next song. The press is for what it was for when it began, or for
/// nothing. A key acts at once, and the focus stays on the place.
pub(crate) trait Aimed {
    fn on_aimed_press<T: Hash>(
        self,
        what: impl Fn(&State) -> T + 'static,
        act: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El;
}

impl Aimed for El {
    fn on_aimed_press<T: Hash>(
        self,
        what: impl Fn(&State) -> T + 'static,
        act: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let what = Rc::new(move |s: &State| {
            let mut hash = DefaultHasher::new();
            what(s).hash(&mut hash);
            Some(hash.finish())
        });
        let begins = what.clone();
        // Others may want to know of the same press, such as what reads a page ahead.
        self.chain_on_pressing_change_handler(BoolHandler::new(
            move |s: &mut State, pressed, tx: &mut Tx| {
                tx.live_only();
                if pressed {
                    s.presses.aimed.set(begins(s));
                }
            },
        ))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if tx.press_point().is_none() || s.presses.aimed.get() == what(s) {
                act(s, tx);
            }
        })
    }
}

pub(crate) fn meant(s: &State, tx: &Tx) -> bool {
    tx.press_point().is_none() || s.presses.brought.get() != Some(s.presses.run.get())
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
        [to, uncovered(self.from, to, at.open[0])]
    }
}

#[derive(Clone, Copy, PartialEq)]
struct At {
    open: [f32; 2],
    turn: f32,
}

impl At {
    /// It has the size of what is on it, and all of that shows.
    fn whole(&self) -> bool {
        self.open == [1.; 2] && self.turn >= 1.
    }
}

#[derive(Default)]
pub(crate) struct Pop {
    opening: Opening,
    /// From one list's size to the next one's.
    turn: Swell,
    places: Rc<Cell<Places>>,
    opener: Cell<Option<[f32; 4]>>,
    followers: Followers<At>,
    parts: Parts,
    rows: Rows,
    lists: Lists,
    /// It shows something else since its last view, and whether by the pointer.
    news: Cell<Option<bool>>,
    /// The one that was still leaving when this one was asked for.
    left: Option<Box<Self>>,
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
        let (at, places) = (self.at(), self.places.get());
        let [to, now] = places.at(&at);
        if self.opening.open() {
            // Names that can not be seen would take no presses.
            self.parts.all();
        } else {
            self.parts.fit(now[2], to[2], NAMES);
        }
        let ink = there(at.open[0]) * at.open[1];
        self.rows.reach(now, places.to, ink);
        self.followers.at(&at);
    }

    /// Where the control is that it hangs on, or was before that went.
    pub(crate) fn opener(&self, now: Option<[f32; 4]>) -> Option<[f32; 4]> {
        let at = now.or(self.opener.get());
        self.opener.set(at);
        at
    }

    /// Whether any of it can be seen.
    pub(crate) fn shown(&self) -> bool {
        self.opening.open() || self.opening.moving()
    }

    /// Another one takes its place, out of something else.
    pub(crate) fn restart(&mut self, reduced: bool) {
        let left = std::mem::take(self);
        self.left = left.shown().then(|| Box::new(left));
        self.open(false, reduced);
    }

    /// It is the one that was leaving, so it turns round where it is.
    pub(crate) fn resume(&mut self, reduced: bool) {
        if let Some(left) = self.left.take() {
            *self = *left;
            self.open(false, reduced);
        }
    }

    /// Whoever opens it by the keyboard has it at once. With reduced motion
    /// only its words come in.
    pub(crate) fn open(&mut self, at_once: bool, reduced: bool) {
        self.lists = Lists::default();
        self.rows = Rows::default();
        self.news.set(Some(!at_once));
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

    /// What it shows now came by a key.
    pub(crate) fn by_key(&self) {
        self.news.set(Some(false));
    }

    /// Another list takes its place, from the size that it has now.
    pub(crate) fn turn(&mut self) {
        self.news.set(Some(true));
        let mut places = self.places.get();
        places.was = between(places.was, places.to, self.turn.value());
        self.places.set(places);
        self.turn = Swell::default();
        self.rows = Rows::default();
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
        self.left = None;
        let (was, shown) = (self.at(), self.shown());
        let tick: Tick = (&*tx).into();
        if open && !self.opening.open() {
            self.turn.step(true, 0., tick, false);
        }
        self.opening.step(open, tick, reduced);
        if shown || open {
            self.turn.step(true, speed::REVEAL, tick, !reduced);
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
    /// `rest`, in a layer as large as the window. It is `open` until it was asked to go.
    ///
    /// On its way in the box grows under it, and each row shows once that is there. A press
    /// takes the entry that comes to lie there. On its way out nobody can press it, and it
    /// rides with the box, which covers it again.
    pub(crate) fn view(
        &self,
        presses: &Presses,
        open: bool,
        window: (f32, f32),
        (from, rest): (Option<[f32; 4]>, [f32; 2]),
        ground: El,
        mut inside: El,
    ) -> El {
        if let Some(by_pointer) = self.news.take() {
            presses.brought.set(by_pointer.then(|| presses.run.get()));
        }
        let mut places = self.places.get();
        // What it came out of may have gone before it has.
        places.from = from.unwrap_or(places.from);
        self.places.set(places);
        self.followers.clear();
        self.follow();
        let (held, there) = (self.places.clone(), self.places.clone());
        let now = self.at();
        if open {
            self.lists.watch(&mut inside);
            if !now.whole() {
                self.rows.show(&mut inside);
            }
        } else {
            self.lists.follow(&mut inside);
        }
        let surface = Surface {
            followers: &self.followers,
            now,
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
        };
        if open {
            surface.there(ground, inside)
        } else {
            surface.view(ground, inside)
        }
    }
}

/// The time that counts is that of the press. The frames that take these two are 507 ms apart.
#[cfg(test)]
#[test]
fn a_double_click_is_timed_by_its_presses_and_not_by_their_frames() {
    let start = Instant::now();
    for (second, frame, goes_on) in [(507, 0.52, true), (622, 0.6267, false)] {
        let presses = Presses::default();
        let runs = [(12, 0.0133), (second, frame)].map(|(ms, clock)| {
            let arrived = start + Duration::from_millis(ms);
            let now = presses.time(Some(arrived), clock);
            presses.down(PointerButton::Primary, PointerEvent::default(), now, 0.5);
            presses.run.get()
        });
        assert_eq!(runs[0] == runs[1], goes_on, "the second at {second} ms");
    }
}
