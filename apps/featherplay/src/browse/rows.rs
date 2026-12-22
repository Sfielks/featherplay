use std::borrow::Cow;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::stats::Now;
use featherplay_core::filters::Filtered;
use featherplay_core::model::{LikeStatus, Track, VideoType};
use featherplay_core::text::plain;
use featherplay_core::{tr, trn};
use featherplay_store::CardSize;
use featherplay_ytm::HomeItem;
use rune::{Color, El, GrowthSpec, Key, Mods, Tx, col, el, row};

use super::{Action, Page, Pick, PlaylistSort, Rows, State, Tab, data, playlist};
use crate::prepare;
use crate::ui::{
    Icon, Theme, body, button, face, hit, line, motion, muted, target, title, track_duration_at,
};

const ROW: f32 = 56.;

// Only mounted rows need a live translation. Neighbours displaced by the same
// number of places share one source, including their hit targets.
pub(super) struct Gap {
    slots: Vec<usize>,
    undo: bool,
    start: Option<f64>,
    left: f32,
    offsets: std::cell::RefCell<std::collections::HashMap<i32, rune::Live<[f32; 2]>>>,
}

impl Gap {
    pub(super) fn new(mut slots: Vec<usize>, undo: bool) -> Option<Box<Self>> {
        if slots.is_empty() {
            return None;
        }
        if !undo {
            // Each earlier removal shifts the later gaps up one slot.
            for (i, slot) in slots.iter_mut().enumerate() {
                *slot -= i;
            }
        }
        Some(Box::new(Self {
            slots,
            undo,
            start: None,
            left: ROW,
            offsets: Default::default(),
        }))
    }

    fn row(&self, item: El, slot: usize) -> El {
        let n = self.slots.partition_point(|&i| i <= slot);
        if n == 0 || (self.undo && self.slots[n - 1] == slot) {
            return item;
        }
        let shift = if self.undo { -(n as i32) } else { n as i32 };
        let mut offsets = self.offsets.borrow_mut();
        let offset = offsets
            .entry(shift)
            .or_insert_with(|| rune::Live::new([0., self.left * shift as f32]));
        item.live_offset(&*offset)
    }
}

impl super::Browse {
    pub(crate) fn poll_rows(&mut self, tx: &mut Tx, snap: bool) {
        let Some(gap) = &mut self.order.gap else {
            return;
        };
        let now = tx.clock();
        let elapsed = now - *gap.start.get_or_insert(now);
        let done = snap || elapsed >= 0.15 || (elapsed > 0. && gap.offsets.get_mut().is_empty());
        gap.left = if done {
            0.
        } else {
            ROW * (1. - elapsed as f32 / 0.15).powi(3)
        };
        for (&shift, offset) in gap.offsets.get_mut() {
            offset.set([0., gap.left * shift as f32]);
        }
        if done {
            self.order.gap = None;
        } else {
            tx.wake_after(std::time::Duration::ZERO);
        }
    }

    pub(crate) fn prepare_version(&self) -> (u64, u64) {
        (self.generation, self.order.revision)
    }
}

impl State {
    pub(crate) fn browse_song(&self, group: usize, index: usize) -> Option<&Track> {
        self.browse
            .content
            .groups
            .get(group)?
            .rows
            .tracks()?
            .get(index)
    }

    pub(crate) fn browse_visible_song(&self, slot: usize) -> Option<&Track> {
        self.browse_song(0, self.browse.order.index(slot)?)
    }
}

// Keep the occurrence and its source together, even across a virtual row recycle.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Song {
    Browse(Pick),
    History(u64, usize),
    Stats(u64, usize),
}

impl Song {
    fn key(self, part: &str) -> String {
        match self {
            Self::Browse(p) => format!("browse-{part}-{}-{}", p.group, p.index),
            Self::History(_, i) => format!("history-{part}-{i}"),
            Self::Stats(_, i) => format!("stats-{part}-{i}"),
        }
    }

