//! A lost graphics device goes from every window at once: while one of them
//! keeps it, Windows can refuse the next one. Rune mends the main window by
//! itself, so the small windows only have to let go first and come back after.

use std::cell::Cell;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rune::{AppHandle, CpuFirst};
#[cfg(target_os = "linux")]
use rune_host::window::linux::handover::SurfaceMode;
#[cfg(windows)]
use rune_host::window::win32::handover::SurfaceMode;
use rune_host::{
    render::{Gpu, RecoverWake, render_tier_for_adapter},
    window::{WakeEvent, Windows, host::Host},
};
use rune_window::{
    application::ApplicationHandler,
    event_loop::{ActiveEventLoop, ControlFlow},
};

use super::{
    State,
    switch::{open_given_up, primary},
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
}

/// A small window could not be shown.
pub(super) fn refused() {
    REFUSED.set(true);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    Lost,
    Refused,
    /// The second try is due.
    Due,
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Renew,
    /// The second try brings the window back.
    Wait,
    GiveUp,
}

#[derive(Default)]
struct Tries {
    /// When windows were renewed of late.
    recent: Vec<Instant>,
    due: Option<Instant>,
    used: u8,
}

impl Tries {
    fn answer(&mut self, cause: Cause, now: Instant) -> Answer {
        self.recent.retain(|at| now.duration_since(*at) < WITHIN);
        match cause {
            Cause::Due => {
                self.due = None;
                self.used += 1;
                return Answer::Renew;
            }
            Cause::Refused if self.due.is_some() => return Answer::Wait,
            Cause::Refused if !self.recent.is_empty() => return Answer::GiveUp,
            Cause::Lost if self.recent.len() >= LOSSES => return Answer::GiveUp,
            Cause::Lost | Cause::Refused => {}
        }
        self.recent.push(now);
        Answer::Renew
    }

    /// The card was lost and the processor draws in its place.
    fn fell_back(&mut self, now: Instant) {
        if self.used < TRIES {
            self.due.get_or_insert(now + PAUSE);
        }
    }
}

#[derive(Default)]
pub(super) struct Loss {
    tries: Tries,
    /// The card was lost. What draws after it isn't known yet.
    open: bool,
    /// The device that the windows share. A loss wakes the loop, also when the
    /// main window, which Rune wakes, is hidden.
    watched: Option<(Weak<Gpu>, RecoverWake)>,
    /// The main window was there at the last look.
    there: bool,
}

