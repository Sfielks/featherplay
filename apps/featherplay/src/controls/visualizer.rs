//! One live canvas for the player bar and the sound on the full-screen page.
//! The audio tap lasts as long as visible local playback. The frame wake
//! lasts until the drawing comes to rest.

mod reflection;

use std::cell::Cell;

use featherplay_audio::{Scope, set_scope};
use featherplay_store::{BarVisualizer, ReduceMotion};
use rune::{Color, Cx, El, LineCap, Live, LiveShape, Shape, Tx, WakeKey, canvas_live};

use super::bar::Places;
use super::panels;
use crate::State;
use crate::scene::smooth;
use crate::ui::motion::{Motion, speed};
use crate::ui::size::Class;

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-wave"));
const FRAME: f64 = 1. / 30.;
/// How much of its ink a bar or the line keeps in silence.
const QUIET: f32 = 0.45;
/// How high a bar is in silence.
const STUB: f32 = 2.;
/// The share of the height at which a bar has all its ink.
const LOUD: f32 = 0.3;
/// The mark over a bar where it was highest, the least room between the two, and its ink.
const CAP: (f32, f32, f32) = (1.5, 2.5, 0.5);
/// Below this the waveform counts as silence.
const SILENCE: f32 = 0.008;

#[derive(Default)]
pub(super) struct Visualizer {
    area: Cell<Option<Area>>,
    page: Cell<Option<reflection::Place>>,
    running: Option<Box<Running>>,
}

struct Running {
    mode: BarVisualizer,
    scope: Scope,
    canvas: LiveShape,
    line: Thread,
    page: Option<Box<reflection::Drawing>>,
    /// Whether the output is listened to.
    taps: bool,
    /// How far it has grown out of its rest.
    stands: Motion,
    last: f64,
}

impl Running {
    fn new(mode: BarVisualizer, now: f64) -> Self {
        Self {
            mode,
            scope: Scope::new(),
            canvas: Default::default(),
            line: Thread::default(),
            page: None,
            taps: false,
            stands: Motion::paced(speed::REVEAL, speed::CLOSE),
            last: now,
        }
    }

    fn tap(&mut self, on: bool) {
        if self.taps != on {
            self.taps = on;
            set_scope(on);
        }
    }

    fn paint(&self, area: Area, page: Option<reflection::Place>, mut ink: Ink) {
        ink.stands = self.stands.value();
        let sound = Sound::new(self.mode, &self.scope, &self.line);
        self.canvas.update(|shape| {
            let [w, h] = page.map_or([area.span, area.height], |p| p.size);
            let shape = shape.view_box(w, h);
            if let Some((place, drawing)) = page.zip(self.page.as_deref()) {
                drawing.draw(shape, place, area, ink, sound)
            } else {
                sound.bar(shape, area, ink)
            }
        });
    }

