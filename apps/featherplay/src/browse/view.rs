use featherplay_controller::controller::{AccountAction, Action as PlayerAction, Change};
use featherplay_controller::link::{self, Link};
use featherplay_core::text::plain;
use featherplay_core::{tr, trn};
use featherplay_store::CardSize;
use rune::{
    Align, Color, Cursor, Cx, El, Family, Key, KeyEvent, SelectionStyle, TextStyle, Tx, col, el,
    row, text_input,
};

use super::data::Toggle;
use super::{
    Action, ApiError, Detail, Page, Pick, PlaylistSort, SearchFilter, SortDirection, Source, State,
    Tab, enter, open, playlist, refresh, rows,
};
use crate::menus;
use crate::ui::{
    Icon, body, button, chip, hit, icon_button, motion, muted, scroll, section, title,
};

mod collection;
mod sort;
pub(crate) use sort::close as close_sort;

fn empty_groups(s: &State) -> bool {
    s.browse
        .content
        .groups
        .iter()
        .all(|g| g.rows.len() == 0 && g.more.is_none())
}

pub(crate) fn can_find(s: &State) -> bool {
    (s.library() == Page::Library && (s.signed_in || !empty_groups(s)))
        || (s.library() == Page::List && s.browse.content.list_id().is_some() && !empty_groups(s))
}

pub(crate) fn view(s: &State, _cx: &mut Cx<State>, width: f32, gutter: f32) -> El {
    let b = &s.browse;
    let t = &s.theme;
    let mut page = col().w_full().grow(1.).min_h(0.);
    match s.library() {
        Page::Library => {
            page = page.pt(22.).child(title(t, &s.tr("Library"), 40.).h(48.));
            if can_find(s) {
                page = page
                    .child(library_tabs(s, width).pt(16.))
                    .child(find(s, width).pt(8.));
            }
        }
        Page::Search => {
            page = page.pt(22.);
            let Some((query, filter)) = &b.search else {
                return page
                    .child(title(t, &s.tr("Search"), 40.))
                    .child(muted(t, &s.tr("Search songs, albums, artists, playlists")));
            };
            let link = matches!(link::parse(query), Some(Link::Track(_)));
            let label = if link {
                s.tr("Song from a link")
            } else {
                tr!("“{}”", query)
            };
            page = page
                .child(
                    title(t, &s.tr(if link { "Search" } else { "Results for" }), 12.)
                        .color(t.dim)
                        .h(20.),
                )
                .child(
                    title(t, &label, 40.)
                        .h(48.)
                        .w_full()
                        .help_when_truncated(&label),
                );
            if !link {
                page = page.child(search_tabs(s, *filter).pt(16.));
            }
        }
        _ => {}
    }
    page = page.child(results(s, width, gutter));
    if b.order.sort_open && can_find(s) {
        page = page.portal("home-popup", sort::menu(s));
    }
    page
}

pub(crate) fn collection_open(s: &State) -> bool {
    s.library() == Page::List
        && matches!(
            s.browse.detail,
            Some(Detail::Playlist(_) | Detail::Album(_))
        )
}

fn wash_opacity(s: &State) -> &rune::Live<f32> {
    s.browse.wash_opacity.get_or_init(|| rune::Live::new(1.))
}

// The draggable title bar sits outside the scrolling content. Fade the
// continuation of the cover wash without rebuilding the page as it scrolls.
pub(crate) fn top_wash(s: &State, x: f32, width: f32) -> Option<El> {
    if !collection_open(s) {
        return None;
    }
    let tint = collection::tint(s)?;
    Some(
        el().key("collection-wash")
            .absolute(x, 0.)
            .size(width, crate::chrome::HEIGHT)
            .gradient(tint, collection::below_bar(tint))
            .live_opacity(wash_opacity(s))
            .a11y_hidden(),
    )
}

