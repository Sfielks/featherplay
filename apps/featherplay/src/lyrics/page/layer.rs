//! One song in all its places: what is lit, where the page stands and how far
//! each set of words is drawn.
use rune::{Color, Easing, Live, Tx};

use super::place::{HOLD, Kind, Layout, Place};
use super::plan::{Stop, TRAVEL, What};
use super::sets::{Share, Turn};
use super::travel::Trips;
use super::{Body, Inks, Stage, song, viewport, word};
use crate::ui::motion::Motion;

const SMALL: f32 = 0.93;
/// A line farther away than this share of the height is not travelled to: the
/// words dissolve and arrive from a little way off.
const FAR: f64 = 0.6;
const NEAR: f64 = 56.;
const ARRIVES: f64 = 320.;
/// Lines built above and below what is seen, as a share of the height.
const SPARE: f32 = 0.4;
/// The dots fill in steps this far apart, too small to be seen one by one.
const DOT: f64 = 100.;

/// A value on its way between two others, in ms of the frame clock.
#[derive(Clone, Copy)]
pub(super) struct Fade {
    pub from: f32,
    pub to: f32,
    pub start: f64,
    pub time: f64,
    pub curve: Easing,
}

impl Fade {
    const DONE: Self = Self {
        from: 1.,
        to: 1.,
        start: 0.,
        time: 0.,
        curve: Easing::Linear,
    };

    pub fn at(&self, now: f64) -> f32 {
        if self.over(now) {
            return self.to;
        }
        let k = ((now - self.start) / self.time).clamp(0., 1.);
        self.from + (self.to - self.from) * self.curve.eval(k as f32)
    }

    pub fn over(&self, now: f64) -> bool {
        now >= self.start + self.time
    }
}

/// The words leave, and arrive somewhere else.
#[derive(Clone, Copy)]
pub(super) enum Dissolve {
    Out(Fade),
    In(Fade),
}

pub(super) struct Lives {
    pub ink: Vec<Live<Color>>,
    /// What a sung row leaves of its own ink.
    pub rest: Vec<Live<f32>>,
    pub second: [Live<Color>; 2],
    pub scale: Live<f32>,
    pub shift: Live<[f32; 2]>,
}

/// The words in one place.
pub(super) struct Set {
    pub id: u32,
    pub place: Place,
    pub layout: Layout,
    pub lives: Vec<Lives>,
    pub alpha: Live<f32>,
    pub share: Share,
    pub y: f64,
    /// What the viewport was last told.
    pub sent: Option<f64>,
    pub key: String,
    pub trips: Trips,
    pub trailing: bool,
    pub dissolve: Option<Dissolve>,
    /// The blocks that are built.
    pub built: std::ops::Range<usize>,
    pub runs: Vec<word::Run>,
    pub pools: Vec<word::Pool>,
    /// From the place before, while the same rows move to another.
    pub slide: Option<[f32; 2]>,
    pub slid: Live<[f32; 2]>,
}

/// What is sung now.
#[derive(Default, PartialEq, Clone, Debug)]
pub(super) struct Lit {
    /// The last stop that was entered.
    pub stop: Option<usize>,
    pub lines: Vec<usize>,
    pub gap: Option<usize>,
    /// The last line that began.
    pub lead: Option<usize>,
}

/// One song in all its places.
pub(super) struct Layer {
    pub body: Body,
    pub plan: Vec<Stop>,
    pub lit: Lit,
    /// The same a poll ago, kept for its memory.
    before: Lit,
    pub sets: Vec<Set>,
    pub turn: Option<(Turn, bool)>,
    pub fade: Fade,
    pub dots: [Live<f32>; 3],
    /// Bars that say the words are on their way, after a moment.
    pub bars: (f64, Live<f32>),
}

