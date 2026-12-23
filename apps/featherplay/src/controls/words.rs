//! What the bar has to say, always in one place under the seek line. Each word
//! opens the control it speaks of. What finds no room there is told by More.

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Action, SleepKind, SpeakerOutput, UiEvent};
use featherplay_core::model::{LikeStatus, RepeatMode, TrackId};
use featherplay_core::tr;
use rune::{El, LiveRegion, Tx, el, row};

use super::bar::{Places, lid, measured};
use super::panels::{self, Panel};
use super::{said, sliders};
use crate::ui::parts::{self, Can, Inks, Say, button};
use crate::ui::size::Class;
use crate::ui::tokens::Type;
use crate::{Page, State, rooms};

/// Why the bar's controls cannot be used now.
pub(super) struct Whys {
    song: Option<String>,
    skip: Option<String>,
    order: Option<String>,
}

impl Whys {
    pub(super) fn new(s: &State) -> Self {
        let song = s.current().is_none().then(|| s.tr("Nothing playing"));
        let host = || rooms::host_name(s);
        let skip = rooms::controls_hidden(s).then(|| tr!("{} chooses the songs", host()));
        // A guest never sets these, whoever may skip.
        let order = rooms::following(s).then(|| tr!("Only {} can change this", host()));
        Self {
            skip: song.clone().or(skip),
            order: song.clone().or(order),
            song,
        }
    }

    /// For what needs a song and nothing else.
    pub(super) fn song(&self) -> Can<'_> {
        can(&self.song)
    }

    /// For what goes to another song or another place in this one.
    pub(super) fn skip(&self) -> Can<'_> {
        can(&self.skip)
    }

    pub(super) fn order(&self) -> Can<'_> {
        can(&self.order)
    }
}

fn can(why: &Option<String>) -> Can<'_> {
    why.as_deref().map_or(Can::Yes, Can::No)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Opens {
    Nothing,
    Panel(Panel),
    Room,
}

struct Word {
    key: &'static str,
    opens: Opens,
    text: String,
    /// In a narrow bar it takes the artist's place.
    loud: bool,
}

/// The song itself does not play.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trouble {
    Failed,
    Refused,
}

/// Follows what the controller says about the song, before the state takes it.
pub(super) fn event(s: &mut State, event: &UiEvent) {
    match event {
        UiEvent::Stopped { .. } | UiEvent::HelpersFailed(_) => {
            s.controls.failed = s.current().map(|t| t.id.clone());
        }
        UiEvent::Player(p) => {
            let id = p.current.as_ref().map(|t| &t.id);
            if p.playing || p.loading || id != s.controls.failed.as_ref() {
                s.controls.failed = None;
            }
        }
        UiEvent::Speakers(_) | UiEvent::Sleep(_) | UiEvent::Together(_) | UiEvent::Refused(_) => {}
        _ => return,
    }
    s.controls.news = true;
}

fn trouble(s: &State) -> Option<Trouble> {
    let p = s.player.as_deref()?;
    let id = &p.current.as_ref()?.id;
    if p.playing || p.loading {
        None
    } else if s.controls.failed.as_ref() == Some(id) {
        Some(Trouble::Failed)
    } else {
        s.refused.contains(id).then_some(Trouble::Refused)
    }
}