fn results(s: &State, width: f32, gutter: f32) -> El {
    let b = &s.browse;
    let data = &b.content;
    let t = &s.theme;
    let collection = collection_open(s);
    // Let wheel gestures start in either gutter. Keep row highlights eight
    // points wider than the cover and text column on both sides.
    // Collection rows travel all the way to the bar. Keep the final
    // clearance inside the scrollable content, beyond the last row.
    // Selected rows can scroll past the floating controls, including the last song.
    let underlap = if collection { 10. } else { 0. }
        + if collection && crate::playlists::has_picks(s) {
            64.
        } else {
            0.
        };
    let mut page = scroll(&format!("browse-{}", b.visit))
        .w(width + 2. * gutter)
        .mx(-gutter)
        .px(gutter)
        .scroll_margin(underlap)
        .pb(14. + underlap)
        .gap(if collection { 16. } else { 14. });
    if s.library() == Page::Library {
        let grid = !matches!(b.tab, Tab::Liked | Tab::Songs) && !s.settings.library_list_view;
        page = page.mt(8.).pt(if grid { 24. } else { 16. });
    } else if s.library() == Page::Search {
        page = page.pt(16.);
    }
    if s.library() == Page::List {
        if collection {
            let opacity = wash_opacity(s).clone();
            page = page.mt(-10.).pt(32.).chain_scroll_offset(move |pos| {
                opacity.set(1. - (pos.offset[1] / crate::chrome::HEIGHT).clamp(0., 1.));
            });
            // Toggling off the last pick can leave a Shift-click anchor.
            if playlist(s).is_some() {
                page = page.on_background_press(crate::playlists::clear_selection);
            }
            if !data.title.is_empty() || data.cover.is_some() || !data.groups.is_empty() {
                page = page.child(collection::header(s, width, gutter).mb(16.));
            }
        } else if let Some(Detail::Releases(d)) = &b.detail {
            page = page
                .child(muted(t, &plain(&d.artist)))
                .child(title(t, &s.tr(d.title()), 40.).h(48.));
            let mut bar = tabs();
            let generation = b.generation;
            for (i, (kind, _)) in d.kinds.iter().enumerate() {
                bar = bar.child(
                    chip(
                        t,
                        &format!("release-{i}"),
                        &s.tr(kind),
                        d.selected == i,
                        14.,
                    )
                    .on_press(move |s: &mut State| select_release(s, generation, i)),
                );
            }
            let sorts = data.release_sorts();
            for (i, sort) in sorts.iter().enumerate() {
                let index = d.kinds.len() + i;
                let name = if sorts.len() == 4 {
                    s.tr([
                        "Default",
                        /* tr */ "Newest",
                        /* tr */ "Most popular",
                        "A to Z",
                    ][i])
                } else {
                    plain(&sort.title).into_owned()
                };
                bar = bar.child(
                    button(t, &format!("release-{index}"), &name, sort.selected)
                        .on_press(move |s: &mut State| select_release(s, generation, index)),
                );
            }
            page = page.child(bar);
        } else if !data.title.is_empty() || data.cover.is_some() {
            page = page.child(header(s, width));
        }
    }

    if b.task.is_some() {
        if empty_groups(s) && matches!(s.library(), Page::Search | Page::Library) {
            return page.child(loading(s, width));
        }
        if s.library() != Page::Library && (!collection || empty_groups(s)) {
            page = page.child(muted(t, &s.tr("Loading")));
        }
    } else if b.error.is_some() || data.partial {
        page = page.child(failure(s));
    }
    if empty_groups(s) {
        if b.task.is_none() && b.error.is_none() && !data.partial {
            if s.library() == Page::Search {
                let link =
                    super::query(s).is_some_and(|q| matches!(link::parse(q), Some(Link::Track(_))));
                let heading = if link {
                    s.tr("No song at this link")
                } else {
                    empty(s)
                };
                let detail = if link {
                    /* tr */
                    "It may be private or removed. Try searching for its title."
                } else {
                    /* tr */
                    "Check the spelling or try another filter."
                };
                return page
                    .child(section(t, &heading).w_full().help_when_truncated(&heading))
                    .child(body(t, &s.tr(detail)));
            }
            page = page.child(section(t, &empty(s)));
        }
        return page;
    }
    if data.list_id().is_some() {
        page = page.child(find(s, width));
    }
    if b.order.shown.as_ref().is_some_and(Vec::is_empty) {
        if s.library() == Page::List {
            let message = if data.podcast {
                tr!("No episodes match “{}”", plain(&b.order.find.text))
            } else {
                tr!("No songs match “{}”", plain(&b.order.find.text))
            };
            return page.child(
                body(t, &message)
                    .color(t.dim)
                    .mt(8.)
                    .help_when_truncated(&message),
            );
        }
        return page.child(muted(t, &s.tr("No matches")));
    }
    for (i, g) in data.groups.iter().enumerate() {
        let n = b
            .order
            .shown
            .as_ref()
            .map_or_else(|| g.rows.len(), Vec::len);
        let tracks = g.rows.tracks().is_some();
        let show_play = tracks && n != 0 && s.library() == Page::List && !collection;
        if !g.name.is_empty() || show_play || g.more.is_some() {
            let mut bar = row().w_full().center_y().gap(10.);
            if !g.name.is_empty() {
                bar = bar.child(section(t, &s.tr(g.name)).shrink().min_w(0.));
            }
            if show_play {
                let first = Pick {
                    generation: b.generation,
                    revision: b.order.revision,
                    group: i,
                    index: b.order.index(0).unwrap_or_default(),
                };
                let count = if data.podcast {
                    trn!("{n} episode" | "{n} episodes" % n)
                } else {
                    trn!("{n} song" | "{n} songs" % n)
                };
                bar = bar.child(muted(t, &count).min_w(0.).grow(1.)).child(
                    button(t, &format!("browse-play-{i}"), &s.tr("Play"), i == 0)
                        .on_press(move |s: &mut State| first.activate(s, Action::Play)),
                );
            }
            if let Some(more) = g.more.clone() {
                bar = bar.child(
                    button(t, &format!("browse-more-{i}"), &s.tr("Show all"), false)
                        .on_press(move |s: &mut State| open(s, more.clone())),
                );
            }
            page = page.child(bar);
        }
        if n != 0 {
            let inset = if tracks || s.library() == Page::Library && s.settings.library_list_view {
                8.
            } else {
                0.
            };
            let span = width + 2. * inset;
            page = page.child(rows::list(s, i, n, tracks, span).w(span).mx(-inset));
        }
    }
    page
}

