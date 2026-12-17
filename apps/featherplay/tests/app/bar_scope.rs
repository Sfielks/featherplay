//! The player bar's visualizer, on the offscreen platform with fixture data (no window is
//! shown): Settings › Window's Player bar visualizer row switches it and saves it, the search
//! finds the row by "spectrum" and "waveform", a click on the bar's empty space switches
//! nothing, without animation effects it draws nothing and analyses nothing, both modes draw
//! without paths, in their lane beside the moved transport or (in a narrow window) along the
//! bar's foot, never behind a control, the speed pill never switches the layout, off the bar is
//! as it was, the colour rule, and karaoke's horizon.

use featherplay::controller::{AccountAction, Action, Change};
use featherplay::snapshot::Scene;
use featherplay::ui::{
    BarScope, BarScopeMode, BarScopePlace, Immersive, ImmersiveMode, LyricsData, Player, SettingId,
    SettingsData, SettingsSearch, Theme,
};
use featherplay::visualizer;
use featherplay_store::BarVisualizer;
use i_slint_core::accessibility::AccessibilityAction;
use std::ops::ControlFlow;

use i_slint_core::item_tree::ItemRc;
use i_slint_core::items::AccessibleRole;
use i_slint_core::window::WindowInner;
use slint::{
    Color, ComponentHandle, LogicalPosition, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer,
    VecModel,
};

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
    search(&scene, "visualizer");
    pick(&scene, "Bars");
    scene.sound(true).expect("playing");
    scene.settle();
    assert_eq!(
        scene.ui.global::<BarScope>().get_mode(),
        BarScopeMode::Blocks
    );
    // Reduce motion On (as Windows' animation effects off): it stops at once.
    scene
        .ui
        .global::<SettingsData>()
        .invoke_pick_reduce_motion(1);
    scene.settle();
    assert!(!scene.ui.global::<Theme>().get_motion());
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

