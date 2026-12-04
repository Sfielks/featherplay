//! The player bar's visualizer, on the offscreen platform with fixture data (no window is
//! shown): Settings › Window's Player bar visualizer row switches it and saves it, the search
//! finds the row by "spectrum" and "waveform", a click on the bar's empty space switches
//! nothing, without animation effects it draws nothing and analyses nothing, and both modes
//! draw only on the seek line.

use featherplay::controller::{AccountAction, Action, Change};
use featherplay::snapshot::Scene;
use featherplay::ui::{BarScope, BarScopeMode, SettingId, SettingsData, SettingsSearch, Theme};
use featherplay::visualizer;
use featherplay_store::BarVisualizer;
use i_slint_core::accessibility::AccessibilityAction;
use std::ops::ControlFlow;

use i_slint_core::item_tree::ItemRc;
use i_slint_core::items::AccessibleRole;
use i_slint_core::window::WindowInner;
use slint::{ComponentHandle, LogicalPosition};

use crate::support::{self, label};

/// The visualizer choices the window saved since the last call.
fn saved(scene: &Scene) -> Vec<BarVisualizer> {
    scene
        .take_actions()
        .into_iter()
        .filter_map(|a| match a {
            Action::Account(AccountAction::Set(Change::BarVisualizer(v))) => Some(v),
            _ => None,
        })
        .collect()
}

/// Opens Settings filtered by `query`.
fn search(scene: &Scene, query: &str) {
    scene.open("settings").expect("settings");
    scene.settle();
    support::settle_settings(scene);
    scene
        .ui
        .global::<SettingsSearch>()
        .invoke_edited(query.into());
    scene.settle();
}

/// Presses the visualizer row's choice `name` (the search shows only that row).
fn pick(scene: &Scene, name: &str) {
    let tabs = label::shown_where(scene, |item, l| {
        l == name && item.accessible_role() == AccessibleRole::Tab
    });
    assert_eq!(tabs.len(), 1, "{name}");
    tabs[0].accessible_action(&AccessibilityAction::Default);
    scene.settle();
    support::settle_settings(scene);
}

#[test]
fn the_settings_row_switches_and_saves_it_and_a_click_on_the_bar_doesnt() {
    let scene = Scene::new(1400, 800, true, false).expect("scene");
    scene.open("home").expect("page");
    scene.settle();
    scene.take_actions();
    let data = scene.ui.global::<BarScope>();
    assert_eq!(data.get_mode(), BarScopeMode::Off, "off by default");

    // Between the song and the transport, in the bar's upper half: 0.9.0's empty space.
    let previous = label::rects(&scene, "Previous")[0];
    support::click(
        &scene,
        LogicalPosition::new(previous.min_x() - 120.0, previous.min_y() + 4.0),
    );
    scene.settle();
    assert_eq!(
        data.get_mode(),
        BarScopeMode::Off,
        "the bar's click switched it"
    );
    assert!(saved(&scene).is_empty());

    for query in ["spectrum", "waveform", "visualizer"] {
        search(&scene, query);
        let hit = scene
            .ui
            .global::<SettingsSearch>()
            .invoke_hit(SettingId::BarVisualizer);
        assert!(!hit.hidden, "{query} doesn't find the row");
    }
    pick(&scene, "Bars");
    assert_eq!(data.get_mode(), BarScopeMode::Blocks);
    assert_eq!(scene.ui.global::<SettingsData>().get_bar_visualizer(), 1);
    search(&scene, "visualizer");
    pick(&scene, "Line");
    assert_eq!(data.get_mode(), BarScopeMode::Line);
    assert_eq!(saved(&scene), [BarVisualizer::Blocks, BarVisualizer::Line]);
    assert_eq!(
        featherplay::pages::settings::bar_visualizer(),
        BarVisualizer::Line
    );
}

