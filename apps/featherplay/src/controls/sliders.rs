use std::cell::{Cell, OnceCell};

use featherplay_controller::controller::Action;
use rune::{Color, Drag, El, LiveShape, Phase, Tx, WakeKey, WheelEvent, canvas_live, el, row};

use super::bar::button;
use crate::State;
use crate::ui::meta;
use crate::ui::{Icon, Theme, motion, title};

const CLOCK: f32 = 44.;
const CLOCK_GAP: f32 = 12.;

fn fraction(x: f32, width: f32) -> f32 {
    (x / width.max(1.)).clamp(0., 1.)
}

fn slider(t: &Theme, key: &str, label: String, width: f32, height: f32) -> El {
    el().size(width, height)
        .key(key)
        .role("slider")
        .label(label)
        .focusable(true)
        .focus_ring(2., 2., t.accent)
}

fn tip(s: &State, t: &Theme, text: &str, width: f32) -> El {
    let panel = el()
        .key("tip")
        .size(width, 24.)
        .center()
        .radius(6.)
        .fill(t.raised)
        .border(1., t.border)
        .shadow(2., 8., rune::Color::BLACK.alpha(0.25))
        .child(title(t, text, 12.))
        .a11y_hidden();
    crate::frosted::Surface::Popover.apply(s, panel)
}

// Draw and hit-test the same minimum eight-point cuts, pinned to either
// end of the line for leading and trailing silence.
fn span((start, end): (f32, f32), width: f32) -> (f32, f32) {
    let left = (start * width).round();
    let right = (end * width).round();
    let length = (right - left).max(8.).min(width);
    let from = ((left + right - length) / 2.)
        .round()
        .clamp(0., width - length);
    (from, from + length)
}

fn skip(s: &State, width: f32, at: f32) -> Option<f32> {
    s.controls.silences.iter().rev().find_map(|&mark| {
        let (from, to) = span(mark, width);
        (from..=to).contains(&(width * at)).then_some(mark.1)
    })
}

fn time(ms: u64) -> String {
    let sec = ms / 1_000;
    if sec >= 3_600 {
        format!("{}:{:02}:{:02}", sec / 3_600, sec / 60 % 60, sec % 60)
    } else {
        format!("{}:{:02}", sec / 60, sec % 60)
    }
}

fn duration(s: &State) -> Option<u64> {
    let ms = s.current()?.duration?.as_millis();
    u64::try_from(ms).ok().filter(|&ms| ms > 0)
}

#[derive(Clone, Copy)]
struct SeekPaint {
    rail: Color,
    accent: Color,
    cut: Color,
    dash: Color,
}

// Between changes of the elapsed text, only the fill and thumb move. Leave
// the focus target, accessible range and drag handlers on the slider itself.
#[derive(Default)]
pub(super) struct Progress {
    width: Cell<f32>,
    paint: Cell<Option<SeekPaint>>,
    canvas: LiveShape,
    hover: LiveShape,
    thumb: OnceCell<rune::Live<[f32; 2]>>,
    preview: Option<f32>,
    last_preview: f32,
    due: Option<f64>,
}

impl Progress {
    fn thumb(&self) -> &rune::Live<[f32; 2]> {
        self.thumb.get_or_init(|| rune::Live::new([0.; 2]))
    }

    fn draw(&self, ms: u64, end: u64, marks: &[(f32, f32)], dragging: bool) {
        let Some(t) = self.paint.get() else {
            return;
        };
        let width = self.width.get();
        let x = width * (ms as f32 / end as f32);
        let draw = |canvas: &LiveShape, thickness: f32| {
            let y = 8. - thickness / 2.;
            canvas.update(|shape| {
                let mut shape = shape.view_box(width + 14., 16.).rounded_rect(
                    [7., y, width, thickness],
                    thickness / 2.,
                    t.rail,
                );
                if x > 0. {
                    shape = shape.rounded_rect(
                        [7., y, x.max(thickness), thickness],
                        thickness / 2.,
                        t.accent,
                    );
                }
                for &mark in marks {
                    let (from, to) = span(mark, width);
                    shape = shape.rounded_rect(
                        [7. + from, y - 1., to - from, thickness + 2.],
                        1.,
                        t.cut,
                    );
                    let mut at = from + 2.;
                    while at < to - 2. {
                        let ink = if at < x { t.accent } else { t.dash };
                        shape = shape.rounded_rect(
                            [7. + at, y, (to - 2. - at).min(3.), thickness],
                            1.,
                            ink,
                        );
                        at += 6.;
                    }
                }
                shape
            });
        };
        draw(&self.canvas, 4.);
        if self.preview.is_some() || dragging {
            draw(&self.hover, 6.);
            // A hidden thumb stays put. Advancing playback repaints just the rail.
            self.thumb().set([x, 0.]);
        }
    }
}

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-seek"));
const MIN_STEP: f64 = 1. / 30.;

