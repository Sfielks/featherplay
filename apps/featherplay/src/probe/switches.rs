//! Switches between every pair of main views and looks at each frame's tree.
//! Rune fades whatever a commit adds or removes unless told not to. A view
//! that has been left may stay only inside a transition from `ui::motion`, or
//! in one of the layers `scene` moves itself. Menus, dialogs and notes keep
//! their own short transitions, which the second half checks.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use featherplay_controller::{catalog::Source, place::Place};
use featherplay_store::ReduceMotion;
use rune::{Env, Key, KeyEvent, Mods, NodeId, Runtime, tooling::HeadlessScopeGuard};

use crate::{Page, State, art, browse, home, shell};

pub(super) const PAGES: [Page; 12] = [
    Page::Home,
    Page::Explore,
    Page::Library,
    Page::Search,
    Page::List,
    Page::Lyrics,
    Page::Settings,
    Page::Account,
    Page::Room,
    Page::NowPlaying,
    Page::History,
    Page::Stats,
];

/// Moved by `scene` on its own clock, and gone when that stops.
const STAGE: [&str; 3] = ["now-field", "queue-panel", "queue-card"];

#[derive(Clone, Copy, Debug)]
pub(super) enum Input {
    Pointer,
    Enter,
    /// A window shortcut, which lands its whole commit.
    Chord,
}

struct Seen {
    pub id: NodeId,
    pub index: usize,
    pub exiting: bool,
    /// Inside a named transition or a moving stage layer.
    pub asked: bool,
    /// Rune would fade or slide this element by default.
    pub loose: bool,
}

fn look(rt: &Runtime<State>) -> Vec<Seen> {
    let core = rt.core();
    let nodes = &core.tree.nodes;
    let moving = rt.state.scene.moving();
    (0..nodes.len())
        .map(|i| {
            let named = nodes[i].cold.trace_name.is_some();
            let asked = std::iter::successors(Some(i), |&i| nodes[i].parent()).any(|i| {
                nodes[i].cold.trace_name.is_some()
                    || moving && nodes[i].key.as_deref().is_some_and(|k| STAGE.contains(&k))
            });
            Seen {
                id: nodes[i].id,
                index: i,
                exiting: core.subtree_exiting(i),
                asked,
                loose: !named && !nodes[i].instant_changes(),
            }
        })
        .collect()
}

pub(super) fn rest(rt: &mut Runtime<State>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut still = 0;
    while still < 4 {
        assert!(Instant::now() < deadline, "the window never came to rest");
        let before = rt.stats.commits;
        rt.frame(0.1);
        if !art::perf_ready(&rt.state) {
            std::thread::park_timeout(Duration::from_millis(1));
            still = 0;
        } else if rt.stats.commits == before {
            still += 1;
        } else {
            still = 0;
        }
    }
}

/// Go there the way the app does, without input, and wait for its content.
pub(super) fn visit(rt: &mut Runtime<State>, page: Page) {
    rt.state.post().send(move |s| match page {
        Page::List => {
            let Source::Fixtures(set) = s.transport.catalog.source() else {
                panic!("no offline catalog");
            };
            let list = set.library_playlists().unwrap().swap_remove(0);
            browse::open_place(s, Place::Playlist(list.id));
        }
        Page::Search => browse::search(s, "music".into()),
        _ => s.navigate(page),
    });
    rt.frame(0.);
    let deadline = Instant::now() + Duration::from_secs(10);
    while matches!(page, Page::Library | Page::List | Page::Search)
        && !browse::perf_ready(&rt.state).unwrap()
        || matches!(page, Page::Home | Page::Explore) && !home::perf_ready(&rt.state).unwrap()
    {
        assert!(Instant::now() < deadline, "{page:?} never loaded");
        std::thread::park_timeout(Duration::from_millis(1));
        rt.frame(0.);
    }
    rest(rt);
    assert_eq!(rt.state.page, page);
}

/// Lyrics and Now Playing share a history entry, so Back never joins them.
pub(super) fn switch(rt: &mut Runtime<State>, input: Input, between_stages: bool) {
    let target = match (between_stages, rt.state.page.is_stage()) {
        (true, _) => "now-lyrics",
        (false, true) => "song-back",
        (false, false) => "back",
    };
    match input {
        Input::Pointer => {
            let (x, y) = rt.find(target).unwrap();
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(1. / 60.);
            rt.pointer_up(x, y);
        }
        Input::Enter => {
            let name = rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(target))
                .and_then(|e| e.label)
                .unwrap();
            rt.focus_by_role("button", &name);
            rt.key(Key::Enter.into());
            rt.key_up(Key::Enter.into());
        }
        Input::Chord => {
            let event = if between_stages {
                KeyEvent {
                    key: Key::Command('l'),
                    mods: Mods::CMD,
                }
            } else {
                KeyEvent {
                    key: Key::Left,
                    mods: Mods::ALT,
                }
            };
            rt.key(event.clone());
            rt.key_up(event);
        }
    }
}

