//! A row of which one is chosen: tabs, filters, answers side by side. One
//! ground lies under the chosen one and slides from there to the next. Every
//! place comes from what the names measure, so nothing is laid out while it
//! moves, and only the ground is painted anew.

use rune::El;

use crate::ui::motion;

/// Where each of them stands: its left, its top and its width.
pub(crate) struct Slots {
    at: Vec<[f32; 3]>,
    size: [f32; 2],
    high: f32,
    inset: f32,
}

impl Slots {
    /// One behind another, and on a new line where the room ends.
    pub(crate) fn new(
        widths: impl IntoIterator<Item = f32>,
        high: f32,
        gap: f32,
        room: f32,
    ) -> Self {
        let (mut x, mut y, mut wide) = (0_f32, 0_f32, 0_f32);
        let at = widths.into_iter().map(|w| {
            let w = w.min(room);
            if x > 0. && x + w > room + 0.5 {
                (x, y) = (0., y + high + gap);
            }
            let place = [x, y, w];
            wide = wide.max(x + w);
            x += w + gap;
            place
        });
        let at = at.collect();
        Self {
            at,
            size: [wide, y + high],
            high,
            inset: 0.,
        }
    }

    /// All on one line. Where that has too little room, each gives up its share.
    pub(crate) fn line(widths: &[f32], high: f32, gap: f32, room: f32) -> Self {
        let all: f32 = widths.iter().sum();
        let room = room - gap * widths.len().saturating_sub(1) as f32;
        let share = (room / all).clamp(0., 1.);
        Self::new(widths.iter().map(|w| w * share), high, gap, f32::INFINITY)
    }

    /// Room round all of them, on the ground that they share.
    pub(crate) fn inset(mut self, by: f32) -> Self {
        self.inset = by;
        self
    }

    pub(crate) fn wide(&self) -> f32 {
        self.size[0] + 2. * self.inset
    }

    fn put(&self, i: usize, one: El) -> El {
        let [x, y, w] = self.at[i];
        one.absolute(x + self.inset, y + self.inset)
            .size(w, self.high)
    }

    /// `rest` is the ground of one that is not chosen, `ground` that of the
    /// chosen one, if there is one. The names come over both.
    pub(crate) fn row(
        &self,
        base: El,
        key: &str,
        rest: Option<&dyn Fn() -> El>,
        ground: Option<(usize, El)>,
        still: bool,
        names: impl IntoIterator<Item = El>,
    ) -> El {
        let rest = rest
            .into_iter()
            .flat_map(|rest| (0..self.at.len()).map(move |i| self.put(i, rest().a11y_hidden())));
        let ground = ground
            .filter(|(i, _)| *i < self.at.len())
            .map(|(i, ground)| {
                let ground = ground.key(format!("{key}-chosen")).a11y_hidden();
                motion::mark(self.put(i, ground), still)
            });
        let names = names.into_iter().enumerate();
        base.size(self.wide(), self.size[1] + 2. * self.inset)
            .shrink_by(0.)
            .children(rest)
            .children(ground)
            .children(names.map(|(i, one)| self.put(i, one)))
    }
}

/// How wide a name is with this much beside it.
pub(crate) fn wide(name: &str, style: rune::TextStyle, pad: f32) -> f32 {
    rune::text::measure(name, &[], style, None).0.ceil() + 2. * pad
}
