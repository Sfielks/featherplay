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
    /// The same with the room's light in it, and where that began.
    open: Option<(u8, Pixels)>,
}

/// What it was painted for.
#[derive(PartialEq)]
struct Of {
    sleeve: Arc<str>,
    band: Band,
    ground: Color,
    /// Where the song's part ends, in percent of the bar.
    zone: u8,
}

/// Whole under the song, up to `zone`, and falling off to the right. While the
/// song is open its room begins at `room`, and the light is whole under that
/// too, so that the two are one. There is none in high contrast, nor without a
/// cover.
pub(super) fn view(s: &State, size: (f32, f32), zone: f32, room: Option<f32>) -> El {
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
        zone: percent(zone),
    };
    if lit.as_ref().is_none_or(|lit| lit.of != of) {
        *lit = paint(s, band, of.zone, None).map(|pixels| Lit {
            pixels,
            open: None,
            of,
        });
    }
    let Some(lit) = lit.as_mut() else {
        return base;
    };
    let room = room.map(percent);
    if let Some(from) = room
        && lit.open.as_ref().is_none_or(|(at, _)| *at != from)
    {
        lit.open = paint(s, band, lit.of.zone, room).map(|pixels| (from, pixels));
    }
    let layer = |pixels: &Pixels, key: &str, curve| {
        let light = cover::lay(pixels, size, (0., 0.)).key(key);
        motion::crossfade(light.absolute(0., 0.), curve)
    };
    let sleeve = &lit.of.sleeve;
    let open = lit.open.as_ref().filter(|_| room.is_some());
    base.child(layer(&lit.pixels, sleeve, Curve::linear(0.5)))
        .children(open.map(|(_, pixels)| {
            let key = format!("open-{sleeve}");
            layer(pixels, &key, Curve::linear(0.2))
        }))
}

fn percent(share: f32) -> u8 {
    (share * 100.).round() as u8
}

fn paint(s: &State, band: Band, zone: u8, room: Option<u8>) -> Option<Pixels> {
    let share = |percent: u8| f32::from(percent) / 100.;
    let light = cast(Some(&art::playing_cells(s)?), band);
    Some(cover::bar(&s.look, &light, share(zone), room.map(share)))
}
