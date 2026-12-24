//! A short message in the bar, in the row of the words under the line: what was
//! done, and at most one thing to do about it. What failed, or needs an answer,
//! is no short message.

use std::rc::Rc;

use rune::{El, LiveRegion, Tx, WakeKey, el, row};

use super::bar::{Places, measured};
use crate::State;
use crate::ui::motion::{Swell, speed};
use crate::ui::parts::{self, Glyph, Inks, Say};
use crate::ui::size::Class;
use crate::ui::tokens::Type;

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-said"));
/// How long it stays, and how long with something to do.
const STAYS: [f64; 2] = [4., 9.];
/// The target of its button, which reaches from under the line to the bar's
/// foot, and the least it is wide.
const TARGET: (f32, f32) = (44., 28.);
/// From its text to the button's, which is `PAD` inside the target.
const GAP: f32 = 4.;
const PAD: f32 = 8.;
/// The check mark, and the room after it.
const MARK: (f32, f32) = (14., 7.);
const ACT: &str = "said-act";

type Act = Rc<dyn Fn(&mut State)>;

pub(crate) struct Message {
    text: String,
    /// Where there is little room.
    short: Option<String>,
    done: bool,
    act: Option<(String, Act)>,
    /// The edit of Up next it tells of, which its button undoes.
    edit: Option<u64>,
}

#[allow(dead_code, reason = "the messages move here with the notices")]
impl Message {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            short: None,
            done: false,
            act: None,
            edit: None,
        }
    }

    pub(crate) fn short(self, text: impl Into<String>) -> Self {
        Self {
            short: Some(text.into()),
            ..self
        }
    }

    /// With a check mark, where there is room for one.
    pub(crate) fn done(self) -> Self {
        Self { done: true, ..self }
    }

    pub(crate) fn act(self, name: impl Into<String>, act: impl Fn(&mut State) + 'static) -> Self {
        Self {
            act: Some((name.into(), Rc::new(act))),
            ..self
        }
    }

    /// It goes once this edit is not the one that can be undone (`outdated`).
    pub(crate) fn of_edit(self, number: u64) -> Self {
        Self {
            edit: Some(number),
            ..self
        }
    }
}

#[derive(Default)]
pub(super) struct Said {
    /// It is still drawn while it goes.
    message: Option<Message>,
    /// No other message has this number.
    id: u64,
    open: bool,
    news: bool,
    shown: Swell,
    until: Option<f64>,
    /// The pointer is over it, or the keyboard in it.
    held: [bool; 2],
}

impl Said {
    pub(super) fn moving(&self) -> bool {
        self.shown.moving()
    }

    pub(super) fn shown(&self) -> f32 {
        self.shown.value()
    }

    /// What it stands in for shows no ink, and takes no hand.
    pub(super) fn covers(&self, s: &State, words: El) -> El {
        if self.message.is_none() {
            return words;
        }
        let words = words.live_opacity(&s.controls.live(|m| under(m.said)));
        if self.open { words.inert() } else { words }
    }

    fn close(&mut self) {
        (self.open, self.until, self.held) = (false, None, [false; 2]);
    }
}

/// Says it in the bar, instead of what it says now.
#[allow(dead_code, reason = "the messages move here with the notices")]
pub(crate) fn tell(s: &mut State, message: Message) {
    let said = &mut s.controls.said;
    said.message = Some(message);
    said.id += 1;
    said.until = None;
    (said.open, said.news) = (true, true);
    (s.wake())();
}

/// The edit of Up next it tells of, while it can be pressed.
pub(crate) fn undoes(s: &State) -> Option<u64> {
    let said = &s.controls.said;
    let message = said.message.as_ref().filter(|_| said.open);
    message.and_then(|m| m.edit)
}

/// Only this edit of Up next can be undone now, or none. Whether it told of another.
pub(crate) fn outdated(s: &mut State, undo: Option<u64>) -> bool {
    let gone = undoes(s).is_some_and(|edit| Some(edit) != undo);
    if gone {
        s.controls.said.close();
        (s.wake())();
    }
    gone
}

