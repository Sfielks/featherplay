//! Follow the measured centre of the sung row. The viewport carries the
//! leading motion. Only the difference for trailing rows is a live transform,
//! so wheel input can take over at the current position without a view pass.
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

use rune::{Curve, Cx, Easing, El, Live, ScrollSource, Tx, WakeKey, el};

use crate::{Page, State};

pub(super) const LIST: &str = "lyrics-lines";
pub(super) const BODY: &str = "lyrics-rows";
const FOLLOW: WakeKey = WakeKey::new(u64::from_be_bytes(*b"lyr-move"));
const HOLD: f64 = 5.;
const TIME: f64 = 0.4;
const STAGGER: f64 = 0.03;
const RIPPLE: usize = 4;
const BANDS: usize = RIPPLE * 2 + 1;
const LYRIC: Easing = Easing::cubic(0.42, 0., 0.18, 1.);

// Playback commits are instant. Keep the same live sources on neighbouring
// lines so only their text scale and karaoke opacity ease between changes.
struct Emphasis {
    scale: Live<f32>,
    opacity: Live<f32>,
}

// The outer bands include every row at least four lines away. Both sides
// are bound so reversing a glide doesn't require replacing any handlers.
fn band(row: usize, active: Option<usize>) -> usize {
    (row + RIPPLE + 1)
        .saturating_sub(active.map_or(0, |i| i + 1))
        .min(BANDS - 1)
}

#[derive(Clone, Copy)]
struct Target {
    active: Option<usize>,
    y: f32,
    height: f32,
    karaoke: bool,
    side: bool,
    reduced: bool,
}

struct Glide {
    start: f64,
    from: f32,
    to: f32,
    shifts: [f32; BANDS],
}

impl Glide {
    fn sample(&self, now: f64) -> (f32, [f32; BANDS]) {
        let mut ys = [0.; BANDS];
        for (i, y) in ys.iter_mut().enumerate() {
            let delay = if self.to < self.from {
                RIPPLE.saturating_sub(i)
            } else {
                i.saturating_sub(RIPPLE)
            };
            let elapsed = now - self.start - delay as f64 * STAGGER;
            let k = LYRIC.eval((elapsed / TIME).clamp(0., 1.) as f32);
            *y = self.to + (self.from - self.shifts[i] - self.to) * (1. - k);
        }
        let lead = ys[RIPPLE];
        (lead, ys.map(|y| lead - y))
    }
}

#[derive(Default)]
pub(super) struct Follow {
    offsets: OnceCell<[Live<[f32; 2]>; BANDS]>,
    emphasis: RefCell<HashMap<usize, Emphasis>>,
    target: Option<Target>,
    offset: f32,
    glide: Option<Glide>,
    until: Option<f64>,
    show_resume: bool,
    armed: bool,
}

impl Follow {
    pub(super) fn paused(&self) -> bool {
        self.until.is_some()
    }

    pub(super) fn resume(&mut self) {
        self.until = None;
        self.show_resume = false;
    }

    pub(super) fn reset(&mut self) {
        self.stop();
        self.resume();
        self.target = None;
        self.emphasis.get_mut().clear();
    }

    fn stop(&mut self) {
        if self.glide.take().is_some() {
            self.shift([0.; BANDS]);
        }
    }

    fn shift(&self, values: [f32; BANDS]) {
        if let Some(offsets) = self.offsets.get() {
            for (offset, y) in offsets.iter().zip(values) {
                offset.set([0., y]);
            }
        }
    }

    pub(super) fn row(&self, item: El, i: usize, active: Option<usize>) -> El {
        let offsets = self
            .offsets
            .get_or_init(|| std::array::from_fn(|_| Live::new([0., 0.])));
        item.live_offset(&offsets[band(i, active)])
    }

    pub(super) fn prepare(&self, active: Option<usize>, reduced: bool) {
        let centre = active.unwrap_or(0);
        self.emphasis
            .borrow_mut()
            .retain(|&i, _| !reduced && i.abs_diff(centre) <= RIPPLE);
    }

