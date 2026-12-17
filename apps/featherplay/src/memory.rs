//! Private memory: what the app lets go of while its window shows nothing, and the log line
//! that lets a measurement see it.
//!
//! Minimised or hidden in the tray, the window shows nothing, so the other pages' covers, the
//! in-memory cover cache but for the shown page's covers (`Covers::show(None)`), the cover's
//! blurred backdrop (`now_playing::release_backdrop`), any stale `Image` bindings still pinned
//! in hidden or parked Slint items (`flush_stale_images`), the renderer's layers, images and
//! text, and the window's pixel buffer (32 MB at 4K; `vendor/i-slint-renderer-skia/VENDORED.md`,
//! change 5) all go. Shown again, the first frame paints the window whole, as it does after a
//! restore anyway (`repaint`), with the page's covers in it.
//!
//! What's kept for a quick restore is kept through the first `KEEP_FOR_RESTORE` hidden, in
//! either renderer: the shown page's decoded covers (15 MB or more for a 4K Home) and a GPU
//! surface (a `gpu` build's main window), so a restore soon after draws at once. Then most of
//! it goes (`let_go_of_kept`): the covers but those on screen (`Covers::let_go`; on the GPU
//! they're read back into pixels, a few MB, and drawn in the first frame back; the others are
//! decoded again after it), and the GPU surface with its device, most of a GPU window's
//! memory. Keeping the device instead held 190-205 MB hidden against 145-175 (offscreen at
//! 2970x1836, 2026-11-28). Back on screen after that, the window would show an empty bitmap
//! until the new surface's first frame (some 0.1 s at 4K in a release build): its device starts
//! on the renderer's thread at the first sign of the restore (`restoring`), the window stays
//! cloaked until that frame (`restore_starts`, at most `FIRST_FRAME_WAIT`), and it's painted its
//! ground meanwhile, which shows if the frame is late (`restored`).
//!
//! On the GPU, a switch to or from Now playing, its full lyrics view or immersive mode makes
//! textures enough at 4K that Skia's allocator opens another heap for them (128 MB), given back
//! only when its memory is compacted. The renderer does that once enough spare textures have
//! aged out (8 s unused), which took 8-11 s after the lyrics view opened (2026-12-17, 4K 150 %:
//! 414-416 MB private, then 287-289); `view_changed` asks for it `COMPACT_AFTER_VIEW` after each
//! switch instead (`vendor/i-slint-renderer-skia/VENDORED.md`, change 75).
//!
//! While sound plays, the private bytes, UI-thread CPU time and presented frames go to the log
//! once a minute (`tick`, on a timer of its own that runs only while sound plays, so nothing
//! runs for it while paused).

use std::cell::Cell;
use std::fmt::Write as _;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use i_slint_core::item_tree::ItemRc;
use i_slint_core::items::{ClippedImage, ImageItem};
use i_slint_core::properties::ChangeTracker;
use i_slint_core::window::WindowInner;
use slint::{ComponentHandle, Timer, TimerMode};

use crate::app::Ctx;
use crate::ui::Theme;

pub(crate) use featherplay_platform::memory::compact_heaps;
pub use featherplay_platform::memory::private_bytes;

/// How often `tick` logs.
const EVERY: Duration = Duration::from_secs(60);
/// How long a hidden window keeps what a quick restore draws with: the shown page's covers and
/// its GPU surface.
pub const KEEP_FOR_RESTORE: Duration = Duration::from_secs(30);
/// Delay after dropping the GPU surface before running a follow-up heap compaction: the D3D12
/// driver releases its private heaps asynchronously ~7-10 s after device teardown.
const COMPACT_AFTER_GPU_DROP: Duration = Duration::from_secs(12);
/// How long a window back after its GPU surface went stays cloaked waiting for its first frame,
/// at most (`restore_starts`); then it shows its ground until the frame. A release build drew
/// that frame 44-88 ms after the restore's WM_SIZE (1100x760 to 4K, 2026-12-04), a debug one in
/// 200-250 ms at 2970x1836: past this the device is unusually slow, and a restore that waits
/// longer than this, with nothing on screen, would feel slow itself.
pub const FIRST_FRAME_WAIT: Duration = Duration::from_millis(250);
/// Delay after `let_go_of_kept` in software mode before running a follow-up heap compaction:
/// gives `Action::TrimMemory` on the controller thread and idle cover-decode workers time to
/// drop their allocations before returning freed heap pages to the OS.
const COMPACT_AFTER_TRIM: Duration = Duration::from_secs(2);
/// How long after Now playing, its full lyrics view or immersive mode opened or closed the GPU's
/// memory is compacted (`view_changed`): the switch's animations are over (a quarter of a
/// second), and the spares it left have gone a second unused, which the compaction looks for.
const COMPACT_AFTER_VIEW: Duration = Duration::from_millis(1500);