    fn item(self, s: &State) -> Option<(Arc<Source>, &Track)> {
        match self {
            Self::Browse(p) if s.browse.current(p) => {
                let source = s.browse.source.as_ref()?;
                if !crate::menus::current(s, source) {
                    return None;
                }
                Some((source.clone(), s.browse_song(p.group, p.index)?))
            }
            Self::History(g, i) => crate::home::history_song(s, g, i),
            _ => None,
        }
    }

    pub(crate) fn track(self, s: &State) -> Option<Cow<'_, Track>> {
        match self {
            Self::Stats(g, i) => crate::stats::top_song(s, g, i).map(Cow::Owned),
            _ => self.item(s).map(|(_, t)| Cow::Borrowed(t)),
        }
    }

    fn toggle_like(self, s: &mut State) {
        let Some((source, track)) = self.item(s) else {
            return;
        };
        if !s.following() {
            // More than one press can reach this row before it redraws.
            let next = if crate::menus::rating(s, track) == LikeStatus::Like {
                LikeStatus::Indifferent
            } else {
                LikeStatus::Like
            };
            crate::menus::rate(s, &track.id.clone(), next, source);
        }
    }

    fn activate(self, s: &mut State, action: Action) {
        match self {
            Self::Browse(p) => p.activate(s, action),
            Self::Stats(g, i) => crate::stats::activate(s, g, i, action),
            Self::History(g, i) => crate::home::activate_history(s, g, i, action),
        }
    }
}

pub(crate) fn current(s: &State, track: &Track) -> bool {
    s.current()
        .is_some_and(|c| c.id == track.id || c.video_version() == Some(&track.id))
}

pub(super) fn card_size(size: CardSize, width: f32) -> (f32, f32) {
    let fits = |min: f32, gap: f32| ((width + gap) / (min + gap)).floor().max(2.);
    let standard = fits(176., 20.);
    let (columns, gap) = match size {
        CardSize::Compact => (fits(134., 16.), 16.),
        CardSize::Standard => (standard, 20.),
        CardSize::Large => (fits(220., 20.).min((standard - 1.).max(2.)), 20.),
    };
    ((((width + gap) / columns).floor() - gap).max(60.), gap)
}

pub(super) fn list(s: &State, group: usize, n: usize, tracks: bool, width: f32) -> El {
    let generation = s.browse.generation;
    let compact = !tracks && s.library() == crate::Page::Library && s.settings.library_list_view;
    // Rune rebuilds mounted cells on hover changes. Changing the key
    // version as well would make it check every offscreen row.
    let version = (generation, s.browse.order.revision, compact);
    let list = col().w_full().key(format!("browse-group-{group}"));
    // An index into the unfiltered data is stable for the whole generation,
    // including duplicates. New pages only append to that underlying order.
    let key = move |s: &State, slot: usize| {
        let index = s.browse.order.index(slot).unwrap_or(slot);
        format!("{generation}-{group}-{index}")
    };
    let cell = move |s: &State, slot: usize, size: f32| {
        let b = &s.browse;
        let Some(index) = b.order.index(slot) else {
            return el();
        };
        let Some(g) = b
            .content
            .groups
            .get(group)
            .filter(|_| generation == b.generation)
        else {
            return el();
        };
        let pick = Pick {
            generation,
            revision: b.order.revision,
            group,
            index,
        };
        let item = match &g.rows {
            Rows::Cards(items) => items
                .get(index)
                .map(|item| card(s, item, size, compact, pick)),
            rows => rows
                .tracks()
                .and_then(|v| v.get(index))
                .map(|t| song(s, t, width, pick)),
        }
        .unwrap_or_else(el);
        match &b.order.gap {
            Some(gap) if group == 0 => gap.row(item, slot),
            _ => item,
        }
    };
    if tracks || compact {
        let list = list
            .growth(GrowthSpec::default())
            .virtual_rows(
                n,
                ROW,
                move |s: &State, i| key(s, i).into(),
                move |s: &State, slot| cell(s, slot, 40.),
            )
            .virtual_rows_version(version)
            .virtual_rows_append_only();
        // The first track group is the list itself or the artist's top
        // songs. Video and live shelves still respond to individual hovers.
        if tracks
            && group == 0
            && !matches!(
                s.browse.content.groups[group].name,
                "Videos" | "Live performances"
            )
        {
            prepare::List::Browse.watch(list)
        } else {
            list
        }
    } else {
        let (size, gap) = card_size(s.settings.card_size, width);
        list.gap(gap)
            .virtual_grid(
                n,
                (size, size + 58.),
                move |s: &State, i| key(s, i).into(),
                move |s: &State, slot| cell(s, slot, size),
            )
            .virtual_rows_version(version)
    }
}

