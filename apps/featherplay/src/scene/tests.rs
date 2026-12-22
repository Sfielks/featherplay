//! Every way between the scene's places and views, turned round and taken back
//! at any moment. Each frame is checked for the order of the layers, for who
//! takes the input, for the focus and for jumps.
//!
//! `Window` drives the real screens. `Plain` drives the scene alone, with
//! simple content, because no screen puts the song beside the library yet.
use std::cell::Cell;
use std::time::{Duration, Instant};

use featherplay_controller::controller::UiEvent;
use featherplay_store::ReduceMotion;
use rune::{
    App, AppSpec, Cx, El, Env, Key, KeyEvent, Mods, Runtime, WheelEvent, col, el, row,
    tooling::HeadlessScopeGuard,
};

use super::{Frame, Layers, Place, View, watch};
use crate::ui::size::Class;
use crate::{Page, State, art, browse, lyrics, shell};

const FRAME: f64 = 1. / 60.;
/// Every movement rests by then, and one more frame draws the result.
const REST: usize = 31;
/// The most a spring of ours covers in one frame, with some room.
const STEP: f32 = 0.13;
/// Turned round on its first frame, midway and just before it arrives.
const TURNS: [usize; 3] = [2, 7, 20];

/// A paused song whose lyrics are there, over Settings.
fn settings(dark: bool) -> State {
    let mut s = crate::probe::start("still-settings", dark).unwrap();
    s.settings.reduce_motion = ReduceMotion::Off;
    s.settings.queue_open = false;
    s.settings.nowplaying_side_open = false;
    let mut player = s.player.clone().unwrap();
    player.playing = false;
    s.event(UiEvent::Player(player));
    s
}

fn with_lyrics(mut s: State) -> State {
    let page = s.page;
    s.navigate(Page::Lyrics);
    crate::probe::wait(&mut s, |s| Ok(lyrics::ready(s))).unwrap();
    s.back();
    assert_eq!(s.page, page);
    s
}

fn escape(rt: &mut Runtime<State>) {
    rt.key(Key::Escape.into());
    rt.key_up(Key::Escape.into());
}

fn wheel(rt: &mut Runtime<State>, key: &str, by: f32) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.wheel_event(WheelEvent::new(0., -by).at(x, y));
}