/// Undoes the edit it tells of, if it shows one.
pub(crate) fn undo(s: &mut State, tx: &Tx) -> bool {
    let does = undoes(s).is_some();
    if does && !tx.key_repeat() {
        press(s);
    }
    does
}

fn press(s: &mut State) {
    let said = &mut s.controls.said;
    let act = said.message.as_ref().and_then(|m| m.act.clone());
    said.close();
    if let Some((_, act)) = act {
        act(s);
    }
}

/// It ends with the account that it is of, and is not seen going.
pub(crate) fn hush(s: &mut State) {
    let said = &mut s.controls.said;
    *said = Said {
        id: said.id,
        ..Said::default()
    };
}

/// The ink of what it stands in for, which is gone before it comes.
fn under(shown: f32) -> f32 {
    1. - (shown / 0.4).min(1.)
}

fn over(shown: f32) -> f32 {
    ((shown - 0.3) / 0.6).clamp(0., 1.)
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let now = tx.clock();
    let seen = super::visible(s);
    let said = &mut s.controls.said;
    let Some(message) = &said.message else {
        return false;
    };
    let act = message.act.as_ref().map(|(name, _)| name.as_str());
    let news = std::mem::take(&mut said.news);
    if news {
        let line = match act {
            Some(name) => format!("{}. {name}", message.text),
            None => message.text.clone(),
        };
        tx.announce(line, LiveRegion::Polite);
    }
    // The keyboard does not stay on a word nobody sees, nor on a button that is
    // gone. The next message has a button of its own.
    let gone = !said.open || act.is_none();
    if let Some(key) = tx.focused()
        && (news && (key.starts_with("word-") || key == ACT) || gone && key == ACT)
    {
        let to = if key == ACT && !gone { ACT } else { "play" };
        let ring = tx.focus_visible();
        tx.focus(to, ring);
    }
    let was = said.open;
    if said.open {
        if said.held != [false; 2] {
            said.until = None;
            tx.cancel_wake(WAKE);
        } else {
            let stays = STAYS[usize::from(message.act.is_some())];
            let until = *said.until.get_or_insert(now + stays);
            if now < until {
                tx.wake_at_key(WAKE, until);
            } else {
                said.close();
            }
        }
    }
    if !said.open {
        tx.cancel_wake(WAKE);
    }
    said.shown.step(said.open, speed::MARK, (&*tx).into(), seen);
    if !said.open && !said.shown.moving() {
        said.message = None;
        return true;
    }
    was != said.open
}

/// How long it is when all of it shows.
fn needs(message: &Message, text: &str, mark: bool) -> f32 {
    let act = message
        .act
        .as_ref()
        .map_or(0., |(name, _)| GAP + target(name));
    let mark = if mark { MARK.0 + MARK.1 } else { 0. };
    mark + measured(text, 13., 600.) + act
}

fn target(name: &str) -> f32 {
    (measured(name, 13., 600.) + 2. * PAD).max(TARGET.0)
}

fn act_on(s: &State, inks: Inks, name: &str, top: f32) -> El {
    let line = el()
        .absolute(0., 18.)
        .w_full()
        .h(1.)
        .fill(inks.ink)
        .a11y_hidden();
    let word = el()
        .child(parts::say(name, Type::Button, inks.ink))
        .child(line);
    let id = s.controls.said.id;
    let base = parts::target(&s.look, Say::new(ACT, name), true);
    parts::felt(base, 1.)
        .size(target(name), TARGET.1)
        .radius(6.)
        .items_start()
        .justify_center()
        .pt(top)
        .child(word)
        .on_press(move |s: &mut State| {
            // A press that was on its way when another message came is not
            // meant for that one.
            let said = &s.controls.said;
            if said.id == id && said.open {
                press(s);
            }
        })
}

/// What a pointer or the keyboard on it does: it stays, and then it has all of
/// its time again.
fn hold(s: &mut State, which: usize, on: bool, tx: &mut Tx) {
    s.controls.said.held[which] = on;
    tx.live_only();
    tx.request_poll();
}

