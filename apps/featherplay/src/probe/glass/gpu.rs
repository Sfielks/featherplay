//! Lyrics opened from Settings, on a hardware GPU. The `ci` profile leaves
//! these out: hosted runners only have a software adapter.
//!
//! Set `FEATHERPLAY_TEST_SHOTS` to a folder to keep the frames.
mod entrance;

use std::path::PathBuf;

use featherplay_controller::controller::UiEvent;
use featherplay_store::ReduceMotion;
use rune::tooling::{HeadlessScopeGuard, HeadlessStepperConfig, RgbaFrame};
use rune::{Key, KeyEvent, Mods, WheelEvent};

use super::{FAULT, Fault, Layer, Patch, Rig, Signal};
use crate::{Page, State, lyrics, preferences};

const LIST: &str = "preferences-scroll";
const LINES: usize = 12;

#[derive(Clone, Copy)]
struct Start {
    dark: bool,
    /// Whether the lyrics are already there.
    lyrics: bool,
}

const START: Start = Start {
    dark: true,
    lyrics: true,
};

/// Where to keep the frames, if anywhere. A whole one is 4 MB.
fn kept() -> Option<PathBuf> {
    std::env::var_os("FEATHERPLAY_TEST_SHOTS").map(PathBuf::from)
}

/// Settings with a paused song, and its lyrics loaded. What is wrong
/// with a value stands under it, so that can put any text on the page.
fn settings(marker: &str, start: Start) -> State {
    let mut s = crate::probe::start("still-settings", start.dark).unwrap();
    s.settings.reduce_motion = ReduceMotion::Off;
    s.settings.frosted_glass = true;
    let mut player = s.player.clone().unwrap();
    player.playing = false;
    s.event(UiEvent::Player(player));
    if start.lyrics {
        s.navigate(Page::Lyrics);
        crate::probe::wait(&mut s, |s| Ok(lyrics::ready(s))).unwrap();
        s.back();
    }
    assert_eq!(s.page, Page::Settings);
    preferences::preview_text(&mut s, marker.to_owned());
    s
}

/// The two runs of a pair. The blank one takes up exactly the same lines.
fn markers() -> [String; 2] {
    ["HIHIHIHIHIHIHIHIHIHIHIHIHIHIHIHI", "\u{a0}"].map(|line| [line; LINES].join("\n"))
}

struct Shot {
    bar: Patch,
    layers: Vec<Layer>,
    page: Page,
    whole: Option<RgbaFrame>,
}

struct Run {
    rig: Rig,
    shots: Vec<Shot>,
    clear: Patch,
    solid: Patch,
}

impl Run {
    /// Scroll the marker across the bar and take both controls there. The page
    /// then ends above the bar again.
    fn new(marker: &str, start: Start, config: HeadlessStepperConfig) -> Self {
        FAULT.set(Fault::PageUnderBar);
        let mut rig =
            Rig::new(settings(marker, start), config).unwrap_or_else(|why| panic!("{why}"));
        rig.rest();
        let [_, top, _, height] = rig.bar();
        for _ in 0..4 {
            let [_, y, _, h] = note(&mut rig, marker);
            let off = y + h / 2. - (top + height / 2.);
            if off.abs() < 1. {
                break;
            }
            let (x, y) = rig.rt().find(LIST).unwrap();
            rig.rt().wheel_event(WheelEvent::new(0., -off).at(x, y));
            rig.rest();
        }
        let [_, y, _, h] = note(&mut rig, marker);
        assert!(
            y < top && y + h > top + height,
            "the marker at {y} to {} does not cross the bar at {top}",
            y + h
        );
        rig.point_at("bar-lyrics");
        rig.rest();
        let [clear, solid] = [Fault::ClearBar, Fault::PageUnderBar].map(|fault| {
            plant(&mut rig, fault);
            let frame = rig.pixels();
            rig.under_bar(&frame)
        });
        Self {
            rig,
            shots: Vec::new(),
            clear,
            solid,
        }
    }

    /// Play a journey from Settings at rest.
    fn play(&mut self, fault: Fault, journey: impl Fn(&mut Self)) {
        if self.rig.stepper.state().page != Page::Settings {
            self.rig.rt().update(|s, _| s.back());
        }
        plant(&mut self.rig, fault);
        self.rig.point_at("bar-lyrics");
        self.rig.rest();
        assert_eq!(self.rig.stepper.state().page, Page::Settings);
        self.shots.clear();
        self.shoot();
        journey(self);
    }