fn hardware(gpu: &Gpu) -> bool {
    render_tier_for_adapter(&gpu.adapter.get_info()).is_hardware()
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
        let Some(host) = primary(windows) else { return };
        // Rune hides a window that it gets no device for, and says why. One
        // that a person closed has no error.
        if self.there && host.win.is_none() && host.shared.window_error().is_some() {
            log::warn!("graphics: no device, the processor draws");
            open_given_up(events, host);
        }
        self.there = host.win.is_some();
        let refused = REFUSED.take();
        let cause = if let Some(card) = self.lost(windows) {
            self.open |= card;
            Cause::Lost
        } else if refused {
            Cause::Refused
        } else if self.tries.due.is_some_and(|due| Instant::now() >= due) {
            // A choice of renderer made since then has the last word, and the
            // card may draw again already.
            let settled = |host: &mut Host| {
                host.cpu_first == CpuFirst::Only
                    || host.gpu.as_ref().is_some_and(|(gpu, _)| hardware(gpu))
            };
            if switching || primary(windows).is_some_and(settled) {
                self.tries.due = None;
                return;
            }
            Cause::Due
        } else {
            self.settle(windows);
            return;
        };
        let answer = self.tries.answer(cause, Instant::now());
        log::warn!("graphics: {cause:?}, {answer:?}");
        if answer != Answer::Wait {
            renew(events, windows, handle, cause, answer == Answer::Renew);
        }
    }

    /// Whether a device in use is lost, and if so, whether it was a card.
    fn lost(&mut self, windows: &mut Windows) -> Option<bool> {
        let main = primary(windows).and_then(|host| host.gpu.as_ref());
        let main = main.map(|(gpu, _)| gpu.clone());
        let watched = self.watched.as_ref().and_then(|(gpu, _)| gpu.upgrade());
        let shared = windows.gpu.borrow().upgrade();
        if let Some(gpu) = [&main, &watched, &shared]
            .into_iter()
            .flatten()
            .find(|gpu| gpu.is_lost())
        {
            self.watched = None;
            return Some(hardware(gpu));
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
        None
    }

    /// After a loss, see what the windows draw with now.
    fn settle(&mut self, windows: &mut Windows) {
        if !self.open {
            return;
        }
        let Some(host) = primary(windows) else { return };
        let main = host.gpu.as_ref().map(|(gpu, _)| gpu.clone());
        if main.is_none() && host.shown_win().is_some() {
            return; // Rune tries again in a moment.
        }
        if let Some(gpu) = main.or_else(|| windows.gpu.borrow().upgrade()) {
            self.open = false;
            if !hardware(&gpu) {
                self.tries.fell_back(Instant::now());
            }
        }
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

/// All in one turn: the small windows close and let go of the device, the main
/// window takes a new one, and what was open comes back where it was.
fn renew(
    events: &ActiveEventLoop,
    windows: &mut Windows,
    handle: &AppHandle<State>,
    cause: Cause,
    show: bool,
) {
    let all = cause != Cause::Refused;
    handle.update(move |s, _| crate::appearance::release_overlays(s, all));
    // The main window runs that, then each small window sees that it is closed.
    for slot in 0..windows.hosts.len() {
        windows.user_event(events, WakeEvent::App(slot));
    }
    if events.exiting() {
        return;
    }
    if all && let Some(host) = primary(windows) {
        if cause == Cause::Due
            && let Some((gpu, _)) = &host.gpu
            && !hardware(gpu)
        {
            // Rune never goes back to the card by itself. Give the software
            // device up like a lost one, with no earlier loss counted.
            gpu.mark_lost();
            if let Some(w) = &mut host.win {
                w.surface_retries = Default::default();
            }
        }
        mend(host);
    }
    // Whatever closed just now was reported before this.
    REFUSED.set(false);
    let overlays = handle.clone();
    handle.update(move |s, _| crate::appearance::restore_overlays(s, &overlays, show));
}

/// Rune does this before the window's next frame, but a covered window has
/// none, and a minimized one keeps the lost device until it is restored.
fn mend(host: &mut Host) {
    if !host.gpu.as_ref().is_some_and(|(gpu, _)| gpu.is_lost()) {
        return;
    }
    host.in_turn(|host| {
        match host.shown_win().filter(|w| !w.minimized()) {
            Some(w) if matches!(w.native.mode, SurfaceMode::Cpu { .. }) => return,
            Some(_) => {
                host.replace_lost_surface();
                if let Some(w) = &host.win {
                    w.request_redraw();
                }
            }
            None => host.release_live_gpu(),
        }
        host.publish();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_come_back_after_a_loss_but_not_from_a_card_that_keeps_failing() {
        let start = Instant::now();
        let mut tries = Tries::default();
        for n in 0..LOSSES as u32 {
            let now = start + PAUSE * n;
            assert_eq!(tries.answer(Cause::Lost, now), Answer::Renew);
        }
        let now = start + PAUSE * 4;
        assert_eq!(tries.answer(Cause::Lost, now), Answer::GiveUp);
        // Losses far apart have nothing to do with each other.
        assert_eq!(tries.answer(Cause::Lost, now + WITHIN), Answer::Renew);

        // A window that can't be shown gets one honest second try.
        let mut tries = Tries::default();
        assert_eq!(tries.answer(Cause::Refused, start), Answer::Renew);
        assert_eq!(tries.answer(Cause::Refused, now), Answer::GiveUp);
        assert_eq!(tries.answer(Cause::Refused, now + WITHIN), Answer::Renew);
    }

    #[test]
    fn the_card_is_tried_once_more_per_loss_and_a_few_times_per_run() {
        let mut now = Instant::now();
        let mut tries = Tries::default();
        for n in 1..=TRIES {
            assert_eq!(tries.answer(Cause::Lost, now), Answer::Renew);
            tries.fell_back(now);
            let due = tries.due.unwrap();
            assert_eq!(due, now + PAUSE);
            // A window refused by the software device waits for the card.
            assert_eq!(tries.answer(Cause::Refused, now), Answer::Wait);
            tries.fell_back(now + PAUSE / 2);
            assert_eq!(tries.due, Some(due));
            assert_eq!(tries.answer(Cause::Due, due), Answer::Renew);
            assert_eq!((tries.due, tries.used), (None, n));
            now += WITHIN;
        }
        assert_eq!(tries.answer(Cause::Lost, now), Answer::Renew);
        tries.fell_back(now);
        assert_eq!(tries.due, None);
    }
}
