//! Lyrics opened from Settings, on a hardware GPU. The `ci` profile leaves
//! these out: hosted runners only have a software adapter.
//!
//! Set `FEATHERPLAY_TEST_SHOTS` to a folder to keep the frames.
mod entrance;

use featherplay_controller::controller::UiEvent;
use featherplay_core::model::ArtistRef;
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
    fault: Fault,
}

const START: Start = Start {
    dark: true,
    lyrics: true,
    fault: Fault::None,
};

/// Settings with a paused song, and its lyrics loaded. The page lists blocked
/// artists by name, so one of those can put any text on it.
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
    s.filters.artists.push(ArtistRef {
        name: marker.to_owned(),
        id: None,
    });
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
    whole: RgbaFrame,
}

struct Run {
    rig: Rig,
    shots: Vec<Shot>,
    clear: Patch,
    solid: Patch,
}

impl Run {
    /// Scroll the marker across the bar and take both controls there. The page
    /// then ends above the bar again, unless a fault keeps it under it.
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
        let mut plant = |fault: Fault| {
            FAULT.set(fault);
            rig.rt().update(|_, _| {});
            rig.rest();
            rig.under_bar()
        };
        let clear = plant(Fault::ClearBar);
        let solid = plant(Fault::PageUnderBar);
        plant(start.fault);
        Self {
            rig,
            shots: Vec::new(),
            clear,
            solid,
        }
    }

    fn record(&mut self, frames: usize) {
        for _ in 0..frames {
            self.rig.step();
            self.shoot();
        }
    }

    fn shoot(&mut self) {
        let shot = Shot {
            bar: self.rig.under_bar(),
            layers: self.rig.layers(),
            page: self.rig.stepper.state().page,
            whole: self.rig.pixels(),
        };
        self.shots.push(shot);
    }
}

fn note(rig: &mut Rig, marker: &str) -> [f32; 4] {
    rig.rt()
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some(marker) && !e.exiting)
        .expect("Settings does not show the marker")
        .rect
}

/// Run the same journey with and without the marker.
struct Pair {
    marked: Run,
    blank: Run,
}

impl Pair {
    fn play(journey: impl Fn(&mut Run)) -> Self {
        Self::play_with(START, HeadlessStepperConfig::default(), journey)
    }

    fn play_with(start: Start, config: HeadlessStepperConfig, journey: impl Fn(&mut Run)) -> Self {
        let _scope = HeadlessScopeGuard::enter();
        let [marked, blank] = markers().map(|marker| {
            let mut run = Run::new(&marker, start, config.clone().size(1280., 800.));
            journey(&mut run);
            run
        });
        let pair = Self { marked, blank };
        pair.check_controls();
        pair
    }

