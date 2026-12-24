//! Controls that hold a choice: tabs and chips, answers side by side, switches,
//! fields, and a value that opens a list.

use rune::{SelectionStyle, TextEdit, text_input};

use super::slots::{self, Ground, Slots};
use super::*;
use crate::ui::tokens::{height, radius};

/// Views or filters of which one is chosen. `tab` says which of the two they
/// are. The room for the heavier name is kept, so choosing one moves nothing.
pub(crate) struct Chips<'a> {
    pub key: &'a str,
    pub names: &'a [&'a str],
    pub chosen: Option<usize>,
    pub tab: bool,
    /// Where they go on to a second line.
    pub room: f32,
    pub still: bool,
}

/// `one` makes a target of each, over the ground that they share.
pub(crate) fn chips(look: &Look, base: El, of: &Chips<'_>, mut one: impl FnMut(usize) -> El) -> El {
    let style = Type::RowTitle.style();
    let widths = of.names.iter().map(|name| slots::wide(name, style, 12.));
    let round = radius::control(height::TAB);
    let ground = el().radius(round).fill(look.tone);
    let face = |i: usize| lit(of.names[i], one_of(of.chosen == Some(i)), look.ink);
    let ground = match look.edge {
        Some(edge) => ground.border(1., edge),
        None => ground,
    };
    Slots::new(widths, height::TAB, 4., of.room).row(
        base,
        of.key,
        None,
        of.chosen.map(|at| Ground {
            at,
            el: ground,
            radius: round,
            lit: &face,
        }),
        of.still,
        (0..of.names.len()).map(|i| {
            let chosen = of.chosen == Some(i);
            let one = one(i);
            if of.tab {
                one.role("tab").a11y_selected(chosen)
            } else {
                one.checked(chosen)
            }
        }),
    )
}

/// One of them.
pub(crate) fn chip_of(look: &Look, say: Say<'_>, chosen: bool, still: bool) -> El {
    let base = target(look, say, false).radius(radius::control(height::TAB));
    named(look, base, say, one_of(chosen), chosen, still)
}

fn one_of(chosen: bool) -> Type {
    if chosen { Type::RowTitle } else { Type::Text }
}

/// A name on the ground of the chosen one.
fn lit(name: &str, style: Type, ink: Color) -> El {
    row().center().child(super::say(name, style, ink))
}

fn widths_of_answers<'a>(names: &'a [&str]) -> impl Iterator<Item = f32> + 'a {
    let style = Type::Button.style();
    names.iter().map(move |name| slots::wide(name, style, 12.))
}

/// Include both ends of the shared ground.
pub(crate) fn answer_width(names: &[&str]) -> f32 {
    4. + widths_of_answers(names).sum::<f32>()
}

/// The width that a row of answers takes.
#[derive(Clone, Copy)]
pub(crate) enum Room {
    /// What the names need. They go on to a second line where this ends.
    UpTo(f32),
    /// All of it, on one line, in equal shares if every name fits in one.
    All(f32),
}

/// The ground that a few answers lie on together, and the one of the chosen.
#[allow(clippy::too_many_arguments, reason = "one row of answers")]
pub(crate) fn answers(
    look: &Look,
    base: El,
    room: Room,
    key: &str,
    names: &[&str],
    chosen: Option<usize>,
    still: bool,
    one: impl FnMut(usize) -> El,
) -> El {
    let high = height::ANSWER - 4.;
    let base = base.radius(radius::control(height::ANSWER)).fill(look.tone);
    let round = radius::control(high);
    let ground = el().radius(round);
    let ink = look.edge.map_or(look.ink, |_| look.on_solid);
    let face = |i: usize| lit(names[i], answer_of(chosen == Some(i)), ink);
    let (base, ground) = match look.edge {
        Some(edge) => (base.border(1., edge), ground.fill(look.solid)),
        None => (base, ground.fill(look.chosen).border(1., look.hair)),
    };
    let slots = match room {
        Room::UpTo(room) => Slots::new(widths_of_answers(names), high, 0., (room - 4.).max(1.)),
        Room::All(room) => {
            let share = (room - 4.).max(1.) / names.len().max(1) as f32;
            let mut widths: Vec<_> = widths_of_answers(names).collect();
            if widths.iter().all(|w| *w <= share) {
                widths.fill(share);
            } else {
                let spare = (room - 4. - widths.iter().sum::<f32>()).max(0.);
                let each = spare / widths.len() as f32;
                widths.iter_mut().for_each(|w| *w += each);
            }
            Slots::line(&widths, high, 0., room - 4.)
        }
    };
    slots.inset(2.).row(
        base,
        key,
        None,
        chosen.map(|at| Ground {
            at,
            el: ground,
            radius: round,
            lit: &face,
        }),
        still,
        (0..names.len()).map(one),
    )
}

/// One of them.
pub(crate) fn answer(look: &Look, say: Say<'_>, chosen: bool, still: bool) -> El {
    let base = target(look, say, false)
        .role("radio")
        .checked(chosen)
        .radius(radius::control(height::ANSWER - 4.));
    named(look, base, say, answer_of(chosen), chosen, still)
}