    fn read(&mut self, area: Area, elapsed: f32, sounds: bool) -> bool {
        match self.mode {
            BarVisualizer::Blocks => {
                let bands = area.bands();
                // While it sinks the bars stay as they last were.
                (sounds || self.scope.levels().len() != bands)
                    && self.scope.spectrum(bands, elapsed)
            }
            BarVisualizer::Line => {
                let count = if self.page.as_ref().is_some_and(|p| !p.home()) {
                    128
                } else {
                    area.samples()
                };
                if sounds {
                    self.line.follow(self.scope.wave(count).0, elapsed);
                }
                self.line.loud > 0. || self.line.points.iter().any(|v| v.abs() >= 0.001)
            }
            BarVisualizer::Off => unreachable!(),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.tap(false);
    }
}

/// The waveform as it is drawn: what it last was dies away where the sound stops.
#[derive(Default)]
struct Thread {
    points: Vec<f32>,
    /// From 0 in silence to 1.
    loud: f32,
}

impl Thread {
    fn follow(&mut self, points: &[f32], elapsed: f32) {
        let sounds = points.iter().any(|v| v.abs() >= SILENCE);
        if sounds || self.points.len() != points.len() {
            self.points.clear();
            self.points.extend_from_slice(points);
        } else {
            let left = (-9. * elapsed).exp();
            for v in &mut self.points {
                *v = if v.abs() < 0.001 { 0. } else { *v * left };
            }
        }
        let way = if sounds { 8. } else { -4. } * elapsed;
        self.loud = (self.loud + way).clamp(0., 1.);
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Area {
    span: f32,
    height: f32,
    /// It leaves out the buttons over the middle of the line.
    parted: Option<f32>,
    /// The bar's top left within the shared canvas.
    origin: [f32; 2],
    /// Whether it is high enough for the marks over the bars.
    caps: bool,
    strength: f32,
}

impl Area {
    fn bands(self) -> usize {
        (self.span / 6.).round().clamp(16., 128.) as usize
    }

    fn samples(self) -> usize {
        (self.span / 10.).round().clamp(24., 144.) as usize
    }

    fn rise(self) -> f32 {
        self.height - if self.caps { CAP.0 + CAP.1 } else { 0. }
    }

    /// The whole mark must clear the buttons, including both ends of a stroke.
    fn shows(self, x: f32, half: f32) -> f32 {
        let from = (x - self.span * 0.5).abs();
        let clear = if let Some(edge) = self.parted {
            ((from - half - edge) / 26.).clamp(0., 1.)
        } else {
            1.
        };
        clear * self.strength
    }

    /// How far the waveform may swing here. It lies still where it ends.
    fn swings(self, x: f32) -> f32 {
        let end = smooth(x.min(self.span - x) / 40.);
        let from = (x - self.span * 0.5).abs();
        if let Some(edge) = self.parted {
            end * smooth((from - edge) / 56.)
        } else {
            end
        }
    }
}

/// The song has come this far across it, and this much of it has grown.
#[derive(Clone, Copy)]
struct Ink {
    lit: Color,
    rest: Color,
    to: f32,
    stands: f32,
}

impl Ink {
    fn new(s: &State, span: f32) -> Self {
        let end = s.landing().filter(|end| *end > 0);
        let share = end.map_or(0., |end| s.position_ms as f32 / end as f32);
        Self {
            lit: s.look.light.ink,
            rest: s.look.light.rail,
            to: share * span,
            stands: 1.,
        }
    }

    /// `loud` from 0 in silence to 1.
    fn at(self, along: f32, loud: f32, shows: f32) -> Color {
        let ink = if along < self.to { self.lit } else { self.rest };
        ink.alpha(ink.a * shows * self.stands * (QUIET + (1. - QUIET) * loud))
    }
}

fn local(s: &State) -> bool {
    s.controls
        .speakers
        .as_ref()
        .is_none_or(|v| panels::active(&v.output).is_none())
}

/// Measure the line after both clocks. Allow for the stroke and rounding on
/// odd widths, then leave at least one full fade on each side of the buttons.
fn place(p: &Places) -> (f32, Area) {
    let edge = p.transport_radius() + 2.;
    let split = p.likes() && p.line.1 * 0.5 >= edge + 40.;
    let (height, foot) = match p.class {
        Class::Narrow => (4., 64.),
        _ if split => (40., 69.),
        _ => (8., 69.),
    };
    let area = Area {
        span: p.line.1,
        height,
        parted: split.then_some(edge),
        origin: [0., 0.],
        caps: split,
        strength: if p.class == Class::Narrow { 0.5 } else { 1. },
    };
    (foot, area)
}

/// `alone` while the rest of the bar is away.
pub(super) fn view(s: &State, cx: &Cx<State>, p: &Places, alone: bool) -> Option<El> {
    let visualizer = &s.controls.visualizer;
    let (foot, mut area) = place(p);
    let enabled = !cx.is_reduced_motion()
        && s.settings.bar_visualizer != BarVisualizer::Off
        && s.current().is_some()
        && local(s);
    let page = if enabled {
        reflection::place(s, cx, p, foot, alone)
    } else {
        None
    };
    let old = visualizer.page.replace(page);
    if let Some(page) = page {
        area.origin = page.bar_origin(area.height);
    }
    // Keep the seek line measured even while Off. The poll that turns it
    // on can then start listening before the first sound frame.
    let previous = visualizer
        .area
        .replace((!cx.is_reduced_motion()).then_some(area));
    if !enabled {
        return None;
    }
    let r = visualizer.running.as_ref()?;
    // A view change can fall between two sound frames. Reuse the same
    // samples at the new size so F11 never stretches the previous picture.
    if previous != Some(area) || old.map(|p| p.size) != page.map(|p| p.size) {
        r.paint(area, page, Ink::new(s, area.span));
    }
    let canvas = &r.canvas;
    if let Some(place) = page {
        return Some(place.canvas(canvas));
    }
    Some(
        canvas_live(canvas)
            .key("bar-visualizer")
            .absolute(p.line.0, foot - area.height)
            .size(area.span, area.height)
            .inert()
            .a11y_hidden(),
    )
}

pub(super) fn card_ink(s: &State) -> Option<&Live<f32>> {
    let v = &s.controls.visualizer;
    v.page.get()?;
    let drawing = v.running.as_ref()?.page.as_ref()?;
    (!drawing.home()).then_some(&drawing.card)
}

#[cfg(all(test, feature = "probe"))]
pub(crate) fn listens(s: &State) -> bool {
    let running = s.controls.visualizer.running.as_ref();
    running.is_some_and(|r| r.taps)
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mode = s.settings.bar_visualizer;
    let player = s.player.as_deref();
    let sounds = player.is_some_and(|p| p.playing && p.audible && !p.loading && p.volume > 0.);
    let area = s.controls.visualizer.area.get().filter(|_| {
        mode != BarVisualizer::Off
            && !s.hidden
            && !crate::account::pending(s)
            && s.settings.reduce_motion != ReduceMotion::On
            && player.is_some_and(|p| p.current.is_some())
            && local(s)
    });
    let area = area.map(|a| (a, Ink::new(s, a.span)));
    let page = s.controls.visualizer.page.get();
    let leaving = page.is_some() && !crate::lyrics::immersive(s);
    let running = &mut s.controls.visualizer.running;
    // At a pause it has to sink first. Out of sight it need not.
    let sinks = running
        .as_ref()
        .is_some_and(|r| tx.window_visible() && (r.stands.open() || r.stands.moving()));
    let Some((area, ink)) = area.filter(|_| sounds || sinks) else {
        if running.take().is_some() {
            tx.cancel_wake(WAKE);
            return true;
        }
        return false;
    };
    let now = tx.clock();
    let other = running.as_ref().is_some_and(|r| r.mode != mode);
    if other {
        *running = None;
    }
    let Some(r) = running else {
        // Out of sight it doesn't begin. Rune polls when the window shows.
        if !sounds || !tx.window_visible() {
            tx.cancel_wake(WAKE);
            return other;
        }
        let r = running.insert(Box::new(Running::new(mode, now)));
        r.tap(true);
        r.stands.step(true, (&*tx).into());
        tx.wake_at_key(WAKE, now + FRAME);
        return true;
    };
    // Covered or minimised: nothing listens, the bars stay as they are, and go on
    // from there when the window shows again (Rune polls once at the change).
    r.tap(sounds && tx.window_visible());
    if !tx.window_visible() {
        tx.cancel_wake(WAKE);
        return false;
    }
    if r.stands.open() != sounds {
        r.stands.step(sounds, (&*tx).into());
    }
    if let Some(place) = page {
        let drawing = r.page.get_or_insert_with(Default::default);
        if drawing.travel.open() != place.away {
            drawing.travel.step(place.away, (&*tx).into());
        }
    } else {
        r.page = None;
    }
    let mut dirty = false;
    if now >= r.last + FRAME {
        let elapsed = (now - r.last) as f32;
        r.last = now;
        r.stands.step(sounds, (&*tx).into());
        let active = r.read(area, elapsed, sounds);
        let mut paint = true;
        if let Some((place, drawing)) = page.zip(r.page.as_deref_mut()) {
            let returning = !drawing.home();
            let still = drawing.resting();
            drawing.travel.step(place.away, (&*tx).into());
            dirty = (returning || leaving) && drawing.home();
            drawing.follow(place, Sound::new(mode, &r.scope, &r.line), active);
            // Even in silence the baseline shows the current position.
            paint = drawing.home() || !still || !drawing.resting();
        }
        if paint {
            r.paint(area, page, ink);
        }
    }
    // When the page has gone quiet the playback clock still polls for new sound.
    // High contrast draws plain ink on those same ticks.
    if !r.stands.moving()
        && r.page
            .as_ref()
            .is_some_and(|p| p.resting() || (s.theme.high_contrast && !p.travel.moving()))
    {
        tx.cancel_wake(WAKE);
    } else {
        tx.wake_at_key(WAKE, r.last + FRAME);
    }
    dirty
}

#[derive(Clone, Copy)]
enum Sound<'a> {
    Bars(&'a Scope),
    Line(&'a Thread),
}

impl<'a> Sound<'a> {
    fn new(mode: BarVisualizer, scope: &'a Scope, line: &'a Thread) -> Self {
        match mode {
            BarVisualizer::Blocks => Self::Bars(scope),
            BarVisualizer::Line => Self::Line(line),
            BarVisualizer::Off => unreachable!(),
        }
    }

    fn bar(self, shape: Shape, area: Area, ink: Ink) -> Shape {
        match self {
            Self::Bars(scope) => bars(shape, area, ink, scope.levels(), scope.peaks()),
            Self::Line(line) => waveform(shape, area, ink, line),
        }
    }
}

fn bars(mut shape: Shape, area: Area, ink: Ink, levels: &[f32], peaks: &[f32]) -> Shape {
    let pitch = area.span / levels.len() as f32;
    let width = (pitch * 0.5).max(3.).min(pitch);
    let (cap, clear, faint) = CAP;
    let most = area.rise();
    let high = |level: f32| (level * most * ink.stands).round();
    for (i, (&level, &peak)) in levels.iter().zip(peaks).enumerate() {
        let h = high(level).max(STUB);
        let top = (high(peak) + clear).max(h + clear);
        let x = i as f32 * pitch + (pitch - width) / 2.;
        let shows = area.shows(x + width * 0.5, width * 0.5);
        if shows <= 0. {
            continue;
        }
        let ink = ink.at(x + width * 0.5, (level / LOUD).min(1.), shows);
        let at = [
            area.origin[0] + x,
            area.origin[1] + area.height - h,
            width,
            h,
        ];
        shape = shape.rounded_rect_corners(at, [1.5, 1.5, 0., 0.], ink);
        if area.caps && top > h + clear {
            let at = [
                area.origin[0] + x,
                area.origin[1] + area.height - top - cap,
                width,
                cap,
            ];
            shape = shape.rect(at, ink.alpha(ink.a * faint));
        }
    }
    shape
}

fn waveform(mut shape: Shape, area: Area, ink: Ink, line: &Thread) -> Shape {
    let points = &line.points;
    if points.len() < 2 {
        return shape;
    }
    let mid = area.height * 0.5;
    let last = points.len() - 1;
    let point = |i: usize| {
        let sample =
            (points[i.saturating_sub(1)] + 2. * points[i] + points[(i + 1).min(last)]) * 0.25;
        let x = 1. + (area.span - 2.) * i as f32 / last as f32;
        let swing = (mid - 1.) * area.swings(x) * ink.stands;
        [area.origin[0] + x, area.origin[1] + mid - sample * swing]
    };
    // One stroke as far as the ink is the same: where two that can be seen through met,
    // there would be a dot.
    let mut run: Option<(Color, Vec<[f32; 2]>)> = None;
    let drawn = |shape: Shape, run: Option<(Color, Vec<[f32; 2]>)>| match run {
        Some((ink, points)) => shape.stroke_with(points, false, 1.6, LineCap::Butt, ink),
        None => shape,
    };
    let mut previous = point(0);
    for i in 1..=last {
        let next = point(i);
        let x = (previous[0] + next[0]) * 0.5 - area.origin[0];
        let shows = area.shows(x, (next[0] - previous[0]) * 0.5);
        let ink = ink.at(x, line.loud, shows);
        match &mut run {
            Some((same, points)) if *same == ink => points.push(next),
            _ => {
                shape = drawn(shape, run.take());
                run = (shows > 0.).then(|| (ink, vec![previous, next]));
            }
        }
        previous = next;
    }
    shape = drawn(shape, run);
    shape
}

#[cfg(test)]
mod tests {
    use rune::shape::Op;

    use super::*;

    pub(super) const AREA: Area = Area {
        span: 480.,
        height: 40.,
        parted: None,
        origin: [0., 0.],
        caps: true,
        strength: 1.,
    };

    pub(super) const INK: Ink = Ink {
        lit: Color::WHITE,
        rest: Color::BLACK,
        to: 100.,
        stands: 1.,
    };

    /// The rectangles of a shape, each with how much of its ink it has.
    fn rects(shape: &Shape) -> Vec<([f32; 4], f32)> {
        let rects = shape.ops.iter().filter_map(|op| match op {
            Op::RectCorners(bar) => Some((bar.rect, bar.color.a)),
            Op::Rect { rect, color, .. } => Some((*rect, color.a)),
            _ => None,
        });
        rects.collect()
    }

    /// Measure the actual rectangles and strokes, without building a window at each width.
    fn in_the_bar(mode: BarVisualizer, draw: impl Fn(Area) -> Shape) {
        let (mut missing, mut overlap, mut narrow_overlap) = (None, None, None);
        for width in 480..=2560 {
            for end in ["4:14", "7:00:00"] {
                let p = Places::new(width as f32).timed(end);
                let (foot, area) = place(&p);
                let left = p.line.0;
                let shape = draw(area);
                if shape.ops.is_empty() {
                    missing.get_or_insert((width, end));
                }
                let mut clear = |x: f32, y: f32, right: f32, bottom: f32| {
                    let (x, right) = (left + x, left + right);
                    let top = foot - area.height + y;
                    // Above the seek rail, between its clocks. On the narrow bar all
                    // the controls, the cover and both lines of the name are above it.
                    let narrow = p.class == Class::Narrow;
                    let edge = p.transport_radius();
                    let beside = right <= p.width * 0.5 - edge || x >= p.width * 0.5 + edge;
                    assert!(x >= p.line.0 && right <= p.line.0 + p.line.1);
                    let bottom = foot - area.height + bottom;
                    if narrow && (top < 60. || bottom > 64.5) {
                        narrow_overlap.get_or_insert((width, top, bottom));
                    } else if !narrow && (top < 56. && !beside || bottom > 71.) {
                        overlap.get_or_insert((width, end, x, right, top));
                    }
                };
                for ([x, y, w, h], a) in rects(&shape) {
                    assert!(a > 0.);
                    clear(x, y, x + w, y + h);
                }
                for op in &shape.ops {
                    if let Op::Stroke {
                        points,
                        width,
                        color,
                        ..
                    } = op
                    {
                        assert!(color.a > 0.);
                        let r = width * 0.5;
                        for pair in points.windows(2) {
                            let [[x, y], [to, next]] = [pair[0], pair[1]];
                            clear(x - r, y.min(next) - r, to + r, y.max(next) + r);
                        }
                    }
                }
            }
        }
        assert!(
            missing.is_none() && overlap.is_none() && narrow_overlap.is_none(),
            "{mode:?}: missing {missing:?}, over a control {overlap:?}, narrow {narrow_overlap:?}"
        );
    }

    #[test]
    fn silence_is_a_low_line_of_bars_and_a_peak_stands_clear_of_its_bar() {
        let drawn = |area: Area, levels: &[f32], peaks: &[f32]| {
            rects(&bars(Shape::new(), area, INK, levels, peaks))
        };
        let quiet = drawn(AREA, &[0.; 16], &[0.; 16]);
        assert_eq!(quiet.len(), 16);
        assert!(
            quiet
                .iter()
                .all(|&([_, y, _, h], a)| { (y, h) == (AREA.height - STUB, STUB) && a < 0.5 })
        );

        let loud = drawn(AREA, &[0.5; 16], &[0.9; 16]);
        assert_eq!(loud.len(), 32);
        for pair in loud.chunks(2) {
            let ([_, bar, ..], [_, cap, _, tall]) = (pair[0].0, pair[1].0);
            assert!(cap >= 0. && cap + tall < bar, "{pair:?}");
        }
        // One that has come down to its bar is part of it, and a low one has none.
        assert_eq!(drawn(AREA, &[1.; 16], &[1.; 16]).len(), 16);
        let low = Area {
            height: 8.,
            caps: false,
            ..AREA
        };
        assert_eq!(drawn(low, &[0.2; 16], &[0.9; 16]).len(), 16);
        in_the_bar(BarVisualizer::Blocks, |area| {
            let n = area.bands();
            bars(Shape::new(), area, INK, &[0.9; 128][..n], &[1.; 128][..n])
        });
    }

    /// Loud, then nothing: it goes down step by step, to a faint line that stays.
    #[test]
    fn the_line_dies_away_and_begins_and_ends_on_its_middle() {
        let swing = |line: &Thread| {
            let shape = waveform(Shape::new(), AREA, INK, line);
            let ends: Vec<f32> = shape
                .ops
                .iter()
                .flat_map(|op| match op {
                    Op::Stroke { points, .. } => points.iter().map(|p| p[1]),
                    _ => unreachable!(),
                })
                .map(|y| (y - AREA.height * 0.5).abs())
                .collect();
            assert!(ends[0] < 0.1 && ends[ends.len() - 1] < 0.1, "{ends:?}");
            ends.into_iter().fold(0., f32::max)
        };
        let mut line = Thread::default();
        for _ in 0..10 {
            line.follow(&[0.8; 48], FRAME as f32);
        }
        let (mut was, mut loud) = (swing(&line), line.loud);
        assert!(was > 10. && loud == 1.);
        for _ in 0..40 {
            line.follow(&[0.; 48], FRAME as f32);
            let now = swing(&line);
            assert!(
                now <= was && now >= was * 0.6 || now < 0.2,
                "{was} to {now}"
            );
            assert!(loud - line.loud < 0.2);
            (was, loud) = (now, line.loud);
        }
        assert_eq!((was, loud), (0., 0.));
        in_the_bar(BarVisualizer::Line, |area| {
            let line = Thread {
                points: vec![1.; area.samples()],
                loud: 1.,
            };
            waveform(Shape::new(), area, INK, &line)
        });
    }

    #[cfg(feature = "probe")]
    #[test]
    fn tap_requires_visible_local_playback_and_motion() {
        use featherplay_controller::controller::{SpeakerOutput, SpeakersState};

        let mut s = crate::probe::start("now-playing", true).unwrap();
        let mut tx = Tx::default();
        let active = |s: &mut State, tx: &mut Tx| {
            poll(s, tx);
            s.controls.visualizer.running.is_some()
        };
        s.controls.visualizer.area.set(Some(AREA));
        s.settings.bar_visualizer = BarVisualizer::Blocks;
        s.settings.reduce_motion = ReduceMotion::System;
        assert!(!active(&mut s, &mut tx));
        let p = s.player.as_mut().unwrap();
        p.playing = true;
        p.audible = true;
        p.loading = false;
        p.volume = 0.5;
        assert!(active(&mut s, &mut tx));
        s.hidden = true;
        assert!(!active(&mut s, &mut tx));
        s.hidden = false;
        s.settings.reduce_motion = ReduceMotion::On;
        assert!(!active(&mut s, &mut tx));
        s.settings.reduce_motion = ReduceMotion::System;
        s.controls.visualizer.area.set(None);
        assert!(!active(&mut s, &mut tx));
        s.controls.visualizer.area.set(Some(AREA));
        s.settings.bar_visualizer = BarVisualizer::Line;
        assert!(active(&mut s, &mut tx));
        s.controls.speakers = Some(SpeakersState {
            searching: false,
            speakers: Vec::new(),
            output: SpeakerOutput::Connecting {
                id: "speaker".into(),
                name: "Speaker".into(),
            },
        });
        assert!(!active(&mut s, &mut tx));
        s.controls.speakers = None;
        assert!(active(&mut s, &mut tx));
        // Without sound it goes back to rest, and out of sight at once.
        let stands = |s: &State| {
            s.controls
                .visualizer
                .running
                .as_ref()
                .unwrap()
                .stands
                .open()
        };
        s.player.as_mut().unwrap().volume = 0.;
        assert!(active(&mut s, &mut tx) && !stands(&s));
        assert!(!listens(&s));
        s.hidden = true;
        assert!(!active(&mut s, &mut tx));
        s.hidden = false;
        assert!(!active(&mut s, &mut tx));
        s.player.as_mut().unwrap().volume = 0.5;
        assert!(active(&mut s, &mut tx) && stands(&s));
        s.settings.bar_visualizer = BarVisualizer::Off;
        assert!(!active(&mut s, &mut tx));
        s.settings.bar_visualizer = BarVisualizer::Line;
        s.player.as_mut().unwrap().current = None;
        assert!(!active(&mut s, &mut tx));
    }
}
