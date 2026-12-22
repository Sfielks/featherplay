//! The line one drags along: the place in a song, the volume, a setting.

use std::cell::{Cell, OnceCell};

use rune::{Drag, Easing, Live, LiveShape, LoopSpec, Orientation, Phase, Shape, Tx, canvas_live};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// In a song. The line grows from 4 to 6 under the pointer.
    Seek,
    /// The same at the foot of a narrow bar, from 3 to 5.
    Edge,
    /// The volume. A mark on its level takes the place of a knob, and a hand
    /// that takes it there moves it from where it is.
    Volume,
    /// On a settings page.
    Setting,
    /// The same, filled from its middle: more to the left, or to the right.
    Sides,
    /// Upright, and filled from its middle.
    Band,
    /// Along the colours, which are its line.
    Hue,
}

impl Kind {
    pub(crate) fn height(self) -> f32 {
        match self {
            Self::Seek => 26.,
            Self::Edge => 25.,
            Self::Volume => 40.,
            Self::Hue => 24.,
            _ => 32.,
        }
    }

    fn upright(self) -> bool {
        self == Self::Band
    }

    /// Nothing is in the middle, and it goes as far to either side.
    fn centred(self) -> bool {
        matches!(self, Self::Sides | Self::Band)
    }

    /// The middle of the line, from the top of the target.
    fn axis(self) -> f32 {
        match self {
            Self::Seek => 15.,
            Self::Edge => 9.,
            Self::Volume => 20.,
            Self::Hue => 12.,
            _ => 16.,
        }
    }

    fn top(self, thick: f32) -> f32 {
        self.axis() - thick * 0.5
    }

    /// From the foot of its tip to the top of the target. The one over the
    /// song's line stands clear of the bar.
    fn tip(self) -> f32 {
        match self {
            Self::Seek => 58.,
            Self::Edge => 65.,
            _ => 0.,
        }
    }

    fn line(self, hot: bool) -> f32 {
        match (self, hot) {
            (Self::Seek, true) => 6.,
            (Self::Edge, false) => 3.,
            (Self::Edge, true) => 5.,
            _ => 4.,
        }
    }

    fn knob(self) -> (f32, f32) {
        match self {
            Self::Volume => (2., 10.),
            _ if self.stays() => (16., 16.),
            _ => (12., 12.),
        }
    }

    /// Room at either end, so that a knob which always shows stays inside.
    fn inset(self) -> f32 {
        match self {
            Self::Hue => 12.,
            Self::Volume => 8.,
            _ if self.stays() => 8.,
            _ => 0.,
        }
    }

    /// Its knob shows also when no hand is on it.
    fn stays(self) -> bool {
        !matches!(self, Self::Seek | Self::Edge | Self::Volume)
    }
}

#[derive(Clone, Copy)]
struct Paint {
    kind: Kind,
    width: f32,
    hot: bool,
    done: Color,
    rail: Color,
    /// The volume is off, and its line broken in this ink.
    muted: Option<Color>,
    /// In high contrast the rest of the volume's line is dotted.
    dots: bool,
}

impl Paint {
    /// The volume's line: thick up to its level, then a gap and a thin rest.
    fn level(self, shape: Shape, left: f32, long: f32, x: f32) -> Shape {
        let broken = |shape: Shape, [from, to]: [f32; 2], thick: f32, [on, off]: [f32; 2], ink| {
            let mut shape = shape;
            let mut at = from;
            while at < to {
                let y = self.kind.top(thick);
                shape = shape.rect([left + at, y, on.min(to - at), thick], ink);
                at += on + off;
            }
            shape
        };
        let whole = |shape: Shape, [from, to]: [f32; 2], thick: f32, ink| {
            let long = to - from;
            if long < 0.05 {
                return shape;
            }
            let rect = [left + from, self.kind.top(thick), long, thick];
            shape.rounded_rect(rect, (thick * 0.5).min(long * 0.5), ink)
        };
        let shape = match self.muted {
            Some(ink) => broken(shape, [0., x], 4., [4., 3.], ink),
            None => whole(shape, [0., x], 4., self.done),
        };
        let rest = [if x > 0. { x + 4. } else { 0. }, long];
        if self.dots {
            broken(shape, rest, 2., [2., 3.], self.rail)
        } else {
            whole(shape, rest, 2., self.rail)
        }
    }
}

/// What a slider remembers from one view to the next. `set` moves it without
/// a new view, so playback only repaints the line.
#[derive(Default)]
pub(crate) struct Slide {
    at: Cell<f32>,
    /// Where it is while it is held. What it stands for changes on release.
    held: Option<f32>,
    /// How far from the knob's middle a hand took it.
    grip: f32,
    pointer: Option<f32>,
    /// The keyboard is on it, and shows its ring.
    keys: bool,
    paint: Cell<Option<Paint>>,
    line: LiveShape,
    knob: OnceCell<Live<[f32; 2]>>,
}

