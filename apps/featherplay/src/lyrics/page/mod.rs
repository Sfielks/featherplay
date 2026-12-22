//! The words of the song, in the places a window has for them.
//!
//! The page is given a place, the window's spring and the song's clock, and
//! draws. `Page::poll` moves what moves, through `Live` values: a travel sets
//! the scroll offset and what the lines trail by, a sung word the clips of one
//! row. The view is built again only when a line lights up, a set comes or goes,
//! or the reader scrolls past the lines that are built.
use std::rc::Rc;

use rune::{Color, Easing, El, Key, KeyEvent, Live, Tx, WakeKey};

use crate::ui::Theme;
use crate::ui::look::Look;
use crate::ui::motion::{Motion, Tick};

mod breaks;
mod layer;
mod place;
mod plan;
#[cfg(feature = "probe")]
pub(crate) mod preview;
mod sets;
mod song;
#[cfg(all(test, feature = "probe"))]
mod tests;
mod travel;
mod view;
mod word;

#[allow(unused_imports, reason = "whoever mounts the page picks the letters")]
pub(crate) use place::{Letters, Place};
pub(crate) use song::Words;

use layer::{Fade, Layer};
use place::Kind;

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"lyr-page"));
/// Turning the page by hand counts as a look around until the line is this near.
const LOOKED: f64 = 80.;
const BACK: f64 = 28.;
const RESTS: f64 = 260.;
/// The light in a word needs no more than some 60 frames a second, whatever the
/// screen can show. Less than a frame at 60 Hz, so that none is missed there.
const LIGHT: f64 = 13.;
/// The first words of a line are not cut off by a press on it.
const INTO: f64 = 20.;

/// What the place of the words says.
#[derive(Clone)]
pub(crate) enum Body {
    Words(Rc<Words>),
    /// Looking up the words of the song with this key.
    Looking(String),
    Missing(String),
    Failed(String),
}

impl Body {
    fn key(&self) -> &str {
        match self {
            Self::Words(words) => &words.key,
            Self::Looking(key) | Self::Missing(key) | Self::Failed(key) => key,
        }
    }

    fn words(&self) -> Option<&Rc<Words>> {
        match self {
            Self::Words(words) => Some(words),
            _ => None,
        }
    }
}

/// What the inks are made of, to see that a theme has changed: working them out
/// is too much for every frame.
type Skin = ([Color; 6], [bool; 4]);

fn skin(t: &Theme) -> Skin {
    (
        [t.bg, t.panel, t.raised, t.text, t.dim, t.hover],
        [t.dark, t.themed, t.high_contrast, t.system],
    )
}

/// The four inks of a line, and those of what stands under it.
#[derive(Clone, Copy, PartialEq)]
struct Inks {
    voice: Color,
    /// The rest of the line that is sung, lines to come and lines sung.
    line: Color,
    ahead: Color,
    sung: Color,
    second: Color,
    second_sung: Color,
}

impl Inks {
    fn new(t: &Theme) -> Self {
        let ink = Look::new(t).light;
        let [line, ahead, sung] = if t.themed || t.high_contrast || t.system {
            [ink.ink2, ink.ink2.mix(ink.ink3, 0.5), ink.ink3]
        } else if t.dark {
            [0xc6c6c4, 0xa9a9a7, 0x939391].map(Color::srgb)
        } else {
            [0x5a5a58, 0x60605e, 0x757572].map(Color::srgb)
        };
        Self {
            voice: ink.ink,
            line,
            ahead,
            sung,
            second: ink.ink2,
            second_sung: ink.ink2.mix(ink.ink3, 0.4),
        }
    }
}

/// What the page is drawn for, on every poll.
pub(crate) struct Stage<'a> {
    pub theme: &'a Theme,
    /// Where the words end up, not where the window has got to.
    pub place: Place,
    /// The spring that takes the window there.
    pub drive: Motion,
    pub reduced: bool,
    /// The setting "glow and depth".
    pub effects: bool,
    pub romanized: bool,
    pub translated: bool,
    /// False while the page is closed, covered or minimised.
    pub seen: bool,
    /// The song's clock.
    pub position_ms: f64,
    pub running: bool,
    pub speed: f64,
}

/// How the page reaches the state it lives in.
pub(crate) struct Host<S> {
    pub page: fn(&mut S) -> &mut Page,
    pub seek: fn(&mut S, f64, &mut Tx),
    pub retry: fn(&mut S, &mut Tx),
    /// A scrolling column with this key, with the wheel as the app has it.
    pub scroll: fn(&str) -> El,
}

