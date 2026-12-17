//! Karaoke's redraws at 4K 150 %, the owner's screen: real-length lyrics
//! (`FEATHERPLAY_FIXTURE_LYRICS`), art on every cover, the song playing, immersive Karaoke with
//! its controls away and Bars on the stage's floor, on a frozen clock stepped 4 ms (240 Hz)
//! through the app's own present path. At rest nothing is drawn again; a line change repaints
//! the lyric column for two frames, then only the lines that show (the line sung, the one waiting under
//! it, the one leaving), and rests within its 400 ms and the glide's ripple; a visualizer
//! frame repaints the floor's band only. A line timed by the word, with the lyrics' effects
//! on, blurs its glow again at most 30 times a second while it's sung.
//! Pixel counts and blur counts, not CPU time, so it runs in debug builds too.

use crate::support::{Frame1, fixture_covers, long_lyrics, resize, step};
use featherplay::offscreen;
use featherplay::snapshot::Scene;
use featherplay::ui::{
    BarScope, BarScopePlace, Immersive, ImmersiveMode, LyricPart, LyricWord, LyricWordLine,
    LyricsData, LyricsState, SettingsData, Theme,
};
use featherplay::visualizer;
use featherplay_store::BarVisualizer;
use slint::platform::WindowEvent;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

const SCALE: f32 = 1.5;
const W: u32 = 3840;
const H: u32 = 2160;

/// Karaoke at 4K 150 %, Bars still on the floor, line `at` sung, everything at rest.
fn scene(at: i32) -> Scene {
    fixture_covers();
    long_lyrics();
    let scene = Scene::new(1280, 800, false, true).expect("scene");
    scene.ui.global::<Theme>().set_motion(true);
    let w = scene.ui.window();
    w.dispatch_event(WindowEvent::ScaleFactorChanged {
        scale_factor: SCALE,
    });
    scene.ctx.covers.set_scale(SCALE);
    resize(w, W, H);
    scene.sound(true).expect("player");
    scene.open("now-playing").expect("now playing");
    scene.theme(true);
    scene.ui.show().expect("show");
    scene.settle();
    let data = scene.ui.global::<LyricsData>();
    data.invoke_toggle_view();
    scene.settle();
    assert_eq!(data.get_state(), LyricsState::Synced);
    scene
        .ui
        .global::<SettingsData>()
        .invoke_pick_bar_visualizer(1);
    visualizer::show_still(&scene.ui, BarVisualizer::Blocks);
    let immersive = scene.ui.global::<Immersive>();
    immersive.invoke_enter(ImmersiveMode::Karaoke);
    immersive.invoke_hide_controls();
    data.set_current(at);
    scene.settle();
    offscreen::freeze_clock();
    rest(&scene);
    assert_eq!(
        scene.ui.global::<BarScope>().get_place(),
        BarScopePlace::Horizon
    );
    scene
}

/// Frames until a dozen in a row draw nothing (at most 600, 2.4 s); the frames up to the
/// last that drew.
fn rest(scene: &Scene) -> Vec<Frame1> {
    let mut out = Vec::new();
    let mut quiet = 0;
    for _ in 0..600 {
        let f = step(scene);
        if f.damaged == 0 {
            quiet += 1;
            if quiet >= 12 {
                break;
            }
        } else {
            quiet = 0;
        }
        out.push(f);
    }
    assert!(quiet >= 12, "karaoke never came to rest");
    while out.last().is_some_and(|f| f.damaged == 0) {
        out.pop();
    }
    out
}

