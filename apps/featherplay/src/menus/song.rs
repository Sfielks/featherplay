//! Song actions share one ordered list for layout, pointer hits and keyboard focus.
use featherplay_controller::place::Place;
use featherplay_controller::stats::{CountOf, import::NAMED};
use featherplay_core::filters::Filtered;
use featherplay_core::model::{LikeStatus, Track};
use rune::{El, Tx};

use super::{Edit, Pick, apply, popup};
use crate::ui::Icon;
use crate::{State, browse, stats};

fn action(s: &State, key: &str, label: &str, icon: Icon, pick: Pick) -> El {
    let upcoming = s.menus.open.upcoming;
    popup::action(s, key, label, icon)
        .children((matches!(pick, Pick::Add) && s.signed_in).then(|| {
            s.menus
                .pop
                .parts()
                .end(Icon::Forward.element(18., s.theme.dim))
        }))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if s.menus.open.upcoming == upcoming {
                apply(s, tx, pick);
            }
        })
}

// Each gap is one divider, including when a release has no page links.
fn actions(s: &State, track: &Track) -> Vec<Option<El>> {
    let item =
        |key: &str, label: &'static str, icon, pick| Some(action(s, key, &s.tr(label), icon, pick));
    if track.id.0.starts_with(NAMED) {
        return vec![item(
            "song-search",
            "Search for this song",
            Icon::Search,
            Pick::Search,
        )];
    }

    let mut items = Vec::new();
    if !s.following() {
        let asked = s.menus.shown().upcoming;
        let upcoming = asked.and_then(|row| row.position(s, track));
        if let Some((i, _)) = upcoming {
            items.push(item(
                "song-next",
                "Play next",
                Icon::PlayNext,
                Pick::Upcoming(Edit::Next(i)),
            ));
        } else if asked.is_none() {
            items.push(item("song-next", "Play next", Icon::PlayNext, Pick::Next));
        }
        items.push(item(
            "song-enqueue",
            "Add to queue",
            Icon::Enqueue,
            Pick::Queue,
        ));
        if let Some((i, len)) = upcoming
            && asked.is_some_and(|row| !row.advanced)
        {
            let move_to = |to| Pick::Upcoming(Edit::Move { from: i, to });
            items.push(item(
                "song-play",
                "Play",
                Icon::Play,
                Pick::Upcoming(Edit::Play(i)),
            ));
            if i > 0 {
                items.push(item(
                    "song-up",
                    /* tr */ "Move up",
                    Icon::Up,
                    move_to(i - 1),
                ));
            }
            if i + 1 < len {
                items.push(item(
                    "song-down",
                    /* tr */ "Move down",
                    Icon::Down,
                    move_to(i + 1),
                ));
            }
        } else if asked.is_none() && s.current().is_none_or(|current| current.id != track.id) {
            items.push(item("song-play", "Play", Icon::Play, Pick::Play));
        }
        items.push(None);
    }

    let rating = super::rating(s, track);
    let liked = rating == LikeStatus::Like;
    let disliked = rating == LikeStatus::Dislike;
    items.push(item(
        "song-like",
        if liked { "Remove like" } else { "Like" },
        if liked { Icon::Unlike } else { Icon::Like },
        Pick::Rate(if liked {
            LikeStatus::Indifferent
        } else {
            LikeStatus::Like
        }),
    ));
    items.push(item(
        "song-dislike",
        if disliked {
            "Remove dislike"
        } else {
            "Dislike"
        },
        Icon::Dislike,
        Pick::Rate(if disliked {
            LikeStatus::Indifferent
        } else {
            LikeStatus::Dislike
        }),
    ));
    items.push(None);
    let links = items.len();
    for (i, artist) in track.artists.iter().enumerate() {
        let Some(id) = &artist.id else { continue };
        if id.0.is_empty() || browse::at_place(s, &Place::Artist(id.clone())) {
            continue;
        }
        let mut label = s.tr("Go to artist");
        if track.artists.len() > 1 {
            label.push_str(&format!(" · {}", artist.name));
        }
        items.push(Some(action(
            s,
            &format!("song-artist-{i}"),
            &label,
            Icon::Person,
            Pick::Artist(i),
        )));
    }
    if let Some(artist) = track.artists.first().filter(|a| !a.name.trim().is_empty()) {
        let blocked = s.filters.blocks(artist);
        let mut label = s.tr(if blocked {
            "Unblock artist"
        } else {
            "Block artist"
        });
        if track.artists.len() > 1 {
            label.push_str(&format!(" · {}", artist.name));
        }
        items.push(Some(action(
            s,
            "song-block",
            &label,
            Icon::Block,
            Pick::Block(!blocked),
        )));
    }
    if let Some(album) = &track.album
        && !album.id.0.is_empty()
        && !browse::at_place(s, &Place::Album(album.id.clone()))
    {
        items.push(item("song-album", "Go to album", Icon::Album, Pick::Album));
    }
    if items.len() != links {
        items.push(None);
    }
    items.push(item(
        "song-add",
        "Add to playlist",
        Icon::PlaylistAdd,
        Pick::Add,
    ));
    if !s.following() && crate::state::radio_seed(track) {
        items.push(item("song-radio", "Start radio", Icon::Radio, Pick::Radio));
    }
    items.push(None);
    items.push(item(
        "song-speakers",
        "Play on…",
        Icon::Outputs,
        Pick::Speakers,
    ));
    items.push(item(
        "song-room",
        "Listen together…",
        Icon::Room,
        Pick::Room,
    ));
    items.push(None);
    if let Some(toggle) = &track.library {
        items.push(item(
            "song-library",
            if toggle.saved {
                "Remove from library"
            } else {
                "Save to library"
            },
            Icon::Library,
            Pick::Save,
        ));
    }
    items.push(item("menu-copy", "Copy link", Icon::Link, Pick::Copy));
    items
}

pub(super) fn song(s: &State, width: f32, track: &Track) -> popup::Panel {
    let name = track.display_title();
    let mut notes = Vec::new();
    if !s.following()
        && let Some(reason) = s.filters.why(track)
    {
        notes.push(s.tr(match reason {
            Filtered::Artist => "Skipped: you blocked this artist",
            Filtered::Explicit => "Skipped: explicit",
        }));
    }
    if !track.id.0.starts_with(NAMED)
        && let Some(line) = stats::counts_line(s, CountOf::Song, &track.id.0)
    {
        notes.push(line);
    }

    let artists = track
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let heading = popup::heading(s, s.cover(track, 40.).radius(8.), &name, &artists);
    popup::panel(s, width, 256., &name, heading, actions(s, track), notes)
}
