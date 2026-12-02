//! The player bar's visualizer, on the offscreen platform with fixture data (no window is
//! shown): a click on the bar's empty space cycles it off, blocks, line and off again, and each
//! choice is saved; a click on a control or on the song doesn't.

use featherplay::controller::{AccountAction, Action, Change};
use featherplay::snapshot::Scene;
use featherplay::ui::{BarScope, BarScopeMode};
use featherplay_store::BarVisualizer;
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

#[test]
fn a_click_on_the_bars_empty_space_cycles_the_visualizer_and_saves_it() {
    let scene = Scene::new(1400, 800, true, false).expect("scene");
    scene.open("home").expect("page");
    scene.settle();
    scene.take_actions();
    let data = scene.ui.global::<BarScope>();
    assert_eq!(data.get_mode(), BarScopeMode::Off, "off by default");

    // Between the song and the transport, in the bar's upper half: nothing of its own there.
    let previous = label::rects(&scene, "Previous")[0];
    let empty = LogicalPosition::new(previous.min_x() - 120.0, previous.min_y() + 4.0);
    let mut seen = Vec::new();
    for _ in 0..3 {
        support::click(&scene, empty);
        scene.settle();
        seen.push(data.get_mode());
    }
    assert_eq!(
        seen,
        [BarScopeMode::Blocks, BarScopeMode::Line, BarScopeMode::Off]
    );
    assert_eq!(
        saved(&scene),
        [
            BarVisualizer::Blocks,
            BarVisualizer::Line,
            BarVisualizer::Off
        ]
    );

    // A control in the bar keeps its own click.
    label::press(&scene, "Previous");
    assert_eq!(data.get_mode(), BarScopeMode::Off, "Previous cycled it");
    assert!(saved(&scene).is_empty());
}
