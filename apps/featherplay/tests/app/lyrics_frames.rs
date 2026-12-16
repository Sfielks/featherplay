//! The lyrics' motion at 4K 150 %, under the user's conditions: real-length lyrics (80 lines,
//! some wrapping, `FEATHERPLAY_FIXTURE_LYRICS`), art on every cover (`support::fixture_covers`),
//! the song playing with sound (the playing marks step), the side panel on its Lyrics tab. A
//! line's glide there and in the full view, and the full view's toggle both ways, each frame
//! timed in this thread's CPU time on a frozen clock stepped 4 ms (240 Hz), through the app's
//! own present path (`offscreen::install_presenting`). The ceilings hold in optimised builds,
//! with the cover's field under the page (drawn again under every glide and every frame of
//! the toggle). Also Now playing's Up next card sliding away and back over the full view.

use std::time::Duration;

use crate::support::{
    FRAME_60, FRAME_240, Frame1, fixture_covers, idle, long_lyrics, quantile, resize, step,
    three_tries,
};
use featherplay::offscreen;
use featherplay::snapshot::Scene;
use featherplay::ui::{Frame, LyricsData, LyricsState, NowPlayingData, Theme};
use slint::ComponentHandle;
use slint::platform::WindowEvent;

const SCALE: f32 = 1.5;

/// Now playing at 4K 150 % with the sound playing, the cover view at rest on the cover's
/// field, the long lyrics looked up; the clock frozen.
pub(crate) fn scene() -> Scene {
    fixture_covers();
    long_lyrics();
    let scene = Scene::new(1280, 800, false, true).expect("scene");
    scene.ui.global::<Theme>().set_motion(true);
    let w = scene.ui.window();
    w.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: SCALE,
    });
    scene.ctx.covers.set_scale(SCALE);
    resize(w, 3840, 2160);
    scene.sound(true).expect("player");
    scene.open("now-playing").expect("now playing");
    scene.theme(true);
    scene.ui.show().expect("show");
    scene.settle();
    let data = scene.ui.global::<LyricsData>();
    data.invoke_toggle_view();
    scene.settle();
    data.invoke_toggle_view();
    scene.settle();
    assert_eq!(data.get_state(), LyricsState::Synced);
    let picture = scene.ui.global::<NowPlayingData>().get_backdrop().size();
    assert!(picture.width > 0, "no picture of the cover's field");
    offscreen::freeze_clock();
    for _ in 0..200 {
        step(&scene);
    }
    scene
}

/// Frames until nothing animates (at most `max`), from a change made just before.
fn run(scene: &Scene, max: usize) -> Vec<Frame1> {
    let w = scene.ui.window();
    let mut out = Vec::new();
    for _ in 0..max {
        out.push(step(scene));
        if !w.has_active_animations() {
            break;
        }
    }
    out
}

/// `n` line changes from line `from`, one line on each, every frame until it rests.
fn glides(scene: &Scene, from: i32, n: i32) -> Vec<Vec<Frame1>> {
    let data = scene.ui.global::<LyricsData>();
    (0..n)
        .map(|k| {
            data.set_current(from + k);
            let f = run(scene, 200);
            // Settle the playing marks' and the hover's tails.
            for _ in 0..20 {
                step(scene);
            }
            f
        })
        .collect()
}

fn toggle(scene: &Scene) -> Vec<Frame1> {
    scene.ui.global::<LyricsData>().invoke_toggle_view();
    let f = run(scene, 200);
    for _ in 0..40 {
        step(scene);
    }
    f
}

/// The repainted frames' CPU time, without each run's first frame if `skip_first`.
fn cpu_of(runs: &[Vec<Frame1>], skip_first: bool) -> Vec<f64> {
    runs.iter()
        .flat_map(|r| r.iter().skip(usize::from(skip_first)))
        .filter(|f| f.damaged > 0)
        .map(Frame1::cpu)
        .collect()
}

/// One round as the user meets it: six glides in the side panel's Lyrics tab beside the cover
/// view (a glide frame that the bar's tick lands in repaints across the stage), the full view
/// opening, four glides there, and closing. The glides' runs and the toggles' runs.
fn round(scene: &Scene, from: i32) -> (Vec<Vec<Frame1>>, Vec<Vec<Frame1>>) {
    let mut glide = glides(scene, from, 6);
    let open = toggle(scene);
    glide.extend(glides(scene, from + 6, 4));
    let close = toggle(scene);
    (glide, vec![open, close])
}

