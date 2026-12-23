//! The cover: the next song's sleeve slides in over the last one, from the
//! side the song came from.

use std::sync::Arc;

#[cfg(feature = "probe")]
use featherplay_core::model::Track;
use rune::{Color, El, Live, Pixels, Shadow, el};

use crate::ui::look::Look;
use crate::ui::motion::{Trail, speed};
use crate::ui::parts::Glyph;

pub(super) const SIDE: f32 = 84.;
const CORNER: f32 = 5.;

/// What a sleeve shows, by the address of its cover.
#[derive(Clone, Default)]
pub(super) enum Picture {
    #[default]
    None,
    #[cfg_attr(feature = "probe", allow(dead_code, reason = "for the window itself"))]
    Pixels(Arc<str>, Pixels),
    /// The probe draws the cover of a song as every page does.
    #[cfg(feature = "probe")]
    Song(Arc<str>, Arc<Track>),
}

impl Picture {
    pub(super) fn url(&self) -> Option<&Arc<str>> {
        match self {
            Self::None => None,
            Self::Pixels(url, _) => Some(url),
            #[cfg(feature = "probe")]
            Self::Song(url, _) => Some(url),
        }
    }

    #[cfg_attr(feature = "probe", allow(dead_code, reason = "for the window itself"))]
    pub(super) fn same(&self, other: &Self) -> bool {
        self.url() == other.url()
            && match (self, other) {
                (Self::Pixels(_, a), Self::Pixels(_, b)) => a.signature() == b.signature(),
                _ => true,
            }
    }
}

struct Sleeve {
    id: u32,
    picture: Picture,
    way: Trail,
    /// 1 from the right, -1 from the left, 0 where it lies.
    from: f32,
    at: Live<[f32; 2]>,
    inside: Live<[f32; 2]>,
    seen: Live<f32>,
}

impl Sleeve {
    fn set(&self, pushed: f32) {
        let left = (1. - self.way.value()) * self.from;
        self.at.set([left * SIDE, 0.]);
        // The picture lags behind its sleeve, and gives way to the next one.
        self.inside
            .set([(left * -0.78 + pushed * -0.14) * SIDE, 0.]);
        let seen = if self.from == 0. {
            self.way.value()
        } else {
            1.
        };
        self.seen.set(seen);
    }
}

#[derive(Default)]
pub(super) struct Sleeves {
    all: Vec<Sleeve>,
    count: u32,
}

impl Sleeves {
    /// Show this one from now on, sliding in from a side, or fading in where it
    /// lies. Whether the view changed.
    pub(super) fn show(&mut self, picture: &Picture, from: f32, now: f64, moves: bool) -> bool {
        if let Some(last) = self.all.last_mut()
            && last.picture.url() == picture.url()
        {
            // The same cover, which may be sharper now.
            let same = last.picture.same(picture);
            last.picture = picture.clone();
            return !same;
        }
        let mut way = Trail::default();
        let from = if moves { from } else { 0. };
        if self.all.is_empty() {
            way.jump(1.);
        } else {
            way.go(1., if from == 0. { speed::MARK } else { speed::MOVE }, now);
        }
        self.count = self.count.wrapping_add(1);
        self.all.push(Sleeve {
            id: self.count,
            picture: picture.clone(),
            way,
            from,
            at: Live::new([0.; 2]),
            inside: Live::new([0.; 2]),
            seen: Live::new(1.),
        });
        self.set();
        true
    }

    fn set(&self) {
        for (i, sleeve) in self.all.iter().enumerate() {
            let over = self.all.get(i + 1);
            sleeve.set(over.map_or(0., |s| s.way.value() * s.from));
        }
    }

    /// Move on. Whether a sleeve is covered whole and can go.
    pub(super) fn step(&mut self, now: f64) -> bool {
        if self.all.len() < 2 {
            return false;
        }
        for sleeve in &mut self.all {
            sleeve.way.step(now);
        }
        let whole = self.all.iter().rposition(|s| !s.way.moving()).unwrap_or(0);
        self.all.drain(..whole);
        self.set();
        whole > 0
    }

    pub(super) fn moving(&self) -> bool {
        self.all.iter().any(|s| s.way.moving())
    }

    /// `draw` makes the picture of one, as large as the cover.
    pub(super) fn view(&self, look: &Look, draw: &dyn Fn(&Picture) -> El) -> El {
        let all = |base: El| base.absolute(0., 0.).size(SIDE, SIDE);
        let empty = || {
            all(el())
                .fill(look.tone)
                .center()
                .child(Glyph::Note.el(28., look.ink3))
        };
        let mut stack = all(el()).clip_rounded(CORNER);
        if self.all.is_empty() {
            stack = stack.child(empty());
        }
        for sleeve in &self.all {
            let picture = match &sleeve.picture {
                Picture::None => empty(),
                some => all(draw(some)),
            };
            // An empty one is not seen through.
            stack = stack.child(
                all(el())
                    .key(format!("mini-sleeve-{}", sleeve.id))
                    .fill(look.ground)
                    .clip_soft(0.)
                    .live_offset(&sleeve.at)
                    .live_opacity(&sleeve.seen)
                    .child(all(el()).live_offset(&sleeve.inside).child(picture)),
            );
        }
        let mut frame = el().size(SIDE, SIDE).radius(CORNER).a11y_hidden();
        if let Some(edge) = look.edge {
            return frame
                .child(stack)
                .child(all(el()).radius(CORNER).border(1., edge));
        }
        for (y, blur, dark) in [(2., 4., 0.2), (8., 16., 0.133)] {
            frame = frame.box_shadow(Shadow {
                y,
                blur,
                color: Color::BLACK.alpha(dark),
                ..Shadow::default()
            });
        }
        let light = |y: f32, spread: f32, strong: f32| Shadow {
            y,
            spread,
            color: Color::WHITE.alpha(strong),
            inset: true,
            ..Shadow::default()
        };
        frame.child(stack).child(
            all(el())
                .radius(CORNER)
                .box_shadow(light(1., 0., 0.22))
                .box_shadow(light(0., 1., 0.06)),
        )
    }
}
