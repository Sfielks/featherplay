//! Selection stays within reach even when the collection header is off screen.
use super::{Bulk, active, apply_bulk, clear_selection};
use crate::ui::{self, Icon, motion};
use crate::{State, browse};
use featherplay_controller::catalog::Source;
use rune::{Curve, El, Key, Transition, row};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct Item(&'static str, &'static str, Icon, Option<Bulk>);

const NEXT: Item = Item("picked-next", "Play next", Icon::PlayNext, Some(Bulk::Next));
const ADD: Item = Item(
    "picked-add",
    "Add to playlist",
    Icon::PlaylistAdd,
    Some(Bulk::Add),
);
const QUEUE: Item = Item(
    "picked-queue",
    "Add to queue",
    Icon::Enqueue,
    Some(Bulk::Queue),
);
const REMOVE: Item = Item("picked-remove", "Remove", Icon::Delete, Some(Bulk::Remove));
const CLEAR: Item = Item("picked-clear", "Clear selection", Icon::Close, None);

impl Item {
    fn press(self, s: &mut State, source: &Arc<Source>) {
        if let Some(action) = self.3 {
            apply_bulk(s, source.clone(), action, false);
        } else if active(s, source).is_some() {
            clear_selection(s);
        }
    }

    fn view(self, s: &State, source: Arc<Source>, narrow: bool) -> El {
        let Item(key, label, icon, action) = self;
        let label = s.tr(label);
        let t = &s.theme;
        let target = if action.is_none() {
            ui::icon_button(t, key, &label, icon, false)
        } else if narrow {
            ui::hit(t, key, &label)
                .size(40., 40.)
                .radius(20.)
                .center()
                .help(t.tooltip(&label))
                .child(icon.element(18., t.dim))
        } else {
            ui::hit(t, key, &label)
                .h(32.)
                .radius(16.)
                .pl(10.)
                .pr(12.)
                .gap(6.)
                .child(icon.element(16., t.dim))
                .child(ui::line(&label, 12., 600., t.text))
        };
        target.on_press(move |s: &mut State| self.press(s, &source))
    }
}

pub(crate) fn selection_bar(s: &State, width: f32, bottom: f32) -> Option<El> {
    let selection = &s.playlists.selection;
    let n = selection.indices.len();
    if !super::selection_visible(s) {
        return None;
    }
    let source = browse::playlist_source(s)?;
    let list = browse::playlist(s)?;
    let editable = list.editable && s.signed_in;
    let items: &'static [Item] = match (editable, s.following()) {
        (true, false) => &[NEXT, ADD, REMOVE, CLEAR],
        (true, true) => &[ADD, REMOVE, CLEAR],
        (false, false) => &[NEXT, QUEUE, ADD, CLEAR],
        (false, true) => &[ADD, CLEAR],
    };
    let t = &s.theme;
    let count = featherplay_core::trn!("{n} selected" | "{n} selected" % n);
    let mut bar = row()
        .key("playlist-selection")
        .h(48.)
        .center_y()
        .pl(20.)
        .pr(8.)
        .gap(2.)
        .role("toolbar")
        .label(s.tr("Selected songs"))
        .hit()
        .radius(24.)
        .fill(t.raised)
        .border(1., t.border)
        .child(ui::line(&count, 14., 600., t.text).mr(10.));
    for &item in items {
        bar = bar.child(item.view(s, source.clone(), width < 640.));
    }
    let bar = crate::frosted::Surface::Toast.apply(s, bar).on_key_preview(
        move |s: &mut State, event, tx| {
            if !event.mods.is_empty() {
                return false;
            }
            let Some(i) = items.iter().position(|a| tx.focused() == Some(a.0)) else {
                return false;
            };
            match &event.key {
                Key::Left => tx.focus(items[(i + items.len() - 1) % items.len()].0, true),
                Key::Right => tx.focus(items[(i + 1) % items.len()].0, true),
                Key::Text(k) if k == " " => {
                    if !tx.key_repeat() {
                        items[i].press(s, &source);
                    }
                }
                _ => return false,
            }
            true
        },
    );
    let container = row()
        .key("selection-holder")
        .absolute(0., bottom - 64.)
        .size(width, 48.)
        .center()
        .child(bar);
    Some(if s.wheel.reduced.get() {
        container.transition(Transition::none())
    } else {
        container
            .transition(Transition::opacity().combined(Transition::offset(0., 8.)))
            .transition_motion(Curve::tween(0.22, motion::EASE_OUT), motion::FAST)
            .enter_in_instant()
    })
}
