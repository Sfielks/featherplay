//! The song's light on the bar, painted once for each cover.

use std::cell::RefCell;
use std::sync::Arc;

use rune::{Curve, El, Pixels, el};

use crate::ui::light::{Band, cast};
use crate::ui::{motion, parts::cover};
use crate::{State, art};

#[derive(Default)]
pub(super) struct Light(RefCell<Option<Lit>>);

struct Lit {
    /// What it was painted for.
    sleeve: Arc<str>,
    band: Band,
    pixels: Pixels,
}

/// It covers the whole card. There is none in high contrast, nor without a
/// cover.
pub(super) fn view(s: &State, size: (f32, f32), corner: f32) -> El {
    // It always has its place, so that a cover which arrives while a button is
    // held does not move that button in the tree.
    let base = el()
        .key("bar-light")
        .absolute(0., 0.)
        .size(size.0, size.1)
        .inert()
        .a11y_hidden();
    let mut lit = s.controls.light.0.borrow_mut();
    let wanted = s.look.light.band.zip(art::sleeve(s));
    let Some((band, sleeve)) = wanted else {
        *lit = None;
        return base;
    };
    let same = |lit: &Lit| lit.sleeve == sleeve && lit.band == band;
    if !lit.as_ref().is_some_and(same) {
        *lit = art::playing_cells(s, true).map(|cells| Lit {
            pixels: cover::bar(&cast(Some(&cells), band), band.dark()),
            sleeve,
            band,
        });
    }
    base.children(lit.as_ref().map(|lit| {
        let light = cover::lay(&lit.pixels, size, (0., 0.))
            .radius(corner)
            .key(&*lit.sleeve);
        motion::crossfade(light.absolute(0., 0.), Curve::linear(0.5))
    }))
}