impl Set {
    pub fn new(body: &Body, place: Place, extras: [bool; 2], ids: &mut u32) -> Self {
        *ids = ids.wrapping_add(1);
        let mut set = Self {
            id: *ids,
            place,
            layout: Layout {
                blocks: Vec::new(),
                total: 0.,
            },
            lives: Vec::new(),
            alpha: Live::new(0.),
            share: Share::default(),
            y: 0.,
            sent: None,
            key: viewport(*ids),
            trips: Trips::default(),
            trailing: false,
            dissolve: None,
            built: 0..0,
            runs: Vec::new(),
            pools: Vec::new(),
            slide: None,
            slid: Live::new([0.; 2]),
        };
        set.lay(body, extras);
        set
    }

    pub fn lay(&mut self, body: &Body, [romanized, translated]: [bool; 2]) {
        let Some(words) = body.words() else { return };
        self.layout = Layout::new(words, &self.place, romanized, translated);
        self.lives = self
            .layout
            .blocks
            .iter()
            .map(|block| Lives {
                ink: block
                    .words
                    .list
                    .iter()
                    .map(|_| Live::new(Color::TRANSPARENT))
                    .collect(),
                rest: block.words.list.iter().map(|_| Live::new(1.)).collect(),
                second: [0, 1].map(|_| Live::new(Color::TRANSPARENT)),
                scale: Live::new(1.),
                shift: Live::new([0.; 2]),
            })
            .collect();
        self.runs.clear();
        self.pools.clear();
        self.built = 0..0;
    }

    pub fn stop(&mut self) {
        self.trips.clear();
        self.dissolve = None;
        self.level();
    }

    /// No line trails any more.
    pub fn level(&mut self) {
        if std::mem::take(&mut self.trailing) {
            for live in &self.lives {
                live.shift.set([0.; 2]);
            }
        }
    }

    pub fn jump(&mut self, to: f64) {
        self.stop();
        self.y = to;
    }

    /// Put the page at `to` by the moment `time` has passed.
    pub fn travel(&mut self, clock: f64, time: f64, to: f64, reduced: bool) {
        let heading = match self.dissolve {
            // The words are on their way out: they arrive at the right place.
            Some(Dissolve::Out(_)) => return,
            _ => self.trips.target().unwrap_or(self.y),
        };
        if (to - heading).abs() < 1. {
            return;
        }
        if reduced || (to - self.y).abs() > f64::from(self.place.h) * FAR {
            self.dissolve = Some(Dissolve::Out(Fade {
                from: 1.,
                to: 0.,
                start: clock,
                time: 90.,
                curve: Easing::Linear,
            }));
        } else {
            self.trips.go(clock, time, self.y, to);
        }
    }

    /// Whether the lines that will be seen are built, and if not, build them.
    pub fn reach(&mut self) -> bool {
        let h = self.place.h;
        let ends = [self.y, self.trips.target().unwrap_or(self.y)].map(|y| y as f32);
        let (top, bottom) = (ends[0].min(ends[1]), ends[0].max(ends[1]) + h);
        let need = self.layout.between(top, bottom);
        if self.built.start <= need.start && need.end <= self.built.end && !self.built.is_empty() {
            return false;
        }
        let built = self.layout.between(top - h * SPARE, bottom + h * SPARE);
        let changed = built != self.built;
        self.built = built;
        changed
    }
}

impl Layer {
    pub fn new(body: Body, speed: f64, clock: f64) -> Self {
        let mut layer = Self {
            body,
            plan: Vec::new(),
            lit: Lit::default(),
            before: Lit::default(),
            sets: Vec::new(),
            turn: None,
            fade: Fade::DONE,
            dots: [0, 1, 2].map(|_| Live::new(0.34)),
            bars: (clock, Live::new(0.)),
        };
        layer.plan = layer.plan(speed);
        layer
    }

    pub fn plan(&self, speed: f64) -> Vec<Stop> {
        self.body.words().map_or_else(Vec::new, |w| w.plan(speed))
    }

