//! At rest, mix the cover and its fade before rounding. Only the strip between
//! the sleeve and the solid ground needs pixels. Moving sleeves and crossfades
//! keep the small field and the renderer's gradient.
use std::cell::RefCell;

use rune::{Color, El, Pixels, el};

use crate::ui::light::{SIDE, noise};

const END: f32 = 476.;
pub(super) const FADE: [(f32, f32); 4] = [(0., 0.4), (106., 0.74), (296., 0.94), (END, 1.)];

#[derive(Default)]
pub(in crate::home) struct Edge(RefCell<Option<Strip>>);

struct Strip {
    source: (u64, u64),
    ground: Color,
    size: [f32; 2],
    pixels: Pixels,
}

impl Edge {
    pub(super) fn view(&self, field: &Pixels, ground: Color, width: f32, side: f32) -> Option<El> {
        let source = field.signature();
        let size = [width, side];
        let span = (width - side).min(END);
        let mut last = self.0.borrow_mut();
        if last
            .as_ref()
            .is_none_or(|s| s.source != source || s.ground != ground || s.size != size)
        {
            let pixels = field.with_rgba(|_, _, bytes| paint(bytes, ground, width, side, span))?;
            *last = Some(Strip {
                source,
                ground,
                size,
                pixels,
            });
        }
        Some(
            el().absolute(side, 0.)
                .size(span, side)
                .pixels(&last.as_ref()?.pixels),
        )
    }
}

fn paint(bytes: &[u8], ground: Color, width: f32, side: f32, span: f32) -> Pixels {
    let w = (span * 0.5).ceil().max(1.) as usize;
    let h = (side * 0.5) as usize;
    let bg = ground.premul_srgb(1.).map(|v| (v * 255.).round());
    // Sample the same centre 80% of the square as Field::background, at texel centres.
    let place = |d: f32| {
        let at = (0.5 + 0.8 * d / width) * SIDE as f32 - 0.5;
        (at as usize, at - at.floor())
    };
    let across: Vec<_> = (0..w)
        .map(|x| {
            let d = (x as f32 + 0.5) * span / w as f32;
            let (i, k) = place(side + d - width * 0.5);
            let mut amount = 0.;
            for &[(left, a), (right, b)] in FADE.array_windows() {
                if d < right {
                    let k = (d - left) / (right.min(span) - left);
                    amount = 1. - (a + (b - a) * k);
                    break;
                }
            }
            (i, k, amount, 0.067_110_56 * x as f32)
        })
        .collect();
    let mut rgba = vec![255; w * h * 4];
    let mut line = [[0.; 3]; SIDE];
    for (y, row) in rgba.chunks_exact_mut(w * 4).enumerate() {
        let (j, v) = place((y as f32 + 0.5) * 2. - side * 0.5);
        for (i, cell) in line.iter_mut().enumerate() {
            let p = (j * SIDE + i) * 4;
            for c in 0..3 {
                let a = bytes[p + c] as f32;
                cell[c] = a + (bytes[p + SIDE * 4 + c] as f32 - a) * v;
            }
        }
        let dy = 0.005_837_15 * y as f32;
        let (pixels, _) = row.as_chunks_mut::<4>();
        for (pixel, &(i, u, amount, dx)) in pixels.iter_mut().zip(&across) {
            let n = noise(dx + dy);
            for c in 0..3 {
                let value = line[i][c] + (line[i + 1][c] - line[i][c]) * u;
                pixel[c] = (bg[c] + (value - bg[c]) * amount + n) as u8;
            }
        }
    }
    Pixels::from_rgba(w as u32, h as u32, rgba)
}

#[test]
fn the_band_keeps_one_picture_and_breaks_up_a_one_step_fade() {
    let field = Pixels::from_rgba(
        SIDE as u32,
        SIDE as u32,
        [101, 101, 101, 255].repeat(SIDE * SIDE),
    );
    let edge = Edge::default();
    let show = |width| {
        edge.view(&field, Color::srgb(0x646464), width, 264.)
            .unwrap();
        edge.0.borrow().as_ref().unwrap().pixels.clone()
    };
    let wide = show(1100.);
    assert_eq!(wide.size(), (238, 132));
    assert_eq!(wide.signature(), show(1100.).signature());
    let bytes = wide.rgba();
    let near = bytes.iter().step_by(238 * 4).copied();
    assert_eq!(near.clone().min(), Some(100));
    assert_eq!(near.max(), Some(101));
    assert_eq!(show(540.).size(), (138, 132));
    assert_ne!(wide.signature(), show(1100.).signature());
}
