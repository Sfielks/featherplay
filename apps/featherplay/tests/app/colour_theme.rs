//! The colour themes, on the offscreen platform with fixture data (no window is shown): a theme
//! picked on Settings' Theme row colours the window in its palette, brings its own light or
//! dark, and takes its own accent; it's saved; back to the default, the greys, the Appearance
//! setting's mode and the cover's accent come back.

use featherplay::controller::{AccountAction, Action, Change};
use featherplay::snapshot::Scene;
use featherplay::ui::{SettingsData, Theme};
use featherplay_store::{Accent, ColourTheme};
use slint::{Color, ComponentHandle};

use crate::support::label;

/// The theme and accent choices the window saved since the last call.
fn saved(scene: &Scene) -> (Vec<ColourTheme>, Vec<Accent>) {
    let (mut themes, mut accents) = (Vec::new(), Vec::new());
    for a in scene.take_actions() {
        match a {
            Action::Account(AccountAction::Set(Change::ColourTheme(t))) => themes.push(t),
            Action::Account(AccountAction::Set(Change::Accent(a))) => accents.push(a),
            _ => {}
        }
    }
    (themes, accents)
}

#[test]
fn a_theme_colours_the_window_brings_its_mode_and_accent_and_is_saved() {
    // Wide enough for Settings' section index, whose "Window" scrolls to the Theme row once
    // the page has made its sections below the fold, one a tick after its first frame.
    let scene = Scene::new(1920, 1600, true, false).expect("scene");
    scene.open("settings").expect("settings");
    scene.settle();
    for _ in 0..12 {
        scene.ui.window().take_snapshot().expect("snapshot");
        std::thread::sleep(std::time::Duration::from_millis(2));
        scene.settle_once();
    }
    label::press(&scene, "Window");
    scene.settle();
    scene.take_actions();
    let theme = scene.ui.global::<Theme>();
    assert!(!theme.get_themed() && theme.get_dark(), "the default, dark");
    // A light palette: its page, light, and Latte's own (text-deep) Mauve.
    label::press(&scene, "Catppuccin Latte");
    assert!(theme.get_themed());
    assert!(!theme.get_dark(), "Latte is light");
    assert_eq!(theme.get_ground(), Color::from_rgb_u8(0xEF, 0xF1, 0xF5));
    assert_eq!(theme.get_accent(), Color::from_rgb_u8(0x7C, 0x3D, 0xD4));
    assert_eq!(
        saved(&scene),
        (vec![ColourTheme::CatppuccinLatte], vec![Accent::Theme])
    );
    let data = scene.ui.global::<SettingsData>();
    assert_eq!(data.get_colour_theme(), 4, "Latte's card is picked");

    // Another theme keeps the accent choice, now its palette's.
    label::press(&scene, "Dracula");
    assert!(theme.get_dark(), "Dracula is dark");
    assert_eq!(theme.get_accent(), Color::from_rgb_u8(0xBD, 0x93, 0xF9));
    assert_eq!(saved(&scene), (vec![ColourTheme::Dracula], vec![]));

    // Back to the default: the greys, the Appearance setting's dark, the cover's accent.
    label::press(&scene, "Default");
    assert!(!theme.get_themed() && theme.get_dark());
    assert_eq!(theme.get_ground(), Color::from_rgb_u8(0x0F, 0x0F, 0x0F));
    assert_eq!(
        saved(&scene),
        (vec![ColourTheme::Default], vec![Accent::Cover])
    );
}