impl<S> Clone for Host<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Host<S> {}

/// The words, wherever they are shown.
#[derive(Default)]
pub(crate) struct Page {
    body: Option<Body>,
    layer: Option<Layer>,
    leaving: Option<Layer>,
    inks: Option<Inks>,
    skin: Option<Skin>,
    seen: bool,
    armed: bool,
    speed: f64,
    extras: [bool; 2],
    effects: bool,
    reduced: bool,
    /// For a change of place that the window doesn't move for.
    own: Motion,
    ids: u32,
    /// The reader has gone somewhere else, how far, and when they last moved.
    away: Option<Away>,
    /// They asked for the line that is sung.
    asked: bool,
    back: Option<Fade>,
    back_alpha: Option<Live<f32>>,
    /// The line that Tab reaches.
    stop: Option<usize>,
}

#[derive(Clone, Copy, Default)]
struct Away {
    far: f64,
    last: f64,
    up: bool,
}

impl Page {
    /// Say something else from the next poll on. Another song fades over, the
    /// same one is laid out anew where it stands.
    pub(crate) fn show(&mut self, body: Body) {
        self.body = Some(body);
    }

    /// Whether the page goes with the song.
    pub(crate) fn follows(&self) -> bool {
        self.away.is_none()
    }

    /// Go back to the line that is sung.
    pub(crate) fn follow(&mut self) {
        self.asked = true;
    }

