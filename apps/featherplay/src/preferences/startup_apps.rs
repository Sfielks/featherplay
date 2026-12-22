//! The desktop owns both entries. Serialize reads and edits and show the
//! observed result, including when another application manages an AppImage.
use featherplay_controller::task;
use featherplay_platform::autostart::{Autostart, launch_path};

use super::State;
use super::form::{Form, Row};
use super::table::Entry;

pub(super) struct Entries {
    busy: bool,
    pub(super) login: Option<bool>,
    #[cfg(target_os = "linux")]
    menu: Option<featherplay_platform::app_menu::State>,
}

impl Default for Entries {
    fn default() -> Self {
        Self {
            busy: false,
            // The probe has no desktop to ask, and shows it turned on.
            login: cfg!(feature = "probe").then_some(true),
            #[cfg(target_os = "linux")]
            menu: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Which {
    Login,
    #[cfg(target_os = "linux")]
    Menu,
}

pub(super) fn refresh(s: &mut State) {
    request(s, None);
}

fn request(s: &mut State, change: Option<(Which, bool)>) {
    if cfg!(feature = "probe")
        || s.preferences.startup_apps.busy
        || s.transport.catalog.fixtures().is_some()
    {
        return;
    }
    s.preferences.startup_apps.busy = true;
    let post = s.post();
    task::blocking_detached(&s.transport.runtime, move || {
        let mut failed = false;
        let login = Autostart::for_user().ok().map(|app| {
            if let Some((Which::Login, on)) = change {
                failed = if on {
                    launch_path().and_then(|path| app.enable(&path))
                } else {
                    app.disable()
                }
                .is_err();
            }
            app.state().on()
        });
        if matches!(change, Some((Which::Login, _))) && login.is_none() {
            failed = true;
        }
        #[cfg(target_os = "linux")]
        let menu = featherplay_platform::installer::running_appimage().and_then(|(image, dir)| {
            use featherplay_platform::app_menu::{AppMenu, State};
            let menu = AppMenu::for_user().ok()?;
            if let Some((Which::Menu, on)) = change
                && !matches!(menu.state(&image), State::ByOtherApp(_))
            {
                failed = if on {
                    menu.add(&image, &dir)
                } else {
                    menu.remove()
                }
                .is_err();
            }
            Some(menu.state(&image))
        });
        #[cfg(target_os = "linux")]
        if matches!(change, Some((Which::Menu, _))) && menu.is_none() {
            failed = true;
        }
        post.send(move |s: &mut State| {
            s.preferences.startup_apps = Entries {
                busy: false,
                login,
                #[cfg(target_os = "linux")]
                menu,
            };
            if failed {
                s.notice(s.tr("Couldn’t change the desktop entry."));
            }
        });
    });
}

/// Whether it starts with the desktop, once the desktop has said so.
pub(super) fn at_login(s: &State) -> Option<bool> {
    s.preferences.startup_apps.login
}

#[cfg(not(target_os = "linux"))]
pub(super) fn menu_shown(_: &State) -> bool {
    false
}

/// Only an AppImage puts itself there.
#[cfg(target_os = "linux")]
pub(super) fn menu_shown(s: &State) -> bool {
    s.preferences.startup_apps.menu.is_some()
}

pub(super) fn login(f: &Form<'_>, e: &Entry) -> Row {
    match at_login(f.s) {
        Some(on) => f.switch(e, on, move |s: &mut State| {
            request(s, Some((Which::Login, !on)));
        }),
        None if f.s.preferences.startup_apps.busy => f.quiet(&f.tr("Checking…")),
        None => f.press("pref-refresh-login", "Check startup settings", refresh),
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) fn menu(_: &Form<'_>, _: &Entry) -> Row {
    Row::default()
}

#[cfg(target_os = "linux")]
pub(super) fn menu(f: &Form<'_>, e: &Entry) -> Row {
    use featherplay_platform::app_menu::State as Menu;

    match f.s.preferences.startup_apps.menu {
        Some(Menu::ByOtherApp(_)) => f
            .quiet(&f.tr("Unavailable"))
            .text(f.tr("Another app manages this app menu entry.")),
        ref menu => {
            let on = matches!(menu, Some(Menu::On));
            f.switch(e, on, move |s: &mut State| {
                request(s, Some((Which::Menu, !on)));
            })
        }
    }
}
