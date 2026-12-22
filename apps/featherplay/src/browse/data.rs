//! Convert catalog replies once on the worker. Large track lists stay contiguous
//! and are shared by the virtual rows, queue builder and playlist editor.
use featherplay_controller::link::{self, Link};
use featherplay_controller::playlist_tools::{self, PlaylistSort, SortDirection};
use featherplay_controller::stats::CountOf;
use featherplay_core::model::{ArtistId, ArtistRef, PlaylistId, Track};
use featherplay_core::text::{folded, holds};
use featherplay_ytm::convert::{bare_playlist_id, podcast_playlist};
use featherplay_ytm::{
    ApiError, Artist, EntryId, HomeItem, Playlist, PlaylistSummary, ReleaseChoice, SearchFilter,
};

use super::{Detail, Discography, Request, Source, State, cache};

#[derive(Default)]
pub(super) struct Content {
    pub title: String,
    pub subtitle: String,
    pub length: std::time::Duration,
    pub cover: Option<String>,
    pub stats: Option<(CountOf, String)>,
    pub toggle: Option<Toggle>,
    pub saving: bool,
    pub groups: Vec<Group>,
    pub releases: Option<Box<ReleaseGrid>>,
    pub podcast: bool,
    pub partial: bool,
    pub dated: bool,
    pub cache: Option<cache::Pending>,
}

pub(super) struct ReleaseGrid {
    sorts: Vec<ReleaseChoice>,
    // Same order as the grid's album cards, including releases with no kind.
    kinds: Vec<Option<String>>,
}

#[derive(Clone)]
pub(super) enum Toggle {
    Album(PlaylistId, bool),
    Artist(ArtistId, bool),
}

pub(super) struct Group {
    pub name: &'static str,
    pub rows: Rows,
    pub more: Option<Detail>,
}

pub(super) enum Rows {
    Tracks(Vec<Track>),
    Playlist(Box<Playlist>),
    Cards(Vec<HomeItem>),
}

impl Rows {
    pub fn len(&self) -> usize {
        match self {
            Self::Tracks(tracks) => tracks.len(),
            Self::Playlist(p) => p.tracks.len(),
            Self::Cards(cards) => cards.len(),
        }
    }

    pub fn tracks(&self) -> Option<&[Track]> {
        match self {
            Self::Tracks(tracks) => Some(tracks),
            Self::Playlist(p) => Some(&p.tracks),
            Self::Cards(_) => None,
        }
    }

    pub fn visible(&self, query: &str, sort: PlaylistSort, dir: SortDirection) -> Vec<usize> {
        match self {
            Self::Playlist(p) => {
                playlist_tools::visible_order(&p.tracks, &p.added, query, sort, dir)
            }
            Self::Tracks(v) => library_order(v.iter().map(Track::display_title), query, sort, dir),
            Self::Cards(items) => {
                let mut indices = library_order(items.iter().map(card_name), query, sort, dir);
                if sort != PlaylistSort::Custom {
                    // Sorting the shows must leave the account feeds at the front.
                    indices.sort_by_key(|&i| match &items[i] {
                        HomeItem::Playlist(p) => feed_rank(p),
                        _ => 2,
                    });
                }
                indices
            }
        }
    }
}

// Library matches the displayed title only. A playlist's Find also searches
// the credits and album, and uses the controller's multi-word matcher above.
fn library_order<T: AsRef<str>>(
    titles: impl Iterator<Item = T>,
    query: &str,
    sort: PlaylistSort,
    dir: SortDirection,
) -> Vec<usize> {
    let query: Vec<_> = folded(query).collect();
    let matches = titles
        .enumerate()
        .filter(|(_, name)| holds(name.as_ref(), &query));
    if sort == PlaylistSort::Custom {
        return matches.map(|(i, _)| i).collect();
    }
    let mut matched: Vec<_> = matches.collect();
    matched.sort_by(|(_, a), (_, b)| {
        let by_name = folded(a.as_ref()).cmp(folded(b.as_ref()));
        if dir == SortDirection::Descending {
            by_name.reverse()
        } else {
            by_name
        }
    });
    matched.into_iter().map(|(i, _)| i).collect()
}

pub(super) fn card_name(item: &HomeItem) -> &str {
    match item {
        HomeItem::Album(a) => &a.title,
        HomeItem::Artist(a) => &a.name,
        HomeItem::Playlist(p) => &p.title,
        HomeItem::Track(t) => &t.title,
    }
}

