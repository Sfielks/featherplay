//! The player bar's visualizer (`ui/bar_scope.slint`; Settings › Window › Player bar
//! visualizer, `bar_visualizer`): off, the spectrum as bars with a cap above each, or the
//! waveform as a thin line, on the bar's floor (its lowest fifth). The motion is Spotifast's
//! player bar (MIT); `featherplay_audio::Scope` has it.
//!
//! It costs nothing unless it's drawn: the output's tap (`featherplay_audio::set_scope`) and
//! the clock run only while the setting isn't Off, Windows' animation effects are on
//! (`Theme.motion`; without them it draws nothing, and the setting is kept), the bar has its
//! floor (`BarScope.room`), a song plays and the window shows. Then a 30 fps clock reads the
//! tap and writes the bars' and caps' heights or the line's points into models, a row only
//! when it changed: plain rectangles (`bar_scope.slint`), as a path set anew each frame made
//! the GPU renderer open another 64 MB heap at 4K. On a pause the bars and
//! caps fall to rest, and then the clock stops until sound plays again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use featherplay_audio::{Scope, set_scope};
use featherplay_store::BarVisualizer;
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use crate::app::Ctx;
use crate::pages::settings;
use crate::ui::{AppWindow, BarScope, BarScopeMode, Theme};

/// One frame: 30 fps, the playing mark's rate.
const FRAME: Duration = Duration::from_millis(33);
/// How often the clock looks while the window is minimised and nothing will say when it's
/// back (`tick`).
const MINIMISED_LOOK: Duration = Duration::from_millis(500);
/// The floor's height in pixels: a fifth of the bar (`Theme.bar-h`, 88 px).
const VIEW_H: f32 = 88.0 / 5.0;
/// Bars: Winamp's 75 semitone columns across the floor, each taking 86 % of its slot
/// (`bar_scope.slint`); a cap is 2 px thick, `CAP_GAP` above where its bar would end.
const BANDS: usize = 75;
const CAP: f32 = 2.0;
const CAP_GAP: f32 = 1.0;
/// How high a full bar reaches, with room above it for its cap.
const REACH: f32 = VIEW_H - CAP_GAP - CAP;
/// Line: the points across the floor (about one every 8 px on a 1,200 px bar), and how far a
/// full swing reaches from the floor's middle.
const POINTS: usize = 160;
const SWING: f32 = VIEW_H * 0.46;
/// The share of the points at either end over which the line's swing eases to nothing, so it
/// starts and ends flat at the floor's middle.
const TAPER: f32 = 0.06;

/// What one frame shows: the bars' heights and their caps' places in pixels from the floor's
/// foot (`BarScope.bars`, `BarScope.caps`, 0 for none), or the line's points in pixels from
/// the floor's top (`BarScope.points`), shown while `line` is on.
struct Shapes {
    bars: Vec<f32>,
    caps: Vec<f32>,
    points: Vec<f32>,
    line: bool,
}

impl Default for Shapes {
    fn default() -> Self {
        Shapes {
            bars: vec![0.0; BANDS],
            caps: vec![0.0; BANDS],
            points: vec![VIEW_H / 2.0; POINTS],
            line: false,
        }
    }
}

impl Shapes {
    fn clear(&mut self) {
        self.bars.fill(0.0);
        self.caps.fill(0.0);
        self.line = false;
    }

    /// The spectrum: `levels` as bars, `peaks` as their caps.
    fn bars(&mut self, levels: &[f32], peaks: &[f32]) {
        bars(levels, &mut self.bars);
        caps(peaks, &mut self.caps);
    }

    /// The waveform: `points` as the line.
    fn line(&mut self, points: &[f32]) {
        trace(points, &mut self.points);
        self.line = true;
    }

    /// Sets what changed: a bar's, cap's or point's row in its model, and the line on or off.
    fn show(&self, ui: &AppWindow) {
        MODELS.with(|(bars, caps, points)| {
            for (model, values) in [
                (bars, &self.bars),
                (caps, &self.caps),
                (points, &self.points),
            ] {
                for (i, &v) in values.iter().enumerate() {
                    if model.row_data(i) != Some(v) {
                        model.set_row_data(i, v);
                    }
                }
            }
        });
        let data = ui.global::<BarScope>();
        if data.get_line_on() != self.line {
            data.set_line_on(self.line);
        }
    }
}

/// A model of one value a row: a bar's height, a cap's place or a point's.
type Rows = Rc<VecModel<f32>>;

thread_local! {
    /// The bars', caps' and line's models, made once (`attach`): a row a band, a row a point.
    static MODELS: (Rows, Rows, Rows) = (
        Rc::new(VecModel::from(vec![0.0; BANDS])),
        Rc::new(VecModel::from(vec![0.0; BANDS])),
        Rc::new(VecModel::from(vec![VIEW_H / 2.0; POINTS])),
    );
}