    pub(super) fn lift(
        &self,
        group: El,
        i: usize,
        active: Option<usize>,
        effects: bool,
        karaoke: bool,
    ) -> El {
        // Keep the full-width press target and wrap fixed while the text lifts.
        let group = group.origin(if karaoke { 0.5 } else { 0. }, 0.5);
        if i.abs_diff(active.unwrap_or(0)) > RIPPLE {
            return group.scale(0.9);
        }
        let scale = match (active == Some(i), effects) {
            (false, _) => 0.9,
            (true, false) => 1.,
            (true, true) => 1.015,
        };
        let mut lines = self.emphasis.borrow_mut();
        let line = lines.entry(i).or_insert_with(|| Emphasis {
            scale: Live::new(scale),
            opacity: Live::new(0.),
        });
        line.scale.set(scale);
        group.live_scale(line.scale.smooth_with(Curve::tween(TIME as f32, LYRIC)))
    }

    pub(super) fn karaoke(
        &self,
        item: El,
        i: usize,
        active: Option<usize>,
        preview: Option<usize>,
    ) -> El {
        let opacity = if active == Some(i) {
            1.
        } else if preview == Some(i) {
            0.45
        } else {
            0.
        };
        let item = if opacity == 0. { item.inert() } else { item };
        let lines = self.emphasis.borrow();
        let Some(line) = lines.get(&i) else {
            return item.opacity(opacity);
        };
        line.opacity.set(opacity);
        let duration = if opacity == 0. { 0.24 } else { 0.4 };
        item.live_opacity(
            line.opacity
                .smooth_with(Curve::tween(duration, crate::ui::motion::EASE_OUT)),
        )
    }

    fn wake(&mut self, tx: &mut Tx, at: f64) {
        self.armed = true;
        tx.wake_at_key(FOLLOW, at);
    }

    fn cancel(&mut self, tx: &mut Tx) {
        if self.armed {
            self.armed = false;
            tx.cancel_wake(FOLLOW);
        }
    }

    fn interrupt(&mut self, tx: &mut Tx) {
        self.stop();
        if !self.paused() {
            // The outer wheel listener scrolls live-only. Commit once to
            // remove the marker and show the resume button.
            self.show_resume = true;
            tx.request_poll();
        }
        let end = tx.clock() + HOLD;
        self.until = Some(end);
        self.wake(tx, end);
    }

    fn place(&mut self, target: Target, tx: &mut Tx) {
        let old = self.target.replace(target);
        let travel = (target.y - self.offset).abs();
        // Mount, resize, decoration changes and jumps of a viewport or
        // more land immediately. A resume can move within the same line.
        if let Some(old) = old
            && !target.reduced
            && old.side == target.side
            && old.karaoke == target.karaoke
            && (old.active != target.active || old.y == target.y)
            && travel > 0.
            && travel < target.height
        {
            let now = tx.clock();
            let shifts = self.glide.as_ref().map_or([0.; BANDS], |g| {
                let (_, previous) = g.sample(now);
                let delta = target.active.map_or(0, |i| i + 1) as isize
                    - old.active.map_or(0, |i| i + 1) as isize;
                std::array::from_fn(|i| previous[i.saturating_add_signed(delta).min(BANDS - 1)])
            });
            self.glide = Some(Glide {
                start: now,
                from: self.offset,
                to: target.y,
                shifts,
            });
            self.step(tx);
        } else {
            self.stop();
            self.cancel(tx);
            tx.scroll_to_instant(LIST, 0., target.y);
        }
    }

    fn step(&mut self, tx: &mut Tx) {
        let Some(g) = &self.glide else { return };
        let now = tx.clock();
        let (offset, shifts) = g.sample(now);
        if offset != self.offset {
            tx.scroll_to_instant(LIST, 0., offset);
        }
        if now >= g.start + TIME + RIPPLE as f64 * STAGGER {
            self.stop();
            self.cancel(tx);
        } else {
            self.shift(shifts);
            self.wake(tx, now);
        }
    }
}

