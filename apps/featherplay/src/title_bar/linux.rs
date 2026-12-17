//! The window's own title bar on Linux. The window has no frame from the desktop
//! (`AppWindow.no-frame`, from `Frame.bare`), so the app does what the frame did, from the
//! window's winit events (`wheel.rs` hands them here first): the row's free space moves the
//! window (`drag_window`), a double-click there maximises or restores it, a right-click opens
//! the desktop's window menu (Wayland: `show_window_menu`; X11: `_GTK_SHOW_WINDOW_MENU`, which
//! Mutter answers), the band inside the window's edges sizes it (`drag_resize_window`, with the
//! matching pointer shape), and the window buttons are the row's (`CaptionButtons`): their
//! hover and press are set here, and a click minimises, maximises or closes.
//!
//! An X11 window manager that frames the window anyway (it ignores the hint to leave it bare)
//! draws a title bar of its own above the window: then the row gives the window buttons up
//! (`Frame.own-bar` off, as Settings' System), so there's never a second set.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use featherplay_platform::window::{
    self, CaptionButton, ResizeEdge, TitleBar, TitleHit, resize_edge, title_hit,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use slint::platform::WindowEvent as SlintEvent;
use slint::winit_030::EventResult;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::dpi::PhysicalPosition;
use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
use slint::winit_030::winit::window::{CursorIcon, ResizeDirection};

use crate::ui::{AppWindow, Frame, Immersive, Theme};

/// The band inside the window's edges that sizes it, and how far a corner reaches along each
/// of its edges, logical pixels. GNOME on Wayland leaves no frame outside the window to grab.
const BAND: f32 = 6.0;
const CORNER: f32 = 16.0;

/// Two presses on the row's free space this close in time and place are a double-click
/// (GTK's defaults: 400 ms, a few pixels).
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_SLOP: i32 = 4;

/// A title bar taller than this above the window, physical pixels, is the window manager's own
/// (`title_strip`).
const FRAMED_TOP: i32 = 4;

thread_local! {
    /// An X11 window manager framed the bare window: the row keeps no window buttons.
    static FRAMED: Cell<bool> = const { Cell::new(false) };
}

/// Whether an X11 window manager has framed the window the app meant to leave bare.
pub fn framed() -> bool {
    FRAMED.get()
}

/// What a point of the window is to the pointer filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    /// The app's: a control in the row, anything below it, or the whole window in full
    /// screen.
    App,
    Drag,
    Edge(ResizeEdge),
    Button(CaptionButton),
}

/// The pointer filter's state between events.
pub struct Pointer {
    /// The resize edge whose pointer shape is up.
    edge: Cell<Option<ResizeEdge>>,
    /// The window button last pushed to `Frame.caption-hover` (-1 for none).
    hover: Cell<i32>,
    /// The pointer is on a window button or an edge: the app's hover was taken away
    /// (`PointerExited`) as it came in.
    away: Cell<bool>,
    /// The window button pressed, until the release.
    down: Cell<Option<CaptionButton>>,
    /// The last press on the row's free space, for a double-click.
    last: Cell<Option<(Instant, (i32, i32))>>,
    /// Where the pointer is, physical pixels in the window.
    at: Cell<(i32, i32)>,
    /// Whether this window is an X11 one (queried once).
    x11: Cell<Option<bool>>,
    /// Reusable title-bar hit-test geometry, avoiding per-move allocations inside the bar.
    bar: RefCell<TitleBar>,
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            edge: Cell::new(None),
            hover: Cell::new(-1),
            away: Cell::new(false),
            down: Cell::new(None),
            last: Cell::new(None),
            at: Cell::new((0, 0)),
            x11: Cell::new(None),
            bar: RefCell::new(TitleBar::default()),
        }
    }
}

impl Pointer {
    /// Whether `event` is one the title bar inspects: skips `Weak::upgrade()` and Slint
    /// global lookups on `RedrawRequested`, `MouseWheel`, `KeyboardInput`, etc.
    pub fn wants(event: &WindowEvent) -> bool {
        matches!(
            event,
            WindowEvent::Focused(_)
                | WindowEvent::Resized(_)
                | WindowEvent::Moved(_)
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::CursorLeft { .. }
                | WindowEvent::MouseInput { .. }
        )
    }

    fn is_x11(&self, window: &slint::Window) -> bool {
        if let Some(known) = self.x11.get() {
            return known;
        }
        let known = x11(window);
        self.x11.set(Some(known));
        known
    }

    fn set_hover(&self, frame: &Frame<'_>, next: i32) {
        if self.hover.replace(next) != next {
            frame.set_caption_hover(next);
        }
    }