fn grouped_hit(t: &Theme, id: &str, label: &str) -> El {
    let target = hit(t, id, label);
    if t.hover_held {
        target
    } else {
        target.hover_group()
    }
}

fn card(s: &State, item: &HomeItem, size: f32, compact: bool, pick: Pick) -> El {
    let t = &s.theme;
    let (image, caption) = match item {
        HomeItem::Album(a) => (
            s.image(a.thumbnail.as_deref(), size),
            data::album_caption(s, pick.index, a),
        ),
        HomeItem::Artist(a) => (
            s.image(a.thumbnail.as_deref(), size).radius(size / 2.),
            s.tr("Artist"),
        ),
        HomeItem::Playlist(p) => (
            s.image(p.thumbnail.as_deref(), size),
            p.author
                .clone()
                .or_else(|| p.views.clone())
                .unwrap_or_else(|| {
                    s.tr(if super::podcast_playlist(&p.id.0) {
                        "Podcast"
                    } else {
                        "Playlist"
                    })
                }),
        ),
        HomeItem::Track(track) => (s.cover(track, size), data::artists(&track.artists)),
    };
    let name = plain(data::card_name(item));
    let details = col().gap(3.).child(title(t, &name, 14.).w_full()).child(
        muted(t, &plain(&caption))
            .w_full()
            .help_when_truncated(&caption),
    );
    let menu = move |s: &mut State| pick.activate(s, Action::Menu);
    let button = grouped_hit(t, "browse-card", &name)
        .help(name.as_ref())
        .on_secondary_press(crate::menus::opener::secondary(menu))
        .on_press(move |s: &mut State| pick.activate(s, Action::Play));
    let mut button = if compact {
        button
            .w_full()
            .h(ROW)
            .px(8.)
            .gap(12.)
            .center_y()
            .child(image)
            .child(details.min_w(0.).grow(1.))
    } else {
        button
            .size(size, size + 58.)
            .center()
            .child(col().w(size).gap(3.).child(image).child(details.w_full()))
    };
    if !s.following() {
        let (x, y) = if compact {
            (8., 8.)
        } else {
            (size - 48., size - 42.)
        };
        let play = s.tr("Play {}").replace("{}", &name);
        let play_key = format!("browse-card-play-{}-{}", pick.group, pick.index);
        button = button.child(
            hit(t, &play_key, &play)
                .on_secondary_press(crate::menus::opener::secondary(menu))
                .absolute(x, y)
                .size(40., 40.)
                .center()
                .radius(if compact && !matches!(item, HomeItem::Artist(_)) {
                    6.
                } else {
                    20.
                })
                .fill(Color::BLACK.alpha(0.7))
                .group_opacity(0., 1.)
                .child(Icon::Play.element(22., Color::WHITE))
                .on_press(move |s: &mut State| pick.activate(s, Action::Cover)),
        );
    }
    super::watch_card(s, button, item)
}

fn song(s: &State, track: &Track, width: f32, pick: Pick) -> El {
    Song::Browse(pick).view(s, track, width)
}

