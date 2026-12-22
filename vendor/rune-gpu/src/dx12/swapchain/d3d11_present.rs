//! Shows D3D12's pictures through a D3D11 device on the same adapter.
//!
//! Once a D3D12 device has drawn and presented three pictures, a thread of AMD's driver
//! (`amdxc64.dll`) polls without rest until the device is dropped: 0.5 to 1 core for a window in
//! which nothing moves. A device that draws but never presents stays quiet, so D3D12 draws into a
//! shared picture, and a D3D11 device owns the swap chain, copies the picture and presents it.
//!
//! One picture is enough. The two devices take turns with it on the GPU, through one shared fence:
//! D3D12 signals that it has drawn, D3D11 waits, copies and signals, D3D12 waits before it goes on.
//! The picture always holds the last frame, which is never older than what the back buffer of the
//! same turn would hold, so a caller that redraws what changed over the last `buffer_count` frames
//! stays right. Of it only what changed since the last present is copied: unlike with D3D12, DXGI
//! itself brings the rest of a D3D11 back buffer up to date from the dirty rectangles.

#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use rune_win32::Win32::Foundation::{LUID, RECT};

use crate::d3d11_interop::{
    D3d11Device, SharedFence, create_d3d11_device_for_luid, create_shared_fence,
    create_shared_render_target,
};
use crate::dx12::device::Dx12Device;
use crate::dx12::map_texture_format_typeless;
use crate::types;
use crate::win_com::dxgi::IDXGISwapChain3;
use crate::win_com::{
    ComResult, D3D11_BOX, HResult, ID3D11Texture2D, ID3D12CommandQueue, ID3D12Device,
    ID3D12Resource,
};

/// `1` shows every adapter's pictures through D3D11, `0` none, `fail:N` breaks the `N`th present
/// (as a lost D3D11 device would). Unset: AMD hardware only.
const ENV: &str = "RUNE_D3D11_PRESENT";
const AMD: u32 = 0x1002;
/// Losing both devices before this many pictures counts against D3D11: it may be the cause.
const PROVEN: u32 = 60;

/// Set once D3D11 has failed. The process then presents from D3D12 for good.
static GAVE_UP: AtomicBool = AtomicBool::new(false);

/// The D3D11 device that presents. One serves all surfaces of a D3D12 device, on any thread, and
/// goes when that device does.
pub(crate) struct PresentDevice(D3d11Device);

// SAFETY: made with multithread protection, so D3D11 serializes the calls on its one context; the
// other interfaces are free-threaded.
unsafe impl Send for PresentDevice {}
// SAFETY: as above.
unsafe impl Sync for PresentDevice {}

/// Where a D3D12 device keeps it, or why there is none.
pub(crate) type PresentDeviceSlot = Arc<OnceLock<Result<Arc<PresentDevice>, String>>>;

fn present_device(slot: &PresentDeviceSlot, adapter: LUID) -> Result<Arc<PresentDevice>, String> {
    let make = || create_d3d11_device_for_luid(adapter, false, true);
    slot.get_or_init(|| make().map(PresentDevice).map(Arc::new)).clone()
}

/// Makes the D3D11 device for a new D3D12 device on a thread of its own. It takes some 30 ms, and
/// the window's thread would otherwise spend them in its first `configure`.
pub(crate) fn prepare(device: &Dx12Device) {
    if wanted(device) {
        let (slot, adapter) = (Arc::clone(&device.d3d11), device.adapter_luid);
        let make = move || drop(present_device(&slot, adapter));
        std::thread::Builder::new().name("d3d11-present".into()).spawn(make).ok();
    }
}

fn wanted(device: &Dx12Device) -> bool {
    !GAVE_UP.load(Ordering::Acquire)
        && match rune_core::env::var(ENV).as_deref() {
            Some("0") => false,
            Some(_) => true,
            None => device.vendor_id == AMD && !device.is_software,
        }
}

/// The D3D11 half of a surface.
pub(super) struct D3d11Present {
    picture: Option<ID3D11Texture2D>,
    drawn: ID3D12Resource,
    fence: SharedFence,
    turn: u64,
    /// The last present did not show its picture, so the next copies all of it.
    copy_all: bool,
    shown: u32,
    fail_at: Option<u32>,
    broken: bool,
    device: Arc<PresentDevice>,
}

impl D3d11Present {
    /// The presenter for a swap chain of this size, or `None` when D3D12 is to present by itself.
    pub(super) fn for_surface(
        device: &Dx12Device,
        config: &types::SurfaceConfiguration,
    ) -> Option<Self> {
        if !wanted(device) {
            return None;
        }
        match Self::new(device, config) {
            Ok(present) => Some(present),
            Err(why) => {
                give_up(&device.raw, &why);
                None
            }
        }
    }

