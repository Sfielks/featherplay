//! Album page (ui/pages/album.slint): the header, then the numbered track list. One call
//! per visit, started early when the pointer rested on its card (`ahead`); the tracks stay
//! here for Play, Shuffle and the song menu. The header's bookmark saves the album to the
//! library by its audio playlist (`saves::toggle_album`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use featherplay_controller::stats::CountOf;
use featherplay_core::model::{AlbumId, PlaylistId, Track};
use featherplay_core::tr;
use featherplay_ytm::AlbumTrack;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::app::Ctx;
use crate::controller::PlayerState;
use crate::follow;
use crate::pages::ahead;
use crate::pages::content::{self, HEADER_COVER, TrackList};
use crate::router::Page;
use crate::ui::{AlbumData, AlbumPopularityRow, PageKind};
use crate::ui_bridge::{artist_names, shown};

const COVER_SLOT: &str = "album cover";

thread_local! {
    static LIST: RefCell<Option<TrackList>> = const { RefCell::new(None) };
    /// The reported play counts of the currently loaded album, in track order.
    static PLAY_COUNTS: RefCell<Vec<Option<u64>>> = const { RefCell::new(Vec::new()) };
    /// The album shown and its audio playlist, once loaded: what the bookmark saves.
    static SHOWN: RefCell<Option<(featherplay_ytm::AlbumSummary, PlaylistId)>> = const { RefCell::new(None) };
    /// The audio playlist of every album opened this run (Copy link's, `share::album_link`).
    static PLAYLISTS: RefCell<HashMap<String, PlaylistId>> = RefCell::new(HashMap::new());
}

/// Album `id`'s audio playlist (`OLAK5uy_…`), if its page has been open this run.
pub fn audio_playlist(id: &str) -> Option<PlaylistId> {
    PLAYLISTS.with_borrow(|p| p.get(id).cloned())
}

/// Once at startup: connect `AlbumData`'s callbacks.
pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<AlbumData>();
    let weak = ui.as_weak();
    crate::language::on_change(move || {
        if let Some(ui) = weak.upgrade() {
            refresh_popularity_texts(&ui.global::<AlbumData>());
        }
    });
    let c = ctx.clone();
    data.on_play(move |i| with_list(|l| l.play(&c, i.max(0) as usize, false)));
    let c = ctx.clone();
    data.on_shuffle(move || with_list(|l| l.shuffle(&c)));
    let c = ctx.clone();
    data.on_like(move |i| LIST.with(|l| content::toggle_like_cell(l, &c, i)));
    let c = ctx.clone();
    data.on_save(move || {
        if let Some((album, list)) = SHOWN.with_borrow(Clone::clone) {
            crate::saves::toggle_album(&c, album, list);
        }
    });
    let c = ctx.clone();
    data.on_retry(move || {
        // While the stored session can't connect, this load waits for a reconnect.
        c.reconnect();
        if let Some(ui) = c.window() {
            let id = AlbumId(ui.global::<AlbumData>().get_id().to_string());
            open(&c, &id);
        }
    });
}

/// The album on screen: its tracks in order, as loaded (none until it has loaded).
pub fn tracks() -> Vec<Track> {
    LIST.with(|l| {
        l.borrow()
            .as_ref()
            .map(TrackList::to_vec)
            .unwrap_or_default()
    })
}

/// Whether `id` is among the shown album's tracks (for injecting `AlbumData.cover` into `SongMenu`).
pub fn has_track(id: &str) -> bool {
    LIST.with(|l| {
        l.borrow()
            .as_ref()
            .is_some_and(|list| list.tracks().iter().any(|t| t.id.0 == id))
    })
}

/// Updates `liked` on `rows` matching `id` without cloning non-matching `TrackRow`s.
pub fn set_liked(rows: &slint::ModelRc<crate::ui::TrackRow>, id: &str, liked: bool) {
    LIST.with(|l| content::set_liked_cell(l, rows, id, liked));
}

fn with_list(f: impl FnOnce(&mut TrackList)) {
    LIST.with(|l| {
        if let Some(list) = l.borrow_mut().as_mut() {
            f(list);
        }
    });
}

