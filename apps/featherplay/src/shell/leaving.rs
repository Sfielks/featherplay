//! The question goes before its window does. A window that hides keeps the
//! last picture it drew and shows that first when it is back.
use rune::Tx;

use crate::ui::motion::{Swell, Tick, speed};
use crate::{State, desktop};

/// What is left of a question that no longer shows.
const LAST: f32 = 0.01;

pub(crate) struct Leaving {
    /// As its shade fades.
    way: Swell,
    /// The frame that draws the window without it.
    clear: Option<u64>,
}

/// To the tray once the question has gone.
pub(super) fn to_tray(s: &mut State) {
    // Without movement it is gone in the next frame.
    let still = s.wheel.reduced.get();
    s.leaving = Some(Box::new(Leaving {
        way: if still {
            Swell::default()
        } else {
            Swell::there()
        },
        clear: None,
    }));
    (s.wake())();
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) {
    // Glass goes in its own time, which starts with the view that closed it.
    let going = crate::frosted::leaves(s);
    let Some(leaving) = &mut s.leaving else {
        return;
    };
    // It was asked again, or there is no window left to hide.
    if s.confirm_close || s.quit {
        s.leaving = None;
        return;
    }
    let tick = Tick::from(&*tx);
    let seen = tx.window_visible();
    leaving.way.step(false, speed::TOUCH, tick, seen);
    let drawn = leaving.clear.is_some_and(|frame| frame != tick.frame);
    if !seen || drawn {
        s.leaving = None;
        desktop::to_tray(s);
        return;
    }
    if leaving.way.value() < LAST && !going && tick.frame != 0 {
        leaving.clear.get_or_insert(tick.frame);
    }
    tx.wake_after(std::time::Duration::ZERO);
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use featherplay_store::{CloseAction, ReduceMotion, Renderer};
    use rune::{
        CloseResponse, Env, Key, RenderTier, RendererKind, Runtime, tooling::HeadlessScopeGuard,
    };

    use super::*;

    const DT: f64 = 1. / 60.;

    fn asked(glass: bool, still: bool) -> Runtime<State> {
        let mut state = crate::probe::start("home", true).unwrap();
        state.settings.close_action = CloseAction::Ask;
        state.settings.frosted_glass = glass;
        state.settings.renderer = Renderer::Gpu;
        state.settings.reduce_motion = if still {
            ReduceMotion::On
        } else {
            ReduceMotion::Off
        };
        let mut rt = crate::shell::app(state).headless_runtime((1100., 720.), Env::new(true, 1.));
        rt.set_renderer_kind(RendererKind::Gpu);
        rt.set_render_tier(Some(RenderTier::HardwareGpu));
        rt.frame(0.);
        crate::probe::ceilings::settle(&mut rt);
        assert!(matches!(rt.request_close(), CloseResponse::Defer));
        (0..40).for_each(|_| _ = rt.frame(DT));
        rt
    }

    /// What is drawn of the question, by its paths.
    fn left(rt: &Runtime<State>) -> Vec<String> {
        let of = |path: &str| path.contains("confirm-quit") || path.contains("dialog-layer");
        let all = rt.elements();
        let drawn = all.iter().filter(|e| of(&e.path));
        drawn
            .filter(|e| e.opacity * e.layer_opacity > LAST)
            .map(|e| e.path.clone())
            .collect()
    }

    #[test]
    fn the_window_hides_only_once_the_question_is_gone() {
        let _scope = HeadlessScopeGuard::enter();
        for (glass, still) in [(true, false), (false, false), (true, true)] {
            let mut rt = asked(glass, still);
            assert!(!left(&rt).is_empty());
            rt.click("hide");
            let frames = (1..30).find(|_| {
                let before = left(&rt);
                rt.frame(DT);
                assert!(!rt.state.desktop.hidden || before.is_empty(), "{before:?}");
                rt.state.desktop.hidden
            });
            let most = if still { 3 } else { 9 };
            assert!(
                frames.is_some_and(|n| n <= most),
                "{glass} {still}: {frames:?}"
            );
        }
        // Closed again on its way, with the choice kept, it still goes first.
        let mut rt = asked(true, false);
        rt.click("hide");
        rt.frame(DT);
        assert!(matches!(rt.request_close(), CloseResponse::Defer));
        assert!(!rt.state.desktop.hidden);
        let hides = (1..30).any(|_| {
            assert!(!left(&rt).is_empty() || rt.state.leaving.is_some());
            rt.frame(DT);
            rt.state.desktop.hidden
        });
        assert!(hides && left(&rt).is_empty());
        // Asked again on its way, it stays.
        let mut rt = asked(true, false);
        rt.state.remember_close = false;
        rt.click("hide");
        rt.frame(DT);
        assert!(matches!(rt.request_close(), CloseResponse::Defer));
        (0..40).for_each(|_| _ = rt.frame(DT));
        assert!(!rt.state.desktop.hidden && rt.find("hide").is_some());
    }

    /// Nothing of it waits for a window that was away.
    #[test]
    fn nothing_is_left_of_it_when_the_window_is_back() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = asked(true, false);
        rt.key(Key::Escape.into());
        rt.frame(DT);
        assert!(!left(&rt).is_empty());
        rt.state.desktop.hidden = true;
        (0..3).for_each(|_| _ = rt.frame(DT));
        rt.state.desktop.hidden = false;
        rt.frame(DT);
        assert!(left(&rt).is_empty());
    }
}
