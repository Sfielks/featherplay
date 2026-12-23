//! What the volume's button and its capsule do under a hand: when the capsule
//! opens and closes, a drag that begins on the button, the keys, and what a
//! reader is told. How it looks is in `volume`.

use std::cell::Cell;

use rune::{Cursor, Drag, El, Key, KeyEvent, Mods, Phase, Tx, WakeKey};

use super::super::sliders;
use crate::State;
use crate::ui::motion::{Tick, speed};
use crate::ui::parts::opening::Opening;
use crate::ui::parts::slide::Slid;

/// A pointer that rests on the button opens it, one that passes does not.
const OPENS: f64 = 0.25;
/// A finger that is held there opens it and mutes nothing.
const HOLDS: f64 = 0.32;
/// It stays this long after the pointer has left,
const LEAVES: f64 = 0.4;
/// and this long after the last change by the wheel, a key or Mute.
pub(crate) const RESTS: f64 = 1.5;
/// So far a press on the button may move and still mutes.
const SLACK: f32 = 5.;
/// The points a drag from the button takes for one percent, and with Shift.
const PERCENT: [f32; 2] = [1.25, 5.];
const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-volu"));

pub(super) const BUTTON: &str = "mute";
pub(super) const SLIDER: &str = "volume";

#[derive(Default)]
pub(crate) struct Popup {
    open: bool,
    /// The pointer is on the button, and on the slider.
    over: [bool; 2],
    /// The keyboard is there.
    within: [bool; 2],
    /// A finger opened it. It stays until a tap lands elsewhere.
    tapped: bool,
    /// The button is held down.
    held: Option<Held>,
    /// The frame it was let go in. Rune tells that press twice.
    let_up: Option<u64>,
    /// When a resting pointer or finger opens it.
    due: Option<f64>,
    /// It stays at least until then.
    until: f64,
    wake: Option<f64>,
    /// The level has changed and nothing has shown it yet.
    changed: bool,
    /// Escape gives the button the focus back, which opens nothing.
    returns: bool,
    opening: Opening,
    /// The percent that the last view showed.
    told: u8,
    /// Where the capsule is in the window. A narrow bar has none.
    place: Cell<Option<[f32; 4]>>,
}

/// The button under a hand. It is a knob too: up and to the right is louder.
struct Held {
    finger: bool,
    /// Whether it goes up and down, once it has moved at all.
    along: Option<bool>,
    /// The level it was taken at.
    from: f32,
    /// It opened the capsule by resting, so that letting go does nothing more.
    rested: bool,
}

impl Popup {
    /// Whether any of it is there.
    pub(super) fn shown(&self) -> bool {
        self.open || self.opening.moving()
    }

    pub(crate) fn open(&self) -> bool {
        self.open
    }

    pub(crate) fn opening(&self) -> Opening {
        self.opening
    }

    /// Where the capsule is in the window: left, top, width and height.
    pub(super) fn stands(&self, place: Option<[f32; 4]>) {
        self.place.set(place);
    }

    /// The next poll shows the level for a while.
    pub(crate) fn changed(&mut self) {
        self.changed = true;
    }

    /// Takes the button out of the hand. True if that was a drag.
    pub(crate) fn let_go(&mut self) -> bool {
        self.held.take().is_some_and(|held| held.along.is_some())
    }

    fn stay(&mut self, until: f64) {
        self.until = self.until.max(until);
    }

    fn close(&mut self) {
        self.open = false;
        self.tapped = false;
        self.due = None;
        self.until = 0.;
    }
}

/// Whether the bar has the volume, and nothing else the hand or the window.
fn free(s: &State) -> bool {
    super::super::visible(s)
        && s.controls.volume_popup.place.get().is_some()
        && s.controls.panel.is_none()
        && s.controls.scrub.is_none()
        && !s.confirm_close
        && !crate::menus::visible(s)
}

fn hover(s: &mut State, part: usize, inside: bool, tx: &mut Tx) {
    let now = tx.clock();
    let popup = &mut s.controls.volume_popup;
    popup.over[part] = inside;
    if inside && !popup.open {
        popup.due = Some(now + OPENS);
    } else if popup.over == [false; 2] {
        popup.due = None;
        popup.stay(now + LEAVES);
    }
    tx.request_poll();
}

fn focus(s: &mut State, part: usize, on: bool, tx: &mut Tx) {
    // A press focuses too, and keeps nothing open.
    let ring = on && tx.focus_visible();
    let now = tx.clock();
    let can = free(s);
    let popup = &mut s.controls.volume_popup;
    let returns = on && std::mem::take(&mut popup.returns);
    if popup.within[part] && !ring {
        popup.until = now;
    }
    popup.within[part] = ring;
    popup.open |= ring && can && !returns;
    tx.request_poll();
}

