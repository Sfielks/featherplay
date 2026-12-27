//! Draw from the proposed client rectangle. Rune's normal WindowFrame::acquire
//! reconciles its pending size with GetClientRect, still the *old* size in
//! WM_NCCALCSIZE. Keep Rune's frame sequencer and only replace that acquisition.
//! Recheck against rune-host/window/host/draw/frame.rs on a Rune update.

use std::time::Instant;

use rune_host::{
    frame::{
        clock::FrameClock,
        host_step::{
            self, Acquire, FrameHost, Gate, PostStepCheck, ReacquireReason, RenderPrep, StepInfo,
        },
    },
    runtime::RuntimeCore,
    window::{
        Missed,
        host::{
            Host,
            draw::{WindowFrame, frame::DrawGuard},
        },
        surface,
    },
};

pub(super) fn draw(host: &mut Host) -> bool {
    let Some(guard) = DrawGuard::enter(host) else {
        return false;
    };
    let host = &mut *guard.host;
    host.reset_frame_hold();
    host.chores.note_frame_turn();
    let Some((_, renderer)) = host.gpu.as_mut() else {
        return false;
    };
    let seq = &mut renderer.core.layers.frame_seq;
    *seq = seq.saturating_add(1);
    let mut frame = Proposed(WindowFrame {
        host,
        resizing: true,
        from_display_tick: false,
        state: Default::default(),
    });
    host_step::run(&mut frame) == host_step::Outcome::Presented
}

struct Proposed<'a>(WindowFrame<'a>);

impl<'a> FrameHost for Proposed<'a> {
    type Drawable = <WindowFrame<'a> as FrameHost>::Drawable;
    type Prepared = <WindowFrame<'a> as FrameHost>::Prepared;

    fn acquire(&mut self) -> Acquire<Self::Drawable> {
        let host = &mut *self.0.host;
        if host.poll_gpu_loss() {
            return Acquire::Missed(Missed::Unconfigured);
        }
        let (Some(w), Some((gpu, _))) = (host.win.as_mut(), host.gpu.as_ref()) else {
            return Acquire::Missed(Missed::Unconfigured);
        };
        w.wait_present_worker();
        let Some(surface) = w.surface.as_ref() else {
            return Acquire::Missed(Missed::Unconfigured);
        };
        let before = host.meter.totals().configures;
        let result = surface::acquire(surface, gpu, &w.config, w.surface_ok, 1, &mut host.meter);
        if host.meter.totals().configures != before {
            w.bump_swap_generation();
        }
        match result {
            Ok(drawable) => {
                host.terminal_loss.note_frame_texture_acquired_direct();
                rune_host::window::host::draw::quiet_app::note_post_acquire_ready(
                    &mut self.0.state.post_acquire_live_checked,
                );
                Acquire::Ready(drawable)
            }
            Err(missed) => Acquire::Missed(missed),
        }
    }

    fn gate(&mut self) -> Gate {
        self.0.gate()
    }
    fn before_acquire(&mut self) {
        self.0.before_acquire()
    }
    fn needs_reblend(&self) -> bool {
        self.0.needs_reblend()
    }
    fn reblend(&mut self) -> bool {
        self.0.reblend()
    }
    fn step_quiet(&mut self) -> StepInfo {
        self.0.step_quiet()
    }
    fn is_unchanged(&mut self, info: &StepInfo) -> bool {
        self.0.is_unchanged(info)
    }
    fn on_unchanged(&mut self, info: &StepInfo) {
        self.0.on_unchanged(info)
    }
    fn on_quiet_will_draw(&mut self) {
        self.0.on_quiet_will_draw()
    }
    fn step_runtime(&mut self) -> StepInfo {
        self.0.step_runtime()
    }
    fn post_step_check(&mut self, info: &mut StepInfo) -> PostStepCheck {
        self.0.post_step_check(info)
    }
    fn prepare_reacquire(&mut self, reason: ReacquireReason, info: &mut StepInfo) -> bool {
        self.0.prepare_reacquire(reason, info)
    }
    fn on_drawable_dropped(&mut self) {
        self.0.on_drawable_dropped()
    }
    fn on_missed(&mut self, missed: Missed, stepped: bool) {
        self.0.on_missed(missed, stepped)
    }
    fn sync_after_step(&mut self, info: &mut StepInfo) {
        self.0.sync_after_step(info)
    }
    fn prepare_render(
        &mut self,
        drawable: Self::Drawable,
        info: &mut StepInfo,
    ) -> RenderPrep<Self::Prepared> {
        self.0.prepare_render(drawable, info)
    }
    fn render(&mut self, prepared: &mut Self::Prepared, info: &StepInfo) -> bool {
        self.0.render(prepared, info)
    }
    fn submit_and_present(&mut self, prepared: Self::Prepared, info: &StepInfo) -> Instant {
        self.0.submit_and_present(prepared, info)
    }
    fn present_targets(&mut self) -> (Option<&mut FrameClock>, &mut RuntimeCore) {
        self.0.present_targets()
    }
    fn settle(&mut self, submitted: Instant, info: &StepInfo) {
        self.0.settle(submitted, info)
    }
}
