//! Menus, dialogs and notes blur what is behind them, one of them at a time:
//! `one` picks which, and makes the others solid.
//! The player bar never blurs: its ground is solid, and the page that runs on
//! under it cannot show through.
//! Floating windows need a material supplied by the desktop instead,
//! confirmed separately for each window.
use std::cell::{Cell, RefCell};

use featherplay_store::Renderer;
#[cfg(not(feature = "probe"))]
use rune::WindowBackdrop;
use rune::{BackdropBlur, Color, ColorMatrix, Cx, El, Live, RenderTier, WakeKey};

use crate::{State, ui::Theme};

const SIGMA: f32 = 22.;
/// The longest a surface takes to fade out, with its blur.
const LEAVING: f64 = 0.25;
const FREE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"blurfree"));

/// Which surface has the blur, from one view to the next.
#[derive(Default)]
pub(crate) struct Front {
    key: RefCell<Option<String>>,
    /// Nobody has it until then: the last one is still fading out with it.
    free: Cell<Option<f64>>,
    /// The colour of what opens out of the bar, solid and over its blur. It
    /// goes with the bar's own.
    tones: RefCell<Option<[Live<Color>; 2]>>,
}

fn available<S: 'static>(cx: &Cx<S>, t: &Theme) -> bool {
    !t.high_contrast
        && cx.render_tier() == Some(RenderTier::HardwareGpu)
        && !cx.system_reduced_transparency()
        && cx.system_contrast().is_none()
}

/// Resolve once per view, before building any of the sheets.
pub(crate) fn begin(s: &State, cx: &Cx<State>) {
    s.frosted.set(
        s.settings.frosted_glass
            && s.settings.renderer == Renderer::Gpu
            && available(cx, &s.theme)
            && cx.blur_allowed(),
    );
}

pub(crate) enum Surface {
    Sheet,
    Dialog,
    Popover,
    Toast,
}

