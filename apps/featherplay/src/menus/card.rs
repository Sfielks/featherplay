//! An open card outlives the virtual row that supplied it.
use std::sync::Arc;

use featherplay_controller::stats::import::NAMED;
use featherplay_controller::{catalog::Source, controller::QueueAction, link::Link, place::Place};
use featherplay_core::model::{ArtistId, ArtistRef, Track};
use featherplay_ytm::{
    ApiError, HomeItem,
    convert::{account_playlist, bare_playlist_id},
};
use rune::{El, Tx};

use super::popup;
use crate::{State, account, browse, home, quick, ui::Icon};

pub(super) struct Card {
    item: HomeItem,
    source: Arc<Source>,
}

// Browse wraps the same login in a fresh Arc for each visit. The catalog
// checks the underlying identity shared by that visit and the window.
fn current(s: &State, source: &Source) -> bool {
    !account::pending(s) && super::current(s, source)
}

pub(crate) fn open_card(s: &mut State, item: HomeItem, source: Arc<Source>) {
    if !current(s, &source) {
        return;
    }
    if let HomeItem::Track(track) = item {
        s.open_track_menu(track, source);
        return;
    }
    if !has_actions(s, &item) {
        return;
    }
    super::close(s);
    s.wheel.stop();
    s.menus.card = Some(Arc::new(Card { item, source }));
}

pub(super) fn dismiss_if_empty(s: &mut State) {
    if s.menus
        .card
        .as_ref()
        .is_some_and(|card| !has_actions(s, &card.item))
    {
        super::close(s);
    }
}

fn has_actions(s: &State, item: &HomeItem) -> bool {
    // Following leaves only links and pins. Liked songs has neither,
    // and a private episode list cannot be shared.
    !s.following()
        || !matches!(item, HomeItem::Playlist(p) if account_playlist(&p.id.0))
        || home::card_pinned(s, item).is_some()
}

fn liked(item: &HomeItem) -> bool {
    matches!(item, HomeItem::Playlist(p) if bare_playlist_id(&p.id.0) == "LM")
}

enum Pick {
    Play,
    Shuffle,
    Radio,
    Next,
    Enqueue,
    Artist(ArtistId),
    Pin(bool),
    Copy,
    Block(bool),
}

fn artist_ref(a: &featherplay_ytm::ArtistSummary) -> ArtistRef {
    ArtistRef {
        id: Some(a.id.clone()),
        name: a.name.clone(),
    }
}

pub(super) fn panel(s: &State, width: f32, card: &Arc<Card>) -> Option<El> {
    if !current(s, &card.source) {
        return None;
    }
    let item = &card.item;
    let label = s.tr(match item {
        HomeItem::Album(_) => "Album menu",
        HomeItem::Artist(_) => "Artist menu",
        HomeItem::Playlist(_) => "Playlist menu",
        HomeItem::Track(_) => return None,
    });
    let action = |key: &str, name: &'static str, icon, pick| {
        let card = card.clone();
        Some(popup::action(s, key, &s.tr(name), icon).on_press(
            move |s: &mut State, tx: &mut Tx| {
                if s.menus
                    .card
                    .as_ref()
                    .is_some_and(|open| Arc::ptr_eq(&card, open))
                {
                    super::close(s);
                    if current(s, &card.source) {
                        apply(s, tx, &card, &pick);
                    }
                }
            },
        ))
    };
    let liked = liked(item);
    let mut items = Vec::new();
    if !s.following() {
        items.push(action("card-play", "Play", Icon::Play, Pick::Play));
        items.push(action(
            "card-shuffle",
            "Shuffle",
            Icon::Shuffle,
            Pick::Shuffle,
        ));
        if matches!(item, HomeItem::Artist(_)) {
            items.push(action(
                "card-radio",
                "Start radio",
                Icon::Radio,
                Pick::Radio,
            ));
        }
        if !liked {
            items.push(action("card-next", "Play next", Icon::PlayNext, Pick::Next));
            items.push(action(
                "card-enqueue",
                "Add to queue",
                Icon::Enqueue,
                Pick::Enqueue,
            ));
        }
    }
    if !liked {
        if !items.is_empty() {
            items.push(None);
        }
        if let HomeItem::Album(a) = item
            && let Some(id) = a.artists.iter().find_map(|artist| {
                let id = artist.id.as_ref()?.0.trim();
                (!id.is_empty() && !id.starts_with(NAMED)).then(|| ArtistId(id.into()))
            })
            && !browse::at_place(s, &Place::Artist(id.clone()))
        {
            items.push(action(
                "card-artist",
                "Go to artist",
                Icon::Person,
                Pick::Artist(id),
            ));
        }
        if let Some(pinned) = home::card_pinned(s, item) {
            let name = if pinned { "Unpin" } else { "Pin" };
            items.push(action("card-pin", name, Icon::Pin, Pick::Pin(!pinned)));
        }
        if !matches!(item, HomeItem::Playlist(p) if account_playlist(&p.id.0)) {
            items.push(action("menu-copy", "Copy link", Icon::Link, Pick::Copy));
        }
        if let HomeItem::Artist(a) = item {
            let blocked = s.filters.blocks(&artist_ref(a));
            let name = if blocked {
                "Unblock artist"
            } else {
                "Block artist"
            };
            items.push(action(
                "card-block",
                name,
                Icon::Block,
                Pick::Block(!blocked),
            ));
        }
    }
    if items.is_empty() {
        return None;
    }
    let (name, subtitle) = home::captions(item);
    let cover = if liked {
        home::liked_art(s, 40.).radius(8.)
    } else {
        home::artwork(s, item, 40.).radius(if matches!(item, HomeItem::Artist(_)) {
            20.
        } else {
            8.
        })
    };
    let heading = popup::heading(s, cover, &name, &subtitle);
    Some(popup::panel(
        s,
        width,
        288.,
        &label,
        heading,
        items,
        Vec::new(),
    ))
}

