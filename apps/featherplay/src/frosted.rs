//! The player blurs its own scrolling content. Floating windows instead need
//! a material supplied by the desktop, confirmed separately for each window.
use featherplay_store::Renderer;
use rune::{Color, Cx, El, RenderTier, WindowBackdrop};

use crate::{Page, State, ui::Theme};

const SIGMA: f32 = 22.;

fn available<S: 'static>(cx: &Cx<S>, t: &Theme) -> bool {
    !t.high_contrast
        && cx.render_tier() == Some(RenderTier::HardwareGpu)
        && !cx.system_reduced_transparency()
        && cx.system_contrast().is_none()
}

/// Resolve once per view, before building any of the sheets or scroll areas.
/// A pending or rejected Mica request still has an opaque page background.
pub(crate) fn begin(s: &State, cx: &Cx<State>, background: Color) {
    let active = s.settings.frosted_glass
        && s.settings.renderer == Renderer::Gpu
        && available(cx, &s.theme)
        && cx.blur_allowed();
    s.frosted.set(active.then(|| {
        if background.a == 0. {
            cx.window_backdrop()
        } else {
            WindowBackdrop::None
        }
    }));
}

/// Extend scrolling pages to the foot of the bar. The matching extra
/// bottom padding keeps the last item reachable at the same scroll offset,
/// and scroll_margin keeps keyboard focus above the bar.
pub(crate) fn underlap(s: &State) -> f32 {
    if s.frosted.get() == Some(WindowBackdrop::None)
        && matches!(
            s.page,
            Page::Home
                | Page::History
                | Page::Explore
                | Page::Library
                | Page::Search
                | Page::List
                | Page::Settings
        )
    {
        88.
    } else {
        0.
    }
}

pub(crate) enum Surface {
    Sheet,
    Dialog,
    Popover,
    Toast,
}

impl Surface {
    pub(crate) fn apply(self, s: &State, panel: El) -> El {
        if s.frosted.get().is_none() {
            return panel;
        }
        let t = &s.theme;
        let (dark, light) = match self {
            Self::Sheet => (0x16161ab3, 0xf7f7f9bf),
            Self::Dialog => (0x19191dc9, 0xfcfcfdd6),
            Self::Popover => (0x1a1a1ebf, 0xfcfcfdc9),
            Self::Toast => (0x1e1e22c2, 0xffffffcf),
        };
        let color = Color::srgba(if t.dark { dark } else { light });
        let tint = if t.themed {
            t.panel.alpha(color.a)
        } else {
            tinted(t, color, if t.dark { 0.025 } else { 0.11 })
        };
        panel
            .backdrop_blur(SIGMA)
            .fill(tint)
            .border(1., t.overlay(0.141, 0.122))
    }
}

// Rune mixes in linear light. A little accent goes further over dark glass.
// The neutral cover fallback has equal channels and should leave no wash.
fn tinted(t: &Theme, base: Color, amount: f32) -> Color {
    let a = t.accent;
    if a.r == a.g && a.g == a.b {
        base
    } else {
        base.mix(a, amount).alpha(base.a)
    }
}

pub(crate) fn bar(s: &State, mut bar: El, material: WindowBackdrop) -> El {
    let t = &s.theme;
    // Both the ambient cover field and the wallpaper behind Mica already
    // supply a diffuse background. Neither needs another blur pass.
    let color = if s.page.is_stage() {
        Color::srgba(if t.dark { 0x12121666 } else { 0xffffff7a })
    } else if material == WindowBackdrop::MicaAlt {
        Color::srgba(if t.dark { 0x16161a47 } else { 0xffffff66 })
    } else if material.is_active() {
        Color::srgba(if t.dark { 0x18181c40 } else { 0xffffff5e })
    } else {
        if underlap(s) > 0. {
            bar = bar.backdrop_blur(SIGMA);
            #[cfg(all(test, feature = "probe"))]
            if crate::probe::glass::without_blur() {
                bar = bar.backdrop_blur(0.);
            }
        }
        Color::srgba(if t.dark { 0x1414189e } else { 0xf9f9fbad })
    };
    let base = if t.themed {
        t.panel.alpha(color.a)
    } else {
        color
    };
    let amount = if t.dark { 0.07 } else { 0.20 };
    let strength = if t.themed && s.settings.theme_accent {
        0.4
    } else {
        1.
    };
    bar.fill(tinted(t, base, amount * strength))
        .border(1., t.overlay(0.141, 0.122))
}

#[cfg(not(feature = "probe"))]
pub(crate) fn overlay(s: &State) -> WindowBackdrop {
    if !cfg!(windows) || !s.appearance.allows_glass() || s.theme.high_contrast {
        return WindowBackdrop::None;
    }
    popup_material(&s.settings)
}

#[cfg(not(feature = "probe"))]
fn popup_material(settings: &featherplay_store::Settings) -> WindowBackdrop {
    use featherplay_store::{Backdrop, ColourTheme};

    if settings.colour_theme != ColourTheme::Default || settings.renderer != Renderer::Gpu {
        return WindowBackdrop::None;
    }
    match settings.backdrop {
        Backdrop::Mica => WindowBackdrop::Mica,
        Backdrop::MicaAlt => WindowBackdrop::MicaAlt,
        Backdrop::Solid if settings.frosted_glass => WindowBackdrop::Acrylic,
        Backdrop::Solid => WindowBackdrop::None,
    }
}

