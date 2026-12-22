//! Keep native caption hit testing and the header layout in the same units.
use crate::State;
use rune::Cx;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

pub(crate) const HEIGHT: f32 = 48.;

pub(crate) fn margins(s: &State, cx: &Cx<State>) -> (f32, f32) {
    #[cfg(windows)]
    if !cx.is_full_screen() {
        return (0., inset(s));
    }
    #[cfg(not(windows))]
    let _ = s;
    let insets = cx.chrome_insets();
    (insets.leading, insets.trailing)
}

#[cfg(not(windows))]
pub(crate) fn hits(_: &State, _: &[(f32, f32)]) {}

#[cfg(not(windows))]
pub(crate) fn buttons(_: &State, _: &Cx<State>) -> Option<rune::El> {
    // Rune draws the compositor's button layout, including left-hand controls.
    None
}
