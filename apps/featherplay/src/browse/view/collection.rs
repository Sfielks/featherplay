//! Playlist and album detail pages share the scrolling cover and action row.
use std::time::Duration;

use featherplay_core::{text::plain, trn};
use rune::{Color, El, Family, TextStyle, col, el, icon, row};

use super::{Action, Detail, Pick, State, Toggle, playlist, toggle_saved};
use crate::album_actions;
use crate::ui::{Icon, Theme, face, line, muted, target, title};

impl crate::browse::Browse {
    pub(crate) fn album(&self) -> Option<album_actions::Album<'_>> {
        let Detail::Album(id) = self.detail.as_ref()? else {
            return None;
        };
        Some(album_actions::Album {
            source: self.source.as_ref()?,
            id,
            title: &self.content.title,
            cover: self.content.cover.as_deref(),
            tracks: self.content.groups.first()?.rows.tracks()?,
        })
    }
}

fn cover_size(width: f32, gutter: f32) -> (f32, bool) {
    let wide = if width + 2. * gutter >= 900. {
        232.
    } else {
        200.
    };
    if width - wide - 32. < 300. {
        ((width / 3.).floor().clamp(128., 160.), true)
    } else {
        (wide, false)
    }
}

fn duration(total: Duration) -> String {
    if total.is_zero() {
        return String::new();
    }
    let minutes = (total.as_secs() + 30) / 60;
    let hours = |h: u64| trn!("{n} hour" | "{n} hours" % h);
    let mins = |m: u64| trn!("{n} minute" | "{n} minutes" % m);
    match (minutes / 60, minutes % 60) {
        (0, m) => mins(m.max(1)),
        (h, 0) => hours(h),
        (h, m) => format!("{} {}", hours(h), mins(m)),
    }
}

const WASH_HEIGHT: f32 = 420.;

pub(super) fn below_bar(tint: Color) -> Color {
    tint.alpha(tint.a * WASH_HEIGHT / (WASH_HEIGHT + crate::chrome::HEIGHT))
}

fn liked_colour(t: &Theme) -> Color {
    Color::srgb(if t.dark { 0xff3b55 } else { 0xcc1036 })
}

pub(super) fn tint(s: &State) -> Option<Color> {
    let t = &s.theme;
    if t.high_contrast {
        None
    } else if crate::browse::showing_liked(s) {
        Some(liked_colour(t).alpha(if t.dark { 0.3 } else { 0.15 }))
    } else {
        let cover = s.browse.content.cover.as_deref()?;
        crate::art::dominant_for(s, cover).map(|c| t.cover_wash(c))
    }
}

