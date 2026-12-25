//! Everything the bar has no room for at its width, always in the same order.

use featherplay_controller::controller::{Action, SleepKind, SpeakerOutput};
use featherplay_core::model::{LikeStatus, RepeatMode, Track};
use featherplay_core::tr;
use rune::{El, Tx};

use super::bar::Places;
use super::panels::{self, Panel, close};
use super::words::Whys;
use super::{next_repeat, volume};
use crate::ui::parts::button::On;
use crate::ui::parts::choice::Turn;
use crate::ui::parts::menu::{self, Row};
use crate::ui::parts::pop::{self, Entry as _};
use crate::ui::parts::{Can, Glyph, Say};
use crate::ui::size::Class;
use crate::{Page, State, mini, rooms};

/// How a mark on the song shows, in the bar and here.
pub(super) struct Mark {
    pub name: String,
    pub glyph: Glyph,
    pub on: On,
}

fn mark(s: &State, on: bool, names: [&'static str; 2], glyphs: [Glyph; 2]) -> Mark {
    let i = usize::from(on);
    Mark {
        name: s.tr(names[i]),
        glyph: glyphs[i],
        on: if on { On::Icon } else { On::Off },
    }
}

pub(super) fn like(s: &State, track: Option<&Track>) -> Mark {
    let on = track.is_some_and(|t| t.like == LikeStatus::Like);
    let glyphs = [Glyph::Heart, Glyph::Liked];
    mark(s, on, ["Like", "Remove like"], glyphs)
}

pub(super) fn dislike(s: &State, track: Option<&Track>) -> Mark {
    let on = track.is_some_and(|t| t.like == LikeStatus::Dislike);
    let glyphs = [Glyph::ThumbDown, Glyph::Disliked];
    mark(s, on, ["Not for me", "Remove “Not for me”"], glyphs)
}

pub(super) fn toggle_like(s: &mut State) {
    if let Some(track) = s.current().cloned() {
        super::rate_like(s, &track, s.source());
    }
}

pub(super) fn toggle_dislike(s: &mut State) {
    if let Some(track) = s.current().cloned() {
        super::rate_dislike(s, track, s.source());
    }
}

/// The groups are parted by a line where both have rows.
struct Rows<'a> {
    s: &'a State,
    groups: Vec<Vec<El>>,
}

impl Rows<'_> {
    fn group(&mut self) {
        if self.groups.last().is_none_or(|g| !g.is_empty()) {
            self.groups.push(Vec::new());
        }
    }

    fn add(&mut self, say: Say<'_>, glyph: Glyph, end: &str, act: impl Fn(&mut State) + 'static) {
        self.lead(say, glyph, end, move |s, _| act(s));
    }

    /// The same for one that leads to something the keyboard has at once.
    fn lead(
        &mut self,
        say: Say<'_>,
        glyph: Glyph,
        end: &str,
        act: impl Fn(&mut State, &mut Tx) + 'static,
    ) {
        let row = Row {
            end,
            ..Row::default()
        };
        self.put(say, glyph, row, |base| base.on_entry(act));
    }

    /// The same for what is about the song that plays.
    fn of_song(&mut self, say: Say<'_>, glyph: Glyph, act: impl Fn(&mut State) + 'static) {
        self.put(say, glyph, Row::default(), |base| {
            super::of_song(base, move |s, tx| {
                if pop::meant(s, tx) {
                    close(s);
                    act(s);
                }
            })
        });
    }

    /// The same for the like and the dislike of that song.
    fn of_rating(&mut self, say: Say<'_>, glyph: Glyph, act: fn(&mut State)) {
        self.put(say, glyph, Row::default(), |base| {
            super::of_current_rating(base, move |s, tx| {
                if pop::meant(s, tx) {
                    close(s);
                    act(s);
                }
            })
        });
    }

    fn put(&mut self, say: Say<'_>, glyph: Glyph, of: Row<'_>, on: impl FnOnce(El) -> El) {
        let row = Row {
            glyph: Some(glyph),
            parts: Some(self.s.controls.pop.parts()),
            ..of
        };
        let base = menu::item(&self.s.look, say, row);
        let base = if say.can == Can::Yes { on(base) } else { base };
        if let Some(group) = self.groups.last_mut() {
            group.push(base);
        }
    }
}

