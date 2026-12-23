//! Cards picked on the shelf, and what is done with all of them at once.
use std::collections::HashSet;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::playlist_tools::clicked;
use featherplay_core::trn;
use featherplay_ytm::HomeItem;
use rune::{El, Key, KeyEvent, LiveRegion, Mods, Tx, WakeKey, el, row};

use super::super::data::card_id;
use super::coming::Ink;
use super::library::{self, Measure};
use super::{Action, Page, Pick, State};
use crate::carry::Carry;
use crate::menus::{self, Many};
use crate::ui::motion::speed;
use crate::ui::parts::list::tool;
use crate::ui::parts::{Glyph, Say, button, say, slots};
use crate::ui::tokens::{Type, radius};

const OPENS: WakeKey = WakeKey::new(u64::from_be_bytes(*b"pickShut"));

/// A card's group, and its place among those shown of it.
pub(super) type At = (usize, usize);

#[derive(Default)]
pub(in crate::browse) struct Picks {
    ids: HashSet<String>,
    /// The card where a range begins.
    from: Option<String>,
    ink: Ink,
    /// Until when the tools that come back under the pointer take no press.
    /// The second click of two would be on them.
    shut: Option<f64>,
    /// The list, its order and what All shows of a kind, when it was last
    /// looked at whether everything that is picked still stands there.
    seen: (u64, u64, usize),
    /// The field to find in stands in the place of the tools.
    pub(super) seeking: bool,
}

impl Picks {
    pub(super) fn any(&self) -> bool {
        !self.ids.is_empty()
    }

    /// Whether a card shows its mark, and whether that is on.
    pub(super) fn mark(&self, item: &HomeItem) -> Option<bool> {
        self.shown().then(|| self.ids.contains(card_id(item)))
    }

    pub(super) fn shown(&self) -> bool {
        self.any() || self.ink.value() > 0.
    }

    pub(super) fn shut(&self) -> bool {
        self.shut.is_some()
    }

    pub(super) fn ink(&self, el: El) -> El {
        if self.any() {
            self.ink.on(el)
        } else {
            self.ink.out(el)
        }
    }

    /// The focus has come from this card, where the next range begins.
    pub(super) fn focused(&mut self, last: Option<String>) {
        if !self.any() {
            self.from = last;
        }
    }
}

fn say_count(s: &State, tx: &mut Tx) {
    let n = s.browse.shelf.picks.ids.len();
    let said = if n == 0 {
        s.tr("Nothing selected")
    } else {
        trn!("{n} selected" | "{n} selected" % n)
    };
    tx.announce(said, LiveRegion::Polite);
}

/// The same rule as in Up next and in a playlist: `range` is Shift, and
/// `toggle` is Ctrl or Space.
pub(super) fn choose(s: &mut State, id: &str, toggle: bool, range: bool, tx: &mut Tx) {
    let all: Vec<_> = library::cards(s)
        .iter()
        .map(|(_, item)| card_id(item).to_owned())
        .collect();
    let place = |id: &str| all.iter().position(|x| x == id);
    let Some(at) = place(id) else { return };
    let picks = &mut s.browse.shelf.picks;
    let before: Vec<_> = all.iter().map(|id| picks.ids.contains(id)).collect();
    let from = picks.from.as_deref().and_then(place);
    let (now, from) = clicked(&before, from, at, toggle, range);
    picks.from = from.map(|i| all[i].clone());
    let on = all.into_iter().zip(now).filter(|(_, on)| *on);
    picks.ids = on.map(|(id, _)| id).collect();
    say_count(s, tx);
}

/// A press on a card opens it, or picks it once others are picked.
pub(super) fn press(s: &mut State, id: &str, pick: Pick, tx: &mut Tx) {
    let Mods {
        shift, cmd, ctrl, ..
    } = tx.mods();
    if shift || cmd || ctrl {
        choose(s, id, cmd || ctrl, shift, tx);
    } else if s.browse.shelf.picks.any() {
        choose(s, id, true, false, tx);
    } else {
        pick.activate(s, Action::Play);
    }
}

