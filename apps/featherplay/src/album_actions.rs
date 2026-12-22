//! An album confirmation belongs to one visit. Confirmed writes can outlive
//! that visit, but neither a progress update nor a new write crosses a login.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::Action;
use featherplay_controller::link::Link;
use featherplay_core::model::{AlbumId, LikeStatus, Track, TrackId};
use featherplay_core::{tr, trn};
use featherplay_ytm::ApiError;
use rune::{El, row};

use crate::ui::{Icon, body, button, icon_button, scroll};
use crate::{Page, State, home, menus};

pub(crate) struct Album<'a> {
    pub source: &'a Arc<Source>,
    pub id: &'a AlbumId,
    pub title: &'a str,
    pub cover: Option<&'a str>,
    pub tracks: &'a [Track],
}

#[derive(Clone, Copy)]
enum AlbumAction {
    LikeAll,
    RemoveLikes,
    DislikeAll,
    RemoveDislikes,
}

pub(crate) struct Dialog {
    source: Arc<Source>,
    asked: Option<Arc<Plan>>,
}

struct Plan {
    action: AlbumAction,
    ids: Vec<TrackId>,
    source: Arc<Source>,
}

pub(crate) struct Job {
    action: AlbumAction,
    total: usize,
    done: usize,
    failure: Option<ApiError>,
}

fn active<'a>(s: &'a State, source: &Arc<Source>) -> Option<Album<'a>> {
    let album = s.browse.album()?;
    (s.page == Page::List && Arc::ptr_eq(album.source, source) && menus::current(s, source))
        .then_some(album)
}

pub(crate) fn toolbar(s: &State, source: Arc<Source>) -> El {
    icon_button(
        &s.theme,
        "album-tools",
        &s.tr("Album menu"),
        Icon::More,
        false,
    )
    .size(40., 40.)
    .radius(20.)
    .on_press(move |s: &mut State| {
        if active(s, &source).is_some() {
            menus::close(s);
            s.menus.album = Some(Dialog {
                source: source.clone(),
                asked: None,
            });
        }
    })
}

pub(crate) fn panel(s: &State, width: f32) -> Option<El> {
    let dialog = s.menus.album.as_ref()?;
    let album = active(s, &dialog.source)?;
    if let Some(plan) = &dialog.asked {
        let label = ok_label(plan.action);
        let question = question(plan.action, plan.ids.len(), album.title);
        let plan = plan.clone();
        let buttons = row()
            .gap(8.)
            .flex_wrap()
            .child(
                button(&s.theme, "album-cancel", &s.tr("Cancel"), false).on_press(
                    |s: &mut State| {
                        menus::close(s);
                    },
                ),
            )
            .child(
                button(&s.theme, "album-confirm", label, true)
                    .on_press(move |s: &mut State| confirm(s, &plan)),
            );
        let content = scroll("album-question")
            .gap(14.)
            .child(body(&s.theme, &question).wrap_anywhere())
            .child(buttons);
        return Some(menus::frame(s, width, label, 206., content));
    }

    use AlbumAction::*;
    let mut list = scroll("album-actions").gap(3.);
    for (key, label, action) in [
        ("album-like", tr!("Like all songs"), LikeAll),
        ("album-remove-likes", tr!("Remove likes"), RemoveLikes),
        ("album-dislike", tr!("Dislike all songs"), DislikeAll),
        (
            "album-remove-dislikes",
            tr!("Remove dislikes"),
            RemoveDislikes,
        ),
    ] {
        let source = dialog.source.clone();
        list = list.child(
            menus::choice(s, key, label)
                .disabled(s.menus.rating_album.is_some() || album.tracks.is_empty())
                .on_press(move |s: &mut State| pick(s, &source, action)),
        );
    }
    list = list
        .child(home::album_pin(s, &album))
        .child(menus::copy(s, Link::Album(album.id.clone())));
    Some(menus::frame(s, width, album.title, 312., list))
}