thread_local! {
    /// The window shows nothing (minimised or in the tray).
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    /// When `tick` last logged.
    static LOGGED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// UI-thread CPU time and presented-frame counters at the start of the current minute window
    /// (taken when `LOG_TIMER` starts and at each `tick`, cleared when playback stops).
    static MARK: Cell<Option<ActivityMark>> = const { Cell::new(None) };
    /// `tick`'s timer, running while sound plays.
    static LOG_TIMER: Timer = Timer::default();
    /// Lets go of what's kept for a quick restore `KEEP_FOR_RESTORE` after the window was hidden.
    static KEEP_TIMER: Timer = Timer::default();
    /// Compacts process heaps once D3D12's asynchronous teardown finishes after `let_go_of_kept`.
    static COMPACT_TIMER: Timer = Timer::default();
    /// Compacts the GPU's memory `COMPACT_AFTER_VIEW` after a heavy view's switch.
    static VIEW_TIMER: Timer = Timer::default();
    /// The GPU surface and its device went while the window was hidden (`let_go_of_kept`),
    /// and the way back hasn't started making the device again yet (`restoring`).
    static DEVICE_GONE: Cell<bool> = const { Cell::new(false) };
    /// The same, and the window back on screen hasn't been painted its ground yet (`restored`).
    static GROUND_DUE: Cell<bool> = const { Cell::new(false) };
    /// When the window, on its way back after its GPU surface went, was cloaked until its first
    /// frame (`restore_starts`); `None` when it isn't.
    static CLOAKED_SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Shows a cloaked window `FIRST_FRAME_WAIT` after its restore started, framed or not.
    static UNCLOAK_TIMER: Timer = Timer::default();
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1024.0 / 1024.0
}

/// The window was minimised or hidden in the tray (`true`), or shows again.
pub fn hidden(ctx: &Ctx, hidden: bool) {
    if HIDDEN.replace(hidden) == hidden {
        return;
    }
    crate::cover::shown();
    // Nothing on screen to resolve ahead of a click, until it shows again.
    crate::prepare::hidden(ctx, hidden);
    if hidden {
        gpu_went(false);
        COMPACT_TIMER.with(Timer::stop);
        crate::bar::stop_timer_if_hidden();
        let before = private_bytes();
        ctx.covers.show(None);
        crate::pages::ahead::clear();
        if let Some(ui) = ctx.window() {
            crate::pages::now_playing::release_backdrop(&ui);
            flush_stale_images(ui.window());
            release_drawing(ui.window());
        }
        KEEP_TIMER.with(|t| t.start(TimerMode::SingleShot, KEEP_FOR_RESTORE, let_go_of_kept));
        compact_heaps();
        log!(
            "window shows nothing: private {:.0} MB, {:.0} MB after letting go",
            mb(before),
            mb(private_bytes())
        );
    } else {
        restoring();
        KEEP_TIMER.with(Timer::stop);
        COMPACT_TIMER.with(Timer::stop);
        // The covers the page kept draw in the first frame; those it let go of (cards never
        // drawn) are decoded after it, not beside the GPU's start and that frame.
        ctx.covers.later(|| {
            let page = ctx.current_page().kind();
            ctx.covers.show(Some(page));
            crate::pages::content::restore_active_page_covers(ctx, page);
            crate::queue_panel::restore_covers(ctx);
            crate::sidebar::restore_covers(ctx);
            crate::pages::now_playing::restore_related_covers(ctx);
            crate::pages::explore::restore_covers(ctx);
        });
        if let Some(ui) = ctx.window() {
            resume_drawing(ui.window());
        }
        // The bar's clock stopped while nothing showed the time, cover extraction waited while
        // hidden, and Home's band didn't follow the player.
        if let Some(ctx) = Ctx::get() {
            crate::pages::now_playing::restore_backdrop(&ctx);
            crate::bar::showing(&ctx);
            crate::follow::showing(&ctx);
            crate::visualizer::showing(&ctx);
            crate::pages::home::shown_again(&ctx);
            // A theme file may have been edited meanwhile: looked at once the window is back
            // on screen, so its first frame doesn't wait on the disk.
            let weak = std::rc::Rc::downgrade(&ctx);
            slint::Timer::single_shot(THEMES_AFTER_RESTORE, move || {
                if let Some(ctx) = weak.upgrade() {
                    crate::pages::settings::reload_themes(&ctx);
                }
            });
        }
    }
}

