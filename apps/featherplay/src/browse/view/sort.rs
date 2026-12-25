//! A single sort control beside Find. The menu lives outside the scroll clip.
use rune::{Align, El, FocusGroupAxis, Key, Side, icon};

use super::{Open, Page, PlaylistSort, SortDirection, State};
use crate::ui::{Icon, face, hit, line, motion, target};

const ANCHOR: &str = "browse-sort";
type Choice = (PlaylistSort, SortDirection, &'static str);

fn choices(s: &State) -> &'static [Choice] {
    use PlaylistSort::*;
    use SortDirection::*;
    const PLAYLIST: &[Choice] = &[
        (Custom, Ascending, "Custom order"),
        (Title, Ascending, "Title"),
        (Artist, Ascending, "Artist"),
        (DateAdded, Ascending, "Date added"),
    ];
    if s.browse.content.dated {
        PLAYLIST
    } else {
        &PLAYLIST[..3]
    }
}

fn selected(s: &State, (sort, ..): Choice) -> bool {
    let order = &s.browse.order;
    order.sort == sort
}

pub(crate) fn close(s: &mut State) {
    s.browse.order.open = None;
}

fn open(s: &mut State) {
    s.browse.order.open = super::can_find(s).then_some(Open::Sort);
}

const MIN_FIELD: f32 = 320.;

fn chosen(s: &State) -> String {
    let options = choices(s);
    let choice = options.iter().find(|&&c| selected(s, c));
    let mut name = s.tr(choice.unwrap_or(&options[0]).2);
    if s.library() == Page::List && s.browse.order.direction == SortDirection::Descending {
        name.push_str(" ↓");
    }
    name
}

fn small(name: &str, width: f32) -> bool {
    width < MIN_FIELD + 82. + name.chars().count() as f32 * 7.
}

/// How wide the button is.
pub(super) fn wide(s: &State, width: f32) -> f32 {
    let name = chosen(s);
    if small(&name, width) {
        return 36.;
    }
    let text = rune::text::measure(&name, &[], crate::ui::font(14., 600.), None);
    (12. + 18. + 8. + text.0.ceil() + 8. + 16. + 12.).min(width - MIN_FIELD - 8.)
}

pub(super) fn button(s: &State, width: f32) -> El {
    static SORT: rune::Icon = rune::Icon {
        name: "featherplay-sort",
        view: 24.,
        body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M7 5 V19 M4 16 L7 19 L10 16 M14 7 H20 M14 12 H18 M14 17 H16"/>"#,
    };
    let t = &s.theme;
    let name = chosen(s);
    let label = s.tr("Sort by");
    let expanded = s.browse.order.open.is_some();
    let base = target(t, ANCHOR, &label)
        .role("combobox")
        .a11y_value(&name)
        .expanded(expanded)
        .fill(if expanded { t.active } else { t.selected() });
    let mut button = face(
        t,
        base,
        18.,
        0.96,
        (t.overlay(0.06, 0.05), t.overlay(0.16, 0.13)),
    )
    .h(36.)
    .gap(8.)
    .child(icon(&SORT, 18.).color(t.text))
    .on_key(|s: &mut State, e, _| {
        if e.key == Key::Down && e.mods.alt {
            open(s);
            return true;
        }
        false
    })
    .on_press(open);
    if small(&name, width) {
        button = button.w(36.).help(t.tooltip(&format!("{label} · {name}")));
    } else {
        button = button
            .px(12.)
            .max_w(width - MIN_FIELD - 8.)
            .child(
                line(&name, 14., 600., t.text)
                    .min_w(0.)
                    .shrink()
                    .help_when_truncated(&name),
            )
            .child(motion::Arrow::plain(16.).el(t.text, expanded, s.wheel.reduced.get()));
    }
    button
}

pub(super) fn menu(s: &State) -> El {
    let t = &s.theme;
    let generation = s.browse.generation;
    let mut panel = crate::ui::transient_popup(close)
        .key("browse-sort-menu")
        .w(208.)
        .padding(6.)
        .fill(t.menu().unwrap_or(t.raised))
        .radius(12.)
        .border(1., t.border)
        .shadow(
            8.,
            20.,
            rune::Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }),
        )
        .anchored_fit(ANCHOR, Side::Bottom, Align::End, 4.)
        .focus_return(ANCHOR)
        .hit()
        .role("menu")
        .label(s.tr("Sort by"))
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Vertical)
        .focus_group_wrap(true);
    for &choice @ (sort, direction, label) in choices(s) {
        let active = selected(s, choice);
        let key = format!("order-{sort:?}");
        let name = s.tr(label);
        let mut item = hit(t, &key, &name)
            .role("menuitem")
            .a11y_selected(active)
            .h(36.)
            .px(10.)
            .gap(8.)
            .child(
                line(&name, 14., 400., t.text)
                    .grow(1.)
                    .min_w(0.)
                    .help_when_truncated(&name),
            );
        if active {
            panel = panel.focus_group_active(&key);
            item = item.child(Icon::Check.element(18., t.text));
        }
        panel = panel.child(item.on_press(move |s: &mut State| {
            if s.browse.generation != generation || s.browse.order.open.is_none() {
                return;
            }
            close(s);
            let order = &mut s.browse.order;
            // Rune also permits reversing a playlist order by picking it again.
            order.direction = if order.sort == sort && order.direction == SortDirection::Ascending {
                SortDirection::Descending
            } else {
                direction
            };
            order.sort = sort;
            super::reorder(s);
        }));
    }
    let panel = crate::frosted::Surface::Menu.apply(s, panel);
    crate::ui::motion::pop(panel, s.wheel.reduced.get())
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn dismiss_and_pick_library_sort() {
    let _scope = rune::tooling::HeadlessScopeGuard::enter();
    let state = crate::probe::start("library", true).unwrap();
    let mut rt = crate::shell::app(state).headless_runtime((1100., 760.), rune::Env::new(true, 1.));
    rt.frame(0.);
    rt.click(ANCHOR);
    // It has to be open to be under the wheel.
    (0..30).for_each(|_| _ = rt.frame(1. / 60.));
    let (x, y) = rt.find("browse-sort-menu").unwrap();
    rt.wheel(x, y, -60.);
    rt.frame(0.);
    assert!(rt.state.browse.order.open.is_some());
    rt.key(Key::Escape.into());
    rt.key_up(Key::Escape.into());
    rt.frame(1. / 60.);
    assert_eq!(rt.state.page, Page::Library);
    assert!(rt.state.browse.order.open.is_none());
    assert_eq!(rt.state.browse.order.sort, PlaylistSort::Custom);
    let (x, y) = rt.find("player-bar").unwrap();
    rt.click(ANCHOR);
    rt.wheel(x, y, -60.);
    rt.frame(0.);
    assert!(rt.state.browse.order.open.is_none());
    rt.click(ANCHOR);
    (0..30).for_each(|_| _ = rt.frame(1. / 60.));
    rt.click("library-Title-Descending");
    assert!(rt.state.browse.order.open.is_none());
    assert_eq!(rt.state.browse.order.sort, PlaylistSort::Title);
    assert_eq!(rt.state.browse.order.direction, SortDirection::Descending);
    let shown = &rt.state.browse.order.sections[0];
    assert!(!shown.is_sorted(), "the playlists are in their own order");
}