fn answer_of(chosen: bool) -> Type {
    if chosen {
        Type::Button
    } else {
        Type::SecondLine
    }
}

/// The name of one of a row, as it is without the ground of the chosen one.
fn named(look: &Look, base: El, say: Say<'_>, style: Type, chosen: bool, still: bool) -> El {
    let live = say.live();
    let ink = if live { look.ink2 } else { look.ink3 };
    let mut name = super::say(say.name, style, ink);
    let mut base = base;
    if live {
        base = felt(base, 1.);
        if !chosen {
            name = name.group_color(look.ink);
        }
    }
    let base = base.child(motion::covered(name, chosen, still));
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

pub(crate) fn switch(look: &Look, say: Say<'_>, on: bool, still: bool) -> El {
    let (w, h) = height::SWITCH;
    let knob = el()
        .absolute(3., 3.)
        .size(16., 16.)
        .radius(8.)
        .offset(if on { w - 22. } else { 0. }, 0.)
        .fill(if on { look.on_solid } else { look.switch_knob });
    let knob = if still {
        knob
    } else {
        motion::moves("switch", knob.offset_motion(motion::TURN))
    };
    let mut ground = el()
        .size(w, h)
        .radius(h * 0.5)
        .fill(if on { look.solid } else { look.switch_off })
        .child(knob);
    if let Some(edge) = look.edge {
        ground = ground.border(1., edge);
    }
    if !still {
        ground = motion::moves("switch", ground.motion(motion::TURN));
    }
    // A little higher than it looks, for whoever presses it.
    let mut base = target(look, say, false)
        .role("switch")
        .checked(on)
        .size(w, 24.)
        .radius(12.)
        .child(ground);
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
    let base = text_input(edit, Type::SecondLine.style())
        .key(say.key)
        .single_line()
        .label(say.name)
        .h(height::FIELD)
        .px(10.)
        .py(6.)
        .radius(radius::FIELD)
        .fill(look.field)
        .border(thick, edge)
        .color(if live { look.ink } else { look.ink3 })
        // A thin space keeps the empty hint clear of the insertion caret.
        .placeholder(
            if empty.is_empty() {
                String::new()
            } else {
                format!("\u{2009}{empty}")
            },
            look.ink3,
        )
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

/// The value a setting has now. It opens the list of the others, and has no
/// ground of its own at rest: a page of them would be a page of grey.
pub(crate) fn value(look: &Look, say: Say<'_>, now: &str, open: bool, still: bool) -> El {
    let live = say.live();
    let ink = if live { look.ink } else { look.ink2 };
    let mut base = target(look, say, false)
        .role("combobox")
        .a11y_value(now)
        .expanded(open)
        .h(height::ANSWER)
        .max_w(240.)
        .pl(12.)
        .pr(8.)
        .gap(6.)
        .radius(radius::control(height::ANSWER));
    if open {
        base = base.fill(look.hover);
    }
    if let Some(edge) = look.edge {
        base = base.border(1., edge);
    }
    if live {
        base = felt(base, 0.97).hover_fill(look.hover);
    }
    let arrow = Glyph::Down
        .el(16., look.ink2)
        .rotate(if open { std::f32::consts::PI } else { 0. });
    let arrow = if still {
        arrow
    } else {
        motion::moves("arrow", arrow.rotate_motion(motion::TURN))
    };
    let base = base
        .child(
            super::say(now, Type::SecondLine, ink)
                .shrink()
                .help_when_truncated(now),
        )
        .child(arrow);
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_few_answers_fill_one_line_however_long_their_names_are() {
    use crate::State;
    use rune::{Cx, Env, Runtime, tooling::HeadlessScopeGuard};
    const ROOM: f32 = 392.;
    const LONG: &str = "Only the people who were given the link";
    const NAMES: [[&str; 3]; 3] = [["One", "Two", "Three"], ["One", "Two", LONG], [LONG; 3]];
    fn view<const N: usize>(s: &State, _: &mut Cx<State>) -> El {
        let one = |i: usize| {
            let key = format!("one-{i}");
            answer(&s.look, Say::new(&key, NAMES[N][i]), i == 0, true)
        };
        let room = Room::All(ROOM);
        answers(&s.look, row(), room, "all", &NAMES[N], Some(0), true, one)
    }
    let _scope = HeadlessScopeGuard::enter();
    for view in [view::<0>, view::<1>, view::<2>] {
        let state = crate::probe::start("still-queue", true).unwrap();
        let mut rt = Runtime::new(state, view, (600., 200.), Env::new(true, 1.));
        rt.frame(0.);
        let at = [0, 1, 2].map(|i| rt.presented(&format!("one-{i}")).unwrap().0);
        assert!(at.iter().all(|r| r[1] == at[0][1]), "two lines: {at:?}");
        let wide: f32 = at.iter().map(|r| r[2]).sum();
        assert!((wide - (ROOM - 4.)).abs() < 1., "{wide} of {ROOM}");
    }
}
