//! The player bar's visualizer (`ui/bar_scope.slint`; Settings › Window › Player bar
//! visualizer, `bar_visualizer`): off, the spectrum as bars, or the waveform as a line, on the
//! seek line, between the times. The bars are mirrored left and right from the line's middle:
//! the bass in the middle, under the play button, the treble at both ends. The motion is
//! Spotifast's player bar (MIT); `featherplay_audio::Scope` has it.
//!
//! It costs nothing unless it's drawn: the output's tap (`featherplay_audio::set_scope`) and
//! the clock run only while the setting isn't Off, Windows' animation effects are on
//! (`Theme.motion`; without them it draws nothing, and the setting is kept), the bar has its
//! times (`BarScope.room`), a song plays and the window shows. Then a 30 fps clock reads the
//! tap and writes the bars' heights or the line's points into models, a row only when it
//! changed: plain rectangles (`bar_scope.slint`), as a path set anew each frame made the GPU
//! renderer open another 64 MB heap at 4K. How many bars and points there are follows the
//! seek line's width (`BarScope.span`). On a pause the bars fall to rest, and then the clock
//! stops until sound plays again.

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
/// Bars: one every `BAR_SLOT` pixels of the seek line, between `MIN_BARS` and `MAX_BARS`
/// (twice the analysis' 128 bands at most, as each band shows on both sides).
const BAR_SLOT: f32 = 7.0;
const MIN_BARS: usize = 12;
const MAX_BARS: usize = 160;
/// Line: a point every `POINT_SLOT` pixels, between `MIN_POINTS` and `MAX_POINTS`.
const POINT_SLOT: f32 = 8.0;
const MIN_POINTS: usize = 12;
const MAX_POINTS: usize = 160;

/// How many of `slot` fit `span`, within `min` and `max`.
fn fit(span: f32, slot: f32, min: usize, max: usize) -> usize {
    ((span / slot).round() as usize).clamp(min, max)
}

/// The spectrum's bands `n` bars show: one for each pair mirrored about the middle (and the
/// middle one, for an odd count).
fn bands(n: usize) -> usize {
    n.div_ceil(2)
}

/// What one frame shows: the bars' half-heights, 0 to 1 (`BarScope.bars`), or the line's
/// points from -1 to 1 (`BarScope.points`), shown while `line` is on.
#[derive(Default)]
struct Shapes {
    bars: Vec<f32>,
    points: Vec<f32>,
    line: bool,
}

impl Shapes {
    fn clear(&mut self) {
        self.bars.fill(0.0);
        self.points.fill(0.0);
        self.line = false;
    }

    /// Fits the bars and points to a seek line `span` pixels wide.
    fn fit(&mut self, span: f32) {
        self.bars
            .resize(fit(span, BAR_SLOT, MIN_BARS, MAX_BARS), 0.0);
        self.points
            .resize(fit(span, POINT_SLOT, MIN_POINTS, MAX_POINTS), 0.0);
    }

    /// The spectrum's `levels` (0 to 1, low to high, `bands` of them) as the bars, mirrored:
    /// the lowest in the middle, the highest at both ends. On 256ths, so a bar that barely
    /// moved isn't set again; under a 64th (half a pixel), none.
    fn bars(&mut self, levels: &[f32]) {
        let n = self.bars.len();
        for (i, o) in self.bars.iter_mut().enumerate() {
            // From the middle: 0 for the middle bar or the middle two.
            let band = (2 * i).abs_diff(n - 1) / 2;
            let v = levels.get(band).copied().unwrap_or(0.0);
            *o = if v >= 1.0 / 64.0 {
                (v.min(1.0) * 256.0).round() / 256.0
            } else {
                0.0
            };
        }
    }

    /// The waveform: `points` as the line, on 128ths.
    fn line(&mut self, points: &[f32]) {
        for (o, &p) in self.points.iter_mut().zip(points) {
            *o = (p * 128.0).round() / 128.0;
        }
        self.line = true;
    }

