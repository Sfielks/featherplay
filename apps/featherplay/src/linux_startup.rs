//! Check the live desktop before starting the player. Leave the actual connection
//! and GPU selection to Rune. In particular, connecting twice would consume an
//! inherited Wayland socket before Rune can use it.

use std::env;
use std::ffi::{CStr, OsStr, OsString};
use std::os::unix::fs::FileTypeExt;
use std::path::Path;

pub(crate) fn check() -> Result<(), String> {
    // The offscreen probe excludes this module at the crate root.
    let backend = env::var("RUNE_UNIX_BACKEND")
        .or_else(|_| env::var("WINIT_UNIX_BACKEND"))
        .unwrap_or_default();
    let display = env::var_os("DISPLAY").filter(|v| !v.is_empty());
    let wayland = env::var_os("WAYLAND_DISPLAY").filter(|v| !v.is_empty());
    let socket = env::var_os("WAYLAND_SOCKET").filter(|v| !v.is_empty());
    let runtime = env::var_os("XDG_RUNTIME_DIR");
    let force_x11 = backend.trim().eq_ignore_ascii_case("x11");
    let force_wayland = backend.trim().eq_ignore_ascii_case("wayland");
    let x11 = !force_wayland && display.is_some();

    // Even in auto mode an invalid inherited descriptor can have been reused
    // for the instance lock. Never let the compositor library take ownership.
    let inherited = !force_x11 && socket.is_some();
    if inherited && !socket.as_deref().is_some_and(connected_socket) {
        return Err("WAYLAND_SOCKET must name an open, connected Unix socket. Unset it and start featherplay from your desktop.".into());
    }
    let named = !inherited
        && !force_x11
        && wayland.as_deref().is_some_and(|name| {
            let Some(path) = socket_path(Path::new(name), runtime.as_deref().map(Path::new)) else {
                return false;
            };
            path.metadata()
                .is_ok_and(|info| info.file_type().is_socket())
        });
    let wl = inherited || named;
    if !wl && !x11 {
        return Err(if force_x11 {
            "X11 was selected but DISPLAY is empty. Start featherplay in an X11 session or remove the backend override."
        } else if force_wayland || wayland.is_some() {
            "No Wayland socket found. Check WAYLAND_DISPLAY and XDG_RUNTIME_DIR, or start featherplay from an X11 session with DISPLAY set and no Wayland override."
        } else {
            "Featherplay requires a Wayland or X11 desktop. Start it from a graphical session with WAYLAND_DISPLAY or DISPLAY set."
        }.into());
    }
    libraries(
        wl,
        x11,
        rune::CpuFirst::Auto.effective(),
        env::var("WGPU_ADAPTER_NAME").is_ok(),
        loadable,
    )
}

fn socket_path(name: &Path, runtime: Option<&Path>) -> Option<std::path::PathBuf> {
    if name.is_absolute() {
        Some(name.to_owned())
    } else {
        Some(runtime.filter(|dir| dir.is_absolute())?.join(name))
    }
}

fn connected_socket(value: &OsStr) -> bool {
    let Some(fd) = value
        .to_str()
        .and_then(|v| v.parse::<i32>().ok())
        .filter(|v| *v >= 0)
    else {
        return false;
    };
    // SAFETY: sockaddr_storage contains only integers and padding. Both
    // outputs have their byte capacities supplied. Neither call owns the fd.
    unsafe {
        let mut addr: libc::sockaddr_storage = std::mem::zeroed();
        let mut len = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
        let mut kind: libc::c_int = 0;
        let mut kind_len = size_of_val(&kind) as libc::socklen_t;
        libc::getpeername(fd, (&raw mut addr).cast(), &mut len) == 0
            && i32::from(addr.ss_family) == libc::AF_UNIX
            && libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_TYPE,
                (&raw mut kind).cast(),
                &mut kind_len,
            ) == 0
            && kind == libc::SOCK_STREAM
    }
}

/// Names the X authority file for the process, as the X libraries would: without `XAUTHORITY`
/// it is `$HOME/.Xauthority`. Call it before any thread starts.
///
/// Left to itself libXau writes that name to one buffer for all threads, at each connection and
/// without a lock. Rune connects to X11 from two threads at once, for the window and to ask
/// which GPU drives the screen: one could free the buffer the other wrote to, and glibc ended
/// the player ("malloc(): unaligned tcache chunk detected"), or read a half-written name and
/// be turned away by the server. With `XAUTHORITY` set it returns that and writes nothing.
pub(crate) fn name_authority_file() {
    let file = authority_file(env::var_os("XAUTHORITY"), env::var_os("HOME"));
    if let Some(file) = file {
        // SAFETY: `main` calls this first, with no other thread to read the environment.
        unsafe { env::set_var("XAUTHORITY", file) };
    }
}

