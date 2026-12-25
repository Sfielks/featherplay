use featherplay_controller::controller::Action as PlayerAction;
use featherplay_controller::link::{self, Link};
use featherplay_core::text::plain;
use featherplay_core::{tr, trn};
use featherplay_ytm::HomeItem;
use rune::{
    Align, Color, Cursor, Cx, El, Family, Key, KeyEvent, SelectionStyle, TextStyle, Tx, col, el,
    row, text_input,
};

use super::data::Toggle;
use super::{
    Action, ApiError, Detail, Open, Page, Pick, PlaylistSort, SearchFilter, SortDirection, Source,
    State, Tab, data, enter, liked, open, play_all, playlist, refresh, rows,
};
use crate::home::{self, Trouble};
use crate::menus;
use crate::messages::Message;
use crate::ui::parts::quiet::{Sleeve, quiet};
use crate::ui::parts::slots::Slots;
use crate::ui::parts::{self, Glyph, Say};
use crate::ui::tokens::{Type, space};
use crate::ui::{Chips, Icon, body, button, icon_button, motion, muted, scroll, section, title};

mod artist;
mod collection;
mod found;
pub(super) use collection::portrait;
pub(super) use found::search_side;
mod coming;
mod covers;
mod letters;
mod library;
mod picks;
mod removal;
mod sort;
pub(crate) use collection::Layout;
pub(crate) use covers::{Covers, of_songs};
pub(crate) use library::{Room, Shelf};
pub(super) use library::{hold, in_sight, makes_room, sorts, stands};
pub(crate) use picks::{carried, key as pick_key};
pub(super) use picks::{carry_song, pick_song, song_picked};
#[cfg(feature = "probe")]
pub(crate) use removal::Book;
pub(super) use removal::Removal;
pub(crate) use removal::{busy as waits, offered as offers_removal, remove, runs as removes, wait};
pub(crate) use sort::close as close_sort;

/// What moves or runs out on the Library's page. Says whether to build again.
pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    coming::poll(s, tx);
    covers::poll(s);
    library::poll_top(s, tx);
    picks::poll(s, tx) | removal::poll(s, tx) | letters::poll(s, tx)
}

/// The list that comes next starts at its first row, with the tools where they are.
pub(super) fn to_first(s: &State) {
    s.browse.shelf.to_first();
}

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