/// The tools go back to those of the page, and the focus from them to a card.
fn clear(s: &mut State, tx: &mut Tx) {
    let lost = tx.focused().is_some_and(|key| key.starts_with("picked-"));
    if lost && tx.focus_visible() {
        let near = library::here(s).or_else(|| {
            let picks = &s.browse.shelf.picks;
            let first = |(_, item): &(At, &HomeItem)| picks.ids.contains(card_id(item));
            library::cards(s).into_iter().find(first).map(|(at, _)| at)
        });
        if let Some(at) = near {
            library::show(s, at, tx);
        }
    }
    let picks = &mut s.browse.shelf.picks;
    picks.ids.clear();
    picks.seeking = false;
    if tx.press_clicks() > 0 {
        picks.shut = Some(tx.clock() + tx.double_click_interval());
    }
}

/// Ctrl A picks what stands on the shelf, and Escape lets go of it.
pub(crate) fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.library() != Page::Library || !s.library_live() || s.browse.tab.songs() {
        return false;
    }
    if event.key == Key::Escape && event.mods.is_empty() {
        // A word that is being typed goes first.
        if s.browse.shelf.letters.forget() {
            return true;
        }
        if s.browse.shelf.picks.any() {
            clear(s, tx);
            say_count(s, tx);
            return true;
        }
    }
    if event.is_command('a') && !event.mods.shift && !event.mods.alt {
        let ids = library::cards(s)
            .iter()
            .map(|(_, item)| card_id(item).to_owned())
            .collect();
        s.browse.shelf.picks.ids = ids;
        say_count(s, tx);
        return true;
    }
    false
}

/// The picked cards in the order of the shelf.
fn picked(s: &State) -> Vec<HomeItem> {
    let picks = &s.browse.shelf.picks;
    let all = library::cards(s).into_iter().map(|(_, item)| item);
    all.filter(|item| picks.ids.contains(card_id(item)))
        .cloned()
        .collect()
}

fn one(s: &State, id: &str) -> Option<HomeItem> {
    let mut all = library::cards(s).into_iter().map(|(_, item)| item);
    all.find(|item| card_id(item) == id).cloned()
}

fn source(s: &State) -> Option<Arc<Source>> {
    s.browse
        .source
        .clone()
        .filter(|src| s.transport.catalog.accepts_write(src))
}

fn act(s: &mut State, what: Many, tx: &mut Tx) {
    let (items, source) = (picked(s), source(s));
    clear(s, tx);
    if let Some(source) = source {
        menus::many(s, source, items, what);
    }
}

/// The songs of one card, or of all that are picked, to the end of Up next.
pub(super) fn enqueue(s: &mut State, id: &str, tx: &mut Tx) {
    if s.browse.shelf.picks.any() {
        act(s, Many::Enqueue, tx);
    } else if let (Some(item), Some(source)) = (one(s, id), source(s)) {
        menus::many(s, source, vec![item], Many::Enqueue);
    }
}

/// A button's word with what stands beside it.
fn worded(name: &str) -> f32 {
    slots::wide(name, Type::Button.style(), 14.) + 18. + 8.
}

/// How many of the buttons have room for their words: all of them, only the
/// first, or none.
fn words(room: f32, names: &[String]) -> usize {
    let wide = |words: usize| {
        let words = names.iter().take(words).map(|name| worded(name));
        let glyphs = names.len() - words.len();
        let gaps = 8. * names.len().saturating_sub(1) as f32;
        words.sum::<f32>() + 36. * glyphs as f32 + gaps
    };
    let mut fits = [names.len(), 1].into_iter();
    fits.find(|&n| wide(n) <= room).unwrap_or(0)
}