/// How long after the window is back the themes folder is looked at again (`hidden`).
const THEMES_AFTER_RESTORE: Duration = Duration::from_millis(500);

/// Whether the window shows nothing (`hidden`).
pub fn is_hidden() -> bool {
    HIDDEN.get()
}

/// Whether the hidden window still keeps what a quick restore draws with: `KEEP_FOR_RESTORE`
/// hasn't passed since it was hidden.
pub fn keeps_for_restore() -> bool {
    KEEP_TIMER.with(Timer::running)
}

/// The window has shown nothing for `KEEP_FOR_RESTORE`: the shown page's decoded covers go,
/// and where the GPU may draw, a second zero size lets go of its GPU surface and device
/// (VENDORED.md, change 29).
fn let_go_of_kept() {
    if !is_hidden() {
        return;
    }
    let Some(ctx) = Ctx::get() else { return };
    let before = private_bytes();
    let page = ctx.current_page().kind();
    ctx.covers.let_go();
    crate::pages::content::release_other_pages(Some(page));
    crate::pages::content::release_active_page_off_gpu(page);
    crate::queue_panel::release_covers(&ctx);
    crate::sidebar::release_covers(&ctx);
    crate::pages::now_playing::release_memory(&ctx);
    crate::pages::explore::release_memory(&ctx);
    crate::lyrics::release_memory(&ctx);
    crate::fonts::let_go(&ctx);
    ctx.send(crate::controller::Action::TrimMemory);
    if let Some(ui) = ctx.window() {
        // Re-evaluate every `ImageItem` and `ClippedImage` source binding across the item tree
        // (including `visible: false` items and cleared cards/rows) before dropping the GPU
        // surface or compacting heaps, so Slint drops stale `SharedPixelBuffer`s and GPU `Cover`
        // handles instead of retaining them (or reading cleared covers back from VRAM).
        flush_stale_images(ui.window());
        if crate::app::gpu_may_draw() {
            i_slint_renderer_skia::drop_gpu_on_next_zero_resize();
            release_drawing(ui.window());
            i_slint_renderer_skia::discard_prepared_gpu();
            gpu_went(true);
        }
    }
    // D3D12 releases its driver heaps asynchronously ~7-10 s after device drop, and
    // `Action::TrimMemory` runs asynchronously on the controller thread; run a single-shot
    // follow-up heap compaction once that settles if the window is still hidden.
    let compact_delay = if crate::app::gpu_may_draw() {
        COMPACT_AFTER_GPU_DROP
    } else {
        COMPACT_AFTER_TRIM
    };
    COMPACT_TIMER.with(|t| {
        t.start(TimerMode::SingleShot, compact_delay, || {
            if is_hidden() {
                compact_heaps();
            }
        });
    });
    compact_heaps();
    log!(
        "window still shows nothing: private {:.0} MB, {:.0} MB after letting go of what was kept for a restore",
        mb(before),
        mb(private_bytes())
    );
}

