//! Shows D3D12's pictures through a D3D11 device on the same adapter.
//!
//! Once a D3D12 device has drawn and presented three pictures, a thread of AMD's driver
//! (`amdxc64.dll`) polls without rest until the device is dropped: 0.5 to 1 core for a window in
//! which nothing moves. A device that draws but never presents stays quiet, so D3D12 draws into a
//! shared picture, and a D3D11 device owns the swap chain, copies the picture and presents it.
//!
//! One picture is enough. The two devices take turns with it on the GPU, through two shared fences:
//! D3D12 signals that it has drawn, D3D11 waits, copies and signals, D3D12 waits before it goes on.
//! The picture always holds the last frame, which is never older than what the back buffer of the
//! same turn would hold, so a caller that redraws what changed over the last `buffer_count` frames
//! stays right. Of it only what changed since the last present is copied: unlike with D3D12, DXGI
//! itself brings the rest of a D3D11 back buffer up to date from the dirty rectangles.
//!
//! When D3D11 fails, whatever D3D12 waits for is signalled, and the D3D12 device is reported lost
//! though it is well. That is the one failure every owner already answers in full and from any
//! state: it is woken, makes a new device and new surfaces, and draws everything again. The process
//! presents from D3D12 from then on.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use rune_win32::Win32::Foundation::{HANDLE, RECT};
use rune_win32::Win32::System::Threading::{INFINITE, SetEvent, WaitForSingleObject};

use crate::d3d11_interop::{
    D3d11Device, SharedFence, create_d3d11_device_for_luid, create_shared_fence,
    create_shared_render_target,
};
use crate::dx12::device::Dx12Device;
use crate::dx12::exports::surface::mark_sync_device_lost;
use crate::dx12::map_texture_format_typeless;
use crate::dx12::sync::{Dx12SyncState, WinEvent};
use crate::types;
use crate::win_com::dxgi::IDXGISwapChain3;
use crate::win_com::{
    ComResult, D3D11_BOX, DxWrapper, HResult, ID3D11Device5, ID3D11Multithread, ID3D11Texture2D,
    ID3D12CommandQueue, ID3D12Device, ID3D12Resource,
};

/// `1` shows every adapter's pictures through D3D11, `0` none. To test failures, `fail:N` breaks a
/// surface's `N`th present, and `lose:N` loses the D3D11 device right after it, before the copy.
/// Unset: AMD hardware only.
const ENV: &str = "RUNE_D3D11_PRESENT";
const AMD: u32 = 0x1002;
/// `DXGI_ERROR_DEVICE_REMOVED`.
pub(super) const DEVICE_REMOVED: HResult = HResult(0x887A_0005_u32 as i32);
/// Losing both devices before this many pictures counts against D3D11: it may be the cause.
const PROVEN: u64 = 60;
/// More than any turn. Not `u64::MAX`, which a fence shows when its device is lost.
const ALL_TURNS: u64 = u64::MAX - 1;

/// Set once D3D11 has failed. The process then presents from D3D12 for good.
static GAVE_UP: AtomicBool = AtomicBool::new(false);

pub(super) fn gave_up() -> bool {
    GAVE_UP.load(Ordering::Acquire)
}

/// The D3D11 device that presents. One serves all surfaces of a D3D12 device, on any thread, and
/// goes when that device does.
pub(crate) struct PresentDevice {
    d3d11: D3d11Device,
    /// Signalled by D3D12's queue only.
    drawn: SharedFence,
    /// Signalled by D3D11, and for all turns at once when nothing more will come from it.
    copied: SharedFence,
    /// The last turn. Held while a turn is queued, so that both fences only ever rise.
    turn: Mutex<u64>,
    removal: Arc<Removal>,
    cookie: u32,
}

// SAFETY: made with multithread protection, so D3D11 serializes the calls on its one context; the
// other interfaces are free-threaded.
unsafe impl Send for PresentDevice {}
// SAFETY: as above.
unsafe impl Sync for PresentDevice {}

/// Set by the system when the D3D11 device is lost, and by us to end the thread that waits for it.
struct Removal {
    event: WinEvent,
    closing: AtomicBool,
}

/// Where a D3D12 device keeps it, or why there is none.
pub(crate) type PresentDeviceSlot = Arc<OnceLock<Result<Arc<PresentDevice>, String>>>;

fn present_device(device: &Dx12Device) -> Result<Arc<PresentDevice>, String> {
    device.d3d11.get_or_init(|| PresentDevice::new(device)).clone()
}

