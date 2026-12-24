//! Where a file is asked for.
use featherplay_controller::playlist_import::Import;
use rune::{col, el};

use super::*;
use crate::ui::motion;
use crate::ui::parts::{Glyph, Say, button, words as text};
use crate::ui::size::Class;
use crate::ui::tokens::{Type, radius};

#[derive(Default)]
pub(super) struct Start {
    pub import: Option<Import>,
    /// The name of its file.
    pub file: String,
    /// Which of its playlists are wanted.
    pub chosen: Vec<bool>,
    pub reads: Reads,
}

#[derive(Default, PartialEq)]
pub(super) enum Reads {
    #[default]
    Nothing,
    /// The number of the reading, and what is in the file once that is known.
    Has(u64, Option<String>),
    /// What is the matter, and what helps.
    Wrong(String, String),
}

/// A sign in a circle.
pub(super) fn sign(s: &State, glyph: Glyph, side: f32) -> El {
    el().size(side, side)
        .radius(side * 0.5)
        .fill(s.look.tone)
        .center()
        .child(glyph.el(26., s.look.ink))
}

pub(super) fn title(s: &State, name: &str) -> El {
    text(name, Type::PageTitle, s.look.ink)
        .role("heading")
        .label(name)
}

pub(super) fn view(s: &State, width: f32) -> El {
    let look = &s.look;
    let about = s.tr(
        "Bring a playlist from another service as a file. featherplay looks for its songs here and asks about the doubtful ones.",
    );
    let wide = width.min(560.);
    col().w_full().grow(1.).min_h(0.).child(
        crate::ui::scroll("import-page")
            .w_full()
            .pt(4.)
            .pb(24.)
            .child(title(s, &s.tr("Import playlists")))
            .child(text(&about, Type::Text, look.ink2).max_w(560.).pt(6.))
            .child(el().w(wide).pt(24.).child(place(s))),
    )
}

/// The place for the file, and what became of it.
fn place(s: &State) -> El {
    let look = &s.look;
    let start = &s.imports.start;
    let narrow = s.class() == Class::Narrow;
    let (glyph, name, line, choose) = match &start.reads {
        Reads::Nothing => (
            Glyph::Into,
            s.tr("Drop a file here"),
            s.tr("CSV, TXT, JSON or M3U, up to 10 MB"),
            Some(s.tr("Choose file…")),
        ),
        Reads::Has(_, said) => (
            Glyph::File,
            start.file.clone(),
            said.clone().unwrap_or_else(|| s.tr("Reading…")),
            None,
        ),
        Reads::Wrong(name, line) => (
            Glyph::Info,
            name.clone(),
            line.clone(),
            Some(s.tr("Choose another file…")),
        ),
    };
    let wrong = matches!(start.reads, Reads::Wrong(..));
    let words = col()
        .key(format!("import-place-{name}"))
        .role(if wrong { "alert" } else { "status" })
        .items_center()
        .child(sign(s, glyph, if narrow { 44. } else { 56. }))
        .child(
            text(&name, Type::RowTitle, look.ink)
                .pt(14.)
                .wrap_anywhere()
                .max_lines(3)
                .align(rune::Align::Center),
        )
        .child(
            text(&line, Type::SecondLine, look.ink2)
                .pt(4.)
                .max_w(320.)
                .align(rune::Align::Center),
        );
    let edge = look.edge.unwrap_or(look.field_edge);
    let base = col()
        .w_full()
        .min_h(if narrow { 220. } else { 296. })
        .center()
        .px(20.)
        .py(24.)
        .radius(radius::SURFACE)
        .border(1.5, edge)
        .child(motion::answers(words, s.wheel.reduced.get()))
        .children(choose.map(|name| {
            el().pt(18.).child(
                button::pill(look, Say::new("import-choose", &name), true, None)
                    .h(36.)
                    .radius(18.)
                    .px(16.)
                    .on_press(|s: &mut State, tx: &mut Tx| files::pick(s, tx)),
            )
        }));
    if start.reads == Reads::Nothing {
        base.border_dash(6., 5.)
    } else {
        base
    }
}
