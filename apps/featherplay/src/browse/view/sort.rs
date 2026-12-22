//! A single sort control beside Find. The menu lives outside the scroll clip.
use rune::{Align, El, FocusGroupAxis, Key, Side, icon};

use super::{Page, PlaylistSort, SortDirection, State};
use crate::ui::{Icon, face, hit, line, target};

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
    if s.library() == Page::Library {
        &[
            (Custom, Ascending, "Default"),
            (Title, Ascending, "A to Z"),
            (Title, Descending, "Z to A"),
        ]
    } else if s.browse.content.dated {
        PLAYLIST
    } else {
        &PLAYLIST[..3]
    }
}

fn selected(s: &State, (sort, direction, _): Choice) -> bool {
    let order = &s.browse.order;
    order.sort == sort && (s.library() != Page::Library || order.direction == direction)
}

pub(crate) fn close(s: &mut State) {
    s.browse.order.sort_open = false;
}

fn open(s: &mut State) {
    s.browse.order.sort_open = super::can_find(s);
}

pub(super) fn button(s: &State, width: f32) -> El {
    static SORT: rune::Icon = rune::Icon {
        name: "featherplay-sort",
        view: 24.,
        body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M7 5 V19 M4 16 L7 19 L10 16 M14 7 H20 M14 12 H18 M14 17 H16"/>"#,
    };
    let t = &s.theme;
    let options = choices(s);
    let choice = options
        .iter()
        .copied()
        .find(|&c| selected(s, c))
        .unwrap_or(options[0]);
    let mut name = s.tr(choice.2);
    if s.library() == Page::List && s.browse.order.direction == SortDirection::Descending {
        name.push_str(" ↓");
    }
    let label = s.tr("Sort by");
    let expanded = s.browse.order.sort_open;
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
    let min_field = if s.library() == Page::Library {
        220.
    } else {
        320.
    };
    if width < min_field + 82. + name.chars().count() as f32 * 7. {
        button = button.w(36.).help(t.tooltip(&format!("{label} · {name}")));
    } else {
        button = button
            .px(12.)
            .max_w(width - min_field - 8.)
            .child(
                line(&name, 14., 600., t.text)
                    .min_w(0.)
                    .shrink()
                    .help_when_truncated(&name),
            )
            .child(Icon::Down.element(16., t.text));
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
        .fill(t.raised)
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
        let key = if s.library() == Page::Library {
            format!("library-{sort:?}-{direction:?}")
        } else {
            format!("order-{sort:?}")
        };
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
            if s.browse.generation != generation || !s.browse.order.sort_open {
                return;
            }
            close(s);
            let playlist = s.library() == Page::List;
            let order = &mut s.browse.order;
            // Rune also permits reversing a playlist order by picking it again.
            order.direction =
                if playlist && order.sort == sort && order.direction == SortDirection::Ascending {
                    SortDirection::Descending
                } else {
                    direction
                };
            order.sort = sort;
            super::reorder(s);
        }));
    }
    let panel = crate::frosted::Surface::Popover.apply(s, panel);
    crate::ui::motion::menu(panel, s.wheel.reduced.get())
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn dismiss_and_pick_library_sort() {
    let _scope = rune::tooling::HeadlessScopeGuard::enter();
    let state = crate::probe::start("still-library", true).unwrap();
    let mut rt = crate::shell::app(state).headless_runtime((1100., 760.), rune::Env::new(true, 1.));
    rt.frame(0.);
    rt.click(ANCHOR);
    let (x, y) = rt.find("browse-sort-menu").unwrap();
    rt.wheel(x, y, -60.);
    rt.frame(0.);
    assert!(rt.state.browse.order.sort_open);
    rt.key(Key::Escape.into());
    rt.key_up(Key::Escape.into());
    rt.frame(1. / 60.);
    assert_eq!(rt.state.page, Page::Library);
    assert!(!rt.state.browse.order.sort_open);
    assert_eq!(rt.state.browse.order.sort, PlaylistSort::Custom);
    let (x, y) = rt.find("player-bar").unwrap();
    rt.click(ANCHOR);
    rt.wheel(x, y, -60.);
    rt.frame(0.);
    assert!(!rt.state.browse.order.sort_open);
    rt.click(ANCHOR);
    rt.click("library-Title-Descending");
    assert!(!rt.state.browse.order.sort_open);
    assert_eq!(rt.state.browse.order.sort, PlaylistSort::Title);
    assert_eq!(rt.state.browse.order.direction, SortDirection::Descending);
    assert!(rt.state.browse.order.shown.is_some());

    // The menu is drawn over every layer, so it has to go with its page.
    rt.click(ANCHOR);
    rt.key(rune::KeyEvent {
        key: Key::Command('l'),
        mods: rune::Mods::CMD,
    });
    rt.frame(0.1);
    rt.frame(1.);
    assert_eq!(rt.state.page, Page::Lyrics);
    assert!(rt.find("browse-sort-menu").is_none());
    rt.update(|s, _| s.back());
    rt.frame(0.1);
    assert!(rt.find("browse-sort-menu").is_none());
}