    /// One set, whole, where it belongs.
    pub fn snap(&mut self, stage: &Stage, extras: [bool; 2], ids: &mut u32) {
        let last = self.sets.pop();
        let mut set = match last.filter(|s| s.place == stage.place) {
            Some(set) => set,
            None => Set::new(&self.body, stage.place, extras, ids),
        };
        set.share = Share::FULL;
        set.slide = None;
        set.slid.snap([0.; 2]);
        self.sets = vec![set];
        self.turn = None;
    }

    /// Lay every set out anew. The line that is read keeps its height.
    pub fn relay(&mut self, stage: &Stage, extras: [bool; 2], inks: &Inks) {
        let lead = Kind::Line(self.lit.lead.unwrap_or(0));
        for set in &mut self.sets {
            let before = set.layout.find(lead).map(|i| set.layout.blocks[i].y);
            set.lay(&self.body, extras);
            set.stop();
            let after = set.layout.find(lead).map(|i| set.layout.blocks[i].y);
            if let Some((a, b)) = before.zip(after) {
                let end = f64::from(set.layout.end(set.place.h));
                set.y = (set.y + f64::from(b - a)).clamp(0., end);
            }
        }
        self.tone(inks, stage, true);
    }

    pub fn move_all(&mut self, stage: &Stage, extras: [bool; 2], inks: &Inks) {
        if let Some(mut set) = self.sets.pop() {
            set.place = stage.place;
            set.share = Share::FULL;
            set.slide = None;
            set.slid.snap([0.; 2]);
            self.sets = vec![set];
        }
        self.turn = None;
        self.relay(stage, extras, inks);
    }

    /// The words go to another place, as far as `drive` has.
    pub fn change(
        &mut self,
        stage: &Stage,
        drive: Motion,
        own: bool,
        extras: [bool; 2],
        ids: &mut u32,
    ) {
        let place = stage.place;
        let found = self.sets.iter().position(|s| s.place == place);
        let set = if let Some(i) = found {
            // A press back takes over the words that are still there.
            self.sets.remove(i)
        } else if let Some(i) = self.sets.iter().position(|s| s.place.same_rows(&place)) {
            let mut set = self.sets.remove(i);
            let [x, y] = set.slid.get();
            set.slide =
                (!stage.reduced).then_some([set.place.x + x - place.x, set.place.y + y - place.y]);
            set.place = place;
            // The height decides where the lines begin.
            let shares = set.share;
            let (runs, pools) = (
                std::mem::take(&mut set.runs),
                std::mem::take(&mut set.pools),
            );
            let lead = Kind::Line(self.lit.lead.unwrap_or(0));
            let before = set.layout.find(lead).map(|i| set.layout.blocks[i].y);
            set.layout = match self.body.words() {
                Some(words) => Layout::new(words, &place, extras[0], extras[1]),
                None => set.layout,
            };
            (set.runs, set.pools) = (runs, pools);
            set.share = shares;
            set.built = 0..0;
            set.stop();
            let after = set.layout.find(lead).map(|i| set.layout.blocks[i].y);
            if let Some((a, b)) = before.zip(after) {
                set.y = (set.y + f64::from(b - a)).max(0.);
            }
            set
        } else {
            let mut set = Set::new(&self.body, place, extras, ids);
            // Someone reading ahead goes on at the same line.
            if let Some(last) = self.sets.last() {
                let y = last.y as f32 + last.place.h * HOLD;
                let i = last.layout.blocks.partition_point(|b| b.y + b.h <= y);
                if i < set.layout.blocks.len() {
                    set.y = set.layout.offset(i, place.h, HOLD);
                }
            }
            set
        };
        self.sets.push(set);
        let last = self.sets.len() - 1;
        let shares = self.sets.iter_mut().enumerate();
        let shares = shares.map(|(i, s)| (i == last, &mut s.share));
        self.turn = Some((Turn::new(drive, shares), own));
    }

