//! How far the voice is in the row that is sung.
//!
//! Rune shades a text gradient into a picture of every letter, anew for every
//! change. So the row is drawn in both inks and only clips move over it, one of
//! them with a soft edge: nothing is shaped, laid out or rasterized per frame.
use std::cell::Cell;

use rune::{Color, El, Live, TextStyle, el, text};

use super::place::Rows;
use super::song::Verse;

/// The soft edge of the light, in em.
const SOFT: f32 = 0.32;
/// A shorter part lights up whole, in no more than this.
const WHOLE: f64 = 140.;
const WORD: f64 = 160.;
const REDUCED: f64 = 180.;
/// A note held this long gets a pool of light.
const HELD: f64 = 800.;
const GROWS: f64 = 1400.;
const LEAVES: f64 = 500.;

struct Edge {
    /// From the side the row is read from.
    left: f32,
    right: f32,
    start: f64,
    end: f64,
}

/// The light in one row. Distances count from the side it is read from.
pub(super) struct Run {
    pub line: usize,
    pub block: usize,
    pub row: usize,
    done: Cell<bool>,
    edges: Vec<Edge>,
    soft: f32,
    width: f32,
    from_right: bool,
    /// The share of the row that is lit, up to where the soft edge begins.
    lit: Live<f32>,
    /// The end of the soft edge, and of the part it is in.
    front: Live<f32>,
    stop: Live<f32>,
    rest: Live<f32>,
    alpha: Live<f32>,
}

pub(super) struct Pool {
    pub line: usize,
    /// In the block.
    rect: [f32; 4],
    start: f64,
    end: f64,
    alpha: Live<f32>,
}

/// The light for one line that is sung, row by row. `base` holds the clip of
/// each row's own ink.
pub(super) fn light(
    (line, block): (usize, usize),
    verse: &Verse,
    rows: &Rows,
    width: f32,
    style: TextStyle,
    base: &[Live<f32>],
    from_right: bool,
) -> (Vec<Run>, Vec<Pool>) {
    let (mut runs, mut pools) = (Vec::new(), Vec::new());
    for (n, range) in rows.list.iter().enumerate() {
        let source = &verse.words.text[range.clone()];
        let long = rune::text::advance(source, style);
        let x = |byte: usize| {
            rune::text::measure_byte_x_with(source, byte - range.start, style, Default::default())
        };
        let mut edges: Vec<Edge> = Vec::new();
        for part in &verse.parts {
            let (a, b) = (
                part.bytes.start.max(range.start),
                part.bytes.end.min(range.end),
            );
            if a >= b {
                continue;
            }
            let end = if b == range.end { long } else { x(b) };
            let (from, to) = if from_right {
                let end = if b == range.end { 0. } else { x(b) };
                (long - x(a).max(end), long - x(a).min(end))
            } else {
                (x(a), end)
            };
            // A phrase over two rows gives each its share of the time.
            let count = part.bytes.len() as f64;
            let at = |byte: usize| {
                part.start + (part.end - part.start) * (byte - part.bytes.start) as f64 / count
            };
            let edge = Edge {
                left: from.max(0.),
                right: to.max(from),
                start: at(a),
                end: at(b),
            };
            if edge.end - edge.start >= HELD {
                let em = rows.size;
                let wide = edge.right - edge.left + em * 3.;
                let left = edge.left - em * 1.5;
                let middle = rows.y + rows.height * (n as f32 + 0.5);
                let x = if from_right {
                    width - left - wide
                } else {
                    left
                };
                pools.push(Pool {
                    line,
                    rect: [x, middle - em * 1.6, wide, em * 3.2],
                    start: edge.start,
                    end: edge.end,
                    alpha: Live::new(0.),
                });
            }
            edges.push(edge);
        }
        if edges.is_empty() {
            continue;
        }
        runs.push(Run {
            line,
            block,
            row: n,
            done: Cell::new(false),
            edges,
            soft: SOFT * rows.size,
            width,
            from_right,
            lit: Live::new(0.),
            front: Live::new(0.),
            stop: Live::new(0.),
            rest: base[n].clone(),
            alpha: Live::new(0.),
        });
    }
    (runs, pools)
}

impl Run {
    /// Draw the row at `now`. Whether it changes on the next frame.
    pub fn step(&self, now: f64, reduced: bool, ink: &Live<Color>, inks: [Color; 2]) -> bool {
        let [ahead, sung] = inks;
        let done = self.edges.iter().all(|e| e.end <= now);
        // Only then: its own ink may still be on its way from the line before.
        if self.done.replace(done) != done {
            ink.snap(if done { sung } else { ahead });
        }
        if done || now < self.edges[0].start {
            self.draw(0., 0., 0., 0.);
            return false;
        }
        let on = self.edges.iter().rposition(|e| e.start <= now).unwrap_or(0);
        let e = &self.edges[on];
        let long = e.end - e.start;
        if reduced || long < WHOLE {
            let over = if reduced { REDUCED } else { WORD.min(long) };
            let k = ((now - e.start) / over.max(1.)).clamp(0., 1.);
            self.draw(e.left, e.right, e.right + self.soft, k as f32);
            return k < 1.;
        }
        let k = ((now - e.start) / long).clamp(0., 1.) as f32;
        let front = e.left + (e.right - e.left + self.soft) * k;
        self.draw((front - self.soft).max(e.left), e.right, front, 1.);
        now < e.end
    }

