//! How far the voice is in the row that is sung.
//!
//! Rune shades a text gradient into a picture of every letter, anew for every
//! change. So the row is drawn in both inks and only clips move over it, one of
//! them with a soft edge: nothing is shaped, laid out or rasterized per frame.
//! The halo is the same row once more, blurred: Rune keeps every blurred letter.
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
/// A note held this long brightens the halo.
const HELD: f64 = 800.;
const GROWS: f64 = 1400.;
const LEAVES: f64 = 500.;
/// How far the halo is blurred, in em: a near glow that keeps the letters'
/// shape, and a wide one that has none.
const HALO: [f32; 2] = [0.22, 0.95];
/// It ends softly where the voice is, from this far behind to this far ahead,
/// and has this much room around the row.
const PAST: [f32; 2] = [-1.2, 0.8];
const ROOM: f32 = 1.5;
/// How strong it is, and how much of that is left while the song is paused.
const GLOW: f32 = 0.72;
pub(super) const PAUSED: f32 = 0.55;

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
    pub row: usize,
    /// None in a line without timed words, which is lit as a whole.
    edges: Vec<Edge>,
    em: f32,
    width: f32,
    from_right: bool,
    done: Cell<bool>,
    /// The share of the row that is lit, up to where the soft edge begins.
    lit: Live<f32>,
    /// The end of the soft edge, and of the part it is in.
    front: Live<f32>,
    stop: Live<f32>,
    rest: Live<f32>,
    alpha: Live<f32>,
    reach: Live<f32>,
    glow: Live<f32>,
    /// Its ink is the one of the row, so a line under it tells what was sung.
    marks: Cell<bool>,
}

/// The light for one line that is sung, row by row. `base` holds the clip of
/// each row's own ink.
pub(super) fn light(
    line: usize,
    verse: &Verse,
    rows: &Rows,
    style: TextStyle,
    base: &[Live<f32>],
    from_right: bool,
) -> Vec<Run> {
    let mut runs = Vec::new();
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
            edges.push(Edge {
                left: from.max(0.),
                right: to.max(from),
                start: at(a),
                end: at(b),
            });
        }
        if edges.is_empty() && !verse.parts.is_empty() {
            continue;
        }
        runs.push(Run {
            line,
            row: n,
            done: Cell::new(edges.is_empty()),
            edges,
            em: rows.size,
            width: rows.wide[n],
            from_right,
            lit: Live::new(0.),
            front: Live::new(0.),
            stop: Live::new(0.),
            rest: base[n].clone(),
            alpha: Live::new(0.),
            reach: Live::new(1.),
            glow: Live::new(0.),
            marks: Cell::new(false),
        });
    }
    runs
}

impl Run {
    pub fn begun(&self, now: f64) -> bool {
        self.edges.first().is_some_and(|edge| edge.start <= now)
    }

    /// Whether the row has been sung to its end.
    pub fn done(&self) -> bool {
        self.done.get()
    }

    /// Draw the row at `now`. How much later in the song it looks different, if
    /// it moves, and whether its own ink has to change.
    pub fn step(&self, now: f64, reduced: bool) -> (Option<f64>, bool) {
        let done = self.edges.iter().all(|e| e.end <= now);
        let turned = self.done.replace(done) != done;
        if done || now < self.edges[0].start {
            // The row takes the ink then, but it has no line of its own.
            let stays = done && self.marks.get();
            let lit = if stays {
                self.width + SOFT * self.em
            } else {
                0.
            };
            self.draw(lit, 0., 0., 0.);
            self.reach.set(1.);
            return (None, turned);
        }
        let on = self.edges.iter().rposition(|e| e.start <= now).unwrap_or(0);
        let e = &self.edges[on];
        let long = e.end - e.start;
        let soft = SOFT * self.em;
        let k = ((now - e.start) / long.max(1.)).clamp(0., 1.) as f32;
        let front = e.left + (e.right - e.left + soft) * k;
        let reach = (front + (ROOM + PAST[1]) * self.em) / self.halo_width();
        self.reach.set(reach.min(1.));
        if reduced || long < WHOLE {
            let over = if reduced { REDUCED } else { WORD.min(long) };
            let k = ((now - e.start) / over.max(1.)).clamp(0., 1.);
            self.draw(e.left, e.right, e.right + soft, k as f32);
            return ((k < 1.).then_some(0.), turned);
        }
        self.draw((front - soft).max(e.left), e.right, front, 1.);
        // The light moves by a point at a time.
        let point = long / f64::from(e.right - e.left + soft).max(1.);
        ((now < e.end).then_some(point), turned)
    }