    fn check_controls(&self) -> (Signal, Signal) {
        let clear = self.marked.clear.minus(&self.blank.clear);
        let solid = self.marked.solid.minus(&self.blank.solid);
        assert!(
            clear.edge > 3. * super::SHARP,
            "cannot see text through a clear bar: {clear:?}"
        );
        assert!(solid.peak < 1., "the bar is not solid: {solid:?}");
        assert!(clear.covered < 0.25, "the controls hide the bar: {clear:?}");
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

    fn check(&self, name: &str) {
        let signals = self.signals();
        if let Some(dir) = std::env::var_os("FEATHERPLAY_TEST_SHOTS") {
            let dir = std::path::Path::new(&dir);
            std::fs::write(dir.join(format!("{name}.txt")), self.report()).unwrap();
            let worst = (0..signals.len())
                .max_by(|&a, &b| signals[a].edge.total_cmp(&signals[b].edge))
                .unwrap();
            for (label, i) in [
                ("before", 0),
                ("worst", worst),
                ("settled", signals.len() - 1),
            ] {
                let image = &self.marked.shots[i].whole;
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
            "the old page is readable through the bar\n{}",
            self.report()
        );
    }
}

fn click_lyrics(run: &mut Run) {
    run.rig.press("bar-lyrics");
}

#[test]
fn text_under_a_clear_and_a_solid_bar_is_told_apart() {
    Pair::play(|_| {});
}

#[test]
fn the_controls_hold_at_150_percent_and_120_frames_a_second() {
    let config = HeadlessStepperConfig::default().scale(1.5).fps(120.);
    Pair::play_with(START, config, |_| {});
}

#[test]
fn lyrics_opened_by_a_click_hides_settings_behind_the_bar() {
    let pair = Pair::play(|run| {
        run.shoot();
        click_lyrics(run);
        run.record(40);
        assert_eq!(run.shots.last().unwrap().page, Page::Lyrics);
    });
    pair.check("click");
}

#[test]
fn lyrics_opened_by_a_click_over_an_empty_page_shows_nothing_behind_the_bar() {
    let pair = Pair::play(|run| {
        run.rig
            .rt()
            .update(|s, _| preferences::search(s, "unmatchedquery".into()));
        run.rig.rest();
        run.shoot();
        click_lyrics(run);
        run.record(40);
        assert_eq!(run.shots.last().unwrap().page, Page::Lyrics);
    });
    pair.check("empty");
}

#[test]
fn lyrics_opened_by_its_shortcut_hides_settings_behind_the_bar() {
    let pair = Pair::play(|run| {
        run.shoot();
        run.rig.key(KeyEvent {
            key: Key::Command('l'),
            mods: Mods::CMD,
        });
        run.record(40);
        assert_eq!(run.shots.last().unwrap().page, Page::Lyrics);
    });
    pair.check("shortcut");
}

/// Leave after `frames` of the opening, then open again just as far into the
/// way back.
fn reopen(run: &mut Run, frames: usize) {
    run.shoot();
    for page in [Page::Lyrics, Page::Settings, Page::Lyrics] {
        if page == Page::Lyrics {
            click_lyrics(run);
        } else {
            run.rig.press("song-back");
        }
        run.record(frames);
        assert_eq!(run.shots.last().unwrap().page, page);
    }
    run.record(40);
}

#[test]
fn reopening_lyrics_early_hides_settings_behind_the_bar() {
    Pair::play(|run| reopen(run, 2)).check("reopen-early");
}

#[test]
fn reopening_lyrics_midway_hides_settings_behind_the_bar() {
    Pair::play(|run| reopen(run, 7)).check("reopen-midway");
}

#[test]
fn reopening_lyrics_late_hides_settings_behind_the_bar() {
    Pair::play(|run| reopen(run, 13)).check("reopen-late");
}

#[test]
fn reopening_lyrics_in_the_light_theme_hides_settings_behind_the_bar() {
    let start = Start {
        dark: false,
        ..START
    };
    let config = HeadlessStepperConfig::default();
    Pair::play_with(start, config, |run| reopen(run, 7)).check("reopen-light");
}

#[test]
fn lyrics_that_are_not_loaded_yet_hide_settings_behind_the_bar() {
    let start = Start {
        lyrics: false,
        ..START
    };
    let config = HeadlessStepperConfig::default();
    Pair::play_with(start, config, |run| reopen(run, 7)).check("not-loaded");
}

#[test]
fn lyrics_opened_through_now_playing_hide_settings_behind_the_bar() {
    let pair = Pair::play(|run| {
        run.shoot();
        run.rig.rt().update(|s, _| s.navigate(Page::NowPlaying));
        run.record(5);
        assert_eq!(run.shots.last().unwrap().page, Page::NowPlaying);
        run.rig.press("now-lyrics");
        run.record(40);
        assert_eq!(run.shots.last().unwrap().page, Page::Lyrics);
        run.rig.press("song-back");
        run.record(40);
        assert_eq!(run.shots.last().unwrap().page, Page::Settings);
    });
    pair.check("through-now-playing");
}

/// The page stays under the song until that has arrived. With a bar that lets
/// it through, the journeys above have to notice.
fn sees_a_leak(journey: impl Fn(&mut Run)) {
    let start = Start {
        fault: Fault::ClearBar,
        ..START
    };
    let pair = Pair::play_with(start, HeadlessStepperConfig::default(), journey);
    let signals = pair.signals();
    // The first shot is of Settings alone, the last ones of a song over it.
    let leaks = signals[1..].iter().filter(|s| s.sharp()).count();
    assert!(leaks > 2, "{leaks} frames\n{}", pair.report());
    let settled = &signals[signals.len() - 5..];
    assert!(settled.iter().all(|s| s.peak < 1.), "{}", pair.report());
}

#[test]
fn a_leak_is_seen_after_a_click() {
    sees_a_leak(|run| {
        run.shoot();
        click_lyrics(run);
        run.record(40);
    });
}

#[test]
fn a_leak_is_seen_when_reopening_early() {
    sees_a_leak(|run| reopen(run, 2));
}

#[test]
fn a_leak_is_seen_when_reopening_midway() {
    sees_a_leak(|run| reopen(run, 7));
}

#[test]
fn a_leak_is_seen_when_reopening_late() {
    sees_a_leak(|run| reopen(run, 13));
}