// Wait for the next physical pixel, capped at 30 updates per second on
// short tracks. A poll can precede the very first layout of the seek line.
fn next_step(ms: u64, end: u64, pixels: f32, speed: f32) -> f64 {
    if pixels < 1. {
        return MIN_STEP;
    }
    let per_pixel = end as f64 / f64::from(pixels);
    let remaining = ((ms as f64 / per_pixel).floor() + 1.) * per_pixel - ms as f64;
    (remaining.ceil() / 1000. / f64::from(speed.clamp(0.1, 4.))).max(MIN_STEP)
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    let end = duration(s);
    let playing = s.player.as_deref().filter(|p| {
        p.playing && p.audible && !p.loading && super::visible(s) && s.controls.scrub.is_none()
    });
    let ms = s.position_ms;
    let progress = &mut s.controls.progress;
    let (Some(p), Some(end)) = (playing, end.filter(|end| ms < *end)) else {
        if progress.due.take().is_some() {
            tx.cancel_wake(WAKE);
        }
        return;
    };
    let now = tx.clock();
    let width = progress.width.get();
    let mut due = now + next_step(ms, end, width * tx.scale(), p.speed);
    if let Some(armed) = progress.due.filter(|due| now < *due) {
        // Other input and the visualizer may poll faster. Never push the
        // pending step back, even when the minimum interval applies.
        due = due.min(armed);
    } else if width > 0. {
        progress.draw(ms, end, &s.controls.silences, false);
    }
    progress.due = Some(due);
    tx.wake_at_key(WAKE, due);
}

// Keep the clock running underneath the preview. Only release changes playback,
// and a change of track during the drag invalidates the gesture.
fn scrub(s: &mut State, drag: &mut Drag, _: &mut Tx) {
    let Some(end) = duration(s) else {
        s.controls.scrub = None;
        return;
    };
    let at = fraction(drag.x, drag.w);
    let at = if drag.phase == Phase::Up {
        skip(s, drag.w, at).unwrap_or(at)
    } else {
        at
    };
    let to = (f64::from(at) * end as f64).round() as u64;
    match drag.phase {
        Phase::Down => s.controls.scrub = s.current().map(|t| (t.id.clone(), to)),
        Phase::Move => {
            if let Some((_, ms)) = &mut s.controls.scrub {
                *ms = to;
            }
        }
        Phase::Up => {
            if let Some((id, _)) = s.controls.scrub.take()
                && !drag.cancelled()
                && s.current().is_some_and(|t| t.id == id)
            {
                s.seek(to.min(end));
            }
        }
    }
}

