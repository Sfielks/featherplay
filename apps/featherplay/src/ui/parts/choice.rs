//! Controls that hold a choice: tabs and chips, answers side by side, switches,
//! fields, and a value that opens a list.

use rune::{BoolHandler, SelectionStyle, Shadow, TextEdit, Tx, text_input};

use super::slots::{self, Ground, Slots};
use super::*;
use crate::ui::look::Face;
use crate::ui::tokens::{height, radius};

/// The width of a switch's knob, how far it is from the edge, and how much wider it gets
/// while it is held.
const KNOB: f32 = 22.;
const INSET: f32 = 3.;
const GIVE: f32 = 4.;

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

/// How a switch stands now, wherever it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
    pub on: bool,
    /// Something presses it, or the row that it stands for.
    pub held: bool,
    pub still: bool,
}

impl Turn {
    pub(crate) fn of(s: &State, key: &str, on: bool) -> Self {
        Self {
            on,
            held: s.held_switch.as_deref() == Some(key),
            still: s.wheel.reduced.get(),
        }
    }

    /// What is pressed tells the switch on it, for as long as that lasts.
    pub(crate) fn feels(base: El, key: &str) -> El {
        let key = key.to_owned();
        let base = base.hover_group_pointer();
        base.chain_on_pressing_change_handler(BoolHandler::new(
            move |s: &mut State, down, _: &mut Tx| {
                if down {
                    s.held_switch = Some(key.clone());
                } else if s.held_switch.as_ref() == Some(&key) {
                    s.held_switch = None;
                }
            },
        ))
    }
}

/// The one drawing of a switch. It takes no press and says nothing by itself. What is
/// pressed is a hover group, and lights it.
pub(crate) fn drawn(look: &Look, turn: Turn, live: bool) -> El {
    let Turn { on, held, still } = turn;
    let ink = &look.switch;
    let (w, h) = height::SWITCH;
    // Held, it gives a little towards the other side.
    let wide = KNOB + if held && live && !still { GIVE } else { 0. };
    let shaded = |el: El, y, blur, spread, color: Color| {
        if color.a == 0. {
            return el;
        }
        el.box_shadow(Shadow {
            y,
            blur,
            spread,
            color,
            ..Shadow::default()
        })
    };
    let face = |of: &Face| {
        let el = el()
            .absolute(if on { w - INSET - wide } else { INSET }, INSET)
            .size(wide, h - 2. * INSET)
            .radius(h * 0.5 - INSET)
            .fill(of.ink[1])
            .gradient(of.ink[0], of.ink[1]);
        shaded(shaded(el, 1., 2., 0., of.shadow), 0., 0., 0.75, of.ring)
    };
    // It reaches as far round the knob on both sides, and is all of the switch once that is on.
    let mut fill = el()
        .absolute(0., 0.)
        .size(if on { w } else { wide + 2. * INSET }, h)
        .radius(h * 0.5)
        .fill(ink.on[1])
        .gradient(ink.on[0], ink.on[1]);
    if let Some(rim) = ink.rim {
        fill = fill.border(1., rim);
    }
    let mut ground = el()
        .size(w, h)
        .radius(h * 0.5)
        .fill(ink.off)
        .border(1., ink.edge)
        .a11y_hidden();
    if live {
        ground = ground.group_fill(ink.over);
    }
    let [below, above] = motion::knob([face(&ink.knob), face(&ink.knob_on)], on, still);
    let ground = ground
        .child(motion::fills(fill, on, still))
        .child(below)
        .child(above.key("knob"));
    if live { ground } else { ground.opacity(0.42) }
}

