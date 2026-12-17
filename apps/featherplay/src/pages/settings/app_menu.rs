//! Settings' Window section, "Show in the app menu" (a Linux AppImage only): featherplay's
//! entry in the desktop's app menu, which also opens featherplay links
//! (`featherplay_platform::app_menu`). Whether it's there is read from the files when the
//! page opens, off the UI thread, so an entry deleted by hand shows as off; another app's
//! entry for this AppImage (AppImageLauncher, Gear Lever) shows the switch on and fixed.
//!
//! Tests and snapshots (the fixtures) never touch the real folders: the row isn't offered
//! there, and the snapshots set its properties themselves.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use featherplay_core::tr;
use featherplay_platform::app_menu::{AppMenu, State};
use featherplay_platform::identity;
use featherplay_platform::installer::running_appimage;
use slint::ComponentHandle;

use crate::app::Ctx;
use crate::ui::SettingsData;

thread_local! {
    /// Bumped on every read or change so an older one never overwrites a newer.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// The switch's last flip: an older flip's write that hasn't started is skipped, as the last
/// one's writes what it asked.
static LAST_FLIP: AtomicU64 = AtomicU64::new(0);
/// One flip's write at a time, so two never race on the entry and the link handlers' list.
static WRITING: Mutex<()> = Mutex::new(());

/// Runs flip `flip`'s `write` (one at a time), unless a later flip came meanwhile: then
/// `None`, and the files end as the last flip asked.
fn write_if_last<R>(flip: u64, write: impl FnOnce() -> R) -> Option<R> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    (LAST_FLIP.load(Ordering::SeqCst) == flip).then(write)
}

fn next_generation() -> u64 {
    GENERATION.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next
    })
}

/// The page opens: in an AppImage, the row shows whether the entry is there, and whose.
pub(super) fn show(ctx: &Rc<Ctx>) {
    if ctx.catalog.fixtures().is_some() || running_appimage().is_none() {
        return;
    }
    // The row is there from the page's first frame; the switch follows the files.
    if let Some(ui) = ctx.window() {
        let data = ui.global::<SettingsData>();
        if !data.get_offer_app_menu() {
            data.set_offer_app_menu(true);
            super::search::refresh(&ui);
        }
    }
    let generation = next_generation();
    ctx.load_for_page(
        move |_| async move {
            featherplay_controller::task::blocking(|| {
                let (image, _) = running_appimage().ok_or("not an AppImage now")?;
                Ok::<_, String>(AppMenu::for_user()?.state(&image))
            })
            .await
            .ok()
        },
        move |_, ui, result| {
            if GENERATION.with(Cell::get) != generation {
                return;
            }
            match result {
                Some(Ok(state)) => {
                    let data = ui.global::<SettingsData>();
                    if let State::ByOtherApp(file) = &state {
                        log!(
                            "app menu: another app's entry starts this AppImage: {}",
                            file.display()
                        );
                    }
                    data.set_in_app_menu(state == State::On);
                    data.set_app_menu_by_other(matches!(state, State::ByOtherApp(_)));
                    super::search::refresh(ui);
                }
                Some(Err(e)) => log!("app menu: {e}"),
                None => {}
            }
        },
    );
}

/// The switch was flipped: the entry and the icons are written (pointing at this AppImage)
/// or taken away, off the UI thread, one flip at a time and only the last one's. If that
/// fails, the switch shows what's there and a toast says so.
pub(super) fn toggled(ctx: &Rc<Ctx>, data: &SettingsData, on: bool) {
    let generation = next_generation();
    data.set_in_app_menu(on);
    if ctx.catalog.fixtures().is_some() {
        return;
    }
    let flip = LAST_FLIP.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    ctx.load(
        move |_| async move {
            featherplay_controller::task::blocking(move || {
                let menu = AppMenu::for_user()?;
                let (image, appdir) = running_appimage().ok_or("not an AppImage now")?;
                let done = write_if_last(flip, || {
                    if on {
                        menu.add(&image, &appdir)
                    } else {
                        menu.remove()
                    }
                });
                Ok::<_, String>((done, menu.state(&image) == State::On))
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        move |ctx, ui, result| {
            let (done, there) = match result {
                Ok(r) => r,
                Err(e) => (Some(Err(e)), !on),
            };
            match done {
                // A later flip writes.
                None => {}
                Some(Ok(())) => log!("app menu: {}", if on { "added" } else { "removed" }),
                Some(Err(e)) => {
                    log!("app menu: {e}");
                    ctx.toast_error(if on {
                        tr!("featherplay couldn't add itself to the app menu.")
                    } else {
                        tr!("featherplay couldn't remove itself from the app menu.")
                    });
                }
            }
            if GENERATION.with(Cell::get) == generation {
                ui.global::<SettingsData>().set_in_app_menu(there);
            }
        },
    );
}

/// At every start of a normal install (`identity::registration_allowed_here`) from an
/// AppImage: featherplay's entry, if it's there, is pointed at this AppImage if it moved.
/// One file read when nothing moved; nothing outside an AppImage.
pub fn refresh_entry() {
    if !identity::registration_allowed_here() {
        return;
    }
    let Some((image, appdir)) = running_appimage() else {
        return;
    };
    match AppMenu::for_user().and_then(|m| m.refresh(&image, &appdir)) {
        Ok(true) => log!("app menu: the entry now points at this AppImage"),
        Ok(false) => {}
        Err(e) => log!("app menu: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_flip_writes() {
        let first = LAST_FLIP.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        let last = LAST_FLIP.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        // The last flip's write may run first: the older one's then doesn't undo it.
        assert_eq!(write_if_last(last, || "removed"), Some("removed"));
        assert_eq!(write_if_last(first, || "added"), None);
    }
}