impl Song {
    pub(crate) fn view(self, s: &State, track: &Track, width: f32) -> El {
        let pick = self;
        let t = &s.theme;
        let current = current(s, track);
        let episode = track.video_type == VideoType::Episode
            || matches!(self, Self::Browse(_)) && s.browse.content.podcast;
        let skip = if s.refused.contains(&track.id) {
            Some("This song isn't available.")
        } else if s.following() {
            None
        } else {
            s.filters.why(track).map(|why| match why {
                Filtered::Explicit => "Skipped: explicit",
                Filtered::Artist => "Skipped: you blocked this artist",
            })
        }
        .map(|why| s.tr(why));
        let name = plain(&track.display_title()).into_owned();
        let by = data::artists(&track.artists);
        let caption = plain(&by);
        let mut label = format!("{name} · {caption}");
        if let Some(reason) = &skip {
            label.push_str(" · ");
            label.push_str(reason);
        }
        let (group, mut tile) = self.frame(s, &label, current);
        let narrow = width < 520.;
        let right = if narrow { 100. } else { 156. };
        let seek = matches!(self, Self::Browse(_)) && episode && current && !s.following();
        let show_album = width >= 640.
            && !seek
            && !matches!(s.browse.detail, Some(super::Detail::Album(_)) if s.library() == Page::List);
        let alpha = if skip.is_some() { 0.45 } else { 1. };
        let artist = line(&caption, 12., 400., t.dim.alpha(alpha))
            .h(16.)
            .w_full()
            .help_when_truncated(caption.as_ref());
        let mut details = col()
            .pl(12.)
            .pr(if show_album { 16. } else { 0. })
            .grow(1.)
            .min_w(0.)
            .gap(1.)
            .child(
                title(t, &name, 14.)
                    .h(19.)
                    .w_full()
                    .color(t.text.alpha(alpha))
                    .help_when_truncated(&name),
            );
        if let Some(reason) = skip {
            details = details.child(
                row()
                    .w_full()
                    .h(16.)
                    .child(artist.group_opacity(1., 0.))
                    .child(
                        line(&reason, 12., 400., t.dim)
                            .w_full()
                            .h(16.)
                            .absolute(0., 0.)
                            .group_opacity(0., 1.)
                            .help_when_truncated(&reason),
                    ),
            );
        } else {
            details = details.child(artist);
        }
        tile = tile
            .child(self.cover(s, track, current, &label))
            .child(details);
        // Without a time the heart moves into its slot and the album can use
        // those 48 points. Its left edge stays aligned with all other albums.
        let extra = if !narrow && track.duration.is_none() {
            48.
        } else {
            0.
        };
        if show_album {
            let column = ((width - 60. - right) * 0.38).floor();
            tile = tile.child(album_column(s, track, pick, column + extra, alpha));
        }
        if let Self::Browse(pick) = self
            && seek
        {
            for (id, label, delta) in [
                ("episode-back", "−15 s", -15000),
                ("episode-ahead", "+30 s", 30000),
            ] {
                tile = tile.child(
                    button(t, id, label, false)
                        .on_press(move |s: &mut State| seek_episode(s, pick, delta)),
                );
            }
        }
        let rate = !episode && !s.following();
        let tools_width = right - extra;
        let mut tools = row().w(tools_width).h(ROW);
        if let Some(duration) = track.duration {
            let mut time = track_duration_at(t, duration, 14.).color(t.dim.alpha(alpha));
            if narrow && rate {
                time = time.group_opacity(1., 0.);
            }
            tools = tools.child(
                row()
                    .w(tools_width - 48.)
                    .h(ROW)
                    .justify_end()
                    .center_y()
                    .child(time),
            );
        }
        if rate {
            let liked = crate::menus::rating(s, track) == LikeStatus::Like;
            let liked_list = (s.library() == Page::Library && s.browse.tab == Tab::Liked)
                || matches!(self, Self::Browse(_))
                    && s.browse.content.list_id().is_some_and(|id| {
                        featherplay_ytm::convert::bare_playlist_id(&id.0) == "LM"
                    });
            let keep = liked && !narrow && !liked_list;
            let (action, glyph) = if liked {
                ("Remove like", Icon::Unlike)
            } else {
                ("Like", Icon::Like)
            };
            tools = tools.child(
                tool(t, &self.key("like"), &s.tr(action), &name, glyph)
                    .absolute(if narrow { 10. } else { 16. }, 10.)
                    .group_opacity(f32::from(keep), 1.)
                    .on_press(move |s: &mut State| pick.toggle_like(s)),
            );
        }
        tools = tools.child(self.menu(t, &s.tr("Song menu"), &name, tools_width));
        group.child(tile.child(tools))
    }

