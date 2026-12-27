use std::collections::{HashMap, HashSet, VecDeque};

use featherplay_controller::place::Place;
use featherplay_controller::stats::{self, Top, View, import::NAMED};
use featherplay_controller::task;
use featherplay_core::model::{AlbumId, ArtistId, Track};
use featherplay_core::text::plain;
use featherplay_core::tr;
use featherplay_ytm::SearchFilter;
use rune::{Align, El, GrowthSpec, col, row};

use super::format::{plays, song_time};
use super::origin;
use crate::browse::{
    Action,
    rows::{self, Song},
};
use crate::ui::tokens::{Type, space};
use crate::ui::{body, button, figures, hit, muted, parts, section, title};
use crate::{State, browse};

fn by(top: &Top) -> String {
    top.record
        .artists
        .iter()
        .map(|a| plain(&a.name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn track(top: &Top) -> Track {
    let mut track = stats::track(&top.record);
    // A ListenBrainz listen can carry a playable video ID alongside a
    // name-only album. Never offer the synthetic album key to the catalog.
    if let Some(album) = &mut track.album
        && album.id.0.starts_with(NAMED)
    {
        album.id.0.clear();
    }
    track
}

fn playable(top: &Top) -> bool {
    !top.record.id.is_empty() && !top.record.id.starts_with(NAMED)
}

fn queue(songs: &[Top], i: usize) -> Option<(Vec<Track>, usize)> {
    if !playable(songs.get(i)?) {
        return None;
    }
    let start = songs[..i].iter().filter(|t| playable(t)).count();
    let tracks = songs.iter().filter(|t| playable(t)).map(track).collect();
    Some((tracks, start))
}

fn search(s: &mut State, query: String, filter: SearchFilter) {
    browse::search_filtered(s, query, filter);
}

pub(crate) fn top_song(s: &State, generation: u64, i: usize) -> Option<Track> {
    origin(s, generation)?;
    let song = s.stats.data.as_ref()?.songs.get(i)?;
    playable(song).then(|| track(song))
}

pub(crate) fn activate(s: &mut State, generation: u64, i: usize, action: Action) {
    let Some(source) = origin(s, generation) else {
        return;
    };
    let Some(v) = &s.stats.data else { return };
    let Some(song) = v.songs.get(i) else { return };
    if matches!(action, Action::Menu) && !song.record.id.is_empty() {
        s.open_track_menu(track(song), source);
    } else if matches!(action, Action::Cover) && playable(song) && rows::current(s, &track(song)) {
        s.send(featherplay_controller::controller::Action::Toggle);
    } else if s.following() && playable(song) {
        crate::rooms::blocked_pick(s);
    } else if let Some((tracks, start)) = queue(&v.songs, i) {
        s.play_tracks(tracks, start, source);
    } else {
        let query = format!("{} {}", by(song), song.record.title);
        search(s, query, SearchFilter::Songs);
    }
}

pub(super) fn songs(s: &State, v: &View, width: f32) -> El {
    let t = &s.theme;
    let generation = s.stats.generation;
    let mut header = row()
        .center_y()
        .justify_between()
        .gap(8.)
        .flex_wrap()
        .child(section(t, tr!("Top songs")));
    if v.songs.len() > 5 {
        let label = if s.stats.expanded {
            tr!("Show fewer").into()
        } else {
            tr!("Show all {}", v.songs.len())
        };
        header = header.child(button(t, "stats-expand", &label, false).on_press(
            move |s: &mut State| {
                if s.stats.generation == generation {
                    s.stats.expanded = !s.stats.expanded;
                }
            },
        ));
    }
    let n = if s.stats.expanded {
        v.songs.len()
    } else {
        v.songs.len().min(5)
    };
    let tracks = col()
        .key("stats-song-rows")
        .w(width + 2. * space::ROW_REACH)
        .ml(-space::ROW_REACH)
        .growth(GrowthSpec::default())
        .virtual_rows(
            n,
            56.,
            move |_: &State, i| format!("stats-{generation}-{i}").into(),
            move |s: &State, i| song_row(s, width, generation, i),
        );
    col().gap(8.).child(header).child(tracks)
}

fn song_row(s: &State, width: f32, generation: u64, i: usize) -> El {
    if !s.settings.keep_listening_stats || s.stats.generation != generation {
        return row();
    }
    let Some(song) = s.stats.data.as_ref().and_then(|v| v.songs.get(i)) else {
        return row();
    };
    let t = &s.theme;
    let track = track(song);
    let name = plain(&song.record.title);
    let artists = by(song);
    let count = plays(song.tally.plays);
    let time = song_time(song.tally.heard);
    let mut label = format!("{name}, {artists}, {count}, {time}");
    let playing = playable(song)
        .then(|| crate::playing::song(s, &track))
        .flatten();
    crate::playing::tell(s, &mut label, playing);
    let pick = Song::Stats(generation, i);
    let (group, tile) = pick.frame(s, &label);
    let ink = if s.refused.contains(&track.id) || s.filters.why(&track).is_some() {
        t.dim
    } else {
        t.text
    };
    let mut name_line = parts::say(&name, Type::RowTitle, ink)
        .w_full()
        .help_when_truncated(name.as_ref());
    let mut second = parts::say(&artists, Type::SecondLine, t.dim)
        .w_full()
        .help_when_truncated(&artists);
    if let Some(sign) = playing {
        name_line = sign.title(name_line);
        second = sign.second(&s.look, &crate::playing::says(s, playing), second);
    }
    let rank = (i + 1).to_string();
    let mut tile = tile
        .child(
            figures::in_line(title(t, &rank, 14.), &rank)
                .color(t.dim)
                .w(28.),
        )
        .child(pick.cover(s, &track, &label))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .pl(12.)
                .child(name_line)
                .child(second),
        );
    let narrow = width < 520.;
    if !narrow {
        tile = tile.child(
            row().pl(16.).pr(16.).child(
                figures::in_line(body(t, &count), &count)
                    .color(t.dim)
                    .w(100.)
                    .align(Align::End)
                    .help(format!("{count} · {time}")),
            ),
        );
    }
    // The trailing number gives way to More on hover.
    let last = if narrow { &count } else { &time };
    let last = figures::in_line(body(t, last), last)
        .color(t.dim)
        .w(120. - crate::ui::tokens::space::ROW_REACH)
        .align(Align::End);
    let last = if pick.held(s) {
        last.opacity(0.)
    } else {
        last.group_opacity(1., 0.)
    };
    let tools = row()
        .size(120., 56.)
        .center_y()
        .child(last)
        .child(pick.menu(s, tr!("More"), &name, 120.));
    group.child(tile.child(tools))
}

fn artist_id(top: &Top) -> Option<ArtistId> {
    top.record
        .artists
        .iter()
        .any(|a| a.id.as_deref() == Some(top.key.as_str()))
        .then(|| ArtistId(top.key.clone()))
}

#[derive(Default)]
pub(super) struct Photos {
    cache: HashMap<ArtistId, Option<String>>,
    pending: HashMap<ArtistId, tokio::task::JoinHandle<()>>,
    // Keep names separate from channel ids. A miss counts too.
    named: HashMap<String, Option<String>>,
    // At most one attempt per visible name per visit, including network failures.
    tried: HashSet<String>,
    waiting: VecDeque<String>,
    search: Option<(u64, tokio::task::JoinHandle<()>)>,
}

impl Photos {
    pub(super) fn cancel(&mut self) {
        self.tried.clear();
        self.waiting.clear();
        for (_, task) in self.pending.drain() {
            task.abort();
        }
    }

    fn ask(&mut self, name: &str) -> bool {
        let key = name.to_lowercase();
        if key.trim().is_empty() || self.named.contains_key(&key) || !self.tried.insert(key) {
            return false;
        }
        self.waiting.push_back(name.to_owned());
        true
    }

    fn answered(&mut self, key: String, result: Result<Option<String>, featherplay_ytm::ApiError>) {
        let Ok(url) = result else { return };
        if self.named.len() >= 512 {
            self.named.clear();
        }
        // This search can finish after a new visit has asked too.
        self.waiting.retain(|name| name.to_lowercase() != key);
        self.named.insert(key, url);
    }

    fn url(&self, top: &Top) -> Option<&str> {
        match artist_id(top) {
            Some(id) => self.cache.get(&id),
            None => self.named.get(&top.name.to_lowercase()),
        }?
        .as_deref()
    }
}

impl Drop for Photos {
    fn drop(&mut self) {
        self.cancel();
        if let Some((_, task)) = self.search.take() {
            task.abort();
        }
    }
}

/// One artist search at a time, only for names whose tiles came into view.
/// A count or a new period can reuse the answer. Switching account, clearing
/// the record or turning Stats off drops Photos and stops the search.
fn next_name(s: &mut State) {
    let generation = s.stats.generation;
    let Some(source) = origin(s, generation) else {
        return;
    };
    let post = s.post();
    let photos = &mut s.stats.photos;
    if photos.search.is_some() {
        return;
    }
    let Some(name) = photos.waiting.pop_front() else {
        return;
    };
    let key = name.to_lowercase();
    let task = task::boxed_on(&s.transport.runtime, async move {
        let result = source.search(&name, SearchFilter::Artists).await.map(|r| {
            r.artists
                .into_iter()
                .find(|a| a.name.to_lowercase() == key)
                .and_then(|artist| artist.thumbnail)
        });
        post.send(move |s| {
            let photos = &mut s.stats.photos;
            if photos.search.as_ref().map(|(g, _)| *g) != Some(generation) {
                return;
            }
            photos.search = None;
            if s.settings.keep_listening_stats && s.transport.catalog.accepts_write(&source) {
                photos.answered(key, result);
                next_name(s);
            }
        });
    });
    photos.search = Some((generation, task));
}

fn photo(s: &mut State, generation: u64, i: usize) {
    let Some(source) = origin(s, generation) else {
        return;
    };
    let Some(top) = s.stats.data.as_ref().and_then(|v| v.artists.get(i)) else {
        return;
    };
    let Some(id) = artist_id(top) else {
        if s.stats.photos.ask(&top.name) {
            next_name(s);
        }
        return;
    };
    if s.stats.photos.cache.contains_key(&id) || s.stats.photos.pending.contains_key(&id) {
        return;
    }
    let post = s.post();
    let key = id.clone();
    let task = task::boxed_on(&s.transport.runtime, async move {
        let result = source
            .artist(&id)
            .await
            .ok()
            .filter(|artist| artist.summary.id == id)
            .map(|artist| artist.summary.thumbnail);
        post.send(move |s: &mut State| {
            if generation != s.stats.generation {
                return;
            }
            s.stats.photos.pending.remove(&id);
            if origin(s, generation).is_none() {
                return;
            }
            if let Some(url) = result {
                let cache = &mut s.stats.photos.cache;
                if cache.len() >= 512 {
                    cache.clear();
                }
                cache.insert(id, url);
            }
        });
    });
    s.stats.photos.pending.insert(key, task);
}

fn open_tile(s: &mut State, generation: u64, artists: bool, i: usize) {
    if origin(s, generation).is_none() {
        return;
    }
    let Some(v) = &s.stats.data else { return };
    if artists {
        let Some(top) = v.artists.get(i) else { return };
        if let Some(id) = artist_id(top) {
            browse::open_place(s, Place::Artist(id));
        } else {
            let query = top.name.clone();
            search(s, query, SearchFilter::Artists);
        }
    } else {
        let Some(top) = v.albums.get(i) else { return };
        let Some(album) = &top.record.album else {
            return;
        };
        if album.id.is_empty() || album.id.starts_with(NAMED) {
            let query = format!("{} {}", by(top), album.title);
            search(s, query, SearchFilter::Albums);
        } else {
            let id = AlbumId(album.id.clone());
            browse::open_place(s, Place::Album(id));
        }
    }
}

pub(super) fn tiles(s: &State, items: &[Top], artists: bool, width: f32) -> El {
    let t = &s.theme;
    let heading = if artists {
        tr!("Top artists")
    } else {
        tr!("Top albums")
    };
    let generation = s.stats.generation;
    let columns = ((width + 12.) / 144.).floor().clamp(2., 8.) as usize;
    let size = (width + 12.) / columns as f32 - 12.;
    let size = if s.fit_shelves() {
        size.max(40.)
    } else {
        size.clamp(40., 178.).floor()
    };
    let mut group = col().gap(10.).child(section(t, heading));
    for (r, chunk) in items.chunks(columns).enumerate() {
        let mut line = row().gap(12.);
        for (c, top) in chunk.iter().enumerate() {
            let i = r * columns + c;
            let name = if artists {
                &top.name
            } else {
                let Some(album) = &top.record.album else {
                    continue;
                };
                &album.title
            };
            let name = plain(name);
            let mut caption = plays(top.tally.plays);
            let cover = if artists {
                let photo_url = s.stats.photos.url(top);
                s.artist(photo_url.or(top.record.thumb.as_deref()), size)
                    .key(format!("stats-portrait-{generation}-{i}"))
                    .on_visible(move |s: &mut State, visible, tx| {
                        if visible {
                            photo(s, generation, i);
                        }
                        tx.live_only();
                    })
            } else {
                let credits = by(top);
                if !credits.is_empty() {
                    caption = format!("{credits} · {caption}");
                }
                s.image(top.record.thumb.as_deref(), size)
            };
            let key = format!("stats-tile-{artists}-{i}");
            line = line.child(
                hit(t, &key, &format!("{name}, {caption}"))
                    .w(size)
                    .child(
                        col()
                            .w(size)
                            .gap(3.)
                            .child(cover)
                            .child(body(t, &name).help_when_truncated(name.as_ref()))
                            .child(muted(t, &caption).help_when_truncated(caption)),
                    )
                    .on_press(move |s: &mut State| open_tile(s, generation, artists, i)),
            );
        }
        group = group.child(line);
    }
    group
}

#[cfg(test)]
mod tests {
    use super::*;
    use featherplay_store::stats::{Album, PlayRecord};

    #[test]
    fn a_failed_portrait_search_can_try_on_the_next_visit_but_a_miss_is_final() {
        let mut photos = Photos::default();
        assert!(photos.ask("First"));
        assert_eq!(photos.waiting.pop_front().as_deref(), Some("First"));
        photos.answered(
            "first".into(),
            Err(featherplay_ytm::ApiError::Network("offline".into())),
        );
        assert!(!photos.ask("FIRST"));
        photos.cancel();
        assert!(photos.ask("First"));
        photos.answered("first".into(), Ok(None));
        photos.cancel();
        assert!(!photos.ask("First"));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn named_portraits_match_exactly_and_search_once_only_with_stats_on() {
        let mut s = crate::probe::start("recorded-stats", true).unwrap();
        crate::probe::wait(&mut s, |s| Ok(!s.stats.loading)).unwrap();
        let fixtures = s.transport.catalog.fixtures().unwrap();
        let artist = fixtures.artist().unwrap().summary;
        let named = |name: String| Top {
            key: name.clone(),
            name,
            record: PlayRecord::default(),
            tally: Default::default(),
        };
        let tops = vec![
            named(artist.name.to_uppercase()),
            named(format!("{} Jr", artist.name)),
        ];
        s.stats.data = Some(View {
            artists: tops.clone(),
            ..Default::default()
        });
        let generation = s.stats.generation;
        let before = fixtures.reads("artist");
        s.settings.keep_listening_stats = false;
        photo(&mut s, generation, 0);
        assert!(s.stats.photos.search.is_none());
        s.settings.keep_listening_stats = true;
        for i in [0, 1, 0, 1] {
            photo(&mut s, generation, i);
        }
        crate::probe::wait(&mut s, |s| Ok(s.stats.photos.search.is_none())).unwrap();
        assert_eq!(
            s.stats.photos.url(&tops[0]),
            Some(artist.thumbnail.as_deref().unwrap())
        );
        assert_eq!(s.stats.photos.url(&tops[1]), None);
        for i in [0, 1] {
            photo(&mut s, generation, i);
        }
        assert!(s.stats.photos.search.is_none());
        assert_eq!(fixtures.reads("artist") - before, 2);
    }

    #[test]
    fn imports_without_video_ids_never_enter_a_play_queue_or_shift_the_selection() {
        let songs = ["lb:a", "first", "lb:b", "second", "lb:c"].map(|id| Top {
            record: PlayRecord {
                id: id.into(),
                album: Some(Album {
                    id: "lb:Album".into(),
                    title: "Album".into(),
                }),
                ..PlayRecord::default()
            },
            key: id.into(),
            name: String::new(),
            tally: Default::default(),
        });
        assert!(queue(&songs, 2).is_none());
        let (tracks, start) = queue(&songs, 3).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[start].id.0, "second");
        let album = tracks[start].album.as_ref().unwrap();
        assert_eq!((album.id.0.as_str(), album.title.as_str()), ("", "Album"));
    }
}
