//! Five faders. Each grip carries its own gain and rests on a notch at zero.

use std::sync::Arc;

use featherplay_controller::{catalog::Source, controller::Change};
use featherplay_core::model::TrackId;
use featherplay_store::{Accent, Equalizer, Settings};
use rune::{Align, El, Spring, Tx, col, el, row, text};

use super::form::{Form, Row};
use super::playback::Level;
use super::table::Entry;
use super::{State, save};
use crate::ui::motion::{self, speed};
use crate::ui::parts::slide::{Kind, Range, Shown, Slid, Slide, slide};
use crate::ui::parts::{self, Inks, Say};
use crate::ui::tokens::Type;

const NAMES: [&str; 5] = ["60 Hz", "250 Hz", "1 kHz", "4 kHz", "12 kHz"];

#[derive(Default)]
pub(super) struct Curve {
    bands: [Slide; 5],
    hand: Option<Hand>,
}

/// Only a continuation of this edit may move the grip or undo the drag.
struct Hand {
    band: usize,
    source: Arc<Source>,
    song: Option<TrackId>,
    expected: (Equalizer, [i8; 5]),
    press: Option<i8>,
}

impl Hand {
    fn current(&self, s: &State, band: usize) -> bool {
        self.band == band
            && self.expected == (s.settings.equalizer, s.settings.equalizer_bands)
            && self.song.as_ref() == s.current().map(|t| &t.id)
            && Arc::ptr_eq(&self.source, &s.source())
    }
}

/// What each band does to the sound now.
fn heard(p: &Settings) -> [i8; 5] {
    p.equalizer.bands(p.equalizer_bands).unwrap_or_default()
}

