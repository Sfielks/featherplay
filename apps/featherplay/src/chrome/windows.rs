//! Windows keeps the sizing frame and the native caption hit tests. Rune owns
//! the pixels and the accessible actions. A system caption can be restored
//! without replacing the window or its taskbar and media registrations.

#[cfg(not(feature = "probe"))]
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

use featherplay_platform::window::{self, CaptionButton, CaptionState, TitleBar};
use rune::{Color, Cx, El, FillRule, Icon, Shape, canvas_with, icon, row};

use super::HEIGHT;
use crate::State;

const BUTTON: f32 = 46.;
pub(crate) const STRIP: f32 = 3. * BUTTON;

#[derive(Default)]
pub(crate) struct Chrome {
    // The window procedure can run during a layout or a settings change.
    // Share only the last geometry and queue feedback for the next turn.
    bar: Rc<RefCell<TitleBar>>,
    controls: RefCell<Vec<(f32, f32)>>,
    caption: Option<CaptionState>,
    #[cfg(not(feature = "probe"))]
    frame: Rc<Cell<Frame>>,
}

#[cfg(not(feature = "probe"))]
#[derive(Clone, Copy, Default)]
enum Frame {
    #[default]
    Initial,
    Installed(bool),
    Unavailable(bool),
}

pub(crate) fn inset(s: &State) -> f32 {
    #[cfg(not(feature = "probe"))]
    match s.chrome.frame.get() {
        Frame::Initial => {}
        Frame::Installed(true) | Frame::Unavailable(true) => return STRIP,
        Frame::Installed(false) | Frame::Unavailable(false) => return 0.,
    }
    if s.settings.system_title_bar {
        0.
    } else {
        STRIP
    }
}

/// Rune records the integrated client height for live recreation. Windows
/// then adds a caption to that height before our subclass extends the client
/// area again. Keep the old outer height across both Mica and renderer swaps.
#[cfg(not(feature = "probe"))]
pub(crate) fn preserve_outer_height(mut app: rune::App<State>) -> rune::App<State> {
    let mut release = app.on_window_released.take();
    let mut install = app.on_window.take();
    let saved = Rc::new(Cell::new(None));
    let previous = saved.clone();
    app.on_window_released(move |handle| {
        previous.set(handle.native_window().and_then(|w| {
            // A system caption and maximised restore bounds already use
            // decorated frame metrics. Check the actual top edge as in placement.
            if w.is_maximized()
                || w.is_minimized() == Some(true)
                || w.fullscreen().is_some()
                || w.inner_position().ok()?.y != w.outer_position().ok()?.y
            {
                return None;
            }
            Some(w.outer_size().height)
        }));
        if let Some(release) = &mut release {
            release(handle);
        }
    })
    .on_window(move |handle| {
        // Resize while the replacement is still decorated, before Rune
        // samples its geometry and presents the first frame.
        if let Some(previous) = saved.take()
            && let Some(w) = handle.native_window()
            && !w.is_maximized()
            && w.fullscreen().is_none()
        {
            let mut size = w.inner_size();
            if let Some(height) = decorated_height(previous, w.outer_size().height, size.height) {
                size.height = height;
                let _ = w.request_inner_size(size);
            }
        }
        if let Some(install) = &mut install {
            install(handle);
        }
    })
}

#[cfg(not(feature = "probe"))]
fn decorated_height(previous: u32, outer: u32, inner: u32) -> Option<u32> {
    let excess = outer.checked_sub(previous)?;
    inner.checked_sub(excess).filter(|&h| h > 0 && h < inner)
}