pub(crate) fn poll_follow(s: &mut State, tx: &mut Tx) -> bool {
    if s.lyrics.follow.target.is_none() && !s.lyrics.follow.armed {
        return false;
    }
    if s.hidden
        || (s.page != Page::Lyrics && !crate::queue::side_lyrics(s))
        || !s.settings.lyrics
        || s.lyrics.lines().is_empty()
        || s.lyrics.menu
        || s.lyrics.picker.open
    {
        s.lyrics.follow.reset();
        s.lyrics.follow.cancel(tx);
        return false;
    }
    let follow = &mut s.lyrics.follow;
    if let Some(end) = follow.until {
        if tx.clock() < end {
            return std::mem::take(&mut follow.show_resume);
        }
        follow.resume();
        follow.cancel(tx);
        return true;
    }
    if follow.glide.is_some() {
        follow.step(tx);
    } else {
        follow.cancel(tx);
    }
    false
}

// Rune sends subsequent deltas to the listener that took the gesture.
// Observe them there too, so the five seconds start at the last input.
pub(crate) fn wheel(s: &mut State, key: &str, tx: &mut Tx) {
    if key == LIST && !s.lyrics.lines().is_empty() {
        s.lyrics.follow.interrupt(tx);
    }
}

pub(super) fn track(s: &State, cx: &Cx<State>, list: El, active: Option<usize>, side: bool) -> El {
    let karaoke = s.lyrics.karaoke;
    let list = list.on_scroll_offset_state(move |s: &mut State, pos, tx| {
        let f = &mut s.lyrics.follow;
        f.offset = pos.offset[1];
        if matches!(pos.source, ScrollSource::Direct | ScrollSource::Momentum) {
            if karaoke {
                if let Some(target) = f.target {
                    tx.scroll_to_instant(LIST, 0., target.y);
                }
            } else {
                f.interrupt(tx);
            }
        }
        tx.live_only();
    });
    if s.lyrics.follow.paused() || s.hidden {
        return list;
    }
    // Register all reads on the first pass, even before any row exists.
    // Rune bounds how many times it resolves layout reads per commit.
    let row = active.and_then(|i| cx.layout(&format!("lyric-{i}")));
    let (Some([_, top, _, height]), Some([_, content])) = (cx.layout(LIST), cx.layout_size(BODY))
    else {
        return list;
    };
    let y = if let Some([_, y, _, h]) = row {
        let anchor = if karaoke { height * 0.42 } else { height / 3. };
        (y - top + h * 0.5 - anchor).clamp(0., (content - height).max(0.))
    } else {
        0.
    };
    let reduced = cx.is_reduced_motion();
    let target = Target {
        active,
        y,
        height,
        karaoke,
        side,
        reduced,
    };
    // Layout reads are unscrolled. Only a new destination mounts a marker,
    // so word highlighting and the glide itself never restart the motion.
    let key = format!(
        "follow-{}-{active:?}-{y}-{height}-{karaoke}-{side}-{reduced}",
        s.lyrics.generation
    );
    list.child(
        el().absolute(0., 0.)
            .size(0., 0.)
            .key(key)
            .on_mount(move |s: &mut State, tx| {
                s.lyrics.follow.place(target, tx);
                tx.live_only();
            }),
    )
}