    /// Move everything to where it belongs now. Whether the view changed.
    pub(crate) fn poll(&mut self, stage: &Stage, tx: &mut Tx) -> bool {
        if !stage.seen || !(stage.place.w > 0. && stage.place.h > 0.) {
            self.sleep(tx);
            return false;
        }
        let tick = Tick::from(&*tx);
        let clock = tick.now * 1000.;
        let fresh = !std::mem::replace(&mut self.seen, true);
        let now = stage.position_ms;
        let mut dirty = false;

        let skin = skin(stage.theme);
        let tinted = self.skin != Some(skin);
        if tinted {
            self.skin = Some(skin);
            self.inks = Some(Inks::new(stage.theme));
            dirty = true;
        }
        let Some(inks) = self.inks else { return dirty };
        let extras = [stage.romanized, stage.translated];
        let mut relaid = std::mem::replace(&mut self.extras, extras) != extras;
        relaid |= std::mem::replace(&mut self.speed, stage.speed) != stage.speed;
        dirty |= std::mem::replace(&mut self.reduced, stage.reduced) != stage.reduced;
        dirty |= std::mem::replace(&mut self.effects, stage.effects) != stage.effects;

        // Another song, or the same one with other times or more lines.
        let mut jump = fresh;
        if let Some(body) = self.body.take() {
            let same = self.layer.as_ref().is_some_and(|l| {
                l.body.key() == body.key() && l.body.words().is_some() == body.words().is_some()
            });
            if same && let Some(layer) = &mut self.layer {
                layer.body = body;
                layer.plan = layer.plan(stage.speed);
                layer.relay(stage, extras, &inks);
            } else {
                self.stop = None;
                self.away = None;
                self.back = None;
                self.leaving = self.layer.take().filter(|_| !fresh).map(|mut old| {
                    let from = old.fade.at(clock);
                    old.fade = Fade {
                        from,
                        to: 0.,
                        start: clock,
                        time: 180.,
                        curve: Easing::cubic(0.4, 0., 0.8, 0.6),
                    };
                    old
                });
                let mut layer = Layer::new(body, stage.speed, clock);
                if self.leaving.is_some() {
                    layer.fade = Fade {
                        from: 0.,
                        to: 1.,
                        start: clock,
                        time: 240.,
                        curve: Easing::cubic(0.3, 0.2, 0.4, 1.),
                    };
                }
                layer.snap(stage, extras, &mut self.ids);
                self.layer = Some(layer);
                jump = true;
            }
            dirty = true;
        } else if relaid && let Some(layer) = &mut self.layer {
            layer.plan = layer.plan(stage.speed);
            layer.relay(stage, extras, &inks);
            dirty = true;
        }
        if self.leaving.as_ref().is_some_and(|l| l.fade.over(clock)) {
            self.leaving = None;
            dirty = true;
        }
        let Some(layer) = &mut self.layer else {
            return dirty;
        };

        // Where the words lie.
        let here = layer.sets.last().map(|s| s.place);
        if fresh {
            layer.snap(stage, extras, &mut self.ids);
            dirty = true;
        } else if here != Some(stage.place) {
            let rides = stage.drive.moving();
            let resized = here.is_some_and(|h| h.size == stage.place.size);
            if !rides && resized {
                // The window itself changed size: everything stands at once.
                layer.move_all(stage, extras, &inks);
                jump = self.away.is_none();
            } else {
                if !rides {
                    self.own.jump(false);
                    self.own.step(true, tick);
                }
                let drive = if rides { stage.drive } else { self.own };
                layer.change(stage, drive, !rides, extras, &mut self.ids);
            }
            dirty = true;
        } else if self.own.moving() {
            self.own.step(true, tick);
        }
        let drives = [stage.drive, self.own];
        dirty |= layer.shares(drives, stage.reduced);

        // What is sung.
        let (relit, moved_on) = layer.light(now / stage.speed);
        dirty |= relit;
        if dirty {
            layer.tone(&inks, stage, tinted || jump);
        }
        if tinted && let Some(old) = &mut self.leaving {
            old.tone(&inks, stage, true);
        }

        // Where the page stands.
        let mut resumed = std::mem::take(&mut self.asked);
        if resumed {
            self.away = None;
        }
        if let Some(away) = &mut self.away {
            let set = layer.sets.last();
            let to = set.map_or(0., |s| layer.hold(s, now / stage.speed));
            let y = set.map_or(0., |s| s.y);
            away.far = away.far.max((y - to).abs());
            let up = to < y;
            dirty |= std::mem::replace(&mut away.up, up) != up;
            // Bringing the line back by hand counts as asking for it.
            if away.far > LOOKED && (y - to).abs() < BACK && clock >= away.last + RESTS {
                self.away = None;
                resumed = true;
            }
        }
        let follows = self.away.is_none();
        let moved = moved_on || resumed;
        if follows && (moved || dirty) {
            layer.go(stage, clock, jump || !stage.running && !moved);
        }
        let mut frames = layer.step(stage, clock, tx);
        dirty |= layer.reach();

        // The way back to the line.
        let back = self.back_alpha.get_or_insert_with(|| Live::new(0.));
        let shown = !follows && layer.body.words().is_some_and(|w| w.timed);
        let to = f32::from(shown);
        if self.back.map_or(shown, |b| b.to != to) {
            self.back = Some(Fade {
                from: self.back.map_or(0., |b| b.at(clock)),
                to,
                start: clock,
                time: 160.,
                curve: Easing::Linear,
            });
            dirty = true;
        }
        if let Some(fade) = self.back {
            back.set(fade.at(clock));
            frames |= !fade.over(clock);
            if fade.over(clock) && !shown {
                self.back = None;
                dirty = true;
            }
        }

        let sings = layer.sing(stage, &inks) && stage.running;
        for layer in [Some(&mut *layer), self.leaving.as_mut()]
            .into_iter()
            .flatten()
        {
            frames |= layer.fade(clock);
        }
        frames |= layer.turn.is_some();
        let next = layer.next(stage).filter(|_| stage.running);
        let bars = matches!(layer.body, Body::Looking(_)) && clock < layer.bars.0 + 700.;
        let look = self.away.map(|a| a.last + RESTS).filter(|&at| at > clock);
        let waits = [
            frames.then_some(clock),
            sings.then_some(clock + LIGHT),
            next.map(|ms| clock + ms),
            bars.then(|| clock.max(layer.bars.0 + 400.)),
            look,
        ];
        match waits.into_iter().flatten().reduce(f64::min) {
            Some(at) => {
                self.armed = true;
                tx.wake_at_key(WAKE, at / 1000.);
            }
            None => self.rest(tx),
        }
        dirty
    }