/// Register on every native creation, including GPU recovery. No HWND
/// escapes Rune's handle borrow.
#[cfg(not(feature = "probe"))]
pub(crate) fn installer(s: &State) -> impl Fn(&rune::WindowHandle) + 'static {
    use featherplay_store::Settings;

    let post = s.post();
    let bar = s.chrome.bar.clone();
    let frame = s.chrome.frame.clone();
    let initial = !s.settings.system_title_bar;
    // The subclass skips calls below this upper bound. The exact height
    // changes with UI zoom and is part of the hit map.
    let max_zoom = Settings::ZOOMS.into_iter().max().unwrap_or(Settings::ZOOM);
    let bound = HEIGHT * f32::from(max_zoom) / f32::from(Settings::ZOOM);
    move |window| {
        let on = match frame.get() {
            Frame::Installed(on) => on,
            _ => initial,
        };
        let read = bar.clone();
        let report = post.clone();
        let result = window.with_raw_handle(|raw| {
            let h = window::Handle::from_raw(raw.as_raw()).ok_or("missing Win32 handle")?;
            window::own_title_bar(
                h,
                on,
                bound,
                move || read.try_borrow().map(|bar| bar.clone()).unwrap_or_default(),
                move |caption| report.send(move |s| s.chrome.caption = Some(caption)),
            )?;
            if let Err(e) = window::prepare_jumps(h) {
                featherplay_controller::log!("resize: {e}");
            }
            Ok::<_, String>(())
        });
        match result.flatten() {
            Ok(()) => frame.set(Frame::Installed(on)),
            Err(error) => {
                frame.set(Frame::Unavailable(false));
                featherplay_controller::log!("title bar: {error}");
            }
        }
    }
}

#[cfg(not(feature = "probe"))]
pub(crate) fn sync(s: &State) -> bool {
    let Frame::Installed(on) = s.chrome.frame.get() else {
        return false;
    };
    let wanted = !s.settings.system_title_bar;
    if wanted == on {
        return false;
    }
    let Some(window) = &s.desktop.window else {
        return false;
    };
    let result = window.with_raw_handle(|raw| {
        let h = window::Handle::from_raw(raw.as_raw()).ok_or("missing Win32 handle")?;
        window::set_own_title_bar(h, wanted)
    });
    match result.flatten() {
        Ok(()) => s.chrome.frame.set(Frame::Installed(wanted)),
        Err(error) => {
            // A failed switch must leave a previously integrated window
            // with its controls until the next native creation.
            s.chrome.frame.set(Frame::Unavailable(on));
            featherplay_controller::log!("switch title bar: {error}");
        }
    }
    true
}

/// Controls are (left, width) pairs in the same logical units as the header.
pub(crate) fn hits(s: &State, controls: &[(f32, f32)]) {
    let mut spans = s.chrome.controls.borrow_mut();
    spans.clear();
    spans.extend_from_slice(controls);
}

pub(crate) fn layout(bar: &mut TitleBar, controls: &[(f32, f32)], width: f32, scale: f32) {
    let px = |value: f32| (value * scale).round() as i32;
    bar.height = px(HEIGHT);
    bar.buttons_x = px(width - STRIP);
    bar.button_w = px(BUTTON);
    bar.controls.clear();
    for &(x, w) in controls {
        if w > 0. {
            bar.controls.push((px(x), px(x + w)));
        }
    }
}

macro_rules! glyph {
    ($name:literal, $path:literal) => {
        Icon {
            name: concat!("featherplay-caption-", $name),
            view: 10.,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="1" d=""#,
                $path,
                r#""/>"#
            ),
        }
    };
}

static MINIMISE: Icon = glyph!("minimise", "M0 5.5 H10");
static CLOSE: Icon = glyph!("close", "M0.2 0.2 L9.8 9.8 M9.8 0.2 L0.2 9.8");

/// Maximise and Restore as Windows 11 draws them (E922 and E923 of Segoe
/// Fluent Icons), with every line on whole pixels at any scale. `size` is the
/// box they are centred in.
fn window_glyph(maximised: bool, size: f32, ink: Color) -> El {
    canvas_with(move |_, scale| {
        let path = window_path(maximised, size, scale);
        Shape::new().fill_svg_with(&path, FillRule::EvenOdd, ink)
    })
    .size(size, size)
}

