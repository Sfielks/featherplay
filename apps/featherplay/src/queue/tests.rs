use featherplay_core::model::{LikeStatus, TrackId, VideoType};

use super::*;

fn track(i: usize) -> Track {
    Track {
        id: TrackId(i.to_string()),
        title: format!("Song {i}"),
        artists: vec![],
        album: None,
        duration: None,
        video_type: VideoType::Song,
        thumbnail: None,
        like: LikeStatus::Indifferent,
        counterpart: None,
        library: None,
        explicit: false,
    }
}

#[test]
fn repeats_are_distinct_starts_and_only_confirmed_ratings_follow_them() {
    let mut q = Queue::default();
    let song = track(1);
    let start = UiEvent::TrackStarted(Box::new(song.clone()));
    q.observe(&start);
    q.previous.refresh(&track(2));
    assert!(q.previous.tracks.is_empty());
    q.observe(&start);
    q.observe(&UiEvent::RatingResult(
        song.id.clone(),
        Some(LikeStatus::Like),
    ));
    let mut credits = song.clone();
    credits.title = "Updated".into();
    credits.like = LikeStatus::Dislike;
    q.previous.refresh(&credits);
    q.observe(&UiEvent::RatingResult(song.id, None));
    q.observe(&UiEvent::TrackStarted(Box::new(track(3))));
    let p = &mut q.previous;
    assert_eq!(p.tracks.len(), 2);
    assert_eq!(p.tracks[0].title, song.title);
    assert_eq!(p.tracks[1].title, "Updated");
    p.toggle(p.revision);
    for i in 0..2 {
        assert_eq!(p.shown(i, p.revision).unwrap().like, LikeStatus::Like);
    }
}

#[test]
fn an_evicted_row_or_a_collapsed_list_invalidates_the_press() {
    let mut p = Previous::default();
    for i in 0..=LIMIT {
        p.started(track(i));
    }
    p.toggle(p.revision);
    let before = p.revision;
    p.started(track(LIMIT + 1));
    assert_eq!(p.tracks.len(), 50);
    assert_eq!(p.tracks.front(), Some(&track(1)));
    assert_eq!(p.tracks.back(), Some(&track(LIMIT)));
    assert!(p.shown(0, before).is_none());
    assert!(p.shown(LIMIT, p.revision).is_none());
    let before = p.revision;
    p.toggle(before);
    assert!(p.shown(0, p.revision).is_none());
    p.toggle(p.revision);
    assert!(p.shown(0, before).is_none());
}

#[test]
fn a_reconnect_preserves_plays_only_while_the_login_and_identity_match() {
    let mut q = Queue::default();
    q.account(Some(1));
    q.previous.started(track(0));
    q.observe(&UiEvent::Unreachable);
    q.account(Some(1));
    assert!(q.previous.last.is_some());
    q.account(Some(2));
    assert!(q.previous.last.is_none());
    for event in [UiEvent::AskIdentity, UiEvent::Identity(Default::default())] {
        q.previous.started(track(3));
        q.observe(&event);
        assert!(q.previous.last.is_none());
    }
    q.previous.started(track(4));
    q.account(None);
    assert!(q.previous.last.is_none());
}

fn room(host: bool) -> TogetherView {
    TogetherView {
        host,
        phase: TogetherPhase::Open,
        code: Some("first".into()),
        link: None,
        you: None,
        members: vec![],
        settings: Default::default(),
        host_away: false,
        host_due: None,
        following: false,
        catching_up: false,
        sitting_out: None,
        other_copy: false,
        cant_hear: vec![],
        suggest_lock: false,
        rejoin_due: None,
    }
}

