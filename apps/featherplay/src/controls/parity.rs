//! Main-window controls with frozen playback and the offline action recorder.
use std::time::Duration;

use featherplay_controller::controller::{Action, SleepAction, SleepKind, SleepState, UiEvent};
use featherplay_controller::place::Place;
use featherplay_core::model::{AlbumId, RepeatMode};
use rune::{Env, Runtime, WheelEvent, tooling::HeadlessScopeGuard};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{State, shell};

fn window(width: f32) -> Runtime<State> {
    let s = crate::probe::start("still-home", true).unwrap();
    featherplay_core::i18n::select("en");
    let mut rt = shell::app(s).headless_runtime((width, 680.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    rt
}

fn report(rt: &mut Runtime<State>, event: UiEvent) {
    rt.update(|s, _| s.event(event));
    rt.frame(0.);
}

// Home may prepare visible songs while a gesture settles.
fn sent(actions: &mut UnboundedReceiver<Action>) -> Vec<Action> {
    std::iter::from_fn(|| actions.try_recv().ok())
        .filter(|a| !matches!(a, Action::Prepare(_)))
        .collect()
}

fn shows(rt: &Runtime<State>, text: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| !e.exiting && e.opacity > 0. && !e.text_cut && e.text.as_deref() == Some(text))
}

#[test]
fn like_toggles_twice_before_the_first_reply_and_recovers_on_failure() {
    use featherplay_core::model::LikeStatus::{Indifferent, Like};

    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(1100.);
    let mut player = rt.state.player.clone().unwrap();
    let track = player.current.as_mut().unwrap();
    track.like = Indifferent;
    let id = track.id.clone();
    report(&mut rt, UiEvent::Player(player.clone()));
    let mut actions = rt.state.transport.capture_actions();
    rt.click("like");
    assert!(
        rt.find_by_role_in("player-bar", "button", "Remove like")
            .is_ok()
    );
    report(&mut rt, UiEvent::Player(player.clone()));
    rt.click("like");
    let requests = sent(&mut actions);
    assert!(
        matches!(requests.as_slice(),
            [Action::RateFrom(a, Like, _), Action::RateFrom(b, Indifferent, _)]
            if a == &id && b == &id),
        "expected Like then remove like, got {requests:?}"
    );
    assert!(rt.find_by_role_in("player-bar", "button", "Like").is_ok());
    report(&mut rt, UiEvent::RatingResult(id.clone(), Some(Like)));
    player.current.as_mut().unwrap().like = Like;
    report(&mut rt, UiEvent::Player(player));
    assert!(rt.find_by_role_in("player-bar", "button", "Like").is_ok());
    report(&mut rt, UiEvent::RatingResult(id, None));
    assert!(
        rt.find_by_role_in("player-bar", "button", "Remove like")
            .is_ok()
    );
}

#[test]
fn pending_ratings_survive_earlier_failures_and_track_changes_but_not_account_changes() {
    use featherplay_core::model::LikeStatus::{Dislike, Indifferent, Like};

    let mut s = crate::probe::start("still-home", true).unwrap();
    let mut actions = s.transport.capture_actions();
    let mut player = s.player.clone().unwrap();
    let first = player.current.as_mut().unwrap();
    first.like = Dislike;
    let first = first.clone();
    s.event(UiEvent::Player(player.clone()));
    assert!(s.rate(&first, Like, s.source()));
    assert!(s.rate(&first, Indifferent, s.source()));
    s.event(UiEvent::RatingResult(first.id.clone(), None));
    assert_eq!(s.current().unwrap().like, Indifferent);
    assert_eq!(crate::menus::confirmed_rating(&s, &first.id), None);

    let mut other = player.clone();
    let second = other.current.as_mut().unwrap();
    second.id.0.push_str("-other");
    second.like = Indifferent;
    let second = second.clone();
    s.event(UiEvent::Player(other));
    assert!(s.rate(&second, Like, s.source()));
    // A concurrent album write is confirmed, but does not settle a click.
    crate::menus::confirm_rating(&mut s, &first.id, Like);
    assert_eq!(crate::menus::rating(&s, &first), Indifferent);
    s.event(UiEvent::RatingResult(first.id.clone(), None));
    assert_eq!(s.current().unwrap().like, Like);
    s.event(UiEvent::Player(player));
    assert_eq!(s.current().unwrap().like, Like);
    assert_eq!(sent(&mut actions).len(), 3);

    s.event(UiEvent::Identity(featherplay_ytm::Identity::default()));
    assert_eq!(s.current().unwrap().like, Dislike);
    assert_eq!(crate::menus::rating(&s, &second), Indifferent);
    drop(actions);
    assert!(!s.rate(&first, Like, s.source()));
    assert_eq!(s.current().unwrap().like, Dislike);
}

#[test]
fn sleep_timer_follows_the_setting_and_controller_through_fade_and_off() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(1000.);
    assert!(rt.find("sleep").is_none());
    rt.update(|s, _| s.settings.sleep_timer = true);
    rt.frame(0.);
    let mut actions = rt.state.transport.capture_actions();
    rt.click_by_role_in("player-bar", "button", "Sleep timer");
    assert!(rt.find("sleep-list").is_none(), "radio has no list end");
    rt.click_by_role_in("bar-popup", "button", "30 min");
    assert!(rt.find("bar-popup").is_none());
    assert!(matches!(
        sent(&mut actions).as_slice(),
        [Action::Sleep(SleepAction::Minutes(30))]
    ));

    let timer = SleepState {
        kind: SleepKind::Time,
        minutes: 24,
        fading: false,
        left: Duration::from_secs(23 * 60 + 10),
    };
    report(&mut rt, UiEvent::Sleep(Some(timer)));
    let at = rt.state.controls.sleep_at.clone();
    assert!(!at.is_empty());
    rt.click_by_role_in("player-bar", "button", "24 min left");
    assert!(shows(&rt, &format!("Pauses at {at} (in 24 min)")));
    report(
        &mut rt,
        UiEvent::Sleep(Some(SleepState {
            fading: true,
            ..timer
        })),
    );
    assert!(shows(&rt, "Fading out"));
    rt.click_by_role_in("bar-popup", "button", "Turn off");
    assert!(rt.find("bar-popup").is_none());
    assert!(
        rt.find_by_role_in("player-bar", "button", "Fading out")
            .is_ok()
    );
    report(&mut rt, UiEvent::Sleep(None));
    assert!(
        rt.find_by_role_in("player-bar", "button", "Sleep timer")
            .is_ok()
    );
    assert!(matches!(
        sent(&mut actions).as_slice(),
        [Action::Sleep(SleepAction::Off)]
    ));
}