/// Now playing, its full lyrics view or immersive mode opened or closed (`Frame.view-changed`):
/// a GPU window's memory is compacted once the switch settles, in the next frame, asked for
/// here. A later switch puts it off again; a hidden window lets go of more anyway (`hidden`).
pub fn view_changed() {
    if !crate::app::gpu_may_draw() {
        return;
    }
    VIEW_TIMER.with(|t| {
        t.start(TimerMode::SingleShot, COMPACT_AFTER_VIEW, || {
            if is_hidden() {
                return;
            }
            #[cfg(feature = "gpu")]
            i_slint_renderer_skia::wgpu_30_surface::compact_soon();
            if let Some(ui) = Ctx::get().and_then(|ctx| ctx.window()) {
                ui.window().request_redraw();
            }
        });
    });
}

/// The GPU surface and device went while hidden (`true`), or a new hide starts (`false`).
fn gpu_went(went: bool) {
    DEVICE_GONE.set(went);
    GROUND_DUE.set(went);
}

/// Called when a live GPU surface has been created (`app::drawn_with`): clears `DEVICE_GONE` so a
/// later `restoring()` cannot spawn an orphaned background `prepare_gpu()` beside the live device.
pub fn gpu_rebuilt() {
    DEVICE_GONE.set(false);
}

/// Whether the GPU device went and isn't being made again yet; asked once.
fn device_due() -> bool {
    DEVICE_GONE.replace(false)
}

/// Whether the GPU surface went and the window back on screen isn't painted yet; asked once.
fn ground_due() -> bool {
    GROUND_DUE.replace(false)
}

/// The window is on its way back on screen: a GPU device let go of while it was hidden starts
/// being made again on the renderer's own thread (`prepare_gpu`), once, while the UI thread
/// gets on with the restore; the surface `resume_drawing` makes takes it.
pub fn restoring() {
    if device_due() {
        i_slint_renderer_skia::warm_visual_effects(
            crate::pages::settings::frosted_glass() || crate::pages::settings::lyrics_effects(),
        );
        i_slint_renderer_skia::prepare_gpu();
    }
}

/// A minimised window starts coming back, from its taskbar button, Alt+Tab or the tray
/// (WM_QUERYOPEN), before Windows shows it at its size. If its GPU surface went while it was
/// hidden, Windows would show it as an empty bitmap, then its ground (`restored`), until the
/// new surface's first frame: it's cloaked instead until the GPU presents that frame in it
/// (`painting`), or `FIRST_FRAME_WAIT` has passed, when its ground shows until the frame. A
/// surface kept draws at once, and the processor's frame is drawn at the restore: neither is
/// cloaked.
pub fn restore_starts(ctx: &Ctx) {
    if !GROUND_DUE.get() || CLOAKED_SINCE.get().is_some() {
        return;
    }
    let Some(native) = ctx.native() else { return };
    if let Err(e) = native.cloak(true) {
        log!("window back after its GPU surface went: cloak: {e}");
        return;
    }
    CLOAKED_SINCE.set(Some(Instant::now()));
    UNCLOAK_TIMER.with(|t| {
        t.start(TimerMode::SingleShot, FIRST_FRAME_WAIT, || uncloak(false));
    });
}

/// Runs a paint of the main window, `paint` (its WM_PAINT, where the renderer draws and
/// presents). A paint that presented a GPU frame while the window waits cloaked for its first
/// one (`restore_starts`) shows the window with it.
pub fn painting(paint: &mut dyn FnMut()) {
    if CLOAKED_SINCE.get().is_none() {
        paint();
        return;
    }
    let before = gpu_presents();
    paint();
    if gpu_presents() > before {
        uncloak(true);
    }
}

/// The frames the GPU has presented so far, in any window.
fn gpu_presents() -> u64 {
    #[cfg(feature = "gpu")]
    return i_slint_renderer_skia::wgpu_30_surface::GPU_PRESENTS
        .load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "gpu"))]
    0
}