pub(super) fn header(s: &State, width: f32, gutter: f32) -> El {
    let t = &s.theme;
    let b = &s.browse;
    let data = &b.content;
    let (size, stacked) = cover_size(width, gutter);
    let liked = crate::browse::showing_liked(s);
    let brand = liked_colour(t);
    let mut head = if stacked {
        col().gap(24.)
    } else {
        row().gap(32.)
    }
    .w_full();
    // A decoded cover inserts the wash before both siblings. Their keys keep
    // the buttons on the same paths: Rune looks a waiting press up by path
    // after that commit, and would drop it.
    if let Some(tint) = tint(s) {
        head = head.child(
            el().key("header-wash")
                .absolute(-gutter, -32.)
                .size(width + 2. * gutter, WASH_HEIGHT)
                .gradient(below_bar(tint), tint.alpha(0.))
                .a11y_hidden(),
        );
    }
    let cover = if liked {
        let tile = row().size(size, size).center();
        let (tile, ink) = if t.high_contrast {
            (tile.fill(t.solid), t.on_solid)
        } else {
            (
                tile.linear_gradient(
                    135f32.to_radians(),
                    [(0., brand), (1., Color::srgb(0x7a0e20))],
                ),
                Color::WHITE,
            )
        };
        tile.child(Icon::Unlike.element(88., ink))
    } else {
        s.image(data.cover.as_deref(), size)
    };
    head = head.child(cover.key("header-cover").radius(10.).shadow(
        8.,
        24.,
        Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }),
    ));
    let album = matches!(b.detail, Some(Detail::Album(_)));
    let mut kind = s.tr(if data.podcast {
        "Podcast"
    } else if album {
        "Album"
    } else {
        "Playlist"
    });
    let mut by = data.subtitle.as_str();
    if album
        && let Some((artist, year)) = by.rsplit_once(" · ")
        && year.len() == 4
        && year.bytes().all(|c| c.is_ascii_digit())
    {
        kind.push_str(", ");
        kind.push_str(year);
        by = artist;
    }
    let name = if liked {
        s.tr("Liked songs")
    } else {
        plain(&data.title).into_owned()
    };
    let font = if stacked { 32. } else { 48. };
    let text_width = if stacked { width } else { width - size - 32. };
    let mut info = col().key("header-info").w(text_width).min_w(0.);
    if !stacked {
        info = info.min_h(size).justify_end();
    }
    info = info.child(line(&kind, 12., 600., t.dim).h(20.)).child(
        title(t, &name, font)
            .font(
                TextStyle::new(font, 800.)
                    .family(Family::Named("Manrope"))
                    .lh(if stacked { 40. } else { 56. })
                    .tracking(-0.02 * font),
            )
            .mb(if stacked { 0. } else { -4. })
            .max_lines(if stacked { 2 } else { 1 })
            .wrap_anywhere()
            .w_full()
            .help_when_truncated(&name),
    );
    if !by.is_empty() && !liked {
        info = info.child(
            line(&plain(by), 16., 600., t.text)
                .h(26.)
                .help_when_truncated(by),
        );
    }
    let n = data.groups.first().map_or(0, |g| g.rows.len());
    if n > 0 {
        let mut meta = if data.podcast {
            trn!("{n} episode" | "{n} episodes" % n)
        } else {
            trn!("{n} song" | "{n} songs" % n)
        };
        if !data.length.is_zero() {
            meta.push_str(", ");
            meta.push_str(&duration(data.length));
        }
        info = info.child(
            line(&meta, 14., 400., t.dim)
                .h(20.)
                .help_when_truncated(&meta),
        );
    }
    if let Some((kind, id)) = &data.stats
        && let Some(stats) = crate::stats::counts_line(s, *kind, id)
    {
        info = info.child(muted(t, &stats).help_when_truncated(&stats));
    }
    let mut actions = row().gap(8.).center_y().w_full().flex_wrap();
    if n > 0 {
        let first = Pick {
            generation: b.generation,
            revision: b.order.revision,
            group: 0,
            index: b.order.index(0).unwrap_or_default(),
        };
        let enabled = b.order.index(0).is_some();
        actions = actions.child(
            pill(t, "browse-play-0", &s.tr("Play"), Icon::Play, true)
                .disabled(!enabled)
                .on_press(move |s: &mut State| first.activate(s, Action::Play)),
        );
        if !data.podcast {
            actions = actions.child(
                pill(t, "browse-shuffle", &s.tr("Shuffle"), Icon::Shuffle, false)
                    .disabled(!enabled)
                    .on_press(move |s: &mut State| first.activate(s, Action::Shuffle)),
            );
        }
    }
    if let Some(Toggle::Album(_, saved)) = &data.toggle {
        actions = actions.child(save(s, *saved));
    }
    if let Some(album) = b.album() {
        actions = actions.child(album_actions::toolbar(s, album.source.clone()));
    }
    if playlist(s).is_some() {
        actions = actions.child(crate::playlists::toolbar(s));
    }
    head.child(info.child(actions.mt(if stacked { 16. } else { 24. })))
}

pub(super) fn pill(t: &Theme, id: &str, label: &str, glyph: Icon, solid: bool) -> El {
    let (fill, ink, states) = if solid {
        (t.solid, t.on_solid, t.solid_states())
    } else {
        (
            t.selected(),
            t.text,
            (t.overlay(0.06, 0.05), t.overlay(0.16, 0.13)),
        )
    };
    face(t, target(t, id, label).fill(fill), 20., 0.96, states)
        .h(40.)
        .pl(16.)
        .pr(20.)
        .gap(8.)
        .shrink()
        .child(glyph.element(18., ink))
        .child(
            line(label, 14., 600., ink)
                .min_w(0.)
                .shrink()
                .help_when_truncated(label),
        )
}

fn save(s: &State, saved: bool) -> El {
    static BOOKMARK: rune::Icon = rune::Icon {
        name: "featherplay-bookmark",
        view: 24.,
        body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" d="M7 4.5 H17 A1 1 0 0 1 18 5.5 V19.5 L12 15.6 L6 19.5 V5.5 A1 1 0 0 1 7 4.5 Z"/>"#,
    };
    static SAVED: rune::Icon = rune::Icon {
        name: "featherplay-bookmark-filled",
        view: 24.,
        body: r#"<path fill="currentColor" d="M7 3.55 H17 A1.95 1.95 0 0 1 18.95 5.5 V19.5 A0.95 0.95 0 0 1 17.48 20.3 L12 16.74 L6.52 20.3 A0.95 0.95 0 0 1 5.05 19.5 V5.5 A1.95 1.95 0 0 1 7 3.55 Z"/>"#,
    };
    let t = &s.theme;
    let generation = s.browse.generation;
    let busy = s.browse.content.saving;
    let label = s.tr(if busy {
        "Loading"
    } else if saved {
        "Remove from library"
    } else {
        "Save to library"
    });
    face(
        t,
        target(t, "browse-save", &label),
        20.,
        0.96,
        (t.hover, t.pressed()),
    )
    .size(40., 40.)
    .disabled(busy)
    .help(t.tooltip(&label))
    .child(
        icon(if saved { &SAVED } else { &BOOKMARK }, 24.).color(if busy { t.dim } else { t.text }),
    )
    .on_press(move |s: &mut State| toggle_saved(s, generation))
}
