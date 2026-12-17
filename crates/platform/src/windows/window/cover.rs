//! Whether a window is wholly covered by other windows (`watch_cover`). Windows says nothing
//! of it to a window (DWM keeps drawing each one into its own surface, and winit sends no
//! `Occluded` here), so it's worked out the way browsers do: the windows above it in the
//! z-order, those that are shown and opaque, cut out of its frame, and nothing left of it.
//!
//! The work runs on a thread of its own: the system's window events (another window moved,
//! shown, hidden, brought forward, minimised, cloaked) wake that thread, not the app's, and
//! a burst of them (a window dragged over this one) is looked at once per `SETTLE`. A window
//! counted as covering must be sure to: shown, not minimised or cloaked (on another virtual
//! desktop), not see-through (a layered window short of fully opaque, a click-through one, a
//! tool window such as Alt+Tab's, the taskbar apart), and with no shape but a rectangle.
//! Anything else counts as letting the window show, so at worst it goes on drawing.

use std::sync::mpsc;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{COMPLEXREGION, GetWindowRgnBox, SIMPLEREGION};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_REORDER,
    EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MOVESIZESTART, GA_ROOT, GW_HWNDNEXT, GWL_EXSTYLE,
    GetAncestor, GetClassNameW, GetLayeredWindowAttributes, GetMessageW, GetSystemMetrics,
    GetTopWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindow, IsWindowVisible,
    KillTimer, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, LWA_COLORKEY, MSG, OBJID_WINDOW,
    PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetTimer, WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WM_APP,
    WM_QUIT, WM_TIMER, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

use super::Handle;

/// How long after a window event the windows are looked at, so a burst of them (a window
/// dragged across the screen sends one a frame) costs one look.
const SETTLE_MS: u32 = 60;
/// The watcher's message: start (`wparam` 1) or stop (0) watching.
const WATCH: u32 = WM_APP + 1;
/// More pieces than this left of the window and it counts as showing: a window cut by many
/// others into slivers is rare, and the look stays bounded.
const MOST_PIECES: usize = 256;

/// A window's watcher (`watch_cover`), on a thread of its own until this is dropped.
pub struct CoverWatch {
    thread: u32,
}

impl CoverWatch {
    /// Starts watching (`true`): the windows are looked at now and after each window event,
    /// and `changed` hears each change. Or stops (`false`): the window counts as showing again,
    /// and `changed(false)` comes if it was covered. Nothing wakes the watcher while it's off.
    pub fn watch(&self, on: bool) {
        // SAFETY: a thread id this watcher started, with a message queue (made before
        // `watch_cover` returned); no pointers are passed.
        let _ =
            unsafe { PostThreadMessageW(self.thread, WATCH, WPARAM(usize::from(on)), LPARAM(0)) };
    }
}