fn select_release(s: &mut State, generation: u64, index: usize) {
    let b = &mut s.browse;
    let Some(Detail::Releases(d)) = &mut b.detail else {
        return;
    };
    if b.generation != generation {
        return;
    }
    if index < d.kinds.len() {
        if index == d.selected {
            return;
        }
        let d = std::sync::Arc::make_mut(d);
        d.selected = index;
        d.sort = None;
    } else {
        let sort = &b.content.release_sorts()[index - d.kinds.len()];
        if sort.selected || d.target() == &sort.target {
            return;
        }
        std::sync::Arc::make_mut(d).sort = Some(sort.target.clone());
    }
    s.clear_forward();
    enter(s, Page::List);
}

fn header(s: &State, width: f32) -> El {
    let t = &s.theme;
    let data = &s.browse.content;
    let mut head = row().w_full().center_y().gap(16.);
    if let Some(url) = data.cover.as_deref() {
        head = head.child(s.image(Some(url), if width < 480. { 72. } else { 108. }));
    }
    let kind = if data.podcast { "Podcast" } else { "Artist" };
    let name = plain(&data.title);
    let mut info = col()
        .min_w(0.)
        .grow(1.)
        .shrink()
        .gap(3.)
        .child(muted(t, &s.tr(kind)))
        .child(title(t, &name, if width < 480. { 22. } else { 28. }).help(name.as_ref()));
    if !data.subtitle.is_empty() {
        info = info.child(body(t, &plain(&data.subtitle)));
    }
    if let Some((kind, id)) = &data.stats
        && let Some(line) = crate::stats::counts_line(s, *kind, id)
    {
        info = info.child(muted(t, &line));
    }
    if data.saving {
        info = info.child(muted(t, &s.tr("Loading")));
    } else if let Some(toggle) = &data.toggle {
        let label = match toggle {
            Toggle::Album(_, true) => "Remove from library",
            Toggle::Album(_, false) => "Save to library",
            Toggle::Artist(_, true) => "Unsubscribe",
            Toggle::Artist(_, false) => "Subscribe",
        };
        let generation = s.browse.generation;
        info = info.child(
            row().child(
                button(t, "browse-save", &s.tr(label), false)
                    .on_press(move |s: &mut State| toggle_saved(s, generation)),
            ),
        );
    }
    head.child(info)
}

