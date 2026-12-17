//! The window's own title bar (Windows and Linux): the row at the window's top
//! (`ui/top_bar.slint`) takes the caption's place. On Windows the window procedure
//! (`featherplay_platform::window::own_title_bar`) leaves the frame, the hit test and the window
//! buttons' clicks to it; on Linux the window has no frame at all and the app moves and sizes it
//! from its winit events (`linux`). This is the glue: the row's controls go to the hit test, the
//! buttons' hover and press and the window's active and maximised states come back to the row,
//! and Settings › Window › Title bar switches to the system's title bar and back, live.

use std::rc::Rc;
use std::time::Duration;

use featherplay_platform::window::{self, CaptionButton, CaptionState, Handle, TitleBar};
use featherplay_platform::{Feature, supports};
use slint::{ComponentHandle, Model};

use crate::app::{Ctx, NativeWindow};
use crate::ui::{AppWindow, Frame, Theme};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::Pointer;

/// Whether the window draws its own title bar: where the system lets it, unless Settings ›
/// Window › Title bar says System, or (Linux) an X11 window manager framed the window anyway.
pub fn wanted(system_title_bar: bool) -> bool {
    #[cfg(target_os = "linux")]
    if linux::framed() {
        return false;
    }
    supports(Feature::OwnTitleBar) && !system_title_bar
}

/// The row is the title bar (`own`) or not. On Linux the window then has no frame of the
/// desktop's either (`Frame.bare`, the window's `no-frame`).
pub fn show(ui: &AppWindow, own: bool) {
    let frame = ui.global::<Frame>();
    frame.set_own_bar(own);
    frame.set_bare(own && cfg!(target_os = "linux"));
    if !own {
        frame.set_caption_hover(-1);
        frame.set_caption_down(-1);
    }
}

/// A screen reader's press on a window button does what a click does.
pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let c = Rc::downgrade(ctx);
    #[cfg(target_os = "linux")]
    let weak = ui.as_weak();
    ui.global::<Frame>().on_caption(move |i| {
        let button = match i {
            0 => CaptionButton::Minimise,
            1 => CaptionButton::Maximise,
            _ => CaptionButton::Close,
        };
        #[cfg(target_os = "linux")]
        if let Some(ui) = weak.upgrade() {
            linux::act(ui.window(), button);
            return;
        }
        let Some(h) = c.upgrade().and_then(|c| c.handle()) else {
            return;
        };
        window::caption_button(h, button);
    });
}

/// The window has been made, hidden: Windows' caption goes if the row takes its place, before
/// the window is first shown, and the hit test and the buttons' states follow the row from now
/// on.
pub fn install(ui: &AppWindow, h: Handle) {
    // Linux: the window was made bare (`no-frame`), and `wheel.rs` hands its events to
    // `linux::Pointer`.
    if !supports(Feature::OwnTitleBar) || cfg!(target_os = "linux") {
        return;
    }
    let on = ui.global::<Frame>().get_own_bar();
    let height = ui.global::<Theme>().get_top_bar_h();
    let read = ui.as_weak();
    let report = ui.as_weak();
    let installed = window::own_title_bar(
        h,
        on,
        height,
        move || read.upgrade().map(|ui| bar(&ui)).unwrap_or_default(),
        // From the window procedure: the row hears of it on the event loop's next turn.
        move |state| {
            let report = report.clone();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = report.upgrade() {
                    shown(&ui, state);
                }
            });
        },
    );
    if let Err(e) = installed {
        log!("title bar: {e}");
        show(ui, false);
    }
}

/// Settings › Window › Title bar: Integrated (`own`, featherplay's) or System (Windows', or
/// the desktop's frame on Linux). On Windows the window keeps its place and outer size and
/// the caption's colours follow; on Linux the frame comes or goes with `no-frame`.
pub fn switch(ctx: &Ctx, own: bool) {
    let Some(ui) = ctx.window() else { return };
    let own = own && wanted(false);
    show(&ui, own);
    if cfg!(target_os = "linux") {
        log!("title bar: {}", if own { "integrated" } else { "system" });
        return;
    }
    let Some(h) = ctx.handle() else { return };
    if let Err(e) = window::set_own_title_bar(h, own) {
        log!("title bar: {e}");
    }
    if let Some(native) = ctx.native() {
        colours(&ui, &*native);
    }
    log!("title bar: {}", if own { "integrated" } else { "system" });
}