/// Paths drawn in the player bar, shown.
fn bar_paths(scene: &Scene) -> usize {
    let scale = scene.ui.window().scale_factor();
    let h = scene.ui.window().size().height as f32 / scale;
    let bar_top = h - scene.ui.global::<Theme>().get_bar_clear();
    let root = ItemRc::new_root(WindowInner::from_pub(scene.ui.window()).component());
    let mut n = 0;
    root.visit_descendants(|item| {
        if item.downcast::<i_slint_core::items::Path>().is_some()
            && item.is_visible()
            && label::rect(item).min_y() >= bar_top - 1.0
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
    // modes are plain rectangles across the player bar.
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

/// The player bar on screen: its left and right ends and its top, in logical pixels.
struct BarBox {
    x0: f32,
    x1: f32,
    top: f32,
}

fn bar_box(scene: &Scene) -> BarBox {
    let scale = scene.ui.window().scale_factor();
    let size = scene.ui.window().size();
    let theme = scene.ui.global::<Theme>();
    let inset = theme.get_bar_inset();
    BarBox {
        x0: inset,
        x1: size.width as f32 / scale - inset,
        top: size.height as f32 / scale - theme.get_bar_clear(),
    }
}

/// The pixels (logical x, y) where two frames differ.
fn changed(
    scene: &Scene,
    on: &SharedPixelBuffer<Rgba8Pixel>,
    off: &SharedPixelBuffer<Rgba8Pixel>,
) -> Vec<(f32, f32)> {
    let scale = scene.ui.window().scale_factor();
    let w = on.width() as usize;
    on.as_slice()
        .iter()
        .zip(off.as_slice())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| ((i % w) as f32 / scale, (i / w) as f32 / scale))
        .collect()
}

/// Asserts every changed pixel lies in `x0..x1`, `y0..y1` (1 px of slack), and that there are
/// more than `least`.
fn all_within(
    what: &str,
    px: &[(f32, f32)],
    (x0, x1): (f32, f32),
    (y0, y1): (f32, f32),
    least: usize,
) {
    assert!(
        px.len() > least,
        "{what} draws next to nothing ({})",
        px.len()
    );
    for &(x, y) in px {
        assert!(
            x >= x0 - 1.0 && x <= x1 + 1.0 && y >= y0 - 1.0 && y <= y1 + 1.0,
            "{what} drew at {x},{y}, outside {x0}..{x1}, {y0}..{y1}"
        );
    }
}

/// Where the bar's right-hand group starts: its leftmost button.
fn group_x(scene: &Scene, bar: &BarBox) -> f32 {
    ["Lyrics", "Not for me", "Like", "Mute", "Up next"]
        .into_iter()
        .flat_map(|l| label::rects(scene, l))
        .filter(|r| r.min_y() >= bar.top)
        .map(|r| r.min_x())
        .fold(f32::INFINITY, f32::min)
}

fn frame(scene: &Scene) -> SharedPixelBuffer<Rgba8Pixel> {
    scene.ui.window().take_snapshot().expect("frame")
}

#[test]
fn in_its_lane_it_draws_in_a_well_beside_the_transport_and_off_the_bar_is_unchanged() {
    let scene = Scene::new(1100, 800, true, false).expect("scene");
    // A tray, so no mini player button: the same right-hand group on every OS.
    scene.ui.global::<SettingsData>().set_has_tray(true);
    scene.open("home").expect("page");
    for w in [1100, 1568, 2560] {
        support::resize(scene.ui.window(), w, 800);
        scene.settle();
        let off = frame(&scene);
        let previous_off = label::rects(&scene, "Previous")[0];
        let bar = bar_box(&scene);
        let data = scene.ui.global::<BarScope>();
        // The title 112 to 240 px from x 84, the 280 px middle column 20 px after it (the
        // transport centred over it, Previous after Shuffle), the lane 24 px after that.
        let title = ((bar.x1 - bar.x0 - 1000.0) / 2.0).clamp(112.0, 240.0);
        let column = bar.x0 + 84.0 + title + 20.0;
        let lane = (column + 280.0 + 24.0, group_x(&scene, &bar) - 24.0);
        let mut frames = Vec::new();
        for (mode, choice, pad) in [
            (BarVisualizer::Blocks, 1, 10.0),
            (BarVisualizer::Line, 2, 8.0),
        ] {
            scene
                .ui
                .global::<SettingsData>()
                .invoke_pick_bar_visualizer(choice);
            visualizer::show_still(&scene.ui, mode);
            scene.settle();
            let what = format!("{mode:?} at {w}");
            assert_eq!(data.get_place(), BarScopePlace::Lane, "{what}");
            let previous = label::rects(&scene, "Previous")[0];
            assert!(
                (previous.min_x() - (column + 20.0 + 48.0)).abs() < 1.0,
                "{what}: the transport isn't beside the title ({} for {column})",
                previous.min_x()
            );
            assert!(
                (data.get_span() - (lane.1 - lane.0 - 2.0 * pad)).abs() < 1.0,
                "{what}: fitted to {}, the lane is {lane:?}",
                data.get_span()
            );
            if mode == BarVisualizer::Blocks {
                assert!(data.get_peaks().iter().any(|p| p > 0.0), "{what}: no peaks");
            }
            frames.push(frame(&scene));
        }
        // The layout is the same in both: what differs between Bars and Line is what each
        // draws, and all of it is inside the well.
        all_within(
            &format!("at {w}"),
            &changed(&scene, &frames[0], &frames[1]),
            lane,
            (bar.top + 16.0, bar.top + 72.0),
            2000,
        );
        scene
            .ui
            .global::<SettingsData>()
            .invoke_pick_bar_visualizer(0);
        scene.settle();
        assert_eq!(data.get_mode(), BarScopeMode::Off);
        assert!(data.get_peaks().iter().all(|p| p == 0.0), "Off kept peaks");
        scene.settle();
        assert_eq!(label::rects(&scene, "Previous")[0], previous_off, "at {w}");
        assert!(
            changed(&scene, &frame(&scene), &off).is_empty(),
            "off again, the bar at {w} isn't as it was"
        );
    }
}

#[test]
fn at_rest_the_lane_keeps_a_floor_of_stubs_or_a_midline() {
    let scene = Scene::new(1568, 800, true, false).expect("scene");
    scene.ui.global::<SettingsData>().set_has_tray(true);
    scene.open("home").expect("page");
    scene.settle();
    let bar = bar_box(&scene);
    let data = scene.ui.global::<BarScope>();
    let rest = |n: usize| ModelRc::new(VecModel::from(vec![0.0f32; n]));

    // Bars, every band at rest (a pause): against the empty well, a 2 px stub per bar 6 px off
    // its floor, and nothing taller.
    scene
        .ui
        .global::<SettingsData>()
        .invoke_pick_bar_visualizer(1);
    visualizer::show_still(&scene.ui, BarVisualizer::Blocks);
    scene.settle();
    let n = data.get_bars().row_count();
    data.set_bars(rest(0));
    data.set_peaks(rest(0));
    scene.settle();
    let empty = frame(&scene);
    data.set_bars(rest(n));
    data.set_peaks(rest(n));
    scene.settle();
    let floor = bar.top + 16.0 + 56.0 - 6.0;
    let stubs = changed(&scene, &frame(&scene), &empty);
    all_within(
        "the stubs",
        &stubs,
        (0.0, f32::MAX),
        (floor - 2.0, floor),
        100,
    );

    // Line, faded out: against the well with no line, one 1 px midline across its middle.
    scene
        .ui
        .global::<SettingsData>()
        .invoke_pick_bar_visualizer(2);
    visualizer::show_still(&scene.ui, BarVisualizer::Line);
    scene.settle();
    data.set_line_on(false);
    data.set_line_alpha(1.0);
    scene.settle();
    let empty = frame(&scene);
    data.set_line_alpha(0.0);
    scene.settle();
    let mid = bar.top + 16.0 + 28.0;
    let line = changed(&scene, &frame(&scene), &empty);
    all_within(
        "the midline",
        &line,
        (0.0, f32::MAX),
        (mid - 1.0, mid + 1.0),
        100,
    );
}

#[test]
fn under_about_1050_px_the_layout_stays_and_it_runs_along_the_bars_foot() {
    let scene = Scene::new(1000, 800, true, false).expect("scene");
    scene.open("home").expect("page");
    scene.settle();
    let off = frame(&scene);
    let previous_off = label::rects(&scene, "Previous")[0];
    let bar = bar_box(&scene);
    let data = scene.ui.global::<BarScope>();
    for mode in [BarVisualizer::Blocks, BarVisualizer::Line] {
        visualizer::show_still(&scene.ui, mode);
        scene.settle();
        assert_eq!(data.get_place(), BarScopePlace::Strip, "{mode:?}");
        assert_eq!(
            label::rects(&scene, "Previous")[0],
            previous_off,
            "{mode:?} moved the transport"
        );
        assert!((data.get_span() - (bar.x1 - bar.x0 - 48.0)).abs() < 1.0);
        let px = changed(&scene, &frame(&scene), &off);
        all_within(
            &format!("{mode:?}"),
            &px,
            (bar.x0 + 24.0, bar.x1 - 24.0),
            (bar.top + 76.0, bar.top + 86.0),
            500,
        );
    }
    data.set_mode(BarScopeMode::Off);
    scene.settle();
    assert!(
        changed(&scene, &frame(&scene), &off).is_empty(),
        "off, the bar isn't as it was"
    );
}

#[test]
fn the_speed_pill_narrows_the_lane_but_never_switches_the_layout() {
    // Just over the lane's least room: whether the lane shows is counted without the pills,
    // so one coming or going can't make the bar flicker between its layouts.
    let scene = Scene::new(1100, 800, true, false).expect("scene");
    // A tray, so no mini player button: the same right-hand group on every OS.
    scene.ui.global::<SettingsData>().set_has_tray(true);
    scene.open("home").expect("page");
    scene.settle();
    visualizer::show_still(&scene.ui, BarVisualizer::Blocks);
    scene.settle();
    let data = scene.ui.global::<BarScope>();
    assert_eq!(data.get_place(), BarScopePlace::Lane);
    let previous = label::rects(&scene, "Previous")[0];
    let span = data.get_span();
    let player = scene.ui.global::<Player>();
    player.set_speed(3);
    scene.settle();
    assert!(label::shows(&scene, "Playback speed, 1.25×"), "no pill");
    assert_eq!(
        data.get_place(),
        BarScopePlace::Lane,
        "the pill switched the layout"
    );
    assert_eq!(label::rects(&scene, "Previous")[0], previous);
    assert!(
        data.get_span() < span - 20.0,
        "the pill didn't narrow the lane"
    );
    player.set_speed(2);
    scene.settle();
    assert_eq!(data.get_span(), span);
}

#[test]
fn the_ink_sweeps_gold_toward_red_and_takes_the_themes_own_accent_when_neutral() {
    let scene = Scene::new(1100, 800, true, false).expect("scene");
    scene.theme(true);
    scene.settle();
    let data = scene.ui.global::<BarScope>();
    let hsv = |c: Color| c.to_hsva();
    // How far the ink's hue turns across the span, in degrees.
    let sweep = |mark: Color| {
        let turn = hsv(data.invoke_ink(mark, 1.0)).hue - hsv(data.invoke_ink(mark, 0.0)).hue;
        (turn + 540.0) % 360.0 - 180.0
    };
    let hue = |h: f32| Color::from_hsva(h, 0.6, 0.8, 1.0);
    // Gold (as the karaoke screenshot's cover, 46 deg) and orange go toward red; +28 from 8 to
    // 75 deg would turn them olive. Red, green and blue keep +28.
    for h in [10.0, 30.0, 46.0, 73.0] {
        assert!(
            (sweep(hue(h)) + 16.0).abs() < 1.5,
            "{h} deg sweeps {}",
            sweep(hue(h))
        );
    }
    for h in [0.0, 4.0, 80.0, 120.0, 220.0] {
        assert!(
            (sweep(hue(h)) - 28.0).abs() < 1.5,
            "{h} deg sweeps {}",
            sweep(hue(h))
        );
    }
    let gold = Color::from_rgb_u8(0xB8, 0xA3, 0x5C);
    assert!((hsv(data.invoke_ink(gold, 0.0)).hue - hsv(gold).hue).abs() < 1.5);

    // Neutral (black-and-white art): the theme's own accent at 60 % of its saturation and 66 %
    // lightness on dark, never grey; a grey mark the same.
    let theme = scene.ui.global::<Theme>();
    let plain = hsv(theme.get_plain_accent());
    let hsl = |c: Color| {
        let v = hsv(c);
        let l = v.value * (1.0 - v.saturation / 2.0);
        let s = if l <= 0.0 || l >= 1.0 {
            0.0
        } else {
            (v.value - l) / l.min(1.0 - l)
        };
        (v.hue, s, l)
    };
    let (_, plain_s, _) = hsl(theme.get_plain_accent());
    let grey = Color::from_rgb_u8(0x80, 0x80, 0x80);
    theme.set_follow(true);
    theme.set_follow_neutral(true);
    for mark in [gold, grey] {
        let (h, s, l) = hsl(data.invoke_ink(mark, 0.0));
        let dh = (h - plain.hue + 540.0) % 360.0 - 180.0;
        assert!(
            dh.abs() < 1.5 && (s - plain_s * 0.6).abs() < 0.02 && (l - 0.66).abs() < 0.02,
            "{h} {s} {l}"
        );
        assert!(
            (sweep(mark) - 10.0).abs() < 1.5,
            "neutral drifts {}",
            sweep(mark)
        );
    }
    scene.theme(false);
    scene.settle();
    theme.set_follow(true);
    theme.set_follow_neutral(true);
    assert!(
        (hsl(data.invoke_ink(gold, 0.0)).2 - 0.42).abs() < 0.02,
        "light"
    );
}

#[test]
fn immersive_mode_keeps_the_visualizer_at_the_windows_foot() {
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
    assert!(
        visualizer::runs(),
        "immersive mode stopped the visualizer kept at the window's foot"
    );
    assert!(
        visualizer::analyses(),
        "immersive mode stopped the visualizer's analysis"
    );
    immersive.invoke_reveal();
    scene.settle();
    assert!(
        visualizer::runs(),
        "the controls are back, the clock doesn't run"
    );
}

/// The bars as they are, against the same frame with every bar (and peak) at rest.
fn bars_drawn(scene: &Scene) -> Vec<(f32, f32)> {
    let data = scene.ui.global::<BarScope>();
    let on = frame(scene);
    let rest = ModelRc::new(VecModel::from(vec![0.0f32; data.get_bars().row_count()]));
    data.set_bars(rest.clone());
    data.set_peaks(rest);
    scene.settle();
    let off = frame(scene);
    visualizer::show_still(&scene.ui, BarVisualizer::Blocks);
    scene.settle();
    changed(scene, &on, &off)
}

#[test]
fn karaoke_draws_a_mirrored_horizon_and_gives_way_to_the_controls() {
    // SAFETY: set before anything reads it, on the test's only thread so far.
    unsafe { std::env::set_var("FEATHERPLAY_FIXTURES", "demo") };
    let (w, h) = (1568.0f32, 882.0f32);
    let scene = Scene::new(w as u32, h as u32, true, false).expect("scene");
    scene.play(false).expect("player");
    scene.open("now-playing").expect("now playing");
    scene.settle();
    scene.ui.global::<LyricsData>().invoke_toggle_view();
    scene.settle();
    scene
        .ui
        .global::<SettingsData>()
        .invoke_pick_bar_visualizer(1);
    visualizer::show_still(&scene.ui, BarVisualizer::Blocks);
    scene.settle();
    let immersive = scene.ui.global::<Immersive>();
    immersive.invoke_enter(ImmersiveMode::Karaoke);
    immersive.invoke_hide_controls();
    scene.settle();
    // The band is made as a frame is.
    frame(&scene);
    scene.settle();
    let data = scene.ui.global::<BarScope>();
    assert_eq!(data.get_place(), BarScopePlace::Horizon);
    // One side's worth: 46 % of the width, at a 14 px slot.
    assert_eq!(data.get_bars().row_count(), 52);

    // Under the line, between 4 % and 96 % of the width, as tall as 8.5 % of the stage at most
    // (75 px here) over the hairline.
    let px = bars_drawn(&scene);
    let foot = h - scene.ui.global::<Theme>().get_bar_inset();
    let tallest = h * 0.085;
    all_within(
        "the horizon",
        &px,
        (w * 0.04, w * 0.96),
        (foot - 3.0 - tallest - 1.0, foot),
        2000,
    );
    assert!(
        px.iter().any(|p| foot - p.1 > tallest * 0.8),
        "the bars don't rise to the stage's floor height"
    );
    // Mirrored about the centre: as much drawn either side, tall in the middle (the bass)
    // and low toward the ends.
    let cx = w / 2.0;
    let left = px.iter().filter(|p| p.0 < cx).count();
    assert!(
        left.abs_diff(px.len() - left) * 20 < px.len(),
        "not mirrored: {left} of {} left of the centre",
        px.len()
    );
    let tallest = |near: f32, far: f32| {
        px.iter()
            .filter(|p| (near..far).contains(&(p.0 - cx).abs()))
            .map(|p| foot - p.1)
            .fold(0.0f32, f32::max)
    };
    let (middle, ends) = (tallest(0.0, w * 0.1), tallest(w * 0.38, w * 0.46));
    assert!(
        middle > 30.0 && ends < middle * 0.3,
        "it doesn't fade toward the ends: {middle} px in the middle, {ends} px at the ends"
    );

    // The controls back: the horizon fades away and the bar's own view, in its lane, takes
    // the span, so nothing is drawn outside the lane.
    immersive.invoke_reveal();
    scene.settle();
    assert_eq!(data.get_place(), BarScopePlace::Lane);
    let bar = bar_box(&scene);
    let title = ((bar.x1 - bar.x0 - 1000.0) / 2.0).clamp(112.0, 240.0);
    let lane0 = bar.x0 + 84.0 + title + 20.0 + 280.0 + 24.0;
    all_within(
        "with the controls back",
        &bars_drawn(&scene),
        (lane0, group_x(&scene, &bar) - 24.0),
        (bar.top + 16.0, bar.top + 72.0),
        100,
    );
}