fn slide_band(s: &mut State, band: usize, slid: Slid, tx: &mut Tx) {
    let level = Level::Band(band);
    let setting = |s: &State| (s.settings.equalizer, s.settings.equalizer_bands);
    if slid == Slid::Grab {
        s.preferences.slides.curve.hand = Some(Hand {
            band,
            source: s.source(),
            song: s.current().map(|t| t.id.clone()),
            expected: setting(s),
            press: Some(level.value(s.preferences.slides.curve.bands[band].at())),
        });
    } else if let Some(hand) = &s.preferences.slides.curve.hand
        && !hand.current(s, band)
    {
        s.preferences.slides.curve.bands[band].let_go();
        s.preferences.slides.curve.hand = None;
        return;
    }
    // Even taking a grip without changing its value has to show the press.
    if !matches!(slid, Slid::To(at) if level.value(at) == now(&s.settings, band)) {
        // A drag is instant by default. Only the grip should follow the hand
        // directly, the actions below still open at their usual speed.
        if matches!(slid, Slid::To(_)) {
            tx.animated();
        }
        level.slid(s, slid, tx);
    }
    let expected = setting(s);
    let curve = &mut s.preferences.slides.curve;
    if matches!(slid, Slid::Cancel | Slid::Release(_)) {
        curve.hand = None;
    } else if let Some(hand) = &mut curve.hand {
        hand.expected = expected;
        if hand.press != Some(now(&s.settings, band)) {
            hand.press = None;
        }
    }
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
        .zip(["Off", "Bass", "Treble", "Vocal", /* tr */ "Custom"]);
    let mut of = f.side_by_side(e, p.equalizer, answers, preset);
    if f.reads {
        return of;
    }
    let reset = f.tr("Reset");
    let back = f.tr(/* tr */ "Bring back");
    // Make the same decision before and after the edit, even if neither
    // action is there yet. Otherwise the grip moves out from under the hand.
    let width = |word: &str| {
        rune::text::measure(word, &[], Type::Button.style(), None)
            .0
            .ceil()
    };
    let above = of
        .choice_width
        .is_some_and(|choices| 200. + 16. + width(&reset) + width(&back) + 20. + choices <= f.col);
    let focus = if of.choice_width.is_some() {
        "pref-Equalizer-choices"
    } else {
        "pref-Equalizer"
    };
    let mut actions = Vec::new();
    if replaced(f.s).is_some() {
        let help = f.tr(/* tr */ "Bring back the curve you had before");
        let back = f
            .word("pref-eq-back", &back, bring_back)
            .focus_return(focus)
            .label(&help)
            .help(help);
        actions.push(back);
    }
    if p.equalizer == Equalizer::Custom && p.equalizer_bands != [0; 5] {
        let flat = f.word("pref-reset-eq", &reset, |s: &mut State| {
            remember(s);
            save(s, Change::Equalizer(Equalizer::Off, [0; 5]));
        });
        actions.push(flat.focus_return(focus));
    }
    let compact = of.choice_width.is_none();
    if above {
        of.controls.splice(0..0, actions.drain(..));
    }
    let open = !actions.is_empty();
    let foot = row()
        .key("pref-eq-actions")
        .w_full()
        .pr(3.)
        .gap(14.)
        .center_y()
        .justify_end()
        .children(actions);
    let foot = if open { foot.pt(11.).pb(3.) } else { foot };
    of.under([col()
        .w_full()
        .child(plot(f, compact))
        .child(motion::opens(foot, open, f.still))])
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

fn band<const I: usize>(f: &Form<'_>, height: f32, width: f32) -> El {
    let curve = &f.s.preferences.slides.curve;
    let slider = &curve.bands[I];
    let level = Level::Band(I);
    let value = now(&f.s.settings, I);
    let at = level.at(value);
    slider.set(at, &[]);
    let (key, name) = (format!("pref-{}", NAMES[I]), f.tr(NAMES[I]));
    let number = signed(value);
    let said = format!("{number} dB");
    let range = Range {
        now: value.into(),
        end: level.most().into(),
        step: 1.,
        said: &said,
    };
    let shown = Shown {
        still: f.still,
        ..Shown::default()
    };
    let target = slide(
        f.look,
        Inks::plain(f.look),
        Kind::Band,
        Say::new(&key, &name),
        height,
        range,
        slider,
        shown,
        |s: &mut State| &mut s.preferences.slides.curve.bands[I],
        |s: &mut State, slid, tx| slide_band(s, I, slid, tx),
    );

    let look = f.look;
    let hot = slider.hot();
    let (x, y) = (width * 0.5, height * 0.5);
    let travel = height - 32.;
    let gain = (0.5 - at) * travel;
    let thick = if hot { 5. } else { 4. };
    let rail = el()
        .absolute(x - thick * 0.5, 16.)
        .size(thick, travel)
        .radius(thick * 0.5)
        .fill(look.edge.unwrap_or(if hot { look.ink3 } else { look.rail }));
    let ink = if f.s.settings.accent == Accent::Cover && crate::art::accent(f.s).is_some() {
        look.accent
    } else {
        look.ink
    };
    let stroke = el()
        .absolute(x - 2., y + gain.min(0.))
        .size(4., gain.abs())
        .radius(2.)
        .fill(ink);
    let tick = el()
        .absolute(x - 6., y - 1.)
        .size(12., 2.)
        .radius(1.)
        .fill(look.edge.unwrap_or(look.ink3));
    let show = hot || value != 0;
    let grip = grip(f, slider.held(), &key, show.then_some(number.as_str()));
    let grip = el()
        .absolute(x - 17., y + gain - 11.)
        .size(34., 22.)
        .child(grip);
    let follows =
        slider.by_key() || slider.held() && curve.hand.as_ref().is_some_and(|h| h.press.is_none());
    let place = |part| {
        if follows || f.still {
            part
        } else {
            motion::moves("slider", part).frame_motion(Spring::from_omega_zeta(speed::MOVE, 1.))
        }
    };
    let drawn = el()
        .absolute(0., 0.)
        .size(width, height)
        .inert()
        .a11y_hidden()
        .child(rail)
        .child(place(stroke))
        .child(tick)
        .child(place(grip));
    target.w(width).child(drawn)
}

fn grip(f: &Form<'_>, held: bool, key: &str, number: Option<&str>) -> El {
    let look = f.look;
    let (w, h, radius) = if number.is_some() {
        (34., 22., 8.)
    } else {
        (26., 16., 6.)
    };
    let touch = Spring::from_omega_zeta(speed::TOUCH, 1.);
    let halo = el()
        .absolute(-6., -6.)
        .size(46., 34.)
        .radius(14.)
        .fill(look.tone)
        .opacity(f32::from(held));
    let mut pad = el()
        .absolute((34. - w) * 0.5, (22. - h) * 0.5)
        .size(w, h)
        .fill(if number.is_some() {
            look.ink
        } else {
            look.ink2
        })
        .radius(radius)
        .focus_ring_for(key, 2., 3., look.edge.map_or(look.ink, |_| look.accent));
    if look.edge.is_none() {
        pad = pad.shadow(1., 4., rune::Color::BLACK.alpha(0.23));
    }
    // Keep the mark on the axis while the pad grows or shrinks around it.
    let mark = row().absolute(0., 0.).size(34., 22.).center();
    let mark = if let Some(number) = number {
        let figures = text(number)
            .key("gain")
            .font(Type::Button.style().lh(16.).features("'tnum' 1"))
            .color(look.on_ink);
        mark.pb(1.2).child(figures)
    } else {
        let ink = if f.s.theme.dark && look.edge.is_none() {
            crate::ui::look::laid(look.raised, look.ink.alpha(0.02))
        } else {
            look.raised
        };
        mark.child(el().key("notch").size(12., 2.).radius(1.).fill(ink))
    };
    let (halo, pad) = if f.still {
        (halo, pad)
    } else {
        let pad = pad.scale(if held { 0.94 } else { 1. });
        (
            motion::moves("slider", halo.opacity_motion(touch)),
            motion::moves("slider", pad.scale_motion(touch)).frame_motion(touch),
        )
    };
    el().size(34., 22.).child(halo).child(pad).child(mark)
}

fn plot(f: &Form<'_>, compact: bool) -> El {
    let (scale, width, height, gap, style) = if compact {
        (30., 42., 128., 2., Type::Time)
    } else {
        (32., 44., 152., 4., Type::SecondLine)
    };
    let step = (f.col - scale) / 5.;
    let x = |i: usize| (scale + step * (i as f32 + 0.5)).round();
    let scale = [12, 0, -12].map(|value: i8| {
        let y = height * 0.5 - f32::from(value) / 24. * (height - 32.);
        let label = if value == 0 {
            "0 dB".into()
        } else {
            signed(value)
        };
        parts::say(&label, Type::Time, f.look.ink2)
            .absolute(0., y - 8.)
            .w(scale)
            .align(Align::End)
            .a11y_hidden()
    });
    let handles = [band::<0>, band::<1>, band::<2>, band::<3>, band::<4>];
    let handles = handles
        .into_iter()
        .enumerate()
        .map(|(i, band)| band(f, height, width).absolute(x(i) - width * 0.5, 0.));
    let labels = NAMES.iter().enumerate().map(|(i, name)| {
        let ink = if f.s.preferences.slides.curve.bands[i].hot() {
            f.look.ink
        } else {
            f.look.ink2
        };
        row()
            .absolute(x(i) - 30., height + gap)
            .w(60.)
            .justify_center()
            .a11y_hidden()
            .child(parts::say(&f.tr(name), style, ink))
    });
    row()
        .role("group")
        .label(f.tr("Equalizer"))
        .w_full()
        .h(height + gap + if compact { 16. } else { 18. })
        .children(scale)
        .children(handles)
        .children(labels)
}