fn toggle_saved(s: &mut State, generation: u64) {
    let b = &s.browse;
    if b.generation != generation || b.content.saving {
        return;
    }
    let (Some(source), Some(toggle)) = (b.source.clone(), b.content.toggle.clone()) else {
        return;
    };
    let reason = match &toggle {
        Toggle::Album(..) => "Sign in to save albums to your library",
        Toggle::Artist(..) => "Sign in to subscribe to artists",
    };
    if !menus::account(s, &source, reason) {
        return;
    }
    s.browse.content.saving = true;
    menus::request(
        s,
        source,
        move |src| async move {
            match toggle {
                Toggle::Artist(id, on) => src.subscribe(&id, !on).await,
                Toggle::Album(id, false) => src.save_to_library(&id).await,
                Toggle::Album(id, true) => src.remove_playlist_from_library(&id).await,
            }
        },
        move |s, result| {
            if s.browse.generation != generation {
                return;
            }
            let data = &mut s.browse.content;
            data.saving = false;
            let Some(toggle) = &mut data.toggle else {
                return;
            };
            if let Err(error) = result {
                let message = match toggle {
                    Toggle::Album(_, true) => tr!("Couldn't remove {}.", data.title),
                    Toggle::Album(_, false) => tr!("Couldn't save {}.", data.title),
                    Toggle::Artist(_, true) => tr!("Couldn't unsubscribe from {}.", data.title),
                    Toggle::Artist(_, false) => tr!("Couldn't subscribe to {}.", data.title),
                };
                if matches!(error, ApiError::AuthExpired | ApiError::SignInRequired) {
                    s.notice(tr!("{} Sign in again, then try once more.", message));
                } else {
                    s.notice(message);
                }
            } else {
                let (Toggle::Album(_, on) | Toggle::Artist(_, on)) = toggle;
                *on = !*on;
            }
        },
    );
}

fn loading(s: &State, width: f32) -> El {
    let placeholder = |w, h| el().size(w, h).radius(5.).fill(s.theme.raised);
    let mut list = col().w_full().role("status").label(s.tr("Loading"));
    let grid = if s.library() == Page::Search {
        matches!(
            s.browse.search,
            Some((
                _,
                SearchFilter::Albums | SearchFilter::Artists | SearchFilter::Playlists
            ))
        )
    } else {
        !matches!(s.browse.tab, Tab::Liked | Tab::Songs) && !s.settings.library_list_view
    };
    if grid {
        let (size, gap) = rows::card_size(s.settings.card_size, width);
        let mut cards = row().gap(gap).a11y_hidden();
        for _ in 0..((width + gap) / (size + gap)).floor() as usize {
            cards = cards.child(
                col()
                    .gap(10.)
                    .child(placeholder(size, size))
                    .child(placeholder(size * 0.7, 12.)),
            );
        }
        return list.child(cards);
    }
    for i in 0..8 {
        let w = width * [0.26, 0.2, 0.32][i % 3];
        list = list.child(
            row()
                .h(56.)
                .gap(12.)
                .px(8.)
                .center_y()
                .a11y_hidden()
                .child(placeholder(40., 40.))
                .child(
                    col()
                        .gap(7.)
                        .child(placeholder(w, 12.))
                        .child(placeholder(w * 0.65, 10.)),
                ),
        );
    }
    list
}

fn tabs() -> El {
    row().w_full().flex_wrap().center_y().gap(8.)
}

fn library_tabs(s: &State, width: f32) -> El {
    let gap = if width < 480. { 4. } else { 8. };
    let mut bar = row().w_full().center_y().gap(gap);
    let new_playlist = s.signed_in && s.browse.tab == Tab::Playlists;
    let compact = width < 580.;
    let room = width
        - if new_playlist {
            if compact { 44. } else { 160. }
        } else {
            0.
        };
    let pad = ((room - 272. - 5. * gap) / 12.).clamp(gap, 18.);
    for (tab, label, id) in [
        (Tab::Liked, "Liked", "library-liked"),
        (Tab::Songs, "Songs", "library-songs"),
        (Tab::Playlists, "Playlists", "library-playlists"),
        (Tab::Albums, "Albums", "library-albums"),
        (Tab::Artists, "Artists", "library-artists"),
        (Tab::Podcasts, "Podcasts", "library-podcasts"),
    ] {
        bar = bar.child(
            chip(&s.theme, id, &s.tr(label), tab == s.browse.tab, pad)
                .min_w(0.)
                .on_press(move |s: &mut State| super::select_library(s, tab)),
        );
    }
    if new_playlist {
        let label = s.tr("New playlist");
        let create = if compact {
            icon_button(&s.theme, "library-create", &label, Icon::Plus, true)
                .size(36., 36.)
                .radius(18.)
        } else {
            collection::pill(&s.theme, "library-create", &label, Icon::Plus, false)
                .h(36.)
                .radius(18.)
        };
        bar = bar
            .child(el().grow(1.))
            .child(create.on_press(crate::playlists::create));
    }
    bar
}