    pub(crate) fn menu(self, t: &Theme, label: &str, name: &str, width: f32) -> El {
        tool(t, &self.key("menu"), label, name, Icon::More)
            .absolute(width - 44., 10.)
            .group_opacity(0., 1.)
            .on_press(crate::menus::opener::button(move |s| {
                self.activate(s, Action::Menu)
            }))
    }

    pub(crate) fn frame(self, s: &State, label: &str, current: bool) -> (El, El) {
        let t = &s.theme;
        let pick = self;
        let selectable = match self {
            Self::Browse(p) if playlist(s).is_some() => Some(p),
            _ => None,
        };
        let selected = selectable.is_some_and(|p| crate::playlists::selected(s, p.index));
        let key = match (self, selectable) {
            (_, Some(p)) => format!("playlist-pick-{}", p.index),
            (Self::Browse(_), _) => self.key("row"),
            _ => self.key("play"),
        };
        let mut tile = row()
            .w_full()
            .h(ROW)
            .center_y()
            .radius(10.)
            .pl(8.)
            .role("listitem")
            .label(label)
            .hit()
            .press_fill(t.pressed())
            .on_secondary_press(crate::menus::opener::secondary(move |s| {
                pick.activate(s, Action::Menu)
            }))
            .on_double_press(move |s: &mut State| pick.activate(s, Action::Play));
        if let Some(pick) = selectable {
            tile = tile
                .a11y_selected(selected)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if s.browse.current(pick) {
                        crate::playlists::pick(s, pick.index, pick.revision, tx.mods());
                    }
                });
            tile = crate::playlists::draggable(s, tile, pick.index, pick.revision, ROW);
        }
        tile = tile
            .key(key.clone())
            .focusable(true)
            .focus_ring(2., 2., t.accent)
            .on_key_preview(move |s: &mut State, event, tx| {
                if tx.focused() != Some(&key)
                    || !matches!(
                        (&event.key, event.mods),
                        (Key::Enter, Mods::NONE) | (Key::Down, Mods::ALT)
                    )
                {
                    return false;
                }
                if !tx.key_repeat() {
                    if event.key == Key::Down
                        && selectable.is_some()
                        && crate::playlists::move_key(s, event, tx)
                    {
                        return true;
                    }
                    pick.activate(s, Action::Menu);
                    crate::menus::anchor(s, tx);
                }
                true
            });
        // A descendant button owns its own press. Keep the whole row lit over
        // the cover and tools, but darken just the cover on a cover press.
        let mut group = row().w_full().h(ROW);
        if t.hover_held {
            group = group.hover_passes_below();
            tile = tile.hover_passes_below();
        } else {
            group = motion::row(group.hover_group());
            if !selected {
                tile = tile.group_fill(t.hover);
            }
        }
        if selected {
            tile = tile.fill(t.selected());
        } else if current {
            tile = tile.fill(t.overlay(0.059, 0.039));
        }

        (group, motion::row(prepare::Row::Song(self).watch(tile)))
    }
}

fn day_label(at: u64, today: i64) -> String {
    let day = (at / 86_400) as i64;
    match today - day {
        ..=0 => tr!("Today").into(),
        1 => tr!("Yesterday").into(),
        n @ 2..=6 => trn!("{n} day ago" | "{n} days ago" % n),
        _ => crate::stats::date(day),
    }
}

