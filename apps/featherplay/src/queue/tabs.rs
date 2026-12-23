//! The pill and label colours follow one position in tabs. Only their paint
//! properties change on a glide, leaving the virtual lists alone.
use std::cell::Cell;
use std::time::Duration;

use rune::{Color, Easing, El, Live, Tx, el, row};

use super::{Tab, tab};
use crate::State;
use crate::ui::look::Look;
use crate::ui::tokens::Type;
use crate::ui::{hit, motion};

const HIGH: f32 = 36.;
const INSET: f32 = 3.;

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

    fn paint(&self, look: &Look) {
        let at = self.position.at;
        let width = self.width.get();
        let segment = width / self.count.at.max(1.);
        let part = at - at.floor();
        let stretch = 4. * part * (1. - part) * 0.08 * segment;
        let pill = (segment - 2. * INSET + stretch).max(0.);
        let x = (at * segment - 0.5 * stretch).clamp(0., (width - pill - 2. * INSET).max(0.));
        self.shift.set([x, 0.]);
        self.fraction.set(pill / width.max(1.));
        for (i, ink) in self.ink.iter().enumerate() {
            ink.set(
                look.light
                    .ink
                    .mix(look.light.ink2, (at - i as f32).abs().min(1.)),
            );
        }
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx, visible: bool) {
    let (at, count) = target(s);
    let snap = !visible || s.scene.moving() || s.wheel.reduced.get();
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
    motion.paint(&s.look);
}

pub(super) fn view(s: &State, span: f32) -> El {
    let t = &s.theme;
    let look = &s.look;
    let (selected, count) = target(s);
    let segment = span / count;
    let motion = s.queue.tabs.get_or_init(|| Motion::new(s));
    let high = HIGH - 2. * INSET;
    let mut pill = el()
        .key("queue-tab-pill")
        .radius(high * 0.5)
        .fill(look.tone_hover);
    motion.width.set(span);
    motion.paint(look);
    pill = if s.scene.moving() {
        pill.absolute(INSET + selected * segment, INSET)
            .size(segment - 2. * INSET, high)
    } else {
        pill.absolute(INSET, INSET)
            .size(span, high)
            .origin(0., 0.5)
            .live_offset(&motion.shift)
            .live_w_frac(&motion.fraction)
    };
    if let Some(edge) = look.edge {
        pill = pill.border(1., edge);
    }
    let mut choices = row()
        .key("queue-tabs")
        .role("tablist")
        .label(s.tr("Up next"))
        .size(span, HIGH)
        .px(INSET)
        .gap(2. * INSET)
        .center_y()
        .radius(HIGH * 0.5)
        .fill(look.hover)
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
            .radius(high * 0.5)
            .size(segment - 2. * INSET, high)
            .child(
                crate::ui::parts::say(
                    &label,
                    Type::Button,
                    if active {
                        look.light.ink
                    } else {
                        look.light.ink2
                    },
                )
                .live_text_color(&motion.ink[choice as usize])
                .group_color(look.light.ink)
                .help_when_truncated(&label),
            )
            .on_press(move |s: &mut State| super::select(s, choice));
        if active {
            item = item.hover(Color::TRANSPARENT).press(t.hover);
        }
        choices = choices.child(item);
    }
    choices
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
