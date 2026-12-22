//! What the rows are made with: a switch, a few answers side by side, a value
//! that opens a list, buttons and steps. The parts draw them, and here they
//! get their settings.

use featherplay_controller::controller::Change;
use featherplay_store::Settings;
use rune::{Align, Color, Cx, El, FocusGroupAxis, Key, ScrollSpec, Side, Tx, col, row};

use super::table::Entry;
use super::{State, save};
use crate::ui::look::Look;
use crate::ui::motion;
use crate::ui::parts::button::{On, Spot, pill, round, words};
use crate::ui::parts::menu::{self, Row as Item};
use crate::ui::parts::{self, Can, Glyph, Inks, Say, choice, setting};
use crate::ui::size::Class;
use crate::ui::tokens::Type;

/// The list of values that is open.
pub(super) const LIST: &str = "preferences-options";

pub(super) struct Form<'a> {
    pub s: &'a State,
    #[cfg_attr(feature = "probe", allow(dead_code, reason = "the updates wake by it"))]
    pub cx: &'a Cx<State>,
    pub look: &'a Look,
    /// The rows' own width.
    pub col: f32,
    pub still: bool,
}

/// Where a row's control stands, and how much room its words leave for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum End {
    Switch,
    /// One quiet word.
    Word,
    /// The keys of a shortcut.
    Keys,
    /// At the right. In a narrow page it goes under the words.
    #[default]
    Beside,
    /// The same for answers side by side, which reach past the text.
    Chips,
    /// Always under the words.
    Under,
}

impl End {
    pub(super) fn room(self) -> f32 {
        match self {
            Self::Switch => 76.,
            Self::Word => 132.,
            Self::Keys => 216.,
            _ => 224.,
        }
    }
}

/// What a row holds besides its name.
#[derive(Default)]
pub(super) struct Row {
    pub end: End,
    pub controls: Vec<El>,
    /// In place of what the table says.
    pub text: Option<String>,
    /// What hangs under it, as wide as the row.
    pub below: Vec<El>,
    /// The answers, for the search.
    pub answers: String,
    /// The part of the profile's picture it changes.
    pub part: Option<&'static str>,
}

impl Row {
    pub(super) fn new(end: End, controls: impl IntoIterator<Item = El>) -> Self {
        Self {
            end,
            controls: controls.into_iter().collect(),
            ..Self::default()
        }
    }

    pub(super) fn text(self, text: String) -> Self {
        Self {
            text: Some(text),
            ..self
        }
    }

    pub(super) fn under(mut self, el: impl IntoIterator<Item = El>) -> Self {
        self.below.extend(el);
        self
    }

    pub(super) fn part(self, part: &'static str) -> Self {
        Self {
            part: Some(part),
            ..self
        }
    }
}

/// One of the answers of a setting.
#[derive(Clone)]
pub(super) struct Answer<T> {
    pub value: T,
    pub label: String,
    /// The ground and the accent of a theme.
    pub swatch: Option<(Color, Color)>,
    /// The name of the group that starts here.
    pub head: Option<String>,
    /// More about it, under its name.
    pub small: String,
}

impl<T> Answer<T> {
    pub(super) fn new(value: T, label: String) -> Self {
        Self {
            value,
            label,
            swatch: None,
            head: None,
            small: String::new(),
        }
    }
}

pub(crate) fn close_list(s: &mut State) {
    s.preferences.dropdown = None;
}

impl<'a> Form<'a> {
    pub(super) fn tr(&self, name: &'static str) -> String {
        self.s.tr(name)
    }

    pub(super) fn quiet(&self, word: &str) -> Row {
        Row::new(End::Word, [setting::quiet(self.look, word)])
    }

    /// A sentence under a row, in the second ink.
    pub(super) fn note(&self, text: &str) -> El {
        parts::words(text, Type::SecondLine, self.look.ink2)
    }

    pub(super) fn wrong(&self, text: &str) -> El {
        setting::wrong(self.look, text)
    }

    pub(super) fn switch(&self, e: &Entry, on: bool, act: impl Fn(&mut State) + 'static) -> Row {
        let label = e.label(self.s);
        let key = format!("pref-{}", e.name);
        let say = Say::new(&key, &label);
        Row::new(
            End::Switch,
            [choice::switch(self.look, say, on, self.still).on_press(act)],
        )
    }