fn window_path(maximised: bool, size: f32, scale: f32) -> String {
    // In device pixels, and back to points where they are written.
    let side = (10. * scale).round();
    let line = scale.round().max(1.);
    let corner = 1.5 * scale;
    let from = ((size * scale - side) * 0.5).round();
    let at = |v: f32| (from + v) / scale;
    let square = |x: f32, y: f32, side: f32, r: f32| {
        let (left, top, right, low) = (at(x), at(y), at(x + side), at(y + side));
        let r = r.max(0.) / scale;
        format!(
            "M{} {top}H{}A{r} {r} 0 0 1 {right} {}V{}A{r} {r} 0 0 1 {} {low}\
             H{}A{r} {r} 0 0 1 {left} {}V{}A{r} {r} 0 0 1 {} {top}Z",
            left + r,
            right - r,
            top + r,
            low - r,
            right - r,
            left + r,
            low - r,
            top + r,
            left + r,
        )
    };
    let outline = |x: f32, y: f32, side: f32| {
        square(x, y, side, corner) + &square(x + line, y + line, side - 2. * line, corner - line)
    };
    if !maximised {
        return outline(0., 0., side);
    }
    // The window behind looks out by this much. Its far corner is rounder,
    // and its two ends follow the corners that the one in front hides.
    let out = (2. * scale).round();
    let far = 3. * scale;
    let end = out + corner - (corner * corner - (corner - line).powi(2)).max(0.).sqrt();
    let behind = format!(
        "M{} {}A{r} {r} 0 0 1 {} {}H{}A{f} {f} 0 0 1 {} {}V{}\
         A{r} {r} 0 0 1 {} {}V{}A{i} {i} 0 0 0 {} {}Z",
        at(end),
        at(line),
        at(out + corner),
        at(0.),
        at(side - far),
        at(side),
        at(far),
        at(side - out - corner),
        at(side - line),
        at(side - end),
        at(far),
        at(side - far),
        at(line),
        r = corner / scale,
        f = far / scale,
        i = (far - line) / scale,
    );
    outline(0., out, side - out) + &behind
}

pub(crate) fn buttons(s: &State, cx: &Cx<State>) -> Option<El> {
    if inset(s) == 0. || cx.is_full_screen() {
        return None;
    }
    let width = cx.window_size().0;
    layout(
        &mut s.chrome.bar.borrow_mut(),
        &s.chrome.controls.borrow(),
        width,
        cx.env().scale,
    );
    let state = s.chrome.caption.unwrap_or(CaptionState {
        active: true,
        maximised: cx.is_maximized(),
        hover: None,
        pressed: None,
    });
    Some(caption(s, width, state, |s| s.desktop.window.as_ref()))
}

