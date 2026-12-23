use std::sync::Arc;

use featherplay_controller::controller::Change;
use featherplay_integrations::{Hotkeys, KeyError, QuickKey};
use featherplay_platform::{Feature, session_end::Ask, supports};
use featherplay_store::Settings;

use super::{Dispatch, Request, State, available};

#[derive(Default)]
pub(super) struct Shortcuts {
    playback: Option<Hotkeys>,
    search: Option<QuickKey>,
}

fn quick(ui: &Arc<Dispatch>, text: &str) -> Option<QuickKey> {
    let ui = Arc::downgrade(ui);
    available(
        QuickKey::register(text, move || {
            if let Some(ui) = ui.upgrade() {
                ui.send(Request::Open(Ask::QuickSearch));
            }
        })
        .map_err(|e| match e {
            KeyError::Invalid(msg) | KeyError::Taken(msg) => msg,
        }),
    )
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
        if self.search.is_none() {
            self.search = saved_search(settings).and_then(|key| quick(ui, key));
        }
    }
}

/// Whether the system gave us each of the keys that are on: those of play or pause,
/// next, previous and Quick search.
pub(crate) fn heard(s: &State) -> [bool; 4] {
    s.desktop.controls.as_ref().map_or([true; 4], |c| {
        let playback = c.keys.playback.as_ref();
        let [play, next, previous] = if s.settings.hotkeys.is_some() {
            playback.map_or([false; 3], |keys| keys.heard())
        } else {
            [true; 3]
        };
        let search = !s.settings.quick_search || c.keys.search.is_some();
        [play, next, previous, search]
    })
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
fn replace<T, C: ?Sized>(
    guard: &mut Option<T>,
    old: Option<&C>,
    new: Option<&C>,
    register: impl Fn(&C) -> Option<T>,
) -> bool {
    *guard = None;
    let Some(new) = new else { return true };
    *guard = register(new);
    if guard.is_some() {
        return true;
    }
    *guard = old.and_then(register);
    false
}

/// Preferences validates the key text and checks for duplicates first. Only
/// commit a shortcut edit to the controller once the OS accepts it. The rows of
/// the keys say why it did not.
pub(crate) fn apply_shortcut(s: &mut State, change: &Change) -> bool {
    let Some(c) = &mut s.desktop.controls else {
        return true;
    };
    let ui = &c.dispatch;
    let settings = &s.settings;
    let new = match change {
        Change::Hotkeys(keys) => {
            let Some(new) = keys else {
                c.keys.playback = None;
                return true;
            };
            return playback(&mut c.keys.playback, ui)
                .and_then(|keys| available(keys.change(settings.hotkeys.as_ref(), new)))
                .is_some();
        }
        Change::QuickSearch(on) => on.then(|| crate::preferences::quick_key(settings)),
        Change::QuickSearchKey(text) if settings.quick_search => Some(text.as_str()),
        _ => return true,
    };
    replace(&mut c.keys.search, saved_search(settings), new, |key| {
        quick(ui, key)
    })
}

#[cfg(test)]
mod tests {
    use super::replace;

    #[test]
    fn unavailable_replacement_restores_the_original_shortcut() {
        let mut key = Some(1);
        assert!(!replace(&mut key, Some(&1), Some(&2), |k| (*k == 1).then_some(*k)));
        assert_eq!(key, Some(1));
        assert!(replace(&mut key, Some(&1), None, |_| unreachable!()));
        assert!(key.is_none());
    }
}
