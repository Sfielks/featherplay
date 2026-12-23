//! The playing wave on a cover, at 30 Hz. Paused and loading players show a
//! still one.
use std::f32::consts::{PI, TAU};

use rune::{Color, El, LineCap, LiveShape, Shape, Tx, WakeKey, canvas, canvas_live};

use crate::State;

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"queuemrk"));
const STEP: f64 = 1. / 30.;
const SIZE: f32 = 18.;
const INK: Color = Color::WHITE;

#[derive(Default)]
pub(super) struct Mark {
    canvas: LiveShape,
    shown: usize,
    next: Option<f64>,
}

fn live(s: &State) -> bool {
    !s.wheel.reduced.get()
        && s.player
            .as_ref()
            .is_some_and(|p| p.current.is_some() && p.playing && !p.loading)
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    // Nothing waves while the window is covered or minimised.
    let playing = !s.hidden && tx.window_visible() && live(s);
    let mark = &mut s.queue.mark;
    if !playing || mark.shown == 0 {
        if mark.next.take().is_some() {
            tx.cancel_wake(WAKE);
        }
        return;
    }
    let now = tx.clock();
    let next = mark.next.get_or_insert(now);
    if now >= *next {
        let phase = Some((now % 1.6) as f32);
        mark.canvas.update(|shape| wave(shape, INK, phase));
        *next = now + STEP;
    }
    tx.wake_at_key(WAKE, *next);
}

pub(crate) fn cover_mark(s: &State) -> El {
    let part = &s.queue.mark;
    let shape = if live(s) {
        if part.next.is_none() || part.shown == 0 {
            part.canvas.update(|shape| wave(shape, INK, None));
        }
        canvas_live(&part.canvas)
    } else {
        canvas(wave(Shape::new(), INK, None))
    };
    shape
        .size(20., 20.)
        .on_visible(move |s: &mut State, shown, tx| {
            // Repeated songs can put the same wave on several visible rows.
            let count = &mut s.queue.mark.shown;
            *count = if shown {
                *count + 1
            } else {
                count.saturating_sub(1)
            };
            tx.live_only();
            tx.request_poll();
        })
}

fn wave(shape: Shape, ink: Color, time: Option<f32>) -> Shape {
    let mut shape = shape.view_box(SIZE, SIZE);
    let amplitude = time.map_or(0.6, |t| 0.62 + 0.38 * (TAU * t / 1.6).sin());
    let phase = time.unwrap_or(0.15) / 0.8;
    let mut previous = [0.12 * SIZE, SIZE / 2.];
    for i in 1..=12 {
        let f = i as f32 / 12.;
        let wave = amplitude * (PI * f).sin() * (TAU * (1.5 * f - phase)).sin();
        let next = [(0.12 + 0.76 * f) * SIZE, (0.5 - 0.32 * wave) * SIZE];
        shape = shape.segment(previous, next, 2., LineCap::Round, ink);
        previous = next;
    }
    shape
}