fn search_tabs(s: &State, selected: SearchFilter) -> El {
    let mut bar = tabs();
    for (filter, label, id) in [
        (SearchFilter::Songs, "Songs", "search-songs"),
        (SearchFilter::Videos, "Videos", "search-videos"),
        (SearchFilter::Albums, "Albums", "search-albums"),
        (SearchFilter::Artists, "Artists", "search-artists"),
        (SearchFilter::Playlists, "Playlists", "search-playlists"),
    ] {
        bar = bar.child(
            chip(&s.theme, id, &s.tr(label), filter == selected, 18.)
                .on_press(move |s: &mut State| super::select_filter(s, filter)),
        );
    }
    bar
}

fn reorder(s: &mut State) {
    s.browse.reorder();
    crate::playlists::retain_visible(s);
}

fn clear_filter(s: &mut State, tx: &mut Tx) {
    s.browse.order.find.clear();
    reorder(s);
    tx.focus("browse-find", false);
}

fn pick_view(s: &mut State, size: Option<CardSize>) {
    if let Some(size) = size
        && s.settings.card_size != size
    {
        if !s.send(PlayerAction::Account(AccountAction::Set(Change::CardSize(
            size,
        )))) {
            return;
        }
        s.settings.card_size = size;
    }
    let list = size.is_none();
    if list != s.settings.library_list_view
        && s.send(PlayerAction::Account(AccountAction::Set(
            Change::LibraryListView(list),
        )))
    {
        s.settings.library_list_view = list;
    }
}

fn card_view(s: &State) -> El {
    const VIEWS: [(Option<CardSize>, &str); 4] = [
        (None, /* tr */ "List"),
        (Some(CardSize::Compact), /* tr */ "Compact"),
        (Some(CardSize::Standard), "Standard"),
        (Some(CardSize::Large), "Large"),
    ];
    static GLYPHS: [rune::Icon; 4] = [
        rune::Icon {
            name: "featherplay-list-rows",
            view: 24.,
            body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M6 4.5 H8 A1.5 1.5 0 0 1 9.5 6 V8 A1.5 1.5 0 0 1 8 9.5 H6 A1.5 1.5 0 0 1 4.5 8 V6 A1.5 1.5 0 0 1 6 4.5 Z M12.5 7 H19.5 M6 14.5 H8 A1.5 1.5 0 0 1 9.5 16 V18 A1.5 1.5 0 0 1 8 19.5 H6 A1.5 1.5 0 0 1 4.5 18 V16 A1.5 1.5 0 0 1 6 14.5 Z M12.5 17 H19.5"/>"#,
        },
        rune::Icon {
            name: "featherplay-grid-compact",
            view: 24.,
            body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M6 4.5 H18 A1.5 1.5 0 0 1 19.5 6 V18 A1.5 1.5 0 0 1 18 19.5 H6 A1.5 1.5 0 0 1 4.5 18 V6 A1.5 1.5 0 0 1 6 4.5 Z M9.5 4.5 V19.5 M14.5 4.5 V19.5 M4.5 9.5 H19.5 M4.5 14.5 H19.5"/>"#,
        },
        rune::Icon {
            name: "featherplay-grid-standard",
            view: 24.,
            body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M6 4.5 H18 A1.5 1.5 0 0 1 19.5 6 V18 A1.5 1.5 0 0 1 18 19.5 H6 A1.5 1.5 0 0 1 4.5 18 V6 A1.5 1.5 0 0 1 6 4.5 Z M12 4.5 V19.5 M4.5 12 H19.5"/>"#,
        },
        rune::Icon {
            name: "featherplay-grid-large",
            view: 24.,
            body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M6 4.5 H18 A1.5 1.5 0 0 1 19.5 6 V18 A1.5 1.5 0 0 1 18 19.5 H6 A1.5 1.5 0 0 1 4.5 18 V6 A1.5 1.5 0 0 1 6 4.5 Z M12 4.5 V19.5"/>"#,
        },
    ];
    let t = &s.theme;
    let active = (!s.settings.library_list_view).then_some(s.settings.card_size);
    let at = VIEWS.iter().position(|v| v.0 == active).unwrap_or_default();
    let mut bar = row()
        .size(140., 36.)
        .padding(3.)
        .gap(2.)
        .radius(18.)
        .fill(Color::BLACK.alpha(if t.dark { 0.22 } else { 0.047 }))
        .border(1., t.border)
        .role("tablist")
        .focus_group()
        .focus_group_axis(rune::FocusGroupAxis::Horizontal)
        .focus_group_active(format!("library-view-{}", VIEWS[at].1))
        .on_focus_group_move(|s: &mut State, moved, _| {
            if let Some(&(size, _)) = VIEWS.get(moved.index) {
                pick_view(s, size);
            }
        })
        .child(motion::moves(
            "library view",
            el().key("library-view-pill")
                .absolute(3., 3.)
                .size(32., 30.)
                .radius(15.)
                .fill(if t.themed {
                    t.active
                } else {
                    Color::WHITE.alpha(if t.dark { 0.14 } else { 1. })
                })
                .border(1., t.overlay(0.11, 0.078))
                .offset(at as f32 * 34., 0.)
                .offset_motion(rune::Curve::tween(
                    0.24,
                    rune::Easing::cubic(0.22, 1.25, 0.36, 1.),
                ))
                .a11y_hidden(),
        ));
    for (i, (size, label)) in VIEWS.iter().copied().enumerate() {
        let name = s.tr(label);
        let ink = if i == at { t.text } else { t.dim };
        bar = bar.child(
            motion::press(hit(t, &format!("library-view-{label}"), &name), 0.96)
                .size(32., 30.)
                .role("tab")
                .center()
                .radius(15.)
                .help(t.tooltip(&name))
                .a11y_selected(i == at)
                .child(rune::icon(&GLYPHS[i], 16.).color(ink))
                .on_press(move |s: &mut State| pick_view(s, size)),
        );
    }
    bar
}

