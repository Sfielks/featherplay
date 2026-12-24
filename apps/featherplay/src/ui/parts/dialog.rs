//! Shared frame, heading and answers for questions and playlist forms.
use rune::{El, col, el, row};

use super::{Glyph, Say, button, float, slots, words};
use crate::{
    State,
    frosted::Surface,
    ui::tokens::{Type, width},
};

pub(crate) const PAD: f32 = 24.;
pub(crate) const CORNER: f32 = 20.;
pub(crate) const ANSWER: f32 = 36.;

pub(crate) fn wide(window: f32) -> f32 {
    width::DIALOG.min(window - 32.)
}

pub(crate) fn ground(s: &State, key: &str) -> El {
    Surface::Dialog.apply(s, float::surface(&s.look, CORNER).key(key))
}

pub(crate) fn panel(s: &State, key: &str, title: &str, window: f32) -> El {
    ground(s, key)
        .role("dialog")
        .label(title)
        .w(wide(window))
        .padding(PAD)
        .gap(20.)
        .on_mount(|s: &mut State, _| s.presses.opened())
}

pub(crate) fn sleeve(s: &State, art: Option<&str>, size: f32) -> El {
    if art.is_some() {
        s.image(art, size).radius(5.).a11y_hidden()
    } else {
        el().size(size, size)
            .radius(5.)
            .fill(s.look.tone)
            .center()
            .child(Glyph::Note.el(size * 0.48, s.look.ink2))
            .a11y_hidden()
    }
}

pub(crate) fn head(s: &State, picture: El, title: &str, detail: Option<&str>) -> El {
    let name = words(title, Type::Section, s.look.ink)
        .role("heading")
        .wrap_anywhere()
        .max_lines(3)
        .help_when_truncated(title);
    let lines = col()
        .min_w(0.)
        .grow(1.)
        .gap(3.)
        .child(name)
        .children(detail.map(|line| {
            words(line, Type::SecondLine, s.look.ink2)
                .wrap_anywhere()
                .max_lines(2)
                .help_when_truncated(line)
        }));
    row()
        .w_full()
        .center_y()
        .gap(16.)
        .child(picture)
        .child(lines)
}

pub(crate) fn answer(s: &State, key: &str, label: &str, primary: bool) -> El {
    submit(s, Say::new(key, label), primary)
}

pub(crate) fn submit(s: &State, label: Say<'_>, primary: bool) -> El {
    let look = &s.look;
    if primary && !label.live() {
        // Still the main answer while it waits for something.
        return shaped(super::target(look, label, false))
            .fill(look.solid)
            .opacity(0.45)
            .child(super::say(label.name, Type::Button, look.on_solid));
    }
    shaped(button::pill(look, label, primary, None))
}

/// The way out beside a main answer. It has no ground until it is pointed at.
pub(crate) fn leave(s: &State, key: &str, label: &str) -> El {
    let look = &s.look;
    let base = shaped(super::target(look, Say::new(key, label), false))
        .hover_fill(look.hover)
        .child(super::say(label, Type::Button, look.ink));
    super::felt(edged(s, base), 0.97)
}

fn shaped(el: El) -> El {
    el.min_w(84.).h(ANSWER).px(14.).radius(ANSWER * 0.5)
}

fn edged(s: &State, el: El) -> El {
    match s.look.edge {
        Some(edge) => el.border(1., edge),
        None => el,
    }
}

pub(crate) fn answers(room: f32, names: [&str; 2]) -> El {
    let total = names
        .map(|n| slots::wide(n, Type::Button.style(), 16.).max(84.))
        .iter()
        .sum::<f32>();
    let group = if total + 10. > room {
        col().items_end()
    } else {
        row().justify_end()
    };
    group.w_full().gap(10.)
}

pub(crate) fn danger(s: &State, key: &str, label: &str) -> El {
    let look = &s.look;
    let (ink, strength) = if look.edge.is_some() {
        (look.ink, 0.)
    } else if s.theme.dark {
        (rune::Color::srgb(0xffb0a8), 0.17)
    } else {
        (rune::Color::srgb(0xa51d12), 0.11)
    };
    let base = shaped(super::target(look, Say::new(key, label), false))
        .fill(s.theme.danger.alpha(strength))
        .hover(look.hover)
        .child(super::say(label, Type::Button, ink));
    super::felt(edged(s, base), 0.97)
}
