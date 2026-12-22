//! How the volume looks: a line that slides out of its button to the left,
//! inside the bar, with the number at its end. Where the bar has no room for
//! it, the number shows alone while the volume changes. What a hand does with
//! it is in `volume::hand`.

mod hand;
#[cfg(all(test, feature = "probe"))]
mod tests;

pub(super) use hand::{Popup, RESTS, button, escape, key, name, poll, pressed, said};
use hand::{SLIDER, elsewhere, keeps_open};
use rune::{El, col, row};

use super::bar::{Places, TOOL};
use super::sliders;
use crate::State;
use crate::ui::motion;
use crate::ui::parts::opening::Follow;
use crate::ui::parts::slide::Kind;
use crate::ui::parts::{self, Inks, float};
use crate::ui::tokens::Type;

/// The number's own column, before the line.
const FIGURES: f32 = 30.;
/// What only shows a number starts this far above the bar.
const CLEAR: f32 = 8.;

/// On the song's light the line has inks of its own, which are plain in high
/// contrast.
pub(super) fn inks(s: &State, lit: bool) -> Inks {
    let look = &s.look;
    let (inks, rest) = if lit {
        (Inks::lit(look), look.light.ink3)
    } else {
        (Inks::plain(look), look.ink3)
    };
    if look.edge.is_some() {
        Inks {
            ink2: inks.ink,
            rail: inks.ink,
            ..inks
        }
    } else {
        Inks { rail: rest, ..inks }
    }
}

/// The level that shows, without a sign. While it is muted, the one that
/// comes back.
pub(super) fn figure(s: &State) -> String {
    format!("{}", (sliders::kept(s) * 100.).round())
}

/// The line between the times and the button. The hand has all of it from the
/// first frame, and only what is drawn is uncovered.
pub(super) fn view(s: &State, p: &Places, at: [f32; 2], still: bool) -> Option<El> {
    let Some([left, top, width, height]) = p.level() else {
        s.controls.volume_popup.stands(None);
        return None;
    };
    let popup = &s.controls.volume_popup;
    // With its button, for a tap beside them.
    popup.stands(Some([at[0] + left, at[1] + top, width + TOOL.0, height]));
    if !popup.shown() {
        return None;
    }
    let inks = inks(s, true);
    let follow = Follow::new(&s.controls.followers, s.controls.moves(), |m| m.volume);
    let line = width - FIGURES;
    // It is drawn in the slider, which stands in its place itself.
    let cover = |drawn: El| {
        let place = [FIGURES, 0., line, height];
        let drawn = follow.leftward(width, place, |[_, ink]| ink, drawn);
        drawn.absolute(0., 0.)
    };
    let slider = sliders::volume(s, inks, line, SLIDER, Some(&cover), still);
    let figure =
        row()
            .center_y()
            .justify_end()
            .pr(2.)
            .child(parts::say(&figure(s), Type::Time, inks.ink2));
    // It comes once the line has made room for it.
    let late = |[size, ink]: [f32; 2]| ink * ((size - 0.46) / 0.54).clamp(0., 1.);
    let figure = follow.leftward(width, [0., 0., FIGURES, height], late, figure);
    let muted = sliders::muted(s).then(|| {
        let word = parts::say(&s.tr("Muted"), Type::Time, inks.ink2).truncate();
        let word = row().justify_end().child(word);
        follow.leftward(width, [0., height, width, 16.], |[_, ink]| ink, word)
    });
    let around = col()
        .key("volume-around")
        .role("group")
        .label(name(s))
        .absolute(left, top)
        .size(width, height)
        .hit()
        .child(slider.absolute(FIGURES, 0.))
        .child(figure.a11y_hidden())
        .children(muted.map(El::a11y_hidden));
    Some(if popup.open() {
        keeps_open(around)
    } else {
        around.inert()
    })
}

/// The number alone, over More, while the volume changes in a narrow bar.
pub(super) fn number(s: &State, p: &Places) -> Option<El> {
    if p.level().is_some() || !sliders::volume_changing(s) || s.controls.panel.is_some() {
        return None;
    }
    let said = said(s);
    let middle = p.more() + TOOL.0 * 0.5;
    let wide = float::stamp_width(&said, "").min(p.width);
    let x = (middle - wide * 0.5).clamp(0., p.width - wide);
    let stamp = float::stamp(&s.look, &said, "")
        .key("bar-level")
        .w(wide)
        .absolute(x, -CLEAR - float::STAMP)
        .inert();
    Some(motion::pop(stamp, s.wheel.reduced.get()))
}

/// The same line in More, for a bar that has no room for it.
pub(super) fn in_more(s: &State, width: f32) -> El {
    let inks = inks(s, false);
    let (say, glyph) = sliders::mute_label(s);
    let say = parts::Say::new("more-mute", &say);
    let never = parts::button::On::Never;
    let mute = parts::button::round(&s.look, inks, parts::button::Spot::Bar, say, glyph, never)
        .on_press(|s: &mut State| sliders::mute(s));
    let level = figure(s);
    let said = if sliders::muted(s) {
        format!("{} · {level}", s.tr("Muted"))
    } else {
        level
    };
    let room = figures_width(&said);
    let still = s.wheel.reduced.get();
    let line = sliders::volume(
        s,
        inks,
        width - TOOL.0 - room - 16.,
        "more-volume",
        None,
        still,
    );
    let line = row()
        .w_full()
        .h(Kind::Volume.height())
        .pl(4.)
        .pr(12.)
        .center_y()
        .child(mute)
        .child(line)
        .child(row().w(room).justify_end().a11y_hidden().child(parts::say(
            &said,
            Type::Time,
            inks.ink2,
        )));
    match elsewhere(s) {
        Some(name) => col()
            .w_full()
            .child(
                row()
                    .h(16.)
                    .pl(4. + TOOL.0 + 4.)
                    .pr(12.)
                    .a11y_hidden()
                    .child(parts::say(name, Type::Time, inks.ink2).truncate()),
            )
            .child(line),
        None => line,
    }
}

/// The room of the figures in More. "Muted" is the longest in most languages,
/// and the line keeps the rest.
fn figures_width(said: &str) -> f32 {
    let (wide, _) = rune::text::measure(said, &[], Type::Time.style(), None);
    wide.ceil().max(32.)
}