#[cfg(not(feature = "probe"))]
pub(crate) fn popup<S: 'static>(cx: &Cx<S>, t: &Theme, fallback: Color) -> Color {
    if cx.window_backdrop().is_active() && available(cx, t) && !t.themed {
        tinted(t, fallback, if t.dark { 0.05 } else { 0.13 }).alpha(if t.dark {
            0.48
        } else {
            0.58
        })
    } else {
        fallback
    }
}

#[cfg(all(test, not(feature = "probe")))]
#[test]
fn popup_waits_for_confirmed_material_and_falls_back_on_software() {
    use featherplay_store::{Backdrop, Settings};

    let mut settings = Settings::default();
    let theme = Theme::new(&settings, true);
    let mut rt = rune::Runtime::new(
        theme,
        |t, cx| rune::el().size(80., 32.).fill(popup(cx, t, t.panel)),
        (80., 32.),
        rune::Env::default(),
    );
    rt.set_transparent(true);
    // Inspect the resolved colours without sampling an in-flight transition.
    let fill = |rt: &mut rune::Runtime<Theme>| {
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        rt.elements()[0].fill
    };
    rt.set_render_tier(Some(RenderTier::HardwareGpu));
    assert_eq!(fill(&mut rt), theme.panel);
    assert_eq!(popup_material(&settings), WindowBackdrop::Acrylic);
    rt.set_window_backdrop(popup_material(&settings));
    assert_eq!(fill(&mut rt).a, 0.48);
    rt.set_render_tier(Some(RenderTier::SoftwareCpu));
    assert_eq!(fill(&mut rt), theme.panel);
    settings.frosted_glass = false;
    assert_eq!(popup_material(&settings), WindowBackdrop::None);
    settings.backdrop = Backdrop::MicaAlt;
    assert_eq!(popup_material(&settings), WindowBackdrop::MicaAlt);
    settings.renderer = Renderer::Software;
    assert_eq!(popup_material(&settings), WindowBackdrop::None);
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn live_glass_tracks_render_tier_and_user_preferences_with_a_dialog_open() {
    use rune::{Env, RendererKind, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut state = crate::probe::start("still-home", true).unwrap();
    state.menus.shortcuts = true;
    // Prime the destination before mounting the shelves. Once mounted,
    // pending image posts can hold all four decoder permits until poll.
    let next = state.player.as_ref().unwrap().upcoming[0].clone();
    crate::art::prime_field(&mut state, &next);
    state.settings.frosted_glass = true;
    let mut rt = crate::shell::app(state).headless_runtime((1100., 720.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.set_renderer_kind(RendererKind::Gpu);
    let check = |rt: &mut rune::Runtime<State>, on: bool| {
        rt.frame(0.);
        let elements = rt.elements();
        let get = |key| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
        };
        for key in ["player-bar", "actions-panel"] {
            let surface = get(key);
            assert_eq!(surface.backdrop_blur, if on { SIGMA } else { 0. }, "{key}");
            assert_eq!(surface.fill.a < 1., on, "{key}");
        }
        let page = get("page-content").rect;
        let bar = get("player-bar").rect;
        let bottom = if on { bar[1] + bar[3] } else { bar[1] };
        assert!((page[1] + page[3] - bottom).abs() < 1.);
        assert_eq!(get("home-feed").inset[3], if on { 112. } else { 24. });
    };
    rt.set_render_tier(Some(RenderTier::SoftwareGpu));
    check(&mut rt, false);
    rt.set_render_tier(Some(RenderTier::HardwareGpu));
    check(&mut rt, true);
    rt.update(|s, _| s.settings.frosted_glass = false);
    check(&mut rt, false);
    rt.update(|s, _| s.settings.frosted_glass = true);
    check(&mut rt, true);
    rt.set_system_reduced_transparency(true);
    check(&mut rt, false);
    rt.set_system_reduced_transparency(false);
    check(&mut rt, true);
    rt.set_system_contrast(Some(rune::SystemContrast {
        window: Color::BLACK,
        text: Color::WHITE,
        highlight: Color::WHITE,
        highlight_text: Color::BLACK,
        disabled: Color::WHITE,
        button: Color::BLACK,
        button_text: Color::WHITE,
        link: Color::WHITE,
    }));
    check(&mut rt, false);
    rt.update(|s, _| {
        let mut p = s.player.clone().unwrap();
        p.current = Some(next.clone());
        p.crossfade = Some(std::time::Duration::ZERO);
        s.event(featherplay_controller::controller::UiEvent::Player(p));
    });
    check(&mut rt, false);
    assert_eq!(rt.state.current().unwrap().id, next.id);
    assert!(
        rt.state.theme.high_contrast,
        "the crossing lost system contrast"
    );
    assert_eq!(rt.state.theme.panel, Color::BLACK);
    assert_eq!(rt.state.theme.playback, Color::WHITE);
    assert!(crate::art::current_field(&rt.state).is_none());
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("bar-field"))
    );
    rt.set_system_contrast(None);
    rt.frame(0.);
    check(&mut rt, true);
    rt.set_render_tier(Some(RenderTier::SoftwareCpu));
    check(&mut rt, false);
}
