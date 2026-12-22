//! A live canvas on the bar. Only mounting and unmounting it need a view
//! commit. The audio tap, analysis and frame wake live as long as local sound.

use std::cell::Cell;

use featherplay_audio::{Scope, set_scope};
use featherplay_store::{BarVisualizer, ReduceMotion};
use rune::{Color, Cx, El, LineCap, LiveShape, Shape, Tx, WakeKey, canvas_live, el};

use super::panels;
use crate::State;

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
    lane: bool,
}

impl Area {
    fn fit(width: f32) -> Self {
        // Keep 1008 points for the three control groups, plus three 8-point gaps.
        let lane = (width - 1032.).min(width * 0.34);
        if lane >= 160. {
            Self {
                span: lane - 20.,
                height: 40.,
                lane: true,
            }
        } else {
            Self {
                span: width,
                height: 10.,
                lane: false,
            }
        }
    }
}

fn local(s: &State) -> bool {
    s.controls
        .speakers
        .as_ref()
        .is_none_or(|v| panels::active(&v.output).is_none())
}

/// Keep the same space on pause, so the button doesn't move under the pointer.
pub(super) fn view(s: &State, cx: &Cx<State>, width: f32, pad: f32) -> (f32, Option<El>) {
    let visualizer = &s.controls.visualizer;
    let area = (!cx.is_reduced_motion()).then(|| Area::fit(width - 2. * pad));
    visualizer.area.set(area);
    let Some(area) = area.filter(|_| {
        s.settings.bar_visualizer != BarVisualizer::Off && s.current().is_some() && local(s)
    }) else {
        return (0., None);
    };
    let canvas = visualizer
        .running
        .as_ref()
        .map(|r| canvas_live(&r.canvas).size(area.span, area.height));
    if area.lane {
        let width = area.span + 20.;
        let mut lane = el()
            .size(width, 56.)
            .center()
            .radius(10.)
            .fill(s.theme.hover)
            .a11y_hidden();
        if let Some(canvas) = canvas {
            lane = lane.child(canvas);
        }
        (width + 8., Some(lane))
    } else {
        (0., canvas.map(|c| c.absolute(pad, 77.).a11y_hidden()))
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mode = s.settings.bar_visualizer;
    let area = s.controls.visualizer.area.get().filter(|_| {
        mode != BarVisualizer::Off
            && super::visible(s)
            && s.settings.reduce_motion != ReduceMotion::On
            && s.player.as_deref().is_some_and(|p| {
                p.current.is_some() && p.playing && p.audible && !p.loading && p.volume > 0.
            })
            && local(s)
    });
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
    if now >= r.last + FRAME {
        let elapsed = now - r.last;
        r.last = now;
        let ink = s.theme.accent;
        let scope = &mut r.scope;
        r.canvas.update(|shape| {
            let shape = shape.view_box(area.span, area.height);
            match mode {
                BarVisualizer::Blocks => {
                    let pitch = if area.lane { 12. } else { 8. };
                    let bands = (area.span / pitch).round().clamp(16., 128.) as usize;
                    if scope.spectrum(bands, elapsed as f32) {
                        bars(shape, area, ink, scope.levels(), scope.peaks())
                    } else {
                        shape
                    }
                }
                BarVisualizer::Line => {
                    let pitch = if area.lane { 14. } else { 10. };
                    let count = (area.span / pitch).round().clamp(24., 144.) as usize;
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

fn bars(mut shape: Shape, area: Area, ink: Color, levels: &[f32], peaks: &[f32]) -> Shape {
    let pitch = area.span / levels.len() as f32;
    let width = pitch * 0.72;
    for (i, (&level, &peak)) in levels.iter().zip(peaks).enumerate() {
        let x = i as f32 * pitch + (pitch - width) / 2.;
        let h = (level * area.height).round();
        if area.lane && peak > level {
            let top = (peak * area.height).round();
            shape = shape.rounded_rect([x, area.height - top, width, top], 2., ink.alpha(0.17));
        }
        if h > 0. {
            shape = shape.rounded_rect([x, area.height - h, width, h], 2., ink);
        }
    }
    shape
}

fn waveform(mut shape: Shape, area: Area, ink: Color, points: &[f32]) -> Shape {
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
        shape = shape.segment(previous, next, 2., LineCap::Round, ink);
        previous = next;
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_strip_and_wide_lane_draw_only_signal() {
        let strip = Area::fit(1056.);
        let lane = Area::fit(1524.);
        assert!(!strip.lane && lane.lane);
        for area in [strip, lane] {
            let wave = |points: &[f32]| waveform(Shape::new(), area, Color::WHITE, points);
            assert!(wave(&[0., 0.001, 0.]).is_empty());
            assert!(!wave(&[-0.4, 0., 0.6]).is_empty());
            let spectrum = |level, peak| bars(Shape::new(), area, Color::WHITE, &[level], &[peak]);
            assert!(spectrum(0., 0.).is_empty());
            assert!(!spectrum(0.5, 0.7).is_empty());
            assert_eq!(spectrum(0., 0.7).is_empty(), !area.lane);
        }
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
        s.controls.visualizer.area.set(Some(Area::fit(1056.)));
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
        s.controls.visualizer.area.set(Some(Area::fit(1056.)));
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
