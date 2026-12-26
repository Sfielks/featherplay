//! What only a page of settings has: its buttons, the keys of a shortcut, a
//! line that says what is wrong, how far something is, and colours and themes
//! to pick from.

use super::*;
use crate::ui::tokens::{height, radius};

/// A word where a setting's control would be: "Off", "Signed out".
pub(crate) fn quiet(look: &Look, word: &str) -> El {
    say(word, Type::SecondLine, look.ink2)
}

/// Something a setting does. Quiet, as a page has many of them, and solid for
/// the answer to a question.
pub(crate) fn act(look: &Look, say: Say<'_>, solid: bool) -> El {
    let live = say.live();
    let (ground, over, ink, style) = match (solid && live, live) {
        (true, _) => (
            look.solid,
            look.solid.mix(look.on_solid, 0.1),
            look.on_solid,
            Type::Button,
        ),
        (_, true) => (look.tone, look.tone_hover, look.ink, Type::SecondLine),
        _ => (look.tone, look.tone, look.ink2, Type::SecondLine),
    };
    let mut base = target(look, say, false)
        .h(height::ANSWER)
        .px(14.)
        .radius(radius::control(height::ANSWER))
        .fill(ground);
    if live {
        base = felt(base, 0.97).hover_fill(over);
    }
    if let Some(edge) = look.edge {
        base = base.border(1., edge);
    }
    let word = super::say(say.name, style, ink).help_when_truncated(say.name);
    let base = base.child(word);
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

/// How wide a button with this name gets.
pub(crate) fn act_width(name: &str) -> f32 {
    let style = Type::SecondLine.style();
    crate::controls::measured(name, style.size, style.weight).ceil() + 28.
}

/// The way to another page.
pub(crate) fn way(look: &Look, say: Say<'_>) -> El {
    let live = say.live();
    let mut base = target(look, say, false)
        .h(height::ANSWER)
        .pl(12.)
        .pr(6.)
        .gap(4.)
        .radius(radius::control(height::ANSWER));
    if live {
        base = felt(base, 0.97).hover_fill(look.hover);
    }
    let ink = if live { look.ink } else { look.ink2 };
    let base = base
        .child(super::say(say.name, Type::SecondLine, ink))
        .child(Glyph::Right.el(16., look.ink2));
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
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
        .h(height::ANSWER)
        .px(4.)
        .gap(4.)
        .radius(radius::FIELD);
    if listening.is_some() {
        base = base.border(1.5, look.ink2);
    }
    if live {
        base = felt(base, 0.97).hover_fill(look.hover);
    }
    let base = match listening {
        Some(words) => base.child(super::say(words, Type::SecondLine, ink).px(8.)),
        None => base.children(caps(look, keys, ink)),
    };
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

/// The keys of a shortcut, each on a cap. A stroke parts two that do the same
/// in two directions.
pub(crate) fn caps(look: &Look, keys: &str, ink: Color) -> Vec<El> {
    let mut all = Vec::new();
    for (i, keys) in keys.split(" / ").enumerate() {
        if i > 0 {
            all.push(super::say("/", Type::Time, look.ink3));
        }
        all.extend(keys.split('+').map(|key| {
            row()
                .center()
                .h(22.)
                .min_w(22.)
                .px(6.)
                .radius(6.)
                .fill(look.tone)
                .border(1., look.edge.unwrap_or(look.hair))
                .child(super::say(key, Type::Time, ink))
        }));
    }
    all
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

/// The colour, and the target round it.
const DOT: f32 = 20.;
pub(crate) const DOT_ROOM: f32 = 30.;

/// One colour of several. The chosen one has a ring inside its target, and the
/// keyboard's own goes round that.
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
    if !say.live() {
        face = face.opacity(0.4);
    }
    let mut base = target(look, say, false)
        .role("radio")
        .checked(chosen)
        .size(DOT_ROOM, DOT_ROOM)
        .radius(DOT_ROOM * 0.5)
        .child(face);
    if chosen {
        base = base.border(2., look.ink);
    }
    if say.live() {
        base = felt(base, 0.94);
        if !chosen {
            base = base.hover_fill(look.hover);
        }
    }
    told(base, say)
}

pub(crate) const TILE: f32 = 54.;

/// A theme in small: its name in its own ink on its own ground, and a line of
/// its colours, which are `of`'s own but for the first.
pub(crate) fn tile(look: &Look, say: Say<'_>, of: &Look, first: Color, chosen: bool) -> El {
    let bar = |wide: f32, colour: Color| el().size(wide, 6.).radius(3.).fill(colour);
    let bars = row()
        .gap(4.)
        .a11y_hidden()
        .child(bar(26., first))
        .child(bar(10., of.ink))
        .child(bar(10., of.ink2));
    let mut base = target(look, say, false)
        .role("radio")
        .checked(chosen)
        .h(TILE)
        .px(11.)
        .radius(radius::ROW)
        .fill(of.ground)
        .border(1., look.edge.unwrap_or(look.rail))
        .focus_ring(2., 6., look.ink)
        .child(
            col()
                .w_full()
                .min_w(0.)
                .gap(7.)
                .child(super::say(say.name, Type::Button, of.ink).help_when_truncated(say.name))
                .child(bars),
        );
    if chosen {
        // Clear of the tile, so that it shows on every ground.
        base = base.child(
            el().pin(Some(-5.), Some(-5.), Some(-5.), Some(-5.))
                .radius(radius::ROW + 4.)
                .border(2., look.ink)
                .inert()
                .a11y_hidden(),
        );
    }
    if say.live() {
        base = felt(base, 0.98);
    }
    base
}