pub(crate) fn view(s: &State, cx: &mut Cx<State>, width: f32, gutter: f32) -> El {
    let b = &s.browse;
    let t = &s.theme;
    let mut page = col().w_full().grow(1.).min_h(0.);
    if s.library() == Page::Library {
        return library::view(s, width, gutter);
    }
    let search = s.library() == Page::Search;
    // Its head and the choice stay where they are, whichever list comes in under them.
    let choice = liked::choice(s);
    let layout = collection::Layout::new(width, cx.window_size().1);
    let artist = s.library() == Page::List && matches!(b.detail, Some(Detail::Artist(_)));
    let detail = collection_open(s)
        || artist
        || (search
            && (found::top(b).is_some()
                || (b.task.is_some()
                    && empty_groups(s)
                    && matches!(b.search, Some((_, SearchFilter::All))))));
    let waiting = b.task.is_some() && b.tried.is_none() && empty_groups(s);
    let head = detail.then(|| {
        if waiting && choice.is_none() && !(search && found::top(b).is_some()) {
            let place = el()
                .size(layout.side, layout.side)
                .radius(10.)
                .fill(t.raised)
                .a11y_hidden();
            let place = b.shelf.coming.place(0, place);
            let head = super::flight::head(s, place, layout.side);
            if super::playlist_id(s).is_some() {
                layout.head(head, col(), crate::playlists::toolbar(s, 36.))
            } else {
                head
            }
        } else if search {
            found::head(s, layout)
        } else if b.content.title.is_empty()
            && b.content.groups.is_empty()
            && super::playlist_id(s).is_none()
            && choice.is_none()
        {
            el()
        } else {
            let head = if artist {
                artist::header(s, layout)
            } else {
                collection::header(s, layout)
            };
            let head = if b.shelf.coming.headed() || choice.is_some() {
                head
            } else {
                b.shelf.coming.cards(0, head)
            };
            if b.shelf.coming.replacing() && b.flight.is_none() && choice.is_none() {
                let place = el()
                    .size(layout.side, layout.side)
                    .absolute(0., 0.)
                    .radius(10.)
                    .fill(t.raised)
                    .a11y_hidden()
                    .inert();
                col()
                    .w_full()
                    .child(b.shelf.coming.place(0, place))
                    .child(head)
            } else {
                head
            }
        }
    });
    let content = match head {
        Some(head) if !layout.stacked => {
            let ends = std::rc::Rc::new(std::cell::Cell::new((0., 0.)));
            let position = ends.clone();
            let aside = crate::ui::plain_scroll("browse-head")
                .chain_scroll_offset(move |pos| position.set((pos.offset[1], pos.max[1])))
                .on_wheel(move |s: &mut State, e, tx| {
                    let (at, limit) = ends.get();
                    if !e.mods.shift
                        && e.dy.abs() >= e.dx.abs()
                        && ((e.dy < 0. && at >= limit) || (e.dy > 0. && at <= 0.))
                    {
                        tx.forward_wheel_to(crate::scene::list(s));
                    }
                    false
                })
                .w(layout.side)
                .min_w(layout.side)
                .max_w(layout.side)
                .pt(14.)
                .pb(s.class().foot() + 8.)
                .child(head);
            let list = layout
                .list
                .min(super::PAGE_WIDTH - layout.side - layout.gap);
            row()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .items_start()
                .justify_center()
                .gap(layout.gap)
                .child(aside.h_full())
                .child(
                    results(s, list, gutter, None)
                        .max_w(list + 2. * gutter)
                        .h_full(),
                )
        }
        head => results(s, width, gutter, head),
    };
    page = page.child(if search || choice.is_some() {
        content
    } else {
        b.shelf.coming.body(content)
    });
    if b.order.open == Some(Open::Sort) && can_find(s) {
        page = page.portal("home-popup", sort::menu(s));
    }
    page
}

pub(crate) fn collection_open(s: &State) -> bool {
    s.library() == Page::List
        && matches!(
            s.browse.detail,
            Some(Detail::Playlist(_) | Detail::ArtistList(..) | Detail::Album(_))
        )
}

