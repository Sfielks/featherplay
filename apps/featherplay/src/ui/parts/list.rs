//! Songs, cards, the heads above them, and what stands there when there is
//! nothing yet or nothing at all.

use super::*;
use crate::ui::tokens::{height, radius, space, width};

/// Whether a song is the one that plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Now {
    #[default]
    No,
    Playing,
    Paused,
}

fn dot(look: &Look, now: Now) -> El {
    let base = el().size(6., 6.).radius(3.);
    match now {
        Now::No => base,
        Now::Playing => base.fill(look.accent),
        Now::Paused => base.border(1.5, look.accent),
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Song<'a> {
    pub title: &'a str,
    pub by: &'a str,
    pub time: &'a str,
    /// Its place on an album, which stands where the cover would.
    pub number: Option<u32>,
    pub now: Now,
    /// Picked, together with others or alone.
    pub chosen: bool,
    pub liked: bool,
}

/// `ends` are the buttons at the right in this order: add, Like, More. They
/// come with the pointer or the keyboard. A liked song keeps its heart, and
/// More takes the place of the time.
pub(crate) fn song(
    look: &Look,
    say: Say<'_>,
    of: Song<'_>,
    cover: Option<El>,
    ends: [El; 3],
) -> El {
    let live = !matches!(say.can, Can::No(_));
    let tall = if of.number.is_some() {
        height::ALBUM_SONG
    } else {
        height::SONG
    };
    let (ink, ink2) = if live {
        (look.ink, look.ink2)
    } else {
        (look.ink3, look.ink3)
    };
    let response = motion::fade(motion::HOVER);
    let mut base = target(look, say, true)
        .w_full()
        .h(tall)
        .radius(radius::ROW)
        .a11y_selected(of.chosen)
        .hover_group()
        .hover_motion(response, response);
    if of.chosen {
        base = base.fill(look.tone);
        if let Some(edge) = look.edge {
            base = base.border(1., edge);
        }
    } else if live {
        base = base.hover(look.hover);
    }
    let art = width::ROW_COVER;
    let shown = |el: El| {
        if live {
            el.group_opacity(0., 1.)
        } else {
            el.opacity(0.)
        }
    };
    let lead = match (of.number, cover) {
        (Some(n), _) => {
            let number = super::say(&n.to_string(), Type::SecondLine, ink2);
            let number = if live {
                number.group_opacity(1., 0.)
            } else {
                number
            };
            let play = shown(Glyph::Play.el(18., look.ink)).absolute(11., 11.);
            el().size(art, art).center().child(number).child(play)
        }
        (None, cover) => {
            let play = el()
                .absolute(0., 0.)
                .size(art, art)
                .radius(radius::cover(art))
                .fill(Color::BLACK.alpha(0.66))
                .center()
                .child(Glyph::Play.el(18., Color::WHITE));
            let cover = cover.unwrap_or_else(|| super::cover::cover(look, art, None));
            el().size(art, art)
                .child(cover.opacity(if live { 1. } else { 0.4 }))
                .child(shown(play))
        }
    };
    let mut told = col().grow(1.).min_w(0.).child(
        super::say(of.title, Type::RowTitle, ink)
            .help_when_truncated(of.title)
            .a11y_hidden(),
    );
    let by = match say.can {
        Can::No(why) => why,
        _ => of.by,
    };
    if !by.is_empty() {
        told = told.child(super::say(by, Type::SecondLine, ink2).a11y_hidden());
    }
    let [add, like, more] = ends;
    let time = text(of.time)
        .font(Type::SecondLine.style().features("'tnum' 1"))
        .color(ink2)
        .a11y_hidden();
    let time = row()
        .absolute(0., 0.)
        .size(52., 32.)
        .center_y()
        .justify_end()
        .child(time);
    let time = if live {
        time.group_opacity(1., 0.)
    } else {
        time
    };
    let like = if of.liked {
        el().child(like)
    } else {
        shown(el().child(like))
    };
    let end = row()
        .h(32.)
        .child(shown(el().child(add)))
        .child(like)
        .child(
            el().size(52., 32.)
                .child(time)
                .child(shown(el().absolute(26., 0.).child(more))),
        );
    base.px(space::ROW_REACH)
        .gap(12.)
        .justify_start()
        .child(dot(look, of.now).absolute(1., (tall - 6.) * 0.5))
        .child(lead)
        .child(told)
        .child(end)
}

/// A cover with a name under it. `buttons` lie over the cover's lower corner
/// and come with the pointer or the keyboard.
pub(crate) fn card(
    look: &Look,
    say: Say<'_>,
    side: f32,
    by: &str,
    now: Now,
    cover: El,
    buttons: Vec<El>,
) -> El {
    let live = !matches!(say.can, Can::No(_));
    let (ink, ink2) = if live {
        (look.ink, look.ink2)
    } else {
        (look.ink3, look.ink3)
    };
    let response = motion::fade(motion::HOVER);
    let mut over = row()
        .absolute(0., side - 38.)
        .w(side)
        .px(6.)
        .gap(4.)
        .justify_end();
    over = over.children(buttons).group_opacity(0., 1.);
    let mut name = row().w_full().gap(7.).center_y();
    if now != Now::No {
        name = name.child(dot(look, now));
    }
    name = name.child(
        super::say(say.name, Type::RowTitle, ink)
            .shrink()
            .help_when_truncated(say.name)
            .a11y_hidden(),
    );
    let mut art = el()
        .size(side, side)
        .child(cover.opacity(if live { 1. } else { 0.4 }));
    if live {
        art = art.child(over);
    }
    target(look, say, false)
        .w(side)
        .h(side + height::CARD_TEXT)
        .radius(radius::cover(side))
        .hover_group()
        .hover_motion(response, response)
        .items_start()
        .justify_start()
        .child(
            col().w(side).child(art).child(
                col()
                    .w_full()
                    .pt(8.)
                    .child(name)
                    .child(super::say(by, Type::SecondLine, ink2).a11y_hidden()),
            ),
        )
}

/// Above a shelf or a list, with its buttons right after the words.
pub(crate) fn head(look: &Look, title: &str, buttons: Vec<El>) -> El {
    let name = say(title, Type::Section, look.ink)
        .shrink()
        .role("heading")
        .label(title);
    row()
        .w_full()
        .h(32.)
        .gap(4.)
        .center_y()
        .child(row().pr(6.).shrink().child(name))
        .children(buttons)
}

/// Nothing here: what would be, and the one way to get it.
pub(crate) fn empty(look: &Look, title: &str, line: &str, action: El) -> El {
    col()
        .max_w(400.)
        .items_start()
        .child(
            words(title, Type::Empty, look.ink)
                .role("heading")
                .label(title),
        )
        .child(words(line, Type::Text, look.ink2).pt(6.))
        .child(row().pt(16.).child(action))
}

fn bar(look: &Look, w: f32, h: f32) -> El {
    let base = el().size(w, h).radius(5.).fill(look.still);
    match look.edge {
        Some(edge) => base.border(1., edge),
        None => base,
    }
}

/// Keeps a song's place while it loads. Nothing in it moves. `nth` varies the
/// lengths, so a list does not look like a table.
pub(crate) fn song_place(look: &Look, nth: usize) -> El {
    let long = [168., 132., 196., 150., 118.][nth % 5];
    let short = [96., 118., 84., 104., 72.][nth % 5];
    row()
        .w_full()
        .h(height::SONG)
        .px(space::ROW_REACH)
        .gap(12.)
        .center_y()
        .a11y_hidden()
        .child(bar(look, 40., 40.).radius(radius::cover(40.)))
        .child(
            col()
                .grow(1.)
                .gap(8.)
                .child(bar(look, long, 11.))
                .child(bar(look, short, 9.)),
        )
        .child(bar(look, 32., 10.))
}

/// The same for a card.
pub(crate) fn card_place(look: &Look, side: f32) -> El {
    col()
        .size(side, side + height::CARD_TEXT)
        .a11y_hidden()
        .child(bar(look, side, side).radius(radius::cover(side)))
        .child(col().pt(13.).child(bar(look, side * 0.78, 11.)))
        .child(col().pt(9.).child(bar(look, side * 0.52, 9.)))
}