/// What a hand or a key did to a slider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Slid {
    Grab,
    To(f32),
    Release(f32),
    /// Let go outside, or taken away. It is back where it was.
    Cancel,
    Step(i32),
    /// Home and End.
    End(bool),
}

/// At least eight points of a silence show, and the same can be hit.
fn span((start, end): (f32, f32), width: f32) -> (f32, f32) {
    let (left, right) = ((start * width).round(), (end * width).round());
    let length = (right - left).max(8.).min(width);
    let from = ((left + right - length) * 0.5)
        .round()
        .clamp(0., width - length);
    (from, from + length)
}

/// The end of the silence at this place on the line.
pub(crate) fn silence(marks: &[(f32, f32)], width: f32, at: f32) -> Option<f32> {
    marks.iter().rev().find_map(|&mark| {
        let (from, to) = span(mark, width);
        (from..=to).contains(&(at * width)).then_some(mark.1)
    })
}

impl Slide {
    /// 0 to 1, as it is drawn.
    pub(crate) fn at(&self) -> f32 {
        self.held.unwrap_or(self.at.get())
    }

    pub(crate) fn held(&self) -> bool {
        self.held.is_some()
    }

    /// Where a press would go: the tip belongs there.
    pub(crate) fn pointer(&self) -> Option<f32> {
        self.held
            .or(self.pointer)
            .or_else(|| self.keys.then(|| self.at.get()))
    }

    /// As it was last drawn, 0 before that.
    pub(crate) fn width(&self) -> f32 {
        self.paint.get().map_or(0., |p| p.width)
    }

    /// Takes it out of the hand. The rest of that drag does nothing.
    pub(crate) fn let_go(&mut self) -> bool {
        self.held.take().is_some()
    }

    fn hot(&self) -> bool {
        self.pointer().is_some()
    }

    fn knob(&self) -> &Live<[f32; 2]> {
        self.knob.get_or_init(|| Live::new([0.; 2]))
    }

    pub(crate) fn set(&self, at: f32, marks: &[(f32, f32)]) {
        self.at.set(at.clamp(0., 1.));
        self.draw(marks);
    }

    fn draw(&self, marks: &[(f32, f32)]) {
        let Some(p) = self.paint.get() else {
            return;
        };
        let thick = p.kind.line(p.hot);
        let y = p.kind.top(thick);
        let corner = thick * 0.5;
        let left = p.kind.inset();
        let long = p.width - 2. * left;
        let x = self.at() * long;
        if p.kind.upright() {
            self.knob().set([0., left + long - x]);
        } else {
            self.knob().set([left + x, 0.]);
        }
        if p.kind == Kind::Hue {
            return;
        }
        if p.kind == Kind::Volume {
            self.line.update(|shape| {
                let shape = shape.view_box(p.width, p.kind.height());
                p.level(shape, left, long, x)
            });
            return;
        }
        if p.kind.centred() {
            let (from, length) = (x.min(long * 0.5), (x - long * 0.5).abs());
            self.line.update(|shape| {
                let bar = |from: f32, length: f32| {
                    if p.kind.upright() {
                        [y, left + long - from - length, thick, length]
                    } else {
                        [left + from, y, length, thick]
                    }
                };
                let size = if p.kind.upright() {
                    [p.kind.height(), p.width]
                } else {
                    [p.width, p.kind.height()]
                };
                shape
                    .view_box(size[0], size[1])
                    .rounded_rect(bar(0., long), corner, p.rail)
                    .rounded_rect(bar(from, length), corner.min(length * 0.5), p.done)
            });
            return;
        }
        // What lies between two places, in the ink of the side it is on.
        let run = |mut shape: Shape, from: f32, to: f32, round: [bool; 2]| {
            for (a, b, colour, ends) in [
                (from, to.min(x), p.done, [round[0], round[1] && to <= x]),
                (from.max(x), to, p.rail, [round[0] && from >= x, round[1]]),
            ] {
                if b - a > 0.05 {
                    let r = ends.map(|on| if on { corner.min((b - a) * 0.5) } else { 0. });
                    let corners = [r[0], r[1], r[1], r[0]];
                    let rect = [left + a, y, b - a, thick];
                    shape = shape.rounded_rect_corners(rect, corners, colour);
                }
            }
            shape
        };
        self.line.update(|shape| {
            let mut shape = shape.view_box(p.width, p.kind.height());
            let mut from = 0.;
            let mut cuts: Vec<_> = marks.iter().map(|&mark| span(mark, long)).collect();
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (a, b) in cuts {
                if a > from {
                    shape = run(shape, from, a, [from == 0., false]);
                }
                let mut dash = a.max(from) + 2.;
                while dash < b - 1. {
                    shape = run(shape, dash, (dash + 3.).min(b), [false; 2]);
                    dash += 6.;
                }
                from = from.max(b);
            }
            if from < long {
                shape = run(shape, from, long, [from == 0., true]);
            }
            shape
        });
    }
}