#[test]
fn karaoke_redraws_only_what_moves_and_rests() {
    let scene = scene(20);
    let window = (W as u64) * (H as u64);

    // At rest: nothing.
    for _ in 0..60 {
        assert_eq!(step(&scene).damaged, 0, "karaoke redraws at rest");
    }

    // A line change: for its 400 ms and the glide's ripple, then nothing. Measured
    // 2026-12-17: before, every frame repainted 98 % of the window, 131 frames (128 windows'
    // worth). Now the first two frames repaint the lyric column, then the lines that show,
    // 19-28 %, about 20 windows in all; the first change after the scene's jump keeps the
    // column for its first 60 frames (56 windows).
    let data = scene.ui.global::<LyricsData>();
    for next in [21, 22, 23] {
        data.set_current(next);
        let frames = rest(&scene);
        let all: u64 = frames.iter().map(|f| f.damaged).sum();
        let windows = all as f64 / window as f64;
        // 400 ms of colour and the glide (`t-follow` with its ripple), at 240 Hz.
        assert!(
            frames.len() <= 200,
            "line {next}: {} frames to rest",
            frames.len()
        );
        assert!(
            windows <= 64.0,
            "line {next}: repainted {windows:.1} windows' worth"
        );
        if next > 21 {
            // Past its first two frames, the lines that show, never the floor or the field.
            let worst = frames.iter().skip(2).map(|f| f.damaged).max().unwrap_or(0);
            assert!(
                worst * 100 <= window * 35,
                "line {next}: a frame after the second repainted {:.1} % of the window",
                100.0 * worst as f64 / window as f64
            );
            assert!(
                windows <= 30.0,
                "line {next}: repainted {windows:.1} windows' worth"
            );
        }
    }

    // A visualizer frame (the bars move): the floor's band only, the stage's width by its
    // height (8.5 % of the stage, 128 px at most, + 12 px), in physical pixels.
    let bars = scene.ui.global::<BarScope>().get_bars();
    let moved: Vec<f32> = (0..bars.row_count())
        .map(|i| (bars.row_data(i).unwrap_or(0.0) * 0.6 + 0.1).min(1.0))
        .collect();
    scene
        .ui
        .global::<BarScope>()
        .set_bars(ModelRc::new(VecModel::from(moved)));
    let f = step(&scene);
    let band = (W as f32 * ((H as f32 / SCALE * 0.085).min(128.0) + 12.0 + 2.0) * SCALE) as u64;
    assert!(f.damaged > 0, "the bars moved and nothing was drawn");
    assert!(
        f.damaged <= band,
        "a visualizer frame repainted {} px, more than the band's {band}",
        f.damaged
    );
    assert_eq!(rest(&scene).len(), 0, "it went on drawing after one frame");
}

/// Every line timed by the word: `long_lyrics`' lines start every 1.8 s from 10 s, and their
/// words share the first 1.5 s of it.
fn timed_by_the_word(data: &LyricsData) {
    let lines = data.get_lines();
    let rows: Vec<LyricWordLine> = (0..lines.row_count())
        .map(|i| {
            let text = lines.row_data(i).unwrap_or_default();
            let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
            let start = 10_000 + i as i32 * 1800;
            let each = 1500 / words.len().max(1) as i32;
            let words: Vec<LyricWord> = words
                .iter()
                .enumerate()
                .map(|(k, w)| LyricWord {
                    parts: ModelRc::new(VecModel::from(vec![LyricPart {
                        text: (*w).into(),
                        start: start + k as i32 * each,
                        end: start + (k as i32 + 1) * each,
                    }])),
                    space: k + 1 < words.len(),
                })
                .collect();
            LyricWordLine {
                words: ModelRc::new(VecModel::from(words)),
            }
        })
        .collect();
    data.set_word_lines(ModelRc::new(VecModel::from(rows)));
}

#[test]
fn a_line_timed_by_the_word_blurs_its_glow_at_most_30_times_a_second() {
    let scene = scene(20);
    let data = scene.ui.global::<LyricsData>();
    data.set_effects(true);
    timed_by_the_word(&data);
    data.set_progress(10_000 + 20 * 1800);
    rest(&scene);

    // One second of the line sung: the words' clock moves every 16 ms (`lyrics::TICK_EVERY`),
    // about every fourth frame at 240 Hz. Before (2026-12-17), every tick drew the glow again
    // and blurred it: 60 a second.
    let before = offscreen::group_blur_renders();
    let mut drawn = 0;
    for i in 0..240 {
        if i % 4 == 0 {
            data.set_progress(10_000 + 20 * 1800 + i / 4 * 16);
        }
        if step(&scene).damaged > 0 {
            drawn += 1;
        }
    }
    let blurs = offscreen::group_blur_renders() - before;
    assert!(drawn >= 55, "the line's words drew {drawn} frames in 1 s");
    assert!(
        (20..=32).contains(&blurs),
        "the glow was blurred {blurs} times in 1 s, not about 30"
    );
}
