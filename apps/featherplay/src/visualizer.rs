//! The player bar's visualizer (`ui/bar_scope.slint`, Settings' `bar_visualizer`): off, the
//! spectrum as bars with a cap above each, or the waveform as a glowing line. A click on the
//! bar's empty space cycles it, and the choice is saved. The look and the motion are
//! Spotifast's player bar (MIT); `featherplay_audio::Scope` has the motion.
//!
//! It costs nothing while off: the output's tap (`featherplay_audio::set_scope`) is off too and
//! no clock runs. On, a 30 fps clock reads the tap while sound plays and the window shows, and
//! writes the shapes as paths. On a pause the bars and caps fall to rest, and then the clock
//! stops until sound plays again.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::{Duration, Instant};

use featherplay_audio::{Scope, set_scope};
use featherplay_store::BarVisualizer;
use slint::{ComponentHandle, Timer, TimerMode};

use crate::app::Ctx;
use crate::pages::settings;
use crate::ui::{AppWindow, BarScope, BarScopeMode};

/// One frame: 30 fps, the playing mark's rate.
const FRAME: Duration = Duration::from_millis(33);
/// The bar's height in the paths' box (`Theme.bar-h`, so heights are pixels).
const VIEW_H: f32 = 88.0;
/// Bars: Winamp's 75 semitone columns, each `BAND` wide in the box with `GAP` between (about
/// 2 px on a 1,220 px bar); a cap `CAP_H` thick hangs `CAP_GAP` above its bar.
const BANDS: usize = 75;
const BAND: f32 = 10.0;
const GAP: f32 = 1.4;
const CAP_H: f32 = 2.0;
const CAP_GAP: f32 = 2.0;
/// How high a full bar reaches, with room above it for its cap.
const REACH: f32 = VIEW_H - CAP_GAP - CAP_H - 1.0;
/// Line: the points across the bar (about one every 8 px), `STEP` apart in the box, and how far
/// a full swing reaches from the middle.
const POINTS: usize = 160;
const STEP: f32 = 4.0;
const SWING: f32 = VIEW_H * 0.46;
/// The share of the points at either end over which the line's swing eases to nothing: about
/// 75 px of a 1,260 px bar, where the corners take 20.
const TAPER: f32 = 0.06;
/// The echo: the line mirrored, at this share of its swing.
const ECHO: f32 = -0.6;

/// What the paths show in one frame.
#[derive(Default)]
struct Shapes {
    /// The bars, or the line.
    main: String,
    caps: String,
    /// The shading between the line and the middle, and the line's mirrored echo.
    fill: String,
    echo: String,
    /// How loud the bass is, 0 to 1.
    bass: f32,
}

impl Shapes {
    fn clear(&mut self) {
        self.main.clear();
        self.caps.clear();
        self.fill.clear();
        self.echo.clear();
        self.bass = 0.0;
    }

    /// The spectrum: `levels` as bars, `peaks` as their caps, and the bass's loudness.
    fn bars(&mut self, levels: &[f32], peaks: &[f32]) {
        bars(levels, &mut self.main);
        caps(peaks, &mut self.caps);
        self.bass = bass(levels);
    }

    /// The waveform: `points` as the line, its shading and its echo.
    fn line(&mut self, points: &[f32]) {
        trace(points, 1.0, &mut self.main);
        shading(points, &mut self.fill);
        trace(points, ECHO, &mut self.echo);
    }

    fn show(&self, ui: &AppWindow) {
        let data = ui.global::<BarScope>();
        data.set_commands(self.main.as_str().into());
        data.set_caps(self.caps.as_str().into());
        data.set_fill(self.fill.as_str().into());
        data.set_echo(self.echo.as_str().into());
        data.set_bass(self.bass);
    }
}

struct State {
    mode: Cell<BarVisualizer>,
    /// Sound is coming out (`PlayerState::audible`).
    audible: Cell<bool>,
    timer: Timer,
    /// When the clock last ticked, for how far the bars fall; none until it ticks after a start.
    last: Cell<Option<Instant>>,
    scope: RefCell<Option<Scope>>,
    shapes: RefCell<Shapes>,
}