impl Drop for CoverWatch {
    fn drop(&mut self) {
        // SAFETY: as in `watch`.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

/// Watches whether window `h` is wholly covered by others: `changed(true)` when it becomes so
/// and `changed(false)` when any of it shows again, called on the watcher's thread. Starts
/// stopped (`CoverWatch::watch`).
pub fn watch_cover(
    h: Handle,
    changed: impl Fn(bool) + Send + 'static,
) -> Result<CoverWatch, String> {
    let target = h.0;
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("featherplay-cover".into())
        .spawn(move || {
            // The thread's message queue, made before its id is handed out, so a message
            // posted to it right away isn't lost.
            let mut msg = MSG::default();
            // SAFETY: a MSG to fill; no window.
            let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
            // SAFETY: no arguments.
            let _ = tx.send(unsafe { GetCurrentThreadId() });
            run(HWND(target as *mut _), &changed);
        })
        .map_err(|e| e.to_string())?;
    let thread = rx.recv().map_err(|e| e.to_string())?;
    Ok(CoverWatch { thread })
}

thread_local! {
    /// The watcher thread's own: the timer of the look a window event asked for, 0 for none.
    /// Set from the event's callback, which runs inside `GetMessageW` without it returning.
    static LOOK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The watcher's loop: hooks while watching, a look `SETTLE_MS` after the first event of a
/// burst, `changed` on each change.
fn run(target: HWND, changed: &dyn Fn(bool)) {
    let mut hooks: Vec<HWINEVENTHOOK> = Vec::new();
    let mut covered = false;
    let report = |now: bool, covered: &mut bool| {
        if now != *covered {
            *covered = now;
            changed(now);
        }
    };
    let mut msg = MSG::default();
    // SAFETY: a MSG to fill, on this thread's own queue.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        match msg.message {
            WATCH if msg.wParam.0 != 0 => {
                if hooks.is_empty() {
                    hooks = hook();
                }
                report(is_covered(target), &mut covered);
            }
            WATCH => {
                unhook(&mut hooks);
                end_look();
                report(false, &mut covered);
            }
            WM_TIMER if msg.wParam.0 != 0 && msg.wParam.0 == LOOK.get() => {
                end_look();
                if !hooks.is_empty() {
                    report(is_covered(target), &mut covered);
                }
            }
            _ => {}
        }
    }
    unhook(&mut hooks);
}

/// Stops the timer of a look asked for, if any.
fn end_look() {
    let timer = LOOK.replace(0);
    if timer != 0 {
        // SAFETY: a thread timer `stirred` set on this thread.
        let _ = unsafe { KillTimer(None, timer) };
    }
}

/// The window events that can change what covers what, out of context: they come to this
/// thread's queue, from every process.
fn hook() -> Vec<HWINEVENTHOOK> {
    [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        // Move and size start and end, the menus and dialogs between, minimise and restore.
        (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH),
        // Destroyed, shown, hidden, reordered.
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_REORDER),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ]
    .into_iter()
    .filter_map(|(min, max)| {
        // SAFETY: a callback with the WINEVENTPROC signature, for every process and thread.
        let hook =
            unsafe { SetWinEventHook(min, max, None, Some(stirred), 0, 0, WINEVENT_OUTOFCONTEXT) };
        (!hook.is_invalid()).then_some(hook)
    })
    .collect()
}

fn unhook(hooks: &mut Vec<HWINEVENTHOOK>) {
    for hook in hooks.drain(..) {
        // SAFETY: a hook `hook` set on this thread.
        let _ = unsafe { UnhookWinEvent(hook) };
    }
}

/// A window event: only a top-level window's own (not the cursor's, a caret's or a control's)
/// stirs the watcher; the desktop switch has no window.
unsafe extern "system" fn stirred(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    let window_itself = object == OBJID_WINDOW.0 && child == 0;
    // A window that's gone by the time its event comes (the events come late, and a closed
    // window sends its hide and destroy as it goes) may have been the one covering this:
    // it's looked at too, as its ancestors can't be asked for.
    // SAFETY: handle-only calls; a stale one reads as no ancestor and no window.
    let top_level = !hwnd.is_invalid()
        && (unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd
            || !unsafe { IsWindow(Some(hwnd)) }.as_bool());
    if (event == EVENT_SYSTEM_DESKTOPSWITCH || (window_itself && top_level)) && LOOK.get() == 0 {
        // SAFETY: a thread timer (no window, no callback): its WM_TIMER comes to `run`'s loop.
        LOOK.set(unsafe { SetTimer(None, 0, SETTLE_MS, None) });
    }
}

/// Whether `target` is shown and wholly covered: cloaked (on another virtual desktop), or the
/// opaque windows above it cover what of it is on the screens.
fn is_covered(target: HWND) -> bool {
    // SAFETY: handle-only calls; a stale handle reads as not shown.
    if !unsafe { IsWindowVisible(target) }.as_bool() || unsafe { IsIconic(target) }.as_bool() {
        return false;
    }
    if cloaked(target) {
        return true;
    }
    let Some(frame) = bounds(target).and_then(|r| r.within(screens())) else {
        return false;
    };
    let mut above = Vec::new();
    // SAFETY: handle-only calls walking this desktop's z-order from the top.
    let mut h = unsafe { GetTopWindow(None) }.ok();
    while let Some(w) = h {
        if w == target {
            return covered_by(frame, &above);
        }
        if let Some(r) = opaque_bounds(w) {
            above.push(r);
        }
        // SAFETY: as above.
        h = unsafe { GetWindow(w, GW_HWNDNEXT) }.ok();
    }
    // Not found in the z-order (gone, or another desktop's): not known to be covered.
    false
}