/// Puts the models on `ui`'s `BarScope` (the window, or a snapshot's).
fn attach(ui: &AppWindow) {
    let data = ui.global::<BarScope>();
    MODELS.with(|(bars, caps, points)| {
        data.set_bars(ModelRc::from(bars.clone()));
        data.set_caps(ModelRc::from(caps.clone()));
        data.set_points(ModelRc::from(points.clone()));
    });
}

struct State {
    /// The setting.
    setting: Cell<BarVisualizer>,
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
        setting: Cell::new(BarVisualizer::Off),
        audible: Cell::new(false),
        timer: Timer::default(),
        last: Cell::new(None),
        scope: RefCell::default(),
        shapes: RefCell::default(),
    });
}

/// Once at startup, after the settings: shows the saved setting, and follows the bar's floor.
pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    attach(&ui);
    let weak = Rc::downgrade(ctx);
    ui.global::<BarScope>().on_room_changed(move || {
        if let Some(ctx) = weak.upgrade() {
            refresh(&ctx);
        }
    });
    set(ctx, settings::bar_visualizer());
}

/// The setting changed (Settings' row): draws in the new mode, from rest, or stops.
pub fn set(ctx: &Rc<Ctx>, setting: BarVisualizer) {
    STATE.with(|s| {
        s.setting.set(setting);
        // A new mode starts from rest.
        s.scope.borrow_mut().take();
    });
    refresh(ctx);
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

/// What draws now: the setting, unless there's no motion or the bar has no floor.
fn drawn(ui: &AppWindow, setting: BarVisualizer) -> BarVisualizer {
    let room = ui.global::<BarScope>().get_room();
    if ui.global::<Theme>().get_motion() && room {
        setting
    } else {
        BarVisualizer::Off
    }
}

/// Applies what draws: the mode on the bar, the tap and the analysis made or dropped, the
/// clock started or stopped.
fn refresh(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let state = STATE.with(Rc::clone);
    let mode = drawn(&ui, state.setting.get());
    // The clock starts again below (`wake`) if something draws.
    rest(&state);
    if mode == BarVisualizer::Off {
        // The scope holds an FFT and its buffers: dropped while nothing draws.
        state.scope.borrow_mut().take();
    }
    let mut shapes = state.shapes.borrow_mut();
    shapes.clear();
    shapes.show(&ui);
    drop(shapes);
    show_mode(&ui, mode);
    wake(ctx);
}

/// The mode.
fn show_mode(ui: &AppWindow, mode: BarVisualizer) {
    let data = ui.global::<BarScope>();
    data.set_mode(match mode {
        BarVisualizer::Off => BarScopeMode::Off,
        BarVisualizer::Blocks => BarScopeMode::Blocks,
        BarVisualizer::Line => BarScopeMode::Line,
    });
}

/// Whether the clock runs: only while something draws, sound plays and the window shows, and
/// on a pause until the bars are at rest.
pub fn runs() -> bool {
    STATE.with(|s| s.timer.running())
}

/// Whether the output's tap and the analysis are on (`Scope` made).
pub fn analyses() -> bool {
    STATE.with(|s| s.scope.borrow().is_some())
}

/// For `--snapshot --visualizer`: the mode, drawn still from a made-up sound (a spectrum that
/// falls off toward the treble, its caps a little above, and a few tones beating), with no
/// tap and no clock.
pub fn show_still(ui: &AppWindow, mode: BarVisualizer) {
    let mut shapes = Shapes::default();
    attach(ui);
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
    let Some(ui) = ctx.window() else { return };
    if drawn(&ui, state.setting.get()) == BarVisualizer::Off
        || !state.audible.get()
        || state.timer.running()
        || crate::memory::is_hidden()
    {
        return;
    }
    // The analysis is made on first use, and the tap turned on with it.
    state.scope.borrow_mut().get_or_insert_with(Scope::new);
    set_scope(true);
    state.last.set(None);
    let weak = Rc::downgrade(ctx);
    state.timer.start(TimerMode::Repeated, FRAME, move || {
        let Some(ctx) = weak.upgrade() else { return };
        tick(&ctx);
    });
}

/// Stops the clock and the tap; the analysis keeps where its bars were, for a quick return.
fn rest(state: &State) {
    state.timer.stop();
    set_scope(false);
}

fn tick(ctx: &Rc<Ctx>) {
    let state = STATE.with(Rc::clone);
    let Some(ui) = ctx.window() else { return };
    // In the tray or minimised on Windows (`memory::hidden`), nothing shows: the clock stops,
    // and comes back with the window (`showing`).
    if crate::memory::is_hidden() {
        rest(&state);
        return;
    }
    // Minimised where nothing says so when the window comes back (Linux and macOS have no
    // `when_minimised`): the clock only looks twice a second, and the tap rests meanwhile.
    if ui.window().is_minimized() {
        if state.timer.interval() != MINIMISED_LOOK {
            state.timer.set_interval(MINIMISED_LOOK);
            set_scope(false);
        }
        return;
    }
    if state.timer.interval() != FRAME {
        state.timer.set_interval(FRAME);
        set_scope(true);
        state.last.set(None);
    }
    let mut scope = state.scope.borrow_mut();
    let Some(scope) = scope.as_mut() else {
        rest(&state);
        return;
    };
    let now = Instant::now();
    let elapsed = state
        .last
        .replace(Some(now))
        .map_or(FRAME, |last| now.saturating_duration_since(last));
    let mut shapes = state.shapes.borrow_mut();
    shapes.clear();
    let moving = match drawn(&ui, state.setting.get()) {
        BarVisualizer::Off => false,
        BarVisualizer::Blocks => {
            let showing = scope.spectrum(BANDS, elapsed.as_secs_f32());
            if showing {
                shapes.bars(scope.levels(), scope.peaks());
            }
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
        rest(&state);
    }
}

/// The spectrum's `levels` (0 to 1) as bars' heights in pixels, on quarter pixels so a bar
/// that barely moved isn't set again; below half a pixel, none.
fn bars(levels: &[f32], out: &mut [f32]) {
    for (o, &level) in out.iter_mut().zip(levels) {
        let h = level * REACH;
        *o = if h >= 0.5 { quarter(h) } else { 0.0 };
    }
}

/// The caps at `peaks` (0 to 1): where each cap's bottom is, `CAP_GAP` above where a bar that
/// high would end; none for a peak under half a pixel.
fn caps(peaks: &[f32], out: &mut [f32]) {
    for (o, &peak) in out.iter_mut().zip(peaks) {
        let h = peak * REACH;
        *o = if h >= 0.5 { quarter(h + CAP_GAP) } else { 0.0 };
    }
}

fn quarter(px: f32) -> f32 {
    (px * 4.0).round() / 4.0
}

/// The waveform's `points` (-1 to 1) as heights in the floor, pixels from its top, on tenths
/// of a pixel: the swing eases to nothing over `TAPER` of the points at either end, so the
/// line starts and ends at the floor's middle.
fn trace(points: &[f32], out: &mut [f32]) {
    let last = points.len().saturating_sub(1) as f32;
    let fade = (last * TAPER).max(1.0);
    for (i, (o, &p)) in out.iter_mut().zip(points).enumerate() {
        let edge = (i as f32).min(last - i as f32);
        let taper = ((edge / fade).min(1.0) * std::f32::consts::FRAC_PI_2).sin();
        *o = ((VIEW_H / 2.0 - p * SWING * taper) * 10.0).round() / 10.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_draws_no_bars_or_caps_and_a_flat_line() {
        let mut shapes = Shapes::default();
        shapes.bars(&[0.0; BANDS], &[0.0; BANDS]);
        assert!(shapes.bars.iter().chain(&shapes.caps).all(|&v| v == 0.0));
        let mut out = [0.0; 3];
        trace(&[0.0; 3], &mut out);
        assert_eq!(out, [8.8; 3]);
    }

    #[test]
    fn a_full_bar_and_its_cap_stay_on_the_floor() {
        let mut shapes = Shapes::default();
        shapes.bars(&[1.0; BANDS], &[1.0; BANDS]);
        // The cap's top, 2 px above its bottom, is still inside the floor.
        assert!(shapes.caps[0] + CAP <= VIEW_H + 0.125, "{}", shapes.caps[0]);
        assert!(
            shapes.bars[0] < shapes.caps[0],
            "the cap sits above its bar"
        );
        assert_eq!(shapes.bars[0], quarter(REACH));
    }

    #[test]
    fn the_line_meets_the_ends_at_the_middle_even_at_full_swing() {
        let mut ys = [0.0; POINTS];
        trace(&[1.0; POINTS], &mut ys);
        let mid = (VIEW_H / 2.0 * 10.0).round() / 10.0;
        assert_eq!((ys[0], ys[POINTS - 1]), (mid, mid));
        assert!(
            (ys[POINTS / 2] - (VIEW_H / 2.0 - SWING)).abs() < 0.06,
            "full swing in the middle"
        );
        assert!(ys.iter().all(|&y| (0.0..=VIEW_H).contains(&y)), "{ys:?}");
    }
}
