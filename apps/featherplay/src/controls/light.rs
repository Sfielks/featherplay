//! The song's light on the bar, painted once for each cover.

use std::cell::RefCell;
use std::sync::Arc;

use rune::{Color, Curve, El, Pixels, el};

use crate::ui::light::{Band, cast};
use crate::ui::{motion, parts::cover};
use crate::{State, art};

#[derive(Default)]
pub(super) struct Light(RefCell<Option<Lit>>);

struct Lit {
    of: Of,
    pixels: Pixels,
}

/// What it was painted for.
#[derive(PartialEq)]
struct Of {
    sleeve: Arc<str>,
    band: Band,
    ground: Color,
    /// Where the song begins, in percent of the bar.
    from: u8,
}

/// Whole under the song, which starts at `from`, and falling off to the left.
/// There is none in high contrast, nor without a cover.
pub(super) fn view(s: &State, size: (f32, f32), from: f32) -> El {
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
    let of = Of {
        sleeve,
        band,
        ground: s.look.bar,
        from: (from * 100.).round() as u8,
    };
    if lit.as_ref().is_none_or(|lit| lit.of != of) {
        *lit = art::playing_cells(s).map(|cells| Lit {
            pixels: cover::bar(
                &s.look,
                &cast(Some(&cells), band),
                f32::from(of.from) / 100.,
            ),
            of,
        });
    }
    let Some(lit) = lit.as_ref() else {
        return base;
    };
    let light = cover::lay(&lit.pixels, size, (0., 0.))
        .key(&*lit.of.sleeve)
        .absolute(0., 0.);
    base.child(motion::crossfade(light, Curve::linear(0.5)))
}