    fn new(
        device: &Dx12Device,
        config: &types::SurfaceConfiguration,
    ) -> Result<Self, String> {
        let present_device = present_device(&device.d3d11, device.adapter_luid)?;
        let d3d11 = &present_device.0;
        let fence = create_shared_fence(&device.raw, &d3d11.device5)?;
        // Typeless, so that sRGB and plain views both work, as they do on a back buffer.
        let picture = create_shared_render_target(
            &device.raw,
            &d3d11.device1,
            (config.width, config.height),
            map_texture_format_typeless(config.format),
        )?;
        let env = rune_core::env::var(ENV);
        let fail_at = env.as_deref().and_then(|v| v.strip_prefix("fail:")).and_then(|n| n.parse().ok());
        Ok(Self {
            picture: Some(picture.d3d11),
            drawn: picture.d3d12,
            fence,
            turn: 0,
            copy_all: true,
            shown: 0,
            fail_at,
            broken: false,
            device: present_device,
        })
    }

    pub(super) fn device(&self) -> &D3d11Device {
        &self.device.0
    }

    /// What D3D12 draws into, in place of the back buffers.
    pub(super) fn picture(&self) -> &ID3D12Resource {
        &self.drawn
    }

    pub(super) fn is_broken(&self) -> bool {
        self.broken
    }

    /// Brings the current back buffer up to date, once D3D12 has drawn. `dirty` is what changed
    /// since the last present, or empty for everything.
    pub(super) fn copy(
        &mut self,
        queue: &ID3D12CommandQueue,
        swapchain: &IDXGISwapChain3,
        dirty: &[RECT],
    ) -> ComResult<()> {
        if self.fail_at == Some(self.shown + 1) {
            return Err(HResult(0x887A_0005_u32 as i32)); // DXGI_ERROR_DEVICE_REMOVED
        }
        let picture = self.picture.as_ref().ok_or(HResult::E_POINTER)?;
        let context = &self.device.0.context;
        self.turn += 2;
        let (drawn, copied) = (self.turn - 1, self.turn);
        // SAFETY: the queue, swap chain, fence and textures are live, and the caller holds this
        // surface's present lock, so no resize runs while the back buffer is referenced.
        unsafe {
            queue.Signal(&self.fence.d3d12, drawn)?;
            context.Wait(&self.fence.d3d11, drawn)?;
            let back: ID3D11Texture2D = swapchain.GetBuffer(0)?;
            if dirty.is_empty() || self.copy_all {
                context.CopySubresourceRegion(&back, 0, 0, 0, 0, picture, 0, None);
            } else {
                for r in dirty {
                    let (left, top) = (r.left as u32, r.top as u32);
                    let (right, bottom) = (r.right as u32, r.bottom as u32);
                    let from = D3D11_BOX { left, top, front: 0, right, bottom, back: 1 };
                    context.CopySubresourceRegion(&back, 0, left, top, 0, picture, 0, Some(&from));
                }
            }
            context.Signal(&self.fence.d3d11, copied)
        }
    }

    /// After a present that worked: D3D12 waits for the copy before it touches the picture again.
    pub(super) fn presented(&mut self, queue: &ID3D12CommandQueue, hr: HResult) -> ComResult<()> {
        self.shown = self.shown.saturating_add(1);
        // SAFETY: the context, queue and fence are live.
        unsafe {
            // A present that showed nothing (a covered window) may not have sent the copy off.
            self.copy_all = hr.0 != 0;
            if self.copy_all {
                self.device.0.context.Flush();
            }
            queue.Wait(&self.fence.d3d12, self.turn)
        }
    }

    /// After a present that failed. `true` when D3D12 is well and can present in its place.
    pub(super) fn failed(&mut self, d3d12: &ID3D12Device, hr: HResult) -> bool {
        self.broken = true;
        // SAFETY: the fence is live. Whatever D3D12 still waits for will not come from D3D11.
        unsafe { self.fence.d3d12.Signal(self.turn) }.ok();
        let healthy = give_up(d3d12, &format!("{hr:?}"));
        if !healthy && self.shown < PROVEN {
            GAVE_UP.store(true, Ordering::Release);
        }
        healthy
    }
}

impl Drop for D3d11Present {
    fn drop(&mut self) {
        self.picture = None;
        // SAFETY: the context is live. D3D11 frees the picture, and the back buffers of a swap
        // chain dropped before this, only when its commands are sent.
        unsafe { self.device.0.context.Flush() };
    }
}

/// Presents from D3D12 from now on, unless it is D3D12 itself that is lost. Returns whether it is
/// well.
pub(super) fn give_up(d3d12: &ID3D12Device, why: &str) -> bool {
    // SAFETY: a status query on a live device.
    let healthy = unsafe { d3d12.GetDeviceRemovedReason() }.is_ok();
    if healthy && !GAVE_UP.swap(true, Ordering::AcqRel) {
        eprintln!("rune-gpu: presenting through D3D11 failed, D3D12 presents instead: {why}");
    }
    healthy
}
