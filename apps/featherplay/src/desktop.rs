//! Native integrations belong to the live window. The probe has no native
//! registrations, even when it runs the same startup and shutdown callbacks.
#[cfg(not(feature = "probe"))]
mod live;
#[cfg(not(feature = "probe"))]
pub(crate) use live::*;

#[cfg(feature = "probe")]
pub(crate) use probe::*;

#[cfg(feature = "probe")]
mod probe {
    use crate::State;
    use featherplay_controller::controller::{Change, UiEvent};

    pub(crate) struct Desktop {
        pub(crate) window: Option<rune::WindowHandle>,
        pub(crate) hidden: bool,
        pub(crate) has_tray: bool,
    }

    impl Default for Desktop {
        fn default() -> Self {
            Self {
                window: None,
                hidden: false,
                has_tray: true,
            }
        }
    }

    pub(crate) fn apply_shortcut(s: &mut State, change: &Change) -> bool {
        let free = |key: &str| !s.preferences.taken.iter().any(|taken| taken == key);
        match change {
            // One that stays as it is may be another app's.
            Change::Hotkeys(Some(new)) => {
                let old = s.settings.hotkeys.as_ref();
                [
                    (&new.play_pause, old.map(|k| &k.play_pause)),
                    (&new.next, old.map(|k| &k.next)),
                    (&new.previous, old.map(|k| &k.previous)),
                ]
                .into_iter()
                .all(|(key, old)| old == Some(key) || free(key))
            }
            Change::QuickSearch(true) => free(crate::preferences::quick_key(&s.settings)),
            Change::QuickSearchKey(key) => free(key),
            _ => true,
        }
    }

    pub(crate) fn heard(s: &State) -> [bool; 4] {
        let free = |key: &str| !s.preferences.taken.iter().any(|taken| taken == key);
        let [play, next, previous] = s.settings.hotkeys.as_ref().map_or([true; 3], |keys| {
            [&keys.play_pause, &keys.next, &keys.previous].map(|key| free(key))
        });
        let quick = crate::preferences::quick_key(&s.settings);
        [
            play,
            next,
            previous,
            !s.settings.quick_search || free(quick),
        ]
    }

    pub(crate) fn hush(_: &mut State, _: bool) {}
    pub(crate) fn event(_: &mut State, _: &UiEvent) {}
    pub(crate) fn poll(_: &mut State, _: &mut rune::Tx) -> bool {
        false
    }
    pub(crate) fn can_hide(s: &State) -> bool {
        s.desktop.has_tray
    }
    pub(crate) fn to_tray(s: &mut State) -> bool {
        if !can_hide(s) {
            return false;
        }
        s.desktop.hidden = true;
        true
    }
    pub(crate) fn stop(s: &mut State) {
        s.desktop.window = None;
    }
}
