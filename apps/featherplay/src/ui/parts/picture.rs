//! A picture of what goes. A box covers it again, and nobody can press it. Its lists
//! are where they were.

use std::cell::RefCell;

use rune::{El, Live, Transition};

/// How far what is in each list lies from its top, in the order they are
/// written.
#[derive(Default)]
pub(crate) struct Lists(RefCell<Vec<Live<[f32; 2]>>>);

impl Lists {
    /// Take note of how far these are scrolled.
    pub(crate) fn watch(&self, el: &mut El) {
        let mut n = 0;
        each(el, &mut |list| {
            let mut all = self.0.borrow_mut();
            if all.len() == n {
                all.push(Live::new([0.; 2]));
            }
            let at = all[n].clone();
            n += 1;
            let held = std::mem::replace(list, rune::el());
            *list = held.chain_scroll_offset(move |pos| _ = at.set([0., -pos.offset[1]]));
        });
    }

    /// Those of a picture start at their top, and are where the others are.
    pub(crate) fn follow(&self, el: &mut El) {
        let all = self.0.borrow();
        let mut all = all.iter();
        each(el, &mut |list| {
            let Some(at) = all.next() else { return };
            for child in &mut list.children {
                let held = std::mem::replace(child, rune::el());
                *child = held.live_offset(at);
            }
        });
    }
}

/// Everything in it that scrolls.
fn each(el: &mut El, visit: &mut impl FnMut(&mut El)) {
    if el.cold.get().is_some_and(|c| c.scroll.is_some()) {
        visit(el);
    }
    for child in &mut el.children {
        each(child, visit);
    }
}

/// Makes a picture of it, without anything that would be called, and without a
/// way of its own to come. Nobody who looks for a button finds the one in it.
pub(crate) fn plain(el: &mut El) {
    el.handlers = Default::default();
    if let Some(key) = el.key_ref().map(|key| format!("{key}-leaves")) {
        el.set_key(key);
    }
    let held = std::mem::replace(el, rune::el());
    *el = held.instant_changes().transition(Transition::none());
    for child in &mut el.children {
        plain(child);
    }
}
