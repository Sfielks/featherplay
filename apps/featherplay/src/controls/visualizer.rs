//! A live canvas that stands on the seek line, lit as far as the song has come. Only mounting and unmounting it need a view
//! commit. The audio tap, analysis and frame wake live as long as local sound.

use std::cell::Cell;

use featherplay_audio::{Scope, set_scope};
use featherplay_store::{BarVisualizer, ReduceMotion};
use rune::{Color, Cx, El, LineCap, LiveShape, Shape, Tx, WakeKey, canvas_live};

use super::bar::Places;
use super::panels;
use crate::State;
use crate::ui::size::Class;

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-wave"));
const FRAME: f64 = 1. / 30.;

#[derive(Default)]
pub(super) struct Visualizer {
    area: Cell<Option<Area>>,
    running: Option<Box<Running>>,
}

struct Running {
    mode: BarVisualizer,
    scope: Scope,
    canvas: LiveShape,
    last: f64,
}

impl Drop for Running {
    fn drop(&mut self) {
        set_scope(false);
    }
}

#[derive(Clone, Copy)]
struct Area {
    span: f32,
    height: f32,
    /// It leaves out the buttons over the middle of the line.
    parted: bool,
    strength: f32,
}

impl Area {
    /// How much of it shows this far along.
    fn shows(self, x: f32) -> f32 {
        let from = (x - self.span * 0.5).abs();
        let clear = if self.parted {
            ((from - 112.) / 26.).clamp(0., 1.)
        } else {
            1.
        };
        clear * self.strength
    }
}

/// The song has come this far across it.
#[derive(Clone, Copy)]
struct Ink {
    lit: Color,
    rest: Color,
    to: f32,
}

impl Ink {
    fn at(self, x: f32) -> Color {
        if x < self.to { self.lit } else { self.rest }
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
    let area = Area {
        span: p.line.1,
        height,
        parted: p.class >= Class::Wide && !alone,
        strength: if p.class == Class::Narrow && !alone {
            0.5
        } else {
            1.
        },
    };
    let (x, y) = (p.line.0, foot - height);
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
    let canvas = &visualizer.running.as_ref()?.canvas;
    Some(
        canvas_live(canvas)
            .key("bar-visualizer")
            .absolute(x, y)
            .size(area.span, area.height)
            .inert()
            .a11y_hidden(),
    )
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mode = s.settings.bar_visualizer;
    let area = s.controls.visualizer.area.get().filter(|_| {
        mode != BarVisualizer::Off
            && !s.hidden
            && !crate::account::pending(s)
            && s.settings.reduce_motion != ReduceMotion::On
            && s.player.as_deref().is_some_and(|p| {
                p.current.is_some() && p.playing && p.audible && !p.loading && p.volume > 0.
            })
            && local(s)
    });
    let end = s.landing().filter(|end| *end > 0);
    let share = end.map_or(0., |end| s.position_ms as f32 / end as f32);
    let running = &mut s.controls.visualizer.running;
    let Some(area) = area else {
        if running.take().is_some() {
            tx.cancel_wake(WAKE);
            return true;
        }
        return false;
    };
    let now = tx.clock();
    if running.as_ref().is_some_and(|r| r.mode != mode) {
        *running = None;
    }
    let Some(r) = running else {
        set_scope(true);
        *running = Some(Box::new(Running {
            mode,
            scope: Scope::new(),
            canvas: LiveShape::default(),
            last: now,
        }));
        tx.wake_at_key(WAKE, now + FRAME);
        return true;
    };
    // Covered or minimised: the bars stay as they are, and go on from there
    // when the window shows again (Rune polls once at the change).
    if !tx.window_visible() {
        tx.cancel_wake(WAKE);
        return false;
    }
    if now >= r.last + FRAME {
        let elapsed = now - r.last;
        r.last = now;
        let ink = Ink {
            lit: s.look.light.ink,
            rest: s.look.light.rail,
            to: area.span * share,
        };
        let scope = &mut r.scope;
        r.canvas.update(|shape| {
            let shape = shape.view_box(area.span, area.height);
            match mode {
                BarVisualizer::Blocks => {
                    let bands = (area.span / 6.).round().clamp(16., 128.) as usize;
                    if scope.spectrum(bands, elapsed as f32) {
                        bars(shape, area, ink, scope.levels())
                    } else {
                        shape
                    }
                }
                BarVisualizer::Line => {
                    let count = (area.span / 10.).round().clamp(24., 144.) as usize;
                    let (points, _) = scope.wave(count);
                    waveform(shape, area, ink, points)
                }
                BarVisualizer::Off => shape,
            }
        });
    }
    tx.wake_at_key(WAKE, r.last + FRAME);
    false
}

fn faint(ink: Color, shows: f32) -> Color {
    ink.alpha(ink.a * shows)
}

fn bars(mut shape: Shape, area: Area, ink: Ink, levels: &[f32]) -> Shape {
    let pitch = area.span / levels.len() as f32;
    let width = (pitch * 0.5).max(3.);
    for (i, &level) in levels.iter().enumerate() {
        let x = i as f32 * pitch + (pitch - width) / 2.;
        let h = (level * area.height).round();
        let shows = area.shows(x + width * 0.5);
        if h > 0. && shows > 0. {
            let round = [1.5, 1.5, 0., 0.];
            let at = [x, area.height - h, width, h];
            shape = shape.rounded_rect_corners(at, round, faint(ink.at(x), shows));
        }
    }
    shape
}

fn waveform(mut shape: Shape, area: Area, ink: Ink, points: &[f32]) -> Shape {
    if points.len() < 2 || !points.iter().any(|v| v.abs() >= 0.008) {
        return shape;
    }
    let mid = area.height * 0.5;
    let last = points.len() - 1;
    let point = |i: usize| {
        let sample =
            (points[i.saturating_sub(1)] + 2. * points[i] + points[(i + 1).min(last)]) * 0.25;
        [
            1. + (area.span - 2.) * i as f32 / last as f32,
            mid - sample * (mid - 1.),
        ]
    };
    let mut previous = point(0);
    for i in 1..=last {
        let next = point(i);
        let shows = area.shows(previous[0]);
        if shows > 0. {
            let ink = faint(ink.at(previous[0]), shows);
            shape = shape.segment(previous, next, 1.6, LineCap::Round, ink);
        }
        previous = next;
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area {
        span: 480.,
        height: 32.,
        parted: false,
        strength: 1.,
    };

    #[test]
    fn it_draws_only_signal() {
        let ink = Ink {
            lit: Color::WHITE,
            rest: Color::BLACK,
            to: 100.,
        };
        let wave = |points: &[f32]| waveform(Shape::new(), AREA, ink, points);
        assert!(wave(&[0., 0.001, 0.]).is_empty());
        assert!(!wave(&[-0.4, 0., 0.6]).is_empty());
        assert!(bars(Shape::new(), AREA, ink, &[0.]).is_empty());
        assert!(!bars(Shape::new(), AREA, ink, &[0.5]).is_empty());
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
        s.player.as_mut().unwrap().volume = 0.;
        assert!(!active(&mut s, &mut tx));
        s.player.as_mut().unwrap().volume = 0.5;
        assert!(active(&mut s, &mut tx));
        s.settings.bar_visualizer = BarVisualizer::Off;
        assert!(!active(&mut s, &mut tx));
        s.settings.bar_visualizer = BarVisualizer::Line;
        s.player.as_mut().unwrap().current = None;
        assert!(!active(&mut s, &mut tx));
    }
}
