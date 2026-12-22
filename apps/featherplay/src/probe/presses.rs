//! Presses made while a page rises and its covers arrive. Each acts once, on
//! what was under the pointer when it went down. `art::Held` picks the frame
//! the covers land in, so no case waits for a loader or repeats for luck.
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use featherplay_controller::controller::Action;
use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

use crate::{Page, State, art, shell};

const FRAME: f64 = 1. / 60.;
/// Frames after the page opens: it has seven of its eight points left to
/// rise, then about two, then less than one.
const RISING: [usize; 3] = [1, 8, 20];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Between {
    /// Covers land while the button is down.
    CoversWhileDown,
    /// Covers land in the frame that delivers the release.
    CoversOnRelease,
    /// Something else rebuilds the view at both of those moments.
    Commits,
}
use Between::*;

struct Target {
    page: &'static str,
    key: &'static str,
    /// Where to press, from the top left corner. The centre if none.
    at: Option<[f32; 2]>,
    /// How far the hand trembles before it lets go.
    tremble: f32,
    /// How often it acted, from the requests it sent and what it changed.
    acted: fn(&State, &[Action]) -> usize,
}

const MENU: Target = Target {
    page: "album",
    key: "album-tools",
    at: None,
    tremble: 0.,
    acted: |s, _| usize::from(s.menus.album.is_some()),
};
const PLAY: Target = Target {
    page: "playlist",
    key: "browse-play-0",
    at: None,
    tremble: 0.,
    acted: |_, sent| sent.len(),
};
/// Two points above the next row, which rises to the pointer meanwhile.
const ROW: Target = Target {
    page: "playlist",
    key: "playlist-pick-1",
    at: Some([420., 54.]),
    tremble: 1.,
    acted: |s, _| {
        assert!(!crate::playlists::selected(s, 2), "picked the row below");
        usize::from(crate::playlists::selected(s, 1))
    },
};
const CARD: Target = Target {
    page: "explore",
    key: "home-card-0-1",
    at: None,
    tremble: 0.,
    acted: |s, _| usize::from(s.page == Page::List) * (s.browse.visit as usize - 3),
};

fn open(page: &str, width: f32) -> (Runtime<State>, art::Held) {
    let covers = art::Held::new();
    let s = super::start(page, true).unwrap();
    let mut rt = shell::app(s).headless_runtime((width, 900.), Env::new(true, 1.));
    rt.frame(0.);
    // Some pages load before they ask for covers. No time passes meanwhile.
    let deadline = Instant::now() + Duration::from_secs(10);
    while art::perf_ready(&rt.state) {
        assert!(Instant::now() < deadline, "{page} asked for no covers");
        std::thread::park_timeout(Duration::from_millis(2));
        rt.frame(0.);
    }
    (rt, covers)
}

/// Press at `after` frames, hold for four, release `away` from there, and
/// report how often the target acted.
fn press(target: &Target, after: usize, between: Between, away: [f32; 2]) -> usize {
    let (mut rt, covers) = open(target.page, 1280.);
    let mut covers = Some(covers);
    for _ in 0..after {
        rt.frame(FRAME);
    }
    let mut received = rt.state.transport.capture_actions();
    let [x, y, w, h] = rt.presented(target.key).unwrap().0;
    let [dx, dy] = target.at.unwrap_or([w / 2., h / 2.]);
    let (x, y) = (x + dx, y + dy);
    let rebuild = |rt: &Runtime<State>| rt.state.post().send(|_: &mut State| ());

    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    match between {
        CoversWhileDown => covers.take().unwrap().land(&rt.state),
        Commits => rebuild(&rt),
        CoversOnRelease => {}
    }
    let commits = rt.stats.commits;
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    assert!(between == CoversOnRelease || rt.stats.commits > commits);

    let (x, y) = (x + away[0], y + away[1]);
    if away != [0.; 2] {
        rt.pointer_move(x, y);
    }
    rt.pointer_up(x, y);
    match between {
        CoversOnRelease => covers.take().unwrap().land(&rt.state),
        Commits => rebuild(&rt),
        CoversWhileDown => {}
    }
    rt.frame(FRAME);
    rt.frame(FRAME);
    // Pointing at a song prepares it, whether or not it is pressed.
    let sent: Vec<_> = std::iter::from_fn(|| received.try_recv().ok())
        .filter(|a| !matches!(a, Action::Prepare(_) | Action::Prefetch { .. }))
        .collect();
    (target.acted)(&rt.state, &sent)
}

fn acts_once(target: &Target) {
    let _scope = HeadlessScopeGuard::enter();
    let mut wrong = Vec::new();
    for after in RISING {
        for between in [CoversWhileDown, CoversOnRelease, Commits] {
            let n = press(target, after, between, [0., target.tremble]);
            if n != 1 {
                wrong.push((after, between, n));
            }
        }
    }
    assert!(wrong.is_empty(), "{}: {wrong:?}", target.key);
}

#[test]
fn an_album_menu_opens_while_covers_arrive() {
    acts_once(&MENU);
}

#[test]
fn a_playlist_plays_while_covers_arrive() {
    acts_once(&PLAY);
}

#[test]
fn a_row_is_picked_while_covers_arrive() {
    acts_once(&ROW);
}

#[test]
fn a_card_opens_while_covers_arrive() {
    acts_once(&CARD);
}

#[test]
fn a_press_that_leaves_does_nothing_while_covers_arrive() {
    let _scope = HeadlessScopeGuard::enter();
    for target in [&MENU, &PLAY, &CARD] {
        for between in [CoversWhileDown, CoversOnRelease] {
            let n = press(target, 1, between, [0., 260.]);
            assert_eq!(n, 0, "{} {between:?}", target.key);
        }
    }
}

/// Rune finds the thing a waiting press belongs to by its path. A cover may
/// add a layer beside a button, but must not move the button's own path.
fn keeps_paths(pages: &[&str]) {
    let _scope = HeadlessScopeGuard::enter();
    let targets = |rt: &Runtime<State>| -> BTreeSet<String> {
        let nodes = rt.core().tree.nodes.iter();
        nodes
            .filter(|n| {
                let h = &n.handlers;
                h.on_press.is_some()
                    || h.on_double_press.is_some()
                    || h.on_secondary_press.is_some()
                    || h.on_drag.is_some()
            })
            .map(|n| n.path.to_string())
            .collect()
    };
    for page in pages {
        for width in [1280., 700.] {
            let (mut rt, covers) = open(page, width);
            let before = targets(&rt);
            covers.land(&rt.state);
            rt.frame(0.);
            rt.frame(0.);
            assert!(art::perf_ready(&rt.state));
            let after = targets(&rt);
            let moved: Vec<_> = before.difference(&after).collect();
            assert!(moved.is_empty(), "{page} at {width}: {moved:#?}");
        }
    }
}

#[test]
fn covers_keep_press_targets_on_collections() {
    keeps_paths(&["still-album", "still-playlist", "artist"]);
}

#[test]
fn covers_keep_press_targets_on_shelves() {
    keeps_paths(&["still-home", "home", "explore", "still-queue"]);
}

#[test]
fn covers_keep_press_targets_in_lists() {
    keeps_paths(&["library", "search", "history", "stats"]);
}

#[test]
fn covers_keep_press_targets_beside_the_song() {
    keeps_paths(&[
        "still-now-playing",
        "still-lyrics",
        "still-settings-discord",
        "mini-player",
    ]);
}