    /// How much every set shows. Whether one has gone.
    pub fn shares(&mut self, [window, own]: [Motion; 2], reduced: bool) -> bool {
        let Some((turn, rides_own)) = &self.turn else {
            return false;
        };
        let drive = if *rides_own { own } else { window };
        if !drive.moving() {
            self.turn = None;
            let last = self.sets.pop();
            let gone = !self.sets.is_empty();
            self.sets.clear();
            self.sets.extend(last);
            for set in &mut self.sets {
                set.share = Share::FULL;
                set.slide = None;
                set.slid.snap([0.; 2]);
            }
            return gone;
        }
        // The whole side leaves: every set goes with it as it is.
        if !turn.follows(drive) {
            return false;
        }
        let last = self.sets.len() - 1;
        for (i, set) in self.sets.iter_mut().enumerate() {
            turn.draw(drive, i == last, &mut set.share);
            if let Some([x, y]) = set.slide.filter(|_| !reduced) {
                let left = 1. - turn.way(drive);
                set.slid.snap([x * left, y * left]);
            }
        }
        false
    }

    /// Whether something lit up or went out, and whether the page may have to move.
    pub fn light(&mut self, now: f64) -> (bool, bool) {
        std::mem::swap(&mut self.lit, &mut self.before);
        self.lit.lines.clear();
        (self.lit.stop, self.lit.gap, self.lit.lead) = (None, None, None);
        for (n, stop) in self.plan.iter().enumerate() {
            if stop.enter > now {
                continue;
            }
            self.lit.stop = Some(n);
            match stop.what {
                What::Line(i) => {
                    self.lit.lead = Some(i);
                    if now < stop.leave {
                        self.lit.lines.push(i);
                    }
                }
                What::Gap(i) if now < stop.leave => self.lit.gap = Some(i),
                What::Gap(_) => {}
            }
        }
        (self.lit != self.before, self.lit.stop != self.before.stop)
    }

    /// Every line in the ink it has now, and the light in those that are sung.
    pub fn tone(&mut self, inks: &Inks, stage: &Stage, at_once: bool) {
        let Some(words) = self.body.words() else {
            return;
        };
        let light = words.by_word;
        for set in &mut self.sets {
            for (block, lives) in set.layout.blocks.iter().zip(&set.lives) {
                let Kind::Line(i) = block.kind else { continue };
                let on = self.lit.lines.contains(&i);
                let sung = !on && self.lit.lead.is_some_and(|lead| i <= lead);
                let ink = match (words.timed, on, sung) {
                    (false, ..) => inks.voice,
                    (_, true, _) if light => inks.line,
                    (_, true, _) => inks.voice,
                    (_, _, true) => inks.sung,
                    _ => inks.ahead,
                };
                let lit = set.runs.iter().any(|r| r.line == i);
                for (live, rest) in lives.ink.iter().zip(&lives.rest) {
                    if at_once {
                        live.snap(ink);
                    } else if !(on && lit) {
                        live.set(ink);
                    }
                    if !on {
                        rest.set(1.);
                    }
                }
                let second = if sung { inks.second_sung } else { inks.second };
                let first = if on { inks.line } else { second };
                let small = words.timed && stage.effects && !on;
                let scale = if small { SMALL } else { 1. };
                for (live, ink) in lives.second.iter().zip([first, second]) {
                    if at_once {
                        live.snap(ink)
                    } else {
                        live.set(ink)
                    };
                }
                if at_once {
                    lives.scale.snap(scale)
                } else {
                    lives.scale.set(scale)
                };
            }
            if !light {
                continue;
            }
            set.runs.retain(|r| self.lit.lines.contains(&r.line));
            if at_once {
                set.runs.iter().for_each(word::Run::forget);
            }
            set.pools.retain(|p| self.lit.lines.contains(&p.line));
            for &i in &self.lit.lines {
                let verse = &words.verses[i];
                if verse.parts.is_empty() || set.runs.iter().any(|r| r.line == i) {
                    continue;
                }
                let Some(at) = set.layout.find(Kind::Line(i)) else {
                    continue;
                };
                let rows = &set.layout.blocks[at].words;
                let (runs, pools) = word::light(
                    (i, at),
                    verse,
                    rows,
                    set.place.inner(),
                    song::face(rows.size, true, verse.script),
                    &set.lives[at].rest,
                    verse.script == song::Script::Right,
                );
                set.runs.extend(runs);
                if stage.effects && !stage.reduced {
                    set.pools.extend(pools);
                }
            }
        }
    }

