//! Covers, the plate where one is missing, and the light they throw.

use rune::Pixels;

use super::*;
use crate::ui::light::{Cells, SIDE};
use crate::ui::tokens::{lifted, radius};

/// A square cover. It is decoration: what it belongs to says its name.
pub(crate) fn cover(look: &Look, side: f32, picture: Option<&Pixels>) -> El {
    cut(look, (side, side), radius::cover(side), picture)
}

/// An artist's, which is round.
pub(crate) fn portrait(look: &Look, side: f32, picture: Option<&Pixels>) -> El {
    cut(look, (side, side), side * 0.5, picture)
}

fn cut(look: &Look, (w, h): (f32, f32), corner: f32, picture: Option<&Pixels>) -> El {
    let base = el().size(w, h).radius(corner).a11y_hidden();
    let Some(picture) = picture else {
        let note = (h * 0.34).max(14.).round();
        return base
            .fill(look.no_cover)
            .center()
            .child(Glyph::Note.el(note, look.ink3));
    };
    base.fill(look.no_cover)
        .pixels(picture)
        .border(1., look.edge.unwrap_or(look.rim))
}

/// The cover of the song that is open: it stands clear of the page.
pub(crate) fn sleeve(look: &Look, side: f32, picture: Option<&Pixels>) -> El {
    lifted(look, cover(look, side, picture))
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Between the cells, so that no edge of one shows.
fn sample(light: &Cells, u: f32, v: f32) -> [f32; 3] {
    let last = (SIDE - 1) as f32;
    let place = |t: f32| {
        let t = t.clamp(0., 1.) * last;
        let i = (t as usize).min(SIDE - 2);
        (i, smooth(t - i as f32))
    };
    let ((x, fx), (y, fy)) = (place(u), place(v));
    std::array::from_fn(|c| {
        let at = |dx: usize, dy: usize| light[(y + dy) * SIDE + x + dx][c];
        let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
        let low = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
        top + (low - top) * fy
    })
}

fn paint(w: u32, h: u32, at: impl Fn(f32, f32) -> [f32; 3]) -> Pixels {
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        let [l, a, b] = at(x as f32 / (w - 1) as f32, y as f32 / (h - 1) as f32);
        let c = Color::from_oklab_mapped([l, a, b, 1.]).premul_srgb(1.);
        bytes.extend(c.map(|v| (v * 255.).round().clamp(0., 255.) as u8));
    }
    Pixels::from_rgba(w, h, bytes)
}

/// The song's light over its whole room, to be laid behind it with `fade`.
pub(crate) fn room(light: &Cells) -> Pixels {
    paint(96, 96, |u, v| sample(light, u, v * 0.94))
}

/// The light as it lies on the bar: whole under the song, which has the first
/// `zone` of its width, and falling off to the bar's own tone at the right.
/// Under an open room, from `room` on, it is whole again and has the colours of
/// the light right above it.
pub(crate) fn bar(look: &Look, light: &Cells, zone: f32, room: Option<f32>) -> Pixels {
    let lab = |c: Color| {
        let [l, a, b, _] = c.to_oklab();
        [l, a, b]
    };
    let tone = lab(look.bar);
    let veil = lab(look.light.ink);
    paint(256, 16, |x, y| {
        let at = |u: f32| sample(light, u, 0.94 + 0.06 * y);
        let mix = |a: [f32; 3], b: [f32; 3], k: f32| -> [f32; 3] {
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
        };
        let k = if x <= zone {
            1.
        } else {
            0.46 + 0.54 * smooth((1. - x) / (1. - zone)).powf(1.3)
        };
        let mut c = mix(tone, at(x / zone), k);
        if let Some(from) = room {
            let k = if x >= from {
                1.
            } else {
                smooth(1. - (from - x) / (from * 0.5).min(0.24))
            };
            c = mix(c, at((x - from) / (1. - from)), k);
        }
        std::array::from_fn(|i| c[i] + (veil[i] - tone[i]) * 0.06)
    })
}

/// A light laid over what is below, soft at its left edge and its top.
pub(crate) fn lay(light: &Pixels, (w, h): (f32, f32), (left, top): (f32, f32)) -> El {
    let base = el().size(w, h).pixels(light).a11y_hidden();
    if left > 0. || top > 0. {
        base.clip_fade(left, top, 0., 0.)
    } else {
        base
    }
}
