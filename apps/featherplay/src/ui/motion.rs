//! Motion shared by the player windows. Rune measures durations in seconds.

use rune::{Anim, AnimExt, Curve, Easing, El, Spring, Velocity};

pub const EASE_OUT: Easing = Easing::cubic(0.23, 1., 0.32, 1.);
pub const DRAWER: Easing = Easing::cubic(0.32, 0.72, 0., 1.);
pub const HOVER: Curve = Curve::linear(0.1);
pub const FAST: Curve = Curve::tween(0.14, EASE_OUT);
pub const REDUCED_FAST: Curve = Curve::tween(0.1, EASE_OUT);
pub const MORPH: Spring = Spring::new(0.24, 0.25);
const ROW: Curve = Curve::tween(0.1, Easing::cubic(0.25, 0.1, 0.25, 1.));
const PRESS: Curve = Curve::tween(0.1, EASE_OUT);
const RELEASE: Spring = Spring::new(0.32, 0.2);

/// Rune lands updates from an idle window immediately. A change to the
/// displayed palette is a visual event even if it came from the OS or a
/// cover worker. Remember the target so clock polls never restart the fade.
#[derive(Default)]
pub(crate) struct Palette {
    background: Option<rune::Color>,
    sleeve: Option<std::sync::Arc<str>>,
    until: f64,
}

impl Palette {
    pub fn sync(
        &mut self,
        tx: &mut rune::Tx,
        t: &super::Theme,
        reduced: bool,
        sleeve: Option<std::sync::Arc<str>>,
    ) {
        // A higher resolution of the same sleeve can yield a slightly
        // different tint. Only a new sleeve should start a transition.
        let previous = std::mem::replace(&mut self.sleeve, sleeve);
        let Some(bg) = self.background.replace(t.bg) else {
            return;
        };
        let duration = if t.high_contrast {
            0.
        } else if bg != t.bg {
            if reduced { 0. } else { 0.2 }
        } else if self.sleeve != previous {
            if self.sleeve.is_some() && previous.is_some() {
                0.3
            } else {
                0.
            }
        } else {
            // A second unprompted commit can land an existing paint
            // track. Keep that track moving without scheduling a wake.
            if tx.clock() < self.until {
                tx.animated();
            }
            return;
        };
        self.until = tx.clock() + duration;
        if duration > 0. {
            tx.animated();
            tx.color_motion(Spring::new(duration as f32, 0.));
        }
    }
}

/// One reversible animation on the window clock. Shared by the sidebar,
/// Now playing, the queue and their dismissible overlays.
#[derive(Clone, Copy, Default)]
pub(crate) struct Slide {
    pub start: f64,
    from: f32,
    pub value: f32,
    pub open: bool,
}

impl Slide {
    pub fn snap(&mut self, open: bool) {
        self.open = open;
        self.value = f32::from(open);
        self.from = self.value;
    }

    /// Scrims fade on their own clock. Reduce Motion retains the short fade in.
    pub fn scrim(&mut self, open: bool, now: f64, reduced: bool, snap: bool) {
        if snap || (reduced && !open) {
            self.snap(open);
        } else {
            let duration = if reduced {
                0.12
            } else if open {
                0.18
            } else {
                0.14
            };
            self.tick(open, now, duration, EASE_OUT);
        }
    }

    pub fn tick(&mut self, open: bool, now: f64, duration: f64, easing: Easing) {
        self.delayed(open, now, 0., duration, easing);
    }

    pub fn delayed(&mut self, open: bool, now: f64, delay: f64, duration: f64, easing: Easing) {
        if self.open != open {
            self.open = open;
            self.from = self.value;
            self.start = now + delay;
        }
        let target = f32::from(open);
        let elapsed = (now - self.start).max(0.);
        self.value = if elapsed >= duration || self.from == target {
            target
        } else {
            self.from + (target - self.from) * easing.eval((elapsed / duration) as f32)
        };
    }

    pub fn moving(self) -> bool {
        self.value != f32::from(self.open)
    }
}

// Reverse from the displayed value when the pointer leaves partway through
// a fade. Keep the same short colour response with Reduce Motion on.
pub(crate) fn fade(curve: Curve) -> Anim {
    curve
        .merge()
        .velocity(Velocity::Zero)
        .preserve_reduced_easing()
}

pub(crate) fn row(el: El) -> El {
    let response = fade(ROW);
    el.hover_motion(response, response)
        .press_motion(response, response)
}

