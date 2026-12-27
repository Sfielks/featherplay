use super::Handle;
use std::cell::Cell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{RDW_INVALIDATE, RDW_NOCHILDREN, RDW_UPDATENOW, RedrawWindow},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass},
        WindowsAndMessaging::{
            IsIconic, IsWindowVisible, NCCALCSIZE_PARAMS, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
            WM_NCCALCSIZE, WM_NCDESTROY,
        },
    },
};
const JUMP: usize = 0xfea7_0019;

thread_local! {
    static PROPOSED: Cell<Option<(Handle, u32, u32)>> = const { Cell::new(None) };
}

/// Only set on the window thread during the synchronous paint below.
pub fn proposed_size() -> Option<(Handle, u32, u32)> {
    PROPOSED.get()
}

/// Install after the title bar so its insets are included in the proposed size.
pub fn prepare_jumps(h: Handle) -> Result<(), String> {
    // SAFETY: this window belongs to the calling thread. jump_proc owns
    // the drag flag until WM_NCDESTROY.
    unsafe { super::subclass(h.hwnd(), Some(jump_proc), JUMP, Cell::new(false)) }.map(|_| ())
}

unsafe extern "system" fn jump_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: forward the original message and its arguments.
    let default = || unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    let drag = data as *mut Cell<bool>;
    match msg {
        // SAFETY: remove the subclass before freeing its one drag flag.
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(jump_proc), JUMP);
            drop(Box::from_raw(drag));
        },
        // SAFETY: the flag is live on entry. Never borrow it across dispatch.
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => unsafe { (*drag).set(msg == WM_ENTERSIZEMOVE) },
        WM_NCCALCSIZE if wp.0 != 0 && lp.0 != 0 && PROPOSED.get().is_none() => {
            // SAFETY: read the live flag and HWND before forwarding. With
            // wParam true, lParam points to NCCALCSIZE_PARAMS for this call.
            if unsafe {
                (*drag).get() || IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool()
            } {
                return default();
            }
            let p = lp.0 as *const NCCALCSIZE_PARAMS;
            // SAFETY: rgrc[2] is the old client only on entry. After the other
            // subclasses and DefWindowProc return, rgrc[0] is the new client.
            let old = unsafe { (*p).rgrc[2] };
            let result = default();
            // SAFETY: same message, no reference held across default().
            let client = unsafe { (*p).rgrc[0] };
            if let Some((width, height)) = changed_size(old, client) {
                PROPOSED.set(Some((Handle::from_hwnd(hwnd), width, height)));
                // SAFETY: invalidate the whole client of this HWND only. A
                // deferred paint sees no proposal and uses the actual bounds.
                unsafe {
                    let _ = RedrawWindow(
                        Some(hwnd),
                        None,
                        None,
                        RDW_INVALIDATE | RDW_UPDATENOW | RDW_NOCHILDREN,
                    );
                }
                PROPOSED.set(None);
            }
            return result;
        }
        _ => {}
    }
    default()
}

fn changed_size(old: RECT, new: RECT) -> Option<(u32, u32)> {
    let size = |r: RECT| {
        (
            r.right.saturating_sub(r.left),
            r.bottom.saturating_sub(r.top),
        )
    };
    let (width, height) = size(new);
    (width > 0 && height > 0 && size(old) != (width, height))
        .then_some((width as u32, height as u32))
}

#[test]
fn the_proposed_client_changes_on_maximise_and_restore_but_not_on_move_or_minimise() {
    let old = RECT {
        left: 600,
        top: 200,
        right: 3160,
        bottom: 1918,
    };
    let full = RECT {
        right: 3840,
        bottom: 2064,
        ..RECT::default()
    };
    assert_eq!(changed_size(old, full), Some((3840, 2064)));
    assert_eq!(changed_size(full, old), Some((2560, 1718)));
    assert_eq!(
        changed_size(
            old,
            RECT {
                left: -2560,
                right: 0,
                ..old
            }
        ),
        None
    );
    assert_eq!(changed_size(old, RECT::default()), None);
}