    fn record(&mut self, frames: usize) {
        for _ in 0..frames {
            self.rig.step();
            self.shoot();
        }
    }

    /// Record until the movement is over, and five frames of its result.
    fn arrive(&mut self) {
        let mut frames = 0;
        while crate::probe::travels(self.rig.stepper.state()) || frames == 0 {
            assert!(frames < 40, "still moving");
            self.record(1);
            frames += 1;
        }
        self.record(5);
    }

    fn shoot(&mut self) {
        let frame = self.rig.pixels();
        let shot = Shot {
            bar: self.rig.under_bar(&frame),
            layers: self.rig.layers(),
            page: self.rig.stepper.state().page,
            whole: kept().map(|_| frame),
        };
        self.shots.push(shot);
    }
}

fn plant(rig: &mut Rig, fault: Fault) {
    FAULT.set(fault);
    rig.rt().update(|_, _| {});
    rig.rest();
}

fn note(rig: &mut Rig, marker: &str) -> [f32; 4] {
    rig.rt()
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some(marker) && !e.exiting)
        .expect("Settings does not show the marker")
        .rect
}

/// The same journeys with and without the marker.
struct Pair {
    marked: Run,
    blank: Run,
    _scope: HeadlessScopeGuard,
}

impl Pair {
    fn new(start: Start, config: HeadlessStepperConfig) -> Self {
        let scope = HeadlessScopeGuard::enter();
        let [marked, blank] =
            markers().map(|marker| Run::new(&marker, start, config.clone().size(1280., 800.)));
        let pair = Self {
            marked,
            blank,
            _scope: scope,
        };
        pair.check_controls();
        pair
    }

    fn play(&mut self, fault: Fault, journey: impl Fn(&mut Run)) {
        self.marked.play(fault, &journey);
        self.blank.play(fault, &journey);
    }

    fn check_controls(&self) -> (Signal, Signal) {
        let clear = self.marked.clear.minus(&self.blank.clear);
        let solid = self.marked.solid.minus(&self.blank.solid);
        assert!(
            clear.edge > 3. * super::SHARP,
            "cannot see text through a clear bar: {clear:?}"
        );
        assert!(solid.peak < 1., "the bar is not solid: {solid:?}");
        assert!(clear.covered < 0.35, "the controls hide the bar: {clear:?}");
        (clear, solid)
    }

    fn signals(&self) -> Vec<Signal> {
        assert_eq!(self.marked.shots.len(), self.blank.shots.len());
        self.marked
            .shots
            .iter()
            .zip(&self.blank.shots)
            .map(|(a, b)| a.bar.minus(&b.bar))
            .collect()
    }

    fn report(&self) -> String {
        let (clear, solid) = self.check_controls();
        let mut out = format!(
            "{}\nclear bar {clear:?}, solid bar {solid:?}\n",
            self.marked.rig.adapter
        );
        for (i, (shot, signal)) in self.marked.shots.iter().zip(self.signals()).enumerate() {
            let layers: Vec<_> = shot.layers.iter().map(Layer::to_string).collect();
            out += &format!(
                "{i:>3} {:?} edge {:>5.1} peak {:>5.1} {} | {}\n",
                shot.page,
                signal.edge,
                signal.peak,
                if signal.sharp() { "SHARP" } else { "     " },
                layers.join(" < ")
            );
        }
        out
    }

    /// The page behind it is never readable through the bar.
    fn hides(&mut self, name: &str, journey: impl Fn(&mut Run)) {
        self.play(Fault::None, journey);
        let signals = self.signals();
        if let Some(dir) = kept() {
            std::fs::write(dir.join(format!("{name}.txt")), self.report()).unwrap();
            let worst = (0..signals.len())
                .max_by(|&a, &b| signals[a].edge.total_cmp(&signals[b].edge))
                .unwrap();
            for (label, i) in [
                ("before", 0),
                ("worst", worst),
                ("settled", signals.len() - 1),
            ] {
                let image = self.marked.shots[i].whole.as_ref().unwrap();
                image::save_buffer(
                    dir.join(format!("{name}-{label}.png")),
                    &image.bytes,
                    image.width,
                    image.height,
                    image::ExtendedColorType::Rgba8,
                )
                .unwrap();
            }
        }
        assert!(
            !signals.iter().any(|s| s.sharp()),
            "{name}: the old page is readable through the bar\n{}",
            self.report()
        );
    }

