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

    pub(crate) fn apply_shortcut(_: &mut State, _: &Change) -> bool {
        true
    }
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