    pub(super) fn toggle(
        &self,
        e: &Entry,
        read: fn(&Settings) -> bool,
        apply: fn(bool) -> Change,
    ) -> Row {
        self.switch(e, read(&self.s.settings), move |s: &mut State| {
            let change = apply(!read(&s.settings));
            save(s, change);
        })
    }

    pub(super) fn pill(&self, key: &str, label: &str, act: impl Fn(&mut State) + 'static) -> El {
        pill(self.look, Say::new(key, label), false, None).on_press(act)
    }

    /// A word that does something, for what is rarer than the pill beside it.
    pub(super) fn word(&self, key: &str, label: &str, act: impl Fn(&mut State) + 'static) -> El {
        words(
            Inks::plain(self.look),
            self.look,
            Say::new(key, label),
            false,
        )
        .on_press(act)
    }

    pub(super) fn press(
        &self,
        key: &str,
        label: &'static str,
        act: impl Fn(&mut State) + 'static,
    ) -> Row {
        Row::new(End::Beside, [self.pill(key, &self.tr(label), act)])
    }

    /// Fixed answers that are saved as they are.
    pub(super) fn pick<T: Copy + PartialEq + 'static>(
        &self,
        e: &Entry,
        now: T,
        answers: impl IntoIterator<Item = (T, &'static str)>,
        change: fn(&Settings, T) -> Change,
    ) -> Row {
        let answers = answers
            .into_iter()
            .map(|(value, label)| Answer::new(value, self.tr(label)))
            .collect();
        self.answers(e, Some(now), None, answers, move |s, value| {
            let change = change(&s.settings, value);
            save(s, change);
        })
    }