/// The name to set, if none is set and there is a home.
fn authority_file(set: Option<OsString>, home: Option<OsString>) -> Option<OsString> {
    let mut file = home.filter(|_| set.is_none())?;
    file.push(if file == "/" {
        ".Xauthority"
    } else {
        "/.Xauthority"
    });
    Some(file)
}

fn loadable(name: &CStr) -> bool {
    // SAFETY: only the fixed, NUL-terminated system library names below are
    // probed. Release exactly the reference acquired here, retaining no symbols.
    unsafe {
        let handle = libc::dlopen(name.as_ptr(), libc::RTLD_LOCAL | libc::RTLD_LAZY);
        if handle.is_null() {
            return false;
        }
        libc::dlclose(handle);
        true
    }
}

fn libraries(
    wayland: bool,
    x11: bool,
    cpu: rune::CpuFirst,
    pinned: bool,
    has: impl Fn(&CStr) -> bool,
) -> Result<(), String> {
    if !has(c"libxkbcommon.so.0") && !has(c"libxkbcommon.so") {
        return Err(
            "Keyboard support requires libxkbcommon.so.0 (Debian/Ubuntu package libxkbcommon0)."
                .into(),
        );
    }
    if !(wayland && has(c"libwayland-client.so.0")
        || x11
            && (has(c"libxcb.so.1") || has(c"libxcb.so"))
            && (has(c"libxkbcommon-x11.so.0") || has(c"libxkbcommon-x11.so")))
    {
        let need = match (wayland, x11) {
            (true, true) => {
                "libwayland-client.so.0 for Wayland or libxcb.so.1 and libxkbcommon-x11.so.0 for X11"
            }
            (true, false) => "libwayland-client.so.0 (Debian/Ubuntu package libwayland-client0)",
            _ => {
                "libxcb.so.1 and libxkbcommon-x11.so.0 (Debian/Ubuntu packages libxcb1 and libxkbcommon-x11-0)"
            }
        };
        return Err(format!(
            "Could not load the desktop libraries. Install {need}."
        ));
    }
    // Automatic selection can fall back to CPU painting. Only probe the loader
    // for explicit GPU requirements. A loader alone cannot verify a driver.
    if (cpu == rune::CpuFirst::Off || (pinned && cpu != rune::CpuFirst::Only))
        && !has(c"libvulkan.so.1")
        && !has(c"libvulkan.so")
    {
        return Err("The requested GPU renderer needs a Vulkan loader and driver. Install libvulkan.so.1 and a driver, or unset WGPU_ADAPTER_NAME and RUNE_CPU_FIRST for automatic rendering.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::CpuFirst;

    #[test]
    fn absolute_wayland_paths_do_not_need_a_runtime_directory() {
        let absolute = Path::new("/run/user/1000/wayland-1");
        assert_eq!(socket_path(absolute, None).as_deref(), Some(absolute));
        assert_eq!(
            socket_path(Path::new("wayland-1"), absolute.parent()).as_deref(),
            Some(absolute)
        );
        assert!(socket_path(Path::new("wayland-1"), Some(Path::new("."))).is_none());
    }

    #[test]
    fn malformed_inherited_descriptors_are_rejected() {
        for invalid in ["", "-1", "3extra", "2147483648"] {
            assert!(!connected_socket(OsStr::new(invalid)));
        }
    }

    #[test]
    fn the_authority_file_is_named_as_libxau_would() {
        let named = |set: Option<&str>, home: Option<&str>| {
            authority_file(set.map(Into::into), home.map(Into::into))
        };
        let default = Some("/home/ada/.Xauthority".into());
        assert_eq!(named(None, Some("/home/ada")), default);
        assert_eq!(named(None, Some("/")), Some("/.Xauthority".into()));
        assert_eq!(named(None, None), None);
        // One that is set stays, an empty one too.
        for set in ["/run/user/1000/gdm/Xauthority", ""] {
            assert_eq!(named(Some(set), Some("/home/ada")), None);
        }
    }

    #[test]
    fn automatic_selection_accepts_either_backend_without_vulkan() {
        for wl in [false, true] {
            for x11 in [false, true] {
                for wl_lib in [false, true] {
                    for x11_lib in [false, true] {
                        let has = |name: &CStr| {
                            name == c"libxkbcommon.so.0"
                                || name == c"libxcb.so.1"
                                || (wl_lib && name == c"libwayland-client.so.0")
                                || (x11_lib && name == c"libxkbcommon-x11.so.0")
                        };
                        assert_eq!(
                            libraries(wl, x11, CpuFirst::Auto, false, has).is_ok(),
                            (wl && wl_lib) || (x11 && x11_lib)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn explicit_gpu_requires_the_loader() {
        let missing_gpu = |name: &CStr| !name.to_bytes().starts_with(b"libvulkan");
        for (cpu, pinned) in [(CpuFirst::Off, false), (CpuFirst::Auto, true)] {
            assert!(
                libraries(true, false, cpu, pinned, missing_gpu)
                    .unwrap_err()
                    .contains("Vulkan")
            );
        }
    }
}
