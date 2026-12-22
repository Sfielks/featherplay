//! What opens out of its own button and goes back into it. The surface lies
//! finished in its last place and a rounded box uncovers it, so nothing in it
//! is laid out again, and between two views only live values move.

use rune::live::LiveValue;
use rune::{El, Live, el};

use crate::ui::motion::{Followers, Swell, speed};

/// There and back: of the box, and of what it holds.
const SIZE: [f32; 2] = [speed::REVEAL, speed::CLOSE];
const INK: [f32; 2] = [speed::MARK, speed::TOUCH];
/// Below this Rune gives an element no presses.
const LEAST: f32 = 0.002;

/// How far one is open. Step it in every poll.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Opening {
    size: Swell,
    ink: Swell,
}

impl Opening {
    /// With reduced motion it is there at once, its words fade in, and it
    /// leaves at once.
    pub(crate) fn step(&mut self, open: bool, now: f64, reduced: bool) {
        let end = usize::from(!open);
        self.size.step(open, SIZE[end], now, !reduced);
        self.ink.step(open, INK[end], now, open || !reduced);
    }

    pub(crate) fn moving(&self) -> bool {
        self.size.moving() || self.ink.moving()
    }

    /// The size and the ink, each from 0 to 1.
    pub(crate) fn at(&self) -> [f32; 2] {
        [self.size.value(), self.ink.value()]
    }
}

/// Draws one from what moves in a view. `read` finds its `Opening::at` there.
pub(crate) struct Follow<'a, A> {
    followers: &'a Followers<A>,
    now: A,
    read: fn(&A) -> [f32; 2],
}

impl<'a, A: 'static> Follow<'a, A> {
    pub(crate) fn new(followers: &'a Followers<A>, now: A, read: fn(&A) -> [f32; 2]) -> Self {
        Self {
            followers,
            now,
            read,
        }
    }

    fn live<T: LiveValue>(&self, value: impl Fn([f32; 2]) -> T + 'static) -> Live<T> {
        let read = self.read;
        self.followers.live(&self.now, move |at| value(read(at)))
    }

    /// A piece of what slides out to the left, inside its surface. `whole` is
    /// the width that is uncovered from its right end, `at` the piece's place
    /// in it, and `ink` its opacity.
    pub(crate) fn leftward(
        &self,
        whole: f32,
        at: [f32; 4],
        ink: fn([f32; 2]) -> f32,
        inside: El,
    ) -> El {
        let [x, y, w, h] = at;
        let hidden = move |size: f32| (whole * (1. - size) - x).clamp(0., w);
        let shape = self.live(move |[size, _]| [hidden(size), 0., w - hidden(size), h]);
        let back = self.live(move |[size, _]| [-hidden(size), 0.]);
        let ink = self.live(move |at| ink(at).clamp(LEAST, 1.));
        let all = |el: El| el.absolute(0., 0.).size(w, h);
        el().absolute(x, y)
            .size(w, h)
            .inert()
            .live_opacity(&ink)
            .child(
                all(el())
                    .clip_rounded(0.)
                    .live_rect(&shape)
                    .child(all(inside).live_offset(&back)),
            )
    }

    /// The opacity of what comes in after the surface.
    #[allow(dead_code, reason = "for a surface that opens out of its button")]
    pub(crate) fn ink(&self) -> Live<f32> {
        self.live(|[_, ink]| ink.clamp(LEAST, 1.))
    }

    /// `from` is the button, seen from the top left of the surface, which is
    /// `size` large in the end. `ground` has its colour, edge and shadow, and
    /// `inside` everything on it, in its last place.
    #[allow(dead_code, reason = "for a surface that opens out of its button")]
    pub(crate) fn sheet(
        &self,
        from: [f32; 4],
        size: (f32, f32),
        corner: f32,
        ground: El,
        inside: El,
    ) -> El {
        let to = [0., 0., size.0, size.1];
        let rect =
            move |k: f32| -> [f32; 4] { std::array::from_fn(|i| from[i] + (to[i] - from[i]) * k) };
        let all = |el: El| el.absolute(0., 0.).size(size.0, size.1);
        let shape = self.live(move |[size, _]| rect(size));
        let back = self.live(move |[size, _]| {
            let [x, y, ..] = rect(size);
            [-x, -y]
        });
        // The circle it starts from does not pop.
        let there = self.live(|[size, _]| (20. * size).clamp(LEAST, 1.));
        all(el())
            .live_opacity(&there)
            // Its shadow lies outside what cuts the rest.
            .child(all(ground).radius(corner).live_rect(&shape))
            .child(
                all(el())
                    .clip_rounded(corner)
                    .live_rect(&shape)
                    .child(all(inside).live_offset(&back)),
            )
    }
}
