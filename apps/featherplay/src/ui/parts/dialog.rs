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

pub(crate) fn title(s: &State, title: &str) -> El {
    words(title, Type::Section, s.look.ink)
        .role("heading")
        .wrap_anywhere()
        .max_lines(3)
        .help_when_truncated(title)
}

/// The title beside a picture of what it is about.
pub(crate) fn head(s: &State, picture: El, name: &str, detail: Option<&str>) -> El {
    let lines = col()
        .min_w(0.)
        .grow(1.)
        .gap(3.)
        .child(title(s, name))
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

/// Another way on, beside the answers. It has no ground until it is pointed at.
pub(crate) fn leave(s: &State, key: &str, label: &str) -> El {
    let look = &s.look;
    let base = shaped(super::target(look, Say::new(key, label), false))
        .hover_fill(look.hover)
        .child(super::say(label, Type::Button, look.ink));
    super::felt(edged(s, base), 0.97)
}

fn shaped(el: El) -> El {
    el.min_w(84.)
        .h(ANSWER)
        .px(14.)
        .radius(ANSWER * 0.5)
        .justify_center()
}

fn edged(s: &State, el: El) -> El {
    match s.look.edge {
        Some(edge) => el.border(1., edge),
        None => el,
    }
}

/// Between two answers.
pub(crate) const APART: f32 = 8.;

/// The answers of a question, the main one last. They share the line, so the
/// question has the same two edges in all of its parts. Where a name is too
/// long for that they stand over each other, the main one first.
pub(crate) fn answers<const N: usize>(room: f32, all: [(&str, El); N]) -> El {
    let share = (room - APART * (N as f32 - 1.)) / N as f32;
    let fits = |name: &str| slots::wide(name, Type::Button.style(), 14.) <= share;
    let beside = all.iter().all(|(name, _)| fits(name));
    let all = all.into_iter().map(|(_, answer)| answer);
    let group = if beside {
        row().children(all.map(|answer| answer.w(share)))
    } else {
        col().children(all.rev().map(|answer| answer.w_full()))
    };
    group.w_full().gap(APART).pt(8.)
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

#[cfg(all(test, feature = "probe"))]
#[test]
fn answers_share_the_line_or_stand_over_each_other_with_none_cut() {
    use rune::{Cx, Env, Runtime, tooling::HeadlessScopeGuard};

    fn asked(s: &State, other: &str, main: &str) -> El {
        let room = wide(480.) - 2. * PAD;
        let other = (other, answer(s, "other", other, false));
        answers(room, [other, (main, answer(s, "main", main, true))]).w(room)
    }
    let short: fn(&State, &mut Cx<State>) -> El =
        |s, _| asked(s, "Close featherplay", "Keep playing in the tray");
    let long: fn(&State, &mut Cx<State>) -> El = |s, _| {
        asked(
            s,
            "featherplay schließen",
            "Wiedergabe im Infobereich fortsetzen",
        )
    };
    let _scope = HeadlessScopeGuard::enter();
    for (view, beside) in [(short, true), (long, false)] {
        let state = crate::probe::start("still-queue", true).unwrap();
        let mut rt = Runtime::new(state, view, (480., 200.), Env::new(true, 1.));
        rt.frame(0.);
        let [[x, y, w, _], [mx, my, mw, _]] =
            ["other", "main"].map(|key| rt.presented(key).unwrap().0);
        assert!((w - mw).abs() < 0.01, "{w} {mw}");
        assert_eq!((y == my && x < mx, my < y), (beside, !beside));
        assert!(!rt.elements().iter().any(|e| e.text_cut));
    }
}
