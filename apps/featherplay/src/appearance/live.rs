use std::time::Duration;

#[cfg(windows)]
use featherplay_platform::{Feature, supports, window};
use featherplay_store::{Backdrop, ColourTheme, Renderer, Settings, ThemeMode};
use rune::{App, ColorScheme, CpuFirst, Cx, RenderTier, RendererKind, Tx, WindowBackdrop};

use crate::State;
use crate::ui::{Theme, size};

#[derive(Default)]
pub(crate) struct Appearance {
    host: Host,
    scheme: Option<ColorScheme>,
    /// The zoom that the window's smallest size was set for.
    zoom: Option<u8>,
    #[cfg(windows)]
    requested: WindowBackdrop,
    #[cfg(windows)]
    caption: Option<Caption>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Host {
    tier: Option<RenderTier>,
    contrast: bool,
    reduced_transparency: bool,
    active: WindowBackdrop,
    #[cfg(windows)]
    supports_mica: bool,
}

impl Appearance {
    pub(crate) fn renderer(&self) -> Option<RenderTier> {
        self.host.tier
    }

    pub(crate) fn allows_glass(&self) -> bool {
        self.host.tier.is_some_and(RenderTier::is_hardware) && !self.host.blocked()
    }

    #[cfg(windows)]
    pub(crate) fn background_note(&self, settings: &Settings) -> Option<&'static str> {
        if settings.backdrop == Backdrop::Solid {
            return None;
        }
        if self.host.contrast {
            return Some(
                /* tr */ "Windows contrast themes use a solid background.",
            );
        }
        if settings.colour_theme != ColourTheme::Default {
            return Some(
                /* tr */ "Mica is available with the default colour theme.",
            );
        }
        if self.host.reduced_transparency {
            return Some("Solid for now: transparency effects are off in Windows.");
        }
        if settings.renderer == Renderer::Software {
            return Some(/* tr */ "Choose Graphics card to use Mica.");
        }
        if self.host.active.is_active()
            || self.host.tier.is_none()
            || (self.host.supports_mica && self.requested != material(settings, false))
        {
            return None;
        }
        Some(/* tr */ "Mica is unavailable on the current window.")
    }
}

fn scheme(settings: &Settings, theme: &Theme) -> ColorScheme {
    if settings.colour_theme == ColourTheme::Default && settings.theme == ThemeMode::System {
        ColorScheme::System
    } else if theme.dark {
        ColorScheme::Dark
    } else {
        ColorScheme::Light
    }
}

fn material(settings: &Settings, blocked: bool) -> WindowBackdrop {
    if blocked
        || settings.renderer == Renderer::Software
        || settings.colour_theme != ColourTheme::Default
    {
        return WindowBackdrop::None;
    }
    match settings.backdrop {
        Backdrop::Solid => WindowBackdrop::None,
        Backdrop::Mica => WindowBackdrop::Mica,
        Backdrop::MicaAlt => WindowBackdrop::MicaAlt,
    }
}

fn cpu_first(renderer: Renderer) -> CpuFirst {
    match renderer {
        Renderer::Gpu => CpuFirst::Auto,
        Renderer::Software => CpuFirst::Only,
    }
}

fn overlay_kind(mode: CpuFirst) -> RendererKind {
    if cfg!(windows) && mode == CpuFirst::Only {
        RendererKind::Cpu
    } else {
        RendererKind::Gpu
    }
}

impl State {
    // Each overlay chooses its renderer independently at creation.
    pub(crate) fn overlay_renderer(&self) -> RendererKind {
        overlay_kind(cpu_first(self.settings.renderer).effective())
    }

    pub(crate) fn quick_renderer(&self) -> RendererKind {
        let choice = self.renderer.pending().unwrap_or(self.settings.renderer);
        overlay_kind(cpu_first(choice).effective())
    }
}

