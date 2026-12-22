//! Plays random journeys through the window and looks at every frame. A step
//! may come while the one before is still on its way, and what the window asked
//! for may arrive long after. `audit` holds the rules.
//!
//! A failure prints its seed and the shortest journey that still fails, ready
//! to be pasted into a test. The normal run plays one fixed journey from each
//! start. `FEATHERPLAY_JOURNEYS` searches for that many seconds instead, and
//! `FEATHERPLAY_JOURNEYS_FROM` is the first seed. Nextest ends a test after a
//! minute, so ask for 25 seconds at most or use `cargo test`.
mod audit;
mod desk;
mod world;

use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

use audit::Broken;
use world::play;

/// What a person does, or what reaches the window by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Click the middle of the control with this key, if it is there.
    Click(&'static str),
    /// Click one of all the controls that can be reached, counted from the top.
    Any(u8),
    /// Tab, or with Shift.
    Tab(bool),
    /// Focus it, if Tab could, and press Enter.
    Enter(&'static str),
    /// Right click.
    Menu(&'static str),
    Escape,
    /// Ctrl and a letter.
    Ctrl(char),
    Space,
    /// Alt and an arrow.
    Back,
    Forward,
    /// Ctrl and the right arrow.
    Skip,
    /// The wheel over the middle of the window.
    Wheel(i16),
    Width(u16),
    /// The song ended, with a cut or a crossfade.
    Next,
    Fade,
    /// From here on nothing that is asked for arrives, until `Answer`.
    Hold,
    Answer,
    Account,
}
use Step::*;

/// A step, and the frames that pass before the next one.
type Journey = [(Step, u8)];

const PAGES: [&str; 8] = [
    "home",
    "library",
    "explore",
    "history",
    "stats",
    "settings",
    "liked-songs",
    "account",
];
const CONTROLS: [&str; 32] = [
    "back",
    "forward",
    "sidebar",
    "song-back",
    "bar-current",
    "bar-lyrics",
    "now-lyrics",
    "queue",
    "close-queue",
    "queue-tab-up-next",
    "queue-tab-related",
    "queue-tab-lyrics",
    "play",
    "next",
    "previous",
    "like",
    "now-like",
    "now-menu",
    "sleep",
    "bar-speed",
    "play-on",
    "lyrics-immersive",
    "lyrics-menu",
    "browse-sort",
    "album-tools",
    "browse-play-0",
    "browse-track-0-0",
    "home-card-0-1",
    "home-shortcuts-more",
    "dismiss-notice",
    "menu-copy",
    "song-next",
];
const MENUS: [&str; 6] = [
    "home-card-0-1",
    "home-shortcut-0",
    "liked-songs",
    "browse-track-0-0",
    "upcoming-0",
    "current",
];

fn journeys() -> impl Strategy<Value = Vec<(Step, u8)>> {
    let step = prop_oneof![
        3 => prop::sample::select(&PAGES[..]).prop_map(Click),
        8 => prop::sample::select(&CONTROLS[..]).prop_map(Click),
        1 => prop::sample::select(&PAGES[..]).prop_map(Enter),
        3 => prop::sample::select(&CONTROLS[..]).prop_map(Enter),
        2 => prop::sample::select(&MENUS[..]).prop_map(Menu),
        4 => any::<u8>().prop_map(Any),
        2 => any::<bool>().prop_map(Tab),
        2 => Just(Escape),
        6 => prop::sample::select(&['l', 'b', 'k', '/'][..]).prop_map(Ctrl),
        1 => Just(Space),
        1 => Just(Back),
        1 => Just(Forward),
        3 => Just(Skip),
        1 => (-600..600i16).prop_map(Wheel),
        4 => prop::sample::select(&[480, 480, 480, 799, 800, 1040, 1280, 1400, 1600][..]).prop_map(Width),
        3 => Just(Next),
        2 => Just(Fade),
        3 => Just(Hold),
        2 => Just(Answer),
        1 => Just(Account),
    ];
    // Often the next step comes at once, seldom after everything has arrived.
    let frames = prop_oneof![3 => 0..4u8, 3 => 4..14u8, 1 => 14..=30u8];
    prop::collection::vec((step, frames), 1..14)
}

/// How long a failure may take to shrink.
const SHRINK: Duration = Duration::from_secs(25);

/// The shortest journey found that breaks the same rule.
fn shrink(
    start: &str,
    tree: &mut impl ValueTree<Value = Vec<(Step, u8)>>,
    mut why: Broken,
) -> (Vec<(Step, u8)>, Broken) {
    let until = Instant::now() + SHRINK;
    let mut best = tree.current();
    let mut more = tree.simplify();
    while more && Instant::now() < until {
        let steps = tree.current();
        more = match play(start, &steps) {
            Err(e) if e.rule == why.rule => {
                (best, why) = (steps, e);
                tree.simplify()
            }
            _ => tree.complicate(),
        };
    }
    (best, why)
}

fn setting(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

/// The start pages, each on a thread of its own.
const STARTS: [&str; 4] = [
    "still-home",
    "still-library",
    "still-playlist",
    "still-settings",
];

/// Journeys from one page until the time is up, one at least, and the shortest
/// form of the first that fails.
fn search(start: &str, seeds: impl Iterator<Item = u64>, time: Duration) -> (String, String) {
    let mut found = String::new();
    let begun = Instant::now();
    for seed in seeds {
        let mut bytes = [0; 32];
        bytes[..8].copy_from_slice(&seed.to_le_bytes());
        let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &bytes);
        let mut runner = TestRunner::new_with_rng(Config::default(), rng);
        let mut tree = journeys().new_tree(&mut runner).unwrap();
        if let Err(why) = play(start, &tree.current()) {
            let (steps, why) = shrink(start, &mut tree, why);
            found = format!(
                "seed {seed}: {}: {}\n    play({start:?}, &{steps:?}).unwrap();\n",
                why.rule, why.what
            );
            break;
        }
        if begun.elapsed() >= time {
            break;
        }
    }
    let (journeys, frames) = world::played();
    let played = format!("{start}: {journeys} journeys, {frames} frames\n");
    (played, found)
}

#[test]
#[expect(clippy::print_stdout, reason = "says how much was played")]
fn random_journeys_keep_the_window_sound() {
    let from = setting("FEATHERPLAY_JOURNEYS_FROM").unwrap_or(0);
    let time = setting("FEATHERPLAY_JOURNEYS");
    // A search has several threads for each start, with seeds of their own.
    let lanes = if time.is_some() { 2 } else { 1 };
    let time = Duration::from_secs(time.unwrap_or(0));
    let (played, found): (String, String) = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..lanes)
            .flat_map(|lane| STARTS.map(|start| (lane, start)))
            .map(|(lane, start)| {
                let seeds = (from + lane..).step_by(lanes as usize);
                scope.spawn(move || search(start, seeds, time))
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).unzip()
    });
    println!("{played}");
    assert!(found.is_empty(), "{played}\n{found}");
}

#[test]
#[ignore = "a menu of Home keeps the focus and all input while the song opens over it"]
fn a_menu_of_home_lets_go_when_the_song_opens() {
    let steps = [(Click("home-shortcuts-more"), 20), (Ctrl('l'), 40)];
    play("still-home", &steps).unwrap();
}

#[test]
#[ignore = "the drawer keeps the focus and all input for the half second it takes to leave"]
fn the_drawer_lets_go_as_it_leaves() {
    let steps = [(Width(480), 1), (Ctrl('b'), 30), (Click("settings"), 9)];
    play("still-library", &steps).unwrap();
}
