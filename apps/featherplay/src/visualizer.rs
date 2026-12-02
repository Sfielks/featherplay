//! The player bar's visualizer (`ui/bar_scope.slint`, Settings' `bar_visualizer`): off, the
//! spectrum as columns of small blocks, or the waveform as a line. A click on the bar's empty
//! space cycles it, and the choice is saved.
//!
//! It costs nothing while off: the output's tap (`featherplay_audio::set_scope`) is off too and
//! no clock runs. On, a 30 fps clock reads the tap while sound plays and the window shows, and
//! writes the shape as one path. On a pause the shape eases back to rest, and then the clock
//! stops until sound plays again.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::Duration;

use featherplay_audio::{Scope, set_scope};
use featherplay_store::BarVisualizer;
use slint::{ComponentHandle, Timer, TimerMode};

use crate::app::Ctx;
use crate::pages::settings;
use crate::ui::{AppWindow, BarScope, BarScopeMode};

/// One frame: 30 fps, the playing mark's rate.
const FRAME: Duration = Duration::from_millis(33);
/// Blocks: the columns across the bar, each `COLUMN` wide in the path's box.
const COLUMNS: usize = 48;
const COLUMN: f32 = 10.0;
/// The bar's height in the path's box (`Theme.bar-h`, so a block is a pixel size).
const VIEW_H: f32 = 88.0;
/// A block's height and the gap above it; a full column is `ROWS` of them.
const BLOCK: f32 = 3.5;
const BLOCK_GAP: f32 = 1.5;
const ROWS: usize = 16;
/// Line: the points across the bar, `STEP` apart in the path's box, and how far a full-scale
/// peak reaches from the middle.
const POINTS: usize = 96;
const STEP: f32 = 4.0;
const SWING: f32 = 36.0;

struct State {
    mode: Cell<BarVisualizer>,
    /// Sound is coming out (`PlayerState::audible`).
    audible: Cell<bool>,
    timer: Timer,
    scope: RefCell<Option<Scope>>,
    path: RefCell<String>,
}

thread_local! {
    static STATE: Rc<State> = Rc::new(State {
        mode: Cell::new(BarVisualizer::Off),
        audible: Cell::new(false),
        timer: Timer::default(),
        scope: RefCell::default(),
        path: RefCell::default(),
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

/// The window shows again (from the tray): the clock comes back if sound plays.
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
        } else if scope.is_none() {
            *scope = Some(Scope::new());
        }
    });
    set_scope(mode != BarVisualizer::Off);
    let data = ui.global::<BarScope>();
    data.set_commands("".into());
    data.set_mode(match mode {
        BarVisualizer::Off => BarScopeMode::Off,
        BarVisualizer::Blocks => BarScopeMode::Blocks,
        BarVisualizer::Line => BarScopeMode::Line,
    });
    data.set_view_h(VIEW_H);
    data.set_view_w(match mode {
        BarVisualizer::Line => (POINTS - 1) as f32 * STEP,
        _ => COLUMNS as f32 * COLUMN,
    });
    wake(ctx);
}

/// Whether the clock runs: only while the mode isn't off, sound plays and the window shows,
/// and on a pause until the shape is at rest.
pub fn runs() -> bool {
    STATE.with(|s| s.timer.running())
}

/// For `--snapshot --visualizer`: the mode, drawn still from a made-up sound (a spectrum that
/// falls off toward the treble, and two tones beating), with no tap and no clock.
pub fn show_still(ui: &AppWindow, mode: BarVisualizer) {
    if mode == BarVisualizer::Off {
        return;
    }
    let data = ui.global::<BarScope>();
    let mut path = String::new();
    if mode == BarVisualizer::Blocks {
        let levels: Vec<f32> = (0..COLUMNS)
            .map(|i| {
                let t = i as f32 / COLUMNS as f32;
                (0.85 - 0.55 * t + 0.18 * (i as f32 * 1.7).sin()).clamp(0.0, 1.0)
            })
            .collect();
        blocks(&levels, &mut path);
        data.set_mode(BarScopeMode::Blocks);
        data.set_view_w(COLUMNS as f32 * COLUMN);
    } else {
        let points: Vec<f32> = (0..POINTS)
            .map(|i| {
                let x = i as f32 / POINTS as f32 * std::f32::consts::TAU;
                0.45 * (3.0 * x).sin() + 0.25 * (11.0 * x).sin()
            })
            .collect();
        line(&points, &mut path);
        data.set_mode(BarScopeMode::Line);
        data.set_view_w((POINTS - 1) as f32 * STEP);
    }
    data.set_view_h(VIEW_H);
    data.set_commands(path.into());
}

/// Starts the clock if it should run and doesn't.
fn wake(ctx: &Rc<Ctx>) {
    let state = STATE.with(Rc::clone);
    let on = state.mode.get() != BarVisualizer::Off;
    if !on || !state.audible.get() || state.timer.running() || crate::memory::is_hidden() {
        return;
    }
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
    let mut path = state.path.borrow_mut();
    path.clear();
    let moving = match state.mode.get() {
        BarVisualizer::Off => false,
        BarVisualizer::Blocks => {
            let (levels, moving) = scope.spectrum(COLUMNS);
            blocks(levels, &mut path);
            moving
        }
        BarVisualizer::Line => {
            let (points, moving) = scope.wave(POINTS);
            line(points, &mut path);
            moving
        }
    };
    ui.global::<BarScope>().set_commands(path.as_str().into());
    // At rest after a pause: the clock waits for the next sound (`player_changed`).
    if !moving && !state.audible.get() {
        state.timer.stop();
        ui.global::<BarScope>().set_commands("".into());
    }
}

/// The spectrum's `levels` (0 to 1) as columns of blocks from the bar's foot.
pub fn blocks(levels: &[f32], out: &mut String) {
    let w = COLUMN * 0.7;
    for (i, &level) in levels.iter().enumerate() {
        let lit = (level * ROWS as f32).round() as usize;
        let x = i as f32 * COLUMN + (COLUMN - w) / 2.0;
        for row in 0..lit.min(ROWS) {
            let y = VIEW_H - 4.0 - (row + 1) as f32 * (BLOCK + BLOCK_GAP) + BLOCK_GAP;
            let _ = write!(out, "M{x:.1} {y:.1}h{w:.1}v{BLOCK}h-{w:.1}z");
        }
    }
}

/// The waveform's `points` (-1 to 1) as one line across the bar's middle.
pub fn line(points: &[f32], out: &mut String) {
    let mid = VIEW_H / 2.0;
    for (i, &p) in points.iter().enumerate() {
        let x = i as f32 * STEP;
        let y = mid - p * SWING;
        let _ = write!(out, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_draws_no_blocks_and_a_flat_line() {
        let mut out = String::new();
        blocks(&[0.0; COLUMNS], &mut out);
        assert!(out.is_empty());
        line(&[0.0; 3], &mut out);
        assert_eq!(out, "M0.0 44.0L4.0 44.0L8.0 44.0");
    }

    #[test]
    fn a_full_column_stays_inside_the_bar() {
        let mut out = String::new();
        blocks(&[1.0], &mut out);
        assert_eq!(out.matches('M').count(), ROWS);
        let top = VIEW_H - 4.0 - ROWS as f32 * (BLOCK + BLOCK_GAP) + BLOCK_GAP;
        assert!(top >= 0.0, "{top}");
    }
}