pub(crate) fn switch(look: &Look, say: Say<'_>, turn: Turn) -> El {
    let (w, h) = height::SWITCH;
    let base = target(look, say, false)
        .role("switch")
        .checked(turn.on)
        .size(w, h)
        .radius(h * 0.5)
        .child(drawn(look, turn, say.live()));
    let base = if say.live() {
        let response = motion::fade(motion::HOVER);
        Turn::feels(base, say.key).hover_motion(response, response)
    } else {
        base
    };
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
    if let Some(edge) = look.edge {
        base = base.border(1., edge);
    }
    if live {
        base = felt(base, 0.97).hover_fill(look.hover);
    }
    // It goes as the one under the pointer comes back.
    let ground = el()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .radius(radius::control(height::ANSWER))
        .fill(look.hover)
        .inert()
        .a11y_hidden();
    let arrow = motion::turns(Glyph::Down.el(16., look.ink2), open, still);
    let base = base
        .child(motion::lit(ground, open, still))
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

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_knob_gives_goes_front_first_and_turns_round_where_it_is() {
    use rune::{App, AppSpec, Cx, Env, Runtime, tooling::HeadlessScopeGuard};
    const FRAME: f64 = 1. / 60.;
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let turn = Turn::of(s, "it", s.settings.autoplay);
        let it = switch(&s.look, Say::new("it", "It"), turn);
        motion::still(row().child(it.on_press(|s: &mut State| {
            s.settings.autoplay = !s.settings.autoplay;
        })))
    }
    // The left and the right edge of the knob, from the left of its switch.
    let edges = |rt: &Runtime<State>| {
        let from = rt.presented("it").unwrap().0[0];
        let [x, _, w, _] = rt.presented("knob").unwrap().0;
        [x - from, x + w - from]
    };
    let rest = |rt: &mut Runtime<State>| {
        for _ in 0..60 {
            rt.frame(FRAME);
        }
        assert!(!rt.frame(FRAME), "it is still at work");
    };
    let _scope = HeadlessScopeGuard::enter();
    let mut state = crate::probe::start("still-queue", true).unwrap();
    state.settings.autoplay = false;
    state.wheel.reduced.set(false);
    let mut spec = AppSpec::without_init("test", (200., 100.), view);
    spec.poll = Some(|s: &mut State, _, tx| s.poll(tx));
    let mut rt = App::new(spec)
        .with_state(state)
        .headless_runtime((200., 100.), Env::new(true, 1.));
    rt.check_live_only(false);
    rt.frame(0.);
    let off = edges(&rt);
    let (w, h) = height::SWITCH;
    let on = [w - off[1], w - off[0]];
    let middle = [w * 0.5, h * 0.5];

    rt.pointer_move(middle[0], middle[1]);
    rt.pointer_down(middle[0], middle[1]);
    rest(&mut rt);
    assert_eq!(edges(&rt), [off[0], off[1] + GIVE]);
    // Let go outside, it only goes back.
    rt.pointer_move(190., 90.);
    rt.pointer_up(190., 90.);
    rest(&mut rt);
    assert_eq!(edges(&rt), off);

    let press = |rt: &mut Runtime<State>| {
        rt.pointer_move(middle[0], middle[1]);
        rt.pointer_down(middle[0], middle[1]);
        rt.pointer_up(middle[0], middle[1]);
        rt.frame(0.);
    };
    press(&mut rt);
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    let way = edges(&rt);
    let gone = [0, 1].map(|i| (way[i] - off[i]) / (on[i] - off[i]));
    assert!(gone[1] > gone[0] + 0.1 && gone[1] < 1., "{gone:?}");
    press(&mut rt);
    let turned = edges(&rt);
    assert!(
        (0..2).all(|i| (turned[i] - way[i]).abs() < 1.),
        "{way:?} to {turned:?}"
    );
    rest(&mut rt);
    assert_eq!(edges(&rt), off);

    // Nobody pressed it: the same way, without the give.
    rt.state
        .post()
        .send(|s: &mut State| s.settings.autoplay = true);
    rt.frame(FRAME);
    rt.frame(FRAME);
    let way = edges(&rt);
    assert!(off[1] < way[1] && way[1] < on[1], "{way:?}");
    rest(&mut rt);
    assert_eq!(edges(&rt), on);

    rt.state.wheel.reduced.set(true);
    press(&mut rt);
    assert_eq!(edges(&rt), off, "it moves with less motion");
}