/// The window cloaked for its restore shows again: with its first frame (`framed`), or with its
/// ground once `FIRST_FRAME_WAIT` has passed without one.
fn uncloak(framed: bool) {
    let Some(since) = CLOAKED_SINCE.take() else {
        return;
    };
    UNCLOAK_TIMER.with(Timer::stop);
    if let Some(native) = Ctx::get().and_then(|ctx| ctx.native())
        && let Err(e) = native.cloak(false)
    {
        log!("window back after its GPU surface went: uncloak: {e}");
    }
    let ms = since.elapsed().as_secs_f64() * 1000.0;
    if framed {
        log!(
            "window back after its GPU surface went: shown with its first frame, {ms:.0} ms after the restore started"
        );
    } else {
        log!(
            "window back after its GPU surface went: no frame yet {ms:.0} ms after the restore started, shown with its ground"
        );
    }
}

/// The window is back on screen, restored from the taskbar or the tray (its WM_SIZE), before
/// its first frame. If its GPU surface went while it was hidden, Windows would show the window
/// black until the new surface's first frame: it's painted the theme's ground for that, once,
/// and the device starts (`restoring`). Cloaked meanwhile (`restore_starts`), the ground shows
/// only if that frame is late. A surface kept draws at once and needs neither. On a
/// system backdrop it's cleared instead: the GPU's frames are see-through there, composed over
/// what's painted (`backdrop::clear_under`), so a ground would stay under every frame after.
pub fn restored(ctx: &Ctx) {
    restoring();
    if !ground_due() {
        return;
    }
    let (Some(ui), Some(native)) = (ctx.window(), ctx.native()) else {
        return;
    };
    let started = Instant::now();
    let theme = ui.global::<Theme>();
    match native.paint((!theme.get_see_through()).then(|| theme.get_ground())) {
        Ok(()) => log!(
            "window back after its GPU surface went: ground painted in {:.1} ms",
            started.elapsed().as_secs_f64() * 1000.0
        ),
        Err(e) => log!("window back after its GPU surface went: ground: {e}"),
    }
}

/// Evaluates dirty `changed` handlers and every `ImageItem` / `ClippedImage` `source` binding
/// across the whole item tree, including `visible: false` and clipped subtrees.
///
/// Slint evaluates `Property<Image>` bindings lazily when painted. While the window is hidden,
/// `release_drawing`'s `PictureRecorder` pass skips `visible: false` items (such as `FieldPiece`
/// in `bottom_bar.slint` and `NowPlaying`'s backdrop once `NowPlayingData.backdrop` is cleared),
/// and `let_go_of_kept` runs after the renderer is already parked, so cleared covers would
/// otherwise stay pinned in cached `Image` property values until the window is restored.
pub(crate) fn flush_stale_images(window: &slint::Window) {
    ChangeTracker::run_change_handlers();
    let root = ItemRc::new_root(WindowInner::from_pub(window).component());
    root.visit_descendants(|item| {
        if let Some(img) = item.downcast::<ImageItem>() {
            let _ = img.as_pin_ref().source();
        } else if let Some(img) = item.downcast::<ClippedImage>() {
            let _ = img.as_pin_ref().source();
        }
        ControlFlow::<()>::Continue(())
    });
}

/// The renderer lets go of its caches and the window's pixel buffer: a zero size, which the
/// vendored skia renderer takes for that (VENDORED.md, change 5).
pub(crate) fn release_drawing(window: &slint::Window) {
    let adapter = WindowInner::from_pub(window).window_adapter();
    if let Err(e) = adapter.renderer().resize(slint::PhysicalSize::new(0, 0)) {
        log!("memory: letting the renderer go: {e}");
    }
}

/// The renderer draws again, the whole window: its size (a restore passes it too, but this
/// doesn't depend on that), then a repaint of everything.
pub(crate) fn resume_drawing(window: &slint::Window) {
    let size = window.size();
    if size.width == 0 || size.height == 0 {
        return;
    }
    let adapter = WindowInner::from_pub(window).window_adapter();
    if let Err(e) = adapter.renderer().resize(size) {
        log!("memory: drawing again: {e}");
    }
    crate::repaint::all(window);
}

/// Frames presented by the mini player's software surface
/// (`vendor/i-slint-renderer-skia`, change 73).
static MINI_PRESENTS: AtomicU64 = AtomicU64::new(0);

/// The mini player's software present counter, passed to
/// `i_slint_renderer_skia::present_counter_for_new_windows` when the mini player is created.
pub(crate) fn mini_presents() -> &'static AtomicU64 {
    &MINI_PRESENTS
}