    /// The page stays under the song until that has arrived. With a bar that
    /// lets it through, the same journey has to notice.
    fn sees_a_leak(&mut self, name: &str, journey: impl Fn(&mut Run)) {
        self.play(Fault::ClearBar, journey);
        let signals = self.signals();
        // The first shot is of Settings alone, the last ones of a song over it.
        let leaks = signals[1..].iter().filter(|s| s.sharp()).count();
        assert!(leaks > 2, "{name}: {leaks} frames\n{}", self.report());
        let settled = &signals[signals.len() - 5..];
        assert!(settled.iter().all(|s| s.peak < 1.), "{}", self.report());
    }
}

fn click(run: &mut Run) {
    run.rig.press("bar-lyrics");
    run.arrive();
    assert_eq!(run.shots.last().unwrap().page, Page::Lyrics);
}

/// Leave after `frames` of the opening, then open again just as far into the
/// way back.
fn reopen(run: &mut Run, frames: usize) {
    for page in [Page::Lyrics, Page::Settings, Page::Lyrics] {
        let key = if page == Page::Lyrics {
            "bar-lyrics"
        } else {
            "song-back"
        };
        run.rig.press(key);
        run.record(frames);
        assert_eq!(run.shots.last().unwrap().page, page);
    }
    run.arrive();
}

/// How far the reopened ones get before they turn.
const TURNS: [usize; 3] = [2, 7, 13];

#[test]
fn the_controls_hold_at_150_percent_and_120_frames_a_second() {
    Pair::new(START, HeadlessStepperConfig::default().scale(1.5).fps(120.));
}

#[test]
fn opening_lyrics_hides_settings_behind_the_bar() {
    let mut pair = Pair::new(START, HeadlessStepperConfig::default());
    pair.hides("click", click);
    pair.hides("shortcut", |run| {
        run.rig.key(KeyEvent {
            key: Key::Command('l'),
            mods: Mods::CMD,
        });
        run.arrive();
        assert_eq!(run.shots.last().unwrap().page, Page::Lyrics);
    });
}

#[test]
fn lyrics_through_now_playing_or_over_an_empty_page_hide_it_behind_the_bar() {
    let mut pair = Pair::new(START, HeadlessStepperConfig::default());
    pair.hides("through-now-playing", |run| {
        run.rig.rt().update(|s, _| s.navigate(Page::NowPlaying));
        run.record(5);
        assert_eq!(run.shots.last().unwrap().page, Page::NowPlaying);
        for (key, page) in [("now-lyrics", Page::Lyrics), ("song-back", Page::Settings)] {
            run.rig.press(key);
            run.arrive();
            assert_eq!(run.shots.last().unwrap().page, page);
        }
    });
    for run in [&mut pair.marked, &mut pair.blank] {
        let search = |s: &mut State| preferences::search(s, "unmatchedquery".into());
        run.rig.rt().update(move |s, _| search(s));
    }
    pair.hides("empty", click);
}

/// Reopening after each of the turns, and in the light theme or before the
/// lyrics are there. Each is a test, as one window takes a while to read back.
fn reopened(name: &str, start: Start, frames: usize, fault: Fault) {
    let mut pair = Pair::new(start, HeadlessStepperConfig::default());
    if fault == Fault::None {
        pair.hides(name, |run| reopen(run, frames));
    } else {
        pair.sees_a_leak(name, |run| reopen(run, frames));
    }
}

macro_rules! reopened {
    ($($name:ident $start:expr, $frames:expr, $fault:ident;)*) => {$(
        #[test]
        fn $name() {
            reopened(stringify!($name), $start, $frames, Fault::$fault);
        }
    )*};
}

reopened! {
    reopening_early_hides_settings START, TURNS[0], None;
    reopening_midway_hides_settings START, TURNS[1], None;
    reopening_late_hides_settings START, TURNS[2], None;
    reopening_in_the_light_theme_hides_settings Start { dark: false, ..START }, TURNS[1], None;
    reopening_before_the_lyrics_are_there_hides_settings Start { lyrics: false, ..START }, TURNS[1], None;
    a_leak_is_seen_when_reopening_early START, TURNS[0], ClearBar;
    a_leak_is_seen_when_reopening_midway START, TURNS[1], ClearBar;
    a_leak_is_seen_when_reopening_late START, TURNS[2], ClearBar;
}

#[test]
fn a_leak_is_seen_when_lyrics_open() {
    let mut pair = Pair::new(START, HeadlessStepperConfig::default());
    pair.sees_a_leak("click", click);
}
