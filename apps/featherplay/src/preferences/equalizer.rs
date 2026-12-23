//! The equalizer: one curve with five handles.
//!
//! The handles are sliders and take the keyboard like any other. The curve goes
//! through them, and follows the one that is held from pixel to pixel.

use std::cell::Cell;

use featherplay_controller::controller::Change;
use featherplay_store::{Equalizer, Settings};
use rune::{Align, Color, El, LineCap, LiveShape, Shape, Tx, canvas_live, col, row};

use super::form::{Form, Row};
use super::playback::Level;
use super::table::Entry;
use super::{State, save};
use crate::ui::parts::slide::{Kind, Range, Shown, Slid, Slide, slide};
use crate::ui::parts::{self, Inks, Say};
use crate::ui::tokens::Type;

const HEIGHT: f32 = 160.;
/// From the middle to 12 decibels, which is as far as a handle goes.
const REACH: f32 = 62.4;
/// The numbers of the scale stand in it.
const SCALE: f32 = 30.;
const NAMES: [&str; 5] = ["60 Hz", "250 Hz", "1 kHz", "4 kHz", "12 kHz"];

#[derive(Clone, Copy)]
struct Paint {
    width: f32,
    line: Color,
    rule: Color,
    under: Color,
}

#[derive(Default)]
pub(super) struct Curve {
    bands: [Slide; 5],
    shape: LiveShape,
    paint: Cell<Option<Paint>>,
}

/// What each band does to the sound now.
fn heard(p: &Settings) -> [i8; 5] {
    p.equalizer.bands(p.equalizer_bands).unwrap_or_default()
}

fn x(width: f32, band: usize) -> f32 {
    width * (0.1 + 0.2 * band as f32)
}

/// Through the five points and never past them, and level at both ends.
fn path(width: f32, at: [f32; 5]) -> String {
    use std::fmt::Write;

    let y = |i: usize| HEIGHT * 0.5 - (at[i] * 2. - 1.) * REACH;
    let mut path = format!("M0 {:.2}H{:.2}", y(0), x(width, 0));
    for i in 1..5 {
        let (from, to) = (x(width, i - 1), x(width, i));
        let k = (to - from) * 0.45;
        let _ = write!(
            path,
            "C{:.2} {:.2} {:.2} {:.2} {to:.2} {:.2}",
            from + k,
            y(i - 1),
            to - k,
            y(i),
            y(i)
        );
    }
    path + &format!("H{width:.2}")
}

impl Curve {
    fn draw(&self) {
        let Some(p) = self.paint.get() else {
            return;
        };
        let path = path(p.width, std::array::from_fn(|i| self.bands[i].at()));
        self.shape.update(|shape: Shape| {
            let mut shape = shape.view_box(p.width, HEIGHT);
            let middle = HEIGHT * 0.5;
            for y in [middle - REACH, middle, middle + REACH] {
                shape = shape.rect([0., y - 0.5, p.width, 1.], p.rule);
            }
            for i in 0..5 {
                let x = x(p.width, i).round() - 0.5;
                shape = shape.rect([x, middle - REACH, 1., 2. * REACH], p.rule);
            }
            if p.under.a > 0. {
                shape = shape.fill_svg(&format!("{path}V{middle}H0Z"), p.under);
            }
            shape.stroke_svg(&path, 2., LineCap::Butt, p.line)
        });
    }
}

fn band<const I: usize>(f: &Form<'_>, inks: Inks, now: i8) -> El {
    let slider = &f.s.preferences.slides.curve.bands[I];
    let level = Level::Band(I);
    if !slider.held() {
        slider.set(level.at(now), &[]);
    }
    let (key, name) = (format!("pref-{}", NAMES[I]), f.tr(NAMES[I]));
    let said = format!("{} dB", signed(now));
    let range = Range {
        now: now.into(),
        end: level.most().into(),
        step: 1.,
        said: &said,
    };
    let shown = Shown {
        still: f.still,
        ..Shown::default()
    };
    slide(
        f.look,
        inks,
        Kind::Band,
        Say::new(&key, &name),
        // Its ends are as far from the rules as its knob needs.
        2. * REACH + 16.,
        range,
        slider,
        shown,
        |s: &mut State| &mut s.preferences.slides.curve.bands[I],
        |s: &mut State, slid, tx| slide_band(s, I, slid, tx),
    )
}

fn slide_band(s: &mut State, band: usize, slid: Slid, tx: &mut Tx) {
    // The numbers under it come with a new view, the curve goes along at once.
    if let Slid::To(at) = slid {
        let curve = &s.preferences.slides.curve;
        curve.bands[band].set(at, &[]);
        curve.draw();
    }
    Level::Band(band).slid(s, slid, tx);
}

fn signed(value: i8) -> String {
    match value {
        0 => "0".to_owned(),
        1.. => format!("+{value}"),
        _ => format!("−{}", value.unsigned_abs()),
    }
}

