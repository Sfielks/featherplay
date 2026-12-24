//! A short message in the bar, in the row of the words under the line: what was
//! done, and at most one thing to do about it. What failed, or needs an answer,
//! is no short message: that is a card over the bar (`State::notice`). So is one
//! that comes while there is no bar.

use std::rc::Rc;

use rune::{El, LiveRegion, Tx, WakeKey, el, row};

use super::bar::{Places, measured};
use crate::State;
use crate::ui::motion::{Swell, speed};
use crate::ui::parts::pop::Aimed;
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
/// What a message's button is called, and what it does.
pub(crate) type Does = (String, Act);

#[derive(Clone)]
pub(crate) struct Message {
    text: String,
    /// Where there is little room.
    short: Option<String>,
    done: bool,
    act: Option<Does>,
    /// The edit of Up next it tells of, which its button undoes.
    edit: Option<u64>,
}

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

    /// What it says in a bar of this size, and whether with a check mark.
    fn says(&self, class: Class) -> (&str, bool) {
        let little = class < Class::Wide;
        let short = self.short.as_deref().filter(|_| little);
        (short.unwrap_or(&self.text), self.done && !little)
    }
}

impl<T: Into<String>> From<T> for Message {
    fn from(text: T) -> Self {
        Self::new(text)
    }
}

pub(super) struct Said {
    /// It is still drawn while it goes.
    message: Option<Message>,
    /// The one it takes the place of, and how far it has.
    before: Option<Message>,
    /// One whose Undo can still be had. It comes back after what shows now.
    kept: Option<Message>,
    turn: Swell,
    /// No other message or notice has this number.
    id: u64,
    open: bool,
    news: bool,
    shown: Swell,
    until: Option<f64>,
    /// The pointer is over it, or the keyboard in it.
    held: [bool; 2],
}

impl Default for Said {
    fn default() -> Self {
        Self {
            message: None,
            before: None,
            kept: None,
            turn: Swell::there(),
            id: 0,
            open: false,
            news: false,
            shown: Swell::default(),
            until: None,
            held: [false; 2],
        }
    }
}

impl Said {
    pub(super) fn moving(&self) -> bool {
        self.shown.moving() || self.turn.moving()
    }

    pub(super) fn shown(&self) -> [f32; 2] {
        [self.shown.value(), self.turn.value()]
    }

    /// Another one comes, once what can be read by now has gone.
    fn follow(&mut self, message: Message) {
        let [shown, turn] = self.shown();
        let last = self.message.replace(message);
        if over(shown) == 0. {
            (self.before, self.turn) = (None, Swell::there());
        } else if self.before.is_none() || over(turn) > 0. {
            self.before = last;
            self.turn = Swell::from(LEFT * (1. - over(turn)));
        }
    }

    /// What it stands in for shows no ink, and takes no hand.
    pub(super) fn covers(&self, s: &State, words: El) -> El {
        if self.message.is_none() {
            return words;
        }
        let words = words.live_opacity(&s.controls.live(|m| under(m.said[0])));
        if self.open { words.inert() } else { words }
    }

    fn close(&mut self) {
        (self.open, self.until, self.held) = (false, None, [false; 2]);
    }
}

impl State {
    /// Says what was done: in the bar, instead of what it says now, or else on a card.
    /// `notices` is its number then, for `withdraw` and `tells`.
    pub(crate) fn tell(&mut self, message: impl Into<Message>) {
        self.say(message.into(), false);
    }

    /// The same for what changed nothing. If an edit of Up next can be undone, it still
    /// can, and the message that offers it comes back after this one.
    pub(crate) fn mention(&mut self, message: impl Into<Message>) {
        self.say(message.into(), true);
    }

    fn say(&mut self, message: Message, keeps: bool) {
        // Ctrl+Z looks for an edit's message in the bar.
        let bar = !crate::account::pending(self) && crate::lyrics::controls_visible(self);
        if message.edit.is_none() && !bar {
            self.notice(message.text);
            self.toast_does = message.act;
            return;
        }
        // A card with something to do stays for it.
        if self.toast_action.is_none() && self.toast_does.is_none() {
            self.dismiss_notice();
        }
        self.notices += 1;
        let said = &mut self.controls.said;
        if !keeps {
            said.kept = None;
        } else if let Some(offer) = said.message.as_ref()
            && said.open
            && offer.edit.is_some()
        {
            said.kept = Some(offer.clone());
        }
        said.follow(message);
        said.id = self.notices;
        said.until = None;
        (said.open, said.news) = (true, true);
        (self.wake())();
    }

    /// Something was copied, or it was not.
    pub(crate) fn copied(&mut self, ok: bool, done: &'static str, failed: &'static str) {
        if ok {
            self.tell(Message::new(self.tr(done)).done());
        } else {
            self.notice(self.tr(failed));
        }
    }