/// How a slider is told to assistive technology.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Range<'a> {
    pub now: f64,
    pub end: f64,
    pub step: f64,
    /// In words: "2:41", "70 %".
    pub said: &'a str,
}

/// What a slider shows besides its place.
#[derive(Clone, Copy, Default)]
pub(crate) struct Shown<'a> {
    pub silences: &'a [(f32, f32)],
    /// Over the pointer: what is there, and more about it in a second ink.
    pub tip: Option<(&'a str, &'a str)>,
    /// The volume's own: it is off, and the line shows what comes back.
    pub muted: bool,
    /// Goes round what is drawn. The hand has the whole slider meanwhile.
    pub cover: Option<&'a dyn Fn(El) -> El>,
    pub still: bool,
}

/// `get` finds the slider in the app's state, `act` says what a hand did.
#[allow(
    clippy::too_many_arguments,
    reason = "a call reads like the part's parts"
)]
pub(crate) fn slide<S: 'static>(
    look: &Look,
    inks: Inks,
    kind: Kind,
    say: Say<'_>,
    width: f32,
    range: Range<'_>,
    slide: &Slide,
    shown: Shown<'_>,
    get: fn(&mut S) -> &mut Slide,
    act: fn(&mut S, Slid, &mut Tx),
) -> El {
    // While its song is on the way a slider can still be used.
    let hot = !matches!(say.can, Can::No(_)) && slide.hot();
    slide.paint.set(Some(Paint {
        kind,
        width,
        hot,
        done: inks.ink,
        rail: inks.rail,
        muted: shown.muted.then_some(inks.ink2),
        dots: look.edge.is_some(),
    }));
    slide.draw(shown.silences);
    let height = kind.height();
    let (across, down) = if kind.upright() {
        (height, width)
    } else {
        (width, height)
    };
    let least = if kind.centred() { -range.end } else { 0. };
    let all = |base: El| base.absolute(0., 0.).size(across, down);
    let cover = |drawn: El| match shown.cover {
        Some(cover) => cover(drawn),
        None => all(drawn),
    };
    let mut base = el()
        .key(say.key)
        .size(across, down)
        .role("slider")
        .label(say.name)
        .focusable(true)
        .no_focus_ring()
        .range_value(range.now, least, range.end)
        .range_step(range.step)
        .a11y_value(range.said)
        .hit()
        .child(cover(all(canvas_live(&slide.line)).a11y_hidden()));
    if kind.upright() {
        base = base.orientation(Orientation::Vertical);
    }
    if kind == Kind::Hue {
        base = base.radius(height * 0.5).linear_gradient(
            std::f32::consts::FRAC_PI_2,
            HUES.map(|(at, colour)| (at, Color::srgb(colour))),
        );
    }
    if say.can == Can::Busy {
        base = base.busy(true).child(sheen(kind, inks, width, shown.still));
    }
    let (side, tall) = kind.knob();
    let axis = kind.axis() - tall * 0.5;
    let (x, y) = if kind.upright() {
        (axis, -side * 0.5)
    } else {
        (-side * 0.5, axis)
    };
    let mut knob = el()
        .absolute(x, y)
        .live_offset(slide.knob())
        .size(side, tall)
        .radius(side * 0.5)
        .fill(inks.ink)
        .opacity(f32::from(hot || kind.stays()))
        .inert()
        .a11y_hidden();
    if kind == Kind::Hue {
        // It has to be seen on every colour.
        knob = knob.fill(Color::WHITE).border(1., Color::BLACK.alpha(0.4));
    }
    // The volume's mark is too small for a ring, which goes round the line.
    let ringed = |base: El, away: f32| base.focus_ring_for(say.key, 2., away, inks.ink);
    if kind != Kind::Volume {
        knob = ringed(knob, 3.);
    }
    let knob = if shown.still {
        knob
    } else {
        motion::moves("slider", knob.opacity_motion(motion::fade(motion::HOVER)))
    };
    base = if kind == Kind::Volume {
        let round = ringed(all(el()).radius(6.), -2.);
        base.child(cover(
            all(el()).inert().a11y_hidden().child(knob).child(round),
        ))
    } else {
        base.child(knob)
    };
    if let Can::No(why) = say.can {
        // Its ring goes round the knob, where it has one.
        base = if kind.stays() {
            base.opacity(0.42)
        } else {
            ring(look, base.radius(6.), false)
        };
        return base.aria_disabled(true).description(why).help(why);
    }
    if let (Some((what, more)), Some(at)) = (shown.tip, slide.pointer()) {
        let tip = float::stamp(look, what, more);
        let wide = float::stamp_width(what, more);
        let x = (at * width - wide * 0.5).clamp(0., (width - wide).max(0.));
        let y = -kind.tip() - float::STAMP;
        base = base.child(tip.w(wide).absolute(x, y).inert());
    }
    let inset = kind.inset();
    let place = move |[x, y, w, h]: [f32; 4]| {
        let (x, w) = if kind.upright() { (h - y, h) } else { (x, w) };
        ((x - inset) / (w - 2. * inset).max(1.)).clamp(0., 1.)
    };
    let muted = shown.muted;
    base.on_pointer_move_local(move |s: &mut S, e, tx| {
        let at = place([e.x, e.y, e.w, e.h]);
        let slide = get(s);
        if e.pressing || slide.pointer == Some(at) {
            tx.live_only();
        } else {
            slide.pointer = Some(at);
        }
    })
    .on_hover_change(move |s: &mut S, inside, _| {
        if !inside {
            get(s).pointer = None;
        }
    })
    .on_focus_change(move |s: &mut S, on, tx| get(s).keys = on && tx.focus_visible())
    .on_drag(move |s: &mut S, drag: &mut Drag, tx| {
        let (x, w) = (drag.x, drag.w);
        let slide = get(s);
        if drag.phase == Phase::Down {
            let was = slide.at();
            let off = x - inset - was * (w - 2. * inset);
            let by_mark = kind == Kind::Volume && !muted && was > 0. && was < 1.;
            slide.grip = if by_mark && off.abs() < 3. { off } else { 0. };
        }
        let at = place([x - slide.grip, drag.y, w, drag.h]);
        let at = if kind == Kind::Volume {
            (at * 100.).round() / 100.
        } else {
            at
        };
        let slid = match drag.phase {
            // Twice in one place is back to the middle.
            Phase::Down if kind.centred() && drag.clicks == 2 => {
                slide.held = None;
                Slid::Release(0.5)
            }
            Phase::Down => {
                slide.keys = false;
                slide.held = Some(at);
                act(s, Slid::Grab, tx);
                Slid::To(at)
            }
            Phase::Move if slide.held.is_none() => return,
            Phase::Move => {
                slide.held = Some(at);
                Slid::To(at)
            }
            Phase::Up if slide.held.take().is_none() => return,
            Phase::Up if drag.cancelled() => Slid::Cancel,
            Phase::Up => Slid::Release(at),
        };
        act(s, slid, tx);
    })
    .on_step(move |s: &mut S, steps, tx| {
        get(s).keys = true;
        act(s, Slid::Step(steps), tx);
    })
    .on_step_limit(move |s: &mut S, end, tx| {
        get(s).keys = true;
        act(s, Slid::End(end), tx);
    })
    .on_set_value(move |s: &mut S, value, tx| {
        let at = ((value - least) / (range.end - least).max(f64::EPSILON)) as f32;
        act(s, Slid::Release(at.clamp(0., 1.)), tx);
    })
}