fn album_column(s: &State, track: &Track, pick: Song, width: f32, alpha: f32) -> El {
    let t = &s.theme;
    let column = row().key("album-column").w(width).h(ROW).center_y();
    // The source index keeps each date with its occurrence through Find and sorting.
    if s.browse.order.sort == PlaylistSort::DateAdded
        && let Song::Browse(p) = pick
        && let Some(group) = s.browse.content.groups.get(p.group)
        && let Rows::Playlist(list) = &group.rows
        && let Some(&Some(at)) = list.added.get(p.index)
    {
        let label = day_label(at, Now::current().today());
        return column.child(
            body(t, &label)
                .max_w(width)
                .color(t.dim.alpha(alpha))
                .help_when_truncated(&label),
        );
    }
    let Some(album) = track.album.as_ref().filter(|a| !a.title.is_empty()) else {
        return column;
    };
    let text = body(t, &album.title)
        .max_w(width)
        .color(t.dim.alpha(alpha))
        .help_when_truncated(&album.title);
    if album.id.0.is_empty() {
        return column.child(text);
    }
    // Keep the whitespace after the title available for picking the row.
    let mut link = target(t, &pick.key("album"), &album.title)
        .role("link")
        .h(24.)
        .max_w(width)
        .on_press(move |s: &mut State| {
            if let Some((_, track)) = pick.item(s)
                && let Some(album) = &track.album
            {
                let id = album.id.clone();
                super::open(s, super::Detail::Album(id));
            }
        });
    if t.hover_held {
        link = link.child(text);
    } else {
        link = link
            .hover_group()
            .child(text.group_color(t.text.alpha(alpha)));
    }
    column.child(link)
}

fn tool(t: &Theme, id: &str, action: &str, name: &str, glyph: Icon) -> El {
    let base = target(t, id, &format!("{action} · {name}"));
    let ink = if glyph == Icon::Unlike { t.text } else { t.dim };
    face(t, base, 18., 0.96, (t.hover, t.pressed()))
        .size(36., 36.)
        .help(t.tooltip(action))
        .child(glyph.element(20., ink).group_color(t.text))
}

impl Song {
    pub(crate) fn cover(self, s: &State, track: &Track, current: bool, label: &str) -> El {
        let pick = self;
        let t = &s.theme;
        let pause = current && s.player.as_ref().is_some_and(|p| p.playing);
        let glyph = if pause { Icon::Pause } else { Icon::Play };
        let action = s.tr(if pause { "Pause" } else { "Play" });
        let mut button = target(
            t,
            &self.key(if matches!(self, Self::Browse(_)) {
                "track"
            } else {
                "cover"
            }),
            &format!("{action} · {label}"),
        )
        .size(40., 40.)
        .radius(4.)
        .press_group()
        .on_press(move |s: &mut State| pick.activate(s, Action::Cover))
        .on_secondary_press(crate::menus::opener::secondary(move |s| {
            pick.activate(s, Action::Menu)
        }))
        .child(s.cover(track, 40.).radius(4.));
        if !t.hover_held {
            button = button.hover_group();
        }
        let mut veil = row()
            .absolute(0., 0.)
            .size(40., 40.)
            .radius(4.)
            .center()
            .group_press()
            .press_fill(Color::BLACK.alpha(224. / 255.));
        let mut icon = glyph.element(20., Color::WHITE);
        if current {
            veil = veil
                .fill(Color::BLACK.alpha(209. / 255.))
                .child(crate::queue::cover_mark(s).group_opacity(1., 0.));
            icon = icon.absolute(10., 10.).group_opacity(0., 1.);
        } else {
            veil = veil
                .fill(Color::BLACK.alpha(166. / 255.))
                .group_opacity(0., 1.);
        }
        motion::row(prepare::Row::Song(self).press(button)).child(motion::row(veil).child(icon))
    }
}