#[test]
fn mini_button_follows_tray_availability_and_fits_beside_the_transport() {
    let _scope = HeadlessScopeGuard::enter();
    for (width, zoom) in [(1280., 100), (1000., 100), (860., 150)] {
        let mut rt = window(width);
        assert!(rt.find("bar-mini").is_none());
        rt.update(|s, _| {
            s.settings.zoom = zoom;
            s.settings.sleep_timer = true;
            s.settings.lyrics = true;
            s.desktop.has_tray = false;
        });
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let rect = |key| rt.presented(key).unwrap().0;
        let [x, y, w, h] = rect("bar-mini");
        let [sleep, top, ..] = rect("sleep");
        if zoom == 100 {
            assert_eq!((w, h), (36., 36.));
            assert_eq!(sleep - x, 40.);
        }
        assert!(x + w <= sleep && y == top);
        let [left, _, cover, _] = rect("bar-current");
        let [artist, _, link, _] = rt
            .presented("bar-artist")
            .expect("missing artist at high zoom")
            .0;
        assert!(link >= 32. && artist + link <= left + cover - 11.9);
        let [middle, _, transport, _] = rect("bar-transport");
        let [tools, _, actions, _] = rect("bar-tools");
        let [bar, _, available, _] = rect("player-bar");
        assert!(left + cover <= middle && middle + transport <= tools);
        assert!(tools + actions <= bar + available);
        for key in ["bar-lyrics", "play-on", "volume", "queue"] {
            let [start, _, size, _] = rect(key);
            assert!(start >= tools && start + size <= bar + available, "{key}");
        }
        for open in [true, false] {
            rt.click_by_role_in("player-bar", "button", "Mini player");
            assert_eq!(crate::mini::is_open(&rt.state), open);
        }
        rt.update(|s, _| s.desktop.has_tray = true);
        rt.frame(0.);
        assert!(rt.find("bar-mini").is_none());
    }
}

#[test]
fn three_digit_timer_keeps_minutes_and_names_the_album_end() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(1000.);
    let mut player = rt.state.player.clone().unwrap();
    player.radio = false;
    player.queue.playing_from.page = Some(Place::Album(AlbumId("album".into())));
    rt.state.settings.sleep_timer = true;
    report(&mut rt, UiEvent::Player(player));
    report(
        &mut rt,
        UiEvent::Sleep(Some(SleepState {
            kind: SleepKind::ListEnd,
            minutes: 135,
            fading: false,
            left: Duration::from_secs(135 * 60),
        })),
    );
    let [x, _, w, _] = rt.presented("repeat").unwrap().0;
    let pill = rt
        .find_by_role_in("player-bar", "button", "135 min left")
        .unwrap();
    assert!(pill.rect[0] >= x + w + 8.);
    assert!(shows(&rt, "135 min") || shows(&rt, "135 min left"));
    rt.click_by_role_in("player-bar", "button", "135 min left");
    assert!(shows(&rt, "Pauses when this album ends (in 135 min)"));
    let mut actions = rt.state.transport.capture_actions();
    rt.click_by_role_in("bar-popup", "button", "End of album");
    assert!(matches!(
        sent(&mut actions).as_slice(),
        [Action::Sleep(SleepAction::ListEnd)]
    ));
}

