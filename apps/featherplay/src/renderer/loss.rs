//! A lost graphics device goes from every window at once: while one of them
//! keeps it, Windows can refuse the next one. The small windows let go first
//! and come back after the main window. Without a card the processor draws all
//! of them, never the system's software adapter: Windows' own can crash.

use std::cell::Cell;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rune::AppHandle;
#[cfg(target_os = "linux")]
use rune_host::window::linux::handover::SurfaceMode;
#[cfg(windows)]
use rune_host::window::win32::handover::SurfaceMode;
use rune_host::{
    gpu::fallback::{GpuMode, Policy},
    render::{Gpu, RecoverWake, render_tier_for_adapter},
    window::{WakeEvent, Windows, host::Host, surface::SurfaceStep},
};
use rune_window::{
    application::ApplicationHandler,
    event_loop::{ActiveEventLoop, ControlFlow},
};

use super::{
    State,
    switch::{open_on_cpu, primary, promote, reopen_on_cpu, settle_cpu},
};

/// The card gets this long before it is tried a second time.
const PAUSE: Duration = Duration::from_secs(30);
/// Second tries in one run. A card that keeps failing stays unused after them.
const TRIES: u8 = 3;
/// More losses than this many within `WITHIN` keep the small windows closed.
const LOSSES: usize = 3;
const WITHIN: Duration = Duration::from_secs(5 * 60);

thread_local! {
    // The windows' handlers and the event loop run on the same thread.
    static REFUSED: Cell<bool> = const { Cell::new(false) };
    static CHOSEN: Cell<bool> = const { Cell::new(false) };
}

/// A small window could not be shown.
pub(super) fn refused() {
    REFUSED.set(true);
}

/// A person chose what draws. That has the last word.
pub(super) fn chosen() {
    CHOSEN.set(true);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    Lost,
    Refused,
}

#[derive(Default)]
struct Tries {
    /// When windows were renewed of late.
    recent: Vec<Instant>,
    due: Option<Instant>,
    used: u8,
}

impl Tries {
    /// Whether the small windows come back.
    fn renew(&mut self, cause: Cause, now: Instant) -> bool {
        self.recent.retain(|at| now.duration_since(*at) < WITHIN);
        let most = if cause == Cause::Lost { LOSSES } else { 1 };
        let renew = self.recent.len() < most;
        if renew {
            self.recent.push(now);
        }
        renew
    }

    /// The card was lost and the processor draws in its place.
    fn fell_back(&mut self, now: Instant) {
        if self.used < TRIES {
            self.due.get_or_insert(now + PAUSE);
        }
    }

    fn take_due(&mut self, now: Instant) -> bool {
        let due = self.due.take_if(|due| now >= *due).is_some();
        self.used += u8::from(due);
        due
    }
}

#[derive(Default)]
pub(super) struct Loss {
    tries: Tries,
    /// A card has drawn the main window in this run.
    card: bool,
    /// The card is gone and the processor draws until it is back.
    away: bool,
    /// The main window was there at the last look.
    there: bool,
    /// The device that the windows share. A loss wakes the loop, also when the
    /// main window, which Rune wakes, is hidden.
    watched: Option<(Weak<Gpu>, RecoverWake)>,
}

fn hardware(gpu: &Gpu) -> bool {
    render_tier_for_adapter(&gpu.adapter.get_info()).is_hardware()
}

/// A device on a real card. No software device is made to find out.
fn find_card(host: &Host) -> Option<Gpu> {
    let features = host.app.compositor_features();
    Gpu::try_for_display_with_requirement(Gpu::instance_for(features), features, true)
        .inspect_err(|e| log::warn!("graphics: no card: {}", e.clone().into_message()))
        .ok()
        .filter(hardware)
}

