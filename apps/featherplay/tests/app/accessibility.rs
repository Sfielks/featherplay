//! Settings › Window › Accessibility: Zoom by its buttons and by Ctrl+Shift+= and 0, Reduce
//! motion over the desktop's switch, High contrast picking the theme for the appearance shown,
//! Mono, and the balance slider by the screen reader's increment, each saved. Reduce motion's
//! System follows the window's side, never the machine the tests run on.

use std::rc::Rc;

use featherplay::app::NativeWindow;
use featherplay::controller::{AccountAction, Action, Change};
use featherplay::snapshot::Scene;
use featherplay::ui::{SettingsData, Theme};
use featherplay_store::{ColourTheme, ReduceMotion};
use i_slint_core::accessibility::AccessibilityAction;
use i_slint_core::items::AccessibleRole;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

use crate::support::{self, label};

/// Presses `keys` together, then lets them go.
fn chord(scene: &Scene, keys: &[SharedString]) {
    let w = scene.ui.window();
    for k in keys {
        w.dispatch_event(WindowEvent::KeyPressed { text: k.clone() });
    }
    for k in keys.iter().rev() {
        w.dispatch_event(WindowEvent::KeyReleased { text: k.clone() });
    }
    scene.settle();
}

/// Flips the switch named `name` as a screen reader would.
fn flip(scene: &Scene, name: &str) {
    label::shown_where(scene, |item, l| {
        l == name && item.accessible_role() == AccessibleRole::Switch
    })
    .into_iter()
    .next()
    .unwrap_or_else(|| panic!("no {name:?} switch"))
    .accessible_action(&AccessibilityAction::Default);
    scene.settle();
}

#[test]
fn the_card_zooms_reduces_motion_and_sets_contrast_mono_and_balance() {
    let scene = Scene::new(1920, 1600, true, false).expect("scene");
    scene.open("settings").expect("settings");
    scene.settle();
    support::settle_settings(&scene);
    label::press(&scene, "Window");
    scene.settle();
    scene.take_actions();
    let data = scene.ui.global::<SettingsData>();
    let theme = scene.ui.global::<Theme>();

    label::press(&scene, "Zoom in");
    scene.settle();
    assert_eq!(data.get_zoom(), 110);
    assert_eq!(i_slint_backend_winit::zoom(), 1.1);
    // Covers are decoded at the zoomed scale, as the window draws them.
    let covers_scale = || featherplay::app::Ctx::get().expect("ctx").covers.scale();
    assert_eq!(covers_scale(), 1.1, "covers at the zoom");
    // A move to a 150 % screen (winit says the system's 1.5) takes the zoom along too.
    assert_eq!(featherplay::window_place::zoomed(1.5), 1.5 * 1.1_f32);
    let (ctrl, shift): (SharedString, SharedString) = (Key::Control.into(), Key::Shift.into());
    chord(&scene, &[ctrl.clone(), shift.clone(), "=".into()]);
    assert_eq!(data.get_zoom(), 120, "Ctrl+Shift+= zooms in");
    assert_eq!(covers_scale(), 1.2, "covers at the zoom");
    chord(&scene, &[ctrl.clone(), shift.clone(), "0".into()]);
    assert_eq!(data.get_zoom(), 100, "Ctrl+Shift+0 resets");
    assert_eq!(i_slint_backend_winit::zoom(), 1.0);
    assert_eq!(covers_scale(), 1.0, "covers back at the screen's scale");

    theme.set_motion(true);
    data.invoke_pick_reduce_motion(1);
    scene.settle();
    assert!(!theme.get_motion(), "Reduce motion On stops the motion");

    let was_dark = theme.get_dark();
    flip(&scene, "High contrast");
    assert!(theme.get_high_contrast() && theme.get_themed() && data.get_high_contrast());
    assert_eq!(theme.get_dark(), was_dark, "the appearance shown stays");

    flip(&scene, "Mono");
    assert!(data.get_mono());

    let slider = label::shown_where(&scene, |item, l| {
        l == "Balance" && item.accessible_role() == AccessibleRole::Slider
    })
    .into_iter()
    .next()
    .expect("the balance slider");
    slider.accessible_action(&AccessibilityAction::Increment);
    scene.settle();
    assert_eq!(data.get_balance(), 1);

    let saved: Vec<Change> = scene
        .take_actions()
        .into_iter()
        .filter_map(|a| match a {
            Action::Account(AccountAction::Set(c)) => Some(c),
            _ => None,
        })
        .collect();
    let has = |want: &Change| {
        saved
            .iter()
            .any(|c| format!("{c:?}") == format!("{want:?}"))
    };
    for want in [
        Change::Zoom(110),
        Change::Zoom(120),
        Change::Zoom(100),
        Change::ReduceMotion(ReduceMotion::On),
        Change::ColourTheme(if was_dark {
            ColourTheme::HighContrastDark
        } else {
            ColourTheme::HighContrastLight
        }),
        Change::Mono(true),
        Change::Balance(1),
    ] {
        assert!(has(&want), "{want:?} not saved: {saved:?}");
    }
}

