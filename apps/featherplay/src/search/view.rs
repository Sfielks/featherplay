use featherplay_core::text::plain;
use featherplay_ytm::HomeItem;
use rune::{
    Align, Color, Cursor, Curve, Edge, El, Family, Key, KeyEvent, SelectionStyle, Span, Spring,
    TextEdit, TextStyle, Transition, Tx, col, el, row, text_input,
};

use super::{current, dismiss, edited, pick, query, submit};
use crate::ui::{Icon, Theme, body, face, hit, line, motion, muted, scroll, target, title};
use crate::{Page, State};

fn clear(s: &mut State, tx: &mut Tx) {
    dismiss(s);
    s.search.edit.clear();
    tx.focus("search", false);
}

fn input_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if !event.mods.is_empty() || s.search.edit.is_composing() {
        return false;
    }
    match event.key {
        Key::Down | Key::Up => {
            if s.search.count() == 0 {
                if event.key == Key::Down {
                    edited(s);
                }
            } else {
                s.search.step(event.key == Key::Down);
                if let Some(i) = s.search.selected {
                    tx.scroll_into_view(row_key(s, i));
                }
            }
        }
        Key::Escape => {
            if dismiss(s) {
                tx.animated();
            } else if s.search.edit.text.is_empty() {
                tx.blur();
            } else {
                clear(s, tx);
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn field(s: &State, width: f32) -> El {
    search_box(s, width, &s.search.edit, clear, |input| {
        input
            .on_edit(|s: &mut State| &mut s.search.edit)
            .on_input_paste(|s: &mut State, paste, _| {
                let text = paste.text();
                if !text.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
                {
                    return false;
                }
                // Rune's plain single-line paste drops breaks between words.
                let line = query::single_line(text);
                if !line.is_empty() {
                    s.search.edit.paste(&line);
                }
                true
            })
            .on_input_change(|s: &mut State, _| edited(s))
            .on_input_key(input_key)
            .on_focus_change(|s: &mut State, focused, _| {
                if !focused {
                    dismiss(s);
                } else if s.search.edit.text.is_empty() && current(s) {
                    s.search.history();
                }
            })
            .on_submit(submit)
    })
}

fn quiet(t: &Theme) -> Color {
    if t.themed {
        t.dim
    } else {
        Color::srgb(if t.dark { 0x909090 } else { 0x6B6B6B })
    }
}

pub(crate) fn search_box(
    s: &State,
    width: f32,
    edit: &TextEdit,
    clear: fn(&mut State, &mut Tx),
    configure: impl FnOnce(El) -> El,
) -> El {
    let t = &s.theme;
    let settings = s.page == Page::Settings;
    let (key, focus_key, clear_key, label) = if settings {
        (
            "preferences-search",
            "preferences-focus",
            "preferences-clear",
            s.tr("Search settings"),
        )
    } else {
        ("search", "search-focus", "search-clear", s.tr("Search"))
    };
    let hint = if settings || width < 360. {
        label.clone()
    } else {
        s.tr("Search songs, albums, artists, playlists")
    };
    let face_name = if cfg!(windows) {
        "Segoe UI Variable Text"
    } else {
        "Inter"
    };
    let style = TextStyle::new(14., 400.)
        .family(Family::Named(face_name))
        .lh(21.);
    let input = text_input(edit, style)
        .key(key)
        .single_line()
        .max_len(2048)
        .label(&label)
        .help(t.tooltip(&s.tr("Ctrl+K")))
        .grow(1.)
        .min_w(0.)
        .h(36.)
        .align_y(Align::Center)
        .color(t.text)
        .no_focus_ring()
        .selection_style(
            SelectionStyle::new(t.solid)
                .ink(t.on_solid)
                .inactive(t.solid, Some(t.on_solid)),
        )
        // Leave the first letter just clear of the caret.
        .placeholder(format!(" {hint}"), quiet(t));
    let fill = if t.themed || !t.dark {
        t.raised
    } else {
        Color::srgb(0x262626)
    };
    let edge = if t.high_contrast {
        t.border
    } else {
        t.overlay(0.122, 0.102)
    };
    let hover = if t.high_contrast {
        t.text
    } else {
        t.overlay(0.251, 0.22)
    };
    let response = motion::fade(motion::HOVER);
    let mut rim = el()
        .absolute(0., 0.)
        .size(width, 36.)
        .radius(18.)
        .border(1., edge);
    let mut icon = Icon::Search.element(20., quiet(t));
    if edit.focused {
        rim = rim.border(1.5, t.accent);
        icon = icon.color(t.text);
    } else if !t.hover_held {
        rim = rim.group_border(hover);
        icon = icon.group_color(t.dim);
    }
    let mut bar = row()
        .key(focus_key)
        .size(width, 36.)
        .min_w(0.)
        .pl(16.)
        .gap(12.)
        .radius(18.)
        .center_y()
        .fill(fill)
        .hover_group_pointer()
        .hover_motion(response, response)
        .focus_within_ring(2., 0., t.accent.alpha(0.32))
        .cursor(Cursor::Text)
        .preserve_focus_on_press(true)
        .on_press(move |_: &mut State, tx: &mut Tx| tx.focus(key, false))
        .role("group")
        .focusable(false)
        .child(rim)
        .child(icon)
        .child(configure(input));
    // Keep the focused editor's trailing inset at 44 px through letter one.
    if !edit.text.is_empty() {
        let label = s.tr("Clear search");
        let base = target(t, clear_key, &label);
        let fade = Curve::tween(0.1, motion::EASE_OUT);
        let button = face(t, base, 16., 0.96, (t.hover, t.pressed()))
            .absolute(width - 36., 2.)
            .size(32., 32.)
            .keyboard_focus_only()
            .preserve_focus_on_press(true)
            .on_press(clear)
            .help(t.tooltip(&label))
            .transition(Transition::scale(0.88).allow_small_scale())
            .transition_motion(fade, fade)
            .enter_in_instant()
            .child(Icon::Close.element(18., t.dim).group_color(t.text));
        bar = bar.child(button);
    } else if width >= 400. && !edit.focused {
        let caps = row()
            .gap(4.)
            .a11y_hidden()
            .transition(Transition::none())
            .children([s.tr("Ctrl").as_str(), "K"].map(|key| {
                row()
                    .h(20.)
                    .min_w(20.)
                    .px(6.)
                    .center()
                    .radius(4.)
                    .fill(t.overlay(0.047, 0.031))
                    .border(1., hover)
                    .child(line(key, 11., 600., t.dim))
            }));
        return bar.pr(12.).child(caps);
    }
    bar.pr(44.)
}

fn row_key(s: &State, index: usize) -> String {
    format!("suggestion-{}-{index}", s.search.revision)
}

fn option(s: &State, index: usize, label: &str, height: f32) -> El {
    let t = &s.theme;
    let revision = s.search.revision;
    let selected = s.search.selected == Some(index);
    // The pointer and the arrow keys move one highlight. A stationary
    // pointer must not leave a second row lit after a keyboard step.
    let row = target(t, &row_key(s, index), label)
        .w_full()
        .h(height)
        .pl(8.)
        .pr(12.)
        .gap(12.)
        .radius(10.)
        .motion(Spring::new(0.1, 0.))
        .fill(if selected {
            t.hover
        } else {
            Color::TRANSPARENT
        })
        .press_fill(t.pressed())
        .role("option")
        .a11y_selected(selected)
        .tab_index(-1)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .on_hover_change(move |s: &mut State, inside, _| {
            if revision != s.search.revision {
                return;
            }
            if inside && !s.wheel.held() {
                s.search.selected = Some(index);
            } else if s.search.selected == Some(index) {
                s.search.selected = None;
            }
        })
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if revision == s.search.revision {
                pick(s, index, tx);
            }
        });
    motion::press(row, 0.99)
}

pub(crate) fn overlay(s: &State, width: f32, room: f32) -> Option<El> {
    let search = &s.search;
    if search.count() == 0 || !search.edit.focused || !current(s) {
        return None;
    }
    let t = &s.theme;
    let music = &search.shown;
    let recent = search.edit.text.trim().is_empty();
    let mut items = scroll(&format!("suggestions-{}", search.revision))
        .role("listbox")
        .label(s.tr("Search suggestions"))
        .preserve_focus_on_press(true);
    let mut height = 0_f32;
    if recent {
        let revision = search.revision;
        height += 34.;
        items = items.child(
            row()
                .h(34.)
                .center_y()
                .px(10.)
                .child(muted(t, &s.tr("Searches")).grow(1.))
                .child(
                    hit(t, "search-clear-history", &s.tr("Clear"))
                        .preserve_focus_on_press(true)
                        .keyboard_focus_only()
                        .px(8.)
                        .h(30.)
                        .child(body(t, &s.tr("Clear")))
                        .on_press(move |s: &mut State| {
                            if revision == s.search.revision {
                                s.search.recent.clear();
                                dismiss(s);
                            }
                        }),
                ),
        );
    }
    for (i, q) in music.queries.iter().enumerate() {
        let icon = if q.history {
            Icon::History
        } else {
            Icon::Search
        };
        let mut text = body(t, &q.text)
            .min_w(0.)
            .grow(1.)
            .help_when_truncated(&q.text);
        if q.typed > 0 && q.text.is_char_boundary(q.typed) && plain(&q.text) == q.text {
            text = text.spans(vec![Span::new(0, q.typed).bold()]);
        }
        items = items.child(
            option(s, i, &q.text, 40.)
                .child(icon.element(
                    20.,
                    if search.selected == Some(i) {
                        t.text
                    } else {
                        quiet(t)
                    },
                ))
                .child(text),
        );
        height += 40.;
    }
    if !music.queries.is_empty() && !music.results.is_empty() {
        items = items.child(divider(s));
        height += 9.;
    }
    for (i, r) in music.results.iter().enumerate() {
        let (name, image) = match &r.item {
            HomeItem::Track(track) => (track.display_title(), s.cover(track, 40.)),
            HomeItem::Album(a) => (
                a.title.as_str().into(),
                s.image(a.thumbnail.as_deref(), 40.),
            ),
            HomeItem::Artist(a) => (
                a.name.as_str().into(),
                s.image(a.thumbnail.as_deref(), 40.).radius(20.),
            ),
            HomeItem::Playlist(p) => (
                p.title.as_str().into(),
                s.image(p.thumbnail.as_deref(), 40.),
            ),
        };
        let label = if r.subtitle.is_empty() {
            name.to_string()
        } else {
            format!("{name}, {}", r.subtitle)
        };
        let mut details = col().grow(1.).min_w(0.).gap(2.).child(
            title(t, &name, 14.)
                .w_full()
                .help_when_truncated(name.as_ref()),
        );
        if !r.subtitle.is_empty() {
            details = details.child(
                line(&plain(&r.subtitle), 12., 400., quiet(t))
                    .w_full()
                    .help_when_truncated(&r.subtitle),
            );
        }
        items = items.child(
            option(s, music.queries.len() + i, &label, 56.)
                .child(image)
                .child(details),
        );
        height += 56.;
    }
    if !search.settings.is_empty() && height > 0. {
        items = items.child(divider(s));
        height += 9.;
    }
    for (i, name) in search.settings.iter().enumerate() {
        let index = music.queries.len() + music.results.len() + i;
        items = items.child(
            option(s, index, name, 56.)
                .child(
                    row()
                        .size(40., 40.)
                        .center()
                        .radius(10.)
                        .fill(t.selected())
                        .border(1., t.border)
                        .child(Icon::Settings.element(
                            20.,
                            if search.selected == Some(index) {
                                t.text
                            } else {
                                t.dim
                            },
                        )),
                )
                .child(
                    title(t, name, 14.)
                        .grow(1.)
                        .min_w(0.)
                        .help_when_truncated(name),
                ),
        );
        height += 56.;
    }
    let edge = if t.high_contrast {
        t.border
    } else {
        t.overlay(0.051, 0.078)
    };
    let mut panel = col()
        .key("search-panel")
        .w(width)
        .h((height + 16.).min(room.max(0.)))
        .preserve_focus_on_press(true)
        .hit()
        .on_wheel(|_: &mut State, _, _| true)
        .fill(t.panel)
        .radius(16.)
        .clip_rounded(16.)
        .shadow(8., 20., Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }))
        .border(1., edge);
    // Keep the card and the moving rows mounted across answers. The
    // scroll view itself gets a fresh key so each new result starts at 0.
    let mut rows = col()
        .w_full()
        .h_full()
        .padding(8.)
        .instant_changes()
        .child(items);
    if s.wheel.reduced.get() {
        panel = panel.transition(Transition::none());
        rows = rows.transition(Transition::none());
    } else {
        let unfold = |view: El, effect: Transition| {
            view.transition(effect.fade_last(0.01))
                .transition_motion(
                    Curve::tween(0.16, motion::EASE_OUT),
                    Curve::tween(0.14, motion::DRAWER),
                )
                .enter_in_instant()
        };
        panel = unfold(panel, Transition::reveal(Edge::Top));
        rows = unfold(rows, Transition::move_edge(Edge::Top));
    }
    Some(crate::frosted::Surface::Popover.apply(s, panel).child(rows))
}