/// The scene with the side panel on its Lyrics tab, as the user had it.
fn side_tab(scene: &Scene) {
    let np = scene.ui.global::<NowPlayingData>();
    np.set_tab(2);
    np.invoke_tab_selected(2);
    for _ in 0..100 {
        step(scene);
    }
}

/// What a frame may cost, optimised, ms of CPU (median, worst): a line's glide, and the
/// toggle after its first frame. The full view is made beforehand and kept (2026-11-01), so
/// the toggle's first frame makes no lines; it was 14–22 ms when it made all 80.
const GLIDE_MS: (f64, f64) = (6.0, 10.0);
const TOGGLE_MS: (f64, f64) = (8.0, 12.0);
const FIRST_MS: f64 = 16.0;

/// A line's glide and the lyrics toggle at 4K 150 % fit 120 Hz at the median and never drop
/// below ~80 fps, apart from the toggle's first frame, the cover's field drawn under every
/// frame's repaint. Before (main `7ff041e`): the toggle's frames over the see-through wash
/// cost ~45 ms each, and a side-tab glide frame that the bar's tick merged into the stage
/// ~19 ms.
#[test]
#[cfg_attr(debug_assertions, ignore = "a release-build ceiling")]
fn lyrics_motion_fits_its_4k_frame_budget() {
    let scene = scene();
    side_tab(&scene);
    three_tries(|attempt| {
        let (glide_runs, toggle_runs) = round(&scene, 20 + attempt as i32 * 12);
        let glide = cpu_of(&glide_runs, false);
        let toggled = cpu_of(&toggle_runs, true);
        let first = toggle_runs
            .iter()
            .filter_map(|r| r.first())
            .map(Frame1::cpu)
            .fold(0.0, f64::max);
        let (gm, gw) = (quantile(&glide, 0.5), quantile(&glide, 1.0));
        let (tm, tw) = (quantile(&toggled, 0.5), quantile(&toggled, 1.0));
        println!(
            "4K 150 %, ms of CPU a frame (median / worst): glide {gm:.2} / {gw:.2} ({} frames), toggle {tm:.2} / {tw:.2} ({} frames), its first frame {first:.2}",
            glide.len(),
            toggled.len()
        );
        assert!(
            glide.len() > 500 && toggled.len() > 100,
            "too few frames repainted"
        );
        if gm > GLIDE_MS.0 || gw > GLIDE_MS.1 {
            Err(format!(
                "a glide frame costs {gm:.2} / {gw:.2} ms, over {} / {}",
                GLIDE_MS.0, GLIDE_MS.1
            ))
        } else if tm > TOGGLE_MS.0 || tw > TOGGLE_MS.1 {
            Err(format!(
                "a toggle frame costs {tm:.2} / {tw:.2} ms, over {} / {}",
                TOGGLE_MS.0, TOGGLE_MS.1
            ))
        } else if first > FIRST_MS {
            Err(format!(
                "the toggle's first frame costs {first:.2} ms, over {FIRST_MS}"
            ))
        } else {
            Ok(())
        }
    });
}

/// What a frame of Now playing's Up next slide may cost, optimised, ms of CPU (median,
/// worst), past the one frame that lays the stage out at its new width, which has the
/// toggle's first frame's ceiling.
const SLIDE_MS: (f64, f64) = (6.0, 10.0);

/// Now playing's Up next card sliding away and back over the full lyrics view at 4K 150 %: an
/// opaque card over the still field (its picture is the page's size, so the slide makes
/// none). The frames of both slides, and the costliest of
/// those that repainted the whole window (the stage laid out at its new width). Every other
/// frame repaints the card's strip, not the stage: the slide in's first frame repainted 64 %
/// of the window, though nothing on the stage changed, until `side-w` stopped reading
/// `Frame.side-shown` with the panel out (2026-11-20).
#[test]
fn up_next_slides_fit_their_4k_frame_budget() {
    let scene = scene();
    let window = 3840.0 * 2160.0;
    let lyrics = scene.ui.global::<LyricsData>();
    lyrics.invoke_toggle_view();
    run(&scene, 200);
    idle(&scene, 40);
    let frame = scene.ui.global::<Frame>();
    three_tries(|_| {
        let mut moving = Vec::new();
        let mut whole: f64 = 0.0;
        let mut widest: f64 = 0.0;
        for open in [false, true] {
            frame.set_side_open(open);
            for f in run(&scene, 200) {
                if f.damaged as f64 >= 0.9 * window {
                    whole = whole.max(f.cpu());
                } else if f.damaged > 0 {
                    moving.push(f.cpu());
                    widest = widest.max(f.damaged as f64 / window);
                }
            }
            idle(&scene, 40);
        }
        let (m, w) = (quantile(&moving, 0.5), quantile(&moving, 1.0));
        println!(
            "Up next slides at 4K 150 %, ms of CPU a frame: median {m:.2}, worst {w:.2} ({} frames), the relayout {whole:.2}, the widest other frame {:.1} % of the window",
            moving.len(),
            widest * 100.0
        );
        assert!(
            widest < 0.3,
            "a frame of the slide repainted {:.1} % of the window, more than the card's strip",
            widest * 100.0
        );
        if m > SLIDE_MS.0 || w > SLIDE_MS.1 {
            Err(format!(
                "a slide frame costs {m:.2} / {w:.2} ms, over {} / {}",
                SLIDE_MS.0, SLIDE_MS.1
            ))
        } else if whole > FIRST_MS {
            Err(format!(
                "the slide's relayout costs {whole:.2} ms, over {FIRST_MS}"
            ))
        } else {
            Ok(())
        }
    });
}

