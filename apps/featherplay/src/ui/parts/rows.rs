//! What is on a menu while the ground under it grows or shrinks. It lies in its last place all
//! the way, and as it comes it is what is there afterwards. So whoever is faster than the
//! movement finds each row where it will be, and the row shows the focus, the pointer and a
//! press as ever. A row can be seen as far as the ground lies under it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::{El, Live, el};

use super::opening::{LEAST, over};

/// The shares of a row's width and of its height that lie on the ground while the row comes.
/// None of it stands outside.
const WIDE: [f32; 2] = [0.94, 1.];
const HIGH: [f32; 2] = [0.7, 1.];

struct Row {
    /// Where it was drawn last, in the window.
    at: Live<[f32; 4]>,
    seen: Live<f32>,
    /// Its opacity once the menu is there.
    own: f32,
    /// The list it is in.
    list: Option<usize>,
}

#[derive(Default)]
struct All {
    rows: RefCell<Vec<Row>>,
    /// How far what is in each list lies from its top.
    lists: RefCell<Vec<Live<[f32; 2]>>>,
    /// The ground as it is and as it will be, and how far what is on it has come.
    way: Cell<([f32; 4], [f32; 4], f32)>,
    /// It was on its way out.
    left: Cell<bool>,
}

/// The rows of one menu and its lists, in the order they are written.
#[derive(Clone, Default)]
pub(crate) struct Rows(Rc<All>);

impl Rows {
    /// Let each of them follow the ground. What is not `open` any more is only its last
    /// picture, with its lists where they were, and one that is opened again goes on there.
    pub(crate) fn show(&self, on: &mut El, open: bool) {
        let back = self.0.left.replace(!open) && open;
        let mut n = [0; 2];
        self.walk(on, (None, false), (open, back), &mut n);
        self.0.rows.borrow_mut().truncate(n[0]);
        self.draw();
    }

    /// `at` says which list this is in, and whether in a row.
    fn walk(&self, on: &mut El, at: (Option<usize>, bool), how: (bool, bool), n: &mut [usize; 2]) {
        let (mut list, in_row) = at;
        if on.cold.get().is_some_and(|cold| cold.scroll.is_some()) {
            list = Some(n[1]);
            self.list(on, n[1], how);
            n[1] += 1;
        }
        for child in &mut on.children {
            // What only puts others below each other is no row.
            let holds = !child.children.is_empty()
                && child.style.flex_direction().is_column()
                && child.vis.fill.a == 0.
                && child.handlers.on_press.is_none();
            if !in_row && !holds {
                self.row(child, n[0], list);
                n[0] += 1;
            }
            self.walk(child, (list, in_row || !holds), how, n);
        }
    }

    fn row(&self, row: &mut El, i: usize, list: Option<usize>) {
        let mut all = self.0.rows.borrow_mut();
        if all.len() == i {
            all.push(Row {
                at: Live::new([0.; 4]),
                seen: Live::new(LEAST),
                own: 1.,
                list,
            });
        }
        let held = &mut all[i];
        (held.own, held.list) = (row.vis.opacity, list);
        // Somebody may ask for its place already.
        if let Some(at) = &row.handlers.drawn_rect {
            held.at = at.clone();
        }
        let one = std::mem::replace(row, el());
        *row = one.drawn_rect_into(&held.at).live_opacity(&held.seen);
    }

    fn list(&self, list: &mut El, i: usize, (open, back): (bool, bool)) {
        let mut all = self.0.lists.borrow_mut();
        if all.len() == i {
            all.push(Live::new([0.; 2]));
        }
        if !open {
            // The picture starts at its top.
            for child in &mut list.children {
                let held = std::mem::replace(child, el());
                *child = held.live_offset(&all[i]);
            }
            return;
        }
        let rows = self.clone();
        let mut held = std::mem::replace(list, el());
        if let Some(key) = held.key_ref().filter(|_| back).map(str::to_owned) {
            let to = -all[i].get()[1];
            let there = el().absolute(0., 0.).size(0., 0.);
            held = held.child(there.on_mount_any(move |tx| {
                tx.scroll_to_instant(&*key, 0., to);
                tx.live_only();
            }));
        }
        *list = held.chain_scroll_offset(move |pos| rows.scrolled(i, -pos.offset[1]));
    }

    /// The rows of this list lie there in this frame already.
    fn scrolled(&self, list: usize, to: f32) {
        let at = self.0.lists.borrow()[list].clone();
        let was = at.get()[1];
        at.set([0., to]);
        for row in &*self.0.rows.borrow() {
            if row.list == Some(list) {
                let [x, y, w, h] = row.at.get();
                row.at.set([x, y + to - was, w, h]);
            }
        }
        self.draw();
    }

    /// The ground is `now` and will be `full`, both in the window.
    pub(crate) fn reach(&self, now: [f32; 4], full: [f32; 4], ink: f32) {
        self.0.way.set((now, full, ink));
        self.draw();
    }

    fn draw(&self) {
        let (now, full, ink) = self.0.way.get();
        for row in &*self.0.rows.borrow() {
            let at = row.at.get();
            // What the menu will not show can not be seen on its way either.
            let share = |i: usize| covered(now, at, i) / covered(full, at, i).max(f32::EPSILON);
            let come = if now == full {
                1.
            } else {
                over(share(0), WIDE) * over(share(1), HIGH)
            };
            row.seen.set((come * ink * row.own).max(LEAST));
        }
    }
}

/// How much of a row lies on the ground, from side to side or from its top to its foot.
fn covered(on: [f32; 4], at: [f32; 4], i: usize) -> f32 {
    let end = (on[i] + on[i + 2]).min(at[i] + at[i + 2]);
    (end - on[i].max(at[i])).max(0.)
}

#[cfg(all(test, feature = "probe"))]
mod tests;
