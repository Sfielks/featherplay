//! What moves in Mini, and its own clock. The state it is drawn from changes a
//! few times in a song. In between, only live values are set.

use std::cell::{Cell, OnceCell};

use rune::{Live, LiveText, Tx, WakeKey};

use super::cover::{Picture, Sleeves};
use super::seek::{self, clock};
use super::volume::Volume;
use super::{Frame, WIDTH, WORDS};
use crate::lyrics::MiniLines;
use crate::lyrics::page::{Inks, Page, Place, Stage};
use crate::ui::motion::{Followers, Motion, Swell, Trail, speed};
use crate::ui::parts::slide::Slide;
use crate::ui::small::{Clock, RISE, Tone, Turn};

const TIME: WakeKey = WakeKey::new(u64::from_be_bytes(*b"mini-sec"));
const LATER: WakeKey = WakeKey::new(u64::from_be_bytes(*b"mini-wrd"));
/// The words come this long after the room for them.
const AFTER: f64 = 0.06;
const LEAST: f32 = 0.002;

/// Where everything is, for the formulas in a view.
#[derive(Clone, Copy)]
pub(super) struct At {
    /// How far the window is there.
    pub open: f32,
    pub tools: f32,
    pub play: f32,
    pub name: f32,
    pub words: f32,
    pub volume: [f32; 2],
    pub level: f32,
    pub off: f32,
    /// How far the next song's colour is.
    pub way: f32,
}

#[derive(Default)]
pub(super) struct Moves {
    pub followers: Followers<At>,
    /// A frame has been told of. Until then everything is where it belongs.
    began: bool,
    open: Swell,
    tools: Swell,
    play: Swell,
    name: Trail,
    words: Swell,
    /// When the words may come.
    due: Option<f64>,
    turn: Turn,
    pub sleeves: Sleeves,
    pub volume: Volume,
    pub seek: Slide,
    pub elapsed: OnceCell<LiveText>,
    /// How long the song is that the line was last drawn for.
    pub end: Cell<u64>,
    second: Option<u64>,
    pub clock: Clock,
    /// The pointer is over the window, a finger was, or the keyboard is in it.
    pub inside: bool,
    pub touched: bool,
    pub within: bool,
    pub page: Page,
    made: Option<MiniLines>,
    song: Option<String>,
}

impl Moves {
    /// Nothing is drawn yet: everything opens from here.
    #[cfg(not(feature = "probe"))]
    pub(super) fn begin(&mut self) {
        self.began = true;
    }

    pub(super) fn at(&self) -> At {
        if !self.began {
            return At {
                open: 1.,
                tools: 1.,
                words: 1.,
                ..self.values()
            };
        }
        self.values()
    }

    /// Whether any of the window is still to be seen.
    #[cfg(feature = "probe")]
    pub(super) fn shown(&self) -> bool {
        self.began && self.open.value() > 0.
    }

    fn values(&self) -> At {
        let (volume, level, off) = self.volume.at();
        At {
            open: self.open.value(),
            tools: self.tools.value(),
            play: self.play.value(),
            name: self.name.value(),
            words: self.words.value(),
            volume,
            level,
            off,
            way: self.turn.way(),
        }
    }

    fn moving(&self) -> bool {
        [self.open, self.tools, self.play, self.words]
            .iter()
            .any(|s| s.moving())
            || self.turn.leaves().is_some()
            || self.name.moving()
            || self.sleeves.moving()
            || self.volume.moving()
    }

    /// The colour of the last song, while it is still seen.
    pub(super) fn leaves(&self) -> Option<Tone> {
        self.turn.leaves()
    }

    /// The elapsed time, or where a drag would go.
    pub(super) fn said(&self, frame: &Frame, now_ms: u64) -> String {
        if frame.track.is_none() {
            return String::new();
        }
        let end = frame.end();
        let ms = if self.seek.held() {
            seek::place(self.seek.at(), end)
        } else {
            now_ms
        };
        clock(if end > 0 { ms.min(end) } else { ms })
    }

    fn song(&mut self, frame: &Frame, picture: &Picture, jump: bool, now: f64) -> bool {
        let id = frame.id().map(|id| id.0.clone());
        let moves = !jump && !frame.reduced;
        if self.song != id {
            self.song = id;
            self.seek.let_go();
            if moves {
                self.name.jump(0.);
                self.name.push(RISE * frame.side, now);
                self.name.go(0., speed::MOVE, now);
            }
        }
        self.name.step(now);
        let shown = self.sleeves.show(picture, frame.side, now, moves);
        self.sleeves.step(now) || shown
    }