    /// The row was painted in another ink.
    pub fn forget(&self) {
        self.done.set(false);
    }

    /// When the next part begins.
    pub fn next(&self, now: f64) -> Option<f64> {
        let starts = self.edges.iter().map(|e| e.start);
        starts.filter(|&start| start > now).reduce(f64::min)
    }

    fn draw(&self, lit: f32, stop: f32, front: f32, alpha: f32) {
        let whole = self.width + self.soft;
        self.lit.set(lit / whole);
        self.rest.set(1. - lit / whole);
        self.stop.set(stop / whole);
        self.front.set((front + self.soft) / (whole + self.soft));
        self.alpha.set(alpha);
    }

    /// The row in the ink of the voice, over the row in its own.
    pub fn view(&self, words: El, height: f32, sung: Color) -> El {
        let (soft, whole) = (self.soft, self.width + self.soft);
        let side = f32::from(self.from_right);
        let left = -soft * side;
        let words = words.color(sung);
        let clip = |x: f32, width: f32| el().absolute(x, 0.).size(width, height);
        let edge = if self.from_right {
            [0., soft]
        } else {
            [soft, 0.]
        };
        // The box begins one soft edge early, so that the ramp is never squeezed.
        let front = clip(-soft * (1. - side), whole + soft)
            .clip_fade_x_linear(edge[1], edge[0])
            .origin(side, 0.5)
            .live_w_frac(&self.front)
            .child(words.clone().absolute(soft, 0.).live_opacity(&self.alpha));
        let front = clip(0., whole)
            .clip_x()
            .origin(side, 0.5)
            .live_w_frac(&self.stop)
            .child(front);
        let front = clip(left, whole)
            .clip_x()
            .origin(1. - side, 0.5)
            .live_w_frac(&self.rest)
            .child(front);
        let lit = clip(left, whole)
            .clip_x()
            .origin(side, 0.5)
            .live_w_frac(&self.lit)
            .child(words.absolute(soft * side, 0.));
        el().absolute(0., 0.)
            .size(self.width, height)
            .inert()
            .a11y_hidden()
            .child(lit)
            .child(front)
    }
}

/// A row in its own ink, cut where the light begins.
pub(super) fn own(
    words: El,
    size: f32,
    [width, height]: [f32; 2],
    from_right: bool,
    rest: &Live<f32>,
) -> El {
    let soft = SOFT * size;
    let side = f32::from(from_right);
    el().absolute(-soft * side, 0.)
        .size(width + soft, height)
        .clip_x()
        .origin(1. - side, 0.5)
        .live_w_frac(rest)
        .child(words.absolute(soft * side, 0.))
}

pub(super) fn row(
    value: &str,
    style: TextStyle,
    [width, height]: [f32; 2],
    from_right: bool,
) -> El {
    let row = text(value)
        .font(style.lh(height))
        .nowrap()
        .size(width, height);
    if from_right {
        row.dir(rune::Direction::Rtl)
    } else {
        row
    }
}

impl Pool {
    pub fn step(&self, now: f64) -> bool {
        let grown = ((now - self.start) / GROWS.min(self.end - self.start)).clamp(0., 1.);
        let gone = 1. - ((now - self.end) / LEAVES).clamp(0., 1.);
        let k = grown * grown * (3. - 2. * grown) * gone * gone;
        self.alpha.set(k as f32);
        now >= self.start && now < self.end + LEAVES
    }

    pub fn next(&self, now: f64) -> Option<f64> {
        (self.start > now).then_some(self.start)
    }

    pub fn view(&self, dark: bool) -> El {
        let [x, y, w, h] = self.rect;
        let stops: &[(f32, u32)] = if dark {
            &[(0., 0x24), (0.25, 0x1b), (0.55, 0x0d), (0.8, 0x04), (1., 0)]
        } else {
            &[(0., 0xd9), (0.5, 0x80), (1., 0)]
        };
        let stops: Vec<_> = stops
            .iter()
            .map(|&(at, a)| (at, Color::srgba(0xffffff00 | a)))
            .collect();
        el().absolute(x, y)
            .size(w, h)
            .inert()
            .a11y_hidden()
            .radial_gradient([0.5, 0.5], [w / 2., h / 2.], stops)
            .live_opacity(&self.alpha)
    }
}