    /// Handles `event` if it's the title bar's: `Some` with what winit should do with it,
    /// `None` to pass it on to the rest of the filter and to Slint.
    pub fn event(
        &self,
        ui: &AppWindow,
        window: &slint::Window,
        event: &WindowEvent,
    ) -> Option<EventResult> {
        let frame = ui.global::<Frame>();
        match event {
            WindowEvent::Focused(focused) => {
                frame.set_active(*focused);
                return None;
            }
            WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
                if let Some(max) = window.with_winit_window(|w| w.is_maximized()) {
                    frame.set_maximised(max);
                }
                if frame.get_bare() && self.is_x11(window) {
                    check_frame(ui, window);
                }
                return None;
            }
            _ => {}
        }
        if !frame.get_bare() {
            self.hover.set(-1);
            return None;
        }
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let at = (position.x as i32, position.y as i32);
                self.at.set(at);
                let spot = self.spot(ui, window, at);
                self.shape(window, spot);
                self.set_hover(
                    &frame,
                    match spot {
                        Spot::Button(b) => index(b),
                        _ => -1,
                    },
                );
                let ours = matches!(spot, Spot::Edge(_) | Spot::Button(_));
                if ours && !self.away.replace(true) {
                    // The control under the pointer before it came here loses its hover.
                    window.dispatch_event(SlintEvent::PointerExited);
                }
                if !ours {
                    self.away.set(false);
                }
                ours.then_some(EventResult::PreventDefault)
            }
            WindowEvent::CursorLeft { .. } => {
                self.set_hover(&frame, -1);
                self.shape(window, Spot::App);
                self.away.set(false);
                None
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.press(ui, window, *state, *button)
            }
            _ => None,
        }
    }

    fn press(
        &self,
        ui: &AppWindow,
        window: &slint::Window,
        state: ElementState,
        button: MouseButton,
    ) -> Option<EventResult> {
        let frame = ui.global::<Frame>();
        let at = self.at.get();
        let spot = self.spot(ui, window, at);
        if state == ElementState::Released {
            if button != MouseButton::Left {
                return (spot == Spot::Drag).then_some(EventResult::PreventDefault);
            }
            let pressed = self.down.take()?;
            frame.set_caption_down(-1);
            if spot == Spot::Button(pressed) {
                act(window, pressed);
            }
            return Some(EventResult::PreventDefault);
        }
        match (spot, button) {
            (Spot::Edge(edge), MouseButton::Left) => {
                if let Some(Err(e)) =
                    window.with_winit_window(|w| w.drag_resize_window(direction(edge)))
                {
                    log!("title bar: resize: {e}");
                }
            }
            (Spot::Button(b), MouseButton::Left) => {
                self.down.set(Some(b));
                frame.set_caption_down(index(b));
            }
            (Spot::Drag, MouseButton::Left) => {
                let now = Instant::now();
                let double = self.last.get().is_some_and(|(t, (x, y))| {
                    now.duration_since(t) <= DOUBLE_CLICK
                        && (x - at.0).abs() <= DOUBLE_CLICK_SLOP
                        && (y - at.1).abs() <= DOUBLE_CLICK_SLOP
                });
                if double {
                    self.last.set(None);
                    act(window, CaptionButton::Maximise);
                } else {
                    self.last.set(Some((now, at)));
                    if let Some(Err(e)) = window.with_winit_window(|w| w.drag_window()) {
                        log!("title bar: move: {e}");
                    }
                }
            }
            (Spot::Drag, MouseButton::Right) => window_menu(window, at, self.is_x11(window)),
            _ => return None,
        }
        Some(EventResult::PreventDefault)
    }

    /// The pointer's shape for `spot`: a resize arrow on an edge, the app's elsewhere.
    fn shape(&self, window: &slint::Window, spot: Spot) {
        let edge = match spot {
            Spot::Edge(e) => Some(e),
            _ => None,
        };
        if self.edge.replace(edge) == edge {
            return;
        }
        let icon = edge.map_or(CursorIcon::Default, cursor);
        window.with_winit_window(|w| w.set_cursor(icon));
    }

    /// What the point `at` (physical pixels in the window) is: an edge while the window is
    /// neither maximised nor in full screen, else what the row's hit test says. Points below
    /// the bar return `Spot::App` without reading `caption-hits`.
    fn spot(&self, ui: &AppWindow, window: &slint::Window, at: (i32, i32)) -> Spot {
        if ui.global::<Immersive>().get_active() || window.is_fullscreen() {
            return Spot::App;
        }
        let size = window.size();
        let (w, h) = (size.width as i32, size.height as i32);
        let scale = window.scale_factor();
        let px = |l: f32| (l * scale).round() as i32;
        if !window.is_maximized()
            && let Some(edge) = resize_edge(w, h, at.0, at.1, px(BAND), px(CORNER))
        {
            return Spot::Edge(edge);
        }
        let bar_h = px(ui.global::<Theme>().get_top_bar_h());
        if at.1 < 0 || at.1 >= bar_h {
            return Spot::App;
        }
        let mut bar = self.bar.borrow_mut();
        super::fill_bar(ui, &mut bar);
        match title_hit(&bar, at.0, at.1, 0) {
            TitleHit::Drag | TitleHit::Top => Spot::Drag,
            TitleHit::Button(b) => Spot::Button(b),
            TitleHit::Client => Spot::App,
        }
    }
}