fn results(s: &State, width: f32, gutter: f32, head: Option<El>) -> El {
    let b = &s.browse;
    let data = &b.content;
    let t = &s.theme;
    let collection = collection_open(s);
    // Let wheel gestures start in either gutter. Row highlights go
    // past the cover and text column on both sides.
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
        .pb(14. + underlap)
        .gap(if collection { 16. } else { 14. });
    if s.library() == Page::Search {
        page = page
            .pt(14.)
            .scroll_fade(rune::ScrollFade::strength(24.).below_sticky());
        if let Some(head) = head {
            page = page.child(head);
        }
        if let Some((query, filter)) = &b.search
            && !matches!(link::parse(query), Some(Link::Track(_)))
        {
            let tabs = found::tabs(s, width, *filter);
            let section = col().w_full().gap(14.).child(tabs.sticky_top(0.));
            return page.child(groups(s, section, width, gutter));
        }
    } else if s.library() == Page::List {
        if collection {
            page = page
                .pt(14.)
                .gap(0.)
                .scroll_fade(rune::ScrollFade::strength(24.).below_sticky());
            if playlist(s).is_some() {
                page = page.on_background_press(crate::playlists::clear_selection);
            }
            let liked = super::showing_liked(s);
            if let Some(mut head) = head {
                if liked {
                    head = b.shelf.under(head, 14., 16.);
                }
                page = page.child(head.mb(16.));
            } else if liked {
                b.shelf.lead.set(14.);
            }
            let waiting = b.task.is_some() && b.tried.is_none() && empty_groups(s);
            let choice = liked::choice(s);
            if liked {
                page = b.shelf.follow(page);
            }
            let mut section = col().w_full();
            // Rune clips a section below its first child when that child
            // sticks. Keep the cover outside and fading rows after the tools.
            if let Some(choice) = &choice {
                let tools = collection::tools(s, width, Some(choice));
                section = section.child(tools.sticky_top(0.));
            } else if !data.groups.is_empty() && !waiting {
                let tools = b.shelf.coming.cards(0, collection::tools(s, width, None));
                section = section.child(tools.sticky_top(0.));
            }
            if waiting || b.shelf.coming.replacing() {
                let album = matches!(b.detail, Some(Detail::Album(_)));
                let (places, over) = if choice.is_some() {
                    (parts::list::song_places(&s.look, album), collection::TOOLS)
                } else {
                    (parts::list::collection_places(&s.look, album), 0.)
                };
                let places = b.shelf.coming.place(0, places);
                if waiting {
                    let places = col()
                        .w_full()
                        .role("status")
                        .label(s.tr("Loading"))
                        .child(places);
                    return page.child(section.child(places));
                }
                section = section.child(places.absolute(0., over));
            }
            return page.child(groups(s, section, width, gutter));
        } else if let Some(Detail::Releases(d)) = &b.detail {
            page = page
                .child(muted(t, &plain(&d.artist)))
                .child(title(t, &s.tr(d.title()), 40.).h(48.));
            let generation = b.generation;
            let names: Vec<_> = d.kinds.iter().map(|(kind, _)| s.tr(kind)).collect();
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            let ids: Vec<_> = (0..names.len()).map(|i| format!("release-{i}")).collect();
            let ids: Vec<_> = ids.iter().map(String::as_str).collect();
            let chips = Chips::outlined(t, "release-kinds", &names, Some(d.selected))
                .still(s.wheel.reduced.get());
            let slots = Slots::new(chips.wide(14.), chips.high, 8., width);
            let mut bar = tabs().child(chips.row(t, el(), &slots, &ids, |i, one| {
                one.on_press(move |s: &mut State| select_release(s, generation, i))
            }));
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
        } else {
            page = page.pt(14.);
            if let Some(head) = head {
                page = page.child(head.mb(10.));
            }
            if b.task.is_some() && b.tried.is_none() && empty_groups(s) {
                return page.child(b.shelf.coming.place(0, loading(s, width)));
            }
        }
    }

    groups(s, page, width, gutter)
}

