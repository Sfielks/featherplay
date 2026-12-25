//! The bar while an answer of an import is listened to: its cover, its names and its time
//! stand where the player's song has them. What is about the queue waits meanwhile.

use std::time::Duration;

use super::*;
use crate::imports::Heard;

pub(super) fn song(b: &Tools<'_>, p: &Places, heard: &Heard<'_>) -> El {
    let (look, track) = (&b.s.look, heard.track);
    let (side, cover) = p.cover();
    let (x, y) = p.words();
    let title = p.title();
    // There is no heart after it.
    let room = p.name + if p.likes() { TOOL.0 + 8. } else { 0. };
    let say = |words: &str, style: Type, ink: Color, top: f32| {
        parts::say(words, style, ink)
            .truncate()
            .absolute(x, top)
            .w(room)
    };
    let name = track.display_title();
    let picture = b.s.image(crate::art::track_url(track).as_deref(), side);
    el().key("bar-heard")
        .role("group")
        .label(tr!("Listening to {}", name))
        .absolute(0., 0.)
        .size(x + room, p.class.bar())
        .inert()
        .child(
            tokens::lifted(look, picture.radius(tokens::radius::BAR_COVER)).absolute(cover, cover),
        )
        .child(say(&name, title, b.inks.ink, y))
        .child(say(
            &artists(track),
            Type::SecondLine,
            b.inks.ink2,
            p.second(),
        ))
}

/// Its line, which has no knob: the answer is heard from its start.
pub(super) fn line(inks: Inks, p: &Places, heard: &Heard<'_>) -> El {
    let end = heard.track.duration.unwrap_or_default().as_secs_f32();
    let at = if end > 0. {
        (heard.at.as_secs_f32() / end).min(1.)
    } else {
        0.
    };
    let thick = if p.narrow() { 3. } else { 4. };
    el().key("bar-heard-line")
        .absolute(p.line.0, p.line_middle() - thick * 0.5)
        .size(p.line.1, thick)
        .radius(thick * 0.5)
        .fill(inks.rail)
        .inert()
        .a11y_hidden()
        .child(
            el().size(p.line.1 * at, thick)
                .radius(thick * 0.5)
                .fill(inks.ink),
        )
}

pub(super) fn end(heard: &Heard<'_>) -> String {
    said(heard.track.duration.unwrap_or_default())
}

pub(super) fn times(inks: Inks, p: &Places, heard: &Heard<'_>) -> Option<[El; 2]> {
    if p.narrow() {
        return None;
    }
    let (x, wide) = p.line;
    let place = |key: &str, x: f32, time: String| {
        row()
            .key(key)
            .absolute(x, p.line_middle() - 8.)
            .size(p.clock, 16.)
            .inert()
            .child(parts::say(&time, Type::Time, inks.ink2))
    };
    Some([
        place("bar-heard-now", x - BESIDE - p.clock, said(heard.at)).justify_end(),
        place("bar-heard-end", x + wide + BESIDE, end(heard)),
    ])
}

fn said(time: Duration) -> String {
    crate::ui::times::moment(time.as_millis() as u64)
}
