//! A renderer preference is saved only after the native host has changed painters.

use featherplay_controller::controller::Change;
use featherplay_store::Renderer;

use crate::{State, preferences};

#[cfg(all(not(feature = "probe"), any(windows, target_os = "linux")))]
mod desktop;
#[cfg(all(not(feature = "probe"), any(windows, target_os = "linux")))]
mod loss;
#[cfg(all(not(feature = "probe"), any(windows, target_os = "linux")))]
mod switch;

#[derive(Default)]
pub(crate) struct RendererSwitch {
    pending: Option<Renderer>,
    failure: Option<&'static str>,
    #[cfg(all(windows, not(feature = "probe")))]
    surface_reset: bool,
}

impl RendererSwitch {
    pub(crate) fn pending(&self) -> Option<Renderer> {
        self.pending
    }

    pub(crate) fn failure(&self) -> Option<&'static str> {
        self.failure
    }
}

pub(crate) fn request(s: &mut State, choice: Renderer) {
    if s.renderer.pending == Some(choice) {
        return;
    }
    s.renderer.failure = None;
    #[cfg(all(not(feature = "probe"), any(windows, target_os = "linux")))]
    {
        s.renderer.pending = Some(choice);
        switch::request(choice);
        s.wake()();
    }
    #[cfg(any(feature = "probe", not(any(windows, target_os = "linux"))))]
    save(s, choice);
}

fn save(s: &mut State, choice: Renderer) {
    if s.settings.renderer != choice && !preferences::save(s, Change::Renderer(choice)) {
        s.renderer.failure = Some(/* tr */ "Could not save your renderer choice.");
    }
}

#[cfg(all(windows, not(test), not(feature = "probe")))]
pub(crate) fn request_material(backdrop: rune::WindowBackdrop) {
    switch::request_material(backdrop);
}

#[cfg(all(windows, not(test), not(feature = "probe")))]
pub(crate) fn cancel_material() {
    switch::cancel_material();
}

/// A small window could not be shown. It gets a second try.
#[cfg(not(feature = "probe"))]
pub(crate) fn refused(s: &mut State, handle: &rune::AppHandle<State>) {
    #[cfg(any(windows, target_os = "linux"))]
    {
        let _ = (s, handle);
        loss::refused();
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        crate::appearance::release_overlays(s, false);
        crate::appearance::restore_overlays(s, handle, false);
    }
}

#[cfg(not(feature = "probe"))]
pub(crate) fn run(app: rune::App<State>) -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    return desktop::run(app);
    #[cfg(not(any(windows, target_os = "linux")))]
    app.try_run()
}