/// What can be done with the picked cards, in the place of the tools.
pub(super) fn tools(s: &State, m: &Measure) -> El {
    let look = &s.look;
    let picks = &s.browse.shelf.picks;
    let n = picks.ids.len();
    let clear_name = s.tr("Clear selection");
    let count = trn!("{n} selected" | "{n} selected" % n);
    let left = row()
        .ml(-10.)
        .gap(6.)
        .center_y()
        .child(
            tool(
                look,
                Say::new("picked-clear", &clear_name).hint("Esc"),
                Glyph::Close,
                None,
                false,
            )
            .on_press(|s: &mut State, tx: &mut Tx| clear(s, tx)),
        )
        .child(say(&count, Type::RowTitle, look.ink));
    let mut acts = Vec::new();
    if !s.following() {
        acts.extend([
            ("picked-play", "Play", Glyph::Play, Many::Play),
            ("picked-next", "Play next", Glyph::PlayNext, Many::Next),
            ("picked-queue", "Add to queue", Glyph::Queue, Many::Enqueue),
        ]);
    }
    if s.signed_in {
        acts.push(("picked-add", "Add to playlist", Glyph::Plus, Many::Add));
    }
    let names: Vec<_> = acts.iter().map(|act| s.tr(act.1)).collect();
    let taken = 32. + slots::wide(&count, Type::RowTitle.style(), 0.) + 16.;
    let words = words(m.grid - taken, &names);
    let mut right = row().gap(8.).center_y();
    for (i, (&(key, _, glyph, what), name)) in acts.iter().zip(&names).enumerate() {
        let say = Say::new(key, name);
        let button = if i < words {
            button::pill(look, say, what == Many::Play, Some(glyph))
        } else {
            tool(look, say, glyph, None, false)
        };
        right = right.child(button.on_press(move |s: &mut State, tx: &mut Tx| act(s, what, tx)));
    }
    let bar = row()
        .key("library-picked")
        .w_full()
        .center_y()
        .role("toolbar")
        .label(s.tr("Selected"))
        .child(left)
        .child(el().grow(1.))
        .child(right);
    picks.ink(bar)
}

/// What a drag of this card takes along: all that are picked, if it is one.
pub(super) fn carry(s: &State, id: &str) -> Option<Carry> {
    let items = if s.browse.shelf.picks.ids.contains(id) {
        picked(s)
    } else {
        vec![one(s, id)?]
    };
    let source = source(s)?;
    Some(Carry {
        items,
        source,
        row: None,
    })
}

/// What follows the pointer: the first cover, and what is carried.
pub(super) fn carried(s: &State, id: &str) -> El {
    let look = &s.look;
    let Some(carry) = carry(s, id) else {
        return el();
    };
    let Some(first) = carry.items.first() else {
        return el();
    };
    let n = carry.items.len();
    let name = if n == 1 {
        featherplay_core::text::plain(super::data::card_name(first)).into_owned()
    } else {
        trn!("{n} selected" | "{n} selected" % n)
    };
    let frame = library::frame(first);
    let word = say(&name, Type::RowTitle, look.ink).shrink();
    let base = row()
        .h(56.)
        .max_w(260.)
        .pl(8.)
        .pr(16.)
        .gap(12.)
        .center_y()
        .radius(radius::ROW)
        .child(library::art(s, first, 40., frame))
        .child(word);
    crate::frosted::Surface::Popover.apply(s, base)
}