    /// Whether this message can still be read.
    pub(crate) fn tells(&self, id: u64) -> bool {
        let said = &self.controls.said;
        said.open && said.id == id || self.toast.as_ref().is_some_and(|(_, shown)| *shown == id)
    }

    /// What it says now, in the bar or on a card.
    #[cfg(all(test, feature = "probe"))]
    pub(crate) fn said(&self) -> Option<&str> {
        let said = &self.controls.said;
        let bar = said.message.as_ref().filter(|_| said.open);
        let card = self.toast.as_ref().map(|(text, _)| text.as_str());
        bar.map(|m| m.text.as_str()).or(card)
    }

    /// What it told of has changed.
    pub(crate) fn withdraw(&mut self, id: u64) {
        if !self.tells(id) {
            return;
        }
        if self.controls.said.id == id {
            self.controls.said.close();
            (self.wake())();
        } else {
            self.dismiss_notice();
        }
    }
}

/// A card has newer news than a message without a button.
pub(crate) fn give_way(s: &mut State) {
    let said = &mut s.controls.said;
    if said.message.as_ref().is_some_and(|m| m.act.is_none()) {
        said.close();
    }
}

/// The button of a message that is on a card.
pub(crate) fn on_card(s: &State) -> Option<El> {
    let (name, _) = s.toast_does.as_ref()?;
    let id = s.toast.as_ref()?.1;
    let button = crate::ui::button(&s.theme, "notice-act", name, true);
    Some(button.on_aimed_press(
        move |_| id,
        move |s: &mut State, _| {
            if s.tells(id)
                && let Some((_, act)) = s.toast_does.take()
            {
                s.dismiss_notice();
                act(s);
            }
        },
    ))
}

/// The edit of Up next it tells of, while that can be undone from here.
pub(crate) fn undoes(s: &State) -> Option<u64> {
    let said = &s.controls.said;
    let shown = said.message.as_ref().filter(|_| said.open);
    said.kept.as_ref().or(shown).and_then(|m| m.edit)
}

/// Only this edit of Up next can be undone now, or none. Whether it told of another.
pub(crate) fn outdated(s: &mut State, undo: Option<u64>) -> bool {
    let gone = undoes(s).is_some_and(|edit| Some(edit) != undo);
    if gone && s.controls.said.kept.take().is_none() {
        s.controls.said.close();
        (s.wake())();
    }
    gone
}

