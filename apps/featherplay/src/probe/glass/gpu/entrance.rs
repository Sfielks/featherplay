//! Now Playing opened from a page with content. The view should be seen to
//! arrive, not only to fade in under the page that leaves.
//!
//! Every journey is played twice, the second time with the view already at its
//! full size. Both runs fade alike, so what differs is the movement alone.
use featherplay_controller::controller::UiEvent;
use featherplay_store::ReduceMotion;
use rune::tooling::{HeadlessScopeGuard, HeadlessStepperConfig, RgbaFrame};
use rune::{Key, KeyEvent, Mods};

use super::super::{Patch, Rig, TRAVEL};
use crate::Page;

/// A pixel counts as different from this step on, out of 255.
const STEP: f32 = 8.;
/// Share of the cover's surroundings that must differ for two frames to look
/// different. Halfway between the plain control (0.19) and a cut (0).
const SEEN: f32 = 0.10;
/// How far the plain control grows, against 0.04 in the app.
const PLAIN: f32 = 0.10;
const FRAMES: usize = 26;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Click,
    Keyboard,
    /// Without Rune's own fades, so nothing covers the view.
    Uncovered,
}

struct Shot {
    art: Patch,
    /// Weight of the new view in the picture, and what is left of its way.
    shown: f32,
    left: f32,
    whole: RgbaFrame,
}

struct Player {
    rig: Rig,
    area: [f32; 4],
    top: f32,
}

impl Player {
    /// Home with a paused song, after one visit has loaded the large cover.
    fn new(motion: ReduceMotion) -> Self {
        let mut s = crate::probe::start("still-home", true).unwrap();
        s.settings.reduce_motion = motion;
        s.settings.frosted_glass = true;
        let mut player = s.player.clone().unwrap();
        player.playing = false;
        s.event(UiEvent::Player(player));
        let config = HeadlessStepperConfig::default().size(1280., 800.);
        let mut rig = Rig::new(s, config).unwrap_or_else(|why| panic!("{why}"));
        rig.rest();
        rig.rt().update(|s, _| s.navigate(Page::NowPlaying));
        rig.rest();
        let [x, y, w, h] = cover(&mut rig).expect("no cover").0;
        Self {
            rig,
            area: [x - 24., y - 10., w + 48., h + 34.],
            top: y,
        }
    }

    /// Open the view and keep every frame. The first shot is the old page, the
    /// second the frame that handles the input, the last one the settled view.
    /// `late` is how long that second frame takes, if it is slow.
    fn open(&mut self, way: Way, late: f64, travel: Option<f32>) -> Vec<Shot> {
        TRAVEL.set(travel);
        let rig = &mut self.rig;
        rig.rt().update(|s, _| s.back());
        rig.rest();
        assert_eq!(rig.stepper.state().page, Page::Home);
        rig.point_at("bar-current");
        if way == Way::Keyboard {
            rig.rt().update(|_, tx| tx.focus("bar-current", true));
        }
        rig.rest();
        let mut shots = vec![self.shoot()];
        let rig = &mut self.rig;
        match way {
            Way::Click => rig.press("bar-current"),
            Way::Keyboard => rig.key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            }),
            Way::Uncovered => rig.rt().update(|s, tx| {
                tx.instant();
                s.navigate(Page::NowPlaying);
            }),
        }
        rig.step();
        assert_eq!(rig.stepper.state().page, Page::NowPlaying);
        shots.push(self.shoot());
        if late > 0. {
            // The window host starts Rune's own fades once a slow frame is on
            // screen. The stepper has no such delay, so do the same here.
            let store = self.rig.rt().core_mut().scene.store_mut();
            let mut started = store.started().to_vec();
            store.delay(&mut started, late - 1. / 60.);
            self.rig.stepper.step_by(late).expect("step a slow frame");
            shots.push(self.shoot());
        }
        while shots.len() < FRAMES {
            self.rig.step();
            shots.push(self.shoot());
        }
        self.rig.rest();
        shots.push(self.shoot());
        shots
    }

    fn shoot(&mut self) -> Shot {
        let whole = self.rig.pixels();
        let layers = self.rig.layers();
        let old = layers
            .iter()
            .find(|l| l.key == "page-body")
            .map_or(0., |l| l.opacity);
        let (shown, left) = cover(&mut self.rig).map_or((0., 0.), |(rect, opacity)| {
            ((1. - old) * opacity, rect[1] - self.top)
        });
        Shot {
            art: Patch::cut(&whole, self.area, self.rig.stepper.scale()),
            shown,
            left,
            whole,
        }
    }
}

/// The big cover and its opacity, with everything above it in the tree.
fn cover(rig: &mut Rig) -> Option<([f32; 4], f32)> {
    let elements = rig.rt().elements();
    let find = |key: &str| {
        elements
            .iter()
            .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
    };
    let art = find("now-artwork")?;
    Some((art.rect, art.opacity * art.layer_opacity))
}

/// The share of pixels that clearly differ.
fn differ(a: &Patch, b: &Patch) -> f32 {
    assert_eq!((a.width, a.luma.len()), (b.width, b.luma.len()));
    let far = |(a, b): (&f32, &f32)| (a - b).abs() > STEP;
    a.luma.iter().zip(&b.luma).filter(|&p| far(p)).count() as f32 / a.luma.len() as f32
}

struct Entrance {
    shots: Vec<Shot>,
    /// Per frame, how much of the picture the movement alone changes.
    moved: Vec<f32>,
}

