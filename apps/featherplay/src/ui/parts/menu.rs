//! Menus and the small panels beside a button. The rows are one group for the
//! keyboard: arrows, Home, End and the first letter go through them.

use rune::FocusGroupAxis;

use super::*;
use crate::ui::parts::choice::Turn;
use crate::ui::parts::opening::Parts;
use crate::ui::tokens::{height, radius};

pub(crate) const WIDTH: f32 = 240.;
/// A panel with a head, such as the sleep timer.
pub(crate) const PANEL: f32 = 296.;

/// The surface. The caller hangs it on its button, and `focus_return` there
/// gives the keyboard back to it.
pub(crate) fn menu(look: &Look, key: &str, label: &str, trigger: &str, wide: f32) -> El {
    on(
        float::surface(look, radius::SURFACE),
        key,
        label,
        trigger,
        wide,
    )
}

/// The same on a surface that has its own ground.
pub(crate) fn on(base: El, key: &str, label: &str, trigger: &str, wide: f32) -> El {
    base.key(key)
        .role("menu")
        .label(label)
        .w(wide)
        .padding(8.)
        .focus_return(trigger)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_wrap(true)
}

/// The name of a panel, with a way back to the menu it came from.
pub(crate) fn head(look: &Look, title: &str, back: Option<El>) -> El {
    let mut base = row().w_full().h(36.).pl(10.).pr(6.).gap(6.).center_y();
    if let Some(back) = back {
        base = base.pl(4.).child(back);
    }
    let name = say(title, Type::PanelHead, look.ink).shrink();
    base.child(name.role("heading").label(title))
}

/// The name of a group of rows.
pub(crate) fn sub(look: &Look, title: &str) -> El {
    row()
        .w_full()
        .pt(10.)
        .pb(4.)
        .px(10.)
        .child(say(title, Type::Label, look.ink2))
}

pub(crate) fn line(look: &Look) -> El {
    row()
        .w_full()
        .py(6.)
        .px(10.)
        .role("separator")
        .child(el().w_full().h(1.).fill(look.hair))
}

/// What a row is, besides its name.
#[derive(Clone, Copy, Default)]
pub(crate) struct Row<'a> {
    pub glyph: Option<Glyph>,
    /// Whose row it is, before the name.
    pub face: Option<&'a dyn Fn() -> El>,
    /// The state it is in, or its keys, at the right.
    pub end: &'a str,
    /// Under the name.
    pub small: &'a str,
    /// One of a set, and whether it is the one that is chosen.
    pub chosen: Option<bool>,
    /// Something that is on or off, which a switch at its right shows. The row is pressed.
    pub turn: Option<Turn>,
    /// On a surface that opens, what shows its name and its end.
    pub parts: Option<&'a Parts>,
}

pub(crate) fn item(look: &Look, say: Say<'_>, of: Row<'_>) -> El {
    let live = say.live();
    let small = match say.can {
        Can::No(why) => why,
        _ => of.small,
    };
    let ink = if live { look.ink } else { look.ink3 };
    let on = of.chosen == Some(true);
    let mut base = target(look, say, true)
        .w_full()
        .min_h(if small.is_empty() { height::MENU } else { 46. })
        .pl(10.)
        .pr(12.)
        .gap(12.)
        .radius(radius::FIELD)
        .role(match (of.chosen, of.turn) {
            (Some(_), _) => "menuitemradio",
            (_, Some(_)) => "menuitemcheckbox",
            _ => "menuitem",
        });
    if let Some(on) = of.chosen.or(of.turn.map(|turn| turn.on)) {
        base = base.checked(on);
    }
    if live && of.turn.is_some() {
        base = Turn::feels(base, say.key);
    }
    if live {
        let response = motion::fade(motion::HOVER);
        base = base
            .hover(look.hover)
            .press(look.hover)
            .hover_motion(response, response);
    }
    let mark = if on { Some(Glyph::Check) } else { of.glyph };
    if mark.is_some() || of.chosen.is_some() {
        let ink = if on { look.ink } else { look.ink2 };
        let ink = if live { ink } else { ink.alpha(0.42) };
        base = base.child(el().size(20., 20.).children(mark.map(|m| m.el(20., ink))));
    }
    base = base.children(of.face.map(|face| face()));
    let style = if on { Type::RowTitle } else { Type::Text };
    let mut name = col()
        .grow(1.)
        .min_w(0.)
        .child(super::say(say.name, style, ink).help_when_truncated(say.name));
    if !small.is_empty() {
        // A reason is read to the end, however many lines that takes.
        name = name
            .py(5.)
            .child(super::words(small, Type::Time, look.ink2));
    }
    base = base.child(match of.parts {
        Some(parts) => parts.name(name),
        None => name,
    });
    let end = if of.end.is_empty() { say.hint } else { of.end };
    let end = match of.turn {
        Some(turn) => Some(choice::drawn(look, turn, live)),
        None => (!end.is_empty()).then(|| super::say(end, Type::SecondLine, look.ink2).max_w(118.)),
    };
    if let Some(end) = end {
        base = base.child(match of.parts {
            Some(parts) => parts.end(end),
            None => end,
        });
    }
    base
}

/// The most a list of values shows at once.
pub(crate) const LIST: f32 = 336.;