    /// Sets what changed: a bar's or point's row in its model (all of them when their number
    /// changed), and the line on or off.
    fn show(&self, ui: &AppWindow) {
        MODELS.with(|(bars, points)| {
            for (model, values) in [(bars, &self.bars), (points, &self.points)] {
                if model.row_count() != values.len() {
                    model.set_vec(values.clone());
                    continue;
                }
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

/// A model of one value a row: a bar's height or a point's.
type Rows = Rc<VecModel<f32>>;

thread_local! {
    /// The bars' and line's models, made once (`attach`) and fitted to the seek line.
    static MODELS: (Rows, Rows) = Default::default();
}

/// Puts the models on `ui`'s `BarScope` (the window, or a snapshot's).
fn attach(ui: &AppWindow) {
    let data = ui.global::<BarScope>();
    MODELS.with(|(bars, points)| {
        data.set_bars(ModelRc::from(bars.clone()));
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
/// falls off toward the treble, and a few tones beating), with no tap and no clock; drawn
/// again as the seek line's width changes.
pub fn show_still(ui: &AppWindow, mode: BarVisualizer) {
    attach(ui);
    if mode == BarVisualizer::Off {
        return;
    }
    show_mode(ui, mode);
    still(ui, mode);
    let weak = ui.as_weak();
    ui.global::<BarScope>().on_span_changed(move || {
        if let Some(ui) = weak.upgrade() {
            still(&ui, mode);
        }
    });
}

fn still(ui: &AppWindow, mode: BarVisualizer) {
    let mut shapes = Shapes::default();
    shapes.fit(ui.global::<BarScope>().get_span());
    if mode == BarVisualizer::Blocks {
        let n = bands(shapes.bars.len());
        let levels: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let k = t * 37.0;
                (0.85 - 0.45 * t + 0.15 * (k * 0.9).sin()).clamp(0.0, 1.0)
            })
            .collect();
        shapes.bars(&levels);
    } else {
        let n = shapes.points.len();
        let points: Vec<f32> = (0..n)
            .map(|i| {
                let x = i as f32 / n as f32 * std::f32::consts::TAU;
                0.45 * (3.0 * x).sin() + 0.25 * (11.0 * x).sin() + 0.1 * (47.0 * x).sin()
            })
            .collect();
        shapes.line(&points);
    }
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
    shapes.fit(ui.global::<BarScope>().get_span());
    let moving = match drawn(&ui, state.setting.get()) {
        BarVisualizer::Off => false,
        BarVisualizer::Blocks => {
            let showing = scope.spectrum(bands(shapes.bars.len()), elapsed.as_secs_f32());
            if showing {
                shapes.bars(scope.levels());
            }
            showing
        }
        BarVisualizer::Line => {
            let (points, sounding) = scope.wave(shapes.points.len());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_draws_no_bars_and_a_flat_line() {
        let mut shapes = Shapes::default();
        shapes.fit(1000.0);
        shapes.bars(&vec![0.0; bands(shapes.bars.len())]);
        shapes.line(&vec![0.0; shapes.points.len()]);
        assert!(shapes.bars.iter().chain(&shapes.points).all(|&v| v == 0.0));
    }

    #[test]
    fn the_bars_and_points_fit_the_seek_line() {
        let mut shapes = Shapes::default();
        // 2560 px wide: a 488 px line.
        shapes.fit(488.0);
        assert_eq!((shapes.bars.len(), shapes.points.len()), (70, 61));
        // A narrow bar's short line keeps a few, a 4K one no more than the analysis gives.
        shapes.fit(40.0);
        assert_eq!(
            (shapes.bars.len(), shapes.points.len()),
            (MIN_BARS, MIN_POINTS)
        );
        shapes.fit(4000.0);
        assert_eq!(
            (shapes.bars.len(), shapes.points.len()),
            (MAX_BARS, MAX_POINTS)
        );
        assert!(bands(MAX_BARS) <= 128, "more bands than the analysis gives");
    }

    #[test]
    fn the_bass_is_in_the_middle_and_the_treble_at_both_ends() {
        let mut shapes = Shapes::default();
        for span in [140.0, 147.0] {
            // An even count of bars, then an odd one.
            shapes.fit(span);
            let n = shapes.bars.len();
            let levels: Vec<f32> = (0..bands(n)).map(|b| 1.0 - b as f32 / 64.0).collect();
            shapes.bars(&levels);
            let bars = &shapes.bars;
            assert!(bars.iter().eq(bars.iter().rev()), "not mirrored: {bars:?}");
            assert_eq!(bars[(n - 1) / 2], 1.0, "{bars:?}");
            assert_eq!(bars[0], levels[bands(n) - 1], "{bars:?}");
        }
    }
}
