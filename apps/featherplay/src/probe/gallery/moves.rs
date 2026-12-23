//! One entry for each named transition of `ui::motion`. Each goes from one
//! state to the other when `Gallery::open` is turned, and can be turned again
//! halfway. `tests` fails when a transition has no entry.

use rune::{Curve, El, Transition, col, el, text};

use super::{Entry, Gallery, Ground, Hand, Shown};
use crate::State;
use crate::ui::motion;
use crate::ui::parts::{Glyph, Say, button, choice, cover, float};
use crate::ui::tokens::Type;

fn panel(s: &State, key: &str, words: &str) -> El {
    float::surface(&s.look, 14.)
        .key(key)
        .size(220., 96.)
        .center()
        .child(text(words).font(Type::Text.style()).color(s.look.ink))
}

/// What comes and goes, at a place of its own on the sheet.
fn stage(shown: Option<El>, name: &str) -> Vec<Shown> {
    vec![Shown {
        state: "turned by the switch",
        hand: Hand::Off,
        key: name.into(),
        el: el().size(260., 130.).padding(16.).children(shown),
    }]
}

macro_rules! appears {
    ($name:literal, $make:expr) => {
        Entry {
            name: $name,
            ground: Ground::Page,
            moves: true,
            view: |s, g| {
                let make: fn(El, bool) -> El = $make;
                let still = s.wheel.reduced.get();
                stage(
                    g.open
                        .then(|| make(panel(s, "moved", "It comes and goes"), still)),
                    $name,
                )
            },
        }
    };
}

macro_rules! changes {
    ($name:literal, $make:expr) => {
        Entry {
            name: $name,
            ground: Ground::Page,
            moves: true,
            view: |s, g| {
                let make: fn(El, bool) -> El = $make;
                let still = s.wheel.reduced.get();
                let one = if g.open {
                    panel(s, "after", "The second")
                } else {
                    panel(s, "before", "The first")
                };
                stage(Some(make(one.absolute(16., 16.), still)), $name)
            },
        }
    };
}

const COVER: Curve = Curve::tween(0.24, motion::EASE_OUT);

pub(super) const ENTRIES: &[Entry] = &[
    appears!("move-pop", motion::pop),
    appears!("move-list", |el, still| motion::list(el, false, still)),
    appears!("move-listed", motion::listed),
    Entry {
        name: "move-lit",
        ground: Ground::Page,
        moves: true,
        view: |s, g| {
            let still = s.wheel.reduced.get();
            let ring = el()
                .key("moved")
                .size(200., 40.)
                .radius(20.)
                .border(2., s.look.solid);
            stage(Some(motion::lit(ring, g.open, still)), "move-lit")
        },
    },
    appears!("move-rise", motion::rise),
    appears!("move-dialog", motion::dialog),
    Entry {
        name: "move-play",
        ground: Ground::Bar,
        moves: true,
        view: |s, g| {
            let say = Say::new("moved", if g.open { "Pause" } else { "Play" });
            stage(
                Some(button::play(
                    &s.look,
                    say,
                    button::PLAY,
                    g.open,
                    button::still(g.open),
                )),
                "move-play",
            )
        },
    },
    Entry {
        name: "move-switch",
        ground: Ground::Page,
        moves: true,
        view: |s, g| {
            let say = Say::new("moved", "Crossfade");
            let still = s.wheel.reduced.get();
            stage(
                Some(choice::switch(&s.look, say, g.open, still)),
                "move-switch",
            )
        },
    },
    Entry {
        name: "move-mark",
        ground: Ground::Page,
        moves: true,
        view: |s, g| {
            let names = ["Off", "Bars", "A longer one"];
            let at = if g.open { 2 } else { 0 };
            let still = s.wheel.reduced.get();
            let row = choice::answers(
                &s.look,
                el(),
                f32::INFINITY,
                "moved",
                &names,
                Some(at),
                still,
                |i| {
                    let key = format!("moved-{i}");
                    choice::answer(&s.look, Say::new(&key, names[i]), i == at, still)
                },
            );
            stage(Some(row), "move-mark")
        },
    },
    Entry {
        name: "move-opens",
        ground: Ground::Page,
        moves: true,
        view: |s, g| {
            let line = |words| text(words).font(Type::Text.style()).color(s.look.ink);
            let below = col()
                .key("moved")
                .w_full()
                .children((0..3).map(|_| line("What opens").py(4.)));
            let rows = col()
                .w_full()
                .child(line("A row"))
                .child(motion::opens(below, g.open, s.wheel.reduced.get()))
                .child(line("The next row"));
            stage(Some(rows), "move-opens")
        },
    },
    Entry {
        name: "move-crossfade",
        ground: Ground::Page,
        moves: true,
        view: |s, g| {
            let at = usize::from(g.open);
            let one = cover::cover(&s.look, 96., Some(&g.sleeves[at].picture))
                .key(["before", "after"][at])
                .absolute(16., 16.);
            let one = if s.wheel.reduced.get() {
                one
            } else {
                motion::crossfade(one, COVER)
            };
            stage(Some(one), "move-crossfade")
        },
    },
    appears!("move-menu", motion::menu),
    appears!("move-note", motion::note),
    appears!("move-unfold", |el, still| {
        motion::unfold(el, Transition::offset(-40., 0.), still)
    }),
    appears!("move-selection", motion::selection),
    Entry {
        name: "move-clear",
        ground: Ground::Page,
        moves: true,
        view: |s, g| {
            let mark = Glyph::Close.el(20., s.look.ink2).key("moved");
            stage(g.open.then(|| motion::clear(mark)), "move-clear")
        },
    },
    changes!("move-pane", motion::pane),
    changes!("move-answers", motion::answers),
    changes!("move-strip-line", |el, _| motion::strip_line(el)),
    appears!("move-strip-controls", |el, _| {
        motion::strip_controls(el, Curve::tween(0.16, motion::EASE_OUT))
    }),
];

/// The switch at the top of a sheet that moves, for a script to press.
pub(super) fn turn(s: &State, g: &Gallery) -> El {
    let say = Say::new("turn", "Turn");
    col().child(
        choice::switch(&s.look, say, g.open, true).on_press(|s: &mut State| {
            if let Some(g) = &mut s.gallery {
                g.open = !g.open;
            }
        }),
    )
}