fn pick(s: &mut State, source: &Arc<Source>, action: AlbumAction) {
    if s.menus.rating_album.is_some()
        || !s
            .menus
            .album
            .as_ref()
            .is_some_and(|d| d.asked.is_none() && Arc::ptr_eq(&d.source, source))
        || !menus::account(s, source, "Sign in to rate songs")
    {
        return;
    }
    let Some(album) = active(s, source) else {
        return;
    };
    let ids = affected(s, album.tracks, action);
    if ids.is_empty() {
        menus::close(s);
        s.notice(none_text(action));
    } else if let Some(dialog) = &mut s.menus.album {
        dialog.asked = Some(Arc::new(Plan {
            source: source.clone(),
            action,
            ids,
        }));
    }
}

fn affected(s: &State, tracks: &[Track], action: AlbumAction) -> Vec<TrackId> {
    // Radio can omit ratings. Don't let its default hide a rated album row.
    let mut queued = HashMap::new();
    if let Some(p) = &s.player {
        for t in p.current.iter().chain(&p.upcoming) {
            if t.like != LikeStatus::Indifferent {
                queued.entry(&t.id).or_insert(t.like);
            }
        }
    }
    let mut seen = HashSet::new();
    tracks
        .iter()
        .filter(|t| seen.insert(&t.id))
        .filter(|t| {
            // A pending click can fail. An explicit rating can follow it,
            // but clearing a rating could erase the opposite one.
            if s.menus.rating_pending(&t.id) {
                return target(action) != LikeStatus::Indifferent;
            }
            let now = menus::confirmed_rating(s, &t.id)
                .or_else(|| queued.get(&t.id).copied())
                .unwrap_or(t.like);
            needs(action, now)
        })
        .map(|t| t.id.clone())
        .collect()
}

fn confirm(s: &mut State, plan: &Arc<Plan>) {
    let Some(asked) = s.menus.album.as_ref().and_then(|d| d.asked.as_ref()) else {
        return;
    };
    if !Arc::ptr_eq(asked, plan) || s.menus.rating_album.is_some() {
        return;
    }
    menus::close(s);
    let Some(album) = active(s, &plan.source) else {
        return;
    };
    // Ratings can change behind the question. Never expand the selection.
    let asked: HashSet<_> = plan.ids.iter().collect();
    let mut ids = affected(s, album.tracks, plan.action);
    ids.retain(|id| asked.contains(id));
    if !menus::account(s, &plan.source, "Sign in to rate songs") {
        return;
    }
    if ids.is_empty() {
        s.notice(none_text(plan.action));
        return;
    }
    let total = ids.len();
    if s.send(Action::RateAlbum(
        ids,
        target(plan.action),
        plan.source.clone(),
    )) {
        s.menus.rating_album = Some(Job {
            action: plan.action,
            total,
            done: 0,
            failure: None,
        });
        s.notice(progress_text(plan.action, 0, total));
    }
}

// The controller stops starting writes on the first failure. Count any
// outstanding successes before announcing the final result.
pub(crate) fn progress(s: &mut State, error: Option<&ApiError>, finished: bool) {
    let Some(job) = &mut s.menus.rating_album else {
        return;
    };
    if let Some(error) = error {
        job.failure.get_or_insert_with(|| error.clone());
    } else {
        job.done += 1;
    }
    if finished {
        let message = job.result();
        s.menus.rating_album = None;
        s.notice(message);
    } else if job.failure.is_none() {
        let message = progress_text(job.action, job.done, job.total);
        s.notice(message);
    }
}

impl Job {
    fn result(&self) -> String {
        let total = self.total;
        let Some(error) = &self.failure else {
            return done_text(self.action, total);
        };
        let why = reason(error);
        if self.done == 0 {
            tr!("Nothing changed: {}", why)
        } else {
            tr!("Stopped after {} of {}: {}", self.done, total, why)
        }
    }
}

fn target(action: AlbumAction) -> LikeStatus {
    match action {
        AlbumAction::LikeAll => LikeStatus::Like,
        AlbumAction::DislikeAll => LikeStatus::Dislike,
        AlbumAction::RemoveLikes | AlbumAction::RemoveDislikes => LikeStatus::Indifferent,
    }
}