/// Format a reported play count using localized compact units.
fn format_play_count(count: u64) -> String {
    if count < 1_000 {
        return count.to_string();
    }

    let count = u128::from(count);
    let units = [1_000u128, 1_000_000, 1_000_000_000];

    let mut index = if count >= units[2] {
        2
    } else if count >= units[1] {
        1
    } else {
        0
    };

    let rounded = |unit| (count * 10 + unit / 2) / unit;
    let mut tenths = rounded(units[index]);

    if tenths >= 10_000 && index < units.len() - 1 {
        index += 1;
        tenths = rounded(units[index]);
    }

    let whole = tenths / 10;
    let fraction = tenths % 10;

    match (index, fraction) {
        (0, 0) => tr!("album play count" => "{0}K", whole),
        (0, _) => tr!("album play count" => "{0}.{1}K", whole, fraction),
        (1, 0) => tr!("album play count" => "{0}M", whole),
        (1, _) => tr!("album play count" => "{0}.{1}M", whole, fraction),
        (2, 0) => tr!("album play count" => "{0}B", whole),
        _ => tr!("album play count" => "{0}.{1}B", whole, fraction),
    }
}

/// Normalize reported play counts against the album's highest known count.
fn normalize_play_counts(tracks: &[AlbumTrack]) -> Vec<Option<f32>> {
    let maximum = tracks.iter().filter_map(|entry| entry.play_count).max();

    tracks
        .iter()
        .map(|entry| match (entry.play_count, maximum) {
            (Some(count), Some(max)) if max > 0 => Some((count as f64 / max as f64) as f32),
            (Some(_), Some(0)) => Some(0.0),
            _ => None,
        })
        .collect()
}

/// Prepare the album's popularity rows in track order.
fn popularity_rows(tracks: &[AlbumTrack]) -> Vec<AlbumPopularityRow> {
    let levels = normalize_play_counts(tracks);

    tracks
        .iter()
        .zip(levels)
        .map(|(entry, level)| AlbumPopularityRow {
            available: entry.play_count.is_some(),
            text: entry
                .play_count
                .map(format_play_count)
                .unwrap_or_default()
                .into(),
            level: level.unwrap_or_default(),
        })
        .collect()
}

/// Refresh localized play counts without changing their normalized levels.
fn refresh_popularity_texts(data: &AlbumData<'_>) {
    let model = data.get_popularity();

    PLAY_COUNTS.with_borrow(|counts| {
        if counts.len() != model.row_count() {
            return;
        }

        for (i, count) in counts.iter().enumerate() {
            let Some(count) = count else { continue };
            let Some(mut row) = model.row_data(i) else {
                continue;
            };

            let text = format_play_count(*count);
            if row.text.as_str() != text.as_str() {
                row.text = text.into();
                model.set_row_data(i, row);
            }
        }
    });
}