/// The message, and whether the clocks step aside for it. `between` is the
/// room they leave, or all of the line where there are none.
pub(super) fn view(s: &State, inks: Inks, p: &Places, between: f32) -> Option<(El, bool)> {
    let said = &s.controls.said;
    let message = said.message.as_ref()?;
    let little = p.class < Class::Wide;
    // The place of the second line in a narrow bar, else of the words.
    let (x, y, all, top) = p.said();
    let short = message.short.as_deref().filter(|_| little);
    let text = short.unwrap_or(&message.text);
    let mark = message.done && !little;
    let needs = needs(message, text, mark);
    let aside = p.class == Class::Medium && needs > between;
    let room = if aside { all } else { between.min(all) };
    let wide = needs.min(room);
    let x = if p.class == Class::Narrow {
        x
    } else {
        x + ((all - wide) * 0.5).floor()
    };
    let ink = s.controls.live(|m| over(m.said));
    let line = parts::say(text, Type::Button, inks.ink)
        .shrink()
        .help_when_truncated(text);
    let check = mark.then(|| {
        let check = Glyph::Check.el(MARK.0, inks.ink);
        row().w(MARK.0 + MARK.1).pt(top + 2.).child(check)
    });
    let act = message.act.as_ref();
    // The button is another one with every message. A press that began on the
    // last one ends with it.
    let own = format!("said-{}", said.id);
    let act = act.map(|(name, _)| {
        let button = act_on(s, inks, name, top);
        row().key(own).pl(GAP).child(button)
    });
    let line = row()
        .key("said")
        .role("group")
        .label(text)
        .absolute(x, y)
        .size(wide, TARGET.1)
        .items_start()
        .children(check)
        .child(row().shrink().min_w(0.).pt(top).child(line))
        .children(act)
        .live_opacity(&ink)
        .on_hover_change(|s: &mut State, over, tx| hold(s, 0, over, tx))
        .on_focus_within_change(|s: &mut State, within, tx| hold(s, 1, within, tx));
    Some((if said.open { line } else { line.inert() }, aside))
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_message_waits_for_a_hand_and_its_button_is_easy_to_hit() {
    use rune::tooling::HeadlessScopeGuard;
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-home", true).unwrap();
    let mut rt = crate::shell::app(s).headless_runtime((860., 700.), rune::Env::new(true, 1.));
    rt.frame(0.);
    let undone = Rc::new(std::cell::Cell::new(0));
    for width in [480., 860., 1100.] {
        rt.set_viewport((width, 700.), 1.);
        rt.frame(0.);
        let count = undone.clone();
        let message = Message::new("California Lullabye added to a list")
            .short("Added to a list")
            .act("Undo", move |_| count.set(count.get() + 1));
        rt.update(|s, _| tell(s, message));
        rt.frame(0.);
        rt.frame(0.3);
        let [x, y, w, h] = rt.presented(ACT).unwrap().0;
        assert!(w >= 44. && h >= 28., "{w} by {h} at {width}");
        // Nine seconds begin again when the pointer leaves.
        rt.frame(5.);
        rt.pointer_move(x + w * 0.5, y + 2.);
        rt.frame(0.);
        rt.frame(20.);
        rt.pointer_move(4., 4.);
        rt.frame(0.);
        rt.frame(8.5);
        assert!(rt.find(ACT).is_some(), "left early at {width}");
        if width < 1000. {
            // Its upper edge lies over the line's target, and is its own.
            let was = undone.get();
            rt.pointer_move(x + w * 0.5, y + 2.);
            rt.pointer_down(x + w * 0.5, y + 2.);
            rt.pointer_up(x + w * 0.5, y + 2.);
            rt.frame(0.);
            assert_eq!(undone.get(), was + 1, "at {width}");
        } else {
            rt.frame(0.6);
        }
        for _ in 0..30 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("said").is_none(), "stayed at {width}");
    }
    assert_eq!(rt.wake_deadline(), None);
}