impl Loss {
    /// Before each event, so that no window draws on a lost device or asks for
    /// a new one while another still has the old one.
    pub(super) fn check(
        &mut self,
        events: &ActiveEventLoop,
        windows: &mut Windows,
        handle: &AppHandle<State>,
        switching: bool,
    ) {
        if events.exiting() {
            return;
        }
        if CHOSEN.take() {
            (self.tries.due, self.away) = (None, false);
        }
        let lost = self.lost(windows);
        let Some(host) = primary(windows) else { return };
        // Rune hides a window that it gets no device for, and says why. One
        // that a person closed has no error.
        let given_up = self.there && host.win.is_none() && host.shared.window_error().is_some();
        let card = host.gpu.as_ref().map(|(gpu, _)| hardware(gpu));
        let fell = self.card && card == Some(false) && !switching;
        self.card |= card == Some(true);
        let refused = REFUSED.take();
        if lost || given_up || fell {
            let show = self.tries.renew(Cause::Lost, Instant::now());
            log::warn!("graphics: lost, small windows come back: {show}");
            release(events, windows, handle, true);
            if let Some(host) = primary(windows).filter(|_| !events.exiting()) {
                let away = given_up || fell || !mend(host);
                if away {
                    self.tries.fell_back(Instant::now());
                }
                self.away = away && draw_on_cpu(events, host);
                // If even that fails, what draws now stays.
                self.card &= self.away == away;
                restore(handle, away, show);
            }
        } else if refused {
            let show = self.tries.renew(Cause::Refused, Instant::now());
            log::warn!("graphics: a window was refused, second try: {show}");
            release(events, windows, handle, false);
            restore(handle, self.away, show);
        } else if self.tries.take_due(Instant::now()) {
            if !switching && let Some(card) = find_card(host) {
                log::warn!("graphics: the card is back");
                self.away = false;
                promote(host);
                release(events, windows, handle, true);
                restore(handle, false, true);
                drop(card);
            }
        } else if self.away && on_card(host) {
            // It was hidden or minimized when the card went.
            self.away = draw_on_cpu(events, host);
        }
        self.there = primary(windows).is_some_and(|host| host.win.is_some());
    }

    /// Whether a device in use is lost.
    fn lost(&mut self, windows: &mut Windows) -> bool {
        let main = primary(windows).and_then(|host| host.gpu.as_ref());
        let main = main.map(|(gpu, _)| gpu.clone());
        let watched = self.watched.as_ref().and_then(|(gpu, _)| gpu.upgrade());
        let shared = windows.gpu.borrow().upgrade();
        if [&main, &watched, &shared]
            .into_iter()
            .flatten()
            .any(|gpu| gpu.is_lost())
        {
            self.watched = None;
            return true;
        }
        if let Some(gpu) = shared
            && watched.is_none_or(|old| !Arc::ptr_eq(&old, &gpu))
        {
            let proxy = windows.proxy.clone();
            let wake = gpu.add_recover_wake(Arc::new(move || {
                let _ = proxy.send_event(WakeEvent::App(0));
            }));
            self.watched = Some((Arc::downgrade(&gpu), wake));
        }
        false
    }

    /// Rune has set when the loop goes on. The second try may be sooner.
    pub(super) fn wait(&self, events: &ActiveEventLoop) {
        let Some(due) = self.tries.due else { return };
        let sooner = match events.control_flow() {
            ControlFlow::Poll => false,
            ControlFlow::Wait => true,
            ControlFlow::WaitUntil(at) => due < at,
        };
        if sooner {
            events.set_control_flow(ControlFlow::WaitUntil(due));
        }
    }
}

/// The small windows close and let go of the device, all in this turn.
fn release(events: &ActiveEventLoop, windows: &mut Windows, handle: &AppHandle<State>, all: bool) {
    handle.update(move |s, _| crate::appearance::release_overlays(s, all));
    // The main window runs that, then each small window sees that it is closed.
    for slot in 0..windows.hosts.len() {
        windows.user_event(events, WakeEvent::App(slot));
    }
}