/// One measured line change: its frames (a frame copies something to the window), every
/// frame's CPU time, from the change until nothing animates, and the pixels copied.
struct Change {
    frames: usize,
    cpu: f64,
    per_frame: Vec<f64>,
    damaged: u64,
}

fn change_of(run: &[Frame1]) -> Change {
    let drawn: Vec<&Frame1> = run.iter().filter(|f| f.damaged > 0).collect();
    Change {
        frames: drawn.len(),
        cpu: run.iter().map(Frame1::cpu).sum(),
        per_frame: drawn.iter().map(|f| f.cpu()).collect(),
        damaged: drawn.iter().map(|f| f.damaged).sum(),
    }
}

/// Prints one row of the measurement: per line change, frames, total CPU (mean and worst),
/// per frame median and p95, and the pixels a frame copied.
fn report(label: &str, changes: &[Change]) {
    let n = changes.len().max(1) as f64;
    let frames = changes.iter().map(|c| c.frames).sum::<usize>() as f64 / n;
    let total = changes.iter().map(|c| c.cpu).sum::<f64>() / n;
    let worst = changes.iter().map(|c| c.cpu).fold(0.0, f64::max);
    let all: Vec<f64> = changes.iter().flat_map(|c| c.per_frame.clone()).collect();
    let px = changes.iter().map(|c| c.damaged).sum::<u64>() as f64
        / changes.iter().map(|c| c.frames).sum::<usize>().max(1) as f64;
    println!(
        "{label}: {} changes, {frames:.0} frames, CPU {total:.1} ms (worst {worst:.1}) a change; a frame {:.2} / {:.2} ms (median / p95), {:.3} Mpx",
        changes.len(),
        quantile(&all, 0.5),
        quantile(&all, 0.95),
        px / 1e6
    );
}

/// The mini player as the report had it: the main window hidden in the tray, the mini
/// player pinned and not in front, expanded on its synced lyrics (the long ones), over Mica
/// Alt, the song playing with sound; drawn in software as the app always draws it. At
/// `scale`, the clock frozen.
fn mini_scene() -> (Scene, featherplay::ui::MiniPlayer) {
    use featherplay::ui::{MiniData, Theme as MiniTheme};
    fixture_covers();
    long_lyrics();
    let scene = Scene::new(1280, 800, false, true).expect("scene");
    scene.ui.global::<Theme>().set_motion(true);
    scene.sound(true).expect("player");
    scene.open("now-playing").expect("now playing");
    scene.theme(true);
    scene.ui.show().expect("show");
    scene.settle();
    let data = scene.ui.global::<LyricsData>();
    data.invoke_toggle_view();
    scene.settle();
    data.invoke_toggle_view();
    scene.settle();
    assert_eq!(data.get_state(), LyricsState::Synced);
    // To the tray.
    scene.ui.hide().expect("hide");
    scene.ui.global::<Frame>().set_hidden(true);
    featherplay::memory::hidden(&scene.ctx, true);
    let mini = featherplay::mini::create_for_snapshot(&scene.ctx, true).expect("mini player");
    let own = mini.global::<MiniTheme>();
    own.set_backdrop(2);
    mini.global::<MiniData>().set_pinned(true);
    mini.show().expect("show");
    mini.global::<MiniData>().set_active(false);
    scene.settle();
    offscreen::freeze_clock();
    (scene, mini)
}