/// The most important first.
fn words(s: &State, class: Class) -> Vec<Word> {
    let mut out = Vec::new();
    let Some(p) = s.player.as_deref().filter(|p| p.current.is_some()) else {
        return out;
    };
    let mut add = |key, opens, text, loud| {
        out.push(Word {
            key,
            opens,
            text,
            loud,
        });
    };
    if p.loading {
        let text = if s.position_ms == 0 {
            "Loading…"
        } else {
            /* tr */
            "Buffering…"
        };
        add("word-loading", Opens::Nothing, s.tr(text), true);
        return out;
    }
    let narrow = class == Class::Narrow;
    let output = Opens::Panel(Panel::PlayOn);
    match s.controls.speakers.as_ref().map(|v| &v.output) {
        Some(SpeakerOutput::Connecting { name, .. }) => {
            add("word-out", output, tr!("Connecting to {}…", name), true);
        }
        Some(SpeakerOutput::Playing { name, .. }) => {
            add("word-out", output, tr!("On {}", name), true);
        }
        Some(SpeakerOutput::Lost { name, .. }) if !s.controls.speaker_ui.seen_lost() => {
            add("word-out", output, tr!("Lost {}", name), true);
        }
        _ => {}
    }
    if matches!(&*s.source(), Source::Unreachable) {
        add("word-offline", Opens::Nothing, s.tr("Offline"), true);
    }
    let more = Opens::Panel(Panel::More);
    if narrow && p.volume <= 0. {
        add("word-muted", more, s.tr("Muted"), true);
    }
    if s.rooms.view.is_some() {
        add("word-room", Opens::Room, rooms::label(s), false);
    }
    if let Some(timer) = s.controls.sleep {
        let text = if timer.fading {
            s.tr("Fading out")
        } else {
            match timer.kind {
                SleepKind::Time => tr!("Stops in {} min", timer.minutes),
                SleepKind::SongEnd => s.tr("Stops after this song"),
                SleepKind::ListEnd => s.tr("Stops after this list"),
            }
        };
        add("word-sleep", Opens::Panel(Panel::Sleep), text, false);
    }
    if s.settings.playback_speed != 100 && rooms::speed_off(s).is_none() {
        let text = panels::speed_label(s.settings.playback_speed);
        add("word-speed", Opens::Panel(Panel::Speed), text, false);
    }
    let disliked = s.current().is_some_and(|t| t.like == LikeStatus::Dislike);
    if disliked {
        add("word-dislike", more, s.tr("Not for me"), false);
    }
    if narrow && p.shuffle {
        add("word-shuffle", more, s.tr("Shuffle"), false);
    }
    if narrow && p.repeat != RepeatMode::Off {
        let text = if p.repeat == RepeatMode::One {
            "Repeat one"
        } else {
            "Repeat"
        };
        add("word-repeat", more, s.tr(text), false);
    }
    out
}

/// What the words come to in one view of the bar.
#[derive(Default)]
pub(super) struct Told {
    /// Under the line, with the clocks.
    pub under: Option<El>,
    /// In the artist's place, where there is nothing under the line.
    pub song: Option<El>,
    /// A short message, over what else is told there.
    pub said: Vec<El>,
    /// What only More tells.
    pub hidden: Vec<String>,
}

const TOP: f32 = 65.;
/// A dot between two words, with the room on either side of it.
const DOT: f32 = 17.;
const MARGIN: f32 = 12.;

fn wide(text: &str) -> f32 {
    measured(text, 12., 400.)
}

/// How many of these stand in a row this wide.
fn fit(words: &[Word], room: f32) -> usize {
    let mut used = -DOT;
    words
        .iter()
        .take_while(|word| {
            used += DOT + wide(&word.text);
            used <= room
        })
        .count()
}

fn draw(s: &State, inks: Inks, word: &Word, top: f32) -> El {
    let say = Say::new(word.key, &word.text);
    let opens = word.opens;
    if opens == Opens::Nothing {
        return parts::say(&word.text, Type::Time, inks.ink2)
            .key(word.key)
            .pt(2.);
    }
    let key = word.key;
    // It can be pressed, and says so by its ink.
    let inks = Inks {
        ink2: inks.ink,
        ..inks
    };
    let base = button::word(inks, &s.look, say, Type::Time, false);
    lid(s, key, base, top).on_press(move |s: &mut State, tx: &mut Tx| match opens {
        Opens::Panel(Panel::More) => panels::open_by(s, tx, Panel::More, "more"),
        Opens::Panel(panel) => panels::open_by(s, tx, panel, key),
        Opens::Room => s.navigate(Page::Room),
        Opens::Nothing => {}
    })
}

/// What happened, and the one thing to do about it.
fn failure(s: &State, inks: Inks, trouble: Trouble, narrow: bool) -> El {
    let (what, act) = match (trouble, narrow) {
        (Trouble::Failed, false) => ("Couldn't play this song.", "Try again"),
        (Trouble::Failed, true) => (/* tr */ "Couldn't play it.", "Try again"),
        (Trouble::Refused, false) => ("This song isn't available.", /* tr */ "Next song"),
        (Trouble::Refused, true) => (/* tr */ "Not available.", "Next song"),
    };
    let act = s.tr(act);
    let say = Say::new("word-act", &act);
    let act = button::word(inks, &s.look, say, Type::Label, true);
    let act = super::of_song(act, move |s, _| {
        s.send(match trouble {
            Trouble::Failed => Action::Toggle,
            Trouble::Refused => Action::Next,
        });
    });
    row()
        .gap(9.)
        .child(
            parts::say(&s.tr(what), Type::Time, inks.ink)
                .pt(2.)
                .shrink(),
        )
        .child(act)
}

/// The room a clock takes at its end of the line.
fn clock(end: &str) -> f32 {
    measured(&"0".repeat(end.len()), 12., 400.).max(32.)
}