    fn rest(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.armed) {
            tx.cancel_wake(WAKE);
        }
    }

    /// Closed or covered. The next time it is seen it stands where it belongs.
    fn sleep(&mut self, tx: &mut Tx) {
        self.rest(tx);
        if std::mem::take(&mut self.seen) {
            self.leaving = None;
            self.away = None;
            self.back = None;
            self.own.jump(true);
        }
    }

    /// The reader moved the words by hand.
    fn let_go(&mut self, id: u32, y: f64, now: f64) {
        let Some(layer) = &mut self.layer else { return };
        for set in &mut layer.sets {
            set.stop();
            if set.id == id {
                set.y = y;
                set.sent = Some(y);
            }
        }
        // Without times there is no line to come back to.
        if !layer.body.words().is_some_and(|w| w.timed) {
            return;
        }
        let away = self.away.get_or_insert_default();
        away.last = now;
    }

    /// Whether there are words, but no times for them.
    fn plain(&self) -> bool {
        let words = self.layer.as_ref().and_then(|l| l.body.words());
        words.is_some_and(|w| !w.timed)
    }

    fn scrolled(&mut self, id: u32, y: f64, by_hand: bool, tx: &mut Tx) {
        let now = tx.clock() * 1000.;
        let set = self
            .layer
            .as_ref()
            .and_then(|l| l.sets.iter().find(|s| s.id == id));
        let Some(set) = set else { return };
        // The page's own travel arrives here too. The app's wheel glide looks the
        // same, but only once `wheel` has let the page go.
        let timed = self.follows() && !self.plain();
        if !by_hand && (timed || (y - set.y).abs() < 0.5) {
            return;
        }
        self.let_go(id, y, now);
        tx.request_poll();
    }

    /// The wheel turned over the list with this key. The app glides there by
    /// itself, so the page has to be told that it is the reader who moves it.
    pub(crate) fn wheel(&mut self, list: &str, tx: &mut Tx) {
        let set = self.layer.as_ref().and_then(|l| l.sets.last());
        if let Some((id, y)) = set.filter(|s| s.key == list).map(|s| (s.id, s.y)) {
            self.let_go(id, y, tx.clock() * 1000.);
            tx.request_poll();
        }
    }

    /// Go to a line by its place in the song, and light it.
    fn press(&mut self, kind: Kind) -> Option<f64> {
        let words = self.layer.as_ref()?.body.words()?;
        let at = match kind {
            Kind::Line(i) => {
                self.stop = Some(i);
                words.verses.get(i)?.start
            }
            Kind::Gap(i) => words.gaps.get(i)?.end,
            Kind::Note | Kind::Credit => return None,
        };
        self.follow();
        Some(at + INTO)
    }

    /// Move the focus between lines. The page stays where the reader takes it.
    fn walk(&mut self, from: Kind, e: &KeyEvent, tx: &mut Tx) -> bool {
        let step = match e.key {
            Key::Down => 1,
            Key::Up => -1,
            Key::PageDown => 6,
            Key::PageUp => -6,
            Key::Home => isize::MIN / 2,
            Key::End => isize::MAX / 2,
            _ => return false,
        };
        if e.mods.ctrl || e.mods.alt || e.mods.cmd {
            return false;
        }
        let Some(set) = self.layer.as_ref().and_then(|l| l.sets.last()) else {
            return false;
        };
        let blocks = &set.layout.blocks;
        let stops: Vec<_> = (0..blocks.len())
            .filter(|&i| matches!(blocks[i].kind, Kind::Line(_) | Kind::Gap(_)))
            .collect();
        let Some(at) = stops.iter().position(|&i| blocks[i].kind == from) else {
            return false;
        };
        let to = at.saturating_add_signed(step).min(stops.len() - 1);
        let block = &blocks[stops[to]];
        let (id, kind, h) = (set.id, block.kind, f64::from(set.place.h));
        let top = f64::from(block.y) - 80.;
        let bottom = f64::from(block.y + block.h) + 90. - h;
        let end = f64::from(set.layout.end(set.place.h));
        let y = set.y.max(bottom).min(top).clamp(0., end);
        self.let_go(id, y, tx.clock() * 1000.);
        if let Kind::Line(i) = kind {
            self.stop = Some(i);
        }
        tx.scroll_to_instant(viewport(id), 0., y as f32);
        tx.focus_when_shown(key(id, kind), true);
        tx.request_poll();
        true
    }
}

fn viewport(id: u32) -> String {
    format!("lyrics-page-{id}")
}

fn key(id: u32, kind: Kind) -> String {
    match kind {
        Kind::Line(i) => format!("lyrics-page-{id}-line-{i}"),
        Kind::Gap(i) => format!("lyrics-page-{id}-gap-{i}"),
        Kind::Note => format!("lyrics-page-{id}-note"),
        Kind::Credit => format!("lyrics-page-{id}-credit"),
    }
}