/// Snapshot of the UI thread's CPU time and presented-frame counters at one moment.
#[derive(Clone, Copy)]
struct ActivityMark {
    at: Instant,
    /// This thread's user + kernel CPU time so far; `None` if the OS did not report it.
    cpu: Option<Duration>,
    /// Frames presented across all windows other than the mini player (GPU and software).
    other_frames: u64,
    /// Frames presented by the mini player.
    mini_frames: u64,
}

impl ActivityMark {
    fn now(at: Instant) -> Self {
        let cpu = featherplay_platform::thread::user_and_kernel_time()
            .map(|(user, kernel)| user.saturating_add(kernel));
        let other_frames = i_slint_renderer_skia::software_surface::PRESENTED_FRAMES
            .load(Ordering::Relaxed)
            .saturating_add(gpu_presents());
        let mini_frames = MINI_PRESENTS.load(Ordering::Relaxed);
        Self {
            at,
            cpu,
            other_frames,
            mini_frames,
        }
    }

    fn delta_since(self, prev: Self) -> ActivityDelta {
        let other = self.other_frames.saturating_sub(prev.other_frames);
        let mini = self.mini_frames.saturating_sub(prev.mini_frames);
        ActivityDelta {
            wall: self.at.saturating_duration_since(prev.at),
            cpu: self
                .cpu
                .zip(prev.cpu)
                .map(|(now, before)| now.saturating_sub(before)),
            total_frames: other.saturating_add(mini),
            mini_frames: mini,
        }
    }
}

/// UI-thread CPU and presented frames between two `ActivityMark`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActivityDelta {
    wall: Duration,
    cpu: Option<Duration>,
    total_frames: u64,
    mini_frames: u64,
}

/// Formats the once-a-minute `memory:` log line. `activity` is `None` on the first line after
/// playback starts or resumes, so it never mixes idle or paused time into a playing window.
fn format_tick(
    private: u64,
    covers: u64,
    hidden: bool,
    activity: Option<ActivityDelta>,
    mini_open: bool,
) -> String {
    let mut line = format!(
        "memory: private {:.0} MB, decoded covers cached {:.1} MB{}",
        mb(private),
        mb(covers),
        if hidden { ", window hidden" } else { "" }
    );
    if let Some(delta) = activity {
        line.push_str("; ");
        if let Some(cpu) = delta.cpu {
            let ms = cpu.as_secs_f64() * 1000.0;
            let pct = if delta.wall.is_zero() {
                0.0
            } else {
                (cpu.as_secs_f64() / delta.wall.as_secs_f64()) * 100.0
            };
            let _ = write!(line, "UI thread {ms:.0} ms CPU ({pct:.1} %), ");
        }
        let unit = if delta.total_frames == 1 {
            "frame"
        } else {
            "frames"
        };
        let _ = write!(line, "{} {unit}", delta.total_frames);
        if delta.mini_frames > 0 || mini_open {
            let _ = write!(line, " (mini player {})", delta.mini_frames);
        }
    }
    line
}

/// Sound plays (`true`) or stopped: the memory log's timer runs only while it plays, shown or
/// not, and the covered window's watcher watches only then (`cover::sound`). The first line
/// comes as sound starts, if a minute has passed since the last.
pub fn playing(on: bool) {
    crate::cover::sound(on);
    LOG_TIMER.with(|timer| {
        if !on {
            timer.stop();
            MARK.set(None);
            return;
        }
        if timer.running() {
            return;
        }
        if let Some(ctx) = Ctx::get() {
            tick(&ctx);
        }
        // If `tick` skipped because the last line was under a minute ago, take a fresh mark here
        // so the timer's next tick measures only continuous playback since resuming.
        if MARK.get().is_none() {
            MARK.set(Some(ActivityMark::now(Instant::now())));
        }
        timer.start(TimerMode::Repeated, EVERY, || {
            if let Some(ctx) = Ctx::get() {
                tick(&ctx);
            }
        });
    });
}

