use featherplay_controller::controller::{TogetherPhase, UiEvent};
use rune::{Env, tooling::HeadlessScopeGuard};

use super::ceilings::settle;
use crate::{art, home, rooms, shell};

#[test]
fn catch_up_loads_stationary_rows_and_restores_the_hosts_new_cover() {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::start("still-queue", true).unwrap();
    // Keep shelves and shortcuts from preloading the same six demo covers.
    home::reset(&mut state);
    home::library(
        &mut state.home,
        &[],
        featherplay_store::LibraryList::Playlists,
    );
    state.settings.shortcuts = false;
    let mut guest = rooms::tests::room(false, TogetherPhase::Open);
    guest.following = false;
    state.event(UiEvent::Together(Some(guest.clone())));
    let mut player = state.player.clone().unwrap();
    let mut first = player.upcoming[0].clone();
    let mut second = player.upcoming[1].clone();
    let first_fallback = first.thumbnail.take().unwrap();
    let second_fallback = second.thumbnail.take().unwrap();
    let late = player.upcoming[4].thumbnail.clone().unwrap();
    let promoted = player.upcoming[3].thumbnail.clone().unwrap();
    player.upcoming = vec![first.clone(), second.clone()].into();

    // The host's Player event can arrive before the following flag. Demo
    // IDs resolve to local artwork in place of the video thumbnail.
    state.event(UiEvent::Player(player.clone()));
    let mut rt = shell::app(state).headless_runtime((1568., 960.), Env::new(true, 1.));
    rt.frame(0.);
    let row = rt.find("upcoming-0").unwrap();
    guest.following = true;
    rt.update(|s, _| s.event(UiEvent::Together(Some(guest))));
    settle(&mut rt);
    assert_eq!(rt.find("upcoming-0"), Some(row));
    let fallback = art::accent_for(&rt.state, &first_fallback).unwrap();
    assert!(art::accent_for(&rt.state, &second_fallback).is_some());

    // Home shows its own Up next when the panel closes. Upgrade an
    // existing row in place, keeping both IDs and their order unchanged.
    rt.update(|s, _| s.toggle_queue());
    settle(&mut rt);
    let home_row = rt.find("home-next-1").unwrap();
    assert!(art::accent_for(&rt.state, &late).is_none());
    second.thumbnail = Some(late.clone());
    player.upcoming = vec![first.clone(), second].into();
    rt.update(|s, _| s.event(UiEvent::Player(player.clone())));
    settle(&mut rt);
    assert_eq!(rt.find("home-next-1"), Some(home_row));
    assert!(art::accent_for(&rt.state, &late).is_some());

    // Hiding trims the cache. Advance while hidden and restore with the
    // album cover supplied by the host for the former first row.
    rt.update(|s, _| s.toggle_queue());
    settle(&mut rt);
    assert!(rt.find("upcoming-0").is_some());
    rt.state.desktop.hidden = true;
    rt.frame(1. / 60.);
    assert!(rt.state.hidden);
    first.thumbnail = Some(promoted.clone());
    player.current = Some(first);
    player.upcoming = Vec::new().into();
    rt.state.event(UiEvent::Player(player));
    rt.state.desktop.hidden = false;
    settle(&mut rt);
    assert!(rt.find("current").is_some() && rt.find("upcoming-0").is_none());
    let current = art::accent(&rt.state).unwrap();
    assert_eq!(art::accent_for(&rt.state, &promoted), Some(current));
    assert_ne!(current, fallback);
}
