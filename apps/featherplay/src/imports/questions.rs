//! What a file can't say by itself: which of its playlists are wanted, and which side of a
//! line is the title.
use rune::{col, el, row};

use super::*;
use crate::ui::motion;
use crate::ui::parts::pop::Entry as _;
use crate::ui::parts::{Can, Glyph, Say, button, say, target, words as text};
use crate::ui::tokens::{Type, radius};

pub(super) fn view(s: &State, width: f32) -> El {
    let Some(import) = &s.imports.start.import else {
        return start::view(s, width);
    };
    let wide = width.min(560.);
    let (title, line, body) = if s.imports.shows == Shows::Sides {
        let line = tr!(
            "{} doesn't say. These are its first rows.",
            s.imports.start.file
        );
        (s.tr("Which one is the title?"), line, sides(s, import))
    } else {
        let n = count(import.lists.len() as u64);
        let line = tr!("{} has {}.", s.imports.start.file, n);
        (s.tr("Which playlists?"), line, which(s, import))
    };
    let line = text(&line, Type::Text, s.look.ink2)
        .wrap_anywhere()
        .max_lines(3)
        .pt(6.);
    col().w_full().grow(1.).min_h(0.).child(
        crate::ui::scroll("import-page")
            .w_full()
            .pt(4.)
            .pb(24.)
            .child(start::title(s, &title))
            .child(line)
            .child(body.w(wide)),
    )
}

/// The mark of a row that is wanted. Some of them have a line in it.
fn mark(s: &State, on: Option<bool>) -> El {
    let look = &s.look;
    let still = s.wheel.reduced.get();
    let base = el().size(24., 24.);
    let edge = look.edge.unwrap_or(look.field_edge);
    let ring = el()
        .absolute(0., 0.)
        .size(24., 24.)
        .radius(12.)
        .border(1.5, edge)
        .center();
    let ring = if on.is_none() {
        ring.child(el().size(10., 2.).radius(1.).fill(look.ink))
    } else {
        ring
    };
    let full = el()
        .absolute(0., 0.)
        .size(24., 24.)
        .radius(12.)
        .fill(look.solid)
        .center()
        .child(Glyph::Check.el(14., look.on_solid));
    base.child(ring)
        .child(motion::lit(full, on == Some(true), still))
}

const LINE: f32 = 46.;

/// One playlist, or all of them, which say nothing more.
fn line(s: &State, key: &str, name: &str, said: Option<String>, on: Option<bool>) -> El {
    let look = &s.look;
    let of = Say::new(key, name);
    let (style, ink) = if said.is_some() {
        (Type::RowTitle, look.ink)
    } else {
        (Type::Text, look.ink2)
    };
    let base = target(look, of, true)
        .role("checkbox")
        .w_full()
        .h(LINE)
        .px(12.)
        .gap(12.)
        .radius(radius::ROW)
        .hover_fill(look.hover)
        .child(mark(s, on))
        .child(
            say(name, style, ink)
                .grow(1.)
                .min_w(0.)
                .help_when_truncated(name),
        )
        .children(
            said.as_ref()
                .map(|said| say(said, Type::SecondLine, look.ink2)),
        );
    let base = match on {
        Some(on) => base.checked(on),
        None => base.checked_mixed(),
    };
    match said {
        Some(said) => base.a11y_value(&said),
        None => base,
    }
}

