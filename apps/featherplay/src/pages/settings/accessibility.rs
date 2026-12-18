//! Window's Accessibility card (ui/pages/settings/accessibility.slint): the whole window's
//! zoom, Reduce motion, High contrast, and on the master bus Mono and the balance.
//!
//! The zoom is Slint's scale factor times the zoom, set in the vendored winit backend
//! (`i_slint_backend_winit::set_zoom`, its change 8): every window made after it opens zoomed,
//! and a change moves the windows already open (`apply_zoom`), which keep their size on screen
//! while their content lays out again, and the covers are decoded again at the new scale
//! (`Ctx::set_scale`, `window_place::zoomed`). Ctrl+Shift+= and - step it, Ctrl+Shift+0 resets it
//! (`app.slint`'s keys, through `SettingsData.step-zoom`).

use std::rc::Rc;

use featherplay_store::{ColourTheme, ReduceMotion, Settings, ThemeMode};
use slint::ComponentHandle;

use super::{SETTINGS, commit};
use crate::app::Ctx;
use crate::controller::Change;
use crate::ui::{SettingsData, Theme};

/// Shows the card's settings.
pub(super) fn show(ctx: &Ctx, s: &Settings) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<SettingsData>();
    data.set_zoom(i32::from(s.zoom));
    data.set_reduce_motion(motion_index(s.reduce_motion));
    data.set_high_contrast(s.colour_theme.high_contrast());
    data.set_mono(s.mono);
    data.set_balance(i32::from(s.balance));
    apply_motion(ctx, s.reduce_motion);
}

/// Before the main window is made: it and every window after it open at the saved zoom.
pub fn zoom_at_start(zoom: u8) {
    i_slint_backend_winit::set_zoom(f32::from(zoom) / 100.0);
}

/// The zoom after a step of `step` from `zoom`: -1 a step out, 1 a step in (held at the ends),
/// 0 back to 100%.
pub fn stepped(zoom: u8, step: i32) -> u8 {
    if step == 0 {
        return Settings::ZOOM;
    }
    let at = Settings::ZOOMS.iter().position(|&z| z == zoom).unwrap_or(
        Settings::ZOOMS
            .iter()
            .position(|&z| z == Settings::ZOOM)
            .unwrap_or(0),
    );
    let to = at
        .saturating_add_signed(step.signum() as isize)
        .min(Settings::ZOOMS.len() - 1);
    Settings::ZOOMS[to]
}

/// A step of the zoom (Settings' − and +, Reset, and the keys), applied at once and saved.
/// From the keys (`toast`) a toast says the zoom reached, as Settings isn't in view.
pub fn step_zoom(ctx: &Ctx, step: i32, toast: bool) {
    let was = SETTINGS.with(|s| s.borrow().zoom);
    let zoom = stepped(was, step);
    if zoom == was {
        return;
    }
    if let Some(ui) = ctx.window() {
        ui.global::<SettingsData>().set_zoom(i32::from(zoom));
        // Covers come at the new zoom, as the window draws.
        let system = crate::window_place::screen_scale(ui.window());
        zoom_at_start(zoom);
        i_slint_backend_winit::apply_zoom(ui.window());
        ctx.set_scale(crate::window_place::zoomed(system));
        crate::mini::zoom_changed();
        crate::desktop_lyrics::zoom_changed();
        crate::quick_search::zoom_changed();
        if toast {
            crate::toast::show(ctx, &featherplay_core::tr!("Zoom {}%", zoom));
        }
    }
    commit(ctx, Change::Zoom(zoom));
}

/// Reduce motion's index in `ReduceMotion::ALL`: 0 System, 1 On, 2 Off.
fn motion_index(m: ReduceMotion) -> i32 {
    ReduceMotion::ALL.iter().position(|&x| x == m).unwrap_or(0) as i32
}

/// Puts the motion Reduce motion asks for on the window and its popups. System asks the
/// window's side (`NativeWindow::animations_enabled`, the desktop's switch); without one
/// (offscreen: `--snapshot` and the tests, or before the window exists) the motion the window
/// was given stays, rather than a machine's own setting turning it off.
fn apply_motion(ctx: &Ctx, m: ReduceMotion) {
    let Some(ui) = ctx.window() else { return };
    let theme = ui.global::<Theme>();
    let system = ctx
        .native()
        .map_or_else(|| theme.get_motion(), |w| w.animations_enabled());
    let motion = m.motion(system);
    if theme.get_motion() == motion {
        return;
    }
    theme.set_motion(motion);
    if let Some(ctx) = Ctx::get() {
        // The bar's visualizer draws only with motion.
        crate::visualizer::motion_changed(&ctx);
        crate::mini::theme_changed(&ctx);
        crate::desktop_lyrics::theme_changed(&ctx);
        crate::quick_search::theme_changed(&ctx);
    }
}

pub(super) fn pick_reduce_motion(ctx: &Ctx, i: i32) {
    let Some(&m) = usize::try_from(i)
        .ok()
        .and_then(|i| ReduceMotion::ALL.get(i))
    else {
        return;
    };
    if let Some(ui) = ctx.window() {
        ui.global::<SettingsData>().set_reduce_motion(i);
    }
    apply_motion(ctx, m);
    if SETTINGS.with(|s| s.borrow().reduce_motion != m) {
        commit(ctx, Change::ReduceMotion(m));
    }
}

/// High contrast on picks the high contrast theme for Appearance's light or dark (not the
/// shown theme's: `window::match_contrast` settles which); off goes back to the default theme.
pub(super) fn high_contrast(ctx: &Rc<Ctx>, on: bool) {
    let theme = match on {
        true if SETTINGS.with(|s| s.borrow().theme) == ThemeMode::Light => {
            ColourTheme::HighContrastLight
        }
        true => ColourTheme::HighContrastDark,
        false => ColourTheme::Default,
    };
    super::window::pick_colour_theme(ctx, theme);
}

pub(super) fn mono(ctx: &Ctx, on: bool) {
    if let Some(ui) = ctx.window() {
        ui.global::<SettingsData>().set_mono(on);
    }
    commit(ctx, Change::Mono(on));
}

pub(super) fn pick_balance(ctx: &Ctx, tenths: i32) {
    let b = tenths.clamp(-10, 10) as i8;
    if let Some(ui) = ctx.window() {
        ui.global::<SettingsData>().set_balance(i32::from(b));
    }
    if SETTINGS.with(|s| s.borrow().balance != b) {
        commit(ctx, Change::Balance(b));
    }
}

#[cfg(test)]
mod tests {
    use super::stepped;

    #[test]
    fn the_zoom_steps_by_ten_holds_at_its_ends_and_resets_to_100() {
        assert_eq!(stepped(100, 1), 110);
        assert_eq!(stepped(100, -1), 90);
        assert_eq!(stepped(150, 1), 150);
        assert_eq!(stepped(80, -1), 80);
        assert_eq!(stepped(130, 0), 100);
        // A value that isn't a step (an edited file) steps from 100.
        assert_eq!(stepped(125, 1), 110);
    }
}