/// The page is being shown.
pub fn open(ctx: &Rc<Ctx>, id: &AlbumId) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<AlbumData>();
    data.set_id(id.0.as_str().into());
    ui.global::<crate::ui::AlbumMenu>()
        .set_pinned(crate::sidebar::is_pinned(
            crate::library_list::Kind::Album,
            &id.0,
        ));
    data.set_loading(true);
    data.set_error("".into());
    data.set_title("".into());
    data.set_artist("".into());
    data.set_artist_id("".into());
    data.set_kind("".into());
    data.set_meta("".into());
    data.set_cover(Default::default());
    ctx.covers
        .single(PageKind::Album, COVER_SLOT, "", HEADER_COVER, |_| {});
    data.set_wash_dark(Default::default());
    data.set_wash_light(Default::default());
    data.set_compilation(false);
    data.set_tracks(Default::default());
    data.set_has_popularity(false);
    data.set_popularity(Default::default());
    PLAY_COUNTS.with_borrow_mut(Vec::clear);
    data.set_can_save(false);
    data.set_saved(false);
    LIST.with(|l| *l.borrow_mut() = None);
    SHOWN.with_borrow_mut(|s| *s = None);

    let ahead = ahead::album(ctx, id);
    let read_ahead = if ahead.is_some() { " (read ahead)" } else { "" };
    let (page, asked) = (Page::Album { id: id.clone() }, ahead::changes());
    let id = id.clone();
    ctx.load_for_page(
        move |source| async move {
            let started = Instant::now();
            let album = ahead::or_fetch(ahead, ahead::Answer::album, source.album(&id)).await;
            (album, started.elapsed())
        },
        move |ctx, ui, (result, took)| {
            let data = ui.global::<AlbumData>();
            data.set_loading(false);
            let album = match result {
                Ok(album) => {
                    // One request: album pages have no continuations.
                    log!(
                        "album: {} tracks fetched in {} ms{read_ahead}",
                        album.tracks.len(),
                        took.as_millis()
                    );
                    ahead::showing(&page, ahead::Answer::Album(Ok(album.clone())), asked);
                    album
                }
                Err(e) => {
                    data.set_error(content::error_text("album", &e).into());
                    return;
                }
            };
            let s = &album.summary;
            crate::sidebar::opened(ctx, crate::sidebar::album_entry(s));
            data.set_title(shown(&s.title));
            data.set_artist(shown(&artist_names(&s.artists)));
            data.set_artist_id(
                s.artists
                    .iter()
                    .find_map(|a| a.id.as_ref())
                    .map(|id| id.0.as_str())
                    .unwrap_or_default()
                    .into(),
            );
            let popularity = popularity_rows(&album.tracks);
            let has_popularity = popularity.iter().any(|row| row.available);
            PLAY_COUNTS.with_borrow_mut(|counts| {
                *counts = album.tracks.iter().map(|entry| entry.play_count).collect();
            });
            let tracks: Vec<Track> = album.tracks.into_iter().map(|entry| entry.track).collect();
            let n = content::songs(tracks.len());
            let length = content::total_length(&tracks).unwrap_or_default();
            let year = s.year.clone().unwrap_or_default();
            data.set_kind(content::meta(&[tr!("Album"), &year]).into());
            data.set_meta(content::meta(&[&n, &length]).into());
            let wanted = data.get_id();
            crate::pages::stats::header_line(
                ctx,
                CountOf::Album,
                wanted.to_string(),
                move |ui, line| {
                    let data = ui.global::<AlbumData>();
                    if data.get_id() == wanted {
                        data.set_meta(format!("{} · {line}", content::meta(&[&n, &length])).into());
                    }
                },
            );
            data.set_compilation(content::is_compilation(&s.artists, &tracks));
            data.set_saved(crate::saves::list_saved(&s.id.0, album.saved));
            data.set_can_save(album.playlist.is_some());
            if let Some(list) = &album.playlist {
                PLAYLISTS.with_borrow_mut(|p| p.insert(s.id.0.clone(), list.clone()));
                SHOWN.with_borrow_mut(|shown| *shown = Some((s.clone(), list.clone())));
            }
            let (list, model) = TrackList::new(tracks, ctx);
            list.hint_first(ctx);
            data.set_popularity(ModelRc::new(VecModel::from(popularity)));
            data.set_has_popularity(has_popularity);
            data.set_tracks(model);
            LIST.with(|l| *l.borrow_mut() = Some(list));
            if let Some(url) = &album.summary.thumbnail {
                let weak = ui.as_weak();
                let wanted = data.get_id();
                let (c, cover) = (ctx.clone(), url.clone());
                ctx.covers
                    .single(PageKind::Album, COVER_SLOT, url, HEADER_COVER, move |img| {
                        let Some(ui) = weak.upgrade() else { return };
                        let data = ui.global::<AlbumData>();
                        if data.get_id() != wanted {
                            return;
                        }
                        if img.size().width > 0 {
                            let wash_weak = ui.as_weak();
                            let wash_wanted = wanted.clone();
                            follow::washes(&c, &cover, &img, move |w| {
                                let Some(ui) = wash_weak.upgrade() else {
                                    return;
                                };
                                let data = ui.global::<AlbumData>();
                                if data.get_id() == wash_wanted {
                                    data.set_wash_dark(w.dark);
                                    data.set_wash_light(w.light);
                                }
                            });
                        }
                        data.set_cover(img);
                    });
            }
        },
    );
}

/// The controller's state changed (track, play/pause, queue).
pub fn player_changed(_ctx: &Rc<Ctx>, state: &PlayerState) {
    with_list(|l| l.follow(Some(state)));
}