/// Window `h`'s bounds if it's shown, opaque and rectangular (see the module's note).
fn opaque_bounds(h: HWND) -> Option<Rect> {
    // SAFETY: handle-only calls; a stale handle reads as not shown.
    if !unsafe { IsWindowVisible(h) }.as_bool() || unsafe { IsIconic(h) }.as_bool() {
        return None;
    }
    // SAFETY: as above.
    let ex = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32);
    if ex.contains(WS_EX_TRANSPARENT) || (ex.contains(WS_EX_TOOLWINDOW) && !taskbar(h)) {
        return None;
    }
    if ex.contains(WS_EX_LAYERED) {
        let (mut alpha, mut flags) = (0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        // SAFETY: out pointers to locals; it fails for a window drawn with
        // UpdateLayeredWindow (alpha per pixel), which then counts as see-through.
        let read =
            unsafe { GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)) };
        if read.is_err()
            || !flags.contains(LWA_ALPHA)
            || alpha != 255
            || flags.contains(LWA_COLORKEY)
        {
            return None;
        }
    }
    if cloaked(h) {
        return None;
    }
    let frame = bounds(h)?;
    let mut shape = RECT::default();
    // SAFETY: a RECT to fill; a window with no region of its own answers ERROR.
    match unsafe { GetWindowRgnBox(h, &mut shape) } {
        COMPLEXREGION => None,
        SIMPLEREGION => {
            // The region is in the window's own coordinates, from its top left corner.
            let mut at = RECT::default();
            // SAFETY: a RECT to fill.
            unsafe { GetWindowRect(h, &mut at) }.ok()?;
            Rect::new(
                at.left.saturating_add(shape.left),
                at.top.saturating_add(shape.top),
                at.left.saturating_add(shape.right),
                at.top.saturating_add(shape.bottom),
            )?
            .within(frame)
        }
        _ => Some(frame),
    }
}

/// Whether tool window `h` is a taskbar, which covers its strip of the screen.
fn taskbar(h: HWND) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: a buffer of its length to fill.
    let n = unsafe { GetClassNameW(h, &mut name) }.max(0) as usize;
    let name = String::from_utf16_lossy(&name[..n.min(name.len())]);
    name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd"
}

/// Whether DWM hides window `h` (another virtual desktop's, or an app's suspended frame).
fn cloaked(h: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: a u32 of the attribute's size to fill.
    let read = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    read.is_ok() && cloaked != 0
}

/// Window `h`'s visible frame on screen, in physical pixels: DWM's, without the invisible
/// resize borders, else its window rectangle.
fn bounds(h: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    // SAFETY: a RECT of the attribute's size to fill.
    let dwm = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
    };
    // SAFETY: a RECT to fill.
    if dwm.is_err() && unsafe { GetWindowRect(h, &mut r) }.is_err() {
        return None;
    }
    Rect::new(r.left, r.top, r.right, r.bottom)
}

/// The rectangle around every screen.
fn screens() -> Rect {
    // SAFETY: metrics-only calls.
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    Rect::new(x, y, x.saturating_add(w), y.saturating_add(h)).unwrap_or(Rect {
        left: i32::MIN,
        top: i32::MIN,
        right: i32::MAX,
        bottom: i32::MAX,
    })
}

/// A rectangle with some area: `left` < `right`, `top` < `bottom`, the far edges outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn new(left: i32, top: i32, right: i32, bottom: i32) -> Option<Rect> {
        (left < right && top < bottom).then_some(Rect {
            left,
            top,
            right,
            bottom,
        })
    }

    /// The part inside `outer`, if any.
    fn within(self, outer: Rect) -> Option<Rect> {
        Rect::new(
            self.left.max(outer.left),
            self.top.max(outer.top),
            self.right.min(outer.right),
            self.bottom.min(outer.bottom),
        )
    }

    /// What's left of this one with `cut` taken out: up to four pieces (the bands above and
    /// below it, and the parts left and right of it between them).
    fn minus(self, cut: Rect, out: &mut Vec<Rect>) {
        let Some(hole) = cut.within(self) else {
            out.push(self);
            return;
        };
        out.extend(Rect::new(self.left, self.top, self.right, hole.top));
        out.extend(Rect::new(self.left, hole.bottom, self.right, self.bottom));
        out.extend(Rect::new(self.left, hole.top, hole.left, hole.bottom));
        out.extend(Rect::new(hole.right, hole.top, self.right, hole.bottom));
    }
}