#[test]
fn a_paused_guest_keeps_history_until_the_host_changes_or_the_room_is_lost() {
    let mut q = Queue::default();
    let mut room = room(true);
    q.previous.started(track(0));
    q.room(None, Some(&room));
    assert!(q.previous.last.is_some());
    room.host = false;
    q.room(None, Some(&room));
    assert!(q.previous.last.is_none());
    q.previous.started(track(1));
    q.previous.started(track(2));
    q.previous.toggle(q.previous.revision);
    let shown = q.previous.revision;
    let mut reconnect = room.clone();
    reconnect.phase = TogetherPhase::Reconnecting;
    q.room(Some(&room), Some(&reconnect));
    assert!(q.previous.shown(0, shown).is_some());
    room.code = Some("second".into());
    q.room(Some(&reconnect), Some(&room));
    assert!(q.previous.last.is_none() && q.previous.tracks.is_empty());
    q.previous.started(track(1));
    q.previous.started(track(2));
    q.previous.toggle(q.previous.revision);
    assert!(q.previous.shown(0, shown).is_none());
    let mut lost = room.clone();
    lost.phase = TogetherPhase::Lost;
    q.room(Some(&room), Some(&lost));
    assert!(q.previous.last.is_none() && !q.previous.expanded);
}

#[cfg(feature = "probe")]
#[test]
fn replay_uses_the_previous_occurrence_and_keeps_its_duplicate_up_next() {
    use rune::{Env, tooling::HeadlessScopeGuard};
    use std::time::{Duration, Instant};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("queue", true).unwrap();
    let upcoming = s.player.as_ref().unwrap().upcoming.clone();
    let mut past = upcoming[0].clone();
    past.title = "Earlier performance".into();
    let current = s.current().unwrap().clone();
    s.event(UiEvent::TrackStarted(Box::new(past.clone())));
    s.event(UiEvent::TrackStarted(Box::new(current)));
    s.event(UiEvent::RatingResult(
        past.id.clone(),
        Some(LikeStatus::Like),
    ));
    s.event(UiEvent::RatingResult(past.id.clone(), None));
    let mut rt = crate::shell::app(s).headless_runtime((1100., 800.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("previous-rows").is_none());
    rt.click("previous-toggle");
    let history = &rt.state.queue.previous;
    let key = format!("replay-{}-{}", history.revision, history.tracks.len() - 1);
    rt.click(&key);
    let deadline = Instant::now() + Duration::from_secs(10);
    while rt.state.current().is_none_or(|t| t.title != past.title) {
        assert!(
            Instant::now() < deadline,
            "the chosen previous play never became current"
        );
        std::thread::park_timeout(Duration::from_millis(5));
        rt.frame(0.005);
    }
    let replayed = rt.state.current().unwrap();
    assert_eq!(replayed.id, past.id);
    assert_eq!(replayed.like, LikeStatus::Like);
    assert_eq!(rt.state.player.as_ref().unwrap().upcoming, upcoming);
}

#[cfg(feature = "probe")]
#[test]
fn a_guest_press_on_history_opens_the_song_menu_without_replaying() {
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("queue", true).unwrap();
    s.event(UiEvent::Together(Some(Box::new(room(false)))));
    let current = s.current().unwrap().clone();
    s.event(UiEvent::TrackStarted(Box::new(track(7))));
    s.event(UiEvent::TrackStarted(Box::new(current)));
    let mut rt = crate::shell::app(s).headless_runtime((1100., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rt.click("previous-toggle");
    let key = format!("replay-{}-0", rt.state.queue.previous.revision);
    let actions = rt.state.transport.capture_actions();
    rt.click(&key);
    rt.state.transport.restore_actions();
    assert!(
        actions.is_empty(),
        "a guest must leave the host's queue alone"
    );
    assert!(rt.find_by_role("dialog", "Song 7").is_ok());
    assert!(rt.find("song-play").is_none());
}

#[cfg(feature = "probe")]
#[test]
fn saving_up_next_sends_the_source_name_and_chosen_privacy() {
    use featherplay_controller::controller::{Action, PlaylistAction};
    use featherplay_ytm::PlaylistPrivacy;
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-queue", true).unwrap();
    s.player.as_mut().unwrap().queue.playing_from.label = "My road trip".into();
    let mut rt = crate::shell::app(s).headless_runtime((1100., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rt.click("save-queue");
    rt.click_by_role("button", &rt.state.tr("Unlisted"));
    let mut actions = rt.state.transport.capture_actions();
    rt.click("playlist-submit");
    rt.state.transport.restore_actions();
    assert!(matches!(
        actions.try_recv(),
        Ok(Action::PlaylistFrom(
            PlaylistAction::SaveQueueAsPlaylist {
                title: Some(name),
                privacy: PlaylistPrivacy::Unlisted,
            }, source
        )) if name == "My road trip" && rt.state.transport.catalog.accepts_write(&source)
    ));
    assert!(!crate::playlists::dialog_open(&rt.state));
}

#[cfg(feature = "probe")]
#[test]
fn long_queue_metadata_leaves_room_for_the_duration() {
    use rune::{Env, tooling::HeadlessScopeGuard};
    use std::time::Duration;

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-queue", true).unwrap();
    s.settings.zoom = 150;
    let mut song = track(42);
    song.title = "Concert recording".repeat(12);
    song.duration = Some(Duration::from_secs(36_000));
    let title = song.title.clone();
    s.player.as_mut().unwrap().upcoming = vec![song].into();
    let mut rt = crate::shell::app(s).headless_runtime((860., 750.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    let elements = rt.elements();
    let text = |value: &str| {
        elements
            .iter()
            .find(|e| e.text.as_deref() == Some(value))
            .unwrap()
    };
    let name = text(&title);
    let clock = text("10:00:00");
    assert!(name.text_cut && !clock.text_cut);
    assert_eq!(name.help.as_ref(), Some(&title));
    let right = clock.rect[0] + clock.rect[2] - clock.inset[2];
    assert!(name.rect[0] + name.rect[2] + 8. <= right - clock.text_size.unwrap()[0]);
}

/// Every key a row has, and the focus and the picks that go with their songs
/// when the list changes.
#[cfg(feature = "probe")]
#[test]
fn up_next_can_be_played_picked_and_moved_from_the_keyboard() {
    use rune::{Env, Key, KeyEvent, Mods, Runtime, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let state = crate::probe::start("queue", true).unwrap();
    let mut rt = crate::shell::app(state).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    let press = |rt: &mut Runtime<State>, key: Key, mods: Mods| {
        let event = KeyEvent { key, mods };
        rt.key(event.clone());
        rt.key_up(event);
        rt.frame(0.15);
    };
    let ids = |s: &State| -> Vec<_> {
        let coming = &s.player.as_ref().unwrap().upcoming;
        coming.iter().map(|t| t.id.clone()).collect()
    };
    let changed = |rt: &mut Runtime<State>, was: &[TrackId]| {
        crate::probe::wait(&mut rt.state, |s| Ok(ids(s) != was)).unwrap();
        rt.update(|_, _| {});
        rt.frame(0.15);
        rt.frame(0.15);
    };
    let picked = |s: &State| -> Vec<_> { (0..5).filter(|&i| s.queue.picks.has(i)).collect() };
    let old = ids(&rt.state);

    rt.update(|_, tx| tx.focus("upcoming-1", true));
    press(&mut rt, Key::ContextMenu, Mods::NONE);
    assert!(rt.find("song-up").is_some() && rt.find("song-down").is_some());
    press(&mut rt, Key::Escape, Mods::NONE);
    assert_eq!(rt.presented_focus_key(), Some("upcoming-1"));

    press(&mut rt, Key::Text(" ".into()), Mods::NONE);
    assert!(!rt.state.player.as_ref().unwrap().playing);
    press(&mut rt, Key::Down, Mods::SHIFT);
    assert_eq!(picked(&rt.state), [1, 2]);
    assert_eq!(rt.presented_focus_key(), Some("upcoming-2"));

    press(&mut rt, Key::Up, Mods::ALT);
    changed(&mut rt, &old);
    let moved = ids(&rt.state);
    assert_eq!(moved[..4], [1, 2, 0, 3].map(|i: usize| old[i].clone()));
    assert_eq!(picked(&rt.state), [0, 1]);
    assert_eq!(rt.presented_focus_key(), Some("upcoming-1"));

    // Escape lets go of them, and only then of what is behind.
    press(&mut rt, Key::Escape, Mods::NONE);
    assert!(picked(&rt.state).is_empty() && rt.state.queue_visible());

    press(&mut rt, Key::Enter, Mods::NONE);
    changed(&mut rt, &moved);
    assert_eq!(rt.state.current().unwrap().id, moved[1]);
    assert_eq!(rt.presented_focus_key(), Some("upcoming-0"));
    let left = ids(&rt.state);
    press(&mut rt, Key::Delete, Mods::NONE);
    changed(&mut rt, &left);
    assert_eq!(ids(&rt.state), left[1..]);
}

/// The list that comes after a drop has every row where it was on the way, so
/// none of them jumps.
#[cfg(feature = "probe")]
#[test]
fn rows_give_way_to_a_dragged_song_and_stay_there_when_the_list_has_changed() {
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut state = crate::probe::start("queue", true).unwrap();
    state.settings.reduce_motion = featherplay_store::ReduceMotion::Off;
    let mut rt = crate::shell::app(state).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.frame(0.);
    rt.frame(0.5);
    let y = |rt: &Runtime<State>, i: usize| rt.presented(&format!("upcoming-{i}")).unwrap().0[1];
    let first = |s: &State| s.player.as_ref().unwrap().upcoming[0].id.clone();
    let button = |rt: &Runtime<State>| rt.presented("remove-0").unwrap().0[1] - y(rt, 0);
    let rest = [0, 1, 2, 3].map(|i| y(&rt, i));
    let apart = button(&rt);
    let song = first(&rt.state);
    let (x, from) = rt.find("upcoming-0").unwrap();
    rt.pointer_down(x, from);
    rt.pointer_move(x, from + 8.);
    rt.frame(1. / 60.);
    let over = from + rest[2] - rest[0];
    rt.pointer_move(x, over);
    let mut between = false;
    for _ in 0..40 {
        rt.frame(1. / 60.);
        between |= y(&rt, 2) < rest[2] && y(&rt, 2) > rest[1];
    }
    assert!(between, "it jumped aside");
    assert_eq!([1, 2, 3].map(|i| y(&rt, i)), [rest[0], rest[1], rest[3]]);

    // Let go below its place, before the list has changed.
    rt.pointer_up(x, over + 10.);
    rt.frame(0.);
    assert_eq!([1, 2, 3].map(|i| y(&rt, i)), [rest[0], rest[1], rest[3]]);
    let dropped = y(&rt, 0) - rest[2];
    assert!(dropped > 0. && dropped <= 10., "{dropped} from its place");
    assert_eq!(button(&rt), apart, "its buttons stayed behind");
    crate::probe::wait(&mut rt.state, |s| Ok(first(s) != song)).unwrap();
    rt.update(|_, _| {});
    rt.frame(1. / 60.);
    assert_eq!([0, 1, 3].map(|i| y(&rt, i)), [rest[0], rest[1], rest[3]]);
    let left = y(&rt, 2) - rest[2];
    assert!(left > 0. && left <= 10., "{left} from its place");
    rt.frame(0.1);
    for _ in 0..40 {
        rt.frame(1. / 60.);
    }
    assert_eq!(y(&rt, 2), rest[2]);
}

#[cfg(feature = "probe")]
#[test]
fn play_next_follows_one_unambiguous_queue_advance_only() {
    use featherplay_controller::controller::{Action, PlayerState};
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-queue", true).unwrap();
    let mut player = s.player.clone().unwrap();
    player.current = Some(track(0));
    player.upcoming = vec![track(1), track(2), track(3), track(4)].into();
    s.event(UiEvent::Player(player.clone()));
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    let open = |rt: &mut rune::Runtime<State>, player: &PlayerState| {
        rt.update(|s, _| {
            s.event(UiEvent::Player(Box::new(player.clone())));
            let source = s.source();
            Song::Upcoming(3, s.queue.revision).menu(s, &source);
        });
        rt.frame(0.);
        assert!(rt.find("song-next").is_some());
    };
    let mut next = player.clone();
    next.current = Some(track(1));
    next.upcoming = player.upcoming[1..].into();
    open(&mut rt, &player);
    rt.update(|s, _| s.event(UiEvent::Player(next.clone())));
    rt.frame(0.);
    assert!(rt.find("song-next").is_some());
    assert!(rt.find("song-up").is_none());
    let mut actions = rt.state.transport.capture_actions();
    rt.click("song-next");
    let edits: Vec<_> = std::iter::from_fn(|| actions.try_recv().ok())
        .filter(|action| matches!(action, Action::QueueFrom(..) | Action::Queue(_)))
        .collect();
    assert!(matches!(edits.as_slice(),
        [Action::QueueFrom(QueueAction::PlayNextUpcoming(rows), _, shown)]
            if rows == &[2] && shown == &next.upcoming));

    open(&mut rt, &player);
    rt.state.transport.catalog.replace_queue();
    rt.update(|s, _| s.event(UiEvent::Player(next.clone())));
    rt.frame(0.);
    assert!(rt.find("song-next").is_none());

    open(&mut rt, &player);
    rt.update(|s, _| {
        s.event(UiEvent::Together(Some(Box::new(room(false)))));
        s.event(UiEvent::Player(next.clone()));
    });
    rt.frame(0.);
    assert!(rt.find("song-next").is_none());
    rt.update(|s, _| s.event(UiEvent::Together(None)));

    player.upcoming = vec![track(1), track(4), track(3), track(4)].into();
    next.upcoming = player.upcoming[1..].into();
    open(&mut rt, &player);
    rt.update(|s, _| s.event(UiEvent::Player(next)));
    rt.frame(0.);
    assert!(rt.find("song-next").is_none());
}

#[cfg(feature = "probe")]
#[test]
fn related_plays_the_chosen_radio_and_refreshes_for_the_new_song() {
    use rune::{Env, tooling::HeadlessScopeGuard};
    use std::time::{Duration, Instant};

    let _scope = HeadlessScopeGuard::enter();
    let mut state = crate::probe::start("now-playing", true).unwrap();
    state.settings.nowplaying_side_open = true;
    let seed = state.current().unwrap().clone();
    let mut rt = crate::shell::app(state).headless_runtime((1100., 800.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("queue-scroll").is_some());
    rt.click("queue-tab-related");
    let deadline = Instant::now() + Duration::from_secs(10);
    while rt.find("related-1").is_none() {
        assert!(Instant::now() < deadline, "missing recommendations");
        std::thread::park_timeout(Duration::from_millis(5));
        rt.frame(0.005);
    }
    let rows = related::rows(&rt.state).unwrap();
    assert!(rows.iter().all(|t| t.id != seed.id));
    let chosen = rows[1].id.clone();
    rt.click("queue-tab-up-next");
    assert!(rt.find("queue-scroll").is_some());
    rt.click("queue-tab-related");
    assert!(!rt.state.queue.related.loading());
    rt.click("related-1");
    while rt.state.current().is_none_or(|t| t.id != chosen) || related::rows(&rt.state).is_none() {
        assert!(Instant::now() < deadline, "radio did not refresh");
        std::thread::park_timeout(Duration::from_millis(5));
        rt.frame(0.005);
    }
    let playing = rt.state.player.as_ref().unwrap();
    assert!(playing.radio);
    assert_eq!(
        playing.queue.playing_from.label,
        rt.state.tr("{} radio").replace("{}", &seed.display_title())
    );
    assert!(
        related::rows(&rt.state)
            .unwrap()
            .iter()
            .all(|t| t.id != chosen)
    );
    rt.state
        .post()
        .send(|s| s.event(UiEvent::Together(Some(Box::new(room(false))))));
    rt.frame(1. / 60.);
    assert!(rt.state.following());
    rt.click("related-0");
    assert!(crate::menus::visible(&rt.state));
    assert_eq!(rt.state.current().unwrap().id, chosen);
}

#[cfg(feature = "probe")]
#[test]
fn related_rejects_a_reply_when_the_catalog_changed_before_the_account_event() {
    use featherplay_controller::fixtures::{FixtureSet, Fixtures};
    use std::time::{Duration, Instant};

    let mut state = crate::probe::start("now-playing", true).unwrap();
    state.settings.nowplaying_side_open = true;
    state.queue.tab = Tab::Related;
    sync(&mut state);
    assert!(state.queue.related.loading());
    let next = Fixtures::load_set(FixtureSet::Demo).unwrap();
    state
        .transport
        .catalog
        .set(Source::Fixtures(Arc::new(next)));
    let deadline = Instant::now() + Duration::from_secs(10);
    while state.queue.related.loading() {
        assert!(Instant::now() < deadline, "radio lookup did not finish");
        std::thread::park_timeout(Duration::from_millis(5));
        state.drain();
    }
    assert!(related::rows(&state).is_none());
}

#[test]
fn positional_edits_check_both_indices_owner_and_revision() {
    let resolve = |edit: Edit| edit.resolve(7, 7, 3, false);
    assert!(matches!(
        resolve(Edit::Next(2)),
        Some(QueueAction::PlayNextUpcoming(rows)) if rows == [2]
    ));
    assert!(matches!(
        resolve(Edit::Move { from: 2, to: 0 }),
        Some(QueueAction::Move { from, to: 0 }) if from == [2]
    ));
    for edit in [
        Edit::Play(3),
        Edit::Remove(3),
        Edit::Next(3),
        Edit::Move { from: 3, to: 0 },
        Edit::Move { from: 0, to: 3 },
        Edit::Move { from: 0, to: 0 },
    ] {
        assert!(resolve(edit).is_none());
    }
    for edit in [
        Edit::Play(0),
        Edit::Remove(0),
        Edit::Next(1),
        Edit::Move { from: 0, to: 1 },
        Edit::Clear,
    ] {
        assert!(resolve(edit).is_some());
        assert!(edit.resolve(6, 7, 3, false).is_none());
        assert!(edit.resolve(7, 7, 3, true).is_none());
        assert!(edit.resolve(7, 7, 0, false).is_none());
    }
}

#[cfg(feature = "probe")]
#[test]
fn wide_home_fills_a_short_queue_from_the_same_radio_without_replaying_queued_rows() {
    use featherplay_controller::controller::{Action, QueueAction};
    use rune::{Env, tooling::HeadlessScopeGuard};
    use std::time::{Duration, Instant};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-home", true).unwrap();
    let player = s.player.as_mut().unwrap();
    let first = player.upcoming[0].clone();
    let second = player.upcoming[1].id.clone();
    player.upcoming = Vec::new().into();
    let mut rt = crate::shell::app(s).headless_runtime((2560., 1200.), Env::new(true, 1.));
    rt.frame(0.);
    let deadline = Instant::now() + Duration::from_secs(3);
    while rt.find("home-related-2").is_none() {
        assert!(
            Instant::now() < deadline,
            "missing recommendations for an empty queue"
        );
        std::thread::park_timeout(Duration::from_millis(5));
        rt.frame(0.005);
    }
    assert!(rt.find("home-next-0").is_none());
    rt.update(move |s, _| s.player.as_mut().unwrap().upcoming = vec![first].into());
    rt.frame(0.);
    assert!(rt.find("home-next-0").is_some());
    assert!(rt.find("home-related-1").is_some());
    assert!(rt.find("home-related-2").is_none());
    // Rune dispatches a released button by its path on the next frame.
    // Deliver the background on that frame, before the queued press.
    rt.update(|s, _| {
        crate::art::reset(s);
        s.update_theme();
    });
    rt.frame(0.);
    let mut actions = rt.state.transport.capture_actions();
    let (x, y) = rt.find("home-related-0").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    assert!(rt.find("home-field").is_none());
    while crate::art::sleeve(&rt.state).is_none() {
        assert!(Instant::now() < deadline, "missing sleeve");
        std::thread::park_timeout(Duration::from_millis(2));
        rt.state.drain();
    }
    rt.state.post().send(|s| s.update_theme());
    rt.frame(0.);
    assert!(rt.find("home-field").is_some());
    assert_eq!(rt.find("home-related-0"), Some((x, y)));
    let sent: Vec<_> = std::iter::from_fn(|| actions.try_recv().ok())
        .filter(|action| !matches!(action, Action::Prepare(_)))
        .collect();
    assert!(
        matches!(sent.as_slice(),
        [Action::QueueFrom(QueueAction::PlayFrom { tracks, start: 1, radio: true, .. }, _, _)]
        if tracks[1].id == second),
        "expected one play at the first unqueued recommendation, got {sent:?}"
    );
}
