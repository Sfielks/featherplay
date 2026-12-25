//! A lost graphics device goes from every window at once: while one of them
//! keeps it, Windows can refuse the next one. The small windows let go first
//! and come back after the main window. Without a card the processor draws all
//! of them. Rune can still take the system's software adapter on its way. The
//! next check leaves that for the processor: Windows' own can crash.

use std::cell::Cell;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rune::{AppHandle, CpuFirst};
#[cfg(target_os = "linux")]
use rune_host::window::linux::handover::{GpuJob, SurfaceMode};
#[cfg(windows)]
use rune_host::window::win32::handover::{GpuJob, SurfaceMode};
use rune_host::{
    gpu::{
        DeviceType,
        fallback::{GpuMode, Policy},
        pick,
    },
    render::{Gpu, RecoverWake, render_tier_for_adapter, warmup},
    window::{WakeEvent, Windows, host::Host, surface::SurfaceStep},
};
use rune_window::{
    application::ApplicationHandler,
    event_loop::{ActiveEventLoop, ControlFlow},
};

use super::{
    State,
    switch::{Surface, open_on_cpu, primary, promote, reopen_on_cpu, settle_cpu, surface},
};
use featherplay_store::Renderer;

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
    static CLOSED: Cell<bool> = const { Cell::new(false) };
    static ANSWER: Cell<Answer> = const { Cell::new(Answer::Drop) };
}

/// A small window could not be shown.
pub(super) fn refused() {
    REFUSED.set(true);
}

/// A person chose what draws. That has the last word.
pub(super) fn chosen() {
    CHOSEN.set(true);
}

/// Quick search has closed. The second try may have waited for that.
pub(super) fn quick_closed() {
    CLOSED.set(true);
}

/// The second try closes the small windows on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Go,
    Wait,
    Drop,
}

fn second_try(choice: Renderer, quick: bool, dragging: bool) -> Answer {
    match choice {
        Renderer::Software => Answer::Drop,
        Renderer::Gpu if quick || dragging => Answer::Wait,
        Renderer::Gpu => Answer::Go,
    }
}

/// What the second try does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Ask for the card, for the main window.
    Card,
    /// That stands on the card. The small windows follow.
    Small,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    Lost,
    Refused,
}

#[derive(Default)]
struct Tries {
    /// When windows were renewed of late. A loss and a refused window share
    /// this allowance: the small windows blink either way. So one removal can
    /// take two of it, if the card then refuses a small window.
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
    /// A card has drawn the main window in this run, or on Windows is to.
    card: bool,
    /// The card is gone and the processor draws until it is back.
    away: bool,
    step: Option<Step>,
    /// The step waits, with `true` for a drag, else for Quick search.
    waits: Option<bool>,
    /// The main window was there at the last look.
    there: bool,
    /// The device that the windows share. A loss wakes the loop, also when the
    /// main window, which Rune wakes, is hidden.
    watched: Option<(Weak<Gpu>, RecoverWake)>,
    /// The newest device that the log names. Their keys only rise.
    named: u64,
}

pub(super) fn hardware(gpu: &Gpu) -> bool {
    render_tier_for_adapter(&gpu.adapter.get_info()).is_hardware()
}

/// A device on a real card. Only someone who names a software adapter has that
/// asked for here.
pub(super) fn find_card(host: &Host) -> Option<Gpu> {
    let features = host.app.compositor_features();
    Gpu::try_for_display_with_requirement(Gpu::instance_for(features), features, true)
        .inspect_err(|e| log::warn!("graphics: no card: {}", e.clone().into_message()))
        .ok()
        .filter(hardware)
}

/// Rune asked Windows once the first picture stood, and there is no card.
fn without_card(host: &Host) -> bool {
    let mode = host.win.as_ref().map(|w| &w.native.mode);
    // Not once it is settled that the processor draws.
    host.cpu_first == CpuFirst::Auto
        && matches!(
            mode,
            Some(SurfaceMode::Cpu {
                job: GpuJob::SoftwareDeferred,
                ..
            })
        )
}