/// Whether the rectangles in `above` together cover all of `frame`. Past `MOST_PIECES` pieces
/// left over, it answers no.
fn covered_by(frame: Rect, above: &[Rect]) -> bool {
    let mut left = vec![frame];
    let mut next = Vec::new();
    for &cut in above {
        next.clear();
        for piece in &left {
            piece.minus(cut, &mut next);
        }
        std::mem::swap(&mut left, &mut next);
        if left.is_empty() {
            return true;
        }
        if left.len() > MOST_PIECES {
            return false;
        }
    }
    left.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect::new(left, top, right, bottom).expect("a rectangle")
    }

    #[test]
    fn a_frame_is_covered_only_when_nothing_of_it_is_left() {
        let frame = r(0, 0, 100, 80);
        assert!(!covered_by(frame, &[]));
        assert!(covered_by(frame, &[r(-10, -10, 200, 200)]));
        assert!(covered_by(frame, &[frame]));
        // Two halves meeting edge to edge.
        assert!(covered_by(frame, &[r(0, 0, 50, 80), r(50, 0, 100, 80)]));
        // A one-pixel column left between them.
        assert!(!covered_by(frame, &[r(0, 0, 50, 80), r(51, 0, 100, 80)]));
        // A window beside it, not over it.
        assert!(!covered_by(frame, &[r(100, 0, 200, 80)]));
        // Four windows round a hole in the middle, then one over the hole.
        let ring = [
            r(0, 0, 100, 30),
            r(0, 50, 100, 80),
            r(0, 30, 40, 50),
            r(60, 30, 100, 50),
        ];
        assert!(!covered_by(frame, &ring));
        let mut closed = ring.to_vec();
        closed.push(r(39, 29, 61, 51));
        assert!(covered_by(frame, &closed));
    }

    #[test]
    fn a_rectangle_needs_area_and_the_screens_clip_it() {
        assert_eq!(Rect::new(5, 5, 5, 10), None);
        assert_eq!(Rect::new(5, 10, 6, 10), None);
        let screen = r(0, 0, 3840, 2160);
        assert_eq!(
            r(-100, 2000, 200, 2300).within(screen),
            Some(r(0, 2000, 200, 2160))
        );
        assert_eq!(r(3840, 0, 4000, 10).within(screen), None);
    }

    /// The pixels of `frame` none of `above` covers, counted one by one.
    fn uncovered_pixels(frame: Rect, above: &[Rect]) -> usize {
        let inside =
            |c: &Rect, x: i32, y: i32| x >= c.left && x < c.right && y >= c.top && y < c.bottom;
        (frame.top..frame.bottom)
            .flat_map(|y| (frame.left..frame.right).map(move |x| (x, y)))
            .filter(|&(x, y)| !above.iter().any(|c| inside(c, x, y)))
            .count()
    }

    fn small_rect() -> impl Strategy<Value = Rect> {
        (0i32..24, 0i32..24, 1i32..24, 1i32..24).prop_map(|(x, y, w, h)| r(x, y, x + w, y + h))
    }

    proptest! {
        /// Taking rectangles out piece by piece answers as counting every pixel does.
        #[test]
        fn covered_by_agrees_with_counting_pixels(
            frame in small_rect(),
            above in proptest::collection::vec(small_rect(), 0..8),
        ) {
            prop_assert_eq!(covered_by(frame, &above), uncovered_pixels(frame, &above) == 0);
        }

        /// The pieces left after a cut are inside the rectangle, apart, and hold exactly its
        /// pixels the cut doesn't.
        #[test]
        fn minus_leaves_exactly_the_uncut_pixels(a in small_rect(), cut in small_rect()) {
            let mut pieces = Vec::new();
            a.minus(cut, &mut pieces);
            let area = |p: &Rect| ((p.right - p.left) * (p.bottom - p.top)) as usize;
            prop_assert_eq!(pieces.iter().map(area).sum::<usize>(), uncovered_pixels(a, &[cut]));
            for p in &pieces {
                prop_assert_eq!(p.within(a), Some(*p));
                prop_assert_eq!(p.within(cut), None);
            }
        }
    }
}
