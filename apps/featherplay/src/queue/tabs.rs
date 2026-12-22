//! The pill and label colours follow one position in tabs. Only their paint
//! properties change on a glide, leaving the virtual lists alone.
use std::cell::Cell;
use std::time::Duration;

use rune::{Color, Easing, El, Live, Tx, el, row};

use super::{Tab, tab};
use crate::State;
use crate::ui::{Icon, Theme, hit, icon_button, motion, title};

const GLIDE: Easing = Easing::cubic(0.22, 1.25, 0.36, 1.);

struct Glide {
    from: f32,
    to: f32,
    at: f32,
    start: f64,
}

impl Glide {
    fn new(at: f32) -> Self {
        Self {
            from: at,
            to: at,
            at,
            start: 0.,
        }
    }

    fn settled(&self, target: f32) -> bool {
        self.from == target && self.to == target
    }

    fn step(&mut self, to: f32, now: f64, duration: f64) -> bool {
        if self.to != to {
            self.start = now;
            self.from = self.at;
            self.to = to;
        }
        let elapsed = now - self.start;
        if elapsed >= duration || self.from == to {
            self.at = to;
            self.from = to;
            return false;
        }
        self.at = self.from + (to - self.from) * GLIDE.eval((elapsed / duration) as f32);
        true
    }
}

fn target(s: &State) -> (f32, f32) {
    let count = if s.settings.lyrics && !crate::lyrics::showing(s) {
        3.
    } else {
        2.
    };
    (tab(s) as u8 as f32, count)
}

pub(super) struct Motion {
    position: Glide,
    count: Glide,
    width: Cell<f32>,
    shift: Live<[f32; 2]>,
    fraction: Live<f32>,
    ink: [Live<Color>; 3],
}

impl Motion {
    fn new(s: &State) -> Self {
        let (at, count) = target(s);
        Self {
            position: Glide::new(at),
            count: Glide::new(count),
            width: Cell::new(0.),
            shift: Live::new([0.; 2]),
            fraction: Live::new(1.),
            ink: std::array::from_fn(|_| Live::new(s.theme.dim)),
        }
    }

    fn paint(&self, theme: &Theme) {
        let at = self.position.at;
        let width = self.width.get();
        let segment = width / self.count.at.max(1.);
        let part = at - at.floor();
        let stretch = 4. * part * (1. - part) * 0.08 * segment;
        let pill = (segment - 8. + stretch).max(0.);
        let x = (at * segment - 0.5 * stretch).clamp(0., (width - pill - 8.).max(0.));
        self.shift.set([x, 0.]);
        self.fraction.set(pill / width.max(1.));
        for (i, ink) in self.ink.iter().enumerate() {
            ink.set(theme.text.mix(theme.dim, (at - i as f32).abs().min(1.)));
        }
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx, visible: bool) {
    let (at, count) = target(s);
    let snap = !visible || s.stage.moving() || s.wheel.reduced.get();
    let Some(motion) = s.queue.tabs.get_mut() else {
        return;
    };
    if motion.position.settled(at) && motion.count.settled(count) {
        return;
    }
    let now = tx.clock();
    let moving = motion.position.step(at, now, if snap { 0. } else { 0.24 });
    let changing = motion.count.step(count, now, if snap { 0. } else { 0.14 });
    if moving || changing {
        tx.wake_after(Duration::ZERO);
    }
    motion.paint(&s.theme);
}

pub(super) fn view(s: &State, width: f32, sheet: bool) -> El {
    let t = &s.theme;
    let (selected, count) = target(s);
    let span = width - 48. - if sheet { 44. } else { 0. };
    let segment = span / count;
    let motion = s.queue.tabs.get_or_init(|| Motion::new(s));
    let full = s.page.is_stage();
    let mut pill = el().key("queue-tab-pill").radius(16.).fill(if full {
        t.overlay(0.122, 0.071)
    } else {
        t.overlay(0.149, 0.102)
    });
    // The stage can show two panels of different widths during a handover.
    motion.width.set(span);
    motion.paint(t);
    pill = if s.stage.moving() {
        pill.absolute(4. + selected * segment, 4.)
            .size(segment - 8., 32.)
    } else {
        pill.absolute(4., 4.)
            .size(span, 32.)
            .origin(0., 0.5)
            .live_offset(&motion.shift)
            .live_w_frac(&motion.fraction)
    };
    if t.high_contrast {
        pill = pill.border(1., t.border);
    }
    let mut choices = row()
        .grow(1.)
        .h(40.)
        .px(4.)
        .gap(8.)
        .center_y()
        .radius(20.)
        .fill(t.hover)
        .child(pill);
    for (choice, key, label) in [
        (Tab::UpNext, "queue-tab-up-next", "Up next"),
        (Tab::Related, "queue-tab-related", /* tr */ "Related"),
        (Tab::Lyrics, "queue-tab-lyrics", "Lyrics"),
    ] {
        if choice == Tab::Lyrics && count == 2. {
            continue;
        }
        let label = s.tr(label);
        let active = tab(s) == choice;
        let mut item = motion::press(hit(t, key, &label), 0.96)
            .role("tab")
            .a11y_selected(active)
            .hover_group_pointer()
            .center()
            .radius(16.)
            .size(segment - 8., 32.)
            .child(
                title(t, &label, 14.)
                    .color(if active { t.text } else { t.dim })
                    .live_text_color(&motion.ink[choice as usize])
                    .group_color(t.text)
                    .help_when_truncated(&label),
            )
            .on_press(move |s: &mut State| super::select(s, choice));
        if active {
            item = item.hover(Color::TRANSPARENT).press(t.hover);
        }
        choices = choices.child(item);
    }
    let tabs = row()
        .w_full()
        .h(64.)
        .px(8.)
        .gap(8.)
        .center_y()
        .child(choices);
    if sheet {
        tabs.child(
            icon_button(t, "close-queue", &s.tr("Close Up next"), Icon::Close, false)
                .size(36., 36.)
                .on_press(State::toggle_queue),
        )
    } else {
        tabs
    }
}

#[cfg(test)]
#[test]
fn pill_answers_in_two_frames_and_reverses_without_a_jump() {
    let mut glide = Glide::new(0.);
    assert!(glide.step(1., 0., 0.24));
    assert!(glide.step(1., 0.008, 0.24));
    assert!(glide.at >= 0.1);
    let shown = glide.at;
    assert!(glide.step(0., 0.008, 0.24));
    assert_eq!(glide.at, shown);
    assert!(!glide.step(0., 0.25, 0.24));
    assert!(glide.settled(0.));
    assert!(!glide.step(2., 0.25, 0.));
    assert_eq!(glide.at, 2.);
}