#[cfg(windows)]
pub(crate) fn renderer_changed(s: &mut State, handle: rune::AppHandle<State>) {
    // The host clears transparency before returning to the CPU. Wait for
    // the new surface to report its capabilities before requesting Mica.
    s.appearance.requested = WindowBackdrop::None;
    s.appearance.host.supports_mica = false;
    s.appearance.host.active = WindowBackdrop::None;
    crate::lyrics::attach(s, handle.clone());
    crate::mini::attach(s, handle);
}

/// Keep a dragged overlay on its monitor when its renderer changes.
/// Measure the work area in overlay points so mixed DPI and monitors
/// with negative origins need no special handling.
#[cfg(windows)]
pub(crate) fn overlay_position<T: 'static>(
    handle: &rune::OverlayHandle<T>,
    size: (f32, f32),
) -> Option<(rune::DisplayTarget, rune::OverlayPlacement)> {
    for display in rune::displays() {
        let ((left, top), (width, height)) = display.work_area();
        let start = handle.screen_to_local((left, top))?;
        let end = handle.screen_to_local((
            left.saturating_add_unsigned(width),
            top.saturating_add_unsigned(height),
        ))?;
        if let Some(position) = anchor(start, end, size) {
            return Some((rune::DisplayTarget::Id(display.id?), position));
        }
    }
    None
}

// Keep the nearest edges fixed so expanding a bottom-right mini player
// after a renderer change still grows it up and to the left.
#[cfg(windows)]
fn anchor(
    (x, y): (f32, f32),
    (right, bottom): (f32, f32),
    (width, height): (f32, f32),
) -> Option<rune::OverlayPlacement> {
    use rune::{Align, OverlayPlacement, ScreenEdge};
    if !(x..right).contains(&(width / 2.)) || !(y..bottom).contains(&(height / 2.)) {
        return None;
    }
    let (left, top) = (-x, -y);
    let (right, bottom) = (right - width, bottom - height);
    let align = if (left - right).abs() <= 1. {
        Align::Center
    } else if left < right {
        Align::Start
    } else {
        Align::End
    };
    Some(OverlayPlacement::Edge {
        edge: if top < bottom {
            ScreenEdge::Top
        } else {
            ScreenEdge::Bottom
        },
        align,
        inset: left.min(right).max(0.),
        margin: top.min(bottom).max(0.),
    })
}

pub(crate) fn configure(app: App<State>, settings: &Settings) -> App<State> {
    // Auto starts visible opaque windows on the CPU and keeps that painter
    // if hardware handover fails. CpuFirst::Only skips idle handover. Rune
    // can still promote it for GPU-only drawing and honours RUNE_CPU_FIRST.
    let mode = cpu_first(settings.renderer);
    let theme = Theme::new(settings, settings.theme != ThemeMode::Light);
    // Even a saved Mica preference starts opaque. Only request a transparent
    // surface through sync_material once a working hardware window exists,
    // so failed DirectComposition setup can recover on the same runtime.
    app.cpu_first(mode)
        .blur_policy(rune::BlurPolicy::Auto)
        .color_scheme(scheme(settings, &theme))
        .release_gpu_when_minimized(Duration::from_secs(30))
}

/// Read effective host values in the view so an OS change or GPU handover
/// invalidates it. Send only transitions back to the mutable UI state.
pub(super) fn show_material(s: &State, cx: &Cx<State>) -> bool {
    let host = Host::read(cx);
    if s.appearance.host != host {
        s.post().send(move |s| s.appearance.host = host);
    }
    host.show_material(&s.settings)
}

impl Host {
    fn read<S: 'static>(cx: &Cx<S>) -> Self {
        Self {
            tier: cx.render_tier(),
            contrast: cx.system_contrast().is_some(),
            reduced_transparency: cx.system_reduced_transparency(),
            active: cx.window_backdrop(),
            // Rune advertises both Windows variants together once the
            // hardware DirectComposition surface is ready, even on Solid.
            #[cfg(windows)]
            supports_mica: cx.window_backdrop_supported(WindowBackdrop::Mica),
        }
    }

    fn blocked(self) -> bool {
        self.contrast || self.reduced_transparency
    }

    fn show_material(self, settings: &Settings) -> bool {
        self.active.is_active() && self.active == material(settings, self.blocked())
    }
}