/// Paint-only press. Rune keeps layout and hit bounds fixed, retargets the
/// spring on interruption and leaves scale at rest under Reduce Motion.
pub fn press(el: El, scale: f32) -> El {
    el.press_scale(scale)
        .press_motion(PRESS.merge().velocity(Velocity::Zero), RELEASE)
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use crate::ui::{Icon, Theme, icon_button, play_button};
    use rune::{Cx, El, Env, Key, Runtime, col, tooling::HeadlessScopeGuard};

    #[test]
    fn background_theme_changes_fade_between_polls_and_then_rest() {
        use crate::State;
        use featherplay_store::ThemeMode;
        use rune::{App, AppSpec, el};

        let _scope = HeadlessScopeGuard::enter();
        let size = (64., 64.);
        let mut s = crate::probe::start("still-queue", true).unwrap();
        s.settings.theme = ThemeMode::System;
        let mut spec = AppSpec::without_init("theme", size, |s: &State, _| {
            el().size(64., 64.).fill(s.theme.bg)
        });
        spec.poll = Some(|s, _, tx| s.poll(tx));
        let mut rt = App::new(spec)
            .with_state(s)
            .headless_runtime(size, Env::new(true, 1.));
        let fill = |rt: &Runtime<State>| {
            rt.elements()
                .into_iter()
                .find_map(|e| e.effective_fill)
                .unwrap()
                .r
        };
        rt.frame(0.);
        let dark = fill(&rt);
        rt.state.post().send(|s| s.system_dark = false);
        rt.frame(0.);
        assert!(!rt.state.theme.dark);
        let commits = rt.stats.commits;
        rt.frame(0.06);
        let during = fill(&rt);
        assert_eq!(rt.stats.commits, commits);
        // An unrelated worker completion must not land the paint track.
        rt.state.post().send(|_| {});
        rt.frame(0.03);
        let later = fill(&rt);
        let commits = rt.stats.commits;
        rt.frame(0.4);
        let light = fill(&rt);
        assert!(
            dark < during && during < later && later < light,
            "background snapped {dark} → {during} → {later} → {light}"
        );
        assert_eq!(rt.stats.commits, commits);
        assert!(!rt.frame(0.1));

        rt.state.wheel.reduced.set(true);
        rt.state.post().send(|s| s.system_dark = true);
        rt.frame(0.);
        assert_eq!(fill(&rt), dark);
    }

    #[test]
    fn held_hover_keeps_press_and_stays_in_the_main_window() {
        let _scope = HeadlessScopeGuard::enter();
        fn view(_: &bool, _: &mut Cx<bool>) -> El {
            let mut t = Theme::new(&Default::default(), true);
            t.hover_held = true;
            assert!(!t.for_overlay().hover_held);
            col().padding(8.).child(
                icon_button(&t, "next", "Next", Icon::Next, false)
                    .on_press(|clicked: &mut bool| *clicked = true),
            )
        }
        let mut rt = Runtime::new(false, view, (64., 64.), Env::new(true, 1.));
        rt.frame(0.);
        let (x, y) = rt.find("next").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.);
        rt.frame(0.12);
        assert!(rt.elements().iter().all(|e| e.effective_fill.is_none()));
        rt.click("next");
        rt.frame(0.);
        assert!(rt.state);
    }

    #[test]
    fn icon_colour_and_press_use_separate_tracks() {
        let _scope = HeadlessScopeGuard::enter();
        fn view(reduced: &bool, cx: &mut Cx<bool>) -> El {
            cx.reduced_motion(*reduced);
            let t = Theme::new(&Default::default(), true);
            col().padding(8.).child(
                icon_button(&t, "next", "Next", Icon::Next, false).on_press(|_: &mut bool| {}),
            )
        }
        for reduced in [false, true] {
            let mut rt = Runtime::new(reduced, view, (64., 64.), Env::new(true, 1.));
            rt.frame(0.);
            let (x, y) = rt.find("next").unwrap();
            let scale = |rt: &Runtime<bool>| rt.presented_pose("next").unwrap().scale();
            let alpha = |rt: &Runtime<bool>| {
                rt.elements()
                    .into_iter()
                    .find_map(|e| e.effective_fill)
                    .map_or(0., |c| c.a)
            };
            let commits = rt.stats.commits;
            rt.pointer_move(x, y);
            rt.frame(0.);
            rt.frame(0.05);
            assert!(
                (alpha(&rt) - 0.045).abs() < 0.005,
                "half-hover alpha {}",
                alpha(&rt)
            );
            rt.frame(0.06);
            assert_eq!(rt.stats.commits, commits);
            rt.pointer_down(x, y);
            rt.frame(0.);
            // Pressing changes focus. Measure the animation after that commit.
            let commits = rt.stats.commits;
            rt.frame(0.11);
            assert!(
                (alpha(&rt) - 0.2).abs() < 0.005,
                "pressed alpha {}",
                alpha(&rt)
            );
            let held = if reduced { 1. } else { 0.96 };
            assert!(
                (scale(&rt) - held).abs() < 0.001,
                "pressed scale {}",
                scale(&rt)
            );
            assert_eq!(rt.stats.commits, commits);
            rt.pointer_up(x, y);
            rt.frame(0.);
            let commits = rt.stats.commits;
            rt.frame(0.11);
            assert_eq!(rt.stats.commits, commits);
            assert!(
                (alpha(&rt) - 0.09).abs() < 0.005,
                "release alpha {}",
                alpha(&rt)
            );
            assert_eq!(scale(&rt) < 1., !reduced);
            rt.pointer_leave();
            for _ in 0..60 {
                rt.frame(1. / 60.);
            }
            assert!(!rt.frame(1. / 60.));
            assert_eq!(scale(&rt), 1.);
            assert_eq!(alpha(&rt), 0.);
        }
    }

    #[test]
    fn enter_morphs_play_into_pause_and_keeps_focus() {
        let _scope = HeadlessScopeGuard::enter();
        fn view(playing: &bool, _: &mut Cx<bool>) -> El {
            let t = Theme::new(&Default::default(), true);
            let label = if *playing { "Pause" } else { "Play" };
            col().padding(8.).child(
                play_button(&t, "disc", label, 48., Some(*playing), true)
                    .on_press(|playing: &mut bool| *playing = !*playing),
            )
        }
        let mut rt = Runtime::new(false, view, (64., 64.), Env::new(true, 1.));
        rt.frame(0.);
        rt.focus_by_role("button", "Play");
        rt.key(Key::Enter.into());
        rt.key_up(Key::Enter.into());
        rt.frame(0.);
        rt.frame(0.05);
        let radius = |rt: &Runtime<bool>| rt.find_by_role("button", "Pause").unwrap().radius;
        let mid = radius(&rt);
        assert!(14.4 < mid && mid < 24., "disc radius after 50 ms {mid}");
        for _ in 0..60 {
            rt.frame(1. / 60.);
        }
        assert!((radius(&rt) - 14.4).abs() < 0.01);
        assert_eq!(rt.presented_focus_key(), Some("disc"));
    }
}
