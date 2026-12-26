//! The one clock of the colours that come from the playing cover. The bar and
//! the song's page both take another song's colours by it, each by its own law.
//! The small windows have clocks of their own, and change them in the same way.

use std::sync::Arc;
use std::time::Duration;

use featherplay_core::model::TrackId;
use rune::{Tx, WakeKey};

use crate::ui::light::Change;
use crate::ui::motion::{Swell, Tick, speed};
use crate::{State, art};

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"colours "));
/// How long one place takes when the colours change as slowly as the sound.
const SOUND: f32 = 3.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Kind {
    /// Out of the cover.
    #[default]
    Out,
    /// Everywhere at once, for reduced motion.
    Whole,
    /// Out of the cover, as long as two songs are faded into each other.
    Sound,
}

/// How a change of colours runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pace {
    kind: Kind,
    /// How long, where the sound says it.
    long: f64,
}

impl Pace {
    /// The same for someone who wants nothing to travel.
    pub(crate) fn whole(self) -> Self {
        Self {
            kind: Kind::Whole,
            ..self
        }
    }
}

/// One change on its way.
#[derive(Default)]
pub(crate) struct Run {
    pace: Pace,
    from: f64,
    swell: Swell,
}

impl Run {
    pub(crate) fn new(pace: Pace, from: f64) -> Self {
        Self {
            pace,
            from,
            swell: Swell::default(),
        }
    }

    /// None once the new colours are everywhere.
    pub(crate) fn step(&mut self, tick: Tick) -> Option<Way> {
        let kind = self.pace.kind;
        let at = if kind == Kind::Sound {
            ((tick.now - self.from) / self.pace.long).clamp(0., 1.) as f32
        } else {
            let pace = if kind == Kind::Out {
                speed::LIGHT
            } else {
                speed::MARK
            };
            self.swell.step(true, pace, tick, true);
            self.swell.value()
        };
        (!Change::over(at)).then_some(Way { kind, at })
    }
}

/// How far the new colours are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Way {
    kind: Kind,
    at: f32,
}

impl Way {
    pub(crate) fn law(self, law: Change) -> Change {
        match self.kind {
            Kind::Out => law,
            // There is no edge that could glow.
            Kind::Whole => Change { glow: 0., ..law },
            Kind::Sound => Change { wide: SOUND, ..law },
        }
    }

    /// How much of them a place has, `away` from the cover as in `Change::at`.
    pub(crate) fn share(self, law: Change, away: f32) -> f32 {
        let law = self.law(law);
        match self.kind {
            Kind::Out => law.at(self.at, away),
            Kind::Whole => (self.at * 1.03).min(1.),
            Kind::Sound => evenly(law, self.at, away),
        }
    }
}

/// The part a place has taken when it does not hurry at first: under a wave,
/// and while two songs are faded into each other, as evenly as their sound.
pub(super) fn evenly(law: Change, way: f32, away: f32) -> f32 {
    1. - (1. - law.at(way, away)).max(0.).sqrt()
}

#[derive(Default)]
pub(crate) struct Flow {
    /// The covers whose colours are shown, and were before.
    sleeve: Option<Arc<str>>,
    last: Option<Arc<str>>,
    /// The song that was there at the start, if any.
    first: Option<TrackId>,
    /// There was none, or it is another one's turn: colours come on their way.
    later: bool,
    run: Run,
    way: Option<Way>,
}

impl Flow {
    pub(crate) fn sleeve(&self) -> Option<&Arc<str>> {
        self.sleeve.as_ref()
    }

    /// Whose colours they leave.
    pub(crate) fn last(&self) -> Option<&Arc<str>> {
        self.last.as_ref()
    }

    /// None when they are everywhere.
    pub(crate) fn way(&self) -> Option<Way> {
        self.way
    }

    /// How the last change ran, or still does.
    pub(crate) fn pace(&self) -> Pace {
        self.run.pace
    }
}

/// Runs before the page and the bar take their colours.
pub(crate) fn poll(s: &mut State, tx: &mut Tx) {
    let now = tx.clock();
    let seen = super::cover::seen(s) && s.look.light.band.is_some();
    let small = crate::mini::is_open(s) || crate::lyrics::desktop_visible(s);
    let turn = art::turning(s);
    let sleeve = match &turn {
        Some((to, _)) => Some(to.clone()),
        None => art::sleeve(s),
    };
    // Until the next cover is there, the last one's colours stay.
    let waits = sleeve.is_none() && art::awaited(s);
    let due = s.controls.names.due;
    let song = s.current().map(|t| t.id.clone());
    let begun = s.player.is_some();
    let flow = &mut s.controls.flow;
    if begun && !flow.later {
        flow.later = song.is_none() || flow.first.is_some() && flow.first != song;
        flow.first = song;
    }
    if !waits && sleeve != flow.sleeve && flow.sleeve.is_none() && !flow.later && turn.is_none() {
        // The song that was there at the start: the page has its colours at once too.
        flow.sleeve = sleeve;
        if small {
            tx.wake_after(Duration::ZERO);
        }
    } else if !waits && sleeve != flow.sleeve {
        // While someone skips along, they wait for the last song.
        if (seen || small) && now < due {
            tx.wake_at_key(WAKE, due);
        } else {
            flow.last = std::mem::replace(&mut flow.sleeve, sleeve);
            let (kind, from, long) = match turn {
                // The cover may have come only on the way.
                Some((_, [start, long])) => {
                    let from = now.max(start);
                    (Kind::Sound, from, (start + long - from).max(0.01))
                }
                None if s.wheel.reduced.get() => (Kind::Whole, now, 0.),
                None => (Kind::Out, now, 0.),
            };
            flow.run = Run::new(Pace { kind, long }, from);
            flow.way = Some(Way { kind, at: 0. });
            if small {
                // They take it with the next poll.
                tx.wake_after(Duration::ZERO);
            }
        }
    }
    if flow.way.is_none() {
        return;
    }
    if !seen {
        flow.way = None;
        return;
    }
    flow.way = flow.run.step((&*tx).into());
    if flow.way.is_some() {
        tx.wake_after(Duration::ZERO);
    }
}