fn groups(s: &State, mut page: El, width: f32, gutter: f32) -> El {
    let b = &s.browse;
    let data = &b.content;
    let t = &s.theme;
    let collection = collection_open(s);
    let broken = b.task.is_none() && (b.error.is_some() || data.partial);
    if empty_groups(s) && data.top.is_none() && (broken || b.tried.is_some()) {
        return page.child(failed(s, width));
    }
    if b.task.is_some() {
        if empty_groups(s) && s.library() == Page::Search {
            return page.child(b.shelf.coming.place(0, loading(s, width)));
        }
        if !collection || empty_groups(s) {
            page = page.child(muted(t, &s.tr("Loading")));
        }
    } else if broken && empty_groups(s) {
        page = page.child(failure(s));
    }
    if empty_groups(s) {
        if data.top.is_some() {
            return page;
        }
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
                let clear =
                    home::act(s, "search-again", "Clear search").on_press(crate::search::clear);
                let of = Sleeve::Empty(Glyph::Search);
                let words = [heading.as_str(), &s.tr(detail)];
                return page.child(home::quiet_page(s, of, words, Some(clear), width));
            }
            if super::showing_videos(s) {
                let line = s.tr(
                    /* tr */
                    "Press the heart on a video that isn't a song and it lands here.",
                );
                let title = s.tr(/* tr */ "No videos here");
                let songs = home::act(s, "liked-show-songs", /* tr */ "Show songs")
                    .on_press(|s: &mut State| liked::choose(s, false));
                let page_of = quiet(&s.look, None, &title, Some(&line), Some(songs), false);
                return page.child(b.shelf.coming.body(page_of));
            }
            let liked = super::showing_liked(s);
            if liked || (collection && matches!(b.detail, Some(Detail::Album(_)))) {
                let (heading, line) = if liked {
                    ("Songs you like show up here", None)
                } else {
                    let line = s.tr("They may not be available where you are.");
                    ("This album has no tracks to play", Some(line))
                };
                let go = home::act(s, "browse-home", "Go to Home")
                    .on_press(|s: &mut State| s.navigate(Page::Home));
                // The head has the cover.
                let line = line.as_deref();
                return page.child(quiet(&s.look, None, &s.tr(heading), line, Some(go), false));
            }
            page = page.child(if collection {
                quiet(
                    &s.look,
                    None,
                    &empty(s),
                    gone(data, false).as_deref(),
                    None,
                    false,
                )
            } else {
                let of = Sleeve::Empty(if data.podcast {
                    Glyph::Microphone
                } else {
                    Glyph::Disc
                });
                home::quiet_page(s, of, [&empty(s), ""], None, width)
            });
        }
        return page;
    }
    if b.order.shown.as_ref().is_some_and(Vec::is_empty) {
        let message = if data.podcast {
            tr!("No episodes match “{}”", plain(&b.order.find.text))
        } else if super::showing_videos(s) {
            tr!("No videos match “{}”", plain(&b.order.find.text))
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
    for (i, g) in data.groups.iter().enumerate() {
        let n = b
            .order
            .shown
            .as_ref()
            .map_or_else(|| g.rows.len(), Vec::len);
        let tracks = g.rows.tracks().is_some();
        let show_play = tracks && n != 0 && s.library() == Page::List && !collection && i != 0;
        if (!g.name.is_empty() && !(i == 0 && g.name == "Songs" && s.library() == Page::Search))
            || show_play
            || g.more.is_some()
        {
            let heading = i > 0;
            let mut bar = row().w_full().h(36.).center_y().gap(8.);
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
                let generation = b.generation;
                if !show_play {
                    bar = bar.child(el().grow(1.));
                }
                bar = bar.child(
                    button(t, &format!("browse-more-{i}"), &s.tr("Show all"), false).on_press(
                        move |s: &mut State| {
                            if s.browse.generation == generation {
                                open(s, more.clone());
                            }
                        },
                    ),
                );
            }
            if heading {
                bar = bar.mt(20.);
            }
            if !tracks
                && n > 0
                && (matches!(b.search, Some((_, SearchFilter::All))) && s.library() == Page::Search
                    || s.library() == Page::List && matches!(b.detail, Some(Detail::Artist(_))))
            {
                let shelf = rows::shelf(s, i, n, width, gutter, bar);
                page = page.child(if s.library() == Page::Search {
                    b.shelf.coming.body(shelf)
                } else {
                    shelf
                });
                continue;
            }
            page = page.child(bar);
        }
        if n != 0 {
            let inset = if tracks { space::ROW_REACH } else { 0. };
            let span = width + 2. * inset;
            let rows = rows::list(s, i, n, tracks, span).w(span).mx(-inset);
            let rows = b.shelf.coming.cards(0, rows);
            page = page.child(
                if s.library() == Page::Search || liked::choice(s).is_some() {
                    b.shelf.coming.body(rows)
                } else {
                    rows
                },
            );
        }
    }
    if broken {
        page = page.child(ended(s));
    } else if b.task.is_none()
        && b.order.find.text.is_empty()
        && let Some(line) = gone(data, super::showing_videos(s))
    {
        let line = parts::words(&line, Type::SecondLine, s.look.ink2);
        page = page.child(row().key("browse-gone").w_full().py(16.).child(line));
    }
    // Beside the list its head says it.
    if super::showing_videos(s) && collection::Layout::new(width, 0.).stacked {
        let line = collection::about_videos(s).max_w(400.);
        page = page.child(b.shelf.coming.fresh(line.py(16.)));
    }
    page
}