fn which(s: &State, import: &featherplay_controller::playlist_import::Import) -> El {
    let look = &s.look;
    let chosen = &s.imports.start.chosen;
    let picked = chosen.iter().filter(|on| **on).count();
    let n = import.lists.len();
    let every = match picked {
        0 => Some(false),
        some if some == n => Some(true),
        _ => None,
    };
    let all = tr!("All {}", count(n as u64));
    let all = line(s, "import-every", &all, None, every).on_press(move |s: &mut State| {
        let on = picked < n;
        s.imports.start.chosen.fill(on);
    });
    let one = |s: &State, i: usize| {
        let start = &s.imports.start;
        let list = start.import.as_ref().and_then(|import| import.lists.get(i));
        let Some(list) = list else { return el() };
        let songs = list.songs.len();
        let said = trn!("{} song" | "{} songs" % songs, count(songs as u64));
        let on = start.chosen.get(i).copied();
        line(s, &format!("import-which-{i}"), &list.name, Some(said), on).on_press(
            move |s: &mut State| {
                if let Some(on) = s.imports.start.chosen.get_mut(i) {
                    *on = !*on;
                }
            },
        )
    };
    let lists = col()
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            n,
            LINE,
            |_: &State, i| format!("import-which-{i}").into(),
            one,
        )
        .virtual_rows_version(chosen.clone());
    let box_ = col()
        .role("group")
        .label(s.tr("Playlists in the file"))
        .w_full()
        .mt(20.)
        .padding(6.)
        .radius(radius::SURFACE)
        .fill(look.raised)
        .child(all)
        .child(lists);
    let wanted = import.lists.iter().zip(chosen).filter(|(_, on)| **on);
    let (mut songs, mut waits) = (0, 0);
    for song in wanted.flat_map(|(list, _)| &list.songs) {
        songs += 1;
        waits += usize::from(song.id.is_none());
    }
    let sum = match (songs, waits) {
        (0, _) => s.tr("Choose at least one."),
        (n, 0) => trn!("{} song." | "{} songs." % n, count(n as u64)),
        (n, waits) => {
            let songs = trn!("{} song" | "{} songs" % n, count(n as u64));
            match words::minutes(waits) {
                0 | 1 => tr!("{}. Finding them takes about a minute.", songs),
                n => tr!("{}. Finding them takes about {} minutes.", songs, n),
            }
        }
    };
    let go = if picked == 0 {
        s.tr("Import")
    } else {
        trn!("Import {n} playlist" | "Import {n} playlists" % picked)
    };
    let can = if picked == 0 { Can::No(&sum) } else { Can::Yes };
    let go = button::pill(look, Say::new("import-which-go", &go).can(can), true, None)
        .h(36.)
        .radius(18.)
        .px(16.)
        .disabled(picked == 0)
        .on_entry(|s, _| begin(s));
    col().w_full().child(box_).child(
        row()
            .w_full()
            .pt(18.)
            .gap(16.)
            .center_y()
            .child(text(&sum, Type::SecondLine, look.ink2).grow(1.).min_w(0.))
            .child(go),
    )
}

fn sides(s: &State, import: &featherplay_controller::playlist_import::Import) -> El {
    let look = &s.look;
    let songs = import.lists.iter().flat_map(|list| &list.songs);
    let first: Vec<_> = songs
        .filter(|song| !song.artist.is_empty())
        .take(3)
        .collect();
    let name = s.tr("This is the title");
    let side = |swap: bool| {
        let rows = first
            .iter()
            .map(|song| if swap { &song.artist } else { &song.title });
        let said = rows.clone().cloned().collect::<Vec<_>>().join(", ");
        let key = if swap {
            "import-side-1"
        } else {
            "import-side-0"
        };
        let base = target(look, Say::new(key, &name), true)
            .description(&said)
            .grow(1.)
            .flex_basis(0.)
            .min_w(0.)
            .px(18.)
            .py(16.)
            .radius(radius::SURFACE)
            .fill(look.raised)
            .hover_fill(look.tone);
        let lines = rows.map(|row| say(row, Type::Text, look.ink).h(28.));
        base.child(
            col()
                .w_full()
                .min_w(0.)
                .children(lines)
                .child(el().w_full().h(1.).fill(look.hair).mt(12.))
                .child(say(&name, Type::Button, look.ink).pt(12.)),
        )
        .on_entry(move |s, _| {
            if let Some(import) = &mut s.imports.start.import {
                if swap {
                    import.swap_sides();
                }
                import.sides_guessed = false;
                if import.lists.len() > 1 {
                    go(s, Shows::Which);
                } else {
                    begin(s);
                }
            }
        })
    };
    // As they stand in the file: its reader took the first for the artist.
    row()
        .w_full()
        .pt(22.)
        .gap(16.)
        .child(side(true))
        .child(side(false))
}