/// Every set of caption buttons sends its system commands to its own window.
pub(crate) fn caption(
    s: &State,
    width: f32,
    state: CaptionState,
    window_of: fn(&State) -> Option<&rune::WindowHandle>,
) -> El {
    let button = |action, id: &str, name: String| {
        let theme = &s.theme;
        let over = state.hover == Some(action);
        let down = over && state.pressed == Some(action);
        let (bg, fg) = if over && theme.high_contrast {
            (theme.solid, theme.on_solid)
        } else if over && action == CaptionButton::Close {
            (
                Color::srgb(0xc42b1c).alpha(if down { 0.9 } else { 1. }),
                Color::WHITE.alpha(if down { 0.7 } else { 1. }),
            )
        } else {
            let alpha = match (theme.dark, over, down) {
                (_, false, _) => 0.,
                (true, _, true) => 0.039,
                (true, _, false) => 0.059,
                (false, _, true) => 0.024,
                (false, _, false) => 0.035,
            };
            let fg = if state.active || theme.high_contrast {
                theme.text
            } else {
                theme.text.alpha(if theme.dark { 0.365 } else { 0.361 })
            };
            (theme.text.alpha(alpha), fg)
        };
        let glyph = match action {
            CaptionButton::Minimise => icon(&MINIMISE, 10.).color(fg),
            CaptionButton::Maximise => window_glyph(state.maximised, 16., fg),
            CaptionButton::Close => icon(&CLOSE, 10.).color(fg),
        };
        row()
            .key(id)
            .role("button")
            .label(name)
            .focusable(false)
            .size(BUTTON, HEIGHT)
            .center()
            .fill(bg)
            .child(glyph)
            // Mouse presses are non-client messages. Screen readers should
            // issue the same system command, including the normal close flow.
            .on_press(move |s: &mut State| {
                if let Some(window) = window_of(s) {
                    let _ = window.with_raw_handle(|raw| {
                        if let Some(h) = window::Handle::from_raw(raw.as_raw()) {
                            window::caption_button(h, action);
                        }
                    });
                }
            })
    };
    let label = if state.maximised {
        s.tr("Restore")
    } else {
        s.tr("Maximise")
    };
    row()
        .key("caption")
        .absolute(width - STRIP, 0.)
        .size(STRIP, HEIGHT)
        .child(button(
            CaptionButton::Minimise,
            "caption-minimise",
            s.tr("Minimise"),
        ))
        .child(button(CaptionButton::Maximise, "caption-maximise", label))
        .child(button(CaptionButton::Close, "caption-close", s.tr("Close")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use window::{TitleHit, title_hit};

    // Send both scales to the pinned Rune host without needing a second display.
    // Only the messages change scale. The real monitor and its frame metrics stay put.
    #[cfg(not(feature = "probe"))]
    #[test]
    fn a_scale_change_does_not_add_a_caption_to_the_window_or_its_minimum() {
        use ::windows::Win32::{
            Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM},
            UI::Shell::{DefSubclassProc, SetWindowSubclass},
            UI::WindowsAndMessaging::{
                GetWindowPlacement, IsIconic, IsWindowVisible, IsZoomed, MINMAXINFO, SW_HIDE,
                SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER,
                SWP_SHOWWINDOW, SendMessageW, SetWindowPlacement, ShowWindow, WINDOWPLACEMENT,
                WINDOWPOS, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_GETDPISCALEDSIZE,
                WM_GETMINMAXINFO, WM_WINDOWPOSCHANGING, WPF_RESTORETOMAXIMIZED,
            },
        };
        use rune::raw_window_handle::HasWindowHandle;
        use rune_host::platform::win32;
        use rune_window::{
            application::ApplicationHandler,
            dpi::LogicalSize,
            event::WindowEvent,
            event_loop::{ActiveEventLoop, EventLoop},
            platform::windows::EventLoopBuilderExtWindows,
            window::{WindowAttributes, WindowId},
        };

        // ShowWindow changes the real minimise/restore state. Suppress the show itself.
        unsafe extern "system" fn keep_hidden(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
            _: usize,
            _: usize,
        ) -> LRESULT {
            if msg == WM_WINDOWPOSCHANGING {
                // SAFETY: this message supplies a writable WINDOWPOS.
                let pos = unsafe { &mut *(lp.0 as *mut WINDOWPOS) };
                pos.flags &= !SWP_SHOWWINDOW;
                pos.flags |= SWP_NOACTIVATE | SWP_NOZORDER;
            }
            // SAFETY: forward the same message to the rest of the subclass chain.
            unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
        }

        struct Check;
        impl ApplicationHandler for Check {
            fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

            fn resumed(&mut self, events: &ActiveEventLoop) {
                let w = events
                    .create_window(
                        WindowAttributes::default()
                            .with_visible(false)
                            .with_active(false)
                            .with_inner_size(LogicalSize::new(1280., 800.))
                            .with_min_inner_size(LogicalSize::new(480., 600.)),
                    )
                    .unwrap();
                win32::follow_suggested_rect(&w);
                let hwnd = HWND(win32::hwnd(&w).unwrap());
                let h = window::Handle::from_raw(w.window_handle().unwrap().as_raw()).unwrap();
                window::own_title_bar(h, true, HEIGHT, TitleBar::default, |_| {}).unwrap();
                let scale = w.scale_factor();
                let dpi = (scale * 96.).round() as u32;
                // Scale up first so rounding cannot lose a pixel on the trip back.
                let target = if dpi >= 192 { dpi + 48 } else { 192 };
                let start = w.outer_size();
                let expected_size = |own_bar: bool| {
                    let inner = w.inner_size();
                    let (left, top, right, bottom) = window::frame_insets(target as f32 / 96.);
                    let scaled =
                        |px| (f64::from(px) * f64::from(target) / f64::from(dpi)).round() as i32;
                    SIZE {
                        cx: scaled(inner.width) + left + right,
                        cy: scaled(inner.height) + bottom + if own_bar { 0 } else { top },
                    }
                };
                let mut info = MINMAXINFO::default();
                // SAFETY: all messages are synchronous on our own thread. The buffers
                // stay live until the hidden window has finished handling each one.
                unsafe {
                    SendMessageW(
                        hwnd,
                        WM_GETMINMAXINFO,
                        None,
                        Some(LPARAM(&raw mut info as isize)),
                    );
                    let proposed_size = |dpi: u32| {
                        let mut size = SIZE::default();
                        SendMessageW(
                            hwnd,
                            WM_GETDPISCALEDSIZE,
                            Some(WPARAM(dpi as usize)),
                            Some(LPARAM(&raw mut size as isize)),
                        );
                        size
                    };
                    let change = |dpi: u32, width, height| {
                        // Minimized icon coordinates must never become the restore position.
                        let origin = if IsIconic(hwnd).as_bool() { -32000 } else { 0 };
                        let rect = RECT {
                            left: origin,
                            top: origin,
                            right: origin + width,
                            bottom: origin + height,
                        };
                        SendMessageW(
                            hwnd,
                            WM_DPICHANGED,
                            Some(WPARAM((dpi | dpi << 16) as usize)),
                            Some(LPARAM(&raw const rect as isize)),
                        );
                        w.outer_size()
                    };
                    let size = proposed_size(target);
                    assert_eq!(size, expected_size(true));
                    for _ in 0..3 {
                        let moved = change(target, size.cx, size.cy);
                        assert_eq!(moved.height, size.cy as u32);
                        assert_eq!(moved.width, size.cx as u32);
                        SendMessageW(hwnd, WM_ENTERSIZEMOVE, None, None);
                        assert_eq!(change(dpi, start.width as i32, start.height as i32), start);
                        SendMessageW(hwnd, WM_EXITSIZEMOVE, None, None);
                    }
                    assert!(SetWindowSubclass(hwnd, Some(keep_hidden), 1, 0).as_bool());
                    let placement = || {
                        assert!(!IsWindowVisible(hwnd).as_bool());
                        let mut p = WINDOWPLACEMENT {
                            length: size_of::<WINDOWPLACEMENT>() as u32,
                            ..Default::default()
                        };
                        GetWindowPlacement(hwnd, &mut p).unwrap();
                        p
                    };
                    for (own_bar, maximised) in [(true, false), (true, true), (false, false)] {
                        window::set_own_title_bar(h, own_bar).unwrap();
                        let normal = w.outer_size();
                        let inner = w.inner_size();
                        let expected = expected_size(own_bar);
                        if maximised {
                            // Restore to maximised without activating the window.
                            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
                            let mut p = placement();
                            p.flags |= WPF_RESTORETOMAXIMIZED;
                            p.showCmd = SW_HIDE.0 as u32;
                            SetWindowPlacement(hwnd, &p).unwrap();
                            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        }
                        assert_eq!(IsZoomed(hwnd).as_bool(), maximised);
                        let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
                        assert!(IsIconic(hwnd).as_bool());
                        let before = placement().rcNormalPosition;
                        let while_minimised = |dpi: u32, expected: SIZE| {
                            assert_eq!(proposed_size(dpi), expected);
                            change(dpi, expected.cx, expected.cy);
                            assert!(IsIconic(hwnd).as_bool());
                            let r = placement().rcNormalPosition;
                            assert_eq!((r.left, r.top), (before.left, before.top));
                            assert_eq!(
                                (r.right - r.left, r.bottom - r.top),
                                (expected.cx, expected.cy)
                            );
                        };
                        while_minimised(target, expected);
                        while_minimised(
                            dpi,
                            SIZE {
                                cx: normal.width as i32,
                                cy: normal.height as i32,
                            },
                        );
                        while_minimised(target, expected);
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        assert_eq!(IsZoomed(hwnd).as_bool(), maximised);
                        if maximised {
                            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        }
                        let restored = placement().rcNormalPosition;
                        assert_eq!((restored.left, restored.top), (before.left, before.top));
                        assert!(!IsIconic(hwnd).as_bool());
                        assert_eq!(w.outer_size().width, expected.cx as u32);
                        assert_eq!(w.outer_size().height, expected.cy as u32);
                        // The actual frame is still at the monitor's original DPI.
                        assert_eq!(
                            w.inner_size().width + (normal.width - inner.width),
                            expected.cx as u32
                        );
                        assert_eq!(
                            w.inner_size().height + (normal.height - inner.height),
                            expected.cy as u32
                        );
                        change(dpi, start.width as i32, start.height as i32);
                    }
                }
                assert_eq!(
                    info.ptMinTrackSize.y,
                    (600. * scale).round() as i32 + window::frame_insets(scale as f32).3
                );
                events.exit();
            }
        }
        EventLoop::builder()
            .with_any_thread(true)
            .build()
            .unwrap()
            .run_app(&mut Check)
            .unwrap();
    }

    #[cfg(not(feature = "probe"))]
    #[test]
    fn repeated_integrated_replacements_preserve_outer_height() {
        for (caption, bottom) in [(31, 8), (39, 10), (47, 12)] {
            let mut outer = 808;
            for _ in 0..4 {
                let integrated = outer - bottom;
                let created = integrated + caption + bottom;
                let height = decorated_height(outer, created, integrated).unwrap();
                outer = height + caption + bottom;
                assert_eq!(outer, 808);
            }
        }
        assert_eq!(decorated_height(808, 808, 769), None);
        assert_eq!(decorated_height(0, 808, 769), None);
    }

    #[test]
    fn controls_caption_and_resize_match_the_zoomed_view() {
        let mut bar = TitleBar::default();
        let scale = 1.25 * 1.5;
        layout(&mut bar, &[(80., 32.), (220., 410.)], 1000., scale);
        let at = |x: f32, y: f32| {
            title_hit(
                &bar,
                (x * scale).round() as i32,
                (y * scale).round() as i32,
                5,
            )
        };
        assert_eq!(at(80., 1.), TitleHit::Top);
        assert_eq!(at(80., 20.), TitleHit::Client);
        assert_eq!(at(112., 20.), TitleHit::Drag);
        assert_eq!(at(340., 20.), TitleHit::Client);
        assert_eq!(at(810., 20.), TitleHit::Drag);
        assert_eq!(at(810., HEIGHT), TitleHit::Client);
        assert_eq!(at(885., 20.), TitleHit::Button(CaptionButton::Minimise));
        assert_eq!(at(931., 20.), TitleHit::Button(CaptionButton::Maximise));
        assert_eq!(at(977., 20.), TitleHit::Button(CaptionButton::Close));
        layout(&mut bar, &[], 1200., 1.);
        assert_eq!(title_hit(&bar, 90, 20, 0), TitleHit::Drag);
    }

    #[cfg(feature = "probe")]
    #[test]
    fn folding_the_sidebar_keeps_the_moving_controls_out_of_the_drag_area() {
        let _scope = rune::tooling::HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-home", true).unwrap();
        s.settings.queue_open = false;
        s.settings.reduce_motion = featherplay_store::ReduceMotion::Off;
        let mut rt = crate::probe::mount(s, (1100., 720.));
        // At x=820 the title bar is free after folding and over Search after reopening.
        for at_rest in [TitleHit::Drag, TitleHit::Client] {
            rt.click("sidebar");
            for _ in 0..32 {
                rt.frame(1. / 60.);
                let bar = rt.state.chrome.bar.borrow();
                for key in ["search-focus", "navigation"] {
                    let [x, _, w, _] = rt.presented(key).unwrap().0;
                    let end = (x + w).min(bar.buttons_x as f32);
                    for at in [x + 1., end - 1.] {
                        assert_eq!(
                            title_hit(&bar, at.round() as i32, 24, 4),
                            TitleHit::Client,
                            "{key} at {at}, bar {bar:?}"
                        );
                    }
                }
            }
            assert_eq!(
                title_hit(&rt.state.chrome.bar.borrow(), 820, 24, 4),
                at_rest
            );
        }
    }

    #[cfg(feature = "probe")]
    #[test]
    fn caption_labels_follow_maximisation_and_system_frame_choice() {
        let _scope = rune::tooling::HeadlessScopeGuard::enter();
        let s = crate::probe::start("home", true).unwrap();
        let mut rt = crate::shell::app(s).headless_runtime((1100., 720.), rune::Env::new(true, 1.));
        rt.frame(0.);
        for (name, x) in [("Minimise", 962.), ("Maximise", 1008.), ("Close", 1054.)] {
            let button = rt
                .find_by_role_in("caption", "button", &rt.state.tr(name))
                .unwrap();
            assert!(!button.focusable);
            assert_eq!(button.rect, [x, 0., BUTTON, HEIGHT]);
        }
        for id in ["sidebar", "back", "forward", "room", "search"] {
            let (x, y) = rt.find(id).unwrap();
            assert_eq!(
                title_hit(&rt.state.chrome.bar.borrow(), x as i32, y as i32, 4),
                TitleHit::Client,
                "{id} must not drag the window"
            );
        }
        rt.set_maximized(true);
        rt.frame(0.);
        assert!(
            rt.find_by_role_in("caption", "button", &rt.state.tr("Restore"))
                .is_ok()
        );
        rt.update(|s, _| s.settings.system_title_bar = true);
        rt.frame(0.);
        assert!(rt.find("caption").is_none());
        rt.update(|s, _| s.settings.system_title_bar = false);
        rt.frame(0.);
        assert!(rt.find("caption-close").is_some());

        // Window points at 150% zoom. The whole target must reach the client.
        for width in [480., 510., 552., 580.] {
            let mut s = crate::probe::start("still-home-returning", true).unwrap();
            s.settings.zoom = 150;
            let mut rt = crate::browse::tests::still(s, (width, 600.));
            let check = |rt: &rune::Runtime<State>, key: &str| {
                let [x, y, w, h] = rt.presented(key).unwrap().0;
                let bar = rt.state.chrome.bar.borrow();
                for at in [x + 1., x + w - 1.] {
                    assert_eq!(
                        title_hit(
                            &bar,
                            (at * 1.5).round() as i32,
                            ((y + h / 2.) * 1.5).round() as i32,
                            4
                        ),
                        TitleHit::Client,
                        "{key} at {width}, x={at}"
                    );
                }
            };
            rt.click("sidebar");
            rt.settle_all();
            check(&rt, "sidebar-close");
            let close = rt
                .find_by_role_in("sidebar-panel", "button", "Close")
                .unwrap();
            assert!(close.focusable);
            rt.click("sidebar-close");
            rt.settle_all();
            assert!(!rt.state.sidebar.open);
            for key in ["sidebar", "back", "forward", "room", "search-focus"] {
                check(&rt, key);
            }
            rt.click("search-focus");
            rt.frame(0.);
            assert_eq!(rt.presented_focus_key(), Some("search"));
        }
    }
}
