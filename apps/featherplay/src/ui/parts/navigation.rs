//! Pages, saved music and the sections of Settings. The mark stays under its
//! own row. A fast change never lights a page on the way to another one.
use rune::{Anim, Color, El, Live, Spring, el};

use super::{Look, Say, Type, motion, say, target};

/// From the left of the row to its words. The picture is centred in this space.
pub(crate) const NAME: f32 = 48.;
pub(crate) const HIGH: f32 = 40.;

pub(crate) fn ink(look: &Look, selected: bool) -> Color {
    if selected { lit(look) } else { look.ink2 }
}

/// In high contrast the whole chosen row is reversed, even under the pointer.
pub(crate) fn lit(look: &Look) -> Color {
    if look.edge.is_some() {
        look.ground
    } else {
        look.ink
    }
}

pub(crate) fn title(look: &Look, name: &str, selected: bool) -> El {
    say(name, Type::RowTitle, ink(look, selected))
        .group_color(if selected { lit(look) } else { look.ink })
        .help_when_truncated(name)
        .a11y_hidden()
}

/// Only the grounds follow the edge during a fold. The pictures and words
/// stay where they were laid out. One live width serves every row.
pub(crate) fn row(
    look: &Look,
    of: Say<'_>,
    selected: bool,
    menu: bool,
    reduced: bool,
    width: Option<&Live<f32>>,
) -> El {
    let ground = |color| {
        let panel = el()
            .pin(Some(0.), Some(2.), Some(0.), Some(2.))
            .radius(10.)
            .fill(color)
            .a11y_hidden();
        match width {
            Some(width) => panel.origin(0., 0.5).live_w_frac(width),
            None => panel,
        }
    };
    let reverse = look.edge.is_some();
    let fill = if reverse && selected {
        look.ink
    } else {
        look.tone
    };
    let mark = ground(fill).opacity(f32::from(selected));
    let mark = if reduced || reverse {
        mark
    } else {
        motion::moves("mark", mark).opacity_motion(motion::REDUCED_FAST)
    };
    let amount = match (reverse, selected) {
        (true, true) => 0.,
        (true, false) => 1.,
        (false, true) => 0.5,
        (false, false) => 0.4,
    };
    let hover = ground(look.hover.alpha(look.hover.a * amount))
        .group_opacity(f32::from(menu), 1.)
        .group_press()
        .press_fill(look.hover);
    target(look, of, true)
        .h(HIGH)
        .radius(12.)
        .justify_start()
        .a11y_selected(selected)
        // Change the icon and label together on selection. A colour spring
        // here would dim both again as the pointer leaves the chosen row.
        .motion(Spring::NONE)
        .hover_group_pointer()
        .hover_motion(motion::fade(motion::HOVER), Anim::INSTANT)
        .press_group()
        .press_motion(Anim::INSTANT, Anim::INSTANT)
        .child(hover)
        .child(mark)
}