/// What was open comes back where it was.
fn restore(handle: &AppHandle<State>, away: bool, show: bool) {
    // Whatever closed just now was reported before this.
    REFUSED.set(false);
    let overlays = handle.clone();
    handle.update(move |s, _| {
        if std::mem::replace(&mut s.renderer.away, away) != away {
            #[cfg(windows)]
            crate::appearance::forget_material(s);
        }
        crate::appearance::restore_overlays(s, &overlays, show);
    });
}

/// Give the main window a new device on the card, or say that there is none.
/// Rune does this before the window's next frame, but would take a software
/// adapter as well.
fn mend(host: &mut Host) -> bool {
    host.in_turn(|host| {
        // Rune's own rule: the third loss in a while is the last on the card.
        let next = host.win.as_ref().map(|w| {
            let mut tries = w.surface_retries;
            tries.attempt(Instant::now(), Policy::Automatic, true)
        });
        if host.gpu.is_some() {
            host.release_live_gpu();
        }
        if next.is_some_and(|next| {
            !matches!(
                next,
                SurfaceStep::Replace {
                    mode: GpuMode::Hardware,
                    ..
                }
            )
        }) {
            return false;
        }
        // Held until Rune has its own, so that the card can't go in between.
        let Some(card) = find_card(host) else {
            return false;
        };
        if on_card(host) {
            host.replace_lost_surface();
            if let Some(w) = &host.win {
                w.request_redraw();
            }
            host.publish();
            return host.gpu.as_ref().is_some_and(|(gpu, _)| hardware(gpu));
        }
        drop(card);
        true
    })
}

/// Whether the main window is on the screen, made for a card. A hidden or
/// minimized one takes a device when it is back.
fn on_card(host: &Host) -> bool {
    host.shown_win()
        .is_some_and(|w| !w.minimized() && !matches!(w.native.mode, SurfaceMode::Cpu { .. }))
}

/// A window for a card can't change over, so it closes and opens again. False
/// if that fails, so that it isn't tried at every event.
fn draw_on_cpu(events: &ActiveEventLoop, host: &mut Host) -> bool {
    host.in_turn(|host| {
        let done = if on_card(host) {
            reopen_on_cpu(events, host)
        } else if host.win.is_none() && host.shared.window_error().is_some() {
            // Rune keeps the last focus here, as in `recover_material`.
            open_on_cpu(events, host, host.pacing_config.focused)
        } else {
            host.release_live_gpu();
            settle_cpu(host);
            Ok(())
        };
        done.inspect_err(|e| log::warn!("graphics: {e}")).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_come_back_after_a_loss_but_not_from_a_card_that_keeps_failing() {
        let start = Instant::now();
        let mut tries = Tries::default();
        for n in 0..LOSSES as u32 {
            assert!(tries.renew(Cause::Lost, start + PAUSE * n));
        }
        let now = start + PAUSE * 4;
        assert!(!tries.renew(Cause::Lost, now));
        // Losses far apart have nothing to do with each other.
        assert!(tries.renew(Cause::Lost, now + WITHIN));

        // A window that can't be shown gets one honest second try.
        let mut tries = Tries::default();
        assert!(tries.renew(Cause::Refused, start));
        assert!(!tries.renew(Cause::Refused, now));
        assert!(tries.renew(Cause::Refused, now + WITHIN));
    }

    #[test]
    fn the_card_is_tried_once_more_per_loss_and_a_few_times_per_run() {
        let mut now = Instant::now();
        let mut tries = Tries::default();
        for _ in 0..TRIES {
            tries.fell_back(now);
            tries.fell_back(now + PAUSE / 2);
            assert!(!tries.take_due(now + PAUSE / 2));
            assert!(tries.take_due(now + PAUSE));
            assert!(!tries.take_due(now + PAUSE * 2));
            now += WITHIN;
        }
        tries.fell_back(now);
        assert_eq!(tries.due, None);
    }
}
