//! Diagnostic for an optimised probe build. The virtual clock drives wheel
//! easing at 120 Hz. Wall times cover input and frame preparation through
//! Rune's paint list, excluding rasterisation, presentation and test checks.

use std::time::Instant;

use rune::{WheelEvent, tooling::HeadlessScopeGuard};

use super::ceilings::{long_queue, settle, window};

#[test]
#[ignore = "timing diagnostic, run alone on an idle machine"]
#[allow(clippy::print_stderr, reason = "report the requested timing samples")]
fn queue_wheel_frames() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(long_queue());
    let key = "queue-scroll";
    let (x, y) = rt.find(key).unwrap();
    let height = rt.presented(key).unwrap().0[3];

    // Warm up once, then report three independent trips down and back up.
    for pass in 0..=3 {
        let mut times = Vec::with_capacity(360);
        let mut commits = 0;
        for sign in [-1., 1.] {
            let mut last = rt.scroll_offset_f64(key).unwrap().1;
            let mut moved = 0;
            let wheel = WheelEvent::new(0., sign * 240.)
                .at(x, y)
                .notch(true)
                .ticks(Some(sign * 4.));
            for frame in 0..180 {
                let before = rt.stats.commits;
                let start = Instant::now();
                // Four notches every 33 ms for a second, then let the glide end.
                if frame < 120 && frame % 4 == 0 {
                    rt.wheel_event(wheel);
                }
                rt.frame(1. / 120.);
                let elapsed = start.elapsed();
                let offset = rt.scroll_offset_f64(key).unwrap().1;
                if (offset - last).abs() > 0.001 {
                    times.push(elapsed);
                    moved += 1;
                }
                commits += rt.stats.commits - before;
                last = offset;
            }
            assert!(moved > 30, "the 30 wheel inputs moved only {moved} frames");
            rt.pointer_leave();
            settle(&mut rt);
            let offset = rt.scroll_offset_f64(key).unwrap().1;
            if sign < 0. {
                assert!(offset > 3. * f64::from(height), "stopped at {offset}");
            } else {
                assert!(offset < 1. && rt.find("upcoming-0").is_some());
            }
        }
        if pass > 0 {
            times.sort_unstable();
            let ms = |p: usize| times[(times.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.;
            let late = times.iter().filter(|t| t.as_secs_f64() > 1. / 120.).count();
            eprintln!(
                "4K queue pass {pass}, {} moving frames, {commits} commits, wall ms p50 {:.3} p95 {:.3} max {:.3}, {late} over 8.33 ms",
                times.len(),
                ms(50),
                ms(95),
                ms(100)
            );
        }
    }
}
