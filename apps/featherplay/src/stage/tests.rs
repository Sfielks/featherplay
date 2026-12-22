//! The stage's journeys on a clock the test holds: turned round, hurried,
//! interrupted by slow frames, and at rest.
use std::time::{Duration, Instant};

use featherplay_store::ReduceMotion;
use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

use crate::{Page, State, art};

const TICK: f64 = 1. / 240.;
const FRAME: f64 = 1. / 60.;
/// The slowest a movement may be, from the frame that starts it.
const REST: f64 = 0.485;

#[derive(Clone, Copy, Debug)]
enum Journey {
    NowPlaying,
    Lyrics,
    UpNext,
}

impl Journey {
    fn turn(self, s: &mut State) {
        match self {
            Self::NowPlaying if s.page.is_stage() => s.back(),
            Self::NowPlaying => s.navigate(Page::NowPlaying),
            Self::Lyrics if s.page == Page::Lyrics => s.navigate(Page::NowPlaying),
            Self::Lyrics => s.navigate(Page::Lyrics),
            Self::UpNext => s.toggle_queue(),
        }
    }

    /// The element that travels, and the axis it travels along.
    fn mover(self) -> (&'static str, usize) {
        match self {
            Self::NowPlaying => ("now-artwork", 1),
            Self::Lyrics => ("now-artwork", 0),
            Self::UpNext => ("queue-panel", 0),
        }
    }
}

struct Rig {
    rt: Runtime<State>,
    journey: Journey,
    /// Where the mover rests, closed and open. Closed is where it leaves the
    /// tree when it does not stay.
    ends: [f32; 2],
    _scope: HeadlessScopeGuard,
}

impl Rig {
    fn new(journey: Journey, motion: ReduceMotion) -> Self {
        let scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-home", true).unwrap();
        s.settings.reduce_motion = motion;
        s.settings.queue_open = false;
        s.settings.nowplaying_side_open = false;
        s.player.as_mut().unwrap().playing = false;
        let rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
        let mut rig = Self {
            rt,
            journey,
            ends: [0.; 2],
            _scope: scope,
        };
        rig.settle();
        if matches!(journey, Journey::Lyrics) {
            rig.rt
                .state
                .post()
                .send(|s: &mut State| s.navigate(Page::NowPlaying));
            rig.settle();
        }
        let closed = rig.at();
        rig.turn(TICK);
        rig.settle();
        // The cover only makes room once the words are there.
        while matches!(journey, Journey::Lyrics) && rig.rt.find("lyric-0").is_none() {
            std::thread::park_timeout(Duration::from_millis(5));
            rig.settle();
        }
        let open = rig.at().expect("the mover is not there");
        rig.turn(TICK);
        rig.settle();
        let closed = closed.unwrap_or(match journey {
            Journey::UpNext => 1280.,
            // Now Playing grows by 4 % about the middle of the bar's cover.
            _ => 746. + (open - 746.) * 0.96,
        });
        rig.ends = [closed, open];
        rig
    }

    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut still = 0;
        while still < 8 {
            assert!(Instant::now() < deadline, "the window never came to rest");
            let before = self.rt.stats.commits;
            self.rt.frame(0.1);
            if !art::perf_ready(&self.rt.state) {
                std::thread::park_timeout(Duration::from_millis(1));
                still = 0;
            } else if self.rt.stats.commits == before && !self.rt.state.scene.moving() {
                still += 1;
            } else {
                still = 0;
            }
        }
    }

    /// Change the target and draw the frame that answers.
    fn turn(&mut self, dt: f64) {
        let journey = self.journey;
        self.rt
            .state
            .post()
            .send(move |s: &mut State| journey.turn(s));
        self.rt.frame(dt);
    }

    fn at(&self) -> Option<f32> {
        let (key, axis) = self.journey.mover();
        Some(self.rt.presented(key)?.0[axis])
    }

    fn span(&self) -> f32 {
        (self.ends[1] - self.ends[0]).abs()
    }

    /// How much of the way is done, from closed to open.
    fn done(&self) -> f32 {
        self.at()
            .map_or(0., |at| (at - self.ends[0]) / (self.ends[1] - self.ends[0]))
    }

    /// The movement wants nothing more, and the window is silent soon after.
    /// Rune still sharpens text that was scaled, and a list that changed is
    /// read once 0.3 s later. Neither draws the view again.
    fn assert_rests(&mut self, what: &str) {
        assert!(!self.rt.state.scene.moving(), "{what}: still moving");
        let commits = self.rt.stats.commits;
        let soon = self.rt.next_wake().is_some_and(|d| d.as_secs_f64() < 0.1);
        assert!(!soon, "{what}: asked for the next frame");
        let mut busy = true;
        for _ in 0..24 {
            busy = self.rt.frame(FRAME);
        }
        assert!(!busy, "{what}: still drawing");
        assert_eq!(self.rt.wake_deadline(), None, "{what}: left a wake behind");
        assert_eq!(self.rt.stats.commits, commits, "{what}: drew after rest");
    }
}