pub(super) fn position(s: &State, t: &Theme, rail: rune::Color, width: f32, moving: bool) -> El {
    let line = row().size(width, 16.).gap(CLOCK_GAP).center();
    let Some(end) = duration(s) else {
        return line.child(
            el().size(width - 2. * (CLOCK + CLOCK_GAP), 4.)
                .fill(rail)
                .radius(2.)
                .a11y_hidden(),
        );
    };
    let ms = s
        .controls
        .scrub
        .as_ref()
        .map_or(s.position_ms, |(_, ms)| *ms)
        .min(end);
    let clock = if end >= 3_600_000 { 58. } else { CLOCK };
    let range = width - 2. * (clock + CLOCK_GAP);
    let progress = &s.controls.progress;
    let dragging = s.controls.scrub.is_some();
    let at = if dragging {
        Some(ms as f32 / end as f32)
    } else {
        progress.preview
    };
    progress.width.set(range);
    progress.paint.set(Some(SeekPaint {
        rail,
        accent: t.accent,
        cut: t.panel,
        dash: t.overlay(0.4, 0.349),
    }));
    progress.draw(ms, end, &s.controls.silences, dragging);
    let active = f32::from(at.is_some());
    let layer = |canvas: &LiveShape| {
        canvas_live(canvas)
            .absolute(-7., 0.)
            .size(range + 14., 16.)
            .a11y_hidden()
    };
    // Keep the label where the pointer left it for the duration of its fade.
    let preview = at.unwrap_or(progress.last_preview);
    let silence = skip(s, range, preview).is_some();
    let mut stamp = time((f64::from(preview) * end as f64) as u64);
    if silence {
        stamp.push_str("  ");
        stamp.push_str(&s.tr("Silence"));
    }
    let tip_width = clock + if silence { 64. } else { 0. };
    let mut seek = slider(t, "seek", s.tr("Seek"), range, 16.)
        .on_pointer_move_local(|s: &mut State, e, tx| {
            let at = fraction(e.x, e.w);
            if e.pressing {
                return;
            }
            if s.controls.progress.preview == Some(at) {
                tx.live_only();
            } else {
                s.controls.progress.preview = Some(at);
            }
        })
        .on_hover_change(|s: &mut State, inside, _| {
            if !inside && let Some(at) = s.controls.progress.preview.take() {
                s.controls.progress.last_preview = at;
            }
        })
        .child(layer(&progress.canvas))
        .child(motion::moves(
            "seek",
            layer(&progress.hover)
                .opacity(active)
                .opacity_motion(motion::HOVER),
        ))
        .child(motion::moves(
            "seek",
            el().key("seek-thumb")
                .absolute(-7., 1.)
                .live_offset(progress.thumb())
                .size(14., 14.)
                .radius(7.)
                .fill(t.accent)
                .shadow(0., 4., Color::BLACK.alpha(0.4))
                .opacity(active)
                .scale(if moving && at.is_none() { 0.5 } else { 1. })
                .scale_motion(motion::FAST)
                .opacity_motion(motion::FAST)
                .inert()
                .a11y_hidden(),
        ))
        .child(motion::moves(
            "seek",
            tip(s, t, &stamp, tip_width)
                .absolute(range * preview - tip_width / 2., -27.)
                .opacity(active)
                .opacity_motion(motion::FAST),
        ))
        .range_value(ms as f64 / 1000., 0., end as f64 / 1000.)
        .range_step(1.)
        .a11y_value(time(ms))
        .on_drag(scrub)
        .on_step(|s: &mut State, steps, _| s.seek_by(i64::from(steps) * 1000))
        .on_step_limit(move |s: &mut State, max, _| s.seek(if max { end } else { 0 }))
        .on_set_value(move |s: &mut State, seconds, _| {
            s.seek(((seconds * 1000.).round() as u64).min(end))
        });
    if s.player.as_deref().is_some_and(|p| p.loading) {
        let shimmer = el().size(range, 4.).absolute(0., 6.).clip_rounded(2.);
        let overlay = if moving {
            let clear = t.accent.alpha(0.);
            shimmer.child(
                el().size(0.4 * range, 4.)
                    .linear_gradient(
                        std::f32::consts::FRAC_PI_2,
                        [(0., clear), (0.5, t.accent), (1., clear)],
                    )
                    .looping(
                        rune::LoopSpec::slide(1.2, [-1., 0.], [2.5, 0.])
                            .easing(rune::Easing::LINEAR)
                            .fps(30.),
                    ),
            )
        } else {
            shimmer.fill(t.accent.alpha(0.4))
        };
        seek = seek.child(overlay.a11y_hidden());
    }
    line.child(row().w(clock).justify_end().child(meta(t, &time(ms))))
        .child(seek)
        .child(meta(t, &time(end)).w(clock))
}

fn level(s: &State) -> f32 {
    s.player
        .as_ref()
        .map_or(s.settings.volume, |p| p.volume)
        .clamp(0., 1.)
}

fn set(s: &mut State, value: f32, save: bool) {
    let value = value.clamp(0., 1.);
    if s.send(Action::SetVolume { value, save }) && save {
        // A release, mute or accessible value replaces a pending wheel save.
        s.controls.volume_hint = VolumeHint::Off;
    }
}

fn stepped(value: f32, step: u8, steps: i32) -> f32 {
    let grid = f32::from(step.max(1)) / 100.;
    let at = value / grid;
    let from = if steps > 0 {
        (at + 0.01).floor()
    } else {
        (at - 0.01).ceil()
    };
    ((from + steps as f32) * grid).clamp(0., 1.)
}