impl Entrance {
    fn play(motion: ReduceMotion, way: Way, late: f64, travel: Option<f32>) -> Self {
        let _scope = HeadlessScopeGuard::enter();
        let mut player = Player::new(motion);
        let shots = player.open(way, late, travel);
        let still = player.open(way, late, Some(0.));
        let moved: Vec<_> = shots
            .iter()
            .zip(&still)
            .map(|(a, b)| differ(&a.art, &b.art))
            .collect();
        assert_eq!((moved[0], moved[FRAMES]), (0., 0.), "the two runs drifted");
        Self { shots, moved }
    }

    /// Frames that differ from the old page and from the settled view, and that
    /// the movement had a visible part in.
    fn between(&self) -> Vec<usize> {
        let [first, .., last] = &self.shots[..] else {
            unreachable!()
        };
        (1..FRAMES)
            .filter(|&i| {
                let art = &self.shots[i].art;
                self.moved[i] >= SEEN
                    && differ(art, &first.art) >= SEEN
                    && differ(art, &last.art) >= SEEN
            })
            .collect()
    }

    fn seen(&self) -> bool {
        let between = self.between();
        between.iter().enumerate().any(|(n, &a)| {
            between[n + 1..]
                .iter()
                .any(|&b| differ(&self.shots[a].art, &self.shots[b].art) >= SEEN)
        })
    }

    /// The second strongest frame decides, since one alone is not a movement.
    fn strength(&self) -> f32 {
        let mut moved = self.moved.clone();
        moved.sort_by(|a, b| b.total_cmp(a));
        moved[1]
    }

    fn report(&self) -> String {
        let mut out = format!(
            "seen {}, in-between frames {:?}, second strongest {:.1}%\n",
            self.seen(),
            self.between(),
            100. * self.strength()
        );
        for (i, shot) in self.shots.iter().enumerate() {
            out += &format!(
                "{i:>3} moved {:>5.1}% from first {:>5.1}% from last {:>5.1}% | new view {:>3.0}% shown, {:>4.1} px to go\n",
                100. * self.moved[i],
                100. * differ(&shot.art, &self.shots[0].art),
                100. * differ(&shot.art, &self.shots[FRAMES].art),
                100. * shot.shown,
                shot.left,
            );
        }
        out
    }

    fn keep(&self, name: &str) {
        let Some(dir) = std::env::var_os("FEATHERPLAY_TEST_SHOTS") else {
            return;
        };
        let dir = std::path::Path::new(&dir);
        std::fs::write(dir.join(format!("entrance-{name}.txt")), self.report()).unwrap();
        for i in [0, 2, 3, 4, 5, 6, 8, FRAMES] {
            let image = &self.shots[i].whole;
            image::save_buffer(
                dir.join(format!("entrance-{name}-{i:02}.png")),
                &image.bytes,
                image.width,
                image.height,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
    }
}

fn check(name: &str, way: Way, late: f64) {
    let entrance = Entrance::play(ReduceMotion::Off, way, late, None);
    entrance.keep(name);
    assert!(
        entrance.seen(),
        "Now Playing is not seen to enter\n{}",
        entrance.report()
    );
}

#[test]
fn a_plain_entrance_is_seen() {
    let plain = Entrance::play(ReduceMotion::Off, Way::Uncovered, 0., Some(PLAIN));
    plain.keep("plain");
    let far = plain.strength() > 1.5 * SEEN;
    assert!(plain.seen() && far, "{}", plain.report());
}

#[test]
fn a_cut_is_not_seen_as_an_entrance() {
    let cut = Entrance::play(ReduceMotion::On, Way::Uncovered, 0., Some(PLAIN));
    assert!(cut.between().is_empty(), "{}", cut.report());
    assert_eq!(cut.strength(), 0., "{}", cut.report());
}

/// The same animation as in the ignored tests below, with nothing over it.
#[test]
fn now_playing_opened_without_fades_is_seen_to_enter() {
    check("uncovered", Way::Uncovered, 0.);
}

/// The pages still fade into each other, which is no entrance by itself.
#[test]
fn reduced_motion_opens_now_playing_without_travel() {
    let fade = Entrance::play(ReduceMotion::On, Way::Click, 0., None);
    let still = fade.shots.iter().all(|shot| shot.left == 0.);
    assert!(still && fade.strength() == 0., "{}", fade.report());
    assert!(!fade.seen(), "{}", fade.report());
}

#[test]
#[ignore = "known fault: the fades hide the entrance of Now Playing"]
fn now_playing_opened_by_a_click_is_seen_to_enter() {
    check("click", Way::Click, 0.);
}

#[test]
#[ignore = "known fault: the fades hide the entrance of Now Playing"]
fn now_playing_opened_from_the_keyboard_is_seen_to_enter() {
    check("keyboard", Way::Keyboard, 0.);
}

#[test]
#[ignore = "known fault: a slow first frame uses up the entrance"]
fn now_playing_is_seen_to_enter_after_a_100_ms_frame() {
    check("late-100", Way::Click, 0.1);
}

#[test]
#[ignore = "known fault: a slow first frame uses up the entrance"]
fn now_playing_is_seen_to_enter_after_a_250_ms_frame() {
    check("late-250", Way::Click, 0.25);
}

/// Nothing covers the view here, so only the lost time can hide it.
#[test]
#[ignore = "known fault: a slow first frame uses up the entrance"]
fn now_playing_opened_without_fades_survives_a_slow_first_frame() {
    check("uncovered-late", Way::Uncovered, 0.1);
}
