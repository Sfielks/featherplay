//! Anchored menus share motion, scrolling, focus and placement above the player.
use rune::{Color, Curve, Edge, El, KeyEvent, PointerPress, Transition, Tx, col, el, row};

use crate::ui::{Icon, body, hit, meta, motion, muted, scroll, title};
use crate::{State, chrome, frosted};

pub(super) enum Anchor {
    Button(String),
    Point(PointerPress),
}

fn divider(s: &State) -> El {
    col()
        .h(9.)
        .w_full()
        .px(8.)
        .center_y()
        .child(el().w_full().h(1.).fill(s.theme.border))
}

pub(super) fn heading(s: &State, cover: El, name: &str, subtitle: &str) -> El {
    row()
        .h(56.)
        .w_full()
        .px(8.)
        .gap(12.)
        .center_y()
        .child(cover)
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(1.)
                .child(
                    title(&s.theme, name, 14.)
                        .w_full()
                        .help_when_truncated(name),
                )
                .children((!subtitle.is_empty()).then(|| {
                    meta(&s.theme, subtitle)
                        .w_full()
                        .help_when_truncated(subtitle)
                })),
        )
}

pub(super) fn action(s: &State, key: &str, label: &str, icon: Icon) -> El {
    let t = &s.theme;
    hit(t, key, label)
        .w_full()
        .px(10.)
        .gap(12.)
        .focus_ring(2., -2., t.accent)
        .child(icon.element(18., t.dim))
        .child(body(t, label).min_w(0.).grow(1.).help_when_truncated(label))
}

// A modal keeps Tab inside. Use the same step for arrows and Tab so a
// pointer opening with no selected row starts at the appropriate end.
fn step(s: &mut State, event: &KeyEvent, tx: &mut Tx, keys: &[String]) -> bool {
    // The modal keeps the window's normal shortcut dispatcher out.
    if crate::appearance::zoom_key(s, event) {
        return true;
    }
    let at = keys
        .iter()
        .position(|key| Some(key.as_str()) == tx.focused());
    let Some(next) = super::menu_step(event, at, keys.len()) else {
        return false;
    };
    s.wheel.stop();
    tx.focus(&keys[next], true);
    tx.scroll_into_view_in("song-actions", &keys[next]);
    true
}

pub(super) fn panel(
    s: &State,
    width: f32,
    max_width: f32,
    label: &str,
    heading: El,
    items: Vec<Option<El>>,
    notes: Vec<String>,
) -> El {
    let t = &s.theme;
    let keys: Vec<_> = items
        .iter()
        .flatten()
        .filter_map(El::key_ref)
        .map(str::to_owned)
        .collect();
    let count = keys.len();
    // At high zoom or with many artists, scroll instead of shrinking the
    // controls past a usable size. The cover and title stay in view.
    let available = (s.wheel.bar_top.get() - chrome::HEIGHT - 16.).max(112.);
    let fixed = 16. + 56. + 9. + (items.len() - count) as f32 * 9. + notes.len() as f32 * 37.;
    let row_height = ((available - fixed) / count as f32).floor().clamp(30., 36.);
    let height = (fixed + row_height * count as f32).min(available);
    let mut list = scroll("song-actions").w_full();
    for item in items {
        list = list.child(match item {
            Some(button) => button.h(row_height),
            None => divider(s),
        });
    }
    for note in notes {
        list = list.child(divider(s)).child(
            row()
                .w_full()
                .h(28.)
                .px(8.)
                .center_y()
                .child(muted(t, &note).w_full().help_when_truncated(&note)),
        );
    }
    // Flip above the trigger as soon as the menu would cross the player,
    // even when neither side has room for the whole list.
    let panel_width = width.min(max_width);
    let window = rune::memo::window_size().map_or(width, |(w, _)| w);
    let top = chrome::HEIGHT + 8.;
    let bottom = top + available;
    let rect = match &s.menus.anchor {
        Some(Anchor::Button(key)) => rune::memo::window_layout(key),
        Some(Anchor::Point(at)) => Some([at.x, at.y, 0., 0.]),
        None => None,
    };
    let [x, y, _, h] = rect.unwrap_or([
        (window - panel_width) / 2.,
        top + (available - height) / 2.,
        0.,
        0.,
    ]);
    let up = y + h + height > bottom;
    let left = if x + panel_width + 8. > window {
        x - panel_width
    } else {
        x
    };
    let left = left.clamp(8., (window - panel_width - 8.).max(8.));
    let y = if up { y - height } else { y + h };
    // Keep layout and the hit targets at full size while the mask opens
    // from the resolved edge. Only the contents travel six points.
    let unfold = |node: El, effect: Transition| {
        if s.wheel.reduced.get() {
            node.transition(Transition::none())
        } else {
            node.transition(effect.fade_last(0.01))
                .transition_motion(
                    Curve::tween(0.16, motion::EASE_OUT),
                    Curve::tween(0.14, motion::DRAWER),
                )
                .enter_in_instant()
        }
    };
    let contents = col()
        .w_full()
        .h_full()
        .padding(8.)
        .child(heading)
        .child(divider(s))
        .child(list);
    let mut panel = col()
        .key("actions-panel")
        .focusable(true)
        .tab_index(-1)
        .role("dialog")
        .label(label)
        .absolute(left, y.clamp(top, (bottom - height).max(top)))
        .w(panel_width)
        .h(height)
        .radius(16.)
        .clip_rounded(16.)
        .fill(t.raised)
        .border(1., t.border)
        .shadow(8., 24., Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }))
        .child(unfold(
            contents,
            Transition::offset(0., if up { 6. } else { -6. }),
        ))
        .on_key_preview(move |s: &mut State, event, tx| step(s, event, tx, &keys));
    if let Some(Anchor::Button(key)) = &s.menus.anchor {
        panel = panel.focus_return(key);
    }
    let edge = if up { Edge::Bottom } else { Edge::Top };
    frosted::Surface::Popover.apply(s, unfold(panel, Transition::reveal(edge)))
}
