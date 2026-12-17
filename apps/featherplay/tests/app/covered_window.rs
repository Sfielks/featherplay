//! The window wholly covered by other windows, but not minimised (`src/cover.rs`): nothing of
//! it shows, so the visualizer's clock, the playing mark's and the bar's seek line rest and no
//! frame is drawn, where they went on drawing 30 frames a second (0.10.2 and 0.11.0's test
//! build too). Uncovered, it draws at once and the clocks run again. (The winit backend's held
//! redraws, its change 10, are a real window's: the offscreen window has no frame throttle.)

use featherplay::cover;
use featherplay::ui::Mark;
use featherplay::visualizer;
use featherplay_store::BarVisualizer;
use slint::ComponentHandle;

use crate::support::step;

#[test]
fn a_covered_window_rests_its_clocks_and_draws_again_once_uncovered() {
    // Now playing at 4K 150 %, the sound playing: the playing mark and the visualizer's line.
    let scene = crate::lyrics_frames::scene();
    visualizer::set(&scene.ctx, BarVisualizer::Line);
    for _ in 0..30 {
        step(&scene);
    }
    assert!(
        visualizer::runs(),
        "playing, Line on, the clock doesn't run"
    );
    let mark = scene.ui.global::<Mark>();

    cover::set(&scene.ctx, true);
    let (frame, ticks) = (mark.get_frame(), visualizer::ticks());
    // 2 s at 240 Hz; the first few frames may still show the line coming to rest.
    let drawn: Vec<_> = (0..500)
        .filter(|_| step(&scene).damaged > 0)
        .filter(|&i| i >= 8)
        .collect();
    assert!(!visualizer::runs(), "covered, the visualizer's clock runs");
    assert_eq!(visualizer::ticks(), ticks, "covered, the visualizer ticked");
    assert_eq!(mark.get_frame(), frame, "covered, the playing mark stepped");
    assert!(
        drawn.is_empty(),
        "covered, {} frames were drawn (at steps {drawn:?})",
        drawn.len()
    );

    cover::set(&scene.ctx, false);
    assert!(
        step(&scene).damaged > 0,
        "uncovered, the window isn't drawn at once"
    );
    assert!(
        visualizer::runs(),
        "uncovered, the visualizer's clock doesn't run"
    );
    for _ in 0..30 {
        step(&scene);
    }
    assert!(
        visualizer::ticks() > ticks,
        "uncovered, the visualizer doesn't tick"
    );
    assert!(
        mark.get_frame() > frame,
        "uncovered, the playing mark doesn't step"
    );
}
