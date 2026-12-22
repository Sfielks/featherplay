//! Pictures shown through D3D11 are those D3D12 would show, also over a resize and when D3D11
//! fails. Needs a graphics card: `cargo test -p rune-gpu --test d3d11_present`.

#![cfg(target_os = "windows")]
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::num::NonZeroIsize;
use std::ptr;

use raw_window_handle::{RawWindowHandle, Win32WindowHandle};
use rune_gpu::dx12::exports::{
    CurrentSurfaceTexture, Device, Instance, Queue, Surface, Texture,
};
use rune_gpu::types::{
    BufferDescriptor, BufferUsages, CommandEncoderDescriptor, CompositeAlphaMode, DeviceDescriptor, Extent3d,
    InstanceDescriptor, MapMode, Origin3d, PollType, RequestAdapterOptions, SurfaceTargetUnsafe,
    TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
    TextureDescriptor, TextureDimension, TextureUsages,
};
use rune_gpu::win_com::{
    D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING, DxWrapper, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use rune_win32::Win32::Foundation::{HWND, RECT};

const PICTURES: usize = 60;
/// A window, the same resized, and a see-through one. Widths whose rows are whole multiples of the
/// 256 bytes a D3D12 copy needs.
const SURFACES: [(u32, u32, CompositeAlphaMode); 3] = [
    (320, 200, CompositeAlphaMode::Opaque),
    (448, 260, CompositeAlphaMode::Opaque),
    (448, 260, CompositeAlphaMode::PreMultiplied),
];

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: HWND,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *const c_void,
    ) -> HWND;
    fn DestroyWindow(hwnd: HWND) -> i32;
}

/// A window that is never shown.
struct Window(HWND);

impl Window {
    fn new() -> Self {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let (popup, none) = (0x8000_0000, ptr::null_mut());
        // SAFETY: a built-in class, no parent, and no WS_VISIBLE.
        let hwnd = unsafe {
            CreateWindowExW(
                0, class.as_ptr(), ptr::null(), popup, 0, 0, 320, 200, none, none, none, ptr::null(),
            )
        };
        assert!(!hwnd.is_null());
        Self(hwnd)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: made by `new` on this thread.
        unsafe { DestroyWindow(self.0) };
    }
}

fn whole(texture: &Texture) -> TexelCopyTextureInfo<&Texture> {
    TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: Origin3d::ZERO,
        aspect: TextureAspect::All,
    }
}

/// `ID3D11Device::GetImmediateContext`, which Rune's bindings leave out.
unsafe fn immediate_context(device: &ID3D11Device) -> ID3D11DeviceContext {
    type Get = unsafe extern "system" fn(*mut c_void, *mut *mut c_void);
    let mut context = ptr::null_mut();
    // SAFETY: the method is the 41st of the interface and hands out an owned reference.
    unsafe {
        let methods = *device.as_raw().cast::<*const Get>();
        (*methods.add(40))(device.as_raw(), &mut context);
        ID3D11DeviceContext::from_raw(context)
    }
}

/// The picture D3D11 last put in the swap chain; `None` when D3D12 presents.
fn shown_by_d3d11(surface: &Surface<'_>) -> Option<Vec<u8>> {
    let swapchain = surface.swap_chain().expect("a swap chain");
    let last = surface.buffer_count().expect("configured") - 1;
    // SAFETY: a live swap chain; the copy is mapped only once the context has made it.
    unsafe {
        let shown: ID3D11Texture2D = swapchain.GetBuffer(last).ok()?;
        let device = shown.GetDevice().unwrap();
        let context = immediate_context(&device);
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        shown.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        (desc.BindFlags, desc.MiscFlags) = (0, 0);
        let mut copy = None;
        device.CreateTexture2D(&desc, None, Some(&mut copy)).unwrap();
        let copy = copy.unwrap();
        context.CopySubresourceRegion(&copy, 0, 0, 0, 0, &shown, 0, None);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
        let mut pixels = Vec::new();
        for y in 0..desc.Height {
            let row = mapped.pData.cast::<u8>().add((y * mapped.RowPitch) as usize);
            pixels.extend_from_slice(std::slice::from_raw_parts(row, desc.Width as usize * 4));
        }
        context.Unmap(&copy, 0);
        Some(pixels)
    }
}

