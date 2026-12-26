//! A live canvas that stands on the seek line, lit as far as the song has come. It grows out of
//! a low line when sound begins, rests on it while the song is silent, and sinks back into it at
//! a pause. Over the words alone in full screen it is one wide band, the bass in its middle. Only
//! mounting and unmounting it need a view commit. The audio tap and the analysis live as long as
//! local sound, the frame wake until it has sunk.

use std::cell::Cell;

use featherplay_audio::{Scope, set_scope};
use featherplay_store::{BarVisualizer, ReduceMotion};
use rune::shape::Gradient;
use rune::{Color, Cx, El, LineCap, Live, LiveShape, Shape, Tx, WakeKey, canvas, canvas_live};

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
/// How high the light of the bass reaches from the window's foot.
const FLOOR: f32 = 170.;
/// Below this the waveform counts as silence.
const SILENCE: f32 = 0.008;

#[derive(Default)]
pub(super) struct Visualizer {
    area: Cell<Option<Area>>,
    running: Option<Box<Running>>,
}

struct Running {
    mode: BarVisualizer,
    scope: Scope,
    /// In the bar, and over the words alone. Only one of them shows anything, so that
    /// neither is ever drawn in the other's place.
    canvas: [LiveShape; 2],
    band: bool,
    line: Thread,
    /// The light of the bass, from 0 to 1, and as it is shown.
    bass: f32,
    shown: Live<f32>,
    /// Whether the output is listened to.
    taps: bool,
    /// How far it has grown out of its rest.
    stands: Motion,
    last: f64,
}