/// Logs the private bytes, UI-thread CPU time and presented frames, once a minute at most.
fn tick(ctx: &Ctx) {
    let now = Instant::now();
    let due = LOGGED.get().is_none_or(|t| now.duration_since(t) >= EVERY);
    if !due {
        return;
    }
    LOGGED.set(Some(now));
    let current = ActivityMark::now(now);
    let activity = MARK
        .replace(Some(current))
        .map(|prev| current.delta_since(prev));
    let line = format_tick(
        private_bytes(),
        ctx.covers.cached_bytes() as u64,
        is_hidden(),
        activity,
        crate::mini::is_open(),
    );
    log!("{line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restore_after_the_gpu_went_makes_its_device_and_paints_the_ground_once() {
        gpu_went(true);
        assert!(device_due(), "the device is made again");
        assert!(!device_due(), "once");
        assert!(ground_due(), "the ground is painted");
        assert!(!ground_due(), "once");
        // Hidden again before a restore asked: a new hide owes nothing until its own letting go.
        gpu_went(true);
        gpu_went(false);
        assert!(!device_due());
        assert!(!ground_due());
        // If a live GPU surface was already rebuilt before `restoring()`, `device_due()` is cleared.
        gpu_went(true);
        gpu_rebuilt();
        assert!(!device_due());
        assert!(ground_due());
    }

    #[test]
    fn activity_delta_and_log_line_formatting() {
        let mb_bytes = |n: u64| n * 1024 * 1024;
        let t0 = Instant::now();
        let prev = ActivityMark {
            at: t0,
            cpu: Some(Duration::from_millis(1_000)),
            other_frames: 100,
            mini_frames: 10,
        };
        let curr = ActivityMark {
            at: t0 + Duration::from_secs(60),
            cpu: Some(Duration::from_millis(1_412)),
            other_frames: 140,
            mini_frames: 1_800,
        };
        let delta = curr.delta_since(prev);
        assert_eq!(
            delta,
            ActivityDelta {
                wall: Duration::from_secs(60),
                cpu: Some(Duration::from_millis(412)),
                total_frames: 1_830,
                mini_frames: 1_790,
            }
        );

        // First line after start/resume omits CPU and frames.
        assert_eq!(
            format_tick(mb_bytes(54), 0, true, None, false),
            "memory: private 54 MB, decoded covers cached 0.0 MB, window hidden"
        );
        // Hidden window with mini player drawing.
        assert_eq!(
            format_tick(mb_bytes(54), 0, true, Some(delta), false),
            "memory: private 54 MB, decoded covers cached 0.0 MB, window hidden; UI thread 412 ms CPU (0.7 %), 1830 frames (mini player 1790)"
        );
        // Shown window, no mini player activity, singular frame.
        assert_eq!(
            format_tick(
                mb_bytes(120),
                512 * 1024,
                false,
                Some(ActivityDelta {
                    wall: Duration::from_secs(60),
                    cpu: Some(Duration::from_millis(30_000)),
                    total_frames: 1,
                    mini_frames: 0,
                }),
                false,
            ),
            "memory: private 120 MB, decoded covers cached 0.5 MB; UI thread 30000 ms CPU (50.0 %), 1 frame"
        );
        // Mini player open with 0 frames still names it; zero wall time never divides by zero.
        assert_eq!(
            format_tick(
                mb_bytes(54),
                0,
                true,
                Some(ActivityDelta {
                    wall: Duration::ZERO,
                    cpu: Some(Duration::from_millis(16)),
                    total_frames: 0,
                    mini_frames: 0,
                }),
                true,
            ),
            "memory: private 54 MB, decoded covers cached 0.0 MB, window hidden; UI thread 16 ms CPU (0.0 %), 0 frames (mini player 0)"
        );
        // Missing CPU time still logs frames without fabricating 0 ms CPU.
        let no_cpu = ActivityMark { cpu: None, ..curr }.delta_since(prev);
        assert_eq!(no_cpu.cpu, None);
        assert_eq!(
            format_tick(mb_bytes(54), 0, false, Some(no_cpu), false),
            "memory: private 54 MB, decoded covers cached 0.0 MB; 1830 frames (mini player 1790)"
        );
    }
}
