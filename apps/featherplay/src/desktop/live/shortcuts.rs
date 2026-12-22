use std::sync::Arc;

use featherplay_controller::controller::Change;
use featherplay_core::tr;
use featherplay_integrations::{Hotkeys, KeyError, QuickKey, parse_hotkey};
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

fn saved_search(settings: &Settings) -> Option<&str> {
    settings.quick_search.then(|| {
        if parse_hotkey(&settings.quick_search_key).is_ok() {
            &settings.quick_search_key
        } else {
            Settings::QUICK_SEARCH_KEY
        }
    })
}

impl Shortcuts {
    pub(super) fn new(settings: &Settings, ui: &Arc<Dispatch>) -> Self {
        if !supports(Feature::GlobalHotkeys) {
            return Self::default();
        }
        Self {
            playback: settings
                .hotkeys
                .as_ref()
                .and_then(|cfg| available(Hotkeys::register(cfg, ui.commands.clone()))),
            search: saved_search(settings).and_then(|key| quick(ui, key)),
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
/// commit a shortcut edit to the controller once the OS accepts it.
pub(crate) fn apply_shortcut(s: &mut State, change: &Change) -> bool {
    let Some(c) = &mut s.desktop.controls else {
        return true;
    };
    let ui = &c.dispatch;
    let settings = &s.settings;
    let new = match change {
        Change::Hotkeys(keys) => {
            if replace(
                &mut c.keys.playback,
                settings.hotkeys.as_ref(),
                keys.as_ref(),
                |cfg| available(Hotkeys::register(cfg, ui.commands.clone())),
            ) {
                return true;
            }
            s.notice(tr!(
                "Another app already uses one of these keys. Pick other keys."
            ));
            return false;
        }
        Change::QuickSearch(on) => on.then_some(settings.quick_search_key.as_str()),
        Change::QuickSearchKey(text) if settings.quick_search => Some(text.as_str()),
        _ => return true,
    };
    if replace(&mut c.keys.search, saved_search(settings), new, |key| {
        quick(ui, key)
    }) {
        return true;
    }
    s.notice(tr!(
        "Another app already uses {}. Pick another key.",
        new.unwrap_or_default()
    ));
    false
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