impl Loss {
    /// Someone who names an adapter gets that one, whatever it is.
    pub(super) fn new() -> Self {
        Self {
            card: cfg!(windows) && pick::env_policy() == Policy::Automatic,
            ..Self::default()
        }
    }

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
            (self.step, self.waits) = (None, None);
        }
        let lost = self.lost(windows);
        // Rune can turn to the software adapter for a small window alone.
        let shared = windows.gpu.borrow().upgrade();
        let software = shared.is_some_and(|gpu| !hardware(&gpu));
        let Some(host) = primary(windows) else { return };
        // Rune hides a window that it gets no device for, and says why. One
        // that a person closed has no error.
        let given_up = self.there && host.win.is_none() && host.shared.window_error().is_some();
        let card = host.gpu.as_ref().map(|(gpu, _)| hardware(gpu));
        let none = !self.away && (software || without_card(host));
        let fell = self.card && (card == Some(false) || none) && !switching;
        self.card |= card == Some(true);
        let refused = REFUSED.take();
        if self.tries.take_due(Instant::now()) {
            self.step = Some(Step::Card);
        }
        if lost || given_up || fell {
            self.renew(events, windows, handle, given_up || fell);
        } else if refused {
            let show = self.tries.renew(Cause::Refused, Instant::now());
            log::warn!("graphics: a window was refused, second try: {show}");
            release(events, windows, handle, false);
            restore(handle, self.away, show);
        } else if self.step == Some(Step::Small) && surface(host) == Surface::Cpu {
            // The card refused the window. All that draws goes on.
            self.step = None;
            settle_cpu(host);
        } else if let Some(step) = self.step
            && !switching
            && (step == Step::Card || surface(host) == Surface::Hardware)
        {
            self.second_try(events, windows, handle, step);
        } else if self.away && self.step != Some(Step::Small) && on_card(host) {
            // It was hidden or minimized when the card went.
            self.away = draw_on_cpu(events, host);
            self.card &= self.away;
            let away = self.away;
            handle.update(move |s, _| s.renderer.away = away);
        }
        self.there = primary(windows).is_some_and(|host| host.win.is_some());
    }

    /// Every window lets go. They come back on the card, or if it is `gone`
    /// or not to be had, drawn by the processor.
    pub(super) fn renew(
        &mut self,
        events: &ActiveEventLoop,
        windows: &mut Windows,
        handle: &AppHandle<State>,
        gone: bool,
    ) {
        let show = self.tries.renew(Cause::Lost, Instant::now());
        log::warn!("graphics: lost, small windows come back: {show}");
        release(events, windows, handle, true);
        if let Some(host) = primary(windows).filter(|_| !events.exiting()) {
            let away = gone || !mend(host);
            self.away = away && draw_on_cpu(events, host);
            // If even that fails, what draws now stays.
            self.card &= self.away == away;
            (self.step, self.waits) = (None, None);
            // Someone who names an adapter gets no other look at it.
            if self.away && pick::env_policy() == Policy::Automatic {
                self.tries.fell_back(Instant::now());
            }
            restore(handle, self.away, show);
        }
    }

    /// The next step, unless a person is in the middle of something. It then
    /// waits for the event that ends that, without a timer.
    fn second_try(
        &mut self,
        events: &ActiveEventLoop,
        windows: &mut Windows,
        handle: &AppHandle<State>,
        step: Step,
    ) {
        let dragging = dragging();
        let ended = CLOSED.take() || !dragging && self.waits == Some(true);
        if self.waits.is_some() && !ended {
            return;
        }
        handle.update(move |s, _| {
            let choice = s.renderer.pending.unwrap_or(s.settings.renderer);
            ANSWER.set(second_try(choice, crate::quick::is_open(s), dragging));
        });
        // The main window runs that now.
        windows.user_event(events, WakeEvent::App(0));
        let answer = ANSWER.replace(Answer::Drop);
        self.waits = (answer == Answer::Wait).then_some(dragging);
        match (answer, step) {
            (Answer::Wait, _) => {}
            (Answer::Drop, _) => self.step = None,
            (Answer::Go, Step::Card) => {
                self.step = None;
                if let Some(host) = primary(windows)
                    && let Some(card) = find_card(host)
                {
                    log::warn!("graphics: a card is there again");
                    self.step = Some(Step::Small);
                    promote(host);
                    drop(card);
                }
            }
            (Answer::Go, Step::Small) => {
                (self.step, self.away) = (None, false);
                release(events, windows, handle, true);
                restore(handle, false, true);
            }
        }
    }

    /// One line for each device, so that a log tells what kind of PC it is from.
    fn name(&mut self, gpu: &Gpu) {
        let key = gpu.device_key.as_u64();
        if key <= self.named {
            return;
        }
        self.named = key;
        let chip = gpu.device.adapter_info();
        let kind = match chip.device_type {
            DeviceType::IntegratedGpu => "integrated",
            DeviceType::DiscreteGpu => "dedicated",
            DeviceType::VirtualGpu => "virtual",
            DeviceType::Cpu => "software",
            DeviceType::Other => "of another kind",
        };
        featherplay_controller::log!(
            "graphics: a device on {}, {kind}, {:?}, driver {}",
            chip.name,
            chip.backend,
            format!("{} {}", chip.driver, chip.driver_info).trim(),
        );
        super::CHIP.set(chip.name);
    }

    /// Whether a device in use is lost.
    fn lost(&mut self, windows: &mut Windows) -> bool {
        let main = primary(windows).and_then(|host| host.gpu.as_ref());
        let main = main.map(|(gpu, _)| gpu.clone());
        let watched = self.watched.as_ref().and_then(|(gpu, _)| gpu.upgrade());
        let shared = windows.gpu.borrow().upgrade();
        for gpu in [&main, &shared].into_iter().flatten() {
            self.name(gpu);
        }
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

    /// After Rune's turn, which sets when the loop goes on.
    pub(super) fn wait(&self, events: &ActiveEventLoop) {
        if let Some(due) = self.tries.due {
            wake_by(events, due);
        }
    }
}