/// Of a list that is all there: how many of its songs aren't shown.
fn gone(data: &super::Content, videos: bool) -> Option<String> {
    let n = data.gone();
    (n > 0).then(|| {
        if data.podcast {
            trn!("{n} episode isn't available" | "{n} episodes aren't available" % n)
        } else if videos {
            trn!("{n} video isn't available" | "{n} videos aren't available" % n)
        } else {
            trn!("{n} song isn't available" | "{n} songs aren't available" % n)
        }
    })
}

/// Nothing of the page came. A list keeps its head, and the places of its songs.
fn failed(s: &State, width: f32) -> El {
    let b = &s.browse;
    let error = b.error.as_ref().or(b.tried.as_ref());
    let what = error.map(Trouble::of);
    let again = home::again(s, "browse-retry", b.task.is_some(), retry);
    let list = s.library() == Page::List && super::playlist_id(s).is_some();
    let lost =
        !matches!(error, Some(ApiError::NotFound)) && what.as_ref().is_none_or(|w| !w.account);
    let page = if super::showing_videos(s) && lost {
        let title = s.tr(/* tr */ "Your videos didn't load");
        let line = s.tr(/* tr */ "The service didn't answer. Nothing is lost.");
        quiet(&s.look, None, &title, Some(&line), Some(again), false)
    } else if list && lost {
        let title = s.tr(/* tr */ "The songs didn't load");
        let line = s.tr(
            /* tr */ "The music service didn't answer. Your playlist is safe.",
        );
        let mut gone = col().w_full().pt(24.).a11y_hidden().inert();
        for i in 0..8 {
            let place = parts::list::song_place(&s.look, i);
            gone = gone.child(place.opacity(0.8 - 0.1 * i as f32));
        }
        quiet(&s.look, None, &title, Some(&line), Some(again), false).child(gone)
    } else {
        let what = what.unwrap_or(Trouble {
            glyph: Glyph::Note,
            title: "This page didn't load",
            line: None,
            account: false,
        });
        let act = if what.account {
            home::sign_in(s, "browse-login")
        } else {
            again
        };
        let title = match error {
            Some(ApiError::SignInRequired) if super::showing_liked(s) => {
                /* tr */
                "Your liked songs go here"
            }
            _ => what.title,
        };
        let words = [s.tr(title), what.line.map(|l| s.tr(l)).unwrap_or_default()];
        let words = words.each_ref().map(String::as_str);
        home::quiet_page(s, Sleeve::Full(what.glyph), words, Some(act), width)
    };
    motion::answers(
        col().key("browse-failed").w_full().child(page),
        s.wheel.reduced.get(),
    )
}