    /// Up to three short answers stand side by side, more are in a list.
    pub(super) fn answers<T: Clone + PartialEq + 'static>(
        &self,
        e: &Entry,
        now: Option<T>,
        said: Option<String>,
        answers: Vec<Answer<T>>,
        act: impl Fn(&mut State, T) + Clone + 'static,
    ) -> Row {
        let letters: usize = answers.iter().map(|a| a.label.chars().count()).sum();
        let all = answers
            .iter()
            .fold(String::new(), |all, a| all + " " + &a.label);
        let few = answers.len() <= 3 && letters <= 22 && said.is_none();
        let mut row = if few {
            Row::new(End::Chips, [self.chips(e, now, answers, act)])
        } else {
            Row::new(End::Beside, [self.list(e, now, said, answers, act)])
        };
        row.answers = all;
        row
    }

    fn chips<T: Clone + PartialEq + 'static>(
        &self,
        e: &Entry,
        now: Option<T>,
        answers: Vec<Answer<T>>,
        act: impl Fn(&mut State, T) + Clone + 'static,
    ) -> El {
        let name = e.label(self.s);
        answers
            .into_iter()
            .enumerate()
            .fold(self.group(&name).gap(2.), |group, (i, answer)| {
                let chosen = now.as_ref() == Some(&answer.value);
                let key = format!("pref-{}-{i}", e.name);
                let chip = choice::chip(self.look, Say::new(&key, &answer.label), chosen, false)
                    .role("radio")
                    .focus_selected(chosen);
                let (act, value) = (act.clone(), answer.value);
                group.child(chip.on_press(move |s: &mut State| act(s, value.clone())))
            })
    }

    /// Answers side by side are one stop for Tab, and the arrows choose.
    pub(super) fn group(&self, name: &str) -> El {
        row()
            .role("radiogroup")
            .label(name)
            .shrink()
            .flex_wrap()
            .center_y()
            .focus_group()
            .focus_group_axis(FocusGroupAxis::Horizontal)
            .focus_follows()
            .on_key(|_: &mut State, event, _| {
                // The arrows have chosen already. Space must not reach playback.
                event.mods.is_empty() && matches!(&event.key, Key::Text(k) if k == " ")
            })
    }

    fn list<T: Clone + PartialEq + 'static>(
        &self,
        e: &Entry,
        now: Option<T>,
        said: Option<String>,
        answers: Vec<Answer<T>>,
        act: impl Fn(&mut State, T) + Clone + 'static,
    ) -> El {
        let (s, look, name) = (self.s, self.look, e.name);
        let label = e.label(s);
        let key = format!("pref-{name}");
        let chosen = answers.iter().find(|a| now.as_ref() == Some(&a.value));
        let said = said
            .or_else(|| chosen.map(|a| a.label.clone()))
            .unwrap_or_default();
        let mark = chosen
            .and_then(|a| a.swatch)
            .map(|(ground, accent)| setting::swatch(look, ground, accent));
        let open = s.preferences.dropdown == Some(name);
        let show = move |s: &mut State| s.preferences.dropdown = Some(name);
        let value = choice::valued(look, Say::new(&key, &label), mark, &said, open)
            .shrink()
            .on_key(move |s: &mut State, event, _| {
                let down = event.key == Key::Down && event.mods.alt;
                if down {
                    show(s);
                }
                down
            })
            .on_press(show);
        if !open {
            return value;
        }
        let longest = answers
            .iter()
            .map(|a| a.label.chars().count())
            .max()
            .unwrap_or_default();
        let wide = (longest as f32 * 7.5 + 84.).clamp(200., 330.);
        let mut list = menu::menu(look, LIST, &label, &key, wide)
            .role("listbox")
            .modal(true, |s: &mut State| s.post().send(close_list))
            .modal_wheel_outside(true)
            .anchored_fit(&key, Side::Bottom, Align::End, 4.);
        let mut rows = col()
            .key("preferences-options-rows")
            .w_full()
            .max_h(menu::LIST - 16.)
            .shrink()
            .min_h(0.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for (i, answer) in answers.into_iter().enumerate() {
            if let Some(head) = &answer.head {
                rows = rows.child(menu::sub(look, head));
            }
            let chosen = now.as_ref() == Some(&answer.value);
            let key = format!("pref-{name}-{i}");
            if chosen {
                list = list.focus_group_active(&key);
            }
            let of = Item {
                chosen: Some(chosen),
                small: &answer.small,
                ..Item::default()
            };
            let mut item = menu::item(look, Say::new(&key, &answer.label), of)
                .role("option")
                .a11y_selected(chosen);
            if let Some((ground, accent)) = answer.swatch {
                item = item.child(setting::swatch(look, ground, accent));
            }
            let (act, value) = (act.clone(), answer.value);
            rows = rows.child(item.on_press(move |s: &mut State| {
                if s.preferences.dropdown == Some(name) {
                    close_list(s);
                    if !chosen {
                        act(s, value.clone());
                    }
                }
            }));
        }
        let list = crate::frosted::Surface::Popover.apply(s, list.child(rows));
        value.portal("home-popup", motion::pop(list, self.still))
    }

    /// Less, the value, more. `ends` says whether each of the two still goes on.
    pub(super) fn steps(
        &self,
        name: &str,
        said: &str,
        value: El,
        names: [&'static str; 2],
        goes: [bool; 2],
        act: fn(&mut State, i32),
    ) -> El {
        let step = |i: usize| {
            let key = format!("pref-{name}-{}", if i == 0 { "less" } else { "more" });
            let label = self.tr(names[i]);
            let can = if goes[i] { Can::Yes } else { Can::No(said) };
            let glyph = if i == 0 { Glyph::Minus } else { Glyph::Plus };
            let by = if i == 0 { -1 } else { 1 };
            let say = Say::new(&key, &label).can(can);
            let button = round(
                self.look,
                Inks::plain(self.look),
                Spot::Row,
                say,
                glyph,
                On::Never,
            );
            if goes[i] {
                button.on_press(move |s: &mut State| act(s, by))
            } else {
                button
            }
        };
        row()
            .role("group")
            .label(name)
            .gap(2.)
            .center_y()
            .child(step(0))
            .child(value)
            .child(step(1))
    }

    /// Fields that open under a row, each with its name, and what ends them.
    pub(super) fn stack(
        &self,
        fields: impl IntoIterator<Item = (String, El)>,
        save: fn(&mut State, &mut Tx),
        close: fn(&mut State),
    ) -> El {
        let look = self.look;
        let named = fields.into_iter().map(|(name, field)| {
            col()
                .w_full()
                .gap(5.)
                .child(parts::say(&name, Type::SecondLine, look.ink2))
                .child(field.w_full().max_w(420.))
        });
        let ends = row()
            .gap(12.)
            .center_y()
            .child(
                pill(look, Say::new("pref-save", &self.tr("Save")), false, None)
                    .on_press(move |s: &mut State, tx: &mut Tx| save(s, tx)),
            )
            .child(self.word("pref-cancel", &self.tr("Cancel"), close));
        col().w_full().gap(12.).children(named).child(ends)
    }
}

/// Whether a page this wide has its larger controls under the words.
pub(super) fn stacked(class: Class) -> bool {
    class <= Class::Medium
}
