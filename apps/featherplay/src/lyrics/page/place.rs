//! Where the words lie: the size of the letters for a window, and every row's
//! place at that size.
use std::ops::Range;

use rune::TextStyle;

use super::song::{self, Flow, Words};

/// The height of the three dots, in em.
const DOTS: f32 = 2.;
const NOTE: f32 = 20. + 20.;
const FOOT: f32 = 26. + 20. + 8.;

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
    /// Where the middle of the line that is sung stands, as a share of the height.
    pub hold: f32,
    /// Where the first line's text begins at the start of the song, and where
    /// the last one's ends at its end: level with the cover beside them.
    pub ends: [f32; 2],
    /// Where the way back to the line stands when the line is above, and when it
    /// is below, in the same points as `y`.
    pub dock: [f32; 2],
    /// How far lines are out of focus: those near the voice, and the others.
    pub blur: [f32; 2],
    /// Every row in the middle, as when the words are alone.
    pub middle: bool,
}

impl Place {
    pub(super) fn inner(&self) -> f32 {
        (self.w - self.pads[0] - self.pads[1]).max(1.)
    }

    /// How far words fade in at the top and out at the foot. The first
    /// line and the last one are clear of it.
    pub(super) fn fades(&self) -> [f32; 2] {
        let [first, last] = self.ends;
        [
            (first - self.size * 0.4).clamp(10., 130.),
            (self.h - last - FOOT).clamp(12., 110.),
        ]
    }

    /// Whether the same rows fit both.
    pub(super) fn same_rows(&self, other: &Self) -> bool {
        self.w == other.w
            && self.pads == other.pads
            && self.size == other.size
            && self.middle == other.middle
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
    /// How long each of them is, with a hair for rounding.
    pub wide: Vec<f32>,
}

impl Rows {
    fn new(flow: &Flow, y: f32, width: f32, style: TextStyle, leading: f32) -> Self {
        let size = style.size;
        let list = flow.rows(width, size);
        let long = |row: &Range<usize>| rune::text::advance(&flow.text[row.clone()], style);
        Self {
            y,
            size,
            height: size * leading,
            wide: list.iter().map(|row| long(row).ceil() + 1.).collect(),
            list,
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
        let mut y = 0.;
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
                add(
                    Kind::Gap(gap),
                    place.size * DOTS,
                    Rows::default(),
                    None,
                    None,
                );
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
                    _ if place.middle => 0.3,
                    (true, false) => 0.4,
                    (true, true) => 0.42,
                };
            let (scale, leading) = verse.script.size(song.timed);
            let words = {
                let style = song::face(em * scale, song.timed, verse.script);
                Rows::new(&verse.words, pad, width, style, leading)
            };
            let mut end = words.end();
            let small = (em * 0.56).max(14.);
            let ro =
                ro(i).map(|f| Rows::new(f, end + small * 0.22, width, song::romanized(small), 1.4));
            end = ro.as_ref().map_or(end, Rows::end);
            let above = if ro.is_some() { 0.04 } else { 0.22 };
            let tr = tr(i)
                .map(|f| Rows::new(f, end + small * above, width, song::translated(small), 1.4));
            end = tr.as_ref().map_or(end, Rows::end);
            add(Kind::Line(i), end + pad, words, ro, tr);
        }
        if song.foot {
            add(Kind::Credit, FOOT, Rows::default(), None, None);
        }
        let mut texts = blocks.iter().filter(|b| !b.words.list.is_empty());
        let (mut start, mut total) = (0., y);
        if let Some(first) = texts.next() {
            // The scroll stops at both ends, so the light walks down to where
            // it is read, and only then do the words move. The dots before the
            // first line and the credit after the last do not count.
            let last = texts.next_back().unwrap_or(first);
            // What stands above lyrics that are not timed does.
            let above = if song.timed {
                first.y + first.words.y
            } else {
                0.
            };
            let text = [above, last.y + last.h - last.words.y];
            start = (place.ends[0] - text[0]).max(0.);
            total = start + (text[1] + place.h - place.ends[1]).max(y);
        }
        for block in &mut blocks {
            block.y += start;
        }
        Self { total, blocks }
    }

    pub fn find(&self, kind: Kind) -> Option<usize> {
        self.blocks.iter().position(|b| b.kind == kind)
    }

    /// The scroll offset that puts the middle of a block where it is read.
    pub fn offset(&self, block: usize, place: &Place) -> f64 {
        let block = &self.blocks[block];
        self.at(block.y + block.h / 2., place.h, place.hold)
    }

    /// The one that puts its top at `share` of the height.
    pub fn turned(&self, block: usize, height: f32, share: f32) -> f64 {
        self.at(self.blocks[block].y, height, share)
    }

    fn at(&self, y: f32, height: f32, share: f32) -> f64 {
        f64::from((y - height * share).round().clamp(0., self.end(height)))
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