/// One frame of the mini player on the frozen clock, `frame` long (4 ms: 240 Hz), as `step`
/// is for the main window.
fn mini_step(scene: &Scene, mini: &featherplay::ui::MiniPlayer, frame: Duration) -> Frame1 {
    let c = crate::support::cpu::cycles();
    offscreen::advance(frame);
    scene.run_queued();
    let p = offscreen::present(mini.window()).expect("present");
    Frame1 {
        cycles: crate::support::cpu::cycles().saturating_sub(c),
        damaged: p.damaged,
    }
}

/// `n` line changes in the mini player from line `from`, a frame every `frame`: each one's
/// frames until nothing animates, then a rest.
fn mini_glides(
    scene: &Scene,
    mini: &featherplay::ui::MiniPlayer,
    from: i32,
    n: i32,
    frame: Duration,
) -> Vec<Change> {
    let data = scene.ui.global::<LyricsData>();
    (0..n)
        .map(|k| {
            data.set_current(from + k);
            featherplay::mini::lyrics_changed(&scene.ctx);
            let mut run = Vec::new();
            for _ in 0..400 {
                run.push(mini_step(scene, mini, frame));
                if !mini.window().has_active_animations() {
                    break;
                }
            }
            for _ in 0..40 {
                mini_step(scene, mini, frame);
            }
            change_of(&run)
        })
        .collect()
}

/// The mini player at `scale`: the window resized to its expanded size at that scale.
fn mini_at(scene: &Scene, mini: &featherplay::ui::MiniPlayer, scale: f32) {
    let w = mini.window();
    w.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: scale,
    });
    let (lw, lh) = featherplay::mini::SIZE_LYRICS;
    resize(w, (lw * scale).round() as u32, (lh * scale).round() as u32);
    for _ in 0..100 {
        mini_step(scene, mini, FRAME_240);
    }
}

/// Effects (depth of field and glow) on or off, as Settings' switch sets them.
fn effects(scene: &Scene, on: bool) {
    scene.ui.global::<LyricsData>().set_effects(on);
    featherplay::mini::backdrop_changed();
}

/// A measurement, not a check: what a line change costs in the expanded mini player at 100 %
/// and 150 %, effects on and off, with motion off, and drawn at 60 Hz. Prints one row each.
/// `cargo nextest run --release -p featherplay --profile ceilings mini_glide_cost
/// --run-ignored all --no-capture`.
#[test]
#[ignore = "a measurement"]
fn mini_glide_cost() {
    use featherplay::ui::Theme as MiniTheme;
    let (scene, mini) = mini_scene();
    for _ in 0..2 {
        for scale in [1.0, 1.5] {
            mini_at(&scene, &mini, scale);
            for on in [true, false] {
                effects(&scene, on);
                for (hz, frame) in [(240, FRAME_240), (60, FRAME_60)] {
                    mini_glides(&scene, &mini, 12, 2, frame);
                    let changes = mini_glides(&scene, &mini, 14, 12, frame);
                    report(
                        &format!(
                            "mini {:.0} %, effects {}, {hz} Hz",
                            scale * 100.0,
                            if on { "on" } else { "off" }
                        ),
                        &changes,
                    );
                }
            }
            effects(&scene, true);
            let own = mini.global::<MiniTheme>();
            own.set_motion(false);
            mini_glides(&scene, &mini, 12, 2, FRAME_240);
            let changes = mini_glides(&scene, &mini, 14, 12, FRAME_240);
            report(
                &format!("mini {:.0} %, effects on, motion off", scale * 100.0),
                &changes,
            );
            own.set_motion(true);
        }
    }
}

/// A measurement, not a check: what a line change costs in the full lyrics view at 4K 150 %
/// (software, as the processor setting draws it), effects on and off, and with motion off.
#[test]
#[ignore = "a measurement"]
fn full_view_glide_cost() {
    let scene = scene();
    toggle(&scene);
    let data = scene.ui.global::<LyricsData>();
    for _ in 0..2 {
        for on in [true, false] {
            data.set_effects(on);
            glides(&scene, 12, 2);
            let changes: Vec<Change> = glides(&scene, 14, 12)
                .iter()
                .map(|r| change_of(r))
                .collect();
            report(
                &format!(
                    "full view 4K 150 %, effects {}",
                    if on { "on" } else { "off" }
                ),
                &changes,
            );
        }
        data.set_effects(true);
        scene.ui.global::<Theme>().set_motion(false);
        glides(&scene, 12, 2);
        let changes: Vec<Change> = glides(&scene, 14, 12)
            .iter()
            .map(|r| change_of(r))
            .collect();
        report("full view 4K 150 %, effects on, motion off", &changes);
        scene.ui.global::<Theme>().set_motion(true);
    }
}