pub(crate) fn step(s: &mut State, steps: i32) {
    if steps != 0 {
        let value = stepped(level(s), s.settings.volume_step, steps);
        change(s, value);
    }
}

fn change(s: &mut State, value: f32) {
    if s.send(Action::SetVolume { value, save: false }) {
        s.controls.volume_hint = VolumeHint::Pending;
    }
}

pub(super) fn wheel(s: &mut State, outside: bool, e: WheelEvent, tx: &mut Tx) -> bool {
    if s.hidden
        || s.controls.panel.is_some()
        || s.controls.volume_drag.is_some()
        || e.cancelled
        || e.momentum
    {
        return false;
    }
    crate::wheel::volume(s, outside, e, tx)
}

pub(crate) fn wheel_step(s: &mut State, ticks: f32) {
    // The glide supplies fractions of a notch, so never snap to a grid.
    let value = (level(s) + ticks * f32::from(s.settings.volume_step) / 100.).clamp(0., 1.);
    change(s, value);
}

fn adjust(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    if drag.phase == Phase::Down {
        s.controls.volume_drag = Some(level(s));
    }
    let Some(original) = s.controls.volume_drag else {
        return;
    };
    if drag.cancelled() {
        let save = s.controls.volume_hint.unsaved();
        set(s, original, save);
    } else {
        set(s, fraction(drag.x, drag.w), drag.phase == Phase::Up);
    }
    if drag.phase == Phase::Up {
        s.controls.volume_drag = None;
        s.controls.volume_hint = VolumeHint::Until(tx.clock() + 0.4);
    }
}

#[derive(Default)]
pub(super) enum VolumeHint {
    #[default]
    Off,
    Pending,
    SaveAt(f64),
    Until(f64),
}

impl VolumeHint {
    fn unsaved(&self) -> bool {
        matches!(self, Self::Pending | Self::SaveAt(_))
    }
}

// Hiding or closing can suspend the window clock. Don't persist a drag preview.
pub(crate) fn flush_volume(s: &mut State) {
    let save = s.controls.volume_hint.unsaved();
    if let Some(original) = s.controls.volume_drag.take() {
        set(s, original, save);
    } else if save {
        let current = level(s);
        set(s, current, true);
    }
    s.controls.volume_hint = VolumeHint::Off;
}

pub(super) fn poll_hint(s: &mut State, tx: &mut Tx) -> bool {
    const HINT: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-hint"));
    let now = tx.clock();
    if s.hidden {
        flush_volume(s);
    } else if s.controls.volume_drag.is_none() {
        // Rune polls after input in the same frame. Use a single wake for
        // the save, then the remaining half second of the value's hold.
        if matches!(s.controls.volume_hint, VolumeHint::Pending) {
            s.controls.volume_hint = VolumeHint::SaveAt(now + 1.);
        }
        if let VolumeHint::SaveAt(at) = s.controls.volume_hint
            && now >= at
        {
            let current = level(s);
            set(s, current, true);
            s.controls.volume_hint = VolumeHint::Until(at + 0.5);
        }
    }
    let mut dirty = false;
    let wake = match s.controls.volume_hint {
        _ if s.controls.volume_drag.is_some() => None,
        VolumeHint::SaveAt(at) => Some(at),
        VolumeHint::Until(end) if now < end => Some(end),
        VolumeHint::Until(_) => {
            s.controls.volume_hint = VolumeHint::Off;
            tx.animated();
            dirty = true;
            None
        }
        _ => None,
    };
    if s.controls.volume_wake != wake {
        s.controls.volume_wake = wake;
        if let Some(at) = wake {
            tx.wake_at_key(HINT, at);
        } else {
            tx.cancel_wake(HINT);
        }
    }
    dirty
}