fn seek_episode(s: &mut State, pick: Pick, delta: i64) {
    if !s.browse.current(pick) || s.following() {
        return;
    }
    let Some(track) = s
        .browse
        .content
        .groups
        .get(pick.group)
        .and_then(|g| g.rows.tracks())
        .and_then(|v| v.get(pick.index))
    else {
        return;
    };
    if s.current().is_some_and(|c| c.id == track.id) {
        s.seek_by(delta);
    }
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use rune::{Cx, Env, Runtime, tooling::HeadlessScopeGuard};

    fn first_song(s: &State, _: &mut Cx<State>) -> El {
        let track = &playlist(s).unwrap().tracks[0];
        let pick = Pick {
            generation: s.browse.generation,
            revision: s.browse.order.revision,
            group: 0,
            index: 0,
        };
        col().w(796.).child(song(s, track, 796., pick))
    }

    #[test]
    fn date_added_replaces_only_the_dated_album_links() {
        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("playlist", true).unwrap();
        s.settings.queue_open = false;
        s.browse
            .edit_order(|p| {
                p.added = vec![None; p.tracks.len()];
                p.added[1] = Some(86_400);
                Some(())
            })
            .unwrap();
        s.browse.content.dated = true;
        let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        assert!(rt.find("browse-album-0-1").is_some());
        rt.click("browse-sort");
        rt.click("order-DateAdded");
        assert_eq!(rt.state.browse.order.index(0), Some(1));
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("2 January"))
        );
        assert!(rt.find("browse-album-0-1").is_none());
        assert!(rt.find("browse-album-0-0").is_some());
    }

    #[test]
    fn song_row_enter_opens_the_playlist_menu_without_selecting() {
        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("long-playlist", true).unwrap();
        let mut rt = crate::shell::app(s).headless_runtime((1280., 900.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt.update(|_, tx| tx.focus("playlist-pick-0", true));
        rt.frame(0.);
        assert_eq!(rt.presented_focus_key(), Some("playlist-pick-0"));
        rt.key(Key::Enter.into());
        rt.key_up(Key::Enter.into());
        rt.frame(0.);
        assert!(crate::menus::song_open(&rt.state));
        assert!(!crate::playlists::selected(&rt.state, 0));
    }

    fn song_gestures(page: &str) {
        use crate::browse::tests::wait_for;
        use featherplay_controller::controller::{Action, QueueAction, TogetherPhase, UiEvent};

        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start(page, true).unwrap();
        let mut rt = crate::shell::app(s).headless_runtime((1280., 1280.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        if page == "stats" {
            // The first morning of a month can have no plays yet.
            wait_for(&mut rt, "periods", |rt| rt.find("stats-all").is_some());
            rt.click("stats-all");
        }
        let key = format!("{page}-play-1");
        wait_for(&mut rt, &key, |rt| rt.find(&key).is_some());
        let [left, y, _, h] = rt.presented(&key).unwrap().0;
        let (x, y) = (left + 130., y + h / 2.);
        let mut actions = rt.state.transport.capture_actions();
        let mut edits = std::iter::from_fn(|| actions.try_recv().ok()).filter(|a| {
            matches!(
                a,
                Action::QueueFrom(..) | Action::RateFrom(..) | Action::Toggle
            )
        });
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
        assert!(edits.next().is_none(), "a title click changed playback");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.);
        let Some(Action::QueueFrom(
            QueueAction::PlayFrom {
                tracks, start: 1, ..
            },
            ..,
        )) = edits.next()
        else {
            panic!("double-click should play from the second song");
        };
        if page == "history" {
            rt.click("history-like-1");
            assert!(matches!(edits.next(), Some(Action::RateFrom(id, ..)) if id == tracks[1].id));
        }
        let cover = format!("{page}-cover-1");
        rt.click(&cover);
        assert!(matches!(
            edits.next(),
            Some(Action::QueueFrom(
                QueueAction::PlayFrom { start: 1, .. },
                ..
            ))
        ));
        let mut player = rt.state.player.clone().unwrap();
        player.current = Some(tracks[1].clone());
        rt.update(|s, _| s.event(UiEvent::Player(player.clone())));
        rt.frame(0.);
        rt.click(&cover);
        assert!(matches!(edits.next(), Some(Action::Toggle)));
        let (x, y) = rt.find(&cover).unwrap();
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(0.);
        assert!(crate::menus::song_open(&rt.state));
        rt.key(Key::Escape.into());
        rt.key_up(Key::Escape.into());
        rt.update(|s, _| {
            s.event(UiEvent::Together(Some(crate::rooms::tests::room(
                false,
                TogetherPhase::Open,
            ))))
        });
        rt.frame(0.);
        rt.click(&format!("{page}-cover-0"));
        assert!(rt.find("room-details").is_some());
        assert!(edits.next().is_none());
        rt.state.transport.restore_actions();
    }

    #[test]
    fn song_row_history_gestures() {
        song_gestures("history");
    }

    #[test]
    fn song_row_top_songs_gestures() {
        song_gestures("stats");
    }

    #[test]
    fn playlist_hover_reveals_tools_and_only_a_cover_hover_veils_the_art() {
        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("long-playlist", true).unwrap();
        let mut rt = Runtime::new(s, first_song, (796., ROW), Env::new(true, 1.));
        rt.frame(0.);
        let row = "playlist-pick-0";
        let (x, y) = rt.find(row).unwrap();
        let (cover, _) = rt.find("browse-track-0-0").unwrap();
        assert_eq!(cover, 28.);
        assert_eq!(rt.find("browse-like-0-0").unwrap().0, 674.);
        assert_eq!(rt.find("browse-menu-0-0").unwrap().0, 770.);
        let alpha = |rt: &Runtime<State>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(row))
                .and_then(|e| e.effective_fill)
                .map_or(0., |c| c.a)
        };
        let menu = |rt: &Runtime<State>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("browse-menu-0-0"))
                .unwrap()
                .opacity
        };
        let veil = |rt: &Runtime<State>| {
            rt.elements()
                .into_iter()
                .find(|e| (e.fill.a - 166. / 255.).abs() < 0.001)
                .unwrap()
        };
        assert_eq!(menu(&rt), 0.);
        rt.pointer_move(x, y);
        rt.frame(0.);
        rt.frame(0.05);
        assert!((0.5..1.).contains(&menu(&rt)));
        rt.frame(0.06);
        assert!((alpha(&rt) - 0.09).abs() < 0.005);
        assert_eq!(veil(&rt).opacity, 0.);
        let (like_x, like_y) = rt.find("browse-like-0-0").unwrap();
        let mut writes = rt.state.transport.capture_actions();
        for _ in 0..2 {
            rt.pointer_down(like_x, like_y);
            rt.pointer_up(like_x, like_y);
        }
        rt.frame(0.);
        rt.state.transport.restore_actions();
        let mut ratings = std::iter::from_fn(|| writes.try_recv().ok()).filter_map(|a| match a {
            featherplay_controller::controller::Action::RateFrom(_, status, _) => Some(status),
            _ => None,
        });
        let first = ratings.next().expect("first row press");
        assert_ne!(first, ratings.next().expect("second row press"));
        assert_eq!(ratings.next(), None);
        rt.pointer_move(cover, y);
        rt.frame(0.);
        rt.frame(0.11);
        assert_eq!(menu(&rt), 1.);
        assert_eq!(veil(&rt).opacity, 1.);
        rt.pointer_down(cover, y);
        rt.frame(0.);
        rt.frame(0.11);
        assert!((veil(&rt).effective_fill.unwrap().a - 224. / 255.).abs() < 0.005);
        assert!((alpha(&rt) - 0.09).abs() < 0.005);
        rt.pointer_up(x, y);
        rt.pointer_leave();
        rt.frame(0.);
        rt.frame(0.11);
        assert_eq!(menu(&rt), 0.);
        assert!(!crate::playlists::selected(&rt.state, 0));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(0.);
        rt.frame(0.11);
        assert!((alpha(&rt) - 0.2).abs() < 0.005);
        rt.pointer_up(x, y);
        rt.frame(0.);
        assert!(crate::playlists::selected(&rt.state, 0));
    }

    #[test]
    fn select_all_is_scoped_to_the_current_filter_and_escape_clears_the_selection_once() {
        use crate::playlists::{retain_visible, selected, selection_key};
        use rune::{Key, KeyEvent, Mods};

        let mut s = crate::probe::start("long-playlist", true).unwrap();
        let all = KeyEvent {
            key: Key::Command('a'),
            mods: Mods::CMD,
        };
        let escape = Key::Escape.into();
        s.browse.order.shown = Some(vec![5, 2, 1]);
        assert!(selection_key(&mut s, &all));
        assert!(selected(&s, 5) && selected(&s, 2) && !selected(&s, 0));
        s.browse.order.shown = Some(vec![2]);
        retain_visible(&mut s);
        s.browse.order.shown = None;
        assert!(!selected(&s, 5) && selected(&s, 2));
        assert!(selection_key(&mut s, &escape));
        assert!(!selection_key(&mut s, &escape));
    }
}