pub(super) fn equalizer(f: &Form<'_>, e: &Entry) -> Row {
    let p = &f.s.settings;
    let answers = Equalizer::ALL
        .into_iter()
        .zip(["Off", "Bass", "Treble", "Vocal", "Custom…"]);
    let mut row = f.side_by_side(e, p.equalizer, answers, preset);
    if f.reads {
        return row;
    }
    if p.equalizer == Equalizer::Custom && p.equalizer_bands != [0; 5] {
        let flat = f.word("pref-reset-eq", &f.tr("Reset"), |s: &mut State| {
            remember(s);
            save(s, Change::Equalizer(Equalizer::Off, [0; 5]));
        });
        row.controls.insert(0, flat);
    }
    if replaced(f.s).is_some() {
        let help = f.tr(/* tr */ "Bring back the curve you had before");
        let back = f
            .word("pref-eq-back", &f.tr(/* tr */ "Bring back"), bring_back)
            .label(&help)
            .help(help);
        row.controls.insert(0, back);
    }
    row.under([plot(f)])
}

/// The last curve that another one took the place of.
fn replaced(s: &State) -> Option<usize> {
    let now = s.settings.equalizer_bands;
    s.preferences.curves.iter().rposition(|curve| *curve != now)
}

fn remember(s: &mut State) {
    let now = s.settings.equalizer_bands;
    let curves = &mut s.preferences.curves;
    if now != [0; 5] && curves.last() != Some(&now) {
        curves.push(now);
    }
}

/// Before a preset becomes the listener's own curve, in the place of the one that
/// was saved.
pub(super) fn keep(s: &mut State) {
    if s.settings.equalizer != Equalizer::Custom {
        remember(s);
    }
}

/// The one that is there now comes back after all the others, so none is lost.
fn bring_back(s: &mut State) {
    let Some(at) = replaced(s) else {
        return;
    };
    let now = s.settings.equalizer_bands;
    let curve = s.preferences.curves[at];
    if save(s, Change::Equalizer(Equalizer::Custom, curve)) {
        let curves = &mut s.preferences.curves;
        curves.retain(|kept| *kept != curve && *kept != now);
        if now != [0; 5] {
            curves.insert(0, now);
        }
    }
}

pub(super) fn preset(p: &Settings, value: Equalizer) -> Change {
    let mut bands = p.equalizer_bands;
    // The first edit starts at the audible preset. Later edits keep the custom curve.
    if value == Equalizer::Custom && bands == [0; 5] {
        bands = heard(p);
    }
    Change::Equalizer(value, bands)
}

/// One band moved. The others stay as they sound, also those of a preset, and
/// all five are the listener's own from then on.
pub(super) fn moved(p: &Settings, band: usize, value: i8) -> Change {
    let mut bands = heard(p);
    bands[band] = value;
    Change::Equalizer(Equalizer::Custom, bands)
}

pub(super) fn now(p: &Settings, band: usize) -> i8 {
    heard(p)[band]
}

fn plot(f: &Form<'_>) -> El {
    let (look, p) = (f.look, &f.s.settings);
    let curve = &f.s.preferences.slides.curve;
    let off = p.equalizer == Equalizer::Off;
    let width = (f.col - SCALE).max(1.);
    let ink = if off { look.ink3 } else { look.solid };
    let inks = Inks {
        ink: if off { look.ink3 } else { look.ink },
        ..Inks::plain(look)
    };
    let values: [i8; 5] = std::array::from_fn(|i| {
        let slider = &curve.bands[i];
        if slider.held() {
            Level::Band(i).value(slider.at())
        } else {
            now(p, i)
        }
    });
    let handles = [
        band::<0>(f, inks, values[0]),
        band::<1>(f, inks, values[1]),
        band::<2>(f, inks, values[2]),
        band::<3>(f, inks, values[3]),
        band::<4>(f, inks, values[4]),
    ];
    curve.paint.set(Some(Paint {
        width,
        line: ink,
        rule: look.hair,
        under: ink.alpha(if off { 0. } else { 0.1 }),
    }));
    curve.draw();
    let top = (HEIGHT - 2. * REACH - 16.) * 0.5;
    let scale = [12, 0, -12].map(|value: i8| {
        let y = HEIGHT * 0.5 - f32::from(value) / 12. * REACH;
        parts::say(&signed(value), Type::Time, look.ink2)
            .absolute(0., y - 8.)
            .w(SCALE - 6.)
            .align(Align::End)
            .a11y_hidden()
    });
    let feet = values.iter().enumerate().map(|(i, value)| {
        col()
            .absolute(SCALE + x(width, i) - 30., HEIGHT)
            .w(60.)
            .items_center()
            .a11y_hidden()
            .child(parts::say(&signed(*value), Type::Button, look.ink))
            .child(parts::say(&f.tr(NAMES[i]), Type::Time, look.ink2))
    });
    row()
        .role("group")
        .label(f.tr("Equalizer"))
        .w_full()
        .h(HEIGHT + 36.)
        .children(scale)
        .child(
            canvas_live(&curve.shape)
                .absolute(SCALE, 0.)
                .size(width, HEIGHT)
                .a11y_hidden(),
        )
        .children(
            handles
                .into_iter()
                .enumerate()
                .map(|(i, handle)| handle.absolute(SCALE + x(width, i) - 16., top)),
        )
        .children(feet)
}