/// Makes the D3D11 device for a new D3D12 device on a thread of its own. It takes some 30 ms, and
/// the window's thread would otherwise spend them in its first `configure`.
pub(crate) fn prepare(device: &Dx12Device) {
    if wanted(device) {
        let device = device.clone();
        let make = move || drop(present_device(&device));
        std::thread::Builder::new().name("d3d11-present".into()).spawn(make).ok();
    }
}

impl PresentDevice {
    fn new(device: &Dx12Device) -> Result<Arc<Self>, String> {
        let d3d11 = create_d3d11_device_for_luid(device.adapter_luid, false, true)?;
        let protection = d3d11.device.cast::<ID3D11Multithread>();
        // SAFETY: a live device. The call returns what was set before it.
        if !protection.is_ok_and(|p| unsafe { p.SetMultithreadProtected(true) }) {
            return Err("D3D11 has no multithread protection".into());
        }
        let drawn = create_shared_fence(&device.raw, &d3d11.device5)?;
        let copied = create_shared_fence(&device.raw, &d3d11.device5)?;
        let event = WinEvent::new().map_err(|e| e.to_string())?;
        // SAFETY: a live device, and an event that outlives the registration (`Drop`).
        let cookie = unsafe { register_removed_event(&d3d11.device5, event.raw()) }
            .map_err(|e| format!("D3D11 removal event: {e:?}"))?;
        let removal = Arc::new(Removal { event, closing: AtomicBool::new(false) });
        let present = Arc::new(Self {
            d3d11, drawn, copied, turn: Mutex::new(0), removal: Arc::clone(&removal), cookie,
        });
        let (weak, sync) = (Arc::downgrade(&present), Arc::downgrade(&device.sync));
        std::thread::Builder::new()
            .name("d3d11-removed".into())
            .stack_size(128 * 1024)
            .spawn(move || watch(&removal, &weak, &sync))
            .map_err(|e| format!("D3D11 removal thread: {e}"))?;
        Ok(present)
    }

    /// Lets D3D12 go on, for nothing more will come from D3D11.
    fn release(&self) {
        // SAFETY: the fence is live.
        unsafe { self.copied.d3d12.Signal(ALL_TURNS) }.ok();
    }

    /// D3D11 has failed. The caller reports the D3D12 device lost.
    fn failed(&self, d3d12: &ID3D12Device, why: &str) {
        self.release();
        // A driver reset takes both devices, perhaps not in the same instant, and is no reason to
        // leave D3D11.
        for _ in 0..20 {
            // SAFETY: a status query on a live device.
            if unsafe { d3d12.GetDeviceRemovedReason() }.is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !give_up(d3d12, why) && *self.turn.lock().unwrap_or_else(|e| e.into_inner()) < PROVEN {
            GAVE_UP.store(true, Ordering::Release);
        }
    }
}

impl Drop for PresentDevice {
    fn drop(&mut self) {
        self.removal.closing.store(true, Ordering::Release);
        // SAFETY: the device is live and the cookie its own; the thread holds the event.
        unsafe {
            unregister_removed_event(&self.d3d11.device5, self.cookie);
            SetEvent(self.removal.event.raw());
        }
        self.release();
    }
}

/// Waits for the D3D11 device to be lost. In a window at rest nothing else would notice, and D3D12
/// would wait for ever for the copy it was promised.
fn watch(removal: &Removal, present: &Weak<PresentDevice>, sync: &Weak<Dx12SyncState>) {
    // SAFETY: the event is live.
    unsafe { WaitForSingleObject(removal.event.raw(), INFINITE) };
    if removal.closing.load(Ordering::Acquire) {
        return;
    }
    if let (Some(present), Some(sync)) = (present.upgrade(), sync.upgrade()) {
        present.failed(&sync.device, "its device was lost");
        sync.retire();
        mark_sync_device_lost(&sync, "the D3D11 device that presents was lost".into());
    }
}

/// `ID3D11Device4::RegisterDeviceRemovedEvent`, which Rune's bindings leave out.
unsafe fn register_removed_event(device: &ID3D11Device5, event: HANDLE) -> ComResult<u32> {
    type Register = unsafe extern "system" fn(*mut c_void, HANDLE, *mut u32) -> HResult;
    let mut cookie = 0;
    // SAFETY: the method is the 66th of the interface.
    unsafe {
        let methods = *device.as_raw().cast::<*const Register>();
        (*methods.add(65))(device.as_raw(), event, &mut cookie).ok()?;
    }
    Ok(cookie)
}

/// `ID3D11Device4::UnregisterDeviceRemoved`.
unsafe fn unregister_removed_event(device: &ID3D11Device5, cookie: u32) {
    type Unregister = unsafe extern "system" fn(*mut c_void, u32);
    // SAFETY: the method is the 67th of the interface.
    unsafe {
        let methods = *device.as_raw().cast::<*const Unregister>();
        (*methods.add(66))(device.as_raw(), cookie);
    }
}

fn wanted(device: &Dx12Device) -> bool {
    !gave_up()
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
    turn: u64,
    /// The last present did not show its picture, so the next copies all of it.
    copy_all: bool,
    shown: u32,
    fail_at: Option<u32>,
    lose_at: Option<u32>,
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
        let present_device = present_device(device)?;
        // Typeless, so that sRGB and plain views both work, as they do on a back buffer.
        let picture = create_shared_render_target(
            &device.raw,
            &present_device.d3d11.device1,
            (config.width, config.height),
            map_texture_format_typeless(config.format),
        )?;
        let env = rune_core::env::var(ENV);
        let at = |what: &str| env.as_deref()?.strip_prefix(what)?.parse().ok();
        Ok(Self {
            picture: Some(picture.d3d11),
            drawn: picture.d3d12,
            turn: 0,
            copy_all: true,
            shown: 0,
            fail_at: at("fail:"),
            lose_at: at("lose:"),
            device: present_device,
        })
    }