/// Whether a song rated `now` needs a write for `action`.
fn needs(action: AlbumAction, now: LikeStatus) -> bool {
    match action {
        AlbumAction::LikeAll => now != LikeStatus::Like,
        AlbumAction::RemoveLikes => now == LikeStatus::Like,
        AlbumAction::DislikeAll => now != LikeStatus::Dislike,
        AlbumAction::RemoveDislikes => now == LikeStatus::Dislike,
    }
}

fn quoted(name: &str) -> String {
    format!("\u{201C}{name}\u{201D}")
}

fn question(action: AlbumAction, n: usize, album: &str) -> String {
    let album = quoted(album);
    match action {
        AlbumAction::LikeAll => trn!("Like {n} song on {}?" | "Like {n} songs on {}?" % n, album),
        AlbumAction::RemoveLikes => trn!(
            "Remove the like from {n} song on {}?" | "Remove likes from {n} songs on {}?" % n,
            album
        ),
        AlbumAction::DislikeAll => {
            trn!(
                "Dislike {n} song on {}?" | "Dislike {n} songs on {}?" % n,
                album
            )
        }
        AlbumAction::RemoveDislikes => trn!(
            "Remove the dislike from {n} song on {}?" | "Remove dislikes from {n} songs on {}?" % n,
            album
        ),
    }
}

fn ok_label(action: AlbumAction) -> &'static str {
    match action {
        AlbumAction::LikeAll => tr!("Like"),
        AlbumAction::RemoveLikes => tr!("Remove likes"),
        AlbumAction::DislikeAll => tr!("Dislike"),
        AlbumAction::RemoveDislikes => tr!("Remove dislikes"),
    }
}

fn none_text(action: AlbumAction) -> &'static str {
    match action {
        AlbumAction::LikeAll => tr!("Every song on this album is already liked"),
        AlbumAction::RemoveLikes => tr!("No likes to remove right now"),
        AlbumAction::DislikeAll => tr!("Every song on this album is already disliked"),
        AlbumAction::RemoveDislikes => tr!("No dislikes to remove right now"),
    }
}

/// While the job runs, with `done` of its `total` songs rated so far.
fn progress_text(action: AlbumAction, done: usize, total: usize) -> String {
    match action {
        AlbumAction::LikeAll => tr!("Liking songs… {} of {}", done, total),
        AlbumAction::RemoveLikes => tr!("Removing likes… {} of {}", done, total),
        AlbumAction::DislikeAll => tr!("Disliking songs… {} of {}", done, total),
        AlbumAction::RemoveDislikes => tr!("Removing dislikes… {} of {}", done, total),
    }
}

fn done_text(action: AlbumAction, n: usize) -> String {
    match action {
        AlbumAction::LikeAll => trn!("Liked {n} song" | "Liked {n} songs" % n),
        AlbumAction::RemoveLikes => trn!("Removed {n} like" | "Removed {n} likes" % n),
        AlbumAction::DislikeAll => trn!("Disliked {n} song" | "Disliked {n} songs" % n),
        AlbumAction::RemoveDislikes => {
            trn!("Removed {n} dislike" | "Removed {n} dislikes" % n)
        }
    }
}