/// The loop goes on at `due`, unless it does sooner anyway.
pub(super) fn wake_by(events: &ActiveEventLoop, due: Instant) {
    let sooner = match events.control_flow() {
        ControlFlow::Poll => false,
        ControlFlow::Wait => true,
        ControlFlow::WaitUntil(at) => due < at,
    };
    if sooner {
        events.set_control_flow(ControlFlow::WaitUntil(due));
    }
}

/// Whether a mouse button is down. Elsewhere the system doesn't say.
fn dragging() -> bool {
    #[cfg(windows)]
    return featherplay_platform::window::button_down();
    #[cfg(not(windows))]
    false
}

/// The small windows close and let go of the device, all in this turn.
fn release(events: &ActiveEventLoop, windows: &mut Windows, handle: &AppHandle<State>, all: bool) {
    handle.update(move |s, _| crate::appearance::release_overlays(s, all));
    // The main window runs that, then each small window sees that it is closed.
    for slot in 0..windows.hosts.len() {
        windows.user_event(events, WakeEvent::App(slot));
    }
    // Rune keeps a closed window's device for the next one, a software one too.
    drop(warmup::take_prewarmed_gpu());
}

/// What was open comes back where it was.
fn restore(handle: &AppHandle<State>, away: bool, show: bool) {
    // Whatever closed just now was reported before this.
    REFUSED.set(false);
    let overlays = handle.clone();
    handle.update(move |s, _| {
        if !std::mem::replace(&mut s.renderer.away, away) && away {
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
            // Or Rune asks for a card when it shows the window.
            host.reset_minimized_gpu();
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
    fn the_second_try_disturbs_no_one_and_never_a_choice() {
        for (quick, dragging) in [(false, false), (true, false), (false, true), (true, true)] {
            let busy = quick || dragging;
            assert_eq!(
                second_try(Renderer::Gpu, quick, dragging),
                if busy { Answer::Wait } else { Answer::Go }
            );
            assert_eq!(
                second_try(Renderer::Software, quick, dragging),
                Answer::Drop
            );
        }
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