    pub(super) fn device(&self) -> &D3d11Device {
        &self.device.d3d11
    }

    /// What D3D12 draws into, in place of the back buffers.
    pub(super) fn picture(&self) -> &ID3D12Resource {
        &self.drawn
    }

    /// Whether the whole picture is to be copied, and so reported as changed.
    pub(super) fn copies_all(&self) -> bool {
        self.copy_all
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
            return Err(DEVICE_REMOVED);
        }
        let picture = self.picture.as_ref().ok_or(HResult::E_POINTER)?;
        let PresentDevice { d3d11, drawn, copied, turn, .. } = &*self.device;
        let context = &d3d11.context;
        let mut turn = turn.lock().unwrap_or_else(|e| e.into_inner());
        *turn += 1;
        self.turn = *turn;
        // SAFETY: the queue, swap chain, fences and textures are live, and the caller holds this
        // surface's present lock, so no resize runs while the back buffer is referenced.
        unsafe {
            queue.Signal(&drawn.d3d12, self.turn)?;
            if self.lose_at == Some(self.shown + 1) {
                return Ok(());
            }
            context.Wait(&drawn.d3d11, self.turn)?;
            let back: ID3D11Texture2D = swapchain.GetBuffer(0)?;
            if dirty.is_empty() {
                context.CopySubresourceRegion(&back, 0, 0, 0, 0, picture, 0, None);
            } else {
                for r in dirty {
                    let (left, top) = (r.left as u32, r.top as u32);
                    let (right, bottom) = (r.right as u32, r.bottom as u32);
                    let from = D3D11_BOX { left, top, front: 0, right, bottom, back: 1 };
                    context.CopySubresourceRegion(&back, 0, left, top, 0, picture, 0, Some(&from));
                }
            }
            context.Signal(&copied.d3d11, self.turn)
        }
    }

    /// After a present that worked: D3D12 waits for the copy before it touches the picture again.
    pub(super) fn presented(&mut self, queue: &ID3D12CommandQueue, hr: HResult) -> ComResult<()> {
        self.shown = self.shown.saturating_add(1);
        // SAFETY: the context, queue, fence and event are live.
        unsafe {
            // A present that showed nothing (a covered window) may not have sent the copy off.
            self.copy_all = hr.0 != 0;
            if self.copy_all {
                self.device.d3d11.context.Flush();
            }
            queue.Wait(&self.device.copied.d3d12, self.turn)?;
            if self.lose_at == Some(self.shown) {
                SetEvent(self.device.removal.event.raw());
            }
        }
        Ok(())
    }

    /// After a present that failed. The caller reports the D3D12 device lost.
    pub(super) fn failed(&self, d3d12: &ID3D12Device, hr: HResult) {
        self.device.failed(d3d12, &format!("{hr:?}"));
    }
}

impl Drop for D3d11Present {
    fn drop(&mut self) {
        self.picture = None;
        // SAFETY: the context is live. D3D11 frees the picture, and the back buffers of a swap
        // chain dropped before this, only when its commands are sent.
        unsafe { self.device.d3d11.context.Flush() };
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
