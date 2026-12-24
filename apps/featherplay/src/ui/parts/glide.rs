//! A list whose order changes. What was in sight goes from its old place to
//! its new one, and what is new comes in once the others have made room.
//! Nothing is laid out for it: each is drawn beside where it already is.
use std::collections::{HashMap, HashSet};

use rune::{El, Live};

use crate::ui::motion::{Swell, Tick, speed};

/// Where each of them stands in the window, by name.
pub(crate) type Places = HashMap<String, [f32; 2]>;

/// How far the others have come when what is new begins to show.
const ROOM: f32 = 0.75;

pub(crate) struct Glide {
    way: Swell,
    from: HashMap<String, (Live<[f32; 2]>, [f32; 2])>,
    ink: Swell,
    shows: Live<f32>,
    new: HashSet<String>,
    out: Swell,
    fades: Live<f32>,
    leaving: HashSet<String>,
}

impl Default for Glide {
    fn default() -> Self {
        Self {
            way: Swell::default(),
            from: HashMap::new(),
            ink: Swell::default(),
            shows: Live::new(1.),
            new: HashSet::new(),
            out: Swell::default(),
            fades: Live::new(1.),
            leaving: HashSet::new(),
        }
    }
}

impl Glide {
    fn left(&self, name: &str) -> [f32; 2] {
        let left = 1. - self.way.value();
        self.from
            .get(name)
            .map_or([0.; 2], |(_, d)| d.map(|d| d * left))
    }

    /// The same list in another order. One that is still on its way goes on
    /// from where it is.
    pub(crate) fn go(&mut self, old: &Places, new: &Places) {
        let mut from = HashMap::new();
        let mut fresh = HashSet::new();
        for (name, to) in new {
            let Some(at) = old.get(name) else {
                fresh.insert(name.clone());
                continue;
            };
            let left = self.left(name);
            let by = [at[0] - to[0] + left[0], at[1] - to[1] + left[1]];
            if by != [0.; 2] {
                from.insert(name.clone(), (Live::new(by), by));
            }
        }
        self.way.step(from.is_empty(), 0., Tick::NONE, false);
        self.ink.step(fresh.is_empty(), 0., Tick::NONE, false);
        self.shows.set(self.ink.value());
        (self.from, self.new) = (from, fresh);
    }

    /// These go out before the others take their places.
    pub(crate) fn leave(&mut self, names: impl IntoIterator<Item = String>) {
        self.leaving.extend(names);
        self.out.step(false, 0., Tick::NONE, false);
        self.fades.set(1.);
    }

    pub(crate) fn leaves(&self, name: &str) -> bool {
        self.leaving.contains(name)
    }

    pub(crate) fn moving(&self) -> bool {
        !(self.leaving.is_empty() && self.from.is_empty() && self.new.is_empty())
    }

    /// What was to leave stays after all.
    pub(crate) fn keep(&mut self) {
        self.leaving.clear();
    }

    pub(crate) fn on(&self, name: &str, el: El) -> El {
        if self.leaving.contains(name) {
            el.live_opacity(&self.fades)
        } else if self.new.contains(name) {
            el.live_opacity(&self.shows)
        } else if let Some((offset, _)) = self.from.get(name) {
            el.live_offset(offset)
        } else {
            el
        }
    }

    /// Whether something still moves, and what has gone out by now.
    pub(crate) fn step(&mut self, tick: Tick, still: bool, reduced: bool) -> (bool, Vec<String>) {
        let mut moving = false;
        let mut gone = Vec::new();
        if !self.leaving.is_empty() {
            self.out.step(true, speed::TOUCH, tick, !still);
            self.fades.set(1. - self.out.value());
            if self.out.moving() {
                moving = true;
            } else {
                gone = self.leaving.drain().collect();
            }
        }
        if self.from.is_empty() && self.new.is_empty() {
            return (moving, gone);
        }
        if !self.way.open() || self.way.moving() {
            self.way.step(true, speed::MOVE, tick, !still && !reduced);
            let left = 1. - self.way.value();
            for (offset, by) in self.from.values() {
                offset.set(by.map(|d| d * left));
            }
        }
        if self.way.value() >= ROOM {
            self.ink.step(true, speed::MARK, tick, !still);
            self.shows.set(self.ink.value());
        }
        let rests = |swell: Swell| swell.open() && !swell.moving();
        if rests(self.way) && rests(self.ink) {
            self.from.clear();
            self.new.clear();
        } else {
            moving = true;
        }
        (moving, gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(names: &[&str]) -> Places {
        let at = |(i, name): (usize, &&str)| ((*name).to_owned(), [0., i as f32 * 40.]);
        names.iter().enumerate().map(at).collect()
    }

    /// Where a row is drawn never jumps, also when the order changes again
    /// half-way, and everything rests where the list has it.
    #[test]
    fn a_row_goes_on_from_where_it_is_drawn() {
        let mut glide = Glide::default();
        let lists = [places(&["a", "b", "c"]), places(&["b", "c", "d"])];
        let drawn = |glide: &Glide, list: &Places, name: &str| list[name][1] + glide.left(name)[1];
        let mut now = 0.;
        let mut last = drawn(&glide, &lists[0], "c");
        glide.go(&lists[0], &lists[1]);
        for frame in 0..60 {
            let list = &lists[usize::from(frame < 6)];
            if frame == 6 {
                assert!(last > 40. && last < 80., "half-way: {last}");
                glide.go(&lists[1], &lists[0]);
            }
            now += 1. / 120.;
            glide.step(Tick { now, frame }, false, false);
            let at = drawn(&glide, list, "c");
            assert!(
                (at - last).abs() < 12.,
                "from {last} to {at} in frame {frame}"
            );
            last = at;
        }
        assert_eq!(last, 80.);
        assert!(glide.from.is_empty() && glide.new.is_empty());
    }
}
