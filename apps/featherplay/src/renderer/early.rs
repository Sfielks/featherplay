//! Draw once while Windows still owns the old bounds. Only synchronous paints
//! of the proposed size get here. Buffered events, covered windows and renderer
//! transitions keep the ordinary Resized path.

use featherplay_platform::window;
use rune_host::{
    platform::win32::dib::PresentOutcome,
    window::{
        Windows, chrome,
        win32::{cpu_frame, handover::SurfaceMode},
    },
};
use rune_window::{dpi::PhysicalSize, raw_window_handle::HasWindowHandle, window::WindowId};

mod frame;

pub(super) struct Pending {
    id: WindowId,
    size: PhysicalSize<u32>,
}

pub(super) fn prepare(pending: &mut Option<Pending>, windows: &mut Windows, id: WindowId) -> bool {
    let Some((handle, width, height)) = window::proposed_size() else {
        return false;
    };
    let Some(host) = super::switch::primary(windows) else {
        return false;
    };
    let Some(w) = &host.win else { return false };
    if w.window.id() != id
        || w.window
            .window_handle()
            .ok()
            .and_then(|h| window::Handle::from_raw(h.as_raw()))
            != Some(handle)
        || !host.life.uncovered()
        || !host.app.rt().live_visible()
        || host.in_draw
        || host.is_minimized_now()
        || host.minimized_gpu.released_mode().is_some()
        // A lost card is taken from every window at once, in `loss`.
        || host.gpu.as_ref().is_some_and(|(gpu, _)| gpu.is_lost())
        || !w.native.mode.cpu_draws() && !w.surface_ok
        || !matches!(
            w.native.mode,
            SurfaceMode::Cpu { .. } | SurfaceMode::Gpu | SurfaceMode::Handed { .. }
        )
    {
        return false;
    }
    let size = PhysicalSize::new(width, height);
    host.in_turn(|host| {
        let Some(w) = host.win.as_mut() else {
            return false;
        };
        let gpu = host.gpu.as_ref().map(|(gpu, _)| &**gpu);
        let limit = rune_host::window::surface::max_surface_dim(gpu);
        if width > limit || height > limit || !w.resize_surface(gpu, size, &mut host.meter) {
            return false;
        }
        let scale = w.window.scale_factor() as f32;
        let rt = host.app.rt_mut();
        chrome::sync_chrome_core(rt, w, host.chrome, host.titlebar);
        rt.set_viewport((width as f32 / scale, height as f32 / scale), scale);
        // Once configured, the ordinary resize check sees no change. Keep
        // one copy or retry owed until WM_SIZE confirms the actual bounds.
        *pending = Some(Pending { id, size });
        if w.native.mode.cpu_draws() {
            host.draw(true);
        } else if frame::draw(host) {
            *pending = None;
        }
        true
    })
}

/// GDI clips to the old client. Copy the completed bitmap again without
/// rerendering it. On a missed frame ask the ordinary resize path to draw.
pub(super) fn finish(
    pending: &mut Option<Pending>,
    windows: &mut Windows,
    id: WindowId,
    size: PhysicalSize<u32>,
) -> bool {
    let Some(proposal) = pending.take_if(|p| p.id == id) else {
        return false;
    };
    if proposal.size != size || size.width == 0 || size.height == 0 {
        return false;
    }
    let Some(host) = super::switch::primary(windows) else {
        return false;
    };
    let Some(w) = host.win.as_mut() else {
        return false;
    };
    if w.window.id() != id
        || !host.life.uncovered()
        || rune_host::platform::win32::in_size_move(&w.window)
    {
        return false;
    }
    if let SurfaceMode::Cpu { cpu, .. } = &mut w.native.mode
        && matches!(cpu.shown, cpu_frame::Shown::Copied(s) if s == (size.width, size.height))
    {
        return cpu_frame::copy_last(cpu, &w.window, true) != PresentOutcome::Blitted;
    }
    true
}