pub(super) fn view(s: &State, p: &Places) -> Vec<El> {
    let whys = Whys::new(s);
    let narrow = p.class == Class::Narrow;
    let track = s.current();
    let player = s.player.as_deref();
    let mut rows = Rows {
        s,
        groups: Vec::new(),
    };
    rows.group();
    if narrow {
        let name = s.tr("Up next");
        let say = Say::new("more-queue", &name);
        rows.lead(say, Glyph::Queue, "", |s, tx| {
            close(s);
            s.toggle_queue_by(tx);
        });
    }
    if !p.likes() {
        let like = like(s, track);
        let say = Say::new("more-like", &like.name).can(whys.song());
        rows.of_rating(say, like.glyph, toggle_like);
    }
    let no = dislike(s, track);
    let say = Say::new("more-dislike", &no.name).can(whys.song());
    rows.of_rating(say, no.glyph, toggle_dislike);
    rows.group();
    if narrow {
        let name = s.tr("Previous");
        let say = Say::new("more-previous", &name)
            .hint("Ctrl ←")
            .can(whys.skip());
        rows.of_song(say, Glyph::Previous, |s| {
            s.send(Action::Previous);
        });
        // These two are often set together, so the menu stays.
        let on = player.is_some_and(|p| p.shuffle);
        let name = s.tr("Shuffle");
        let say = Say::new("more-shuffle", &name).can(whys.order());
        let turn = Some(Turn::of(s, say.key, on));
        let row = Row {
            turn,
            ..Row::default()
        };
        rows.put(say, Glyph::Shuffle, row, |base| {
            base.on_entry(move |s, _| {
                s.send(Action::SetShuffle(!on));
            })
        });
        let mode = player.map_or(RepeatMode::Off, |p| p.repeat);
        let (glyph, end) = match mode {
            RepeatMode::Off => (Glyph::Repeat, "Off"),
            RepeatMode::All => (Glyph::Repeat, /* tr */ "Everything"),
            RepeatMode::One => (Glyph::RepeatOne, /* tr */ "This song"),
        };
        let name = s.tr("Repeat");
        let say = Say::new("more-repeat", &name).can(whys.order());
        rows.add(say, glyph, &s.tr(end), move |s| {
            s.send(Action::SetRepeat(next_repeat(mode)));
        });
    }
    rows.group();
    let end = match s.controls.speakers.as_ref().map(|v| &v.output) {
        Some(SpeakerOutput::Playing { name, .. } | SpeakerOutput::Connecting { name, .. }) => {
            name.clone()
        }
        _ => s.tr("This PC"),
    };
    let name = s.tr("Play on");
    let say = Say::new("more-play-on", &name);
    rows.lead(say, Glyph::Speaker, &end, |s, tx| {
        panels::turn(s, tx, Panel::PlayOn, Some("more-play-on"));
    });
    let off = rooms::speed_off(s);
    let name = s.tr("Playback speed");
    let say = Say::new("more-speed", &name).can(off.as_deref().map_or(Can::Yes, Can::No));
    // What is heard. The person's own speed comes back after the room.
    let speed = off.as_ref().map_or(s.settings.playback_speed, |_| 100);
    let end = panels::speed_label(speed);
    rows.lead(say, Glyph::Speed, &end, |s, tx| {
        panels::turn(s, tx, Panel::Speed, Some("more-speed"))
    });
    if s.settings.sleep_timer || s.controls.sleep.is_some() {
        let end = match s.controls.sleep {
            None => s.tr("Off"),
            Some(t) if t.fading => s.tr("Fading out"),
            Some(t) => match t.kind {
                SleepKind::Time => tr!("{} min", t.minutes),
                SleepKind::SongEnd => s.tr("End of song"),
                SleepKind::ListEnd => s.tr("End of playlist"),
            },
        };
        let name = s.tr("Sleep timer");
        let say = Say::new("more-sleep", &name).can(whys.song());
        rows.lead(say, Glyph::Timer, &end, |s, tx| {
            panels::turn(s, tx, Panel::Sleep, Some("more-sleep"))
        });
    }
    let end = s.rooms.view.as_ref().map(|_| rooms::label(s));
    let name = s.tr("Listen together");
    let say = Say::new("more-room", &name);
    rows.add(say, Glyph::People, end.as_deref().unwrap_or(""), |s| {
        close(s);
        s.navigate(Page::Room);
    });
    let name = s.tr("Mini player");
    let say = Say::new("bar-mini", &name).hint("Ctrl M");
    rows.add(say, Glyph::Mini, "", |s| {
        close(s);
        mini::toggle(s);
    });
    if narrow {
        rows.group();
        if let Some(group) = rows.groups.last_mut() {
            group.push(volume::in_more(s, menu::WIDTH - 16.));
        }
    }
    let mut out = Vec::new();
    for group in rows.groups.into_iter().filter(|g| !g.is_empty()) {
        if !out.is_empty() {
            out.push(menu::line(&s.look));
        }
        out.extend(group);
    }
    out
}
