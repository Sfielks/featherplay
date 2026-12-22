//! The end of the session: `SIGTERM` (what the desktop, systemd or `kill` sends to end a
//! program) and `SIGHUP` (its terminal or session went away) ask the app to close, as
//! Windows' end-of-session messages do, so the session is saved first. A second signal
//! ends the process at once. Ctrl+C (`SIGINT`) is the controller's own.
//!
//! A second launch's request to show the window comes through the single-instance socket,
//! which `listen` opens (`instance::serve`), as Windows answers it from its end-session window.

use std::io::Read;
use std::os::fd::IntoRawFd;
use std::sync::atomic::{AtomicI32, Ordering};

pub use crate::common::session_end::*;

/// The pipe's write end, or -1 before setup and once a signal has claimed it.
static WAKE: AtomicI32 = AtomicI32::new(-1);

const SIGNALS: [libc::c_int; 2] = [libc::SIGTERM, libc::SIGHUP];

extern "C" fn on_signal(_signal: libc::c_int) {
    let fd = WAKE.swap(-1, Ordering::Relaxed);
    if fd >= 0 {
        let byte = 1u8;
        // SAFETY: the swap transfers sole ownership of the writer. Both calls are
        // async-signal-safe. One byte always fits and wakes the reader even if a
        // child has inherited the pipe before exec. EOF covers a failed write.
        unsafe {
            libc::write(fd, (&raw const byte).cast(), 1);
            libc::close(fd);
        }
    }
}

/// Keep both descriptors alive until the first signal or a failed setup. Dropping
/// the thread closure also rolls back setup when the OS cannot start a thread.
struct Listener {
    read: std::io::PipeReader,
    previous: Vec<(libc::c_int, libc::sigaction)>,
    signalled: bool,
}

impl Drop for Listener {
    fn drop(&mut self) {
        if self.signalled {
            // From here a second signal ends the process.
            for signal in SIGNALS {
                let _ = set_handler(signal, libc::SIG_DFL);
            }
            return;
        }
        for (signal, old) in &self.previous {
            // SAFETY: restore the action returned for this signal during setup.
            unsafe { libc::sigaction(*signal, old, std::ptr::null_mut()) };
        }
        let fd = WAKE.swap(-1, Ordering::Relaxed);
        if fd >= 0 {
            // SAFETY: the swap returns ownership of the writer if no signal took it.
            unsafe { libc::close(fd) };
        } else {
            // Keep the reader alive for a signal already writing during setup.
            let _ = self.read.read_exact(&mut [0]);
        }
    }
}

/// Calls `on_end` (once, on a thread of its own) when the process gets `SIGTERM` or
/// `SIGHUP`, and answers a second launch's request to show the window with `show`.
pub fn listen(on_end: impl FnOnce() + Send + 'static, show: Option<Show>) -> Result<(), String> {
    let (read, write) = std::io::pipe().map_err(|e| format!("session end: pipe: {e}"))?;
    let mut listener = Listener {
        read,
        previous: Vec::with_capacity(SIGNALS.len()),
        signalled: false,
    };
    WAKE.store(write.into_raw_fd(), Ordering::Relaxed);
    for signal in SIGNALS {
        let old = set_handler(signal, on_signal as *const () as libc::sighandler_t)
            .map_err(|e| format!("session end: signal {signal}: {e}"))?;
        listener.previous.push((signal, old));
    }
    std::thread::Builder::new()
        .name("featherplay-session-end".into())
        .spawn(move || {
            let result = listener.read.read_exact(&mut [0]);
            if result.is_ok()
                || result.is_err_and(|e| e.kind() == std::io::ErrorKind::UnexpectedEof)
            {
                listener.signalled = true;
                drop(listener);
                on_end();
            }
        })
        .map_err(|e| format!("session end: thread: {e}"))?;
    show.map_or(Ok(()), crate::instance::serve)
}

fn set_handler(
    signal: libc::c_int,
    handler: libc::sighandler_t,
) -> std::io::Result<libc::sigaction> {
    // SAFETY: an all-zero `sigaction` is a valid value (no flags, an empty mask) before the
    // fields are set.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = handler;
    action.sa_flags = libc::SA_RESTART;
    let mut old = action;
    // SAFETY: valid input and output actions. The handler only does async-signal-safe work.
    if unsafe { libc::sigaction(signal, &action, &mut old) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(old)
}

/// Nothing waits for it: the process ends when `main` returns.
pub fn saved() {}
