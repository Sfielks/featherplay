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
use super::kept;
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
    /// Without any fade of Rune's, so nothing covers the view.
    Uncovered,
}

struct Shot {
    art: Patch,
    /// Weight of the new view in the picture, and what is left of its way.
    shown: f32,
    left: f32,
    whole: Option<RgbaFrame>,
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
        rig.point_at("bar-cover");
        if way == Way::Keyboard {
            rig.rt().update(|_, tx| tx.focus("bar-current", true));
        }
        rig.rest();
        let mut shots = vec![self.shoot()];
        let rig = &mut self.rig;
        match way {
            Way::Click => rig.press("bar-cover"),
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
        // The page that leaves lies under the view.
        let (shown, left) =
            cover(&mut self.rig).map_or((0., 0.), |(rect, opacity)| (opacity, rect[1] - self.top));
        Shot {
            art: Patch::cut(&whole, self.area, self.rig.stepper.scale()),
            shown,
            left,
            whole: kept().map(|_| whole),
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
    fn play(player: &mut Player, way: Way, late: f64, travel: Option<f32>) -> Self {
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
        let Some(dir) = kept() else {
            return;
        };
        std::fs::write(dir.join(format!("entrance-{name}.txt")), self.report()).unwrap();
        for i in [0, 2, 3, 4, 5, 6, 8, FRAMES] {
            let image = self.shots[i].whole.as_ref().unwrap();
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

/// Each of these is seen to enter.
fn check(ways: [(&str, Way, f64); 3]) {
    let _scope = HeadlessScopeGuard::enter();
    let mut player = Player::new(ReduceMotion::Off);
    for (name, way, late) in ways {
        let entrance = Entrance::play(&mut player, way, late, None);
        entrance.keep(name);
        assert!(
            entrance.seen(),
            "{name}: Now Playing is not seen to enter\n{}",
            entrance.report()
        );
    }
}

/// `Uncovered` is the same animation in a commit that never fades.
#[test]
fn now_playing_is_seen_to_enter() {
    check([
        ("uncovered", Way::Uncovered, 0.),
        ("click", Way::Click, 0.),
        ("keyboard", Way::Keyboard, 0.),
    ]);
}

/// Nothing covers the uncovered view, so only the lost time can hide it.
#[test]
fn now_playing_is_seen_to_enter_after_a_slow_frame() {
    check([
        ("late-100", Way::Click, 0.1),
        ("late-250", Way::Click, 0.25),
        ("uncovered-late", Way::Uncovered, 0.1),
    ]);
}

#[test]
fn an_entrance_is_told_from_a_cut_and_from_a_fade() {
    let _scope = HeadlessScopeGuard::enter();
    let mut player = Player::new(ReduceMotion::Off);
    let plain = Entrance::play(&mut player, Way::Uncovered, 0., Some(PLAIN));
    plain.keep("plain");
    let far = plain.strength() > 1.5 * SEEN;
    assert!(plain.seen() && far, "{}", plain.report());

    let mut player = Player::new(ReduceMotion::On);
    let cut = Entrance::play(&mut player, Way::Uncovered, 0., Some(PLAIN));
    assert!(cut.between().is_empty(), "{}", cut.report());
    assert_eq!(cut.strength(), 0., "{}", cut.report());

    // The pages still fade into each other, which is no entrance by itself.
    let fade = Entrance::play(&mut player, Way::Click, 0., None);
    let still = fade.shots.iter().all(|shot| shot.left == 0.);
    assert!(still && fade.strength() == 0., "{}", fade.report());
    assert!(!fade.seen(), "{}", fade.report());
}