#[test]
fn silence_tip_and_seek_target_follow_the_displayed_mark() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(1100.);
    let duration = rt.state.current().unwrap().duration.unwrap();
    let [x, y, w, h] = rt
        .find_by_role_in("player-bar", "slider", "Seek")
        .unwrap()
        .rect;
    // Inside the minimum eight-point mark, beyond its actual audio interval.
    let (x, y) = (x + w / 2. + 3., y + h / 2.);
    for (marked, fraction) in [(true, 0.501), (false, 0.5 + 3. / w)] {
        let marks = if marked { vec![(0.499, 0.501)] } else { vec![] };
        report(&mut rt, UiEvent::Silences(marks));
        rt.pointer_move(x, y);
        rt.frame(0.);
        rt.frame(0.2);
        let tip = rt.elements().iter().any(|e| {
            e.opacity > 0.
                && !e.text_cut
                && e.text.as_deref().is_some_and(|t| t.ends_with("Silence"))
        });
        assert_eq!(tip, marked);
        let mut actions = rt.state.transport.capture_actions();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.);
        let requests = sent(&mut actions);
        let [Action::SeekTo(at)] = requests.as_slice() else {
            panic!("expected one seek, got {requests:?}")
        };
        assert!(at.abs_diff(duration.mul_f32(fraction)) <= Duration::from_millis(1));
    }
}

#[test]
fn seek_waits_for_stream_duration_and_drops_a_drag_on_track_change() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(1100.);
    let mut player = rt.state.player.clone().unwrap();
    player.current.as_mut().unwrap().duration = None;
    player.position = Duration::ZERO;
    report(&mut rt, UiEvent::Player(player.clone()));
    assert!(rt.find("seek").is_none());
    player.current.as_mut().unwrap().duration = Some(Duration::from_secs(215));
    report(&mut rt, UiEvent::Player(player.clone()));
    assert!(shows(&rt, "3:35") && shows(&rt, "0:00"));
    let (x, y) = rt.find("seek").unwrap();
    let mut actions = rt.state.transport.capture_actions();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 24., y);
    rt.frame(0.);
    assert!(rt.state.controls.scrub.is_some());
    assert_eq!(rt.state.position_ms, 0);
    player.current = Some(player.upcoming[0].clone());
    report(&mut rt, UiEvent::Player(player));
    assert!(rt.state.controls.scrub.is_none());
    rt.pointer_up(x + 24., y);
    rt.frame(0.);
    assert!(sent(&mut actions).is_empty());
}

#[test]
fn wheel_over_narrow_song_area_leaves_home_still_and_mute_restores_the_preview() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(860.);
    rt.state.settings.volume_step = 5;
    rt.state.player.as_mut().unwrap().volume = 0.5;
    let mut actions = rt.state.transport.capture_actions();
    let offset = rt.scroll_offset_f64("home-feed").unwrap();
    let (x, y) = rt.find("bar-current").unwrap();
    rt.wheel_event(
        WheelEvent::new(0., -60.)
            .notch(true)
            .ticks(Some(-1.))
            .at(x, y),
    );
    rt.frame(0.);
    assert_eq!(rt.scroll_offset_f64("home-feed").unwrap(), offset);
    assert_eq!(
        (rt.state.player.as_ref().unwrap().volume * 100.).round() as u8,
        45,
        "wheel at ({x}, {y}), bar {:?}, cover {:?}",
        rt.presented("player-bar"),
        rt.presented("bar-field")
    );
    rt.click_by_role_in("player-bar", "button", "Mute");
    rt.click_by_role_in("player-bar", "button", "Unmute");
    rt.frame(1.5);
    let levels: Vec<_> = sent(&mut actions)
        .into_iter()
        .map(|a| match a {
            Action::SetVolume { value, save } => ((value * 100.).round() as u8, save),
            _ => panic!("unexpected action {a:?}"),
        })
        .collect();
    assert_eq!(levels, [(45, false), (0, true), (45, true)]);
}