#[cfg(all(test, feature = "probe"))]
pub(super) fn long_sheet(s: &mut State) {
    use crate::lyrics::lookup::Sheet;
    use featherplay_lyrics::Line;
    use std::{sync::Arc, time::Duration};

    let mut sheet = Sheet::default();
    sheet.credit = "Source".into();
    sheet.lines = (0..40)
        .map(|i| Line {
            start: Duration::from_secs(i + 1),
            text: format!("Verse {i}"),
        })
        .collect();
    s.lyrics.sheet = Some(Arc::new(sheet));
    s.lyrics.extra.clear();
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use rune::{App, AppSpec, Env, Runtime, WheelEvent, col, tooling::HeadlessScopeGuard};

    fn lyrics() -> Runtime<State> {
        let mut s = crate::probe::start("lyrics", true).unwrap();
        long_sheet(&mut s);
        s.position_ms = 11_000;
        // Drive only the lyrics view and wheel with Rune's logical clock.
        // The player and cover workers must not advance or invalidate it.
        let spec = AppSpec {
            poll: Some(|s: &mut State, _, tx| {
                s.wheel.poll(tx);
                poll_follow(s, tx)
            }),
            ..AppSpec::without_init("lyrics", (720., 540.), |s, cx| {
                col()
                    .w_full()
                    .h_full()
                    .child(crate::lyrics::view(s, cx, 720.))
            })
        };
        let mut rt = crate::wheel::configure(App::new(spec), s)
            .headless_runtime((720., 540.), Env::new(true, 1.));
        rt.check_live_only(false);
        rt.frame(0.);
        rt.frame(0.6);
        rt
    }

    fn turn(rt: &mut Runtime<State>) {
        let (x, y) = rt.find(LIST).unwrap();
        rt.wheel_event(
            WheelEvent::new(0., -60.)
                .notch(true)
                .ticks(Some(-1.))
                .at(x, y),
        );
        rt.frame(0.);
    }

    fn offset(rt: &Runtime<State>) -> f64 {
        rt.scroll_offset_f64(LIST).unwrap().1
    }

    fn line(rt: &Runtime<State>, i: usize) -> f32 {
        rt.find(&format!("lyric-{i}")).unwrap().1
    }

    #[test]
    fn intro_and_large_jumps_land_immediately_and_resize_keeps_the_anchor() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = lyrics();
        let anchor = line(&rt, 10);
        rt.update(|s, _| s.position_ms = 31_000);
        rt.frame(0.);
        assert!((line(&rt, 30) - anchor).abs() < 0.1);
        rt.set_viewport((720., 690.), 1.);
        rt.frame(0.);
        assert!((line(&rt, 30) - anchor - 50.).abs() < 0.1);
        assert!(rt.state.lyrics.follow.glide.is_none());
        rt.update(|s, _| s.position_ms = 0);
        rt.frame(0.);
        assert_eq!(offset(&rt), 0.);
        rt.update(|s, _| s.position_ms = 1_000);
        rt.frame(0.);
        assert_eq!(offset(&rt), 0.);
        turn(&mut rt);
        rt.frame(0.2);
        assert!(offset(&rt) > 0.);
        rt.click("lyrics-follow");
        rt.frame(0.6);
        assert_eq!(offset(&rt), 0.);
        assert!(!rt.state.lyrics.follow.paused());
        assert_eq!(rt.wake_deadline(), None);
    }

    #[test]
    fn follow_staggers_both_ways_without_rebuilding_the_view() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = lyrics();
        let start = offset(&rt);
        assert!(start > 0.);
        let anchor = line(&rt, 10);
        let ahead = line(&rt, 14);
        rt.update(|s, _| s.position_ms = 12_000);
        rt.frame(0.);
        let commits = rt.stats.commits;
        rt.frame(0.08);
        assert!(offset(&rt) > start);
        assert!((line(&rt, 14) - ahead).abs() < 0.1);
        rt.frame(0.32);
        assert!((line(&rt, 11) - anchor).abs() < 0.1);
        rt.frame(0.13);
        assert_eq!(rt.stats.commits, commits);
        assert_eq!(rt.wake_deadline(), None);
        let above = line(&rt, 7);
        rt.update(|s, _| s.position_ms = 11_000);
        rt.frame(0.);
        rt.frame(0.08);
        assert!((line(&rt, 7) - above).abs() < 0.1);
        rt.frame(0.5);
        assert_eq!(offset(&rt), start);
        assert_eq!(rt.wake_deadline(), None);

        rt.update(|s, _| s.position_ms = 35_000);
        rt.frame(0.);
        let credit = |rt: &Runtime<State>| rt.find("lyrics-sources").unwrap().1;
        let before = credit(&rt);
        let gap = before - line(&rt, 39);
        rt.update(|s, _| s.position_ms = 36_000);
        rt.frame(0.);
        rt.frame(0.2);
        assert!(credit(&rt) < before);
        assert!((credit(&rt) - line(&rt, 39) - gap).abs() < 0.1);
    }

    #[test]
    fn wheel_interrupts_and_resumes_five_seconds_after_the_last_turn() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = lyrics();
        let start = offset(&rt);
        rt.update(|s, _| s.position_ms = 12_000);
        rt.frame(0.);
        rt.frame(0.14);
        let interrupted = offset(&rt);
        assert!(interrupted > start);
        turn(&mut rt);
        rt.frame(0.09);
        assert!((offset(&rt) - interrupted - 45.).abs() < 0.01);
        turn(&mut rt);
        rt.frame(0.3);
        let held = offset(&rt);
        assert!((held - interrupted - 120.).abs() < 0.01);
        rt.update(|s, _| s.position_ms = 11_000);
        rt.frame(4.65);
        assert!(rt.find("lyrics-follow").is_some());
        assert_eq!(offset(&rt), held);
        rt.frame(0.06);
        assert!(rt.find("lyrics-follow").is_none());
        rt.frame(0.54);
        assert_eq!(offset(&rt), start);
        assert_eq!(rt.wake_deadline(), None);
    }

    #[test]
    fn karaoke_marks_a_gap_and_previews_the_next_sung_line() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = lyrics();
        rt.update(|s, _| {
            let mut sheet = crate::lyrics::lookup::Sheet::default();
            sheet.lines = s.lyrics.lines().to_vec();
            sheet.lines[11].text.clear();
            sheet.lines[12].text = "  ".into();
            s.lyrics.show(sheet.into(), true);
            s.lyrics.karaoke = true;
        });
        rt.frame(0.);
        let anchor = line(&rt, 10);
        for reduced in [false, true] {
            rt.set_system_reduced_motion(reduced);
            rt.update(|s, _| s.position_ms = 12_000);
            rt.frame(0.);
            if !reduced {
                rt.frame(0.6);
            }
            let (x, y) = rt.find("lyrics-gap").expect("instrumental cue");
            assert!((x - rt.find(LIST).unwrap().0).abs() < 1.);
            assert!((y - anchor).abs() < 1.);
            let rows = rt.elements();
            assert!(
                rows.iter()
                    .any(|e| e.text.as_deref() == Some("Instrumental"))
            );
            let next = rows
                .iter()
                .find(|e| e.key.as_deref() == Some("lyric-13"))
                .unwrap();
            assert!(next.opacity > 0. && next.opacity < 1. && line(&rt, 13) > y);
            rt.update(|s, _| s.position_ms = 13_000);
            rt.frame(0.);
            assert_eq!(rt.find("lyrics-gap"), Some((x, y)));
            assert!(rt.state.lyrics.follow.glide.is_none());
            rt.update(|s, _| s.position_ms = 14_000);
            rt.frame(0.);
            if !reduced {
                rt.frame(0.6);
            }
            assert!(rt.find("lyrics-gap").is_none());
            assert!((line(&rt, 13) - anchor).abs() < 1.);
        }
    }

    #[test]
    fn karaoke_ignores_wheels_and_reduced_motion_lands_immediately() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = lyrics();
        let normal_anchor = line(&rt, 10);
        rt.update(|s, _| s.position_ms = 12_000);
        rt.frame(0.);
        rt.frame(0.1);
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        assert!((line(&rt, 11) - normal_anchor).abs() < 0.1);
        assert!(rt.state.lyrics.follow.glide.is_none());
        rt.update(|s, _| s.lyrics.karaoke = true);
        rt.frame(0.);
        let anchor = line(&rt, 11);
        let start = offset(&rt);
        turn(&mut rt);
        rt.frame(0.3);
        assert!(!rt.state.lyrics.follow.paused());
        assert_eq!(offset(&rt), start);
        rt.update(|s, _| s.position_ms = 13_000);
        rt.frame(0.);
        assert!((line(&rt, 12) - anchor).abs() < 0.1);
        assert!(rt.state.lyrics.follow.glide.is_none());
        rt.set_system_reduced_motion(false);
        rt.frame(0.);
        rt.update(|s, _| s.position_ms = 14_000);
        rt.frame(0.);
        rt.frame(0.1);
        let next = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("lyric-13"))
            .unwrap();
        assert!(next.opacity > 0.45 && next.opacity < 1.);
        rt.frame(0.6);
        assert_eq!(rt.wake_deadline(), None);
    }
}