    /// The stop the page stands at: a line that is read where it stands
    /// doesn't move it.
    pub fn spot(&self, now: f64) -> Option<&Stop> {
        let on = self.plan.iter().rev().find(|s| s.enter <= now && !s.stay);
        on.or(self.plan.first())
    }

    pub fn block(set: &Set, stop: &Stop) -> Option<usize> {
        set.layout.find(match stop.what {
            What::Line(i) => Kind::Line(i),
            What::Gap(i) => Kind::Gap(i),
        })
    }

    pub fn hold(&self, set: &Set, now: f64) -> f64 {
        let block = self.spot(now).and_then(|stop| Self::block(set, stop));
        block.map_or(0., |i| set.layout.offset(i, set.place.h, HOLD))
    }

    /// Where the page turns to with reduced motion: nowhere while the line that
    /// is sung can still be read, else to a place with room for more.
    pub fn turn_to(&self, set: &Set) -> Option<f64> {
        let block = Self::block(set, self.plan.get(self.lit.stop?)?)?;
        let h = set.place.h;
        let b = &set.layout.blocks[block];
        let y = b.y - set.y as f32;
        (y < 40. || y + b.h > h * 0.74).then(|| set.layout.offset(block, h, 0.16))
    }

    /// Send the page to where the song is.
    pub fn go(&mut self, stage: &Stage, clock: f64, at_once: bool) {
        if self.plan.is_empty() {
            return;
        }
        let now = stage.position_ms / stage.speed;
        let time = self.spot(now).map_or(TRAVEL, |stop| {
            let left = stop.by - now;
            if left > 0. && stop.go <= now + 60. && left <= 600. {
                left.max(200.)
            } else {
                TRAVEL
            }
        });
        let ends: Vec<_> = self
            .sets
            .iter()
            .map(|set| {
                if stage.reduced && !at_once {
                    self.turn_to(set)
                } else {
                    Some(self.hold(set, now))
                }
            })
            .collect();
        let last = self.sets.len() - 1;
        for (i, (set, to)) in self.sets.iter_mut().zip(ends).enumerate() {
            let Some(to) = to else { continue };
            // A set that comes in stands where it belongs from its first frame.
            if at_once || i == last && set.share.now == 0. {
                set.jump(to);
            } else {
                set.travel(clock, time, to, stage.reduced);
            }
        }
    }