#[test]
fn long_song_and_artist_stay_inside_the_hovered_button_when_zoomed() {
    use featherplay_core::model::{ArtistId, ArtistRef};

    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(1568.);
    let mut player = rt.state.player.clone().unwrap();
    let track = player.current.as_mut().unwrap();
    let name = "Long collaboration ".repeat(12);
    let artist = "VeryLongArtistName".repeat(10);
    track.title = name.trim().to_owned();
    track.artists = vec![ArtistRef {
        id: Some(ArtistId("artist".into())),
        name: artist.clone(),
    }];
    report(&mut rt, UiEvent::Player(player));
    for (width, zoom) in [(1568., 100), (860., 100), (860., 150)] {
        rt.set_viewport((width, 680.), 1.);
        rt.update(|s, _| s.settings.zoom = zoom);
        rt.frame(0.);
        let (x, y) = rt.find("bar-current").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.15);
        let [left, _, w, _] = rt.presented("bar-current").unwrap().0;
        let elements = rt.elements();
        for value in [name.trim(), &artist] {
            let item = elements
                .iter()
                .find(|e| e.path.contains("/bar-current/") && e.text.as_deref() == Some(value))
                .unwrap();
            let [x, _, width_text, _] = item.rect;
            let pad = left + w - x - width_text;
            assert!(
                item.text_cut && pad >= 11.9,
                "{width} at {zoom}%, right padding {pad}, text {:?}",
                item.rect
            );
        }
        let [x, _, w_link, _] = rt.presented("bar-artist").unwrap().0;
        assert!(x + w_link <= left + w - 11.9);
        assert!(left + w <= rt.presented("seek").unwrap().0[0]);
    }
}

/// The cover, the transport and the buttons at the right end each have a place
/// of their own, whichever of the buttons are on.
#[test]
fn the_bar_keeps_its_parts_apart_down_to_the_smallest_window() {
    let _scope = HeadlessScopeGuard::enter();
    let mut wrong = Vec::new();
    for width in [480., 500., 520., 573., 640., 860.] {
        for (timer, mini) in [(false, false), (true, false), (true, true)] {
            let mut rt = window(width);
            rt.update(|s, _| {
                s.settings.sleep_timer = timer;
                s.desktop.has_tray = !mini;
            });
            rt.frame(0.);
            let what = format!("{width}, sleep timer {timer}, mini player {mini}");
            let ends = |key: &str| {
                let shown = rt.presented(key).map(|(r, _)| (r[0], r[0] + r[2]));
                shown.unwrap_or_else(|| panic!("no {key} at {what}"))
            };
            assert_eq!(rt.find("sleep").is_some(), timer);
            assert_eq!(rt.find("bar-mini").is_some(), mini);
            let (left, _) = ends("bar-current");
            // The cover lies 8 points in, and is 56 wide.
            let cover = left + 64.;
            let tools = ends("bar-tools");
            let (first, last) = (ends("shuffle").0, ends("repeat").1);
            if first < cover || last > tools.0 || tools.1 > width - 10. {
                wrong.push(format!("{what}: {cover}, {first} to {last}, {tools:?}"));
            }
            for key in ["queue", "play-on", "mute", "like", "bar-lyrics"] {
                assert!(ends(key).1 <= width - 10., "{key} at {what}");
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn repeat_button_cycles_all_three_modes_once_per_click() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(860.);
    let mut actions = rt.state.transport.capture_actions();
    for (label, mode) in [
        ("Repeat off", RepeatMode::All),
        ("Repeat all", RepeatMode::One),
        ("Repeat one", RepeatMode::Off),
    ] {
        rt.click_by_role_in("player-bar", "button", label);
        let requests = sent(&mut actions);
        assert!(
            matches!(requests.as_slice(), [Action::SetRepeat(m)] if *m == mode),
            "{label} at {:?}, focus {:?}, got {requests:?}",
            rt.presented("repeat"),
            rt.presented_focus_key(),
        );
        assert_eq!(rt.state.player.as_ref().unwrap().repeat, mode);
    }
}

#[test]
fn repeat_press_survives_the_arrival_of_cover_art() {
    let _scope = HeadlessScopeGuard::enter();
    // Let the cover load but control exactly when the result reaches the bar.
    let s = crate::probe::start("still-home", true).unwrap();
    let mut rt = Runtime::new(
        s,
        |s, cx| super::bar(s, cx, 860.),
        (860., 98.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    let mut actions = rt.state.transport.capture_actions();
    let (x, y) = rt.find("repeat").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.);
    assert!(rt.find("bar-field").is_none());
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !crate::art::perf_ready(&rt.state) {
        assert!(std::time::Instant::now() < deadline, "missing cover");
        std::thread::park_timeout(Duration::from_millis(2));
        rt.state.drain();
    }
    rt.update(|s, _| s.update_theme());
    rt.frame(0.);
    assert!(rt.find("bar-field").is_some());
    assert_eq!(rt.find("repeat"), Some((x, y)));
    assert!(sent(&mut actions).is_empty());
    rt.pointer_up(x, y);
    rt.frame(0.);
    assert!(matches!(
        sent(&mut actions).as_slice(),
        [Action::SetRepeat(RepeatMode::All)]
    ));
}