/// Draws the pictures as Rune's host does: into a kept texture, of which the parts that changed
/// over the last back buffers are copied to the surface. Returns what was shown each time, and how
/// many pictures D3D11 showed.
fn run(device: &Device, queue: &Queue, instance: &Instance, way: &str) -> (Vec<Vec<u8>>, usize) {
    // SAFETY: this file has one test, and no other thread reads the environment.
    unsafe { std::env::set_var("RUNE_D3D11_PRESENT", way) };
    let window = Window::new();
    let handle = Win32WindowHandle::new(NonZeroIsize::new(window.0 as isize).unwrap());
    // SAFETY: the surface is declared after the window, so it drops first.
    let surface = unsafe {
        instance.create_surface_unsafe(SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: None,
            raw_window_handle: RawWindowHandle::Win32(handle),
        })
    }
    .unwrap();
    let adapter = pollster(instance.request_adapter(&RequestAdapterOptions::default())).unwrap();
    let mut noise = 0x9E37_79B9_u32;
    let mut random = move |below: u32| {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        noise % below
    };
    let (mut shown, mut by_d3d11) = (Vec::new(), 0);
    for (w, h, alpha_mode) in SURFACES {
        let mut config = surface.get_default_config(&adapter, w, h).unwrap();
        config.alpha_mode = alpha_mode;
        config.usage |= TextureUsages::COPY_SRC | TextureUsages::COPY_DST;
        surface.configure(device, &config);
        let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let kept = device.create_texture(&TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: config.format,
            usage: TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layout = TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * 4),
            rows_per_image: Some(h),
        };
        let readback = device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(w * h * 4),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut damage: Vec<[u32; 4]> = Vec::new();
        for picture in 0..PICTURES / SURFACES.len() {
            let (rw, rh) = (1 + random(w / 2), 1 + random(h / 2));
            let all = picture % 9 == 0;
            let rect = if all {
                [0, 0, w, h]
            } else {
                [random(w - rw), random(h - rh), rw, rh]
            };
            damage.push(rect);
            let [x, y, rw, rh] = rect;
            let pixels: Vec<u8> = (0..rw * rh * 4).map(|_| random(256) as u8).collect();
            let mut to = whole(&kept);
            to.origin = Origin3d { x, y, z: 0 };
            let rows = TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(rw * 4),
                rows_per_image: Some(rh),
            };
            let part = Extent3d { width: rw, height: rh, depth_or_array_layers: 1 };
            queue.write_texture(to, &pixels, rows, part);

            loop {
                let frame = match surface.get_current_texture() {
                    CurrentSurfaceTexture::Success(f) | CurrentSurfaceTexture::Suboptimal(f) => f,
                    CurrentSurfaceTexture::Outdated => {
                        // New back buffers, which lack everything.
                        surface.configure(device, &config);
                        damage.clear();
                        continue;
                    }
                    other => panic!("no picture to draw into: {other:?}"),
                };
                let buffers = surface.buffer_count().unwrap() as usize;
                if damage.len() > buffers {
                    // What the back buffer lacks, which was drawn `buffers` pictures ago.
                    let lacks = &damage[damage.len() - buffers..];
                    assert!(frame.texture.set_next_copy_subrects(lacks));
                }
                let mut enc = device.create_command_encoder(&CommandEncoderDescriptor::default());
                enc.copy_texture_to_texture(whole(&kept), whole(&frame.texture), size);
                enc.copy_texture_to_buffer(
                    whole(&frame.texture),
                    TexelCopyBufferInfo { buffer: &readback, layout },
                    size,
                );
                queue.submit([enc.finish()]);
                if damage.len() > 1 && !all {
                    let (left, top) = (x as i32, y as i32);
                    let (right, bottom) = (left + rw as i32, top + rh as i32);
                    surface.set_present_rects(&[RECT { left, top, right, bottom }]);
                }
                frame.present();
                if !surface.take_present_uncommitted() {
                    break;
                }
            }
            shown.push(match shown_by_d3d11(&surface) {
                Some(pixels) => {
                    by_d3d11 += 1;
                    pixels
                }
                None => {
                    readback.slice(..).map_async(MapMode::Read, |r| r.unwrap());
                    device.poll(PollType::wait_indefinitely()).unwrap();
                    let pixels = readback.slice(..).get_mapped_range().unwrap().to_vec();
                    readback.unmap();
                    pixels
                }
            });
        }
    }
    drop(surface);
    drop(window);
    (shown, by_d3d11)
}

fn pollster<T>(future: impl std::future::Future<Output = T>) -> T {
    rune_core::task::block_on(future)
}

#[test]
fn d3d11_shows_the_pictures_d3d12_would_and_d3d12_takes_over_when_it_fails() {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let adapter = pollster(instance.request_adapter(&RequestAdapterOptions::default())).unwrap();
    let (device, queue) = pollster(adapter.request_device(&DeviceDescriptor::default())).unwrap();

    let (expected, by_d3d11) = run(&device, &queue, &instance, "0");
    assert_eq!((expected.len(), by_d3d11), (PICTURES, 0));
    // The failing run is last: after it the process stays with D3D12.
    for (way, through_d3d11) in [("1", PICTURES), ("fail:10", 9)] {
        let (shown, by_d3d11) = run(&device, &queue, &instance, way);
        assert_eq!(by_d3d11, through_d3d11, "{way}");
        for (n, (shown, expected)) in shown.iter().zip(&expected).enumerate() {
            let wrong = shown.iter().zip(expected).filter(|(a, b)| a != b).count();
            assert_eq!(wrong, 0, "{way}: bytes of picture {n} that differ");
        }
    }
    assert!(!device.is_lost());
}
