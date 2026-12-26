//! What stands on a page that has nothing to show: a sleeve, what happened or
//! what is missing, and the one thing to do about it.

use rune::LiveRegion;

use super::*;
use crate::ui::tokens::{lifted, radius};

const SIDE: f32 = 100.;
const SMALL: f32 = 80.;
/// Beside a line or two, where the rest of the page stands.
pub(crate) const PART: f32 = 52.;

/// The sleeve that stands for the page.
#[derive(Clone, Copy)]
pub(crate) enum Sleeve {
    /// Something should be here, and did not come.
    Full(Glyph),
    /// Nothing is here yet.
    Empty(Glyph),
}

fn sleeve(look: &Look, sleeve: Sleeve, side: f32) -> El {
    // A small one stands near the shortcuts, and has their corners.
    let (sign, corner) = if side < SMALL {
        (20., radius::BAR_COVER)
    } else {
        (30., radius::cover(side))
    };
    let (Sleeve::Empty(glyph) | Sleeve::Full(glyph)) = sleeve;
    let jacket = el()
        .size(side, side)
        .radius(corner)
        .fill(look.no_cover)
        .border(1., look.edge.unwrap_or(look.hair))
        .center()
        .child(glyph.el(sign, look.ink2));
    lifted(look, jacket).a11y_hidden().inert()
}

/// `narrow` puts the words under the sleeve. There is none under a head that
/// has a cover of its own.
pub(crate) fn quiet(
    look: &Look,
    of: Option<Sleeve>,
    title: &str,
    line: Option<&str>,
    act: Option<El>,
    narrow: bool,
) -> El {
    let words = col()
        .min_w(0.)
        .items_start()
        .child(
            words(title, Type::Empty, look.ink)
                .role("heading")
                .label(title),
        )
        .children(line.map(|line| super::words(line, Type::Text, look.ink2).max_w(400.).pt(4.)))
        .children(act.map(|act| row().pt(16.).child(act)));
    let Some(of) = of else {
        return words.w_full().pt(14.);
    };
    if narrow {
        return col()
            .w_full()
            .pt(14.)
            .gap(18.)
            .items_start()
            .child(sleeve(look, of, SMALL))
            .child(words.w_full());
    }
    row()
        .w_full()
        .pt(22.)
        .pb(6.)
        .gap(26.)
        .center_y()
        .child(sleeve(look, of, SIDE))
        .child(words.grow(1.))
}

/// The same where only a part of the page did not come, and the rest stands. `narrow`
/// puts the button under the words.
pub(crate) fn part(
    look: &Look,
    glyph: Glyph,
    title: &str,
    line: Option<&str>,
    act: El,
    narrow: bool,
) -> El {
    let told = col()
        .min_w(0.)
        .shrink()
        .gap(2.)
        .child(words(title, Type::RowTitle, look.ink).live_region(LiveRegion::Off))
        .children(line.map(|line| super::words(line, Type::SecondLine, look.ink2)));
    let mut base = row()
        .gap(18.)
        .role("status")
        .live_region(LiveRegion::Polite)
        .label(title)
        .child(sleeve(look, Sleeve::Full(glyph), PART));
    if let Some(line) = line {
        base = base.description(line);
    }
    if narrow {
        base.items_start()
            .child(told.child(row().pt(10.).child(act)))
    } else {
        base.center_y().child(told).child(act.ml(10.))
    }
}
