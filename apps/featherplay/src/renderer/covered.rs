//! While other windows cover the window whole, Rune draws at most one picture of it a second,
//! and leaves live values out of that. What was built since the last one is then drawn where it
//! is laid out: Up next as large as the window. Windows doesn't say when a window is free again,
//! so that picture stays until something draws the next one.

use rune::NodeId;
use rune_host::runtime::{RuntimeCore, motion::live_latch::LiveWake};
#[cfg(not(feature = "probe"))]
use rune_host::window::{Windows, state::Cover, win32::covered_draw::CoveredDraw};
#[cfg(not(feature = "probe"))]
use rune_window::{dpi::PhysicalSize, event_loop::ActiveEventLoop, window::WindowId};

/// Sample live values once without showing the window or waking its motion.
/// Restore the hidden state after the sample.
pub(crate) fn sample(rt: &mut RuntimeCore) -> Option<LiveWake> {
    (!rt.live_visible()).then(|| std::mem::replace(&mut rt.frame.live.state, LiveWake::Pending))
}

/// Gives everything its place, and says what has a live one. It asks for no picture.
pub(crate) fn place(rt: &mut RuntimeCore) -> Vec<NodeId> {
    if let Some(hidden) = sample(rt) {
        rt.latch_live(true);
        rt.frame.live.state = hidden;
    }
    let lists = rt.node_lists();
    lists.live.iter().map(|&i| rt.tree.nodes[i].id).collect()
}

/// What has a live place in the main window, if `id` is that and now draws while covered.
#[cfg(not(feature = "probe"))]
pub(super) fn before(windows: &mut Windows, id: WindowId) -> Option<Vec<NodeId>> {
    let host = super::switch::primary(windows)?;
    let w = host.win.as_ref()?;
    let draws = w.window.id() == id && host.life.covered() && w.covered_draw.drawing();
    draws.then(|| place(host.app.rt_mut()))
}

/// Something new was in that picture, so it is drawn once more.
#[cfg(not(feature = "probe"))]
pub(super) fn after(windows: &mut Windows, had: &[NodeId]) {
    let Some(host) = super::switch::primary(windows) else {
        return;
    };
    if host.life.covered()
        && place(host.app.rt_mut()) != had
        && let Some(w) = &mut host.win
    {
        w.covered_draw = CoveredDraw::Drawing;
        w.request_redraw();
    }
}

/// Check before Rune changes the surface. Coming back from minimised needs a
/// picture even at the same size. Rune already draws during an edge drag.
#[cfg(not(feature = "probe"))]
pub(super) fn jumps(windows: &mut Windows, id: WindowId, size: PhysicalSize<u32>) -> bool {
    let Some(host) = super::switch::primary(windows) else {
        return false;
    };
    let Some(w) = &host.win else { return false };
    w.window.id() == id
        && host.life.shown()
        && size.width > 0
        && size.height > 0
        && !rune_host::platform::win32::in_size_move(&w.window)
        && ((w.config.width, w.config.height) != (size.width, size.height)
            || !host.app.rt().live_visible())
}

/// Rune stages the new surface until WM_PAINT. Windows can already show the old one in
/// the new bounds by then. Draw inside the size event, as Rune does for an edge drag.
#[cfg(not(feature = "probe"))]
pub(super) fn resize(windows: &mut Windows, events: &ActiveEventLoop) {
    let Some(host) = super::switch::primary(windows) else {
        return;
    };
    if !host.life.shown() || host.is_minimized_now() || host.minimized_gpu.released_mode().is_some()
    {
        return;
    }
    host.in_turn(|host| {
        host.look();
        // A window covered at its old size can be uncovered at the new one before the
        // next look. Its one owed picture needs the new view's live positions, too.
        let hidden = if host.life.covered_by(Cover::Windows)
            && let Some(w) = &mut host.win
        {
            w.covered_draw = CoveredDraw::Drawing;
            sample(host.app.rt_mut())
        } else {
            None
        };
        host.draw(true);
        if let Some(hidden) = hidden
            && host.life.covered()
        {
            host.app.rt_mut().frame.live.state = hidden;
        }
        host.shell(events);
    });
}