/// Leave `from` for each of the other views.
fn leaves_nothing(from: Page, input: Input) {
    let _scope = HeadlessScopeGuard::enter();
    let state = super::start("still-queue", true).unwrap();
    let mut rt = shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rest(&mut rt);
    let mut left = BTreeMap::new();
    let mut loose = BTreeMap::new();
    for to in PAGES.into_iter().filter(|&p| p != from) {
        if rt.state.page != to {
            visit(&mut rt, to);
        }
        visit(&mut rt, from);
        let old: HashSet<_> = look(&rt).into_iter().map(|e| e.id).collect();
        switch(&mut rt, input, from.is_stage() && to.is_stage());
        // The last frame each one was seen in, and whether it was a copy
        // that Rune kept to fade out.
        let mut seen = HashMap::new();
        let mut check = |rt: &Runtime<State>, frame: usize| {
            let path = |e: &Seen| rt.core().tree.nodes[e.index].path.to_string();
            for e in look(rt) {
                if e.loose && !e.exiting && loose.len() < 5 {
                    loose.insert(path(&e), to);
                }
                if !e.asked && (e.exiting || old.contains(&e.id)) {
                    let was = seen
                        .entry((e.id, e.exiting))
                        .or_insert_with(|| (frame, path(&e)));
                    was.0 = frame;
                }
            }
        };
        // Every frame at first, then steps through the longest animation.
        for frame in 1..=10 {
            rt.frame(if frame < 5 { 1. / 60. } else { 0.06 });
            assert_eq!(rt.state.page, to, "{from:?} by {input:?}");
            check(&rt, frame);
        }
        rest(&mut rt);
        check(&rt, 99);
        let new: HashSet<_> = look(&rt).into_iter().map(|e| e.id).collect();
        let stayed: BTreeMap<_, _> = seen
            .into_iter()
            .filter(|((id, exiting), _)| *exiting || !new.contains(id))
            .map(|(_, (frame, path))| (path, frame))
            .collect();
        if !stayed.is_empty() {
            left.insert(format!("{to:?}"), stayed);
        }
    }
    let shown: Vec<_> = left
        .iter()
        .map(|(to, paths)| {
            let last = paths.values().max().unwrap();
            let first = paths.keys().next().unwrap();
            format!(
                "  to {to}: {} elements, up to frame {last}, as {first}",
                paths.len()
            )
        })
        .collect();
    assert!(
        left.is_empty(),
        "{from:?} was still drawn after {} of 11 switches by {input:?}:\n{}",
        left.len(),
        shown.join("\n")
    );
    assert!(
        loose.is_empty(),
        "elements that would fade or slide unasked: {loose:#?}"
    );
}

// One test for each view and input, so that they run in parallel.
macro_rules! views {
    ($($input:ident $variant:ident)*) => {$(
        mod $input {
            views!(@pages $variant
                home Home
                explore Explore
                library Library
                search Search
                playlist List
                lyrics Lyrics
                settings Settings
                account Account
                listen_together Room
                now_playing NowPlaying
                history History
                stats Stats
            );
        }
    )*};
    (@pages $variant:ident $($name:ident $page:ident)*) => {$(
        #[test]
        fn $name() {
            super::leaves_nothing(crate::Page::$page, super::Input::$variant);
        }
    )*};
}

views! {
    by_pointer Pointer
    by_enter Enter
    by_shortcut Chord
}

/// Something that opens over a view and closes again.
pub(super) struct Popup {
    pub(super) page: &'static str,
    pub(super) opener: &'static str,
    pub(super) secondary: bool,
    /// Pressed to close it, in place of the space beside it.
    pub(super) closer: Option<&'static str>,
    pub(super) key: &'static str,
    pub(super) name: &'static str,
}