/// The caption in the window's colours as they are: with Windows' title bar the ground and
/// the text, dark or light buttons; with the row, or on a system backdrop (`backdrop`), only
/// dark or light (the window menu, the frame, the material's variant), the caption's colours
/// left to Windows so the backdrop can run through. Dark or light is the app's theme, not
/// Windows' app mode: a dark app on a light Windows gets dark Mica.
/// A refusal is logged once a run: Linux refuses every time (it has no caption colours to
/// set), and the theme's crossfade asks at every step.
pub fn colours(ui: &AppWindow, window: &dyn NativeWindow) {
    thread_local! {
        static SAID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    let theme = ui.global::<Theme>();
    let own = ui.global::<Frame>().get_own_bar();
    let colours =
        (!own && theme.get_backdrop() == 0).then(|| (theme.get_ground(), theme.get_text1()));
    if let Err(e) = window.title_bar(theme.get_shade() >= 0.5, colours)
        && !SAID.replace(true)
    {
        log!("title bar: {e}");
    }
}

/// The row as the hit test reads it, physical pixels: its controls (`caption-hits`) and the
/// window buttons at the right (on Linux 8 px in from the edge, `caption-pad`, which counts as
/// Close's). Asked on pointer moves inside the bar (points below `top-bar-h` return `HTCLIENT`
/// in the window procedure on Windows and `Spot::App` on Linux without reading this).
fn bar(ui: &AppWindow) -> TitleBar {
    let mut out = TitleBar::default();
    fill_bar(ui, &mut out);
    out
}

/// Fills `out` with the row's hit-test geometry, reusing `out.controls`'s buffer so moves
/// inside the title bar don't allocate.
pub(crate) fn fill_bar(ui: &AppWindow, out: &mut TitleBar) {
    let window = ui.window();
    let scale = window.scale_factor();
    let px = |l: f32| (l * scale).round() as i32;
    let theme = ui.global::<Theme>();
    let hits = ui.get_caption_hits();
    let pairs = hits.row_count() / 2;
    out.controls.clear();
    out.controls.reserve(pairs);
    for i in 0..pairs {
        if let (Some(x), Some(w)) = (hits.row_data(2 * i), hits.row_data(2 * i + 1))
            && w > 0.0
        {
            out.controls.push((px(x), px(x + w)));
        }
    }
    let width = window.size().width as f32 / scale;
    let button = theme.get_caption_w();
    out.height = px(theme.get_top_bar_h());
    out.buttons_x = px(width - theme.get_caption_pad() - 3.0 * button);
    out.button_w = px(button);
}

/// The window buttons' states, the window's, and a contrast theme's colours, in the row.
fn shown(ui: &AppWindow, state: CaptionState) {
    let index = |b: Option<CaptionButton>| match b {
        None => -1,
        Some(CaptionButton::Minimise) => 0,
        Some(CaptionButton::Maximise) => 1,
        Some(CaptionButton::Close) => 2,
    };
    let frame = ui.global::<Frame>();
    let contrast = window::contrast();
    let contrast_changed = frame.get_contrast() != contrast.is_some();
    frame.set_contrast(contrast.is_some());
    if let Some(c) = contrast {
        let colour = |c: window::Rgb| slint::Color::from_rgb_u8(c.red, c.green, c.blue);
        frame.set_hc_ground(colour(c.ground));
        frame.set_hc_text(colour(c.text));
        frame.set_hc_highlight(colour(c.highlight));
        frame.set_hc_on_highlight(colour(c.on_highlight));
    }
    if contrast_changed {
        crate::backdrop::sync_visual_effects(ui);
    }
    frame.set_caption_hover(index(state.hover));
    frame.set_caption_down(index(state.pressed));
    frame.set_active(state.active);
    frame.set_maximised(state.maximised);
}