fn find(s: &State, width: f32) -> El {
    let b = &s.browse;
    let t = &s.theme;
    let label = s.tr(match s.library() {
        Page::List if b.content.podcast => "Find an episode",
        Page::List => "Find in playlist",
        _ => match b.tab {
            Tab::Liked | Tab::Songs => "Filter songs by title",
            Tab::Albums => "Filter albums by title",
            Tab::Playlists => "Filter playlists by title",
            Tab::Artists => "Filter artists by name",
            Tab::Podcasts => "Filter podcasts by title",
        },
    });
    let style = TextStyle::new(14., 400.)
        .family(Family::Named(if cfg!(windows) {
            "Segoe UI Variable Text"
        } else {
            "Inter"
        }))
        .lh(21.);
    let quiet = if t.themed {
        t.dim
    } else {
        Color::srgb(if t.dark { 0x909090 } else { 0x6B6B6B })
    };
    let field = text_input(&b.order.find, style)
        .key("browse-find")
        .label(label.as_str())
        .single_line()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .h(36.)
        .align_y(Align::Center)
        .no_focus_ring()
        .selection_style(
            SelectionStyle::new(t.solid)
                .ink(t.on_solid)
                .inactive(t.solid, Some(t.on_solid)),
        )
        .color(t.text)
        .placeholder(format!(" {label}"), quiet)
        .on_focus_change(|_: &mut State, focused, tx| {
            if focused {
                tx.scroll_into_view("browse-find");
            }
        })
        .on_edit(|s: &mut State| &mut s.browse.order.find)
        .on_input_change(|s: &mut State, _| reorder(s))
        .on_input_key(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
            if event.key != Key::Escape
                || !event.mods.is_empty()
                || s.browse.order.find.is_composing()
            {
                return false;
            }
            if s.browse.order.find.text.is_empty() {
                tx.blur();
            } else {
                clear_filter(s, tx);
            }
            true
        });
    let focused = b.order.find.focused;
    let edge = if t.high_contrast {
        t.border
    } else {
        t.overlay(0.122, 0.102)
    };
    let mut rim = el()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .radius(18.)
        .border(1., edge);
    let mut glyph = Icon::Search.element(16., quiet);
    if focused {
        rim = rim.border(1.5, t.accent);
        glyph = glyph.color(t.text);
    } else if !t.hover_held {
        rim = rim.group_border(if t.high_contrast {
            t.text
        } else {
            t.overlay(0.251, 0.22)
        });
        glyph = glyph.group_color(t.dim);
    }
    let response = motion::fade(motion::HOVER);
    let mut input = row()
        .center_y()
        .h(36.)
        .pl(12.)
        .pr(4.)
        .gap(8.)
        .radius(18.)
        .hover_group_pointer()
        .hover_motion(response, response)
        .focus_within_ring(2., 0., t.accent.alpha(0.32))
        .fill(if t.themed || !t.dark {
            t.raised
        } else {
            Color::srgb(0x262626)
        })
        .grow(1.)
        .min_w(0.)
        .shrink()
        .cursor(Cursor::Text)
        .preserve_focus_on_press(true)
        .on_press(|_: &mut State, tx: &mut Tx| tx.focus("browse-find", false))
        .role("group")
        .focusable(false)
        .child(rim)
        .child(glyph)
        .child(field);
    if !b.order.find.text.is_empty() {
        if s.library() == Page::List
            && let Some(indices) = &b.order.shown
            && let Some(group) = b.content.groups.first()
        {
            input = input.child(muted(t, &tr!("{} of {}", indices.len(), group.rows.len())));
        }
        input = input.child(
            icon_button(t, "browse-clear", &s.tr("Clear filter"), Icon::Close, false)
                .size(28., 28.)
                .radius(14.)
                .preserve_focus_on_press(true)
                .on_press(clear_filter),
        );
    }
    let cards = s.library() == Page::Library && !matches!(b.tab, Tab::Liked | Tab::Songs);
    let mut bar = row()
        .w_full()
        .center_y()
        .gap(8.)
        .child(input)
        .child(sort::button(s, width - if cards { 148. } else { 0. }));
    if cards {
        bar = bar.child(card_view(s));
    }
    bar
}