#[test]
fn without_animation_effects_it_draws_and_analyses_nothing_and_keeps_the_choice() {
    let scene = Scene::new(1400, 800, true, false).expect("scene");
    scene.ui.global::<Theme>().set_motion(false);
    search(&scene, "visualizer");
    pick(&scene, "Bars");
    scene.sound(true).expect("playing");
    scene.settle();
    assert_eq!(
        scene.ui.global::<BarScope>().get_mode(),
        BarScopeMode::Off,
        "draws without motion"
    );
    assert!(!visualizer::runs(), "its clock runs without motion");
    assert!(!visualizer::analyses(), "it analyses without motion");
    assert_eq!(
        featherplay::pages::settings::bar_visualizer(),
        BarVisualizer::Blocks,
        "the choice isn't kept"
    );
    assert_eq!(scene.ui.global::<SettingsData>().get_bar_visualizer(), 1);
}

/// Paths drawn in the window's bottom stretch (the player bar), shown.
fn bar_paths(scene: &Scene) -> usize {
    let bottom = scene.ui.window().size().height as f32 / scene.ui.window().scale_factor() - 30.0;
    let root = ItemRc::new_root(WindowInner::from_pub(scene.ui.window()).component());
    let mut n = 0;
    root.visit_descendants(|item| {
        if item.downcast::<i_slint_core::items::Path>().is_some()
            && item.is_visible()
            && label::rect(item).min_y() >= bottom
        {
            n += 1;
        }
        ControlFlow::<()>::Continue(())
    });
    n
}

#[test]
fn bars_and_line_draw_with_no_path() {
    // A path set anew each frame made the GPU renderer open another 64 MB heap at 4K: both
    // modes are plain rectangles on the bar's floor.
    let scene = Scene::new(1400, 800, true, false).expect("scene");
    scene.open("home").expect("page");
    scene.settle();
    let before = bar_paths(&scene);
    for mode in [BarVisualizer::Blocks, BarVisualizer::Line] {
        visualizer::show_still(&scene.ui, mode);
        scene.settle();
        scene.ui.window().take_snapshot().expect("frame");
        assert_eq!(bar_paths(&scene), before, "{mode:?} draws a path");
    }
}

#[test]
fn bars_and_line_draw_only_on_the_seek_line() {
    // Clear of the cover, the title, the times and every button: only on the seek line's
    // span, at most 12 px (11 and the bar's 1 px rounding) above and below its middle.
    let scene = Scene::new(1400, 800, true, false).expect("scene");
    scene.open("home").expect("page");
    scene.settle();
    let frame = || scene.ui.window().take_snapshot().expect("frame");
    let off = frame();
    let seek = label::rects(&scene, "Seek")[0];
    let scale = scene.ui.window().scale_factor();
    let data = scene.ui.global::<BarScope>();
    assert!(
        (data.get_span() - seek.width()).abs() < 1.0,
        "fitted to {}",
        data.get_span()
    );
    for mode in [BarVisualizer::Blocks, BarVisualizer::Line] {
        visualizer::show_still(&scene.ui, mode);
        scene.settle();
        let on = frame();
        let w = on.width() as usize;
        let changed: Vec<(f32, f32)> = on
            .as_slice()
            .iter()
            .zip(off.as_slice())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| ((i % w) as f32 / scale, (i / w) as f32 / scale))
            .collect();
        assert!(changed.len() > 500, "{mode:?} draws next to nothing");
        let mid = seek.center().y;
        for &(x, y) in &changed {
            assert!(
                x >= seek.min_x() - 1.0 && x <= seek.max_x() + 1.0 && (y - mid).abs() <= 13.0,
                "{mode:?} drew at {x},{y}, off the seek line {seek:?}"
            );
        }
        data.set_mode(BarScopeMode::Off);
        scene.settle();
    }
}

#[test]
fn immersive_mode_hiding_the_bar_stops_it() {
    let scene = Scene::new(1400, 800, true, false).expect("scene");
    search(&scene, "visualizer");
    pick(&scene, "Bars");
    scene.sound(true).expect("playing");
    scene.settle();
    assert!(
        visualizer::runs(),
        "playing, Bars on, the clock doesn't run"
    );
    let immersive = scene.ui.global::<featherplay::ui::Immersive>();
    immersive.set_active(true);
    immersive.invoke_hide_controls();
    scene.settle();
    assert!(!visualizer::runs(), "the bar is hidden, the clock runs");
    assert!(!visualizer::analyses(), "the bar is hidden, it analyses");
    immersive.invoke_reveal();
    scene.settle();
    assert!(visualizer::runs(), "the bar is back, the clock doesn't run");
}
