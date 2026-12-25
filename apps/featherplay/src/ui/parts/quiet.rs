//! What stands on a page that has nothing to show: a sleeve, what happened or
//! what is missing, and the one thing to do about it.

use rune::LiveRegion;

use super::*;
use crate::ui::tokens::{lifted, radius};

const SIDE: f32 = 132.;
const SMALL: f32 = 96.;
/// Beside a line or two, where the rest of the page stands.
const PART: f32 = 52.;
/// How far the record looks out of its sleeve.
const OUT: f32 = 26.;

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
    let (out, sign, corner) = if side < SMALL {
        (12., 20., radius::BAR_COVER)
    } else {
        (OUT, 30., radius::cover(side))
    };
    let jacket = el()
        .absolute(0., 0.)
        .size(side, side)
        .radius(corner)
        .center();
    let base = el().size(side + out - 8., side).a11y_hidden().inert();
    match sleeve {
        Sleeve::Empty(glyph) => base.child(
            jacket
                .border(1.5, look.edge.unwrap_or(look.ink3))
                .border_dash(6., 5.)
                .child(glyph.el(sign, look.ink2)),
        ),
        Sleeve::Full(glyph) => {
            let round = side - 10.;
            let disc = el()
                .absolute(5. + out, 5.)
                .size(round, round)
                .radius(round * 0.5)
                .fill(Color::srgb(0x19191b))
                .border(1., Color::WHITE.alpha(0.24));
            let jacket = jacket
                .fill(look.no_cover)
                .border(1., look.edge.unwrap_or(look.hair))
                .child(glyph.el(sign, look.ink2));
            base.child(disc).child(lifted(look, jacket))
        }
    }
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
        .gap(44.)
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
        .child(words(title, Type::RowTitle, look.ink))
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