/// A window button's index in `Frame.caption-*`.
fn index(b: CaptionButton) -> i32 {
    match b {
        CaptionButton::Minimise => 0,
        CaptionButton::Maximise => 1,
        CaptionButton::Close => 2,
    }
}

/// What a window button does: minimise, maximise or restore, or close as the desktop's close
/// would (the window's close handler decides: ask, quit or hide to the tray).
pub fn act(window: &slint::Window, button: CaptionButton) {
    match button {
        CaptionButton::Minimise => {
            window.with_winit_window(|w| w.set_minimized(true));
        }
        CaptionButton::Maximise => {
            window.with_winit_window(|w| w.set_maximized(!w.is_maximized()));
        }
        CaptionButton::Close => window.dispatch_event(SlintEvent::CloseRequested),
    }
}

/// The desktop's window menu at `at` (physical pixels in the window).
fn window_menu(window: &slint::Window, at: (i32, i32), is_x11: bool) {
    if is_x11 {
        let Some(h) = crate::shell::handle(window) else {
            return;
        };
        let origin = window
            .with_winit_window(|w| w.inner_position().ok())
            .flatten()
            .map_or((0, 0), |p| (p.x, p.y));
        window::window_menu(h, origin.0 + at.0, origin.1 + at.1);
    } else {
        window.with_winit_window(|w| w.show_window_menu(PhysicalPosition::new(at.0, at.1)));
    }
}

/// Whether the window is an X11 one (XWayland's too).
fn x11(window: &slint::Window) -> bool {
    window.window_handle().window_handle().is_ok_and(|h| {
        matches!(
            h.as_raw(),
            RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)
        )
    })
}

/// On X11, a window manager that put a title bar of its own above the bare window: the row
/// gives the window buttons up. Wayland's compositors leave a window bare when it asks
/// (GNOME has no server-side frames; KDE honours the request), and winit doesn't say if one
/// didn't. WSLg's Weston is one that frames anyway (a 21 px strip over 38 px of shadow).
fn check_frame(ui: &AppWindow, window: &slint::Window) {
    let Some(Some(strip)) = window.with_winit_window(|w| {
        let top = w.inner_position().ok()?.y - w.outer_position().ok()?.y;
        Some(title_strip(
            top,
            w.outer_size().height,
            w.inner_size().height,
        ))
    }) else {
        return;
    };
    if strip > FRAMED_TOP {
        FRAMED.set(true);
        super::show(ui, false);
        log!(
            "title bar: the window manager framed the window ({strip} px title), the desktop's kept"
        );
    }
}

/// How much taller the window manager's frame is above the window than below it: its title
/// bar, without the even margins of a frame or a shadow all round. `top` is the frame's
/// height above the window, `outer` and `inner` the heights with and without the frame.
fn title_strip(top: i32, outer: u32, inner: u32) -> i32 {
    let bottom = outer as i32 - inner as i32 - top;
    top - bottom
}

fn direction(edge: ResizeEdge) -> ResizeDirection {
    match edge {
        ResizeEdge::North => ResizeDirection::North,
        ResizeEdge::South => ResizeDirection::South,
        ResizeEdge::East => ResizeDirection::East,
        ResizeEdge::West => ResizeDirection::West,
        ResizeEdge::NorthEast => ResizeDirection::NorthEast,
        ResizeEdge::NorthWest => ResizeDirection::NorthWest,
        ResizeEdge::SouthEast => ResizeDirection::SouthEast,
        ResizeEdge::SouthWest => ResizeDirection::SouthWest,
    }
}

fn cursor(edge: ResizeEdge) -> CursorIcon {
    match edge {
        ResizeEdge::North => CursorIcon::NResize,
        ResizeEdge::South => CursorIcon::SResize,
        ResizeEdge::East => CursorIcon::EResize,
        ResizeEdge::West => CursorIcon::WResize,
        ResizeEdge::NorthEast => CursorIcon::NeResize,
        ResizeEdge::NorthWest => CursorIcon::NwResize,
        ResizeEdge::SouthEast => CursorIcon::SeResize,
        ResizeEdge::SouthWest => CursorIcon::SwResize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_strip_is_the_frame_above_less_the_frame_below() {
        // WSLg's Weston: 38 px of shadow all round, a 21 px title over it.
        assert_eq!(title_strip(59, 800 + 97, 800), 21);
        // A shadow or a border all round, no title: none.
        assert_eq!(title_strip(38, 800 + 76, 800), 0);
        assert_eq!(title_strip(0, 800, 800), 0);
        // A classic frame: a 24 px title, 4 px borders.
        assert_eq!(title_strip(28, 800 + 32, 800), 24);
    }
}