fn turning_round_starts_from_the_last_frame_and_its_speed(journey: Journey) {
    let mut rig = Rig::new(journey, ReduceMotion::Off);
    for opening in [true, false] {
        // The closing stage leaves the tree before it is all the way home.
        for frames in [8, 14, 28] {
            rig.turn(TICK);
            let mut last = [rig.at().unwrap_or(rig.ends[0]); 2];
            for _ in 0..frames {
                rig.rt.frame(TICK);
                last = [last[1], rig.at().expect("left early")];
            }
            let name = format!("{journey:?}, opening {opening}, {frames} frames");
            assert!(last[0] != last[1], "{name}: it never set off");
            rig.turn(TICK);
            let turned = rig.at().expect("left on turning round");
            assert!(
                (turned - last[1]).abs() <= 1.,
                "{name}: jumped from {} to {turned}",
                last[1]
            );
            rig.rt.frame(TICK);
            let (before, after) = (last[1] - last[0], rig.at().unwrap() - turned);
            // The spring cannot pull harder than this between two frames.
            let pull = 2. * 400. * rig.span() * (TICK * TICK) as f32;
            assert!(
                (after - before).abs() <= pull + 0.05,
                "{name}: moved {before} px a frame, then {after}, with {pull} allowed"
            );
            rig.settle();
            assert!((rig.done() - f32::from(!opening)).abs() < 0.001, "{name}");
        }
        rig.turn(TICK);
        rig.settle();
    }
}

fn ten_quick_reversals_end_where_the_last_one_points(journey: Journey) {
    let mut rig = Rig::new(journey, ReduceMotion::Off);
    for turns in [10, 11] {
        for i in 0..turns {
            rig.turn(FRAME);
            for _ in 0..i % 4 {
                rig.rt.frame(FRAME);
                assert!((-0.001..=1.001).contains(&rig.done()), "{journey:?}");
            }
        }
        let mut spent = 0.;
        while spent < REST + FRAME {
            rig.rt.frame(FRAME);
            spent += FRAME;
        }
        let open = f32::from(turns % 2 == 1);
        assert!((rig.done() - open).abs() < 0.001, "{journey:?}, {turns}");
        rig.assert_rests(&format!("{journey:?} after {turns} turns"));
    }
}

fn every_journey_rests_by_its_deadline_and_asks_for_nothing_more(journey: Journey) {
    let mut rig = Rig::new(journey, ReduceMotion::Off);
    for open in [1., 0.] {
        rig.turn(FRAME);
        let mut spent = 0.;
        while spent < REST {
            rig.rt.frame(FRAME);
            spent += FRAME;
        }
        // One more frame drops what only the movement needed.
        rig.rt.frame(FRAME);
        assert!((rig.done() - open).abs() < 0.001, "{journey:?}");
        rig.assert_rests(&format!("{journey:?} to {open}"));
    }
}

fn reduced_motion_arrives_in_the_first_frame(journey: Journey) {
    let mut rig = Rig::new(journey, ReduceMotion::On);
    for open in [1., 0.] {
        rig.turn(FRAME);
        for _ in 0..12 {
            assert!((rig.done() - open).abs() < 0.001, "{journey:?} travelled");
            rig.rt.frame(FRAME);
        }
        rig.settle();
        rig.assert_rests(&format!("{journey:?} to {open}"));
    }
}

fn a_slow_first_frame_delays_the_start(journey: Journey) {
    for late in [0.1, 0.25] {
        let mut rig = Rig::new(journey, ReduceMotion::Off);
        rig.turn(FRAME);
        rig.rt.frame(late);
        let done = rig.done();
        assert!(
            done > 0. && done < 0.06,
            "{journey:?}: a {late} s frame used up {done} of the way"
        );
    }
}

fn a_slow_frame_midway_keeps_time_and_never_overshoots(journey: Journey) {
    for late in [0.1, 0.25] {
        let run = |slow: bool| {
            let mut rig = Rig::new(journey, ReduceMotion::Off);
            rig.turn(FRAME);
            for _ in 0..4 {
                rig.rt.frame(FRAME);
            }
            let before = rig.done();
            if slow {
                rig.rt.frame(late);
            } else {
                for _ in 0..(late * 240.).round() as usize {
                    rig.rt.frame(TICK);
                }
            }
            let after = rig.done();
            assert!(
                before < after && after <= 1.,
                "{journey:?}: {before} to {after}"
            );
            let mut spent = 4. * FRAME + late;
            while spent < REST + FRAME {
                rig.rt.frame(FRAME);
                spent += FRAME;
            }
            rig.assert_rests(&format!("{journey:?}, {late} s frame"));
            after * rig.span()
        };
        let (slow, steady) = (run(true), run(false));
        assert!((slow - steady).abs() < 1., "{journey:?}: {slow}, {steady}");
    }
}

/// Every check for every journey, one test each so they run side by side.
macro_rules! journeys {
    ($($name:ident: $journey:ident,)*) => {$(
        mod $name {
            use super::Journey::$journey as JOURNEY;

            #[test]
            fn turns_round() {
                super::turning_round_starts_from_the_last_frame_and_its_speed(JOURNEY);
            }

            #[test]
            fn survives_ten_quick_reversals() {
                super::ten_quick_reversals_end_where_the_last_one_points(JOURNEY);
            }

            #[test]
            fn rests() {
                super::every_journey_rests_by_its_deadline_and_asks_for_nothing_more(JOURNEY);
            }

            #[test]
            fn does_not_travel_with_reduced_motion() {
                super::reduced_motion_arrives_in_the_first_frame(JOURNEY);
            }

            #[test]
            fn waits_for_a_slow_first_frame() {
                super::a_slow_first_frame_delays_the_start(JOURNEY);
            }

            #[test]
            fn keeps_time_through_a_slow_frame() {
                super::a_slow_frame_midway_keeps_time_and_never_overshoots(JOURNEY);
            }
        }
    )*};
}

journeys! {
    now_playing: NowPlaying,
    lyrics: Lyrics,
    up_next: UpNext,
}