/// Signed in or out.
pub fn account_changed(_ctx: &Rc<Ctx>, _signed_in: bool) {}

#[cfg(test)]
mod tests {
    use featherplay_controller::fixtures::{FixtureSet, Fixtures};

    use super::*;
    use crate::testing::track;

    fn album_tracks(counts: &[Option<u64>]) -> Vec<AlbumTrack> {
        counts
            .iter()
            .enumerate()
            .map(|(i, &play_count)| AlbumTrack {
                track: track(&format!("track-{i}")),
                play_count,
            })
            .collect()
    }

    #[test]
    fn play_counts_are_normalized_linearly() {
        let tracks = album_tracks(&[Some(50), Some(100), Some(25)]);

        assert_eq!(
            normalize_play_counts(&tracks),
            vec![Some(0.5), Some(1.0), Some(0.25)]
        );
    }

    #[test]
    fn equal_maximum_play_counts_have_full_levels() {
        let tracks = album_tracks(&[Some(100), Some(50), Some(100)]);

        assert_eq!(
            normalize_play_counts(&tracks),
            vec![Some(1.0), Some(0.5), Some(1.0)]
        );

        let tracks = album_tracks(&[Some(100); 3]);

        assert_eq!(normalize_play_counts(&tracks), vec![Some(1.0); 3]);
    }

    #[test]
    fn missing_and_zero_play_counts_stay_distinct() {
        let tracks = album_tracks(&[Some(100), None, Some(0), Some(50)]);

        assert_eq!(
            normalize_play_counts(&tracks),
            vec![Some(1.0), None, Some(0.0), Some(0.5)]
        );

        let tracks = album_tracks(&[Some(0), None, Some(0)]);

        assert_eq!(
            normalize_play_counts(&tracks),
            vec![Some(0.0), None, Some(0.0)]
        );

        let tracks = album_tracks(&[Some(0); 3]);

        assert_eq!(normalize_play_counts(&tracks), vec![Some(0.0); 3]);

        let tracks = album_tracks(&[None; 3]);

        assert_eq!(normalize_play_counts(&tracks), vec![None; 3]);
    }

    #[test]
    fn empty_and_single_track_albums_are_normalized() {
        assert!(normalize_play_counts(&[]).is_empty());

        let tracks = album_tracks(&[Some(500)]);

        assert_eq!(normalize_play_counts(&tracks), vec![Some(1.0)]);

        let tracks = album_tracks(&[Some(0)]);

        assert_eq!(normalize_play_counts(&tracks), vec![Some(0.0)]);

        let tracks = album_tracks(&[None]);

        assert_eq!(normalize_play_counts(&tracks), vec![None]);

        let tracks = album_tracks(&[None, Some(500), None]);

        assert_eq!(normalize_play_counts(&tracks), vec![None, Some(1.0), None]);
    }

    #[test]
    fn extreme_play_counts_keep_valid_levels() {
        let tracks = album_tracks(&[Some(1), Some(u64::MAX / 2), Some(u64::MAX), Some(0), None]);

        let levels = normalize_play_counts(&tracks);
        let smallest = levels[0].expect("known count");

        assert_eq!(levels.len(), tracks.len());
        assert!(smallest > 0.0);
        assert!(smallest < f32::EPSILON);
        assert_eq!(levels[1], Some(0.5));
        assert_eq!(levels[2], Some(1.0));
        assert_eq!(levels[3], Some(0.0));
        assert_eq!(levels[4], None);

        for level in levels.into_iter().flatten() {
            assert!(level.is_finite());
            assert!((0.0..=1.0).contains(&level));
        }
    }

    #[test]
    fn duplicate_tracks_keep_their_own_levels() {
        let tracks = vec![
            AlbumTrack {
                track: track("duplicate"),
                play_count: Some(100),
            },
            AlbumTrack {
                track: track("other"),
                play_count: Some(50),
            },
            AlbumTrack {
                track: track("duplicate"),
                play_count: Some(200),
            },
        ];

        assert_eq!(tracks[0].track.id, tracks[2].track.id);

        assert_eq!(
            normalize_play_counts(&tracks),
            vec![Some(0.5), Some(0.25), Some(1.0)]
        );
    }

