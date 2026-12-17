//! The bar visualizer and the playing mark draw on one clock. Both step 30 times a second, and
//! on two clocks out of step the window drew 60 frames a second at 4K, the mark's and the
//! bars' in turn, and where they fell in one frame, the box around both (the Up next card's
//! mark at the top and the bar's lane at the foot, 4.8 Mpx) once a second (2026-12-17). While
//! the visualizer's clock runs it steps the mark too, and the mark's own clock rests.

use featherplay::ui::Mark;
use featherplay::visualizer;
use featherplay_store::BarVisualizer;
use slint::ComponentHandle;

use crate::support::step;

#[test]
fn the_playing_mark_steps_on_the_visualizers_clock_and_draws_no_frame_between() {
    // Now playing at 4K 150 %, the sound playing: Up next's card shows the playing mark.
    let scene = crate::lyrics_frames::scene();
    let mark = scene.ui.global::<Mark>();
    let before = mark.get_frame();
    for _ in 0..30 {
        step(&scene);
    }
    assert!(
        mark.get_frame() > before,
        "the playing mark doesn't step on Now playing"
    );
    // Two frames (8 ms) off the mark's beat, the visualizer comes on.
    step(&scene);
    step(&scene);
    visualizer::set(&scene.ctx, BarVisualizer::Line);
    assert!(
        visualizer::runs(),
        "playing, Line on, the clock doesn't run"
    );

    // 2 s at 240 Hz.
    let (mut marked, mut ticked, mut drawn) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..500 {
        let (frame, ticks) = (mark.get_frame(), visualizer::ticks());
        let f = step(&scene);
        if mark.get_frame() != frame {
            marked.push(i);
        }
        if visualizer::ticks() != ticks {
            ticked.push(i);
        }
        if f.damaged > 0 {
            drawn.push(i);
        }
    }
    assert!(
        (55..=65).contains(&ticked.len()),
        "the visualizer's clock ticked {} times in 2 s, not about 60",
        ticked.len()
    );
    assert_eq!(
        marked, ticked,
        "the playing mark steps on a clock of its own, out of step with the visualizer's"
    );
    // Between ticks only what moves on its own: the bar's time and its seek bar, about twice a
    // second (on two clocks, the mark's 60 frames were there too). The first frame shows the
    // lane's line.
    let between: Vec<_> = drawn
        .iter()
        .filter(|&&i| i > 0 && !ticked.contains(&i))
        .collect();
    assert!(
        between.len() <= 6,
        "{} of {} frames drawn between the clock's ticks (at steps {between:?})",
        between.len(),
        drawn.len()
    );
    // The clock stops with the visualizer, and the mark's own takes over.
    visualizer::set(&scene.ctx, BarVisualizer::Off);
    assert!(
        !visualizer::runs(),
        "Off, the visualizer's clock still runs"
    );
    let before = mark.get_frame();
    for _ in 0..30 {
        step(&scene);
    }
    assert!(
        mark.get_frame() > before,
        "with the visualizer off, the playing mark stopped"
    );
}