    /// Move the page along. Whether there is more to come.
    pub fn step(&mut self, stage: &Stage, clock: f64, tx: &mut Tx) -> bool {
        let now = stage.position_ms / stage.speed;
        let mut frames = false;
        for i in 0..self.sets.len() {
            if let Some(Dissolve::Out(fade)) = self.sets[i].dissolve
                && fade.over(clock)
            {
                let set = &self.sets[i];
                let turned = stage.reduced.then(|| self.turn_to(set));
                let to = turned.map_or_else(|| self.hold(set, now), |to| to.unwrap_or(set.y));
                let set = &mut self.sets[i];
                let from = to - (to - set.y).signum() * NEAR;
                set.jump(if stage.reduced { to } else { from });
                if !stage.reduced {
                    set.trips.go(clock, ARRIVES, from, to);
                }
                set.dissolve = Some(Dissolve::In(Fade {
                    from: 0.,
                    to: 1.,
                    start: clock,
                    time: 220.,
                    curve: Easing::EASE_OUT,
                }));
            }
            let set = &mut self.sets[i];
            if let Some(Dissolve::In(fade)) = set.dissolve
                && fade.over(clock)
            {
                set.dissolve = None;
            }
            frames |= set.dissolve.is_some();
            if let Some(y) = set.trips.place(clock) {
                set.y = y;
                let h = set.place.h;
                let hold = f64::from(h * HOLD);
                if set.trips.moving(clock) {
                    frames = true;
                    if stage.effects && !stage.reduced {
                        set.trailing = true;
                        for n in set.built.clone() {
                            let away = f64::from(set.layout.blocks[n].y) - y - hold;
                            let away = away / (f64::from(h) * FAR);
                            let late = set.trips.behind(clock, away) as f32;
                            set.lives[n].shift.set([0., late]);
                        }
                    }
                } else {
                    set.trips.clear();
                    set.level();
                }
            }
            if set.sent != Some(set.y) && self.body.words().is_some() {
                set.sent = Some(set.y);
                tx.scroll_to_instant(set.key.as_str(), 0., set.y as f32);
            }
        }
        frames
    }

    pub fn reach(&mut self) -> bool {
        // Every set, or a second one would wait for the next frame.
        self.sets
            .iter_mut()
            .fold(false, |any, set| set.reach() | any)
    }

    /// Draw the voice. Whether it is drawn differently on the next frame.
    pub fn sing(&mut self, stage: &Stage, inks: &Inks) -> bool {
        let Some(words) = self.body.words() else {
            return false;
        };
        let now = stage.position_ms;
        if let Some(gap) = self.lit.gap.map(|i| &words.gaps[i]) {
            let long = (gap.end - 300. - gap.start).max(1.);
            let k = ((now - gap.start) / long).clamp(0., 1.) * 3.;
            for (i, dot) in self.dots.iter().enumerate() {
                dot.set((0.34 + 0.66 * (k - i as f64).clamp(0., 1.)) as f32);
            }
        }
        let mut frames = false;
        for set in &self.sets {
            for run in &set.runs {
                let ink = &set.lives[run.block].ink[run.row];
                frames |= run.step(now, stage.reduced, ink, [inks.line, inks.voice]);
            }
            for pool in &set.pools {
                frames |= pool.step(now);
            }
        }
        frames
    }

    pub fn fade(&mut self, clock: f64) -> bool {
        let layer = self.fade.at(clock);
        for set in &mut self.sets {
            let dissolve = match set.dissolve {
                Some(Dissolve::Out(f) | Dissolve::In(f)) => f.at(clock),
                None => 1.,
            };
            set.alpha.set(set.share.now * layer * dissolve);
        }
        if matches!(self.body, Body::Looking(_)) {
            let k = ((clock - self.bars.0 - 400.) / 300.).clamp(0., 1.);
            self.bars.1.set(k as f32);
        }
        !self.fade.over(clock)
    }

    /// How many milliseconds from now something begins or ends.
    pub fn next(&self, stage: &Stage) -> Option<f64> {
        let speed = stage.speed;
        let now = stage.position_ms / speed;
        let stops = self.plan.iter().flat_map(|s| [s.enter, s.leave]);
        let set = self.sets.last()?;
        let runs = set.runs.iter().filter_map(|r| r.next(stage.position_ms));
        let pools = set.pools.iter().filter_map(|p| p.next(stage.position_ms));
        let dots = self.lit.gap.map(|_| now + DOT);
        let words = runs.chain(pools).map(|at| at / speed);
        let next = stops.chain(words).chain(dots).filter(|&at| at > now);
        next.reduce(f64::min)
            .filter(|at| at.is_finite())
            // A hair late, or a rounded wake would find the moment not yet there.
            .map(|at| at - now + 0.5)
    }
}
