//! Whose program serves a pipe. Pipe names are the whole PC's, not one user's.

use std::os::windows::io::AsRawHandle;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::GetNamedPipeServerSessionId;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;

/// The Windows session this process runs in: each signed-in user has their own, and services
/// have one.
pub fn own_session() -> Option<u32> {
    let mut session = 0;
    // SAFETY: writes one u32 to `session`.
    unsafe { ProcessIdToSessionId(std::process::id(), &raw mut session) }.ok()?;
    Some(session)
}

/// The Windows session of the program that serves `pipe`, a client's end of a named pipe.
pub fn server_session(pipe: &impl AsRawHandle) -> Option<u32> {
    let mut session = 0;
    // SAFETY: `pipe` is borrowed, so its handle is live; writes one u32 to `session`.
    unsafe { GetNamedPipeServerSessionId(HANDLE(pipe.as_raw_handle()), &raw mut session) }.ok()?;
    Some(session)
}