/// Escape. What a drag was doing has been given up before. A capsule that is
/// only about to leave does not take the key from the page.
pub(crate) fn escape(s: &mut State, tx: &mut Tx) -> bool {
    let popup = &mut s.controls.volume_popup;
    let here = popup.tapped || popup.over != [false; 2] || popup.within != [false; 2];
    if !popup.open || !here {
        return false;
    }
    if popup.within[1] {
        popup.returns = true;
        tx.focus(BUTTON, true);
    }
    popup.close();
    true
}

/// A tap beside what a finger opened closes it.
pub(crate) fn pressed(s: &mut State, [x, y]: [f32; 2]) {
    let popup = &mut s.controls.volume_popup;
    let on = popup.place.get().is_some_and(|[left, top, w, h]| {
        (left..left + w).contains(&x) && (top..top + h).contains(&y)
    });
    if popup.tapped && !on {
        popup.close();
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let now = tx.clock();
    let free = free(s);
    let dragged = s.controls.volume.held();
    let pressed = s.rise.button.get();
    let reduced = s.wheel.reduced.get();
    let (level, off) = sliders::shows(s);
    let in_hand = s.controls.volume_drag.is_some();
    let popup = &mut s.controls.volume_popup;
    let was = (popup.open, popup.shown(), popup.told);
    popup.told = (level * 100.).round() as u8;
    let changed = std::mem::take(&mut popup.changed);
    if !free {
        popup.close();
    } else {
        if changed {
            popup.open = true;
            popup.stay(now + RESTS);
        }
        if popup.due.is_some_and(|at| now >= at) {
            popup.due = None;
            match &mut popup.held {
                Some(held) => {
                    held.rested = true;
                    popup.tapped = true;
                    popup.open = true;
                }
                None => popup.open |= !pressed,
            }
        }
        if dragged {
            popup.stay(now + LEAVES);
        }
    }
    let stays = popup.tapped
        || dragged
        || popup.held.is_some()
        || popup.over != [false; 2]
        || popup.within != [false; 2];
    if !stays && now >= popup.until {
        popup.open = false;
    }
    let leaves = (popup.open && !stays).then_some(popup.until);
    let wake = popup.due.or(leaves);
    if popup.wake != wake {
        popup.wake = wake;
        match wake {
            Some(at) => tx.wake_at_key(WAKE, at),
            None => tx.cancel_wake(WAKE),
        }
    }
    let tick: Tick = (&*tx).into();
    popup.opening.step(popup.open, tick, reduced);
    let dirty = (popup.open, popup.shown(), popup.told) != was;
    // The knob goes to a new level, and it is there already when it comes into
    // view or into a hand.
    let from = s.controls.level.value();
    let travels = was.1 && !in_hand && !reduced;
    if travels {
        s.controls.level.go(level, speed::TOUCH, now);
    } else {
        s.controls.level.jump(level);
    }
    s.controls.level.step(now);
    let at = s.controls.level.value();
    let popup = &s.controls.volume_popup;
    // Only ink moves here, so it does with reduced motion too.
    s.controls.off.step(off, speed::MARK, tick, popup.shown());
    let [risen, _] = popup.opening.at();
    let shown = popup.shown() && !reduced;
    s.controls.taken.step(in_hand, speed::TOUCH, tick, shown);
    let taken = if reduced {
        0.
    } else {
        s.controls.taken.value()
    };
    let posed = s.controls.volume.pose(risen, s.controls.off.value(), taken);
    if posed || at != from {
        s.controls.volume.set(at, &[]);
    }
    dirty
}

/// A mouse and a key mute. So does a finger, which cannot rest on the button:
/// what it opens stays.
fn press(s: &mut State, finger: bool) {
    if finger && free(s) {
        s.controls.volume_popup.open = true;
        s.controls.volume_popup.tapped = true;
    }
    sliders::mute(s);
}

/// The button in the hand. A press that has moved goes on along the way it
/// began, and mutes nothing.
fn drag(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    let now = tx.clock();
    let from = sliders::kept(s);
    let popup = &mut s.controls.volume_popup;
    match drag.phase {
        Phase::Down => {
            popup.due = drag.touch.then_some(now + HOLDS);
            popup.held = Some(Held {
                finger: drag.touch,
                along: None,
                from,
                rested: false,
            });
        }
        Phase::Move => {
            let Some(held) = &mut popup.held else {
                return;
            };
            let first = held.along.is_none();
            if first && drag.dx.abs().max(drag.dy.abs()) < SLACK {
                return;
            }
            let upright = *held.along.get_or_insert(drag.dy.abs() > drag.dx.abs());
            let from = held.from;
            if first {
                popup.due = None;
                popup.tapped |= held.finger;
                sliders::slid(s, Slid::Grab, tx);
            }
            let far = if upright { -drag.dy } else { drag.dx };
            // It begins where the slack ends, without a jump.
            let far = far - far.signum() * (SLACK - 1.);
            let points = (far / PERCENT[usize::from(tx.mods().shift)]).round();
            let to = (from + points / 100.).clamp(0., 1.);
            sliders::slid(s, Slid::To(to), tx);
        }
        Phase::Up => {
            popup.due = None;
            popup.stay(now + LEAVES);
            popup.let_up = Some(tx.frame_id());
            let Some(held) = popup.held.take() else {
                return;
            };
            if held.along.is_some() {
                let end = if drag.cancelled() {
                    Slid::Cancel
                } else {
                    Slid::Release(sliders::level(s))
                };
                sliders::slid(s, end, tx);
            } else if !held.rested && !drag.cancelled() {
                press(s, held.finger);
            }
        }
    }
    tx.request_poll();
}

pub(crate) fn button(s: &State, base: El) -> El {
    let base = if s.controls.volume_drag.is_some() {
        base.cursor(Cursor::Hidden)
    } else {
        base
    };
    // The capsule says more than a tip would.
    base.expanded(s.controls.volume_popup.open)
        .help("")
        .on_hover_change(|s: &mut State, inside, tx| hover(s, 0, inside, tx))
        .on_focus_change(|s: &mut State, on, tx| focus(s, 0, on, tx))
        .touch_drags_at_once()
        .on_drag(drag)
        // The keyboard and a reader. A pointer's press is a drag that has not
        // moved.
        .on_press(|s: &mut State, tx: &mut Tx| {
            if s.controls.volume_popup.let_up != Some(tx.frame_id()) {
                press(s, false);
            }
        })
        .on_key(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
            if event.key == Key::Tab && event.mods.is_empty() && free(s) {
                s.controls.volume_popup.open = true;
                s.controls.volume_popup.stay(tx.clock() + LEAVES);
                tx.focus_when_shown(SLIDER, true);
                return true;
            }
            key(s, event, tx)
        })
}