    /// The seek line and the time beside it.
    fn time(&mut self, frame: &Frame, clock: f64, tx: &mut Tx) -> bool {
        let end = frame.end() as f64;
        let ms = if end > 0. { clock.min(end) } else { clock };
        if !self.seek.held() {
            self.seek
                .set(if end > 0. { (ms / end) as f32 } else { 0. }, &[]);
        }
        let said = self.said(frame, ms as u64);
        let second = (ms / 1000.) as u64;
        let ticked = self.second.replace(second) != Some(second);
        if let Some(live) = self.elapsed.get().filter(|_| ticked || self.seek.held()) {
            live.set(said.as_str());
        }
        match self.clock.speed.filter(|_| end <= 0. || ms < end) {
            Some(speed) => {
                // The next half point of the line, or the next second.
                let pixel = if end > 0. {
                    end / f64::from(seek::width(frame)) * 0.5
                } else {
                    1000.
                };
                let next = |step: f64| step - ms.rem_euclid(step);
                let wait = next(pixel.max(1.)).min(next(1000.)) / 1000. / speed;
                tx.wake_at_key(TIME, tx.clock() + wait.max(1. / 30.));
            }
            None => tx.cancel_wake(TIME),
        }
        // The line's value tells the time to whoever listens to it.
        ticked && (tx.focused() == Some("mini-seek") || tx.assistive_technology())
    }

    fn lines(&mut self, frame: &Frame, open: bool, clock: f64, tx: &mut Tx) -> bool {
        let now = tx.clock();
        let there = frame.stage.is_some();
        if !there {
            self.due = None;
            self.words = Swell::default();
            self.made = None;
            self.page.sleep(tx);
            return false;
        }
        // They come up once there is room for them.
        let due = *self.due.get_or_insert(now + AFTER);
        if frame.reduced || now >= due {
            self.words.step(true, speed::REVEAL, (&*tx).into(), true);
        } else {
            tx.wake_at_key(LATER, due);
        }
        let Some(lines) = &frame.stage else {
            return false;
        };
        if frame.track.is_none() {
            if self.made.take().is_some() {
                self.page.forget();
            }
            self.page.sleep(tx);
            return false;
        }
        if self.made.as_ref() != Some(lines) {
            self.page.show(lines.body());
            self.made = Some(lines.clone());
        }
        let [ink, ink2, ink3] = frame.tone.inks;
        let inks = Inks {
            voice: ink,
            name: ink,
            pale: !frame.theme.dark,
            ahead: ink2,
            near: ink2,
            soft: ink3,
            softer: ink3,
            read: ink2,
            quiet: ink2,
            halo: None,
        };
        let stage = Stage {
            inks: &inks,
            place: place(),
            drive: Motion::default(),
            open: None,
            over: None,
            due: 0.,
            side: frame.side,
            reduced: frame.reduced,
            raised: 0.,
            pair: false,
            effects: false,
            romanized: lines.extras[0],
            translated: lines.extras[1],
            seen: open,
            position_ms: clock,
            running: self.clock.speed.is_some(),
            playing: frame.playing,
            speed: self.clock.speed.unwrap_or(1.),
            act: lines.act,
        };
        self.page.poll(&stage, tx)
    }

    /// Move everything on. `open` is false while the window goes away. Whether
    /// the view changed.
    pub(super) fn poll(
        &mut self,
        frame: &Frame,
        picture: &Picture,
        open: bool,
        tx: &mut Tx,
    ) -> bool {
        let now = tx.clock();
        self.began = true;
        // What a window opens with is there at once.
        let jump = self.turn.fresh();
        let clock = self.clock.at(now);
        let pace = if open { speed::REVEAL } else { speed::CLOSE };
        self.open.step(open, pace, (&*tx).into(), true);
        let plain = frame.look.edge.is_some() || jump;
        let mut dirty = self
            .turn
            .poll(frame.tone, plain, frame.reduced, (&*tx).into());
        dirty |= self.song(frame, picture, jump, now);
        dirty |= self.volume.poll(frame, jump, frame.reduced, tx);
        let tools = (self.inside || self.within || self.touched) && !self.volume.open();
        self.tools.step(tools, speed::TOUCH, (&*tx).into(), true);
        let plays = frame.playing && frame.track.is_some();
        self.play
            .step(plays, speed::MARK, (&*tx).into(), !jump && !frame.reduced);
        dirty |= self.time(frame, clock, tx);
        dirty |= self.lines(frame, open, clock, tx);
        self.followers.at(&self.values());
        if self.moving() {
            tx.wake_after(std::time::Duration::ZERO);
        }
        dirty || jump
    }

    /// The opacity of what comes up with its box.
    pub(super) fn risen(
        &self,
        at: &At,
        read: fn(&At) -> f32,
        still: bool,
    ) -> (Live<f32>, Live<[f32; 2]>) {
        let ink = self.followers.live(at, move |at| read(at).clamp(LEAST, 1.));
        let way = self.followers.live(at, move |at| {
            [0., if still { 0. } else { RISE * (1. - read(at)) }]
        });
        (ink, way)
    }
}

/// Where the words lie, in the box that is theirs.
pub(super) fn place() -> Place {
    Place {
        x: 0.,
        y: 0.,
        w: WIDTH,
        h: WORDS,
        pads: [18.; 2],
        size: 19.,
        hold: 0.34,
        ends: [22., WORDS - 66.],
        dock: [8., WORDS - 52.],
        blur: [0.; 2],
        middle: false,
        pair: None,
    }
}
