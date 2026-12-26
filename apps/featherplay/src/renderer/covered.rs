//! While other windows cover the window whole, Rune draws at most one picture of it a second,
//! and leaves live values out of that. What was built since the last one is then drawn where it
//! is laid out: Up next as large as the window. Windows doesn't say when a window is free again,
//! so that picture stays until something draws the next one.

use rune::NodeId;
use rune_host::runtime::{RuntimeCore, motion::live_latch::LiveWake};
#[cfg(not(feature = "probe"))]
use rune_host::window::{Windows, win32::covered_draw::CoveredDraw};

/// Gives everything its place, and says what has a live one. It asks for no picture.
pub(crate) fn place(rt: &mut RuntimeCore) -> Vec<NodeId> {
    if !rt.live_visible() {
        let hidden = std::mem::replace(&mut rt.frame.live.state, LiveWake::Pending);
        rt.latch_live(true);
        rt.frame.live.state = hidden;
    }
    let lists = rt.node_lists();
    lists.live.iter().map(|&i| rt.tree.nodes[i].id).collect()
}

/// What has a live place in the main window, if `id` is that and now draws while covered.
#[cfg(not(feature = "probe"))]
pub(super) fn before(
    windows: &mut Windows,
    id: rune_window::window::WindowId,
) -> Option<Vec<NodeId>> {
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