thread_local! {
    static STATE: Rc<State> = Rc::new(State {
        mode: Cell::new(BarVisualizer::Off),
        audible: Cell::new(false),
        timer: Timer::default(),
        last: Cell::new(None),
        scope: RefCell::default(),
        shapes: RefCell::default(),
    });
}

/// Once at startup, after the settings: shows the saved mode and connects the bar's click.
pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    set_mode(ctx, &ui, settings::bar_visualizer());
    let weak = Rc::downgrade(ctx);
    ui.global::<BarScope>().on_cycle(move || {
        let Some(ctx) = weak.upgrade() else { return };
        let Some(ui) = ctx.window() else { return };
        let next = STATE.with(|s| s.mode.get()).next();
        settings::set_bar_visualizer(&ctx, next);
        set_mode(&ctx, &ui, next);
    });
}

/// The player's state changed: the clock runs while sound comes out.
pub fn player_changed(ctx: &Rc<Ctx>, audible: bool) {
    STATE.with(|s| s.audible.set(audible));
    wake(ctx);
}

/// The window shows again (from the tray or the taskbar): the clock comes back if sound plays.
pub fn showing(ctx: &Rc<Ctx>) {
    wake(ctx);
}

fn set_mode(ctx: &Rc<Ctx>, ui: &AppWindow, mode: BarVisualizer) {
    STATE.with(|s| {
        s.mode.set(mode);
        // The scope holds an FFT and its buffers: made on first use, dropped when off.
        let mut scope = s.scope.borrow_mut();
        if mode == BarVisualizer::Off {
            *scope = None;
            s.timer.stop();
        } else {
            // A new mode starts from rest.
            *scope = Some(Scope::new());
        }
        let mut shapes = s.shapes.borrow_mut();
        shapes.clear();
        shapes.show(ui);
    });
    set_scope(mode != BarVisualizer::Off);
    show_mode(ui, mode);
    wake(ctx);
}

/// The mode and its paths' box.
fn show_mode(ui: &AppWindow, mode: BarVisualizer) {
    let data = ui.global::<BarScope>();
    data.set_mode(match mode {
        BarVisualizer::Off => BarScopeMode::Off,
        BarVisualizer::Blocks => BarScopeMode::Blocks,
        BarVisualizer::Line => BarScopeMode::Line,
    });
    data.set_view_h(VIEW_H);
    data.set_view_w(match mode {
        BarVisualizer::Line => (POINTS - 1) as f32 * STEP,
        _ => BANDS as f32 * BAND,
    });
}

/// Whether the clock runs: only while the mode isn't off, sound plays and the window shows,
/// and on a pause until the bars are at rest.
pub fn runs() -> bool {
    STATE.with(|s| s.timer.running())
}

/// For `--snapshot --visualizer`: the mode, drawn still from a made-up sound (a spectrum that
/// falls off toward the treble, its caps a little above, and a few tones beating), with no
/// tap and no clock.
pub fn show_still(ui: &AppWindow, mode: BarVisualizer) {
    let mut shapes = Shapes::default();
    match mode {
        BarVisualizer::Off => return,
        BarVisualizer::Blocks => {
            let levels: Vec<f32> = (0..BANDS)
                .map(|i| {
                    let t = i as f32 / BANDS as f32;
                    (0.8 - 0.6 * t + 0.15 * (i as f32 * 0.9).sin()).clamp(0.0, 1.0)
                })
                .collect();
            let peaks: Vec<f32> = levels
                .iter()
                .enumerate()
                .map(|(i, l)| (l + 0.04 + 0.06 * (i as f32 * 2.3).sin().abs()).min(1.0))
                .collect();
            shapes.bars(&levels, &peaks);
        }
        BarVisualizer::Line => {
            let points: Vec<f32> = (0..POINTS)
                .map(|i| {
                    let x = i as f32 / POINTS as f32 * std::f32::consts::TAU;
                    0.45 * (3.0 * x).sin() + 0.25 * (11.0 * x).sin() + 0.1 * (47.0 * x).sin()
                })
                .collect();
            shapes.line(&points);
        }
    }
    show_mode(ui, mode);
    shapes.show(ui);
}

