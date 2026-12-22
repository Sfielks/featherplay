//! The desktop owns both entries. Serialize reads and edits and show the
//! observed result, including when another application manages an AppImage.
use featherplay_controller::task;
use featherplay_platform::autostart::{Autostart, launch_path};

use super::{Form, State, options};

#[derive(Default)]
pub(super) struct Entries {
    busy: bool,
    pub(super) login: Option<bool>,
    #[cfg(target_os = "linux")]
    menu: Option<featherplay_platform::app_menu::State>,
}

#[derive(Clone, Copy)]
enum Entry {
    Login,
    #[cfg(target_os = "linux")]
    Menu,
}

pub(super) fn refresh(s: &mut State) {
    request(s, None);
}

fn request(s: &mut State, change: Option<(Entry, bool)>) {
    if s.preferences.startup_apps.busy || s.transport.catalog.fixtures().is_some() {
        return;
    }
    s.preferences.startup_apps.busy = true;
    let post = s.post();
    task::blocking_detached(&s.transport.runtime, move || {
        let mut failed = false;
        let login = Autostart::for_user().ok().map(|app| {
            if let Some((Entry::Login, on)) = change {
                failed = if on {
                    launch_path().and_then(|path| app.enable(&path))
                } else {
                    app.disable()
                }
                .is_err();
            }
            app.state().on()
        });
        if matches!(change, Some((Entry::Login, _))) && login.is_none() {
            failed = true;
        }
        #[cfg(target_os = "linux")]
        let menu = featherplay_platform::installer::running_appimage().and_then(|(image, dir)| {
            use featherplay_platform::app_menu::{AppMenu, State};
            let menu = AppMenu::for_user().ok()?;
            if let Some((Entry::Menu, on)) = change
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
        if matches!(change, Some((Entry::Menu, _))) && menu.is_none() {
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

fn toggle(f: &mut Form<'_>, entry: Entry, name: &'static str, on: bool) {
    let s = f.s;
    let control = super::switch_control(s, &format!("pref-{name}"), name, on)
        .on_press(move |s: &mut State| request(s, Some((entry, !on))));
    f.field(name, options().child(control), false);
}

pub(super) fn controls(f: &mut Form<'_>) {
    if f.s.transport.catalog.fixtures().is_some() {
        return;
    }
    let entries = &f.s.preferences.startup_apps;
    let label = if cfg!(windows) {
        "Start when you sign in to Windows"
    } else {
        "Start when you log in"
    };
    if let Some(on) = entries.login {
        toggle(f, Entry::Login, label, on);
    } else if !entries.busy && f.matches(label) {
        f.action(
            "pref-refresh-login",
            /* tr */ "Check startup settings",
            refresh,
        );
    }
    #[cfg(target_os = "linux")]
    if let Some(menu) = &entries.menu
        && f.matches("Show in the app menu")
    {
        use featherplay_platform::app_menu::State;
        match menu {
            State::ByOtherApp(_) => f.note(&f.s.tr("Another app manages this app menu entry.")),
            State::On | State::Off => {
                toggle(f, Entry::Menu, "Show in the app menu", *menu == State::On)
            }
        }
    }
}