/// The button and the slider, or the button alone where there is no width.
pub(super) fn volume(s: &State, t: &Theme, rail: rune::Color, width: f32) -> El {
    let value = level(s);
    let percent = format!("{} %", (value * 100.).round() as u8);
    let (label, icon) = if value > 0. {
        ("Mute", Icon::Volume)
    } else {
        ("Unmute", Icon::Muted)
    };
    let mute = button(t, "mute", &s.tr(label), icon, false).on_press(|s: &mut State| {
        let current = level(s);
        if current > 0. {
            s.controls.unmuted = Some(current);
            set(s, 0., true);
        } else {
            let restore = s.controls.unmuted.unwrap_or(0.7);
            set(s, restore, true);
        }
    });
    if width == 0. {
        return mute;
    }
    let pressed = s.controls.volume_drag.is_some();
    let changing = pressed || !matches!(s.controls.volume_hint, VolumeHint::Off);
    let reduced = s.wheel.reduced.get();
    let fade = match (changing, reduced) {
        (true, false) => motion::FAST,
        (true, true) => motion::REDUCED_FAST,
        (false, false) => rune::Curve::tween(0.25, motion::EASE_OUT),
        (false, true) => rune::Curve::tween(0.12, motion::EASE_OUT),
    };
    let volume = slider(t, "volume", s.tr("Volume"), width, 36.)
        .hover_group_pointer()
        .child(el().absolute(0., 16.).size(width, 4.).radius(2.).fill(rail))
        .child(
            el().absolute(0., 16.)
                .size(width * value, 4.)
                .radius(2.)
                .fill(if pressed { t.text } else { t.dim })
                .group_fill(t.text)
                .group_motion(motion::HOVER, motion::HOVER),
        )
        .child(motion::moves(
            "volume",
            tip(s, t, &percent, 52.)
                .absolute(0., -16.)
                .offset((width * value - 26.).clamp(0., width - 52.), 0.)
                .offset_motion(if pressed || reduced {
                    rune::Anim::INSTANT
                } else {
                    rune::Curve::tween(0.12, motion::EASE_OUT).into()
                })
                .opacity(f32::from(changing))
                .opacity_motion(motion::fade(fade)),
        ))
        .range_value(f64::from(value) * 100., 0., 100.)
        .range_step(f64::from(s.settings.volume_step))
        .a11y_value(&percent)
        .on_step(|s: &mut State, steps, _| step(s, steps))
        .on_step_limit(|s: &mut State, max, _| set(s, if max { 1. } else { 0. }, true))
        .on_set_value(|s: &mut State, percent, _| set(s, percent as f32 / 100., true))
        .on_drag(adjust);
    row()
        .size(super::bar::VOLUME_FIXED + width, 36.)
        .center_y()
        .gap(4.)
        .child(mute)
        .child(volume)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_wakes_at_the_next_pixel_at_playback_speed() {
        assert_eq!(next_step(100, 180_000, 600., 1.), 0.2);
        assert_eq!(next_step(100, 180_000, 600., 2.), 0.1);
        assert_eq!(next_step(100, 180_000, 900., 1.), 0.1);
        assert_eq!(next_step(100, 10_000, 900., 1.), MIN_STEP);
    }

    #[cfg(feature = "probe")]
    #[test]
    fn progress_moves_between_clock_commits_and_stops_on_pause() {
        use rune::{App, AppSpec, Env, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("now-playing", true).unwrap();
        let p = s.player.as_mut().unwrap();
        p.playing = true;
        p.audible = true;
        p.loading = false;
        // Drive the seek line with Rune's virtual clock, independent of how
        // fast the null audio output and the test machine actually run.
        let size = (640., 100.);
        let mut spec = AppSpec::without_init("test", size, |s, _| {
            position(s, &s.theme, s.theme.border, 600., true)
        });
        spec.poll = Some(|s, _, tx| {
            s.position_ms = (tx.clock() * 1000.) as u64;
            poll(s, tx);
            false
        });
        let mut rt = App::new(spec)
            .with_state(s)
            .headless_runtime(size, Env::new(true, 1.5));
        rt.frame(0.);
        assert!(rt.find("seek").is_some());
        let canvas = rt.state.controls.progress.canvas.clone();
        let start = canvas.get();
        let commits = rt.stats.commits;
        for _ in 0..12 {
            rt.frame(1. / 120.);
        }
        let advanced = canvas.get();
        assert_ne!(advanced, start);
        assert_eq!(rt.stats.commits, commits);
        assert!(rt.wake_deadline().is_some());
        rt.state.hidden = true;
        rt.frame(1.);
        assert_eq!(canvas.get(), advanced);
        assert!(rt.wake_deadline().is_none());
        rt.state.hidden = false;
        rt.frame(0.);
        let resumed = canvas.get();
        assert_ne!(resumed, advanced);
        assert!(rt.wake_deadline().is_some());
        rt.state.player.as_mut().unwrap().playing = false;
        rt.frame(0.1);
        assert_eq!(canvas.get(), resumed);
        assert!(rt.wake_deadline().is_none());
    }

    #[test]
    fn drag_uses_the_full_rail_and_clamps_outside() {
        assert_eq!(fraction(-4., 120.), 0.);
        assert_eq!(fraction(0., 120.), 0.);
        assert_eq!(fraction(60., 120.), 0.5);
        assert_eq!(fraction(120., 120.), 1.);
        assert_eq!(fraction(160., 120.), 1.);
    }

    #[test]
    fn short_silences_use_the_displayed_width_including_the_edges() {
        assert_eq!(span((0., 0.01), 100.), (0., 8.));
        assert_eq!(span((0.49, 0.51), 100.), (46., 54.));
        assert_eq!(span((0.99, 1.), 100.), (92., 100.));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn bar_aligns_transport_with_seek_and_previews_without_playback() {
        let _scope = rune::tooling::HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("now-playing", true).unwrap();
        s.settings.sleep_timer = false;
        s.settings.lyrics = true;
        s.settings.playback_speed = 100;
        let mut rt = rune::Runtime::new(
            s,
            |s, cx| crate::controls::bar(s, cx, 1100.),
            (1100., 98.),
            rune::Env::new(true, 1.),
        );
        rt.frame(0.);
        let slider = |name| {
            rt.find_by_role_in("player-bar", "slider", &rt.state.tr(name))
                .unwrap()
                .rect
        };
        assert_eq!(rt.find("play"), Some((540., 32.)));
        assert_eq!(slider("Seek"), [424., 60., 232., 16.]);
        assert_eq!(slider("Volume"), [924., 26., 88., 36.]);
        assert_eq!(rt.find("queue"), Some((1046., 44.)));
        let at = rt.state.position_ms;
        let thumb = |rt: &rune::Runtime<State>| rt.presented_pose("seek-thumb").unwrap().scale();
        rt.pointer_move(540., 68.);
        rt.frame(0.);
        rt.frame(0.035);
        assert!(
            thumb(&rt) > 0.5 && thumb(&rt) < 1.,
            "thumb scale {}",
            thumb(&rt)
        );
        rt.frame(0.11);
        assert_eq!(thumb(&rt), 1.);
        assert_eq!(rt.state.controls.progress.preview, Some(0.5));
        assert_eq!(rt.state.position_ms, at);
        rt.pointer_leave();
        rt.frame(0.2);
        assert_eq!(rt.state.controls.progress.preview, None);
    }

    #[test]
    fn elapsed_time_rolls_over_at_an_hour() {
        assert_eq!(time(3_599_999), "59:59");
        assert_eq!(time(3_600_000), "1:00:00");
    }

    #[test]
    fn volume_steps_to_the_next_grid_line_in_either_direction() {
        for (start, delta, expected) in [
            (0.37, 1, 40),
            (0.37, -1, 35),
            (0.4, -1, 35),
            (0.99, 2, 100),
            (0.01, -2, 0),
        ] {
            assert_eq!((stepped(start, 5, delta) * 100.).round() as i32, expected);
        }
    }

    #[cfg(feature = "probe")]
    #[track_caller]
    fn expect_volume(
        actions: &mut tokio::sync::mpsc::UnboundedReceiver<Action>,
        expected: f32,
        saved: bool,
    ) {
        let Ok(Action::SetVolume { value, save }) = actions.try_recv() else {
            panic!("expected volume {expected}, save={saved}");
        };
        assert!(
            (value - expected).abs() < 1e-6,
            "volume {value}, expected {expected}"
        );
        assert_eq!(save, saved);
    }

    #[cfg(feature = "probe")]
    #[test]
    fn fractional_wheel_over_seek_and_volume_saves_once_after_rest() {
        use rune::{App, AppSpec, Env, tooling::HeadlessScopeGuard};

        fn hint(rt: &rune::Runtime<State>, label: &str) -> f32 {
            rt.elements()
                .iter()
                .find(|e| !e.exiting && e.text.as_deref() == Some(label))
                .map_or(0., |e| e.opacity)
        }

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("now-playing", true).unwrap();
        s.settings.volume_step = 5;
        s.player.as_mut().unwrap().volume = 0.5;
        let pos = s.position_ms;
        let size = (1100., 98.);
        let mut spec =
            AppSpec::without_init("test", size, |s, cx| crate::controls::bar(s, cx, 1100.));
        spec.poll = Some(|s, _, tx| crate::wheel::poll(s, tx) | poll_hint(s, tx));
        let mut rt = App::new(spec)
            .with_state(s)
            .headless_runtime(size, Env::new(true, 1.));
        rt.frame(0.);
        let mut actions = rt.state.transport.capture_actions();
        let (x, y) = rt.find("seek").unwrap();
        rt.wheel_event(WheelEvent::new(0., 20.).ticks(Some(0.5)).at(x, y));
        rt.frame(0.);
        assert_eq!(rt.state.position_ms, pos);
        assert!(actions.is_empty());
        // Observe each 15 ms step. Larger advances can contain several
        // animation frames and thus several distinct preview messages.
        for value in [0.5109375, 0.51875, 0.5234375, 0.525] {
            rt.frame(0.015);
            expect_volume(&mut actions, value, false);
            assert!((level(&rt.state) - value).abs() < 1e-6);
        }
        rt.frame(0.75);
        let (x, y) = rt.find("volume").unwrap();
        rt.state.settings.volume_step = 2;
        rt.wheel_event(WheelEvent::new(0., -15.).precise(true).at(x, y));
        rt.frame(0.);
        assert!((level(&rt.state) - 0.52).abs() < 1e-6);
        expect_volume(&mut actions, 0.52, false);
        rt.frame(0.99);
        assert!(actions.is_empty());
        rt.frame(0.02);
        expect_volume(&mut actions, 0.52, true);
        assert!(matches!(
            rt.state.controls.volume_hint,
            VolumeHint::Until(_)
        ));
        rt.frame(0.48);
        assert_eq!(hint(&rt, "52 %"), 1.);
        rt.frame(0.02);
        assert!(matches!(rt.state.controls.volume_hint, VolumeHint::Off));
        rt.frame(0.06);
        let opacity = hint(&rt, "52 %");
        assert!(opacity > 0. && opacity < 1., "fade opacity {opacity}");
        rt.frame(0.3);
        assert_eq!(hint(&rt, "52 %"), 0.);
        assert!(actions.is_empty());
        assert!(rt.wake_deadline().is_none());

        // A drag takes over a pending wheel save. Holding it past the
        // deadline must never persist the preview, only the release.
        rt.wheel_event(WheelEvent::new(0., 60.).at(x, y));
        rt.frame(0.);
        expect_volume(&mut actions, 0.54, false);
        rt.pointer_down(x, y);
        rt.frame(0.);
        expect_volume(&mut actions, 0.5, false);
        rt.frame(1.1);
        assert!(actions.is_empty());
        rt.pointer_up(x, y);
        rt.frame(0.);
        expect_volume(&mut actions, 0.5, true);
        rt.frame(0.39);
        assert_eq!(hint(&rt, "50 %"), 1.);
        rt.frame(0.02);
        rt.frame(1.2);
        assert_eq!(hint(&rt, "50 %"), 0.);
        assert!(actions.is_empty());
        assert!(rt.wake_deadline().is_none());
    }

    #[cfg(feature = "probe")]
    #[test]
    fn wheel_clamps_and_flushes_only_unsaved_volume_on_hide_or_quit() {
        let mut s = crate::probe::start("now-playing", true).unwrap();
        let mut actions = s.transport.capture_actions();
        let mut tx = Tx::default();
        for (dy, expected) in [(6000., 1.), (-6000., 0.)] {
            assert!(wheel(&mut s, false, WheelEvent::new(0., dy), &mut tx));
            assert_eq!(level(&s), expected);
            expect_volume(&mut actions, expected, false);
        }
        poll_hint(&mut s, &mut tx);
        s.hidden = true;
        poll_hint(&mut s, &mut tx);
        assert!(s.controls.volume_wake.is_none());
        expect_volume(&mut actions, 0., true);
        flush_volume(&mut s);
        assert!(actions.is_empty());

        s.hidden = false;
        s.settings.volume_step = 5;
        step(&mut s, 1);
        expect_volume(&mut actions, 0.05, false);
        flush_volume(&mut s);
        expect_volume(&mut actions, 0.05, true);
        step(&mut s, 1);
        expect_volume(&mut actions, 0.1, false);
        set(&mut s, 0.7, true);
        flush_volume(&mut s);
        expect_volume(&mut actions, 0.7, true);
        assert!(actions.is_empty());
    }
}