fn settle(rt: &mut Runtime<State>) {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut still = 0;
    while still < 6 {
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

/// The song's opacity in the last frame, 0 when it is not there.
fn song(rt: &Runtime<State>) -> f32 {
    rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("now-field"))
        .map_or(0., |e| e.layer_opacity)
}

/// What has to hold in every frame, whatever is on its way.
fn audit(rt: &Runtime<State>, what: &str) {
    let elements = rt.elements();
    let core = rt.core();
    let paint = core.paint.layer_paint_order();
    let at = |key: &str| {
        let node = core
            .tree
            .nodes
            .iter()
            .position(|n| n.key.as_deref() == Some(key))?;
        // Rune leaves the list empty while tree order is paint order.
        if paint.is_empty() {
            Some(node)
        } else {
            paint.iter().position(|&n| n as usize == node)
        }
    };
    let layers: Vec<_> = ["library-layer", "now-field", "player-bar"]
        .into_iter()
        .filter_map(|key| at(key).map(|place| (place, key)))
        .collect();
    assert!(layers.is_sorted(), "{what}: drawn as {layers:?}");

    let info = |key: &str| elements.iter().find(|e| e.key.as_deref() == Some(key));
    let library = info("library-layer").expect("the library left the tree");
    let hidden = library.rect[2] == 0.;
    let place = rt.state.scene.place();
    let width = elements[0].rect[2];
    let beside = place == Place::Beside && Class::of(width) > Class::Narrow;
    assert_eq!(
        library.inert || hidden,
        place != Place::Bar && !beside,
        "{what}: the library's input at {place:?}"
    );
    assert_eq!(library.layer_opacity, 1., "{what}: the library fades");
    if let Some(song) = info("now-field") {
        assert_eq!(
            song.inert,
            place == Place::Bar,
            "{what}: the song's input at {place:?}"
        );
        assert!(!hidden || song.layer_opacity == 1., "{what}: hidden early");
    } else {
        assert!(place == Place::Bar && !hidden, "{what}: nothing is shown");
    }
    for e in elements.iter().filter(|e| e.focused) {
        assert!(
            !e.inert && !e.exiting && e.rect[2] > 0.,
            "{what}: the focus is on {}, which is covered or leaving",
            e.path
        );
    }
}

/// Step and audit, and keep the song from jumping.
fn play(rt: &mut Runtime<State>, frames: usize, what: &str) {
    for i in 0..frames {
        let before = song(rt);
        rt.frame(FRAME);
        let what = format!("{what}, frame {}", i + 1);
        audit(rt, &what);
        let now = song(rt);
        assert!(
            (now - before).abs() < STEP,
            "{what}: the song went from {before} to {now}"
        );
    }
}

/// Nothing asks for another frame, and none that comes builds the view.
fn assert_rests(rt: &mut Runtime<State>, what: &str) {
    assert!(!rt.state.scene.moving(), "{what}: still moving");
    // Rune sharpens text that was scaled, and a list is read once more.
    for _ in 0..24 {
        rt.frame(FRAME);
    }
    let commits = rt.stats.commits;
    for _ in 0..12 {
        assert!(!rt.frame(FRAME), "{what}: still drawing");
    }
    assert_eq!(rt.wake_deadline(), None, "{what}: left a wake behind");
    assert_eq!(rt.stats.commits, commits, "{what}: built after rest");
}

/// The real screens over Settings.
struct Window {
    rt: Runtime<State>,
    scroll: f64,
    _scope: HeadlessScopeGuard,
}

const LIST: &str = "preferences-scroll";

impl Window {
    fn new(state: impl FnOnce() -> State) -> Self {
        let scope = HeadlessScopeGuard::enter();
        let state = state();
        let mut rt = shell::app(state).headless_runtime((1280., 800.), Env::new(true, 1.));
        rt.frame(0.);
        settle(&mut rt);
        // Only the wheel, so nothing in the page has the focus.
        wheel(&mut rt, LIST, 300.);
        settle(&mut rt);
        let scroll = rt.scroll_offset_f64(LIST).unwrap().1;
        assert!(scroll > 200., "Settings did not scroll: {scroll}");
        Self {
            rt,
            scroll,
            _scope: scope,
        }
    }

    /// Ask for a view as the app does, and draw the frame that answers.
    fn go(&mut self, page: Page, what: &str) {
        self.rt.state.post().send(move |s: &mut State| {
            if page == Page::Settings {
                s.back();
            } else {
                s.navigate(page);
            }
        });
        play(&mut self.rt, 1, what);
        assert_eq!(self.rt.state.page, page, "{what}");
    }

    fn check_scroll(&self, what: &str) {
        let now = self.rt.scroll_offset_f64(LIST).unwrap().1;
        assert_eq!(now, self.scroll, "{what}: Settings lost its place");
    }
}

/// From each view to each other one: turned round after some frames, and again,
/// then all the way there, and back out with Escape just as early.
fn between(dark: bool, from: Page, to: Page, frames: usize) {
    let mut w = Window::new(|| with_lyrics(settings(dark)));
    let start = |w: &mut Window| {
        if w.rt.state.page != from {
            w.go(from, "to the start");
        }
        play(&mut w.rt, REST, "to the start");
    };
    start(&mut w);
    let what = format!("{from:?} to {to:?}, turned after {frames}");
    w.go(to, &what);
    play(&mut w.rt, frames - 1, &what);
    w.go(from, &what);
    play(&mut w.rt, frames - 1, &what);
    w.go(to, &what);
    play(&mut w.rt, REST, &what);
    assert_eq!(song(&w.rt), f32::from(to.is_stage()), "{what}");
    assert_rests(&mut w.rt, &what);
    w.check_scroll(&what);

    let what = format!("{from:?} to {to:?}, Escape after {frames}");
    start(&mut w);
    w.go(to, &what);
    play(&mut w.rt, frames - 1, &what);
    if to.is_stage() {
        escape(&mut w.rt);
    }
    play(&mut w.rt, REST, &what);
    assert_eq!(w.rt.state.page, Page::Settings, "{what}");
    assert_eq!(song(&w.rt), 0., "{what}");
    assert_rests(&mut w.rt, &what);
    w.check_scroll(&what);
}

macro_rules! between {
    ($($name:ident $dark:literal $from:ident $to:ident;)*) => {$(
        mod $name {
            use super::{Page, between};

            #[test]
            fn turned_early() {
                between($dark, Page::$from, Page::$to, 2);
            }

            #[test]
            fn turned_midway() {
                between($dark, Page::$from, Page::$to, 7);
            }

            #[test]
            fn turned_late() {
                between($dark, Page::$from, Page::$to, 20);
            }
        }
    )*};
}

between! {
    from_the_library_to_the_cover true Settings NowPlaying;
    from_the_library_to_the_lyrics true Settings Lyrics;
    from_the_cover_to_the_lyrics true NowPlaying Lyrics;
    from_the_cover_to_the_library true NowPlaying Settings;
    from_the_lyrics_to_the_cover true Lyrics NowPlaying;
    from_the_lyrics_to_the_library true Lyrics Settings;
    from_the_library_to_the_lyrics_in_the_light_theme false Settings Lyrics;
}

/// The lyrics arrive whenever they do. The way there is the same.
#[test]
fn lyrics_that_are_not_loaded_yet_open_the_same_way() {
    for turn in [None, Some(3)] {
        let mut w = Window::new(|| settings(true));
        w.go(Page::Lyrics, "not loaded");
        if let Some(frames) = turn {
            play(&mut w.rt, frames, "not loaded");
            w.go(Page::Settings, "not loaded, back");
            play(&mut w.rt, frames, "not loaded, back");
            w.go(Page::Lyrics, "not loaded, again");
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while w.rt.state.scene.moving() || w.rt.find("lyric-0").is_none() {
            assert!(Instant::now() < deadline, "the lyrics never came");
            play(&mut w.rt, 1, "loading");
            std::thread::park_timeout(Duration::from_millis(1));
        }
        settle(&mut w.rt);
        assert_rests(&mut w.rt, "loaded");
        escape(&mut w.rt);
        play(&mut w.rt, REST, "loaded, Escape");
        assert_eq!(w.rt.state.page, Page::Settings);
        w.check_scroll("loaded, Escape");
    }
}

/// Now playing and Lyrics are one step of the history.
#[test]
fn lyrics_opened_through_now_playing_go_back_to_the_page() {
    let mut w = Window::new(|| with_lyrics(settings(true)));
    for frames in [2, 9, REST] {
        w.go(Page::NowPlaying, "through");
        play(&mut w.rt, frames, "through");
        w.go(Page::Lyrics, "through");
        play(&mut w.rt, frames, "through");
        escape(&mut w.rt);
        play(&mut w.rt, REST, "through, Escape");
        assert_eq!(w.rt.state.page, Page::Settings);
        w.check_scroll("through");
    }
}

/// Back is where the page under it has its sidebar and its rows. A press there
/// belongs to the song from the first frame it is drawn in, and to the page
/// from the first frame the song leaves in.
#[test]
fn back_takes_its_presses_from_the_first_frame() {
    for frames in [1, 2, 3] {
        let mut w = Window::new(|| with_lyrics(settings(true)));
        for round in 0..2 {
            let what = format!("{frames} frames, round {round}");
            w.go(Page::Lyrics, &what);
            play(&mut w.rt, frames - 1, &what);
            let (x, y) = w.rt.find("song-back").unwrap();
            w.rt.pointer_move(x, y);
            w.rt.pointer_down(x, y);
            play(&mut w.rt, 1, &what);
            w.rt.pointer_up(x, y);
            play(&mut w.rt, 1, &what);
            assert_eq!(w.rt.state.page, Page::Settings, "{what}");
            play(&mut w.rt, frames - 1, &what);
        }
        // The leaving song lies over this button.
        let (x, y) = w.rt.find("home").unwrap();
        w.rt.pointer_move(x, y);
        w.rt.pointer_down(x, y);
        w.rt.frame(FRAME);
        w.rt.pointer_up(x, y);
        w.rt.frame(FRAME);
        assert_eq!(w.rt.state.page, Page::Home, "after {frames} frames");
    }
}

/// The sidebar's piece of the title bar belongs to the sidebar. It keeps its
/// size and its colour under a song that comes or goes, and while pages change.
#[test]
fn the_sidebar_and_its_title_bar_keep_still_during_a_change() {
    let mut w = Window::new(|| with_lyrics(settings(true)));
    let boxes = |rt: &Runtime<State>| -> Vec<_> {
        let elements = rt.elements();
        ["sidebar-top", "home", "back"]
            .map(|key| {
                let e = elements.iter().find(|e| e.key.as_deref() == Some(key));
                e.map(|e| (e.rect, e.fill, e.opacity * e.layer_opacity))
            })
            .into()
    };
    let still = boxes(&w.rt);
    assert!(still.iter().all(Option::is_some));
    // A page that is left by Back also brings the one before it.
    for (page, frames) in [
        (Page::Lyrics, 12),
        (Page::Settings, 12),
        (Page::NowPlaying, 5),
        (Page::Settings, REST),
        (Page::History, 12),
        (Page::Settings, REST),
    ] {
        w.go(page, "still");
        assert_eq!(boxes(&w.rt)[..2], still[..2], "to {page:?}");
        for frame in 0..frames {
            play(&mut w.rt, 1, "still");
            assert_eq!(boxes(&w.rt)[..2], still[..2], "to {page:?}, frame {frame}");
        }
    }
    assert_eq!(boxes(&w.rt)[2].unwrap().0, still[2].unwrap().0);
}

/// The key that has the focus, and whether it shows.
fn focus(rt: &Runtime<State>) -> Option<(String, bool)> {
    let e = rt.elements().into_iter().find(|e| e.focused)?;
    Some((e.key?, e.focus_visible))
}

/// Something in Settings that takes the focus and is in view.
fn focusable(rt: &Runtime<State>) -> String {
    let elements = rt.elements();
    let e = elements
        .iter()
        .find(|e| {
            e.focusable
                && e.key.is_some()
                && e.path.split('/').any(|part| part == LIST)
                && e.visible[3] == e.rect[3]
                && e.rect[1] > 200.
                && e.rect[1] < 500.
        })
        .expect("nothing to focus in Settings");
    e.key.clone().unwrap()
}

#[test]
fn the_focus_returns_to_what_opened_the_song() {
    let chord = KeyEvent {
        key: Key::Command('l'),
        mods: Mods::CMD,
    };
    for frames in [2, 9, REST] {
        let mut w = Window::new(|| with_lyrics(settings(true)));
        let key = focusable(&w.rt);
        let wanted = key.clone();
        w.rt.update(move |_, tx| tx.focus(&wanted, true));
        play(&mut w.rt, 2, "focused");
        assert_eq!(focus(&w.rt), Some((key.clone(), true)));
        w.rt.key(chord.clone());
        w.rt.key_up(chord.clone());
        play(&mut w.rt, frames, "opening");
        assert_eq!(w.rt.state.page, Page::Lyrics);
        assert_ne!(focus(&w.rt).map(|f| f.0), Some(key.clone()));
        escape(&mut w.rt);
        play(&mut w.rt, REST, "closing");
        assert_eq!(focus(&w.rt), Some((key, true)), "after {frames} frames");
        w.check_scroll("focus");
    }
}

#[derive(Clone, Copy, Debug)]
enum Input {
    Click,
    /// Enter on the button, and Alt and an arrow back.
    Keys,
}

/// Go from Settings to another page, come back, and go there again.
fn there_and_back(input: Input, focused: bool) {
    let mut w = Window::new(|| settings(true));
    let click = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    };
    let key = focused.then(|| focusable(&w.rt));
    if let Some(key) = key.clone() {
        w.rt.update(move |_, tx| tx.focus(&key, true));
        play(&mut w.rt, 2, "focused");
    }
    let place = |rt: &Runtime<State>| rt.scroll_offset_f64(LIST).map(|o| o.1);
    let mut left = w.scroll;
    match (input, focused) {
        (Input::Click, _) => click(&mut w.rt, "history"),
        (Input::Keys, false) => {
            w.rt.update(|_, tx| tx.focus("history", true));
            play(&mut w.rt, 2, "focused");
            w.rt.key(Key::Enter.into());
            w.rt.key_up(Key::Enter.into());
        }
        (Input::Keys, true) => {
            // From inside the page only a shortcut leaves it at once. Back goes
            // to Home, and forward to Settings again.
            left = place(&w.rt).unwrap();
        }
    }
    let arrow = |w: &mut Window, key: Key| {
        let event = KeyEvent {
            key,
            mods: Mods::ALT,
        };
        w.rt.key(event.clone());
        w.rt.key_up(event);
    };
    let by_arrow = matches!((input, focused), (Input::Keys, true));
    if by_arrow {
        arrow(&mut w, Key::Left);
    }
    play(&mut w.rt, 1, "away");
    assert_ne!(w.rt.state.page, Page::Settings);
    assert!(place(&w.rt).is_none(), "Settings lingers");
    settle(&mut w.rt);
    match input {
        Input::Click => click(&mut w.rt, "back"),
        Input::Keys => arrow(&mut w, if by_arrow { Key::Right } else { Key::Left }),
    }
    for frame in 0..4 {
        play(&mut w.rt, 1, "back");
        if frame > 0 {
            assert_eq!(place(&w.rt), Some(left), "{input:?}, frame {frame}");
        }
    }
    settle(&mut w.rt);
    assert_eq!(w.rt.state.page, Page::Settings);
    assert_eq!(place(&w.rt), Some(left), "{input:?}, at rest");
    if by_arrow {
        assert_eq!(focus(&w.rt).map(|f| f.0), key);
    }
    assert_rests(&mut w.rt, "back");
}

#[test]
fn a_page_only_the_wheel_touched_comes_back_scrolled_after_a_click() {
    there_and_back(Input::Click, false);
}

#[test]
fn a_page_only_the_wheel_touched_comes_back_scrolled_by_keyboard() {
    there_and_back(Input::Keys, false);
}

#[test]
fn a_page_comes_back_scrolled_and_focused_by_shortcut() {
    there_and_back(Input::Keys, true);
}

/// The wheel wins over a page that is still on its way to its old place.
#[test]
fn a_page_that_is_scrolled_again_stays_there() {
    let mut w = Window::new(|| settings(true));
    w.go(Page::History, "away");
    settle(&mut w.rt);
    w.go(Page::Settings, "back");
    wheel(&mut w.rt, LIST, 40.);
    settle(&mut w.rt);
    let now = w.rt.scroll_offset_f64(LIST).unwrap().1;
    assert!(now != w.scroll, "the wheel did nothing: {now}");
}

/// These pages are read again when they come back, and may first be shorter
/// than they were. The window is low because the offline lists are short.
fn comes_back(page: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start(page, true).unwrap();
    s.settings.reduce_motion = ReduceMotion::Off;
    let mut rt = shell::app(s).headless_runtime((860., 360.), Env::new(true, 1.));
    rt.frame(0.);
    settle(&mut rt);
    let was = rt.state.page;
    let list = super::list(&rt.state);
    wheel(&mut rt, &list, 180.);
    settle(&mut rt);
    let left = rt.scroll_offset_f64(&list).unwrap().1;
    assert!(left > 60., "{page} did not scroll: {left}");
    rt.state
        .post()
        .send(|s: &mut State| s.navigate(Page::Settings));
    play(&mut rt, 1, "away");
    settle(&mut rt);
    rt.state.post().send(|s: &mut State| s.back());
    play(&mut rt, 1, "back");
    let deadline = Instant::now() + Duration::from_secs(10);
    while rt.state.scene.returning.is_some()
        || matches!(was, Page::List | Page::Library | Page::Search)
            && !browse::perf_ready(&rt.state).unwrap()
    {
        assert!(Instant::now() < deadline, "{page} never came back");
        play(&mut rt, 1, "back");
        std::thread::park_timeout(Duration::from_millis(1));
    }
    settle(&mut rt);
    assert_eq!(rt.state.page, was);
    let list = super::list(&rt.state);
    assert_eq!(rt.scroll_offset_f64(&list).unwrap().1, left, "{page}");
}

#[test]
fn a_playlist_comes_back_scrolled_as_it_was_left() {
    comes_back("playlist");
}

#[test]
fn home_comes_back_scrolled_as_it_was_left() {
    comes_back("home");
}

#[test]
fn the_library_comes_back_scrolled_as_it_was_left() {
    comes_back("library");
}

#[test]
fn search_results_come_back_scrolled_as_they_were_left() {
    comes_back("search");
}

thread_local! {
    static BUILT: Cell<usize> = const { Cell::new(0) };
}

/// The scene with a list for a library and boxes for the rest.
fn plain(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    let f = Frame::new(s, cx, Class::of(w), false, true);
    let button = |key: &str| {
        el().key(key.to_owned())
            .size(80., 30.)
            .focusable(true)
            .on_press(|_: &mut State| {})
    };
    let library = f.library(s, || {
        BUILT.set(BUILT.get() + 1);
        let list = col()
            .key(LIST)
            .w_full()
            .h(h - 98.)
            .min_h(0.)
            .scroll(rune::ScrollSpec::default());
        let page = list.children((0..60).map(|i| button(&format!("row-{i}"))));
        let page = watch(page, 0);
        col().child(col().key("page").w((w - f.clear()).max(1.)).child(page))
    });
    let (x, width) = f.song();
    let (words, next) = (f.words(), f.next());
    let song = f.song_shown().then(|| {
        let view = |key: &str, k: f32| el().key(key.to_owned()).size(100. * k, 10.);
        col()
            .key("now-field")
            .absolute(x, 0.)
            .size(width, h)
            .hit()
            .child(button("song-back"))
            .child(view("cover", (1. - words) * (1. - next)))
            .child(view("words", words))
            .child(view("next", next))
    });
    let layers = Layers {
        library,
        dock: None,
        drawer: None,
        song,
        card: None,
        sheet: None,
        bar: Some(
            row()
                .key("player-bar")
                .absolute(0., h - 98.)
                .size(w, 98.)
                .hit()
                .child(button("bar-current")),
        ),
    };
    f.draw(col().key("plain").w_full().h_full(), layers)
}

struct Plain {
    rt: Runtime<State>,
    width: f32,
    _scope: HeadlessScopeGuard,
}

type Stop = (Place, View);

const STOPS: [Stop; 7] = [
    (Place::Bar, View::Cover),
    (Place::Beside, View::Cover),
    (Place::Beside, View::Lyrics),
    (Place::Beside, View::UpNext),
    (Place::Whole, View::Cover),
    (Place::Whole, View::Lyrics),
    (Place::Whole, View::UpNext),
];

/// What a screen's button would do.
fn stop(s: &mut State, (place, view): Stop) {
    if place == Place::Whole {
        s.navigate(if view == View::Lyrics {
            Page::Lyrics
        } else {
            Page::NowPlaying
        });
    } else if s.page.is_stage() {
        s.back();
    }
    if place == Place::Bar {
        while s.scene.place() != Place::Bar {
            s.scene.close();
        }
    } else {
        s.scene.open(place, view);
    }
}

impl Plain {
    fn new(width: f32) -> Self {
        let scope = HeadlessScopeGuard::enter();
        let state = with_lyrics(settings(true));
        let spec = AppSpec::<State> {
            poll: Some(|s, _, tx| s.poll(tx)),
            on_key: Some(shell::key),
            ..AppSpec::without_init("plain", (width, 800.), plain)
        };
        let app = crate::wheel::configure(App::new(spec), state);
        let mut rt = app.headless_runtime((width, 800.), Env::new(true, 1.));
        rt.frame(0.);
        settle(&mut rt);
        wheel(&mut rt, LIST, 250.);
        settle(&mut rt);
        Self {
            rt,
            width,
            _scope: scope,
        }
    }

    fn go(&mut self, to: Stop, what: &str) {
        self.rt.state.post().send(move |s: &mut State| stop(s, to));
        play(&mut self.rt, 1, what);
    }

    fn rect(&self, key: &str) -> [f32; 4] {
        self.rt
            .presented(key)
            .unwrap_or_else(|| panic!("no {key}"))
            .0
    }

    /// One place, one view, and the library clear of the song or under it.
    fn check(&self, (place, view): Stop, what: &str) {
        assert_eq!(self.rt.state.scene.place(), place, "{what}");
        assert_eq!(
            self.rt.scroll_offset_f64(LIST).unwrap().1,
            250.,
            "{what}: the library lost its place"
        );
        if place == Place::Bar {
            assert!(self.rt.find("now-field").is_none(), "{what}");
            assert_eq!(self.rect("page")[2], self.width, "{what}");
            return;
        }
        let song = self.rect("now-field");
        let wide = match (place, self.width as u32) {
            (Place::Whole, _) | (_, ..800) => self.width,
            (_, ..1040) => 360.,
            (_, ..1400) => 400.,
            _ => 480.,
        };
        assert_eq!((song[0], song[2]), (self.width - wide, wide), "{what}");
        if wide < self.width {
            let page = self.rect("page");
            assert_eq!(page[0] + page[2], song[0], "{what}: not side by side");
        }
        let shown: Vec<_> = [
            ("cover", View::Cover),
            ("words", View::Lyrics),
            ("next", View::UpNext),
        ]
        .into_iter()
        .filter(|(key, _)| self.rt.presented(key).is_some_and(|(r, _)| r[2] > 0.))
        .map(|(_, view)| view)
        .collect();
        assert_eq!(shown, [view], "{what}");
    }
}

/// All pairs of a place and a view, at one width.
fn every_pair(width: f32) {
    let mut p = Plain::new(width);
    for from in STOPS {
        for to in STOPS.into_iter().filter(|&to| to != from) {
            let what = format!("{width}: {from:?} to {to:?}");
            p.go(from, &what);
            play(&mut p.rt, REST, &what);
            p.check(from, &what);
            p.go(to, &what);
            play(&mut p.rt, REST, &what);
            p.check(to, &what);
            for frames in TURNS {
                let what = format!("{what}, turned after {frames}");
                p.go(from, &what);
                play(&mut p.rt, REST, &what);
                p.go(to, &what);
                play(&mut p.rt, frames - 1, &what);
                let x = p.rt.presented("now-field").map(|(r, _)| r[0]);
                p.go(from, &what);
                let turned = p.rt.presented("now-field").map(|(r, _)| r[0]);
                if let (Some(x), Some(turned)) = (x, turned) {
                    assert!((x - turned).abs() < STEP * width, "{what}: {x}, {turned}");
                }
                play(&mut p.rt, REST, &what);
                p.check(from, &what);
            }
            // One step at a time, whatever was on its way.
            p.go(to, &what);
            play(&mut p.rt, 3, &what);
            let steps = match (from.0, to.0) {
                (_, Place::Bar) => 0,
                (Place::Beside, Place::Whole) => 2,
                (Place::Whole, Place::Whole) if p.rt.state.scene.below == Place::Beside => 2,
                _ => 1,
            };
            for step in 0..steps {
                assert_ne!(p.rt.state.scene.place(), Place::Bar, "{what}: step {step}");
                escape(&mut p.rt);
                play(&mut p.rt, 3, &what);
            }
            assert_eq!(p.rt.state.scene.place(), Place::Bar, "{what}: Escape");
            play(&mut p.rt, REST, &what);
            p.check((Place::Bar, View::Cover), &what);
        }
    }
    assert_rests(&mut p.rt, "after every pair");
}

#[test]
fn every_pair_of_places_and_views_in_a_narrow_window() {
    every_pair(760.);
}

#[test]
fn every_pair_of_places_and_views_at_1000() {
    every_pair(1000.);
}

#[test]
fn every_pair_of_places_and_views_at_1280() {
    every_pair(1280.);
}

#[test]
fn every_pair_of_places_and_views_in_a_wide_window() {
    every_pair(1500.);
}

/// Hidden, it keeps its place without being built again. Beside the song it is
/// as alive as alone.
#[test]
fn a_covered_library_is_not_built() {
    let mut p = Plain::new(1280.);
    let built = |p: &mut Plain| {
        let before = BUILT.get();
        for _ in 0..5 {
            p.rt.update(|_, _| {});
            p.rt.frame(FRAME);
        }
        BUILT.get() - before
    };
    for (to, builds) in [
        ((Place::Whole, View::Cover), 0),
        ((Place::Beside, View::Cover), 5),
        ((Place::Whole, View::Lyrics), 0),
        ((Place::Bar, View::Cover), 5),
    ] {
        p.go(to, "covered");
        play(&mut p.rt, REST, "covered");
        assert_eq!(built(&mut p), builds, "{to:?}");
        assert_rests(&mut p.rt, "covered");
        p.check(to, "covered");
    }
}

/// From the library, beside it, whole, and back a step at a time.
#[test]
fn each_step_back_returns_the_focus_to_its_opener() {
    let mut p = Plain::new(1280.);
    p.rt.update(|_, tx| tx.focus("row-12", true));
    play(&mut p.rt, 2, "focus");
    p.go((Place::Beside, View::Cover), "beside");
    // The library is still there to be used, so the focus stays.
    assert_eq!(focus(&p.rt), Some(("row-12".into(), true)));
    play(&mut p.rt, REST, "beside");
    p.rt.update(|_, tx| tx.focus("song-back", true));
    play(&mut p.rt, 2, "beside");
    p.go((Place::Whole, View::Cover), "whole");
    play(&mut p.rt, REST, "whole");
    escape(&mut p.rt);
    play(&mut p.rt, REST, "back beside");
    assert_eq!(p.rt.state.scene.place(), Place::Beside);
    assert_eq!(focus(&p.rt), Some(("song-back".into(), true)));
    escape(&mut p.rt);
    play(&mut p.rt, REST, "back in the bar");
    assert_eq!(focus(&p.rt), Some(("row-12".into(), true)));
}
