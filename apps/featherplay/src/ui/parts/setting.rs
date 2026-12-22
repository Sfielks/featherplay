//! What only a page of settings has: the keys of a shortcut, a line that says
//! what is wrong, how far something is, and colours to pick from.

use super::*;
use crate::ui::tokens::{height, radius};

/// A word where a setting's control would be: "Off", "Signed out".
pub(crate) fn quiet(look: &Look, word: &str) -> El {
    say(word, Type::SecondLine, look.ink2)
}

/// What is wrong with a value, under it. An icon and a sentence, never red.
pub(crate) fn wrong(look: &Look, what: &str) -> El {
    row()
        .role("alert")
        .label(what)
        .w_full()
        .gap(8.)
        .items_start()
        .child(el().py(1.).child(Glyph::Info.el(16., look.ink2)))
        .child(
            words(what, Type::SecondLine, look.ink)
                .grow(1.)
                .flex_basis(0.)
                .min_w(0.),
        )
}

/// The keys of one shortcut. `listening` is what it says while it waits for
/// new ones.
pub(crate) fn recorder(look: &Look, say: Say<'_>, keys: &str, listening: Option<&str>) -> El {
    let live = say.live();
    let ink = if live { look.ink } else { look.ink3 };
    let mut base = target(look, say, false)
        .a11y_value(listening.unwrap_or(keys))
        .h(height::TAB)
        .px(4.)
        .gap(4.)
        .radius(radius::ROW);
    if listening.is_some() {
        base = base.border(1.5, look.ink2);
    }
    if live {
        base = felt(base, 0.97).hover_fill(look.hover);
    }
    let base = match listening {
        Some(words) => base.child(super::say(words, Type::Label, ink).px(8.)),
        None => base.children(keys.split('+').map(|key| {
            let cap = row()
                .center()
                .h(24.)
                .min_w(24.)
                .px(7.)
                .radius(6.)
                .fill(look.tone)
                .child(super::say(key, Type::Label, ink));
            match look.edge {
                Some(edge) => cap.border(1., edge),
                None => cap,
            }
        })),
    };
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

/// How far something is, 0 to 1.
pub(crate) fn progress(look: &Look, name: &str, at: f32) -> El {
    let at = at.clamp(0., 1.);
    el().role("progressbar")
        .label(name)
        .range_value(f64::from(at) * 100., 0., 100.)
        .w_full()
        .h(4.)
        .radius(2.)
        .fill(look.rail)
        .child(el().w_frac(at).h(4.).radius(2.).fill(look.ink))
}

/// What a colour to pick is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hue {
    /// The colours of what plays.
    Cover,
    /// One of one's own.
    Any,
    Plain(Color),
}

pub(crate) const DOT: f32 = 24.;

/// One colour of several. The chosen one has a ring, and the keyboard's own
/// goes round that.
pub(crate) fn dot(look: &Look, say: Say<'_>, hue: Hue, chosen: bool) -> El {
    let round = |stops: &[u32], from: f32| {
        let last = (stops.len() - 1) as f32;
        let stops: Vec<_> = stops
            .iter()
            .enumerate()
            .map(|(i, &c)| (i as f32 / last, Color::srgb(c)))
            .collect();
        el().conic_gradient([0.5, 0.5], from.to_radians(), stops)
    };
    let face = match hue {
        Hue::Cover => round(&[0xb9674f, 0xc9a35f, 0x5d8b86, 0x4f5f92, 0xb9674f], 40.),
        Hue::Any => round(
            &[
                0xda3c3c, 0xdada3c, 0x3cda3c, 0x3cdada, 0x3c3cda, 0xda3cda, 0xda3c3c,
            ],
            0.,
        ),
        Hue::Plain(colour) => el().fill(colour),
    };
    let mut face = face.size(DOT, DOT).radius(DOT * 0.5);
    if let Some(edge) = look.edge {
        face = face.border(1., edge);
    }
    let ink = look.ink;
    let mut base = target(look, say, false)
        .role("radio")
        .checked(chosen)
        .size(DOT, DOT)
        .radius(DOT * 0.5)
        .focus_ring_for(say.key, 2., 6., ink)
        .child(face);
    if chosen {
        base = base.child(
            el().absolute(-4., -4.)
                .size(DOT + 8., DOT + 8.)
                .radius(DOT * 0.5 + 4.)
                .border(2., ink)
                .inert()
                .a11y_hidden(),
        );
    }
    if say.live() {
        base = felt(base, 0.94);
    }
    told(base, say)
}

/// A look in small: its ground, and the colour on it.
pub(crate) fn swatch(look: &Look, ground: Color, accent: Color) -> El {
    row()
        .size(18., 18.)
        .center()
        .radius(9.)
        .fill(ground)
        .border(1., look.rail)
        .a11y_hidden()
        .child(el().size(8., 8.).radius(4.).fill(accent))
}