impl Surface {
    pub(crate) fn apply(self, s: &State, panel: El) -> El {
        if !s.frosted.get() {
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

/// The solid colour of what opens out of the player bar: a piece of it, one
/// step lighter.
pub(crate) fn lifted(s: &State) -> Color {
    if s.look.edge.is_some() {
        return s.look.float;
    }
    let [l, a, b, _] = crate::controls::tone(s).to_oklab();
    let (lift, most, chroma) = if s.theme.dark {
        (0.035, 1., 0.9)
    } else {
        (0.024, 0.988, 0.6)
    };
    let l = (l + lift).min(most);
    Color::from_oklab_mapped([l, a * chroma, b * chroma, 1.])
}

/// How much of its colour lies over the blur.
const OVER: f32 = 0.8;
/// What may have this ground.
const RAISED: [&str; 2] = ["queue-ground", "bar-popup-ground"];

fn tones(s: &State) -> [Live<Color>; 2] {
    let solid = lifted(s);
    let tones = [solid, solid.alpha(OVER)];
    let mut live = s.front.tones.borrow_mut();
    let live = live.get_or_insert_with(|| tones.map(Live::new));
    for (live, tone) in live.iter().zip(tones) {
        live.set(tone);
    }
    live.clone()
}

/// Its colour goes with the bar's between two views.
pub(crate) fn follow(s: &State) {
    if s.front.tones.borrow().is_some() {
        tones(s);
    }
}

/// The same as a ground, glass or solid. Of the page behind it only a little is
/// kept, so that no patch of it can be called by a colour's name.
pub(crate) fn raised(s: &State, ground: El) -> El {
    const KEPT: f32 = 0.2;
    debug_assert!(ground.key_ref().is_some_and(|key| RAISED.contains(&key)));
    let solid = lifted(s);
    let [plain, over] = tones(s);
    if s.look.edge.is_some() || !s.frosted.get() {
        return ground.fill(solid).live_fill(&plain);
    }
    // Grey as light as the bar, so that the blur itself has no song's colour.
    let grey = Color::from_oklab_mapped([s.look.bar.to_oklab()[0], 0., 0., 1.]);
    let grey = grey.premul_srgb(1.);
    let rows = std::array::from_fn(|i| {
        let mut row = [0.; 5];
        row[i] = if i < 3 { KEPT } else { 1. };
        row[4] = if i < 3 { grey[i] * (1. - KEPT) } else { 0. };
        row
    });
    let calm = BackdropBlur::new(SIGMA).color_matrix(ColorMatrix::from_rows(rows));
    let ground = ground.backdrop_blur(calm);
    ground.fill(solid.alpha(OVER)).live_fill(&over)
}

/// Leave the blur to Up next while it is there, else to the surface in front, or
/// the large one under a tip or a note. The others keep their colour and become
/// solid, whatever they are and wherever they were built.
pub(crate) fn one(s: &State, mut root: El) -> El {
    if !s.frosted.get() {
        s.front.key.take();
        s.front.free.set(None);
        return root;
    }
    // Where each is drawn, which for a portal is where its layer lies.
    let mut shown: Vec<(usize, usize, String)> = Vec::new();
    let (mut away, mut layers) = (Vec::new(), Vec::new());
    let mut n = 0;
    each(&mut root, None, &mut |el, portal| {
        n += 1;
        let cold = el.cold.get().and_then(|c| c.portal.as_deref());
        if let Some(layer) = cold.and_then(|p| p.overlay_target.as_ref()) {
            layers.push((layer.name().to_owned(), n));
        }
        if blurs(el) && el.vis.opacity > 0. {
            let key = el.key_ref().unwrap_or_default().to_owned();
            if let Some(layer) = portal {
                away.push((shown.len(), layer.to_owned()));
            }
            shown.push((n, n, key));
        }
    });
    for (i, layer) in away {
        shown[i].0 = layers
            .iter()
            .rfind(|(name, _)| *name == layer)
            .map_or(usize::MAX, |(_, at)| *at);
    }
    // What comes and goes over a large surface must not change its look.
    let rank = |key: &str| match key {
        "tip" | "notice" | "volume-capsule" => 0,
        "queue-ground" => 2,
        _ => 1,
    };
    let front = shown.iter().max_by_key(|(at, n, key)| (rank(key), *at, *n));
    let key = front.map(|(_, _, key)| key.clone());
    let last = s.front.key.replace(key.clone());
    // Also when nothing takes its place at once: it is still to be seen.
    let changes = last != key;
    if changes
        // What opened out of a button is back in it by then.
        && last.is_some_and(|last| {
            !last.ends_with("-ground") && shown.iter().all(|(_, _, k)| *k != last)
        })
    {
        s.front.free.set(Some(s.clock + LEAVING));
    }
    // What is there now has to be told when it may have the blur.
    if changes && key.is_some() && s.front.free.get().is_some() {
        s.wake()();
    }
    // With nothing to see, a tip on its way out may keep what it has.
    let Some(&(_, front, _)) = front else {
        return root;
    };
    let kept = s.front.free.get().is_none().then_some(front);
    n = 0;
    each(&mut root, None, &mut |el, _| {
        n += 1;
        if blurs(el) && Some(n) != kept {
            let solid = std::mem::replace(el, rune::el()).backdrop_blur(0.);
            let fill = solid.vis.fill.alpha(1.);
            let raised = solid.key_ref().is_some_and(|key| RAISED.contains(&key));
            let solid = solid.fill(fill);
            *el = if raised {
                solid.live_fill(&tones(s)[0])
            } else {
                solid
            };
        }
    });
    root
}

/// Give the blur on once the last surface has gone.
pub(crate) fn poll(s: &State, tx: &mut rune::Tx) -> bool {
    let waits = s.front.key.borrow().is_some();
    match s.front.free.get() {
        Some(at) if at > s.clock => {
            if waits {
                tx.wake_at_key(FREE, at);
            }
            false
        }
        at => {
            tx.cancel_wake(FREE);
            s.front.free.set(None);
            at.is_some() && waits
        }
    }
}

fn blurs(el: &El) -> bool {
    let extra = el.vis.cold.rare_extra_get();
    extra.is_some_and(|e| e.backdrop_blur > 0.)
}

/// Every element in the order it is written, with the layer it is drawn in if
/// that is not its parent's.
fn each(el: &mut El, layer: Option<&str>, visit: &mut impl FnMut(&mut El, Option<&str>)) {
    visit(el, layer);
    for child in &mut el.children {
        each(child, layer, visit);
    }
    let cold = el.cold.get().and_then(|c| c.portal.as_deref());
    if cold.is_some_and(|p| !p.portals.is_empty()) {
        for portal in &mut el.cold_mut().portal_mut().portals {
            let layer = portal.target.name().to_owned();
            each(&mut portal.content, Some(&layer), visit);
        }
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

/// Whether the desktop's material lies behind a window of its own.
#[cfg(not(feature = "probe"))]
pub(crate) fn active<S: 'static>(cx: &Cx<S>, t: &Theme) -> bool {
    cx.window_backdrop().is_active() && available(cx, t) && !t.themed
}

#[cfg(not(feature = "probe"))]
pub(crate) fn popup<S: 'static>(cx: &Cx<S>, t: &Theme, fallback: Color) -> Color {
    if active(cx, t) {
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
        let dialog = get("actions-panel");
        assert_eq!(dialog.backdrop_blur, if on { SIGMA } else { 0. });
        assert_eq!(dialog.fill.a < 1., on);
        // The bar is solid either way, over a page that ends under it.
        let bar = get("player-bar");
        assert_eq!((bar.backdrop_blur, bar.fill.a), (0., 1.));
        let page = get("page-content").rect;
        let (end, [_, top, _, height]) = (page[1] + page[3], bar.rect);
        assert!(end > top && end < top + height);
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
    assert!(!rt.elements().iter().any(|e| e.path.contains("/bar-light/")));
    rt.set_system_contrast(None);
    rt.frame(0.);
    check(&mut rt, true);
    rt.set_render_tier(Some(RenderTier::SoftwareCpu));
    check(&mut rt, false);
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use rune::{Env, Key, RendererKind, Runtime, tooling::HeadlessScopeGuard};

    use super::*;

    const DT: f64 = 1. / 60.;

    fn window(page: &str, size: (f32, f32)) -> Runtime<State> {
        let mut state = crate::probe::start(page, true).unwrap();
        state.settings.frosted_glass = true;
        let mut rt = crate::shell::app(state).headless_runtime(size, Env::new(true, 1.));
        rt.set_renderer_kind(RendererKind::Gpu);
        rt.set_render_tier(Some(RenderTier::HardwareGpu));
        rt.frame(0.);
        rt.frame(1.);
        rt
    }

    /// What is drawn with a blur, copies on their way out included.
    fn blurred(rt: &Runtime<State>) -> Vec<String> {
        rt.elements()
            .iter()
            .filter(|e| e.backdrop_blur > 0. && e.opacity * e.layer_opacity > 0.)
            .map(|e| e.key.as_deref().unwrap_or(&e.path).to_owned())
            .collect()
    }

    /// A quarter of a second, one frame at a time, to where it comes to rest.
    fn play(rt: &mut Runtime<State>, what: &str) -> Vec<String> {
        for frame in 0..24 {
            rt.frame(DT);
            let found = blurred(rt);
            assert!(found.len() < 2, "{what}, frame {frame}: {found:?}");
        }
        blurred(rt)
    }

    fn press(rt: &mut Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }

    fn escape(rt: &mut Runtime<State>) {
        rt.key(Key::Escape.into());
        rt.key_up(Key::Escape.into());
    }

    #[test]
    fn a_menu_takes_the_blur_from_a_note_and_gives_it_back() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = window("still-now-playing", (1280., 800.));
        rt.update(|s, _| {
            s.settings.nowplaying_side_open = false;
        });
        play(&mut rt, "no Up next");
        rt.update(|s, _| s.notice("Saved"));
        assert_eq!(play(&mut rt, "note"), ["notice"]);
        crate::lyrics::open_song_menu(&mut rt);
        assert_eq!(play(&mut rt, "menu over note"), ["actions-ground"]);
        escape(&mut rt);
        assert_eq!(play(&mut rt, "menu gone"), ["notice"]);
        rt.update(|s, _| s.toggle_queue());
        assert_eq!(play(&mut rt, "Up next"), ["queue-ground"]);
        crate::lyrics::open_song_menu(&mut rt);
        assert_eq!(play(&mut rt, "menu over Up next"), ["queue-ground"]);
        escape(&mut rt);
        rt.update(|s, _| {
            s.toggle_queue();
            s.dismiss_notice();
        });
        play(&mut rt, "nothing");

        // The note is on its way out for a frame before something else opens.
        rt.update(|s, _| s.notice("Saved"));
        play(&mut rt, "another note");
        rt.update(|s, _| s.dismiss_notice());
        rt.frame(DT);
        rt.update(|s, _| s.toggle_queue());
        assert_eq!(play(&mut rt, "Up next after a note"), ["queue-ground"]);
    }

    #[test]
    fn a_dialog_takes_it_from_the_picked_songs() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = window("playlist", (1280., 800.));
        press(&mut rt, "playlist-pick-0");
        assert_eq!(play(&mut rt, "picked"), ["playlist-selection"]);
        rt.update(|s, _| s.confirm_close = true);
        assert_eq!(play(&mut rt, "dialog over picked"), ["confirm-quit"]);
        escape(&mut rt);
        assert_eq!(play(&mut rt, "dialog gone"), ["playlist-selection"]);
    }

    #[test]
    fn a_sheet_a_drawer_and_a_tip_share_one_blur() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = window("still-home", (900., 700.));
        rt.update(|s, _| s.toggle_queue());
        assert_eq!(play(&mut rt, "sheet"), ["queue-ground"]);
        let (x, y) = rt.find("seek").unwrap();
        rt.pointer_move(x, y);
        assert_eq!(play(&mut rt, "tip over sheet"), ["queue-ground"]);
        rt.pointer_move(x, 4.);
        assert_eq!(play(&mut rt, "tip gone"), ["queue-ground"]);

        let mut rt = window("still-home", (700., 700.));
        rt.update(|s, _| s.notice("Saved"));
        press(&mut rt, "sidebar");
        assert_eq!(play(&mut rt, "drawer under note").len(), 1);
        rt.update(|s, _| s.dismiss_notice());
        assert_eq!(play(&mut rt, "note gone").len(), 1);
    }

    /// A menu that is mounted elsewhere than where it is written.
    #[test]
    fn a_menu_in_the_popup_layer_counts_as_well() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = window("home", (1280., 800.));
        rt.update(|s, _| s.notice("Saved"));
        let (x, y) = rt.find("liked-songs").unwrap();
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        assert_eq!(play(&mut rt, "sidebar menu"), ["sidebar-menu"]);
        escape(&mut rt);
        assert_eq!(play(&mut rt, "sidebar menu gone"), ["notice"]);
    }
}