/// What the shelf no longer shows cannot stay picked.
fn hidden(s: &mut State, tx: &mut Tx) -> bool {
    if !s.browse.shelf.picks.any() {
        return false;
    }
    let b = &s.browse;
    let part = if b.content.all {
        Measure::of(s).part()
    } else {
        0
    };
    let seen = (b.generation, b.order.revision, part);
    if std::mem::replace(&mut s.browse.shelf.picks.seen, seen) == seen {
        return false;
    }
    let here: HashSet<_> = library::cards(s)
        .iter()
        .map(|(_, item)| card_id(item).to_owned())
        .collect();
    let picks = &mut s.browse.shelf.picks;
    let n = picks.ids.len();
    picks.ids.retain(|id| here.contains(id));
    let fewer = n != picks.ids.len();
    if fewer {
        say_count(s, tx);
    }
    fewer
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let still = s.hidden || s.library() != Page::Library;
    let reduced = s.wheel.reduced.get();
    if s.browse.shelf.glide.step((&*tx).into(), still, reduced).0 {
        tx.wake_after(std::time::Duration::ZERO);
    }
    let mut dirty = hidden(s, tx);
    let picks = &mut s.browse.shelf.picks;
    if let Some(until) = picks.shut {
        if tx.clock() >= until {
            picks.shut = None;
            dirty = true;
        } else {
            tx.wake_at_key(OPENS, until);
        }
    }
    let (on, was) = (picks.any(), picks.shown());
    if on == (picks.ink.value() == 1.) && !picks.ink.moving() {
        return dirty;
    }
    if still {
        picks.ink.jump(on);
    } else {
        let omega = if on { speed::MARK } else { speed::TOUCH };
        if picks.ink.go(on, omega, (&*tx).into()) {
            tx.wake_after(std::time::Duration::ZERO);
        }
    }
    // The marks are there until they can no longer be seen.
    dirty || was != picks.shown()
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use crate::browse::{perf_ready, tests::wait_for};
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

    fn names(cards: Vec<(At, &HomeItem)>) -> Vec<String> {
        cards.iter().map(|(_, x)| card_id(x).to_owned()).collect()
    }

    #[test]
    fn a_range_grows_and_shrinks_and_ends_with_what_is_done() {
        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("library", true).unwrap();
        let mut rt = crate::shell::app(s).headless_runtime((1280., 900.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt.click("library-albums");
        wait_for(&mut rt, "albums", |rt| perf_ready(&rt.state) == Ok(true));
        rt.frame(0.25);
        let all = names(library::cards(&rt.state));
        assert!(all.len() > 3, "{all:?}");
        let press = |rt: &mut Runtime<State>, key: Key, mods: Mods| {
            let event = KeyEvent { key, mods };
            rt.key(event.clone());
            rt.key_up(event);
            rt.frame(0.1);
            names(picked(&rt.state).iter().map(|x| ((0, 0), x)).collect())
        };
        rt.update(|_, tx| tx.focus(format!("card-{}", all[0]), true));
        rt.frame(0.1);
        for (key, to) in [
            (Key::Right, 2),
            (Key::Right, 3),
            (Key::Right, 4),
            (Key::Left, 3),
        ] {
            assert_eq!(press(&mut rt, key, Mods::SHIFT), all[..to]);
        }
        let space = press(&mut rt, Key::Text(" ".into()), Mods::default());
        assert_eq!(space, all[..2], "Space lets go of the card it is on");

        // Nothing is gone through again while the list stays as it is.
        let walks = library::WALKS.get();
        for _ in 0..10 {
            rt.frame(1. / 60.);
        }
        assert_eq!(library::WALKS.get(), walks);

        // Up and Ctrl F find something to go to, and what the find hides is no
        // longer picked.
        let focus = |rt: &Runtime<State>| {
            let mut all = rt.elements().into_iter();
            all.find(|e| e.focused).and_then(|e| e.key)
        };
        press(&mut rt, Key::Up, Mods::default());
        assert_eq!(focus(&rt).as_deref(), Some("picked-clear"));
        press(
            &mut rt,
            Key::Command('f'),
            Mods {
                cmd: true,
                ctrl: true,
                ..Mods::default()
            },
        );
        assert_eq!(focus(&rt).as_deref(), Some("browse-find"));
        assert_eq!(
            names(picked(&rt.state).iter().map(|x| ((0, 0), x)).collect()),
            all[..2]
        );
        let name = |s: &State, i: usize| {
            super::super::super::data::card_name(library::cards(s)[i].1).to_owned()
        };
        let second = name(&rt.state, 1);
        rt.update(|s, _| {
            s.browse.order.find = rune::TextEdit::new(second);
            s.browse.reorder();
        });
        rt.frame(0.1);
        rt.update(super::super::clear_filter);
        rt.frame(0.1);
        assert_eq!(
            names(picked(&rt.state).iter().map(|x| ((0, 0), x)).collect()),
            all[1..2]
        );

        // The second click of two on the last tool does not reach those of the
        // page that come back under it.
        let sent = std::cell::RefCell::new(rt.state.transport.capture_actions());
        let (x, y) = rt.find("picked-queue").unwrap();
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1. / 60.);
        }
        assert!(!rt.state.browse.shelf.picks.any());
        assert!(rt.find("browse-sort").is_some() && rt.state.browse.order.open.is_none());
        assert!(!crate::playlists::dialog_open(&rt.state));
        let queued = |_: &Runtime<State>| sent.borrow_mut().try_recv().is_ok();
        wait_for(&mut rt, "the songs", queued);
        rt.frame(0.1);
        assert!(!queued(&rt), "queued twice");
    }

    /// Every picked card goes along, and what is let go beside the pins is not
    /// pinned.
    #[test]
    fn cards_let_go_over_the_pins_are_pinned() {
        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("library", true).unwrap();
        let mut rt = crate::shell::app(s).headless_runtime((1280., 900.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt.click("library-albums");
        wait_for(&mut rt, "albums", |rt| perf_ready(&rt.state) == Ok(true));
        rt.frame(0.25);
        let all = names(library::cards(&rt.state));
        let [x, y, w, h] = rt.presented("liked-songs").unwrap().0;
        for (to, pinned) in [((640., 700.), false), ((x + w * 0.5, y + h + 24.), true)] {
            rt.update(|s, tx| {
                s.browse.shelf.picks.ids.clear();
                choose(s, &all[0], true, false, tx);
                choose(s, &all[1], true, false, tx);
            });
            rt.frame(0.1);
            let (x, y) = rt.find(&format!("card-{}", all[1])).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_move(x + 12., y);
            rt.pointer_move(to.0, to.1);
            rt.frame(1. / 60.);
            rt.pointer_up(to.0, to.1);
            rt.frame(0.1);
            let cards = library::cards(&rt.state).into_iter();
            let pins = cards.filter(|(_, x)| crate::home::card_pinned(&rt.state, x) == Some(true));
            let want = if pinned { &all[..2] } else { &all[..0] };
            assert_eq!(names(pins.collect()), want, "let go at {to:?}");
        }

        // Only the pins take one: no playlist, no button, and nothing in the
        // whole list. What left on the way is no pin either.
        let middle = |rt: &Runtime<State>, key: &str| {
            let [x, y, w, h] = rt.presented(key).unwrap().0;
            (x + w * 0.5, y + h * 0.5)
        };
        let pins = middle(&rt, "sidebar-row-3-0");
        for (to, everything, lost) in [
            (Some("sidebar-create"), true, false),
            (Some("sidebar-row-0-0"), true, false),
            (None, false, true),
        ] {
            rt.update(move |s, _| s.home.show_everything(everything));
            rt.frame(0.25);
            let to = to.map_or(pins, |key| middle(&rt, key));
            let (x, y) = rt.find(&format!("card-{}", all[2])).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_move(x + 12., y);
            rt.pointer_move(to.0, to.1);
            rt.frame(1. / 60.);
            let item = one(&rt.state, &all[2]).unwrap();
            if lost {
                rt.update(|s, _| s.browse.drop_card(&all[2]));
                rt.frame(1. / 60.);
            }
            rt.pointer_up(to.0, to.1);
            rt.frame(0.1);
            assert_eq!(crate::home::card_pinned(&rt.state, &item), Some(false));
        }
    }

    /// Keys act on the card that has the focus, also when the list was read
    /// again and it stands elsewhere.
    #[test]
    fn keys_stay_with_their_card() {
        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("library", true).unwrap();
        let mut rt = crate::shell::app(s).headless_runtime((1280., 900.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt.click("library-albums");
        wait_for(&mut rt, "albums", |rt| perf_ready(&rt.state) == Ok(true));
        rt.frame(0.25);
        let all = names(library::cards(&rt.state));
        assert!(all.len() > 4, "{all:?}");
        let press = |rt: &mut Runtime<State>, key: Key, mods: Mods| {
            let event = KeyEvent { key, mods };
            rt.key(event.clone());
            rt.key_up(event);
            for _ in 0..20 {
                rt.frame(1. / 60.);
            }
        };
        let focus = |rt: &Runtime<State>| {
            let mut all = rt.elements().into_iter();
            all.find(|e| e.focused).and_then(|e| e.key)
        };
        let card = |i: usize| Some(format!("card-{}", all[i]));
        rt.update(|_, tx| tx.focus(card(2).unwrap(), true));
        rt.frame(0.1);
        rt.update(|s, _| s.browse.drop_card(&all[0]));
        rt.frame(0.1);
        press(&mut rt, Key::Right, Mods::SHIFT);
        let on = |s: &State| names(picked(s).iter().map(|x| ((0, 0), x)).collect());
        assert_eq!(on(&rt.state), all[2..4]);
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!((on(&rt.state).len(), focus(&rt)), (0, card(3)));

        // Letting go of a word is not leaving the page, and neither Backspace
        // nor Delete takes anything off the shelf.
        for key in [
            Key::Text("/".into()),
            Key::Text("x".into()),
            Key::Escape,
            Key::Backspace,
            Key::Delete,
        ] {
            press(&mut rt, key, Mods::default());
        }
        assert_eq!(rt.state.page, Page::Library);
        assert_eq!(names(library::cards(&rt.state)), all[1..]);
    }
}