/// High contrast's light or dark is Appearance's: turned on under a dark colour theme with
/// Appearance Light it's the light one, and Appearance switches it after; its other card sets
/// Appearance. Each saved.
#[test]
fn high_contrast_follows_appearance() {
    use featherplay::ui::Appearance;
    use featherplay_store::ThemeMode;

    let scene = Scene::new(1920, 1600, true, false).expect("scene");
    scene.open("settings").expect("settings");
    scene.settle();
    support::settle_settings(&scene);
    let data = scene.ui.global::<SettingsData>();
    let theme = scene.ui.global::<Theme>();
    data.invoke_pick_appearance(Appearance::Light);
    scene.settle();
    // Catppuccin Mocha, a dark theme, over Appearance Light.
    let mocha = ColourTheme::ALL
        .iter()
        .position(|&t| t == ColourTheme::CatppuccinMocha)
        .expect("Mocha's card") as i32;
    data.invoke_pick_colour_theme(mocha);
    scene.settle();
    assert!(theme.get_dark(), "Mocha is dark");
    scene.take_actions();

    let saved = |scene: &Scene| -> Vec<String> {
        scene
            .take_actions()
            .into_iter()
            .filter_map(|a| match a {
                Action::Account(AccountAction::Set(
                    c @ (Change::ColourTheme(_) | Change::Theme(_)),
                )) => Some(format!("{c:?}")),
                _ => None,
            })
            .collect()
    };
    data.invoke_toggled(featherplay::ui::SettingKey::HighContrast, true);
    scene.settle();
    assert!(
        theme.get_high_contrast() && !theme.get_dark(),
        "Appearance's light"
    );
    assert_eq!(
        saved(&scene),
        [format!(
            "{:?}",
            Change::ColourTheme(ColourTheme::HighContrastLight)
        )]
    );

    data.invoke_pick_appearance(Appearance::Dark);
    scene.settle();
    assert!(
        theme.get_high_contrast() && theme.get_dark(),
        "follows Appearance to dark"
    );
    assert_eq!(
        saved(&scene),
        [
            format!("{:?}", Change::Theme(ThemeMode::Dark)),
            format!("{:?}", Change::ColourTheme(ColourTheme::HighContrastDark)),
        ]
    );

    // The light card under Appearance Dark: Appearance goes light with it.
    let light = ColourTheme::ALL
        .iter()
        .position(|&t| t == ColourTheme::HighContrastLight)
        .expect("the light card") as i32;
    data.invoke_pick_colour_theme(light);
    scene.settle();
    assert!(
        theme.get_high_contrast() && !theme.get_dark(),
        "the card's light"
    );
    assert_eq!(data.get_appearance(), Appearance::Light);
    assert!(
        saved(&scene).contains(&format!("{:?}", Change::Theme(ThemeMode::Light))),
        "Appearance saved"
    );
}

/// The window's side, saying whether the desktop's animation switch is on.
struct Desktop(bool);

impl NativeWindow for Desktop {
    fn minimise(&self) {}
    fn is_minimised(&self) -> bool {
        false
    }
    fn bring_forward(&self) {}
    fn animations_enabled(&self) -> bool {
        self.0
    }
}

/// Opening Settings shows the card again; with Reduce motion on System the window's motion is
/// the desktop's switch as the window's side says it, and offscreen, with no window side, the
/// motion the window was given stays. A machine with the switch off (CI's Windows runner) once
/// turned a test's motion off at Settings.
#[test]
fn reduce_motion_system_follows_the_windows_side_not_the_machine() {
    let scene = Scene::new(1600, 1000, false, false).expect("scene");
    let theme = scene.ui.global::<Theme>();
    for motion in [true, false] {
        theme.set_motion(motion);
        scene.open("home").expect("home");
        scene.open("settings").expect("settings");
        scene.settle();
        assert_eq!(
            theme.get_motion(),
            motion,
            "offscreen, the motion given stays"
        );
    }
    for desktop in [false, true, false] {
        scene.ctx.set_native(Rc::new(Desktop(desktop)));
        scene.open("home").expect("home");
        scene.open("settings").expect("settings");
        scene.settle();
        assert_eq!(theme.get_motion(), desktop, "the desktop's switch");
    }
}
