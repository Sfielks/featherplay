//! Whose program serves a socket.

/// The user this process runs as, to compare with a socket's peer.
pub fn own_user() -> u32 {
    // SAFETY: geteuid has no preconditions and can't fail.
    unsafe { libc::geteuid() }
}
