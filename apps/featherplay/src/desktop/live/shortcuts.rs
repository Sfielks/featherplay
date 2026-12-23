use std::sync::Arc;

use featherplay_controller::{controller::Change, log};
use featherplay_integrations::{Hotkeys, KeyError, QuickKey};
use featherplay_platform::{Feature, session_end::Ask, supports};
use featherplay_store::Settings;

use super::{Dispatch, Request, State, available};
use crate::desktop::Got;

#[derive(Default)]
pub(super) struct Shortcuts {
    playback: Option<Hotkeys>,
    search: Option<QuickKey>,
    /// Another app has the key of the search.
    search_taken: bool,
}

fn quick(ui: &Arc<Dispatch>, text: &str) -> Result<QuickKey, KeyError> {
    let ui = Arc::downgrade(ui);
    let key = QuickKey::register(text, move || {
        if let Some(ui) = ui.upgrade() {
            ui.send(Request::Open(Ask::QuickSearch));
        }
    });
    key.inspect_err(|e| log!("desktop integration: {e}"))
}

fn refused(taken: bool) -> Got {
    if taken { Got::Taken } else { Got::No }
}

/// The playback keys' registrations, none of them made yet the first time.
fn playback<'a>(keys: &'a mut Option<Hotkeys>, ui: &Dispatch) -> Option<&'a mut Hotkeys> {
    if keys.is_none() {
        *keys = available(Hotkeys::new(ui.commands.clone()));
    }
    keys.as_mut()
}

fn saved_search(settings: &Settings) -> Option<&str> {
    settings
        .quick_search
        .then(|| crate::preferences::quick_key(settings))
}

impl Shortcuts {
    pub(super) fn new(settings: &Settings, ui: &Arc<Dispatch>) -> Self {
        let mut keys = Self::default();
        keys.hear(settings, ui);
        keys
    }

    /// Those that are not heard yet.
    fn hear(&mut self, settings: &Settings, ui: &Arc<Dispatch>) {
        if !supports(Feature::GlobalHotkeys) {
            return;
        }
        if let Some(cfg) = &settings.hotkeys
            && let Some(keys) = playback(&mut self.playback, ui)
        {
            available(keys.hear(cfg));
        }
        if self.search.is_none()
            && let Some(key) = saved_search(settings)
        {
            self.search_taken = replace(&mut self.search, None, Some(key), |key| quick(ui, key))
                .is_err_and(|e| e.taken());
        }
    }
}

/// Whether the system gave us each of the keys that are on: those of play or pause,
/// next, previous and Quick search.
pub(crate) fn heard(s: &State) -> [Got; 4] {
    let Some(c) = &s.desktop.controls else {
        return [Got::Yes; 4];
    };
    let got = |heard, taken| if heard { Got::Yes } else { refused(taken) };
    let playback = c.keys.playback.as_ref();
    let (heard, taken) = if s.settings.hotkeys.is_some() {
        playback.map_or_else(Default::default, |keys| (keys.heard(), keys.taken()))
    } else {
        ([true; 3], [false; 3])
    };
    let [play, next, previous] = std::array::from_fn(|i| got(heard[i], taken[i]));
    let search = !s.settings.quick_search || c.keys.search.is_some();
    [play, next, previous, got(search, c.keys.search_taken)]
}

/// While keys are recorded the system must not take them for us. They come back
/// after that.
pub(crate) fn hush(s: &mut State, on: bool) {
    if let Some(c) = &mut s.desktop.controls {
        if on {
            c.keys = Shortcuts::default();
        } else {
            c.keys.hear(&s.settings, &c.dispatch);
        }
    }
}

// Release first because the new set can reuse one of the old keys. Restore
// the previous binding if another application already has a requested key.
fn replace<T, E, C: ?Sized>(
    guard: &mut Option<T>,
    old: Option<&C>,
    new: Option<&C>,
    register: impl Fn(&C) -> Result<T, E>,
) -> Result<(), E> {
    *guard = None;
    let Some(new) = new else { return Ok(()) };
    match register(new) {
        Ok(key) => {
            *guard = Some(key);
            Ok(())
        }
        Err(e) => {
            *guard = old.and_then(|old| register(old).ok());
            Err(e)
        }
    }
}

/// Preferences validates the key text and checks for duplicates first. Only
/// commit a shortcut edit to the controller once the OS accepts it. The rows of
/// the keys say why it did not.
pub(crate) fn apply_shortcut(s: &mut State, change: &Change) -> Got {
    let Some(c) = &mut s.desktop.controls else {
        return Got::Yes;
    };
    let ui = &c.dispatch;
    let settings = &s.settings;
    let new = match change {
        Change::Hotkeys(keys) => {
            let Some(new) = keys else {
                c.keys.playback = None;
                return Got::Yes;
            };
            let Some(keys) = playback(&mut c.keys.playback, ui) else {
                return Got::No;
            };
            return match keys.change(settings.hotkeys.as_ref(), new) {
                Ok(()) => Got::Yes,
                Err(e) => {
                    log!("desktop integration: {e}");
                    refused(e.taken())
                }
            };
        }
        Change::QuickSearch(on) => on.then(|| crate::preferences::quick_key(settings)),
        Change::QuickSearchKey(text) if settings.quick_search => Some(text.as_str()),
        _ => return Got::Yes,
    };
    let old = saved_search(settings);
    let Err(e) = replace(&mut c.keys.search, old, new, |key| quick(ui, key)) else {
        return Got::Yes;
    };
    c.keys.search_taken = e.taken();
    refused(e.taken())
}

#[cfg(test)]
mod tests {
    use super::replace;

    #[test]
    fn unavailable_replacement_restores_the_original_shortcut() {
        let mut key = Some(1);
        let register = |k: &i32| if *k == 1 { Ok(*k) } else { Err("taken") };
        assert_eq!(
            replace(&mut key, Some(&1), Some(&2), register),
            Err("taken")
        );
        assert_eq!(key, Some(1));
        assert_eq!(replace(&mut key, Some(&1), None, register), Ok(()));
        assert!(key.is_none());
    }
}