impl Running {
    fn new(mode: BarVisualizer, band: bool, now: f64) -> Self {
        Self {
            mode,
            scope: Scope::new(),
            canvas: Default::default(),
            band,
            line: Thread::default(),
            bass: 0.,
            shown: Live::new(0.),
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

    /// The light is up at once with a beat and goes down slowly.
    fn light(&mut self, bass: f32) {
        // The level counts decibels, and hardly moves between two beats.
        let bass = ((bass - 0.25) / 0.65).clamp(0., 1.).powi(2);
        self.bass += (bass - self.bass) * if bass > self.bass { 0.5 } else { 0.14 };
        let shown = self.bass * self.stands.value();
        self.shown.set((shown * 256.).round() / 256.);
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

#[derive(Clone, Copy)]
struct Area {
    span: f32,
    height: f32,
    /// It leaves out the buttons over the middle of the line.
    parted: bool,
    /// The wide one over the words alone, the same to both sides of its middle.
    band: bool,
    /// The bass lights the window's foot behind it.
    floor: bool,
    /// Whether it is high enough for the marks over the bars.
    caps: bool,
    strength: f32,
}

impl Area {
    /// How much of it shows this far along.
    fn shows(self, x: f32) -> f32 {
        let from = (x - self.span * 0.5).abs();
        let clear = if self.band {
            smooth((1. - from / (self.span * 0.5)) / 0.6)
        } else if self.parted {
            ((from - 112.) / 26.).clamp(0., 1.)
        } else {
            1.
        };
        clear * self.strength
    }

    /// How far along the song this place stands for. In the wide one it goes from the middle
    /// out to both sides.
    fn along(self, x: f32) -> f32 {
        if self.band {
            (x - self.span * 0.5).abs()
        } else {
            x
        }
    }

    /// How far the waveform may swing here. It lies still where it ends.
    fn swings(self, x: f32) -> f32 {
        let end = smooth(x.min(self.span - x) / 40.);
        let from = (x - self.span * 0.5).abs();
        if self.band {
            smooth((1. - from / (self.span * 0.5)) / 0.8)
        } else if self.parted {
            end * smooth((from - 112.) / 56.)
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

/// `alone` while the rest of the bar is away.
pub(super) fn view(s: &State, cx: &Cx<State>, p: &Places, alone: bool) -> Option<El> {
    let visualizer = &s.controls.visualizer;
    // It stands on the line, on either side of the buttons. Where the line is
    // hardly wider than they are it is low enough to lie under them.
    let (height, foot) = match p.class {
        Class::Narrow => (9., 65.),
        Class::Medium => (8., 69.),
        _ => (40., 69.),
    };
    let band = alone && crate::lyrics::karaoke(s);
    let (left, span, height) = if band {
        let span = (p.width - 48.).min(760.);
        ((p.width - span) * 0.5, span, 56.)
    } else {
        (p.line.0, p.line.1, height)
    };
    let area = Area {
        span,
        height,
        parted: p.class >= Class::Wide && !alone,
        band,
        floor: alone && !band && s.settings.bar_visualizer == BarVisualizer::Blocks,
        caps: height >= 40.,
        strength: if p.class == Class::Narrow && !alone {
            0.5
        } else {
            1.
        },
    };
    visualizer
        .area
        .set((!cx.is_reduced_motion()).then_some(area));
    if cx.is_reduced_motion()
        || s.settings.bar_visualizer == BarVisualizer::Off
        || s.current().is_none()
        || !local(s)
    {
        return None;
    }
    let canvas = &visualizer.running.as_ref()?.canvas[usize::from(band)];
    Some(
        canvas_live(canvas)
            .key("bar-visualizer")
            .absolute(left, foot - height)
            .size(area.span, area.height)
            .inert()
            .a11y_hidden(),
    )
}

/// Behind the bars in full screen, while the controls are away: a light from below that
/// answers the bass, in the colour of the light on the page. It is one still gradient, and
/// only how much of it shows changes.
pub(super) fn floor(s: &State, (width, height): (f32, f32)) -> Option<El> {
    let v = &s.controls.visualizer;
    let r = v
        .running
        .as_ref()
        .filter(|_| v.area.get().is_some_and(|a| a.floor))?;
    let lit = s.song.floor()?;
    // It rises from under the bars and is gone before it comes to the sides.
    let stops =
        [0., 0.2, 0.4, 0.6, 0.8, 1.].map(|at| (at, lit.alpha(lit.a * (1. - smooth(at)).powf(1.5))));
    let round = Gradient::radial([width * 0.5, FLOOR], [width * 0.46, FLOOR], stops);
    Some(
        canvas(Shape::new().rect_gradient([0., 0., width, FLOOR], round))
            .key("bass-light")
            .absolute(0., height - FLOOR)
            .size(width, FLOOR)
            .live_opacity(&r.shown)
            .inert()
            .a11y_hidden(),
    )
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
    let end = s.landing().filter(|end| *end > 0);
    let share = end.map_or(0., |end| s.position_ms as f32 / end as f32);
    let running = &mut s.controls.visualizer.running;
    // At a pause it has to sink first. Out of sight it need not.
    let sinks = running
        .as_ref()
        .is_some_and(|r| tx.window_visible() && (r.stands.open() || r.stands.moving()));
    let Some(area) = area.filter(|_| sounds || sinks) else {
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
        let r = running.insert(Box::new(Running::new(mode, area.band, now)));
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
    // In its other place it grows anew.
    if r.band != area.band {
        r.band = area.band;
        r.canvas[usize::from(!area.band)].set(Shape::new());
        r.stands.jump(false);
        r.stands.step(sounds, (&*tx).into());
    }
    if now >= r.last + FRAME {
        let elapsed = (now - r.last) as f32;
        r.last = now;
        r.stands.step(sounds, (&*tx).into());
        let ink = Ink {
            lit: s.look.light.ink,
            rest: s.look.light.rail,
            to: share * if area.band { 0.5 } else { 1. } * area.span,
            stands: r.stands.value(),
        };
        let (scope, line) = (&mut r.scope, &mut r.line);
        r.canvas[usize::from(area.band)].update(|shape| {
            let shape = shape.view_box(area.span, area.height);
            match mode {
                BarVisualizer::Blocks => {
                    let across = if area.band { 0.5 } else { 1. } * area.span;
                    let bands = (across / 6.).round().clamp(16., 128.) as usize;
                    // While it sinks the bars stay as they last were.
                    if sounds || scope.levels().len() != bands {
                        scope.spectrum(bands, elapsed);
                    }
                    bars(shape, area, ink, scope.levels(), scope.peaks())
                }
                BarVisualizer::Line => {
                    let count = (area.span / 10.).round().clamp(24., 144.) as usize;
                    if sounds {
                        line.follow(scope.wave(count).0, elapsed);
                    }
                    waveform(shape, area, ink, line)
                }
                BarVisualizer::Off => shape,
            }
        });
        let bass = if area.floor { r.scope.bass() } else { 0. };
        r.light(bass);
    }
    tx.wake_at_key(WAKE, r.last + FRAME);
    false
}

fn bars(mut shape: Shape, area: Area, ink: Ink, levels: &[f32], peaks: &[f32]) -> Shape {
    let sides = if area.band { 2 } else { 1 };
    let pitch = area.span / (levels.len() * sides) as f32;
    let width = (pitch * 0.5).max(3.);
    let (cap, clear, faint) = CAP;
    let most = area.height - if area.caps { cap + clear } else { 0. };
    let high = |level: f32| (level * most * ink.stands).round();
    for (i, (&level, &peak)) in levels.iter().zip(peaks).enumerate() {
        let h = high(level).max(STUB);
        let top = (high(peak) + clear).max(h + clear);
        for side in 0..sides {
            // The bass begins in the middle of the wide one.
            let slot = match (area.band, side) {
                (false, _) => i,
                (true, 0) => levels.len() + i,
                (true, _) => levels.len() - 1 - i,
            };
            let x = slot as f32 * pitch + (pitch - width) / 2.;
            let shows = area.shows(x + width * 0.5);
            if shows <= 0. {
                continue;
            }
            let ink = ink.at(area.along(x + width * 0.5), (level / LOUD).min(1.), shows);
            let at = [x, area.height - h, width, h];
            shape = shape.rounded_rect_corners(at, [1.5, 1.5, 0., 0.], ink);
            if area.caps && top > h + clear {
                let at = [x, area.height - top - cap, width, cap];
                shape = shape.rect(at, ink.alpha(ink.a * faint));
            }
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
        [x, mid - sample * swing]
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
        let x = (previous[0] + next[0]) * 0.5;
        let shows = area.shows(x);
        let ink = ink.at(area.along(x), line.loud, shows);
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

    const AREA: Area = Area {
        span: 480.,
        height: 40.,
        parted: false,
        band: false,
        floor: false,
        caps: true,
        strength: 1.,
    };

    const INK: Ink = Ink {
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
    }

    #[test]
    fn over_the_words_alone_the_bass_is_in_the_middle_and_both_sides_are_one() {
        let area = Area { band: true, ..AREA };
        let mut levels = [0.; 16];
        levels[0] = 1.;
        let all = rects(&bars(Shape::new(), area, INK, &levels, &levels));
        let bass: Vec<f32> = all
            .iter()
            .filter(|(at, _)| at[3] > STUB)
            .map(|(at, _)| at[0] + at[2] * 0.5 - area.span * 0.5)
            .collect();
        assert_eq!(bass.len(), 2);
        assert!((bass[0] + bass[1]).abs() < 0.01 && bass[0].abs() < 10.);

        // How far the song has come is told alike on both sides.
        let half = Ink {
            to: area.span * 0.25,
            ..INK
        };
        for op in &bars(Shape::new(), area, half, &levels, &levels).ops {
            if let Op::RectCorners(bar) = op {
                let from = (bar.rect[0] + bar.rect[2] * 0.5 - area.span * 0.5).abs();
                assert_eq!(bar.color.r > 0.5, from < half.to, "{from}");
            }
        }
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