/// What the clocks leave of the line, or all there is without them.
pub(super) fn between(s: &State, p: &Places) -> f32 {
    if p.class == Class::Narrow {
        return f32::MAX;
    }
    match sliders::clocks(s) {
        Some((_, _, end)) if trouble(s).is_none() => p.line.1 - 2. * (clock(&end) + MARGIN),
        _ => p.line.1,
    }
}

pub(super) fn view(s: &State, inks: Inks, p: &Places) -> Told {
    let trouble = trouble(s);
    let words = words(s, p.class);
    let text = |words: &[Word]| words.iter().map(|w| w.text.clone()).collect();
    if p.class == Class::Narrow {
        let loud = words.iter().position(|w| w.loud);
        let song = match (trouble, loud) {
            (Some(trouble), _) => Some(failure(s, inks, trouble, true)),
            (None, Some(i)) => Some(draw(s, inks, &words[i], p.second())),
            _ => None,
        };
        let mut hidden: Vec<String> = text(&words);
        if trouble.is_none()
            && let Some(i) = loud
        {
            hidden.remove(i);
        }
        return Told {
            song,
            hidden,
            said: said::view(s, inks, p, between(s, p)).0,
            ..Default::default()
        };
    }
    let (x, room) = p.line;
    let under = el().key("bar-under").absolute(x, TOP).size(room, 22.);
    let covered = |words: El| s.controls.said.covers(s, words);
    let alone = || said::view(s, inks, p, between(s, p)).0;
    if let Some(trouble) = trouble {
        let failure = failure(s, inks, trouble, false);
        let line = row().w_full().justify_center().child(failure);
        return Told {
            under: Some(covered(under.child(line))),
            hidden: text(&words),
            said: alone(),
            ..Default::default()
        };
    }
    let Some((live, now, end)) = sliders::clocks(s) else {
        return Told {
            said: alone(),
            ..Default::default()
        };
    };
    // Both have the room of the longer one, so the words never move with them.
    let clock = clock(&end);
    let figures = |text: &str| parts::say(text, Type::Time, inks.ink2).pt(2.);
    let between = between(s, p);
    let shown = fit(&words, between);
    let mut line = row()
        .absolute(clock + MARGIN, 0.)
        .size(between, 22.)
        .justify_center();
    for (i, word) in words[..shown].iter().enumerate() {
        if i > 0 {
            line = line.child(
                row()
                    .size(DOT, 20.)
                    .center()
                    .a11y_hidden()
                    .child(el().size(3., 3.).radius(1.5).fill(inks.ink2)),
            );
        }
        line = line.child(draw(s, inks, word, TOP));
    }
    // The clocks stay beside a message, unless it needs their room.
    let (said, aside) = said::view(s, inks, p, between);
    let ink = said::clocks(s, aside);
    let under = under
        .child(
            rune::text(&now)
                .key("bar-time")
                .font(Type::Time.style())
                .color(inks.ink2)
                .w(clock)
                .pt(2.)
                .live_text(live)
                .live_opacity(&ink)
                .absolute(0., 0.),
        )
        .child(covered(line))
        .child(
            row()
                .absolute(room - clock, 0.)
                .w(clock)
                .justify_end()
                .live_opacity(&ink)
                .child(figures(&end)),
        );
    Told {
        under: Some(under),
        said,
        hidden: text(&words[shown..]),
        ..Default::default()
    }
}

/// Tells a new song and the first word to assistive technology, each once, and
/// keeps the keyboard in the bar when the word it was on is gone.
pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    if !std::mem::take(&mut s.controls.news) {
        return;
    }
    let words = words(s, s.class());
    if let Some(key) = tx.focused()
        && key.starts_with("word-")
        && key != "word-act"
        && !words.iter().any(|w| w.key == key)
    {
        let ring = tx.focus_visible();
        tx.focus("more", ring);
    }
    let id: Option<TrackId> = s.current().map(|t| t.id.clone());
    // The song an earlier run left is told when it plays, not at the start.
    let starts = s.player.as_deref().is_some_and(|p| p.playing || p.loading);
    let known = s.controls.told_song.is_some() || starts || id.is_none();
    if s.controls.told_song != id && known {
        if let Some(track) = s.current() {
            let name = track.display_title();
            let line = tr!("Now playing: {}, {}", name, super::artists(track));
            tx.announce(line, LiveRegion::Polite);
        }
        s.controls.told_song = id;
    }
    let word = match trouble(s) {
        Some(Trouble::Failed) => s.tr("Couldn't play this song."),
        Some(Trouble::Refused) => s.tr("This song isn't available."),
        None => words.into_iter().next().map(|w| w.text).unwrap_or_default(),
    };
    if s.controls.told_word != word {
        if !word.is_empty() {
            tx.announce(&word, LiveRegion::Polite);
        }
        s.controls.told_word = word;
    }
}
