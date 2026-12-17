// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

use std::rc::{Rc, Weak};

use i_slint_core::timers::{Timer, TimerMode};

#[cfg(target_vendor = "apple")]
mod apple_display_link;

use crate::winitwindowadapter::{WindowVisibility, WinitWindowAdapter};

pub fn create_frame_throttle(
    window_adapter: Weak<WinitWindowAdapter>,
    _winit_window: &winit::window::Window,
    _is_wayland: bool,
) -> Box<dyn FrameThrottle> {
    // Winit already schedules web redraws through requestAnimationFrame.
    if cfg!(target_arch = "wasm32") || _is_wayland {
        WinitBasedFrameThrottle::create()
    } else {
        #[cfg(target_vendor = "apple")]
        if let Some(throttle) =
            apple_display_link::try_create(window_adapter.clone(), _winit_window)
        {
            return throttle;
        }
        TimerBasedFrameThrottle::create(window_adapter)
    }
}

// featherplay patch (change 9): animation frames come at most 120 times a second. On a 144 or
// 240 Hz screen every animation otherwise draws its frames at the display's rate, two to four
// times the work of a 60 Hz one, and a 4K frame that can't finish in the 4.2 ms of a 240 Hz tick
// comes out unevenly. In microseconds, so 120 Hz is 8.333 ms, not a truncated 8 ms that drifts
// against the screen's ticks.
const MAX_FRAME_MILLIHERTZ: u64 = 120_000;

/// The time between animation frames on a screen refreshing `millihertz` times a second (60 Hz
/// when unknown), no shorter than `MAX_FRAME_MILLIHERTZ` allows.
fn frame_interval(millihertz: Option<u32>) -> std::time::Duration {
    let millihertz = millihertz
        .filter(|&millihertz| millihertz != 0)
        .map_or(60_000, u64::from)
        .min(MAX_FRAME_MILLIHERTZ);
    std::time::Duration::from_micros(1_000_000_000 / millihertz)
}

pub trait FrameThrottle {
    fn request_throttled_redraw(&self, winit_window: &winit::window::Window);
}

struct TimerBasedFrameThrottle {
    window_adapter: Weak<WinitWindowAdapter>,
    timer: Rc<Timer>,
}

impl TimerBasedFrameThrottle {
    fn create(window_adapter: Weak<WinitWindowAdapter>) -> Box<dyn FrameThrottle> {
        Box::new(Self { window_adapter, timer: Rc::new(Timer::default()) })
    }
}

impl FrameThrottle for TimerBasedFrameThrottle {
    fn request_throttled_redraw(&self, winit_window: &winit::window::Window) {
        if self.timer.running() {
            return;
        }
        winit_window.request_redraw();
        let interval = frame_interval(
            winit_window.current_monitor().and_then(|monitor| monitor.refresh_rate_millihertz()),
        );
        let window_adapter = self.window_adapter.clone();
        let timer = Rc::downgrade(&self.timer);
        self.timer.start(TimerMode::Repeated, interval, move || {
            let Some(adapter) = window_adapter.upgrade() else { return };
            // featherplay patch (change 10): nor while it's covered (`set_covered`).
            if adapter.pending_redraw()
                && adapter.visibility() != WindowVisibility::Hidden
                && !adapter.is_covered()
                && !adapter.is_minimized_on_screen()
                && let Some(winit_window) = adapter.winit_window()
            {
                winit_window.request_redraw();
            } else {
                // Showing a hidden window draws it.
                // Windows sends no WM_PAINT to a minimized window, and repaints it on restore.
                adapter.cancel_pending_redraw();
                if let Some(timer) = timer.upgrade() {
                    timer.stop();
                }
            }
        });
    }
}

struct WinitBasedFrameThrottle;

impl WinitBasedFrameThrottle {
    fn create() -> Box<dyn FrameThrottle> {
        Box::new(Self)
    }
}

impl FrameThrottle for WinitBasedFrameThrottle {
    fn request_throttled_redraw(&self, winit_window: &winit::window::Window) {
        winit_window.request_redraw();
    }
}

