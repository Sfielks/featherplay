//! Where the words lie: the size of the letters for a window, and every row's
//! place at that size.
use std::ops::Range;

use super::song::{Flow, Words};
use crate::ui::size::Class;

/// Where the line that is sung stands, as a share of the height, and where a
/// turned page puts it with reduced motion.
pub(super) const HOLD: f32 = 0.34;
/// At the left and the right of the words.
const PADS: [f32; 2] = [44., 24.];
/// The height of the three dots.
const DOTS: f32 = 52.;
const NOTE: f32 = 13. + 19.5 + 17.;
const FOOT: f32 = 22. * 2. + 12. * 1.6;

/// A place for the words, in points of the layer they lie in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Free space at the left and the right, inside `w`.
    pub pads: [f32; 2],
    pub size: f32,
}

/// The size of the letters in the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Letters {
    Small,
    #[default]
    Medium,
    Large,
}

impl Letters {
    fn of(self, size: f32) -> f32 {
        let size = match self {
            Self::Small => size * 0.86,
            Self::Medium => size,
            Self::Large => size * 1.18,
        };
        (size.max(20.2) * 10.).round() / 10.
    }
}

impl Place {
    /// Beside the library, or over all of a narrow window.
    pub(crate) fn beside([x, y, w, h]: [f32; 4], window: f32, letters: Letters) -> Self {
        let (left, size) = match Class::of(window) {
            Class::Narrow => (32., 28.),
            Class::Medium => (PADS[0], 23.),
            Class::Wide => (PADS[0], 26.),
            Class::ExtraWide => (PADS[0], 30.),
        };
        Self {
            x,
            y,
            w,
            h,
            pads: [left, PADS[1]],
            size: letters.of(size),
        }
    }

    /// In the whole window, from 12 points beside the cover on.
    pub(crate) fn whole(x: f32, y: f32, h: f32, window: [f32; 2], letters: Letters) -> Self {
        let [across, down] = window;
        if across < 1040. {
            let w = Class::of(across).song(across);
            return Self::beside([x, y, w, h], across, letters);
        }
        Self {
            x,
            y,
            w: Self::column(across),
            h,
            pads: PADS,
            size: letters.of((down * 0.04).round().clamp(30., 46.)),
        }
    }

    /// The width of the words in a whole window from 1040 points on.
    pub(crate) fn column(window: f32) -> f32 {
        let least = 480_f32.min(window * 0.52);
        (window * 0.42).clamp(least, 860.).round()
    }

    pub(super) fn inner(&self) -> f32 {
        (self.w - self.pads[0] - self.pads[1]).max(1.)
    }

    /// Whether the same rows fit both.
    pub(super) fn same_rows(&self, other: &Self) -> bool {
        self.w == other.w && self.pads == other.pads && self.size == other.size
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Above lyrics that are not timed.
    Note,
    Line(usize),
    Gap(usize),
    Credit,
}

/// Rows of one text, from `y` in the block down.
#[derive(Debug, Default)]
pub(super) struct Rows {
    pub y: f32,
    pub size: f32,
    pub height: f32,
    pub list: Vec<Range<usize>>,
}

impl Rows {
    fn new(flow: &Flow, y: f32, width: f32, size: f32, leading: f32) -> Self {
        Self {
            y,
            size,
            height: size * leading,
            list: flow.rows(width, size),
        }
    }

    fn end(&self) -> f32 {
        self.y + self.height * self.list.len() as f32
    }
}

#[derive(Debug)]
pub(super) struct Block {
    pub kind: Kind,
    pub y: f32,
    pub h: f32,
    pub words: Rows,
    pub romanized: Option<Rows>,
    pub translated: Option<Rows>,
}

/// Every row of a song in one place.
#[derive(Debug)]
pub(super) struct Layout {
    pub blocks: Vec<Block>,
    pub total: f32,
}

impl Layout {
    pub fn new(song: &Words, place: &Place, romanized: bool, translated: bool) -> Self {
        let width = place.inner();
        let ro = |i: usize| song.verses[i].romanized.as_ref().filter(|_| romanized);
        let tr = |i: usize| song.verses[i].translated.as_ref().filter(|_| translated);
        let airy = (0..song.verses.len()).any(|i| ro(i).is_some() || tr(i).is_some());
        let mut y = if song.timed { place.h * HOLD } else { 14. };
        let mut blocks: Vec<Block> = Vec::with_capacity(song.verses.len() + 2);
        let mut add = |kind, h, words, romanized, translated| {
            blocks.push(Block {
                kind,
                y,
                h,
                words,
                romanized,
                translated,
            });
            y += h;
        };
        if !song.timed {
            add(Kind::Note, NOTE, Rows::default(), None, None);
        }
        for (i, verse) in song.verses.iter().enumerate() {
            if song.timed
                && let Some(gap) = song.gap_before(i)
            {
                add(Kind::Gap(gap), DOTS, Rows::default(), None, None);
            }
            let em = if song.timed {
                place.size
            } else {
                place.size * 0.84
            };
            if verse.words.text.is_empty() {
                add(Kind::Line(i), em * 0.8, Rows::default(), None, None);
                continue;
            }
            let pad = em
                * match (song.timed, airy) {
                    (false, _) => 0.1,
                    (true, false) => 0.42,
                    (true, true) => 0.46,
                };
            let (scale, leading) = verse.script.size(song.timed);
            let words = Rows::new(&verse.words, pad, width, em * scale, leading);
            let mut end = words.end();
            let small = (em * 0.6).max(14.);
            let ro = ro(i).map(|f| Rows::new(f, end + small * 0.3, width, small, 1.36));
            end = ro.as_ref().map_or(end, Rows::end);
            let above = if ro.is_some() { 0.1 } else { 0.16 };
            let tr = tr(i).map(|f| Rows::new(f, end + small * above, width, small, 1.36));
            end = tr.as_ref().map_or(end, Rows::end);
            add(Kind::Line(i), end + pad, words, ro, tr);
        }
        if !song.credit.is_empty() {
            add(Kind::Credit, FOOT, Rows::default(), None, None);
        }
        let below = if song.timed { place.h * 0.6 } else { 40. };
        Self {
            total: y + below,
            blocks,
        }
    }

    pub fn find(&self, kind: Kind) -> Option<usize> {
        self.blocks.iter().position(|b| b.kind == kind)
    }

    /// The scroll offset that puts a block at `share` of the height.
    pub fn offset(&self, block: usize, height: f32, share: f32) -> f64 {
        let y = self.blocks[block].y - height * share;
        f64::from(y.round().clamp(0., self.end(height)))
    }

    pub fn end(&self, height: f32) -> f32 {
        (self.total - height).max(0.)
    }

    /// The blocks between two heights.
    pub fn between(&self, top: f32, bottom: f32) -> Range<usize> {
        let from = self.blocks.partition_point(|b| b.y + b.h <= top);
        let to = self.blocks.partition_point(|b| b.y < bottom);
        from..to.max(from)
    }
}
