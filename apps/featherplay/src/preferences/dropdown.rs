//! Compact choices for settings that share their row with a description.
use featherplay_controller::controller::Change;
use featherplay_store::Settings;
use rune::{Align, Color, FocusGroupAxis, Key, Side};

use super::{Form, State, save};
use crate::ui::{Icon, hit, line, transient_popup};

pub(crate) fn close(s: &mut State) {
    s.preferences.dropdown = None;
}

impl Form<'_> {
    pub(super) fn dropdown<T: Copy + PartialEq + 'static, const N: usize>(
        &mut self,
        name: &'static str,
        current: T,
        choices: [(T, &'static str); N],
        change: fn(&Settings, T) -> Change,
    ) {
        if !self.matches_options(name, choices.iter().map(|&(_, label)| label)) {
            return;
        }
        let s = self.s;
        let t = &s.theme;
        let anchor = format!("pref-{name}");
        let label = s.tr(name);
        let selected = choices.iter().find(|(value, _)| *value == current);
        let value = selected.map_or_else(String::new, |&(_, text)| s.tr(text));
        let open = s.preferences.dropdown == Some(name);
        let show = move |s: &mut State| s.preferences.dropdown = Some(name);
        let stack = self.width < 340.;
        let mut button = hit(t, &anchor, &label)
            .role("combobox")
            .a11y_value(&value)
            .expanded(open)
            .max_w(if stack { self.width } else { self.width * 0.52 })
            .h(34.)
            .px(11.)
            .gap(6.)
            .fill(t.selected())
            .border(1., t.border)
            .child(
                line(&value, 12., 600., t.text)
                    .shrink()
                    .min_w(0.)
                    .help_when_truncated(&value),
            )
            .child(Icon::Down.element(12., t.dim))
            .on_key(move |s: &mut State, e, _| {
                if e.key == Key::Down && e.mods.alt {
                    show(s);
                    return true;
                }
                false
            })
            .on_press(show);
        if open {
            let mut list = transient_popup(close)
                .key("preferences-options")
                .w(240.)
                .padding(6.)
                .fill(t.raised)
                .radius(12.)
                .border(1., t.border)
                .shadow(8., 20., Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }))
                .anchored_fit(&anchor, Side::Bottom, Align::End, 4.)
                .focus_return(anchor)
                .hit()
                .role("listbox")
                .label(&label)
                .focus_group()
                .focus_group_axis(FocusGroupAxis::Vertical)
                .focus_group_wrap(true);
            for (i, (choice, text)) in choices.into_iter().enumerate() {
                let key = format!("pref-{name}-{i}");
                let title = s.tr(text);
                let mut item = hit(t, &key, &title)
                    .role("option")
                    .a11y_selected(choice == current)
                    .h(36.)
                    .gap(8.)
                    .px(10.)
                    .child(
                        line(&title, 14., 400., t.text)
                            .grow(1.)
                            .min_w(0.)
                            .help_when_truncated(&title),
                    );
                if choice == current {
                    list = list.focus_group_active(&key);
                    item = item
                        .fill(t.selected())
                        .child(Icon::Check.element(18., t.text));
                }
                list = list.child(item.on_press(move |s: &mut State| {
                    if s.preferences.dropdown == Some(name) {
                        close(s);
                        if choice != current {
                            save(s, change(&s.settings, choice));
                        }
                    }
                }));
            }
            let list = crate::frosted::Surface::Popover.apply(s, list);
            button = button.portal(
                "home-popup",
                crate::ui::motion::menu(list, s.wheel.reduced.get()),
            );
        }
        self.push_field(name, button, stack);
    }
}