    #[test]
    fn recorded_album_play_counts_are_normalized() {
        let fixtures = Fixtures::load_set(FixtureSet::Recorded).expect("fixtures");
        let id = AlbumId("MPREb_dMHztPsrDgN".into());
        let album = fixtures.album(&id).expect("album");

        let expected_counts = [
            4_600_000,
            2_400_000,
            20_000_000,
            47_000_000,
            3_100_000,
            3_300_000,
            300_000_000,
            6_400_000,
            3_300_000,
            2_100_000,
            2_400_000,
            503_000,
            9_800_000,
            1_800_000,
            3_700_000,
            1_100_000,
        ];

        let levels = normalize_play_counts(&album.tracks);

        assert_eq!(album.tracks.len(), expected_counts.len());
        assert_eq!(levels.len(), expected_counts.len());

        for ((entry, level), count) in album.tracks.iter().zip(&levels).zip(expected_counts) {
            assert_eq!(entry.play_count, Some(count));

            let actual = level.expect("known play count");
            let expected = (count as f64 / 300_000_000.0) as f32;

            assert!(
                (actual - expected).abs() <= expected * f32::EPSILON,
                "{}: expected {expected}, got {actual}",
                entry.track.title
            );
        }

        assert_eq!(levels[6], Some(1.0));
    }

    #[test]
    fn each_album_has_its_own_maximum() {
        let first = album_tracks(&[Some(100), Some(50)]);
        let second = album_tracks(&[Some(1000), Some(100)]);

        assert_eq!(normalize_play_counts(&first), vec![Some(1.0), Some(0.5)]);

        assert_eq!(normalize_play_counts(&second), vec![Some(1.0), Some(0.1)]);

        assert_eq!(normalize_play_counts(&first), vec![Some(1.0), Some(0.5)]);
    }
    #[test]
    fn play_counts_are_formatted_compactly() {
        let cases = [
            (0, "0"),
            (76, "76"),
            (999, "999"),
            (1_000, "1K"),
            (1_249, "1.2K"),
            (1_250, "1.3K"),
            (2_800, "2.8K"),
            (503_000, "503K"),
            (4_600_000, "4.6M"),
            (47_000_000, "47M"),
            (300_000_000, "300M"),
            (1_200_000_000, "1.2B"),
        ];

        for (count, expected) in cases {
            assert_eq!(format_play_count(count), expected, "{count}");
        }
    }

    #[test]
    fn play_count_formatting_handles_unit_boundaries() {
        let cases = [
            (999_949, "999.9K"),
            (999_950, "1M"),
            (999_949_999, "999.9M"),
            (999_950_000, "1B"),
            (1_000_000_000, "1B"),
            (u64::MAX, "18446744073.7B"),
        ];

        for (count, expected) in cases {
            assert_eq!(format_play_count(count), expected, "{count}");
        }
    }

    #[test]
    fn popularity_rows_preserve_counts_and_levels() {
        let tracks = album_tracks(&[Some(100_000), None, Some(0), Some(50_000)]);

        let rows = popularity_rows(&tracks);

        assert_eq!(rows.len(), tracks.len());

        assert!(rows[0].available);
        assert_eq!(rows[0].text.as_str(), "100K");
        assert_eq!(rows[0].level, 1.0);

        assert!(!rows[1].available);
        assert!(rows[1].text.is_empty());
        assert_eq!(rows[1].level, 0.0);

        assert!(rows[2].available);
        assert_eq!(rows[2].text.as_str(), "0");
        assert_eq!(rows[2].level, 0.0);

        assert!(rows[3].available);
        assert_eq!(rows[3].text.as_str(), "50K");
        assert_eq!(rows[3].level, 0.5);
    }

    #[test]
    fn popularity_rows_handle_empty_and_unavailable_albums() {
        assert!(popularity_rows(&[]).is_empty());

        let tracks = album_tracks(&[None, None]);
        let rows = popularity_rows(&tracks);

        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| !row.available));
        assert!(rows.iter().all(|row| row.text.is_empty()));
        assert!(rows.iter().all(|row| row.level == 0.0));
    }
}