/// Starts the clock if it should run and doesn't.
fn wake(ctx: &Rc<Ctx>) {
    let state = STATE.with(Rc::clone);
    let on = state.mode.get() != BarVisualizer::Off;
    if !on || !state.audible.get() || state.timer.running() || crate::memory::is_hidden() {
        return;
    }
    state.last.set(None);
    let weak = Rc::downgrade(ctx);
    state.timer.start(TimerMode::Repeated, FRAME, move || {
        let Some(ctx) = weak.upgrade() else { return };
        tick(&ctx);
    });
}

fn tick(ctx: &Rc<Ctx>) {
    let state = STATE.with(Rc::clone);
    let Some(ui) = ctx.window() else { return };
    // Minimised or in the tray, nothing shows: the clock stops, and comes back with the window
    // (`showing`).
    if crate::memory::is_hidden() || ui.window().is_minimized() {
        state.timer.stop();
        return;
    }
    let mut scope = state.scope.borrow_mut();
    let Some(scope) = scope.as_mut() else {
        state.timer.stop();
        return;
    };
    let now = Instant::now();
    let elapsed = state
        .last
        .replace(Some(now))
        .map_or(FRAME, |last| now.saturating_duration_since(last));
    let mut shapes = state.shapes.borrow_mut();
    shapes.clear();
    let moving = match state.mode.get() {
        BarVisualizer::Off => false,
        BarVisualizer::Blocks => {
            let showing = scope.spectrum(BANDS, elapsed.as_secs_f32());
            shapes.bars(scope.levels(), scope.peaks());
            showing
        }
        BarVisualizer::Line => {
            let (points, sounding) = scope.wave(POINTS);
            if sounding {
                shapes.line(points);
            }
            sounding
        }
    };
    shapes.show(&ui);
    // At rest after a pause: the clock waits for the next sound (`player_changed`).
    if !moving && !state.audible.get() {
        state.timer.stop();
    }
}

/// The spectrum's `levels` (0 to 1) as bars from the bar's foot.
fn bars(levels: &[f32], out: &mut String) {
    let w = BAND - GAP;
    for (i, &level) in levels.iter().enumerate() {
        let h = level * REACH;
        if h >= 1.0 {
            let x = i as f32 * BAND + GAP / 2.0;
            let _ = write!(out, "M{x:.1} {VIEW_H}v-{h:.1}h{w:.1}v{h:.1}z");
        }
    }
}

/// The caps at `peaks` (0 to 1), each `CAP_GAP` above where a bar that high would end.
fn caps(peaks: &[f32], out: &mut String) {
    let w = BAND - GAP;
    for (i, &peak) in peaks.iter().enumerate() {
        let h = peak * REACH;
        if h >= 2.0 {
            let x = i as f32 * BAND + GAP / 2.0;
            let y = VIEW_H - h - CAP_GAP - CAP_H;
            let _ = write!(out, "M{x:.1} {y:.1}h{w:.1}v{CAP_H}h-{w:.1}z");
        }
    }
}

/// How loud the bass is: the mean of the lowest eighth of the bars.
fn bass(levels: &[f32]) -> f32 {
    let low = &levels[..(levels.len() / 8).max(1).min(levels.len())];
    low.iter().sum::<f32>() / low.len().max(1) as f32
}