/// Undoes the edit it tells of, if it shows one.
pub(crate) fn undo(s: &mut State, tx: &Tx) -> bool {
    let does = undoes(s).is_some();
    if does && !tx.key_repeat() {
        match s.controls.said.kept.take() {
            Some(Message { act: Some(act), .. }) => act.1(s),
            _ => press(s),
        }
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

/// Where what was there has left, and the next comes.
const LEFT: f32 = 0.3;

/// The ink of what it stands in for.
fn under(shown: f32) -> f32 {
    1. - (shown / LEFT).min(1.)
}

fn over(shown: f32) -> f32 {
    ((shown - LEFT) / 0.6).clamp(0., 1.)
}

/// The ink of the clocks, which stepped aside for the last message or do for this one.
pub(super) fn clocks(s: &State, aside: [bool; 2]) -> rune::Live<f32> {
    s.controls.live(move |m| {
        let [shown, turn] = m.said;
        let gone = match aside {
            [false, false] => 0.,
            [true, true] => 1.,
            [true, false] => 1. - over(turn),
            [false, true] => 1. - under(turn),
        };
        1. - gone * (1. - under(shown))
    })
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
    said.turn.step(true, speed::MARK, (&*tx).into(), seen);
    if !said.open && !said.shown.moving() {
        // The one that comes back was read out before.
        (said.message, said.before, said.turn) = (said.kept.take(), None, Swell::there());
        if said.message.is_some() {
            s.notices += 1;
            (said.id, said.open) = (s.notices, true);
            tx.wake_after(std::time::Duration::ZERO);
        }
        return true;
    }
    let turned = !said.turn.moving() && said.before.take().is_some();
    turned || was != said.open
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

/// Its button, or only the look of the last one's.
fn act_on(s: &State, inks: Inks, name: &str, top: f32, last: bool) -> El {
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
    let base = match last {
        true => row(),
        false => parts::felt(parts::target(&s.look, Say::new(ACT, name), true), 1.),
    };
    let act = base
        .size(target(name), TARGET.1)
        .radius(6.)
        .items_start()
        .justify_center()
        .pt(top)
        .child(word);
    if last {
        return act;
    }
    act.on_aimed_press(
        move |_| id,
        move |s: &mut State, _| {
            let said = &s.controls.said;
            if said.id == id && said.open {
                press(s);
            }
        },
    )
}

/// What a pointer or the keyboard on it does: it stays, and then it has all of
/// its time again.
fn hold(s: &mut State, which: usize, on: bool, tx: &mut Tx) {
    s.controls.said.held[which] = on;
    tx.live_only();
    tx.request_poll();
}

/// What it may take, and whether the clocks step aside for it. `between` is the
/// room they leave, or all of the line where there are none.
fn room(p: &Places, needs: f32, between: f32) -> (f32, bool) {
    let (.., all, _) = p.said();
    let aside = p.class == Class::Medium && needs > between;
    (if aside { all } else { between.min(all) }, aside)
}

/// The message, after the last one while that goes, and which of them the clocks step
/// aside for (`clocks`).
pub(super) fn view(s: &State, inks: Inks, p: &Places, between: f32) -> (Vec<El>, [bool; 2]) {
    let said = &s.controls.said;
    let Some(message) = &said.message else {
        return Default::default();
    };
    let (line, aside) = draw(s, inks, p, between, message, false);
    match &said.before {
        None => (vec![line], [aside; 2]),
        Some(last) => {
            let (last, was) = draw(s, inks, p, between, last, true);
            (vec![last, line], [was, aside])
        }
    }
}

fn draw(
    s: &State,
    inks: Inks,
    p: &Places,
    between: f32,
    message: &Message,
    last: bool,
) -> (El, bool) {
    let said = &s.controls.said;
    // The place of the second line in a narrow bar, else of the words.
    let (x, y, all, top) = p.said();
    let (text, mark) = message.says(p.class);
    let needs = needs(message, text, mark);
    let (room, aside) = room(p, needs, between);
    let wide = needs.min(room);
    let x = if p.class == Class::Narrow {
        x
    } else {
        x + ((all - wide) * 0.5).floor()
    };
    let ink = s.controls.live(move |m| {
        let [shown, turn] = m.said;
        over(shown) * if last { under(turn) } else { over(turn) }
    });
    let line = parts::say(text, Type::Button, inks.ink)
        .shrink()
        .help_when_truncated(text);
    let check = mark.then(|| {
        let check = Glyph::Check.el(MARK.0, inks.ink);
        row().w(MARK.0 + MARK.1).pt(top + 2.).child(check)
    });
    let act = message.act.as_ref();
    let act = act.map(|(name, _)| row().pl(GAP).child(act_on(s, inks, name, top, last)));
    let line = row()
        .absolute(x, y)
        .size(wide, TARGET.1)
        .items_start()
        .children(check)
        .child(row().shrink().min_w(0.).pt(top).child(line))
        .children(act)
        .live_opacity(&ink);
    if last {
        let line = line.key("said-last").a11y_hidden().inert();
        return (line, aside);
    }
    let line = line
        .key("said")
        .role("group")
        .label(text)
        .on_hover_change(|s: &mut State, over, tx| hold(s, 0, over, tx))
        .on_focus_within_change(|s: &mut State, within, tx| hold(s, 1, within, tx));
    (if said.open { line } else { line.inert() }, aside)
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
        rt.update(|s, _| s.tell(message));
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

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_press_is_for_its_own_message() {
    use rune::tooling::HeadlessScopeGuard;
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-home", true).unwrap();
    let mut rt = crate::shell::app(s).headless_runtime((480., 700.), rune::Env::new(true, 1.));
    rt.frame(0.);
    let done = Rc::new(std::cell::RefCell::new(String::new()));
    let tell = |s: &mut State, text: &str, key: &str| {
        let (name, done) = (text[..1].to_owned(), done.clone());
        let act = move |_: &mut State| done.borrow_mut().push_str(&name);
        if key == ACT {
            s.tell(Message::new(text).act("Undo", act));
        } else {
            // As while there is no bar.
            s.notice(text);
            s.toast_does = Some(("Undo".into(), Rc::new(act)));
        }
    };
    for (first, second, key) in [
        ("A is saved", "C is saved", ACT),
        ("B is saved", "D is saved", "notice-act"),
    ] {
        rt.update(|s, _| tell(s, first, key));
        for _ in 0..30 {
            rt.frame(1. / 60.);
        }
        assert_eq!(rt.state.said(), Some(first));
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(0.);
        rt.update(|s, _| tell(s, second, key));
        rt.frame(0.);
        if key == ACT {
            // One goes, and then the other comes.
            let ink = |key| rt.presented(key).unwrap().1;
            assert!(ink("said-last") > 0. && ink("said") == 0.);
        }
        for _ in 0..30 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("said-last").is_none());
        rt.pointer_up(x, y);
        rt.frame(0.);
        assert_eq!(done.borrow().as_str(), "", "it was pressed for {first}");
        rt.click(key);
        assert_eq!(done.take(), second[..1], "{key}");
        rt.frame(0.);
        assert_eq!(rt.state.said(), None);
    }
}