/// Runs after the regular palette and cover accent have been resolved.
pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    #[cfg(windows)]
    let system_bar = crate::chrome::inset(s) == 0.;
    let a = &mut s.appearance;
    let scheme = if a.host.contrast {
        ColorScheme::System
    } else {
        scheme(&s.settings, &s.theme)
    };
    if a.scheme != Some(scheme) {
        tx.set_color_scheme(scheme);
        a.scheme = Some(scheme);
    }
    if a.zoom != Some(s.settings.zoom) {
        a.zoom = Some(s.settings.zoom);
        tx.set_window_size_limits(Some(size::least(s.settings.zoom)), None);
    }
    #[cfg(windows)]
    if s.renderer.pending().is_none() {
        a.sync_material(&s.settings, s.desktop.hidden, tx);
    }
    #[cfg(windows)]
    if let Some(window) = s.desktop.window.as_ref() {
        a.tint(window, &s.theme, system_bar);
    }
    // The host posts and setting changes already invalidate the view.
    false
}

#[cfg(windows)]
#[derive(PartialEq)]
struct Caption {
    dark: bool,
    colors: Option<(rune::Color, rune::Color)>,
}

#[cfg(windows)]
impl Appearance {
    pub(crate) fn window_replaced(&mut self) {
        self.caption = None;
    }

    fn sync_material(&mut self, settings: &Settings, hidden: bool, tx: &mut Tx) {
        let next = material(settings, self.host.blocked());
        if next == self.requested || hidden {
            return;
        }
        // Only a supported, live hardware surface may promote. A hidden
        // window would be released by Rune until the next reveal, taking
        // its media controls with it. Wait for the normal restore poll.
        if next.is_active() && !self.host.supports_mica {
            return;
        }
        // Rune replaces the HWND once on the first request from Solid.
        // Overlap that opaque -> transparent swap on Windows so the new
        // window draws and shows before the old one hides.
        #[cfg(all(windows, not(test)))]
        if next.is_active() && !self.host.active.is_active() {
            crate::renderer::request_material(next);
            self.requested = next;
            return;
        }
        #[cfg(all(windows, not(test)))]
        crate::renderer::cancel_material();
        // Clearing or switching between materials on an already-transparent
        // surface stays in place.
        tx.set_window_backdrop(next);
        self.requested = next;
    }

    fn tint(&mut self, handle: &rune::WindowHandle, theme: &Theme, system_bar: bool) {
        let caption = Caption {
            dark: theme.dark,
            colors: (system_bar && !self.host.contrast && !self.host.active.is_active())
                .then_some((theme.bg, theme.text)),
        };
        if self.caption.as_ref() == Some(&caption) {
            return;
        }
        // Use the existing platform helper for caption RGB. Rune still
        // handles dark mode on builds that only support that attribute.
        if supports(Feature::TitleBarColour) {
            let result = handle.with_raw_handle(|raw| {
                let Some(hwnd) = window::Handle::from_raw(raw.as_raw()) else {
                    return Ok(());
                };
                let colors = caption.colors.map(|(bg, text)| (rgb(bg), rgb(text)));
                window::title_bar(hwnd, caption.dark, colors)
            });
            if let Err(e) = result.flatten() {
                featherplay_controller::log!("title bar: {e}");
            }
        }
        self.caption = Some(caption);
    }
}