fn failure(s: &State) -> El {
    let t = &s.theme;
    let error = s.browse.error.as_ref();
    let msg = match error {
        Some(ApiError::SignInRequired) if s.library() == Page::Library => {
            "Sign in to see your library"
        }
        Some(ApiError::SignInRequired) => "Sign in to see this.",
        Some(ApiError::AuthExpired) => "Your session has ended. Sign in to see this.",
        Some(ApiError::NotFound) => "This isn't available.",
        Some(ApiError::Network(_)) => {
            "Can't reach the music service. Check the connection, then try again."
        }
        Some(ApiError::Parse(_)) => "The music service sent something unexpected.",
        None =>
        /* tr */
        {
            "Only part of this list loaded."
        }
    };
    let mut line = tabs().child(body(t, &s.tr(msg)).shrink().min_w(0.).grow(1.));
    if matches!(
        error,
        Some(ApiError::SignInRequired | ApiError::AuthExpired)
    ) {
        line = line.child(
            button(t, "browse-login", &s.tr("Sign in"), true)
                .on_press(|s: &mut State| s.navigate(Page::Account)),
        );
    } else {
        line = line.child(
            button(t, "browse-retry", &s.tr("Try again"), false).on_press(|s: &mut State| {
                if matches!(s.browse.source.as_deref(), Some(Source::Unreachable)) {
                    s.send(PlayerAction::Reconnect);
                }
                refresh(s);
            }),
        );
    }
    line
}

fn empty(s: &State) -> String {
    let b = &s.browse;
    s.tr(match s.library() {
        Page::Library => match b.tab {
            Tab::Songs => "Songs you save show up here",
            Tab::Liked => "Songs you like show up here",
            Tab::Albums => "Albums you save show up here",
            Tab::Artists => "Artists you follow show up here",
            Tab::Playlists => "No playlists yet",
            Tab::Podcasts => "No saved podcasts yet",
        },
        Page::Search => {
            if let Some((q, _)) = &b.search {
                return tr!("No results for “{}”", q);
            }
            "No matches"
        }
        _ if b.content.podcast => "No episodes yet",
        _ if b.content.list_id().is_some() => "This playlist is empty",
        _ if matches!(b.detail.as_ref(), Some(Detail::Releases(d)) if d.title() == "Singles & EPs") => "No singles or EPs yet",
        _ if matches!(b.detail.as_ref(), Some(Detail::Releases(..))) => "No albums yet",
        _ => "No songs yet",
    })
}