/// Why a write failed, short enough to follow "Stopped after 4 of 12: ".
fn reason(e: &ApiError) -> &'static str {
    match e {
        ApiError::AuthExpired | ApiError::SignInRequired => tr!("sign in again"),
        ApiError::Network(_) => tr!("no connection"),
        ApiError::NotFound => tr!("a song wasn't found"),
        ApiError::Parse(_) => tr!("the music service said no"),
    }
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use LikeStatus::{Dislike, Indifferent, Like};
    use featherplay_controller::controller::UiEvent;
    use rune::{Env, Key, tooling::HeadlessScopeGuard};

    #[test]
    fn a_mixed_album_uses_current_ratings_once_per_song_in_album_order() {
        use AlbumAction::*;
        let mut s = crate::probe::start("still-album", true).unwrap();
        let queued = s.player.as_mut().unwrap().current.as_mut().unwrap();
        queued.like = Like;
        let mut tracks: [Track; 5] = std::array::from_fn(|_| queued.clone());
        tracks[0].like = Indifferent;
        tracks[1].id = TrackId("b".into());
        tracks[2].id = TrackId("a".into());
        tracks[2].like = Indifferent;
        tracks[3].id = TrackId("c".into());
        s.event(UiEvent::RatingResult(tracks[1].id.clone(), Some(Dislike)));
        let ids = |action| affected(&s, &tracks, action);
        let [a, b, c, d, _] = tracks.each_ref().map(|t| t.id.clone());
        assert_eq!(ids(LikeAll), [b.clone(), c.clone()]);
        assert_eq!(ids(RemoveLikes), [a.clone(), d.clone()]);
        assert_eq!(ids(DislikeAll), [a, c, d]);
        assert_eq!(ids(RemoveDislikes), [b]);
        // Radio can omit ratings even for songs explicitly rated on the album.
        s.player.as_mut().unwrap().current.as_mut().unwrap().like = Indifferent;
        tracks[0].like = Dislike;
        assert_eq!(
            affected(&s, &tracks[..1], RemoveDislikes),
            [tracks[0].id.clone()]
        );
    }

    #[test]
    fn remove_likes_requires_a_settled_like_at_selection_and_confirmation() {
        let mut s = crate::probe::start("album", true).unwrap();
        let album = s.browse.album().unwrap();
        let source = album.source.clone();
        let track = album.tracks[0].clone();
        let mut commands = s.transport.capture_actions();
        s.event(UiEvent::RatingResult(track.id.clone(), Some(Dislike)));
        assert!(s.rate(&track, Like, source.clone()));
        assert!(affected(&s, std::slice::from_ref(&track), AlbumAction::RemoveLikes).is_empty());

        s.event(UiEvent::RatingResult(track.id.clone(), Some(Like)));
        s.menus.album = Some(Dialog {
            source: source.clone(),
            asked: None,
        });
        pick(&mut s, &source, AlbumAction::RemoveLikes);
        let plan = s.menus.album.as_ref().unwrap().asked.clone().unwrap();
        assert!(s.rate(&track, Dislike, source));
        confirm(&mut s, &plan);
        assert!(s.menus.rating_album.is_none());
        assert!(
            !std::iter::from_fn(|| commands.try_recv().ok())
                .any(|a| matches!(a, Action::RateAlbum(..)))
        );
    }

    #[test]
    fn album_confirmation_queues_behind_both_song_clicks_before_any_reply() {
        let mut s = crate::probe::start("album", true).unwrap();
        let album = s.browse.album().unwrap();
        let track = album.tracks[0].clone();
        let source = album.source.clone();
        let mut commands = s.transport.capture_actions();
        s.event(UiEvent::RatingResult(track.id.clone(), Some(Indifferent)));
        assert!(s.rate(&track, Like, source.clone()));
        assert_eq!(
            affected(&s, std::slice::from_ref(&track), AlbumAction::LikeAll),
            std::slice::from_ref(&track.id)
        );
        assert!(s.rate(&track, Indifferent, source.clone()));
        s.menus.album = Some(Dialog {
            source: source.clone(),
            asked: None,
        });
        pick(&mut s, &source, AlbumAction::LikeAll);
        let plan = s.menus.album.as_ref().unwrap().asked.clone().unwrap();
        confirm(&mut s, &plan);
        s.transport.restore_actions();
        for expected in [Like, Indifferent] {
            let click = commands.try_recv().unwrap();
            assert!(matches!(&click, Action::RateFrom(id, status, _)
                if *id == track.id && *status == expected));
            s.transport.actions.send(click).unwrap();
        }
        let album = commands.try_recv().unwrap();
        assert!(matches!(&album, Action::RateAlbum(ids, Like, origin)
            if ids == std::slice::from_ref(&track.id) && Arc::ptr_eq(origin, &source)));
        s.transport.actions.send(album).unwrap();
        crate::probe::wait(&mut s, |s| Ok(s.menus.rating_album.is_none())).unwrap();
        assert_eq!(menus::confirmed_rating(&s, &track.id), Some(Like));
        assert_eq!(menus::rating(&s, &track), Like);
    }

    #[test]
    fn album_menu_asks_before_rating_and_skips_unchanged_songs() {
        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("album", true).unwrap();
        let track = s.browse.album().unwrap().tracks[0].clone();
        s.event(UiEvent::RatingResult(track.id.clone(), Some(Indifferent)));
        let mut received = s.transport.capture_actions();
        let mut commands = std::iter::from_fn(|| received.try_recv().ok())
            .filter(|action| !matches!(action, Action::Prepare(_) | Action::Prefetch { .. }));
        let mut rt = crate::shell::app(s).headless_runtime((1280., 900.), Env::new(true, 1.));
        rt.frame(0.);
        rt.frame(0.25);
        // Let the page rise into place and its covers arrive. One that lands
        // between press and release can still cost the click.
        rt.frame(0.5);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !crate::art::perf_ready(&rt.state) {
            assert!(std::time::Instant::now() < deadline, "missing covers");
            std::thread::park_timeout(std::time::Duration::from_millis(2));
            rt.frame(0.);
        }
        rt.click("album-tools");
        assert!(rt.find("menu-copy").is_some());
        rt.click("album-pin");
        rt.click("album-tools");
        assert!(rt.find_by_role("button", &rt.state.tr("Unpin")).is_ok());
        rt.click("album-pin");
        rt.click("album-tools");
        rt.click_by_role("button", tr!("Like all songs"));
        assert!(rt.find("album-confirm").is_some());
        rt.key(Key::Escape.into());
        rt.key_up(Key::Escape.into());
        rt.frame(0.);
        assert!(!menus::visible(&rt.state));
        assert!(rt.state.menus.rating_album.is_none());
        assert!(commands.next().is_none());

        for (key, status) in [
            ("album-like", Like),
            ("album-remove-likes", Indifferent),
            ("album-dislike", Dislike),
            ("album-remove-dislikes", Indifferent),
        ] {
            rt.click("album-tools");
            rt.click(key);
            assert!(rt.find("album-confirm").is_some());
            assert!(commands.next().is_none());
            rt.click("album-confirm");
            assert!(
                matches!(commands.next(), Some(Action::RateAlbum(ids, actual, source))
                if ids == [track.id.clone()] && actual == status && menus::current(&rt.state, &source))
            );
            rt.update(|s, _| {
                s.event(UiEvent::AlbumRating {
                    id: track.id.clone(),
                    result: Ok(status),
                    finished: true,
                })
            });
            rt.frame(0.);
            assert_eq!(menus::rating(&rt.state, &track), status);
            rt.click("album-tools");
            rt.click(key);
            assert!(!menus::visible(&rt.state));
            assert!(commands.next().is_none());
        }
    }

    fn start_job(s: &mut State) -> Vec<TrackId> {
        s.menus.rating_album = Some(Job {
            action: AlbumAction::LikeAll,
            total: 8,
            done: 0,
            failure: None,
        });
        (0..8).map(|i| TrackId(i.to_string())).collect()
    }

    #[test]
    fn first_failure_stops_new_writes_and_counts_late_successes_after_navigation() {
        let mut s = crate::probe::start("album", true).unwrap();
        let ids = start_job(&mut s);
        s.navigate(Page::Settings);
        for i in [1, 0, 3, 2] {
            s.event(UiEvent::AlbumRating {
                id: ids[i].clone(),
                result: if i == 0 {
                    Err(ApiError::Network(String::new()))
                } else {
                    Ok(Like)
                },
                finished: i == 2,
            });
        }
        assert!(s.menus.rating_album.is_none());
        assert_eq!(
            s.toast.as_ref().unwrap().0,
            tr!("Stopped after {} of {}: {}", 3, 8, tr!("no connection"))
        );
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(
                menus::confirmed_rating(&s, id),
                (1..=3).contains(&i).then_some(Like)
            );
        }
    }

    #[test]
    fn identity_change_discards_the_job_and_its_late_replies() {
        let mut s = crate::probe::start("album", true).unwrap();
        let ids = start_job(&mut s);
        s.event(UiEvent::Account { signed_in: false });
        assert!(s.menus.rating_album.is_none());
        s.event(UiEvent::AlbumRating {
            id: ids[0].clone(),
            result: Ok(Like),
            finished: true,
        });
        assert!(
            ids.iter()
                .all(|id| menus::confirmed_rating(&s, id).is_none())
        );
    }
}
