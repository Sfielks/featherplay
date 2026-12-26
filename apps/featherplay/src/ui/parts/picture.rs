//! A picture of what comes or goes. A box uncovers it and covers it again, and
//! nobody can press it. What it is of lies unseen in its place meanwhile, so
//! that whoever is faster than the movement finds every entry there. The
//! picture follows that one: how far its lists are scrolled, and which entry
//! the pointer is on.

use std::cell::RefCell;

use rune::{BoolHandler, El, Live, Transition, Tx};

use crate::State;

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
pub(crate) fn plain(el: &mut El, name: &str) {
    el.handlers = Default::default();
    if let Some(key) = el.key_ref().map(|key| format!("{key}-{name}")) {
        el.set_key(key);
    }
    let held = std::mem::replace(el, rune::el());
    *el = held.instant_changes().transition(Transition::none());
    for child in &mut el.children {
        plain(child, name);
    }
}

/// What the pointer is on is lit in the copy of it too. Rune lights nothing that
/// takes no presses, so the one that is there says it.
pub(crate) fn light(real: &mut El, copy: &mut El) {
    let (rest, over) = (real.vis.fill, real.vis.hover());
    let instead = real.vis.cold.get().and_then(|cold| cold.hover_fill);
    let lit = instead.or_else(|| {
        (over.a > 0.).then(|| match rest.a > 0. {
            true => rest.mix(over.alpha(1.), over.a),
            false => over,
        })
    });
    if let Some(lit) = lit {
        let tone = Live::new(rest);
        let held = std::mem::replace(copy, rune::el());
        *copy = held.live_fill(&tone);
        let held = std::mem::replace(real, rune::el());
        *real = held.chain_on_hover_change_handler(BoolHandler::new(
            move |_: &mut State, on, tx: &mut Tx| {
                tone.set(if on { lit } else { rest });
                tx.live_only();
            },
        ));
    }
    for (real, copy) in real.children.iter_mut().zip(&mut copy.children) {
        light(real, copy);
    }
}

/// A picture of it that follows it.
pub(crate) fn of(real: &mut El, lists: &Lists) -> El {
    let mut copy = real.clone();
    light(real, &mut copy);
    plain(&mut copy, "comes");
    lists.follow(&mut copy);
    copy.inert().a11y_hidden()
}
