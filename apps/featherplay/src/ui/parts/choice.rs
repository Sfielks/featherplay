//! Controls that hold a choice: tabs and chips, switches, fields, and a value
//! that opens a list.

use rune::{SelectionStyle, TextEdit, text_input};

use super::*;
use crate::ui::tokens::{height, radius};

/// One of a row of views, or a filter. `tab` says which of the two it is. The
/// room for the heavier name is kept, so choosing one moves nothing.
pub(crate) fn chip(look: &Look, say: Say<'_>, chosen: bool, tab: bool) -> El {
    let live = say.live();
    let ink = match (chosen, live) {
        (true, true) => look.ink,
        (false, true) => look.ink2,
        _ => look.ink3,
    };
    let mut base = target(look, say, false)
        .h(height::TAB)
        .px(12.)
        .radius(radius::control(height::TAB));
    base = if tab {
        base.role("tab").a11y_selected(chosen)
    } else {
        base.checked(chosen)
    };
    if chosen {
        base = base.fill(look.tone);
        if let Some(edge) = look.edge {
            base = base.border(1., edge);
        }
    }
    let style = if chosen { Type::RowTitle } else { Type::Text };
    let mut name = super::say(say.name, style, ink);
    if live {
        base = felt(base, 1.);
        name = name.group_color(look.ink);
    }
    let room = super::say(say.name, Type::RowTitle, Color::TRANSPARENT).a11y_hidden();
    let base = base.child(
        el().center().child(room).child(
            row()
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .center()
                .child(name),
        ),
    );
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

pub(crate) fn switch(look: &Look, say: Say<'_>, on: bool, still: bool) -> El {
    let (w, h) = height::SWITCH;
    let knob = el()
        .absolute(4., 4.)
        .size(16., 16.)
        .radius(8.)
        .offset(if on { w - 24. } else { 0. }, 0.)
        .fill(if on { look.on_solid } else { look.switch_knob });
    let knob = if still {
        knob
    } else {
        motion::moves("switch", knob.offset_motion(motion::SLIDE))
    };
    let mut base = target(look, say, false)
        .role("switch")
        .checked(on)
        .size(w, h)
        .radius(h * 0.5)
        .fill(if on { look.solid } else { look.switch_off })
        .motion(motion::TURN)
        .child(knob);
    if let Some(edge) = look.edge {
        base = base.border(1., edge);
    }
    if !say.live() {
        base = base.opacity(0.42);
    }
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

/// A line of text to fill in. `wrong` says what is the matter with it, and the
/// caller shows that under it.
pub(crate) fn field(
    look: &Look,
    say: Say<'_>,
    edit: &TextEdit,
    empty: &str,
    wrong: Option<&str>,
) -> El {
    let live = say.live();
    let (thick, edge) = match (look.edge, wrong) {
        (_, Some(_)) => (1.5, look.ink),
        (Some(edge), None) => (1., edge),
        (None, None) => (1., look.field_edge),
    };
    let base = text_input(edit, Type::Text.style())
        .key(say.key)
        .single_line()
        .label(say.name)
        .h(height::FIELD)
        .px(12.)
        .py(7.)
        .radius(radius::FIELD)
        .fill(look.raised)
        .border(thick, edge)
        .color(if live { look.ink } else { look.ink3 })
        .placeholder(empty, look.ink3)
        .selection_style(SelectionStyle::new(look.solid).ink(look.on_solid));
    let base = ring(look, base, false);
    let base = match wrong {
        Some(what) => base.invalid(true).description(what),
        None => base,
    };
    match say.can {
        Can::Yes => base,
        Can::Busy => base.disabled(true).busy(true),
        Can::No(why) => base.disabled(true).description(why).help(why),
    }
}

/// The value a setting has now. It opens the list of the others.
pub(crate) fn value(look: &Look, say: Say<'_>, now: &str, open: bool) -> El {
    valued(look, say, None, now, open)
}

/// The same with a mark before it, such as the colours of a theme.
pub(crate) fn valued(look: &Look, say: Say<'_>, mark: Option<El>, now: &str, open: bool) -> El {
    let live = say.live();
    let ink = if live { look.ink } else { look.ink3 };
    let mut base = target(look, say, false)
        .role("combobox")
        .a11y_value(now)
        .expanded(open)
        .h(height::TAB)
        .max_w(200.)
        .pl(14.)
        .pr(10.)
        .gap(8.)
        .radius(radius::control(height::TAB))
        .fill(if open { look.tone_hover } else { look.tone });
    if let Some(edge) = look.edge {
        base = base.border(1., edge);
    }
    if live {
        base = felt(base, 0.97).hover_fill(look.tone_hover);
    }
    let base = base
        .children(mark)
        .child(
            super::say(now, Type::Button, ink)
                .shrink()
                .help_when_truncated(now),
        )
        .child(Glyph::Down.el(16., if live { look.ink2 } else { ink }));
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}
