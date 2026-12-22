//! One featherplay per home: a lock file that a second launch finds held, and a Unix socket
//! it asks the running one to show its window through. The app's `instance::start` runs them
//! first in a windowed run, before any window, tray icon, hotkey or store.
//!
//! Both live in `XDG_RUNTIME_DIR` (the user's own, mode 0700, emptied at logout); without it,
//! in a folder of the user's own under the temporary folder. One pair per home, as on Windows:
//! a run with `FEATHERPLAY_HOME` set derives its names from that home.
//!
//! The guard is an exclusive `flock` on `featherplay-<key>.lock`. The kernel lets go of it
//! when the process ends, however it ends, so a crashed first instance never blocks the next
//! launch (Windows' abandoned mutex). The socket, `featherplay-<key>.sock`, is made by
//! `session_end::listen` (the place Windows answers a second launch from); a file left by a
//! crash refuses connections, so `listen` replaces it.
//!
//! The second launch writes `show` (`find` for the quick search, `join` and a room code's
//! number for a join link: `common::instance::request`) and reads one byte: 1 once the first
//! has asked its window to show, 0 if it's closing. The window then shows and asks for the
//! focus, which X11 gives; Wayland lets the compositor decide, and most only mark the window
//! as wanting attention.

use std::path::PathBuf;

#[path = "../unix_instance.rs"]
mod unix;
pub use unix::*;

/// `XDG_RUNTIME_DIR` when it's set to an absolute path; else `featherplay-<uid>` in the
/// temporary folder, which the guard makes the user's own.
fn runtime_dir() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir,
        _ => {
            // SAFETY: getuid has no preconditions and can't fail.
            let uid = unsafe { libc::getuid() };
            std::env::temp_dir().join(format!("featherplay-{uid}"))
        }
    }
}
