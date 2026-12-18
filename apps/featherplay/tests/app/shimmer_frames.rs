//! The seek line's loading shimmer steps on its own 30 fps clock, on the offscreen platform with
//! a frozen clock: presented at 240 Hz while a song loads it redraws about 30 times a second,
//! not at every present, still visibly moves, and its clock rests while the window is away and
//! once the song plays.

use std::time::Duration;

use crate::support::FRAME_60;
use featherplay::offscreen;
use featherplay::ui::{AppWindow, Player, Theme, Together};
use slint::ComponentHandle;

/// A 240 Hz display's frame.
const FRAME_240: Duration = Duration::from_micros(4167);

/// Moves the frozen clock on by `ms` in 60 Hz frames, presenting each.
fn run_for(w: &slint::Window, ms: u64) {
    for _ in 0..ms.div_ceil(16) {
        offscreen::advance(FRAME_60);
        offscreen::present(w).expect("present");
    }
}

/// Presents one second at 240 Hz: the frames that drew something, and the distinct images
/// among them.
fn second_at_240(w: &slint::Window) -> (usize, usize) {
    let mut drawn = 0;
    let mut seen: Vec<Vec<slint::Rgba8Pixel>> = Vec::new();
    for _ in 0..240 {
        offscreen::advance(FRAME_240);
        let p = offscreen::present(w).expect("present");
        if p.damaged > 0 {
            drawn += 1;
            if seen.len() < 8 {
                let cur = offscreen::shown(w).expect("shown");
                if !seen.iter().any(|s| s.as_slice() == cur.as_slice()) {
                    seen.push(cur.as_slice().to_vec());
                }
            }
        }
    }
    (drawn, seen.len())
}

#[test]
fn the_loading_shimmer_moves_at_30_fps_on_a_240_hz_display() {
    let _pump = offscreen::install_presenting().expect("platform");
    let ui = AppWindow::new().expect("window");
    ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
    ui.global::<Theme>().set_motion(true);
    ui.show().expect("show");
    offscreen::freeze_clock();
    let w = ui.window();
    let player = ui.global::<Player>();
    player.set_has_track(true);
    run_for(w, 2000);

    // A song loading: the shimmer runs along the seek line.
    player.set_loading(true);
    run_for(w, 1000);
    let (drawn, distinct) = second_at_240(w);
    assert!(
        (28..=32).contains(&drawn),
        "the shimmer drew {drawn} of 240 frames in a second at 240 Hz"
    );
    assert!(
        distinct >= 3,
        "the shimmer didn't move ({distinct} distinct frames)"
    );

    // Minimized or in the tray: its clock rests and nothing draws.
    ui.global::<Together>().set_window_away(true);
    run_for(w, 300);
    assert_eq!(second_at_240(w).0, 0, "the shimmer drew while away");
    ui.global::<Together>().set_window_away(false);

    // Playing: the shimmer goes and nothing stays armed for it.
    player.set_loading(false);
    run_for(w, 1000);
    let timer = slint::platform::duration_until_next_timer_update();
    assert!(
        timer.is_none(),
        "a timer is still armed once playing: {timer:?}"
    );
    assert_eq!(second_at_240(w).0, 0, "the window drew once playing");
}
