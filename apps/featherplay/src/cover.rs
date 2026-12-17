//! The main window wholly covered by other windows, but neither minimised nor in the tray:
//! nothing of it shows, so nothing in it moves. The visualizer's clock and its tap, the playing
//! mark's clock (`Frame.covered`) and the bar's seek line rest, and the winit backend holds the
//! window's redraws (`vendor/i-slint-backend-winit/VENDORED.md`, change 10), so what changes
//! meanwhile costs no frame. When any of it shows again, it draws once, at once, and the clocks
//! come back. Unlike a minimised window it keeps everything it drew with: being covered comes
//! and goes with every switch between windows.
//!
//! Windows says nothing of it to a window: `featherplay_platform::window::watch_cover` works it
//! out, on a thread of its own, while sound plays and the window shows (`sound`, `shown`), the
//! only time a clock runs. On X11 and macOS winit says so (`WindowEvent::Occluded`, passed on by
//! `wheel.rs`'s window event handler); Wayland tells nothing, and nothing changes there.

use std::cell::Cell;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::app::Ctx;
use crate::ui::Frame;

thread_local! {
    /// The main window is wholly covered (`set`).
    static COVERED: Cell<bool> = const { Cell::new(false) };
    /// Sound plays (`sound`).
    static SOUND: Cell<bool> = const { Cell::new(false) };
    /// The Windows watcher, made with the main window (`watch`), and whether it watches.
    #[cfg(windows)]
    static WATCH: std::cell::RefCell<Option<featherplay_platform::window::CoverWatch>> =
        const { std::cell::RefCell::new(None) };
    #[cfg(windows)]
    static WATCHING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the main window is wholly covered by other windows.
pub fn is_covered() -> bool {
    COVERED.get()
}

/// Windows: makes the main window's watcher once the window exists; it watches while sound
/// plays and the window shows.
#[cfg(windows)]
pub fn watch(handle: featherplay_platform::window::Handle) {
    let watcher = featherplay_platform::window::watch_cover(handle, |covered| {
        // On the watcher's thread: the change is made on the UI thread.
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ctx) = Ctx::get() {
                set(&ctx, covered);
            }
        });
    });
    match watcher {
        Ok(w) => {
            WATCH.with(|slot| *slot.borrow_mut() = Some(w));
            follow();
        }
        Err(e) => log!("covered window: no watcher: {e}"),
    }
}

/// Sound plays (`true`) or stopped: the watcher watches only while it plays.
pub fn sound(on: bool) {
    SOUND.set(on);
    follow();
}

/// The window was hidden (minimised or in the tray) or shows again: the watcher rests while
/// it's hidden, which stops everything itself.
pub fn shown() {
    follow();
}

/// Windows: the watcher watches while sound plays and the window shows. Stopped, it says the
/// window shows if it said covered.
fn follow() {
    #[cfg(windows)]
    {
        let on = SOUND.get() && !crate::memory::is_hidden();
        WATCH.with(|slot| {
            if let Some(w) = slot.borrow().as_ref()
                && WATCHING.replace(on) != on
            {
                w.watch(on);
            }
        });
    }
}

/// The main window became wholly covered (`true`) or shows again, from the watcher or winit.
pub fn set(ctx: &Rc<Ctx>, covered: bool) {
    if COVERED.replace(covered) == covered {
        return;
    }
    let Some(ui) = ctx.window() else { return };
    i_slint_backend_winit::set_covered(ui.window(), covered);
    ui.global::<Frame>().set_covered(covered);
    if !covered {
        // What the clocks show is brought up to date, and they run again.
        crate::bar::showing(ctx);
        crate::visualizer::showing(ctx);
    }
}