fn divider(s: &State) -> El {
    row()
        .h(9.)
        .w_full()
        .center_y()
        .px(8.)
        .child(el().w_full().h(1.).fill(s.theme.border))
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn pointer_and_arrows_share_one_suggestion_without_taking_text_focus() {
    use rune::{Env, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("home", true).unwrap();
    assert!(super::bind(&mut s));
    s.search.remember("first");
    s.search.remember("second");
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.frame(0.);
    let [x, y, ..] = rt.presented("search-focus").unwrap().0;
    rt.pointer_down(x + 26., y + 18.);
    rt.pointer_up(x + 26., y + 18.);
    for _ in 0..15 {
        rt.frame(1. / 60.);
    }
    assert_eq!(rt.presented_focus_key(), Some("search"));
    let (x, y) = rt.find(&row_key(&rt.state, 0)).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.);
    assert_eq!(rt.state.search.selected, Some(0));
    rt.key(Key::Down.into());
    rt.key_up(Key::Down.into());
    rt.frame(0.);
    rt.pointer_leave();
    rt.frame(0.);
    assert_eq!(rt.state.search.selected, Some(1));
    assert_eq!(rt.presented_focus_key(), Some("search"));
    rt.key(Key::Enter.into());
    rt.key_up(Key::Enter.into());
    rt.frame(0.);
    assert_eq!(crate::browse::query(&rt.state), Some("first"));
}