/// Once round the colours, at the lightness of `Kind::Hue`'s own picks.
const HUES: [(f32, u32); 7] = [
    (0., 0xda3c3c),
    (1. / 6., 0xdada3c),
    (2. / 6., 0x3cda3c),
    (3. / 6., 0x3cdada),
    (4. / 6., 0x3c3cda),
    (5. / 6., 0xda3cda),
    (1., 0xda3c3c),
];

/// While the song is on its way, a light runs along the line. With reduced
/// motion the line is a little lighter instead.
fn sheen(kind: Kind, inks: Inks, width: f32, still: bool) -> El {
    let thick = kind.line(false);
    let track = el()
        .absolute(0., kind.top(thick))
        .size(width, thick)
        .radius(thick * 0.5)
        .inert()
        .a11y_hidden();
    if still {
        return track.fill(inks.ink.alpha(0.28));
    }
    let clear = inks.ink.alpha(0.);
    let light = el()
        .size(0.3 * width, thick)
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [(0., clear), (0.5, inks.ink.alpha(0.7)), (1., clear)],
        )
        .looping(
            LoopSpec::slide(1.4, [-1., 0.], [3.4, 0.])
                .easing(Easing::LINEAR)
                .fps(30.),
        );
    track.clip_rounded(thick * 0.5).child(light)
}
