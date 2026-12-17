//! The app's identity. On Linux the desktop entry comes with the .tar.gz and the packages
//! (`packaging/linux/`), or the AppImage writes it when the user asks (`app_menu`), so the
//! app registers nothing at startup: `register` and `unregister` say so. `desktop_entry`
//! names the entry to the desktop (MPRIS, notifications).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub use crate::common::identity::*;

/// Why registering fails here.
const NOT_YET: &str = "registering the app isn't supported on this system";

/// The desktop entry featherplay is known by, without `.desktop`: `APP_ID`, unless this is an
/// AppImage that another app (AppImageLauncher, Gear Lever) put in the app menu under a name
/// of its own and featherplay's own entry isn't there. Found the first time it's asked (a
/// look through the applications folders, only for such an AppImage), then kept.
pub fn desktop_entry() -> &'static str {
    static ENTRY: OnceLock<String> = OnceLock::new();
    ENTRY.get_or_init(|| {
        let other = crate::linux::installer::running_appimage().and_then(|(image, _)| {
            match crate::linux::app_menu::AppMenu::for_user()
                .ok()?
                .state(&image)
            {
                crate::linux::app_menu::State::ByOtherApp(file) => {
                    Some(file.file_stem()?.to_string_lossy().into_owned())
                }
                _ => None,
            }
        });
        other.unwrap_or_else(|| crate::APP_ID.to_string())
    })
}

/// Nothing to name: the window's app ID comes with the window.
pub fn set_process_app_id() -> Result<(), String> {
    Ok(())
}

impl Registration {
    /// Always an error: there's no registration here yet.
    pub fn for_current_user(_exe: PathBuf, _data_dir: &Path) -> Result<Registration, String> {
        Err(NOT_YET.into())
    }
}

/// Always an error: there's no registration here yet.
pub fn register(_reg: &Registration, _icon: &[u8]) -> Result<Changes, String> {
    Err(NOT_YET.into())
}

/// Always an error: there's no registration here yet.
pub fn unregister(_reg: &Registration) -> Result<(), String> {
    Err(NOT_YET.into())
}
