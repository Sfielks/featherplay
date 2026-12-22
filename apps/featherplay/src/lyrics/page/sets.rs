//! The words in more than one place. Every place has its own rows, which never
//! break anew while they are seen: the words change place by fading.
//!
//! What a set shows depends only on how far the window's spring has gone since
//! the last press, so the words can't drift from the window and a press halfway
//! goes on from what is seen.
use crate::ui::motion::Motion;

/// The spring's phase at which a leaving set is gone, at which an arriving one
/// starts when others are fully seen, and at which it is whole.
const OUT: f32 = 2.6;
const FROM: f32 = 2.1;
const FULL: f32 = 4.7;

/// The phase of a spring that has gone `r` of its way from rest, found from
/// `r = 1 - (1 + u) e^-u`.
fn phase(r: f32) -> f32 {
    if r <= 0. {
        return 0.;
    }
    if r > 0.97 {
        return 9.;
    }
    let mut u = (2. * r).sqrt();
    for _ in 0..12 {
        let e = (-u).exp();
        u += (r - 1. + (1. + u) * e) / (u * e);
    }
    u
}

fn out(r: f32) -> f32 {
    (1. - phase(r) / OUT).clamp(0., 1.)
}

fn into(r: f32, wait: f32) -> f32 {
    ((phase(r) - FROM * wait) / (FULL - FROM * wait)).clamp(0., 1.)
}

/// How strongly one set is drawn, now and at the last press.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Share {
    pub now: f32,
    from: f32,
}

impl Share {
    pub const FULL: Self = Self { now: 1., from: 1. };
}

/// One change of place, from a press to the rest of the spring it rides on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turn {
    from: f32,
    to: f32,
    wait: f32,
}

impl Turn {
    /// `current` is the set that stays.
    pub fn new<'a>(drive: Motion, shares: impl Iterator<Item = (bool, &'a mut Share)>) -> Self {
        let mut wait = 0_f32;
        for (current, share) in shares {
            share.from = share.now;
            if !current {
                wait = wait.max(share.now);
            }
        }
        Self {
            from: drive.value(),
            to: f32::from(drive.open()),
            wait,
        }
    }

    /// Whether the spring still goes where it went when this began.
    pub fn follows(&self, drive: Motion) -> bool {
        self.to == f32::from(drive.open())
    }

    /// How much of the way the spring has gone.
    pub fn way(&self, drive: Motion) -> f32 {
        let way = self.to - self.from;
        if way.abs() < 1e-4 {
            1.
        } else {
            ((drive.value() - self.from) / way).clamp(0., 1.)
        }
    }

    pub fn draw(&self, drive: Motion, current: bool, share: &mut Share) {
        let r = self.way(drive);
        share.now = if current {
            share.from + (1. - share.from) * into(r, self.wait)
        } else {
            share.from * out(r)
        };
    }
}