/// The other output that plays, by its name.
pub(super) fn elsewhere(s: &State) -> Option<&str> {
    use featherplay_controller::controller::SpeakerOutput::{Connecting, Playing};
    match &s.controls.speakers.as_ref()?.output {
        Playing { name, .. } | Connecting { name, .. } => Some(name),
        _ => None,
    }
}

/// How the slider is called: by the output, if that is not this PC.
pub(crate) fn name(s: &State) -> String {
    let volume = s.tr("Volume");
    match elsewhere(s) {
        Some(name) => format!("{volume}, {name}"),
        None => volume,
    }
}

/// The level in a few words, for the number over the bar and for a reader.
pub(crate) fn said(s: &State) -> String {
    if sliders::muted(s) {
        s.tr("Volume muted")
    } else {
        let volume = s.tr("Volume");
        let what = elsewhere(s).unwrap_or(&volume);
        format!("{what} {}", sliders::percent(sliders::level(s)))
    }
}

/// The keys of the button and of every volume slider. An arrow takes the
/// listener's own step and with Shift the smallest, and a page is ten percent.
pub(crate) fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let plain = event.mods.is_empty();
    let points = match (&event.key, event.mods) {
        (Key::Up | Key::Right, Mods::SHIFT) => 1,
        (Key::Down | Key::Left, Mods::SHIFT) => -1,
        (Key::PageUp, _) if plain => 10,
        (Key::PageDown, _) if plain => -10,
        (Key::Up | Key::Right | Key::Down | Key::Left | Key::Home | Key::End, _) if plain => 0,
        _ => return false,
    };
    // What the hand holds is not changed under it.
    if s.controls.volume_drag.is_none() {
        match event.key {
            _ if points != 0 => sliders::by(s, points),
            Key::Up | Key::Right => sliders::step(s, 1),
            Key::Down | Key::Left => sliders::step(s, -1),
            _ => sliders::slid(s, Slid::End(event.key == Key::End), tx),
        }
    }
    tx.request_poll();
    true
}

/// The slider's own box: the capsule stays while the pointer or the keyboard is in it.
pub(super) fn keeps_open(base: El) -> El {
    base.on_hover_change(|s: &mut State, inside, tx| hover(s, 1, inside, tx))
        .on_focus_within_change(|s: &mut State, within, tx| focus(s, 1, within, tx))
        .on_unmount(|s: &mut State, tx| {
            let popup = &mut s.controls.volume_popup;
            popup.over[1] = false;
            popup.within[1] = false;
            tx.live_only();
        })
}