    /// How bright the halo is while a note is held, from 0 to 1.
    pub fn held(&self, now: f64) -> f32 {
        let held = |e: &Edge| {
            if e.end - e.start < HELD || now < e.start || now >= e.end + LEAVES {
                return 0.;
            }
            let up = ((now - e.start) / GROWS.min(e.end - e.start)).clamp(0., 1.);
            let gone = 1. - ((now - e.end) / LEAVES).clamp(0., 1.);
            up * up * (3. - 2. * up) * gone * gone
        };
        self.edges.iter().map(held).fold(0., f64::max) as f32
    }

    /// `share` is how much the line is the one that is sung.
    pub fn shine(&self, now: f64, held: f32, share: f32) {
        // It comes up with the first word instead of with the line.
        let start = self.edges.first().map_or(1., |e| (now - e.start) / WORD);
        let start = start.clamp(0., 1.) as f32;
        self.glow.set((GLOW + (1. - GLOW) * held) * share * start);
    }

    /// When the next part begins.
    pub fn next(&self, now: f64) -> Option<f64> {
        let starts = self.edges.iter().map(|e| e.start);
        starts.filter(|&start| start > now).reduce(f64::min)
    }

    fn draw(&self, lit: f32, stop: f32, front: f32, alpha: f32) {
        let soft = SOFT * self.em;
        let whole = self.width + soft;
        self.lit.set(lit / whole);
        self.rest.set(1. - lit / whole);
        self.stop.set(stop / whole);
        self.front.set((front + soft) / (whole + soft));
        self.alpha.set(alpha);
    }

    fn halo_width(&self) -> f32 {
        self.width + (ROOM + PAST[1].max(ROOM) + SOFT) * self.em
    }

    /// The light behind the letters.
    pub fn halo(&self, letters: El, height: f32, inks: [Color; 2]) -> El {
        let em = self.em;
        let room = ROOM * em;
        let side = f32::from(self.from_right);
        let wide = self.halo_width();
        let fade = (PAST[1] - PAST[0]) * em;
        let [left, right] = if self.from_right {
            [fade, 0.]
        } else {
            [0., fade]
        };
        let x = if self.from_right {
            self.width + room - wide
        } else {
            -room
        };
        let at = if self.from_right {
            wide - room - self.width
        } else {
            room
        };

        el().absolute(x, -room)
            .size(wide, height + 2. * room)
            .inert()
            .a11y_hidden()
            .clip_fade_x_edges(left, right)
            .origin(side, 0.5)
            .live_w_frac(&self.reach)
            .live_opacity(&self.glow)
            .children(
                [1, 0].map(|n| soft(letters.clone(), HALO[n] * em, inks[n]).absolute(at, room)),
            )
    }

    /// The row in the ink of the voice, over the row in its own. The two are
    /// the same with forced colours.
    pub fn view(&self, words: El, height: f32, [sung, own]: [Color; 2]) -> El {
        let soft = SOFT * self.em;
        let whole = self.width + soft;
        let side = f32::from(self.from_right);
        let left = -soft * side;
        let mut words = words.color(sung);
        let underline = crate::ui::look::underline_lyrics(sung, own);
        self.marks.set(underline);
        if underline {
            words = el()
                .size(self.width, height)
                .child(words)
                .child(under(self.width, height, sung));
        }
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

/// The line under what is sung.
pub(super) fn under(width: f32, height: f32, ink: Color) -> El {
    el().absolute(0., height - 3.).size(width, 2.).fill(ink)
}

/// A row in its own ink, cut where the light begins, if it is on the row.
pub(super) fn own(
    words: El,
    size: f32,
    [width, height]: [f32; 2],
    from_right: bool,
    rest: Option<&Live<f32>>,
) -> El {
    let soft = SOFT * size;
    let side = f32::from(from_right);
    let row = el()
        .absolute(-soft * side, 0.)
        .size(width + soft, height)
        .clip_x()
        .origin(1. - side, 0.5)
        .child(words.absolute(soft * side, 0.));
    match rest {
        Some(rest) => row.live_w_frac(rest),
        None => row,
    }
}

/// Letters out of focus, by twice the sigma of the blur. Each letter is
/// blurred once for a strength and kept.
pub(super) fn soft(letters: El, blur: f32, ink: Color) -> El {
    letters
        .color(Color::TRANSPARENT)
        .text_shadow(0., 0., blur, ink)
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