fn apply(s: &mut State, tx: &mut Tx, card: &Card, pick: &Pick) {
    match pick {
        Pick::Play | Pick::Shuffle => {
            let page = match &card.item {
                HomeItem::Album(a) => Place::Album(a.id.clone()),
                HomeItem::Artist(a) => Place::Artist(a.id.clone()),
                HomeItem::Playlist(p) => Place::Playlist(p.id.clone()),
                HomeItem::Track(_) => return,
            };
            quick::play_place(s, page, matches!(pick, Pick::Shuffle));
        }
        Pick::Next | Pick::Enqueue | Pick::Radio => {
            if s.following() {
                crate::rooms::blocked_pick(s);
            } else {
                queue(s, card, pick);
            }
        }
        Pick::Artist(id) => browse::open_place(s, Place::Artist(id.clone())),
        Pick::Pin(on) => home::pin_card(s, &card.item, *on),
        Pick::Copy => {
            let link = match &card.item {
                HomeItem::Album(a) => Link::Album(a.id.clone()),
                HomeItem::Artist(a) => Link::Artist(a.id.clone()),
                HomeItem::Playlist(p) => Link::Playlist(p.id.clone()),
                HomeItem::Track(_) => return,
            };
            super::copy_link(s, tx, &link);
        }
        Pick::Block(on) => {
            if let HomeItem::Artist(a) = &card.item {
                super::block_artist(s, artist_ref(a), *on);
            }
        }
    }
}

pub(crate) fn artist_radio(s: &mut State, seed: Option<Track>, source: Arc<Source>) {
    if let Some(track) = seed {
        s.play_radio(&track, source);
    } else {
        s.notice(s.tr("Couldn't load the artist."));
    }
}

fn queue(s: &State, card: &Card, pick: &Pick) {
    let next = matches!(pick, Pick::Next);
    let radio = matches!(pick, Pick::Radio);
    let source = card.source.clone();
    let login = s.source();
    let queue = s.transport.catalog.play_id();
    let (title, failure) = match &card.item {
        HomeItem::Album(a) => (&a.title, /* tr */ "Couldn't load the album."),
        HomeItem::Artist(a) => (&a.name, /* tr */ "Couldn't load the artist."),
        HomeItem::Playlist(p) => (&p.title, /* tr */ "Couldn't load the playlist."),
        HomeItem::Track(_) => return,
    };
    let title = featherplay_core::text::plain(title).into_owned();
    let finish = move |s: &mut State, result: Result<Vec<Track>, ApiError>| {
        if !Arc::ptr_eq(&s.source(), &login)
            || s.following()
            || s.transport.catalog.play_id() != queue
            || account::pending(s)
        {
            return;
        }
        match result {
            Ok(tracks) if tracks.is_empty() => {
                s.notice(s.tr("{} has no songs yet").replace("{}", &title))
            }
            Ok(tracks) if radio => {
                artist_radio(s, tracks.into_iter().find(crate::state::radio_seed), source);
            }
            Ok(tracks) => {
                let (action, notice) = if next {
                    (QueueAction::PlayNextAll(tracks), s.tr("Playing next: {}"))
                } else {
                    (QueueAction::Enqueue(tracks), s.tr("Added to queue: {}"))
                };
                if s.edit_queue(action, source) {
                    s.notice(notice.replace("{}", &title));
                }
            }
            Err(e) => super::failure(s, failure, &e),
        }
    };
    let source = card.source.clone();
    match &card.item {
        HomeItem::Album(a) => {
            let id = a.id.clone();
            super::request(
                s,
                source,
                move |src| async move { src.album(&id).await.map(|a| a.tracks) },
                finish,
            );
        }
        HomeItem::Artist(a) => {
            let id = a.id.clone();
            super::request(
                s,
                source,
                move |src| async move { src.artist(&id).await.map(|a| a.top_songs) },
                finish,
            );
        }
        HomeItem::Playlist(p) => {
            let id = p.id.clone();
            super::request(
                s,
                source,
                move |src| async move { src.playlist(&id).await },
                move |s, result| {
                    let tracks = result.map(|mut p| {
                        s.transport.catalog.drop_removed(
                            &p.summary.id,
                            &mut p.tracks,
                            &mut p.entries,
                            &mut p.added,
                        );
                        p.tracks
                    });
                    finish(s, tracks);
                },
            );
        }
        HomeItem::Track(_) => {}
    }
}