pub(super) fn artists(artists: &[ArtistRef]) -> String {
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn album_caption(
    s: &State,
    index: usize,
    album: &featherplay_ytm::AlbumSummary,
) -> String {
    let Some(releases) = &s.browse.content.releases else {
        return artists(&album.artists);
    };
    let kind = releases.kinds[index].as_deref().map(|name| match name {
        "Album" => s.tr("Album"),
        "Single" => s.tr("Single"),
        "EP" => s.tr("EP"),
        other => other.to_owned(),
    });
    [kind.as_deref(), album.year.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn album_line(album: &featherplay_ytm::AlbumSummary) -> String {
    let by = artists(&album.artists);
    [by.as_str(), album.year.as_deref().unwrap_or_default()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn cards<T>(items: Vec<T>, wrap: fn(T) -> HomeItem) -> Rows {
    Rows::Cards(items.into_iter().map(wrap).collect())
}

pub(super) fn playlists(mut items: Vec<PlaylistSummary>) -> Rows {
    // Liked songs has its own tab. Keep it in the on-disk list for other readers.
    items.retain(|p| bare_playlist_id(&p.id.0) != "LM");
    cards(items, HomeItem::Playlist)
}

fn feed_rank(p: &PlaylistSummary) -> u8 {
    match bare_playlist_id(&p.id.0) {
        "RDPN" => 0,
        "SE" => 1,
        _ => 2,
    }
}

pub(super) fn podcasts(mut items: Vec<PlaylistSummary>) -> Rows {
    items.sort_by_key(feed_rank);
    cards(items, HomeItem::Playlist)
}

impl Content {
    pub(super) fn release_sorts(&self) -> &[ReleaseChoice] {
        self.releases.as_ref().map_or(&[], |r| &r.sorts)
    }

    pub(super) fn apply_ratings(&mut self, menus: &crate::menus::Menus) {
        for group in &mut self.groups {
            menus.apply_confirmed_ratings(match &mut group.rows {
                Rows::Playlist(p) => &mut p.tracks,
                Rows::Tracks(v) => v,
                Rows::Cards(_) => continue,
            });
        }
    }

    pub(super) fn single(rows: Rows) -> Self {
        Self {
            groups: vec![Group {
                name: "",
                rows,
                more: None,
            }],
            ..Self::default()
        }
    }

    pub fn replace(&mut self, next: Content) {
        // A refresh can time out earlier than the previous one. Compare the
        // full lists, independent of how many happen to match the Find field.
        if next.partial
            && self
                .groups
                .first()
                .is_some_and(|g| g.rows.len() >= next.groups[0].rows.len())
        {
            self.partial = true;
        } else {
            *self = next;
        }
    }

    pub fn playlist(p: Box<Playlist>) -> Self {
        Self {
            length: p.tracks.iter().filter_map(|t| t.duration).sum(),
            title: p.summary.title.clone(),
            subtitle: p.summary.author.clone().unwrap_or_default(),
            cover: p.summary.thumbnail.clone(),
            podcast: podcast_playlist(&p.summary.id.0),
            dated: p.added.iter().any(Option::is_some),
            ..Self::single(Rows::Playlist(p))
        }
    }

    pub fn list_id(&self) -> Option<&PlaylistId> {
        match &self.groups.first()?.rows {
            Rows::Playlist(p) => Some(&p.summary.id),
            _ => None,
        }
    }

    pub fn append(
        &mut self,
        tracks: Vec<Track>,
        entries: Vec<Option<EntryId>>,
        added: Vec<Option<u64>>,
    ) {
        let Some(Group {
            rows: Rows::Playlist(p),
            ..
        }) = self.groups.first_mut()
        else {
            return;
        };
        self.dated |= added.iter().any(Option::is_some);
        // Missing metadata on one page must not shift another occurrence's
        // edit token or date onto this page's song.
        fn extend<T>(all: &mut Vec<Option<T>>, before: usize, page: Vec<Option<T>>, count: usize) {
            if all.is_empty() && page.is_empty() {
                return;
            }
            all.resize_with(before, || None);
            all.extend(page);
            all.resize_with(before + count, || None);
        }
        extend(&mut p.entries, p.tracks.len(), entries, tracks.len());
        extend(&mut p.added, p.tracks.len(), added, tracks.len());
        self.length += tracks
            .iter()
            .filter_map(|t| t.duration)
            .sum::<std::time::Duration>();
        p.tracks.extend(tracks);
        p.pages += 1;
    }

    fn artist(a: Artist) -> Self {
        let toggle =
            (!a.no_subscribe).then(|| Toggle::Artist(a.subscribe_to().clone(), a.subscribed));
        let name = a.summary.name;
        let kinds: Vec<_> = [("Albums", a.albums_all), ("Singles & EPs", a.singles_all)]
            .into_iter()
            .filter_map(|(label, target)| Some((label, target?)))
            .collect();
        let releases = |label| {
            let selected = kinds.iter().position(|(title, _)| *title == label)?;
            Some(Detail::Releases(
                Discography {
                    artist: name.clone(),
                    kinds: kinds.clone(),
                    selected,
                    sort: None,
                }
                .into(),
            ))
        };
        let mut groups = Vec::new();
        let mut add = |name, rows: Rows, more: Option<Detail>| {
            if rows.len() != 0 || more.is_some() {
                groups.push(Group { name, rows, more });
            }
        };
        add(
            if a.podcast { "Episodes" } else { "Top songs" },
            Rows::Tracks(a.top_songs),
            a.songs_all.map(Detail::Playlist),
        );
        add(
            "Albums",
            cards(a.albums, HomeItem::Album),
            releases("Albums"),
        );
        add(
            "Singles & EPs",
            cards(a.singles, HomeItem::Album),
            releases("Singles & EPs"),
        );
        add(
            "Videos",
            Rows::Tracks(a.videos.into_iter().map(|v| v.track).collect()),
            a.videos_all.map(Detail::Playlist),
        );
        add(
            "Live performances",
            Rows::Tracks(a.live.into_iter().map(|v| v.track).collect()),
            None,
        );
        add(
            if a.podcast { "Podcasts" } else { "Playlists" },
            cards(a.playlists, HomeItem::Playlist),
            None,
        );
        add(
            "Featured on",
            cards(a.featured_on, HomeItem::Playlist),
            None,
        );
        add(
            "Fans might also like",
            cards(a.related, HomeItem::Artist),
            None,
        );
        Self {
            title: name,
            subtitle: a.subscribers.unwrap_or_default(),
            cover: a.summary.thumbnail,
            stats: Some((CountOf::Artist, a.summary.id.0)),
            toggle,
            podcast: a.podcast,
            groups,
            ..Self::default()
        }
    }
}

pub(super) async fn load(source: &Source, request: Request) -> Result<Content, ApiError> {
    Ok(match request {
        Request::Library(tab) => cache::fetch(source, tab, None).await?,
        Request::Search(query, filter) => {
            if let Some(Link::Track(id)) = link::parse(&query) {
                let track = source.track(&id).await?;
                return Ok(Content::single(Rows::Tracks(track.into_iter().collect())));
            }
            let r = source.search(&query, filter).await?;
            Content::single(match filter {
                SearchFilter::Songs | SearchFilter::Videos => Rows::Tracks(r.songs),
                SearchFilter::Albums => cards(r.albums, HomeItem::Album),
                SearchFilter::Artists => cards(r.artists, HomeItem::Artist),
                SearchFilter::Playlists => cards(r.playlists, HomeItem::Playlist),
            })
        }
        Request::List(Detail::Artist(id)) => Content::artist(source.artist(&id).await?),
        Request::List(Detail::Album(id)) => {
            let a = source.album(&id).await?;
            Content {
                length: a.tracks.iter().filter_map(|t| t.duration).sum(),
                subtitle: album_line(&a.summary),
                title: a.summary.title,
                cover: a.summary.thumbnail,
                stats: Some((CountOf::Album, a.summary.id.0)),
                toggle: a.playlist.and_then(|id| {
                    a.saved
                        .or_else(|| (!source.signed_in()).then_some(false))
                        .map(|on| Toggle::Album(id, on))
                }),
                ..Content::single(Rows::Tracks(a.tracks))
            }
        }
        Request::List(Detail::Releases(d)) => {
            let r = source.artist_releases(d.target()).await?;
            let (cards, kinds) = r
                .items
                .into_iter()
                .map(|item| (HomeItem::Album(item.album), item.kind))
                .unzip();
            Content {
                releases: Some(Box::new(ReleaseGrid {
                    sorts: r.sorts,
                    kinds,
                })),
                ..Content::single(Rows::Cards(cards))
            }
        }
        Request::List(Detail::Playlist(_)) => unreachable!("playlist pages are streamed"),
    })
}