#[cfg(windows)]
fn rgb(color: rune::Color) -> window::Rgb {
    let [red, green, blue, _] = color.premul_srgb(1.).map(|v| (v * 255.).round() as u8);
    window::Rgb { red, green, blue }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_keeps_the_opaque_surface_and_placement_until_the_host_is_ready() {
        for (settings, mode) in [
            (Settings::default(), CpuFirst::Auto),
            (
                Settings {
                    backdrop: Backdrop::MicaAlt,
                    ..Settings::default()
                },
                CpuFirst::Auto,
            ),
            (
                Settings {
                    renderer: Renderer::Software,
                    backdrop: Backdrop::Mica,
                    ..Settings::default()
                },
                CpuFirst::Only,
            ),
        ] {
            let mut app = App::new(rune::AppSpec::without_init("test", (900., 650.), |_, _| {
                rune::el()
            }));
            app.window_options.position = Some((-1300, 60));
            let app = configure(app, &settings);
            assert_eq!(app.window_options.position, Some((-1300, 60)));
            assert_eq!(app.cpu_first, mode);
            assert_eq!(app.release_gpu_minimized, Some(Duration::from_secs(30)));
            assert!(!app.window_options.transparent);
            assert_eq!(app.window_backdrop, WindowBackdrop::None);
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_overlays_follow_the_effective_renderer() {
        let processor = cpu_first(Renderer::Software);
        let graphics = cpu_first(Renderer::Gpu);
        assert_eq!(overlay_kind(processor), RendererKind::Cpu);
        assert_eq!(overlay_kind(graphics), RendererKind::Gpu);
        assert_eq!(
            overlay_kind(graphics.resolve(Some("only"))),
            RendererKind::Cpu
        );
        assert_eq!(
            overlay_kind(processor.resolve(Some("gpu"))),
            RendererKind::Gpu
        );
    }

    #[cfg(windows)]
    fn request(a: &mut Appearance, settings: &Settings, hidden: bool) -> Option<WindowBackdrop> {
        let mut tx = Tx::default();
        a.sync_material(settings, hidden, &mut tx);
        assert_eq!(tx.cold().and_then(|c| c.window_transparent), None);
        tx.cold().and_then(|c| c.window_backdrop)
    }

    #[cfg(windows)]
    #[test]
    fn overlay_renewal_uses_the_monitor_containing_the_center_and_preserves_resize_direction() {
        use rune::{Align, OverlayPlacement, ScreenEdge};
        let mini = (340., 170.);
        assert_eq!(anchor((348., -902.), (2268., 178.), mini), None);
        assert_eq!(
            anchor((-1572., -902.), (348., 178.), mini),
            Some(OverlayPlacement::Edge {
                edge: ScreenEdge::Bottom,
                align: Align::End,
                inset: 8.,
                margin: 8.,
            })
        );
        assert!(matches!(
            anchor((-610., -972.), (1310., 108.), (700., 84.)),
            Some(OverlayPlacement::Edge {
                edge: ScreenEdge::Bottom,
                align: Align::Center,
                margin: 24.,
                ..
            })
        ));
    }

    #[cfg(windows)]
    #[test]
    fn live_mica_from_solid_waits_for_support_and_confirmation() {
        use std::cell::Cell;
        for (first, second) in [
            (Backdrop::Mica, Backdrop::MicaAlt),
            (Backdrop::MicaAlt, Backdrop::Mica),
        ] {
            let mut rt = rune::Runtime::new(
                Cell::new(Host::default()),
                |host: &Cell<Host>, cx| {
                    host.set(Host::read(cx));
                    rune::el().key("background").focusable(true).size(80., 32.)
                },
                (180., 60.),
                rune::Env::default(),
            );
            rt.frame(0.);
            rt.update(|_, tx| tx.focus("background", true));
            let mut a = Appearance::default();
            let mut settings = Settings::default();
            assert_eq!(request(&mut a, &settings, false), None);
            settings.backdrop = first;
            assert_eq!(request(&mut a, &settings, false), None);
            rt.set_render_tier(Some(RenderTier::HardwareGpu));
            rt.set_window_backdrop_supported(WindowBackdrop::Mica, true);
            rt.set_window_backdrop_supported(WindowBackdrop::MicaAlt, true);
            rt.frame(0.);
            a.host = rt.state.get();
            assert_eq!(request(&mut a, &settings, true), None);
            for selection in [
                first,
                second,
                Backdrop::Solid,
                second,
                first,
                Backdrop::Solid,
            ] {
                settings.backdrop = selection;
                let expected = material(&settings, false);
                assert!(!a.host.show_material(&settings));
                assert_eq!(request(&mut a, &settings, false), Some(expected));
                assert_eq!(request(&mut a, &settings, false), None);
                rt.set_window_backdrop(expected);
                rt.frame(0.);
                a.host = rt.state.get();
                assert_eq!(a.host.show_material(&settings), expected.is_active());
                assert_eq!(a.background_note(&settings), None);
                assert_eq!(rt.presented_focus_key(), Some("background"));
                assert_eq!(request(&mut a, &settings, true), None);
                // A suspended surface can lose confirmation temporarily.
                // Rune retains the request and reapplies it on restore.
                rt.set_window_backdrop(WindowBackdrop::None);
                rt.frame(0.);
                a.host = rt.state.get();
                assert!(!a.host.show_material(&settings));
                assert_eq!(request(&mut a, &settings, false), None);
                rt.set_window_backdrop(expected);
                rt.frame(0.);
                a.host = rt.state.get();
                assert_eq!(a.host.show_material(&settings), expected.is_active());
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn live_mica_falls_back_without_retries_and_resumes_after_blockers() {
        let mut settings = Settings {
            backdrop: Backdrop::MicaAlt,
            ..Settings::default()
        };
        let mut a = Appearance::default();
        for tier in [
            RenderTier::SoftwareCpu,
            RenderTier::SoftwareGpu,
            RenderTier::HardwareGpu,
        ] {
            a.host.tier = Some(tier);
            assert_eq!(request(&mut a, &settings, false), None);
            assert!(!a.host.show_material(&settings));
            assert_eq!(
                a.background_note(&settings),
                Some("Mica is unavailable on the current window.")
            );
        }
        a.host.supports_mica = true;
        assert_eq!(
            request(&mut a, &settings, false),
            Some(WindowBackdrop::MicaAlt)
        );
        // DWM may still refuse the request. Keep the opaque theme fill.
        assert!(!a.host.show_material(&settings));
        assert_eq!(request(&mut a, &settings, false), None);
        a.host.active = WindowBackdrop::MicaAlt;
        for (reduced, palette, renderer) in [
            (true, ColourTheme::Default, Renderer::Gpu),
            (false, ColourTheme::Nord, Renderer::Gpu),
            (false, ColourTheme::Default, Renderer::Software),
        ] {
            a.host.reduced_transparency = reduced;
            settings.colour_theme = palette;
            settings.renderer = renderer;
            assert!(!a.host.show_material(&settings));
            assert_eq!(
                request(&mut a, &settings, false),
                Some(WindowBackdrop::None)
            );
            a.host.reduced_transparency = false;
            settings.colour_theme = ColourTheme::Default;
            settings.renderer = Renderer::Gpu;
            assert_eq!(
                request(&mut a, &settings, false),
                Some(WindowBackdrop::MicaAlt)
            );
        }
    }

    #[test]
    fn mica_is_opt_in_and_yields_to_palettes_and_accessibility() {
        let mut settings = Settings::default();
        assert_eq!(material(&settings, false), WindowBackdrop::None);
        settings.backdrop = Backdrop::Mica;
        assert_eq!(material(&settings, false), WindowBackdrop::Mica);
        settings.backdrop = Backdrop::MicaAlt;
        assert_eq!(material(&settings, false), WindowBackdrop::MicaAlt);
        assert_eq!(material(&settings, true), WindowBackdrop::None);
        settings.colour_theme = ColourTheme::HighContrastLight;
        assert_eq!(material(&settings, false), WindowBackdrop::None);
        settings.colour_theme = ColourTheme::Nord;
        assert_eq!(material(&settings, false), WindowBackdrop::None);
    }

    #[test]
    fn a_palette_owns_the_frame_even_when_the_desktop_is_dark() {
        let mut settings = Settings {
            theme: ThemeMode::System,
            ..Settings::default()
        };
        assert_eq!(
            scheme(&settings, &Theme::new(&settings, true)),
            ColorScheme::System
        );
        settings.colour_theme = ColourTheme::CatppuccinLatte;
        assert_eq!(
            scheme(&settings, &Theme::new(&settings, true)),
            ColorScheme::Light
        );
    }
}