impl Popup {
    pub(super) fn press(rt: &mut Runtime<State>, key: &str, secondary: bool) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        rt.pointer_move(x, y);
        if secondary {
            rt.secondary_down(x, y);
            rt.secondary_up(x, y);
        } else {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }
    }

    pub(super) fn open(&self, rt: &mut Runtime<State>, by_key: bool) {
        if by_key {
            let elements = rt.elements();
            let opener = elements
                .iter()
                .find(|e| e.key.as_deref() == Some(self.opener));
            let opener = opener.unwrap();
            rt.focus_by_role(opener.role, opener.label.as_deref().unwrap());
            rt.key(Key::Enter.into());
            rt.key_up(Key::Enter.into());
        } else {
            Self::press(rt, self.opener, self.secondary);
        }
    }

    pub(super) fn close(&self, rt: &mut Runtime<State>, by_key: bool) {
        if by_key {
            rt.key(Key::Escape.into());
            rt.key_up(Key::Escape.into());
        } else if let Some(key) = self.closer {
            Self::press(rt, key, false);
        } else {
            rt.pointer_down(640., 8.);
            rt.pointer_up(640., 8.);
        }
    }

    /// How much of it shows, and that nothing moves without a name.
    fn shown(&self, rt: &Runtime<State>) -> f32 {
        let nodes = &rt.core().tree.nodes;
        for e in look(rt) {
            assert!(!e.loose, "{} is not still", nodes[e.index].path);
            assert!(!e.exiting || e.asked, "{} fades", nodes[e.index].path);
        }
        let found = nodes.iter().find(|n| n.key.as_deref() == Some(self.key));
        if let Some(node) = found {
            let expected = (!rt.state.wheel.reduced.get()).then_some(self.name);
            assert_eq!(node.cold.trace_name, expected);
        }
        rt.presented(self.key).map_or(0., |(_, opacity)| opacity)
    }

    fn play(&self, rt: &mut Runtime<State>) -> Vec<f32> {
        (0..14)
            .map(|_| {
                rt.frame(1. / 60.);
                self.shown(rt)
            })
            .collect()
    }

    fn fades(&self) {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = self.window(ReduceMotion::Off);
        self.open(&mut rt, false);
        let opening = self.play(&mut rt);
        rest(&mut rt);
        self.close(&mut rt, false);
        let closing = self.play(&mut rt);
        let shown = format!("opening {opening:.2?} closing {closing:.2?}");
        let partly = |o: &&f32| **o > 0.02 && **o < 0.98;
        assert!(opening.iter().filter(partly).count() > 2, "{shown}");
        assert!(closing.iter().filter(partly).count() > 2, "{shown}");
        assert!(opening.is_sorted() && opening[13] == 1., "{shown}");
        assert!(closing.is_sorted_by(|a, b| a >= b), "{shown}");
        assert_eq!(closing[13], 0., "{shown}");
    }

    /// Without motion the first frame is the settled one, both ways, the
    /// second time from the keyboard.
    fn answers_at_once(&self) {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = self.window(ReduceMotion::On);
        for by_key in [false, true] {
            if by_key && (self.secondary || self.closer.is_some()) {
                continue;
            }
            self.open(&mut rt, by_key);
            rt.frame(1. / 60.);
            assert_eq!(self.shown(&rt), 1.);
            let first = pose(&rt, self.key);
            assert!(!first.is_empty());
            rest(&mut rt);
            assert_eq!(first, pose(&rt, self.key));
            self.close(&mut rt, by_key);
            rt.frame(1. / 60.);
            assert_eq!(self.shown(&rt), 0.);
            rest(&mut rt);
            assert_eq!(self.shown(&rt), 0.);
        }
    }

    pub(super) fn window(&self, motion: ReduceMotion) -> Runtime<State> {
        let mut state = super::start(self.page, true).unwrap();
        state.settings.reduce_motion = motion;
        let mut rt = shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
        rt.frame(0.);
        rest(&mut rt);
        assert_eq!(self.shown(&rt), 0.);
        rt
    }
}

/// Where everything in the element is drawn, and how much of it shows.
fn pose(rt: &Runtime<State>, key: &str) -> Vec<String> {
    let within = |path: &str| path.split('/').any(|part| part == key);
    rt.elements()
        .iter()
        .filter(|e| within(&e.path) && !e.exiting)
        .map(|e| format!("{} {:?} {:?} {}", e.path, e.rect, e.visible, e.opacity))
        .collect()
}

macro_rules! popups {
    ($($test:ident $page:literal $opener:literal $secondary:literal $closer:expr, $key:literal $name:literal;)*) => {$(
        pub(super) mod $test {
            pub(in crate::probe) const POPUP: super::Popup = super::Popup {
                page: $page,
                opener: $opener,
                secondary: $secondary,
                closer: $closer,
                key: $key,
                name: $name,
            };

            #[test]
            fn fades_by_name() {
                POPUP.fades();
            }

            #[test]
            fn answers_at_once_without_motion() {
                POPUP.answers_at_once();
            }
        }
    )*};
}

