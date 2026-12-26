//! Keep native caption hit testing and the header layout in the same units.
use crate::State;
use rune::Cx;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

pub(crate) const HEIGHT: f32 = 48.;
/// What opens over the page begins here. The window's own buttons take every press above.
pub(crate) const BELOW: f32 = HEIGHT + 8.;

/// Ours, in the place of the desktop's.
#[cfg(target_os = "linux")]
pub(crate) fn title_bar() -> rune::Titlebar {
    rune::Titlebar::new(HEIGHT).own_frame(true)
}

/// A dialog in the middle of a layer as large as the window. Where that is too low for it,
/// it goes down as far as it has to, over the `bar` at the foot too, and then gets shorter.
pub(crate) fn below(layer: rune::El, dialog: rune::El, bar: f32) -> rune::El {
    let space = |least| rune::el().grow(1.).shrink_by(0.).min_h(least);
    layer
        .items_center()
        .child(space(BELOW))
        .child(dialog)
        .child(space(8.))
        .child(rune::el().h(bar).shrink_by(1000.).min_h(0.))
}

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
