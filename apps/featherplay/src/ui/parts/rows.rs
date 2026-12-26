//! What is on a menu while the box under it grows. It lies in its last place from the start,
//! and it is what is there afterwards. So whoever is faster than the movement finds each row
//! where it will be, and the row shows the focus, the pointer and a press as ever. A row can
//! be seen as far as the box has come over it.

use std::cell::{Cell, RefCell};

use rune::{El, Live, el};

use super::opening::{LEAST, over};

/// The shares of a row's width and of its height that the box covers while the row comes.
/// None of it stands outside.
const WIDE: [f32; 2] = [0.94, 1.];
const HIGH: [f32; 2] = [0.7, 1.];

struct Row {
    /// Where it was drawn last, in the window.
    at: Live<[f32; 4]>,
    seen: Live<f32>,
    /// Its opacity once the menu is there.
    own: f32,
}

/// The rows of one menu, in the order they are written.
#[derive(Default)]
pub(crate) struct Rows {
    all: RefCell<Vec<Row>>,
    /// The box as it is and as it will be, and how far what is on it has come.
    way: Cell<([f32; 4], [f32; 4], f32)>,
}

impl Rows {
    /// Let each of them follow the box. Once the menu is there none of them has to.
    pub(crate) fn show(&self, on: &mut El) {
        let mut all = self.all.borrow_mut();
        let mut n = 0;
        each(on, &mut |row| {
            if all.len() == n {
                all.push(Row {
                    at: Live::new([0.; 4]),
                    seen: Live::new(LEAST),
                    own: 1.,
                });
            }
            let held = &mut all[n];
            n += 1;
            held.own = row.vis.opacity;
            // Somebody may ask for its place already.
            if let Some(at) = &row.handlers.drawn_rect {
                held.at = at.clone();
            }
            let one = std::mem::replace(row, el());
            *row = one.drawn_rect_into(&held.at).live_opacity(&held.seen);
        });
        all.truncate(n);
        drop(all);
        self.draw();
    }

    /// The box is `now` and will be `full`, both in the window.
    pub(crate) fn reach(&self, now: [f32; 4], full: [f32; 4], ink: f32) {
        self.way.set((now, full, ink));
        self.draw();
    }

    fn draw(&self) {
        let (now, full, ink) = self.way.get();
        for row in &*self.all.borrow() {
            let at = row.at.get();
            let come = if now == full {
                1.
            } else if at[2] <= 0. || at[3] <= 0. {
                0.
            } else {
                // What a list cuts off no box will ever cover.
                let share = |i: usize| {
                    let whole = covered(full, at, i);
                    (whole > 0.).then(|| covered(now, at, i) / whole)
                };
                share(0).map_or(1., |k| over(k, WIDE)) * share(1).map_or(1., |k| over(k, HIGH))
            };
            row.seen.set((come * ink * row.own).max(LEAST));
        }
    }
}

/// How much of a row lies on the box, from side to side or from its top to its foot.
fn covered(on: [f32; 4], at: [f32; 4], i: usize) -> f32 {
    let end = (on[i] + on[i + 2]).min(at[i] + at[i + 2]);
    (end - on[i].max(at[i])).max(0.)
}

/// All that stands on it by itself. What only puts others below each other is none of them.
fn each(on: &mut El, visit: &mut impl FnMut(&mut El)) {
    for child in &mut on.children {
        let holds = !child.children.is_empty()
            && child.style.flex_direction().is_column()
            && child.vis.fill.a == 0.
            && child.handlers.on_press.is_none();
        if holds {
            each(child, visit);
        } else {
            visit(child);
        }
    }
}