popups! {
    sort_menu "library" "browse-sort" false None, "browse-sort-menu" "menu";
    play_on "home" "play-on" false None, "bar-popup" "menu";
    more_shortcuts "home" "home-shortcuts-more" false None, "home-more-menu" "menu";
    shortcut_menu "home" "home-shortcut-0" true None, "home-shortcut-actions" "menu";
    sidebar_menu "home" "liked-songs" true None, "sidebar-menu" "menu";
    immersive_menu "still-lyrics" "lyrics-immersive" false None, "lyrics-modes" "menu";
    album_dialog "album" "album-tools" false None, "dialog-layer" "dialog";
    song_menu "album" "browse-track-0-0" true None, "dialog-layer" "dialog";
    song_menu_button "still-now-playing" "now-menu" false None, "dialog-layer" "dialog";
    notice "still-now-playing" "now-dislike" false Some("dismiss-notice"), "notice" "note";
    selection_bar "playlist" "playlist-pick-0" false Some("picked-clear"), "selection-holder" "selection";
}

#[test]
fn suggestions_answer_at_once_without_motion() {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::start("home", true).unwrap();
    state.settings.reduce_motion = ReduceMotion::On;
    let mut rt = shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rest(&mut rt);
    let tap = |rt: &mut Runtime<State>, event: KeyEvent| {
        rt.key(event.clone());
        rt.key_up(event);
    };
    let search = KeyEvent {
        key: Key::Command('k'),
        mods: Mods::CMD,
    };
    tap(&mut rt, search);
    // The answer to "d" is kept, so typing it again shows the rows at once.
    tap(&mut rt, Key::Text("d".into()).into());
    let deadline = Instant::now() + Duration::from_secs(10);
    while pose(&rt, "search-panel").len() < 5 {
        assert!(Instant::now() < deadline, "no suggestions came");
        std::thread::park_timeout(Duration::from_millis(1));
        rt.frame(0.05);
    }
    rest(&mut rt);
    for _ in 0..2 {
        tap(&mut rt, Key::Escape.into());
        rt.frame(1. / 60.);
        assert!(rt.presented("search-panel").is_none_or(|(_, o)| o == 0.));
        rest(&mut rt);
        assert!(rt.find("search-panel").is_none());
        tap(&mut rt, Key::Backspace.into());
        rest(&mut rt);
        tap(&mut rt, Key::Text("d".into()).into());
        rt.frame(1. / 60.);
        let first = pose(&rt, "search-panel");
        assert!(first.len() > 5, "{first:?}");
        rest(&mut rt);
        assert_eq!(first, pose(&rt, "search-panel"));
    }
}

/// Alt+Left raises the page by the 8 points a click does. Pressed again on
/// the way, it lands the next page where it stays.
#[test]
fn back_by_keyboard_rises_once_and_never_stacks() {
    let _scope = HeadlessScopeGuard::enter();
    let state = super::start("still-queue", true).unwrap();
    let mut rt = shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rest(&mut rt);
    let top = |rt: &Runtime<State>| rt.presented("page-content").unwrap().0[1];
    let rested = top(&rt);
    for page in [Page::Settings, Page::History, Page::Library] {
        visit(&mut rt, page);
    }
    switch(&mut rt, Input::Chord, false);
    rt.frame(0.);
    assert_eq!(rt.state.page, Page::History);
    let first = top(&rt) - rested;
    assert!((first - 8.).abs() < 0.1, "rose {first}");
    rt.frame(1. / 60.);
    let next = top(&rt) - rested;
    assert!(0. < next && next < first, "{first} then {next}");
    switch(&mut rt, Input::Chord, false);
    for _ in 0..12 {
        rt.frame(1. / 60.);
        assert_eq!(rt.state.page, Page::Settings);
        assert_eq!(top(&rt), rested);
        assert!(look(&rt).iter().all(|e| !e.exiting));
    }
}

/// The small windows draw the same content here as on their own.
fn small_window_stays_still(page: &str, size: (f32, f32), presses: &[&str]) {
    let _scope = HeadlessScopeGuard::enter();
    let state = super::start(page, true).unwrap();
    let mut rt = shell::app(state).headless_runtime(size, Env::new(true, 1.));
    rt.frame(0.);
    rest(&mut rt);
    let check = |rt: &Runtime<State>| {
        for e in look(rt) {
            let path = &rt.core().tree.nodes[e.index].path;
            assert!(!e.loose, "{path} is not still");
            assert!(!e.exiting || e.asked, "{path} fades");
        }
    };
    check(&rt);
    for key in presses {
        Popup::press(&mut rt, key, false);
        for _ in 0..6 {
            rt.frame(0.04);
            check(&rt);
        }
        rest(&mut rt);
    }
}

#[test]
fn the_mini_player_stays_still() {
    let presses = ["mini-lyrics", "mini-play", "mini-open"];
    small_window_stays_still("still-mini-player", (600., 500.), &presses);
}

#[test]
fn the_desktop_lyrics_stay_still() {
    small_window_stays_still("still-desktop-lyrics", (1000., 300.), &[]);
}

#[test]
fn quick_search_stays_still() {
    small_window_stays_still("quick-search", (800., 600.), &[]);
}