/// Under what did come, where the rest would be.
fn ended(s: &State) -> El {
    let look = &s.look;
    let b = &s.browse;
    let here = b.content.groups.first().map_or(0, |g| g.rows.len());
    let all = playlist(s).and_then(|p| p.summary.count).unwrap_or(0) as usize;
    let line = if all > here {
        tr!("{} of {} songs loaded.", here, all)
    } else {
        s.tr("Only part of this list loaded.")
    };
    let again = s.tr("Try again");
    let again = parts::button::pill(look, Say::new("browse-retry", &again), false, None);
    row()
        .w_full()
        .py(16.)
        .gap(14.)
        .center_y()
        .role("status")
        .child(parts::words(&line, Type::SecondLine, look.ink2).shrink())
        .child(again.on_press(retry))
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

pub(super) fn toggle_saved(s: &mut State, generation: u64) {
    let b = &s.browse;
    if b.generation != generation || b.content.saving || removes(s) {
        return;
    }
    let (Some(source), Some(toggle)) = (b.source.clone(), b.content.toggle.clone()) else {
        return;
    };
    let (Toggle::Album(id, on), Some(album)) = (toggle, b.content.album.as_deref().cloned()) else {
        return;
    };
    if !menus::account(s, &source, "Sign in to save albums to your library") {
        return;
    }
    if !s.browse.saving.insert(id.clone()) {
        return;
    }
    s.browse.content.saving = true;
    let list = id.clone();
    menus::request(
        s,
        source,
        move |src| async move {
            if on {
                src.remove_playlist_from_library(&id).await
            } else {
                src.save_to_library(&id).await
            }
        },
        move |s, result| {
            s.browse.saving.remove(&list);
            let data = &mut s.browse.content;
            // Its page may have been left, or come to again.
            if let Some(Toggle::Album(id, saved)) = &mut data.toggle
                && *id == list
            {
                data.saving = false;
                *saved = on != result.is_ok();
            }
            if let Err(error) = result {
                let message = if on {
                    tr!("Couldn't remove {}.", album.title)
                } else {
                    tr!("Couldn't save {}.", album.title)
                };
                save_failure(s, message, error);
            } else {
                super::changed(s, &HomeItem::Album(album.clone()), None, !on);
            }
        },
    );
}

fn save_failure(s: &mut State, message: String, error: ApiError) {
    if matches!(error, ApiError::AuthExpired | ApiError::SignInRequired) {
        let message = Message::new(tr!("{} Sign in again, then try once more.", message));
        s.tell(menus::sign_in(s, message.failed()));
    } else {
        s.notice(message);
    }
}

fn loading(s: &State, width: f32) -> El {
    let placeholder = |w, h| el().size(w, h).radius(5.).fill(s.theme.raised);
    let mut list = col().w_full().role("status").label(s.tr("Loading"));
    let grid = matches!(
        s.browse.search,
        Some((
            _,
            SearchFilter::Albums | SearchFilter::Artists | SearchFilter::Playlists
        ))
    );
    if grid {
        let (size, gap) = rows::card_size(s.settings.card_size, width);
        let mut cards = row().gap(gap).a11y_hidden();
        let artists = matches!(s.browse.search, Some((_, SearchFilter::Artists)));
        let corner = if artists { size * 0.5 } else { 5. };
        for _ in 0..((width + gap) / (size + gap)).floor() as usize {
            cards = cards.child(
                col()
                    .gap(10.)
                    .child(placeholder(size, size).radius(corner))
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

fn reorder(s: &mut State) {
    s.browse.reorder();
    crate::playlists::retain_visible(s);
}

fn clear_filter(s: &mut State, tx: &mut Tx) {
    s.browse.order.find.clear();
    reorder(s);
    tx.focus("browse-find", false);
}

fn find(s: &State, width: f32) -> El {
    let b = &s.browse;
    let t = &s.theme;
    let label = s.tr(if b.content.podcast {
        "Find an episode"
    } else {
        "Find in playlist"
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
        .on_input_change(|s: &mut State, tx| {
            reorder(s);
            tx.scroll_to_instant(crate::scene::list(s), 0., 0.);
        })
        .on_input_key(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
            if event.key != Key::Escape
                || !event.mods.is_empty()
                || s.browse.order.find.is_composing()
            {
                return false;
            }
            if s.browse.order.find.text.is_empty() {
                s.browse.order.finding = false;
                tx.focus("playlist-find", true);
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
        if let Some(indices) = &b.order.shown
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
    row()
        .w_full()
        .center_y()
        .gap(8.)
        .child(input)
        .child(sort::button(s, width))
}

fn retry(s: &mut State) {
    if matches!(s.browse.source.as_deref(), Some(Source::Unreachable)) {
        s.send(PlayerAction::Reconnect);
    }
    let tried = s.browse.error.clone();
    refresh(s);
    s.browse.tried = tried;
}

fn failure(s: &State) -> El {
    let t = &s.theme;
    let error = s.browse.error.as_ref();
    let msg = match error {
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
        line = line.child(button(t, "browse-retry", &s.tr("Try again"), false).on_press(retry));
    }
    line
}

fn empty(s: &State) -> String {
    let b = &s.browse;
    s.tr(match s.library() {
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