/// Where point `i` of `points` lies, its swing scaled by `scale`: the swing eases to nothing
/// over `TAPER` of the points at either end, so the line meets the bar's sides at the middle
/// and never reaches into its rounded corners.
fn at(points: &[f32], i: usize, scale: f32) -> (f32, f32) {
    let last = points.len().saturating_sub(1) as f32;
    let fade = (last * TAPER).max(1.0);
    let edge = (i as f32).min(last - i as f32);
    let taper = ((edge / fade).min(1.0) * std::f32::consts::FRAC_PI_2).sin();
    (
        i as f32 * STEP,
        VIEW_H / 2.0 - points[i] * scale * SWING * taper,
    )
}

/// The waveform's `points` (-1 to 1) as one line across the bar, from end to end, its swing
/// scaled by `scale` (negative mirrors it).
fn trace(points: &[f32], scale: f32, out: &mut String) {
    for i in 0..points.len() {
        let (x, y) = at(points, i, scale);
        let _ = write!(out, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
    }
}

/// The shading between the waveform and the bar's middle, as one closed shape.
fn shading(points: &[f32], out: &mut String) {
    let Some(last) = points.len().checked_sub(1) else {
        return;
    };
    let mid = VIEW_H / 2.0;
    let _ = write!(out, "M0 {mid}");
    for i in 0..points.len() {
        let (x, y) = at(points, i, 1.0);
        let _ = write!(out, "L{x:.1} {y:.1}");
    }
    let _ = write!(out, "L{:.1} {mid}z", last as f32 * STEP);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The y of each point of a line made by `trace`.
    fn ys(path: &str) -> Vec<f32> {
        path.split(['M', 'L'])
            .filter(|p| !p.is_empty())
            .map(|p| p.split(' ').nth(1).expect("y").parse().expect("number"))
            .collect()
    }

    #[test]
    fn silence_draws_no_bars_or_caps_and_a_flat_line() {
        let mut shapes = Shapes::default();
        shapes.bars(&[0.0; BANDS], &[0.0; BANDS]);
        assert!(shapes.main.is_empty() && shapes.caps.is_empty());
        assert_eq!(shapes.bass, 0.0);
        let mut out = String::new();
        trace(&[0.0; 3], 1.0, &mut out);
        assert_eq!(out, "M0.0 44.0L4.0 44.0L8.0 44.0");
    }

    #[test]
    fn a_full_bar_and_its_cap_stay_inside_the_bar() {
        let mut out = String::new();
        caps(&[1.0], &mut out);
        let top: f32 = out
            .split(' ')
            .nth(1)
            .and_then(|s| s.split('h').next())
            .expect("y")
            .parse()
            .expect("number");
        assert!((0.0..VIEW_H).contains(&top), "{out}");
        out.clear();
        bars(&[1.0], &mut out);
        assert_eq!(out, format!("M0.7 {VIEW_H}v-{REACH:.1}h8.6v{REACH:.1}z"));
    }

    #[test]
    fn the_line_meets_the_sides_at_the_middle_even_at_full_swing() {
        let mut out = String::new();
        trace(&[1.0; POINTS], 1.0, &mut out);
        let ys = ys(&out);
        let mid = VIEW_H / 2.0;
        assert_eq!((ys[0], ys[POINTS - 1]), (mid, mid));
        assert!(
            (ys[POINTS / 2] - (mid - SWING)).abs() < 0.06,
            "full swing in the middle"
        );
    }

    #[test]
    fn the_echo_mirrors_the_line_and_the_shading_closes_at_the_middle() {
        let points = [0.0, 0.5, 0.5, 0.0];
        let (mut line, mut echo, mut fill) = (String::new(), String::new(), String::new());
        trace(&points, 1.0, &mut line);
        trace(&points, ECHO, &mut echo);
        shading(&points, &mut fill);
        let mid = VIEW_H / 2.0;
        for (up, down) in ys(&line).iter().zip(ys(&echo)) {
            assert!(
                ((mid - up) * ECHO - (mid - down)).abs() < 0.11,
                "{line} / {echo}"
            );
        }
        assert!(
            fill.starts_with("M0 44") && fill.ends_with(" 44z"),
            "{fill}"
        );
    }
}
