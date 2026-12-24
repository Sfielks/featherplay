//! One song in Up next: the one that plays, one that played, one to come and
//! one that is like it. It plays on a press, opens its menu on a right press,
//! and one to come can be dragged to another place or picked with others.
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Action, QueueAction};
use featherplay_core::filters::Filtered;
use featherplay_core::model::Track;
use featherplay_core::queue::EntryId;
use featherplay_core::text::plain;
use featherplay_core::trn;
use rune::{Align, Color, El, Key, Mods, Tx, col, el, row};

use super::panel::{CURRENT, ROW};
use super::picks::Act;
use super::{Edit, picks, related, room, travel};
use crate::State;
use crate::prepare;
use crate::ui::motion;
use crate::ui::parts::button::{On, Spot, round};
use crate::ui::parts::{self, Glyph, Inks, Say};
use crate::ui::tokens::{Type, floating};

const COVER: f32 = 36.;
/// The buttons at a row's end: a side, the gap between two, and theirs to the
/// row's edge.
const TOOL: f32 = 32.;
const TOOLS: (f32, f32) = (2., 6.);
/// The least a length takes, with 12 on both sides of it.
const TIME: f32 = 32.;

#[derive(Clone, Copy)]
pub(crate) enum Song {
    Current(u64),
    Previous(usize, u64),
    /// Where it was drawn, and which entry it is.
    Upcoming(usize, EntryId),
    Related(usize, u64),
}

impl Song {
    pub(super) fn track(self, s: &State) -> Option<&Track> {
        match self {
            Self::Current(r) if r == s.queue.revision => s.current(),
            Self::Previous(i, r) => s.queue.previous.shown(i, r),
            Self::Upcoming(..) => s.player.as_ref()?.upcoming.get(self.row(s)?),
            Self::Related(i, r) if r == s.queue.revision => related::rows(s)?.get(i),
            _ => None,
        }
    }

    /// Where an entry of the coming songs is now.
    fn row(self, s: &State) -> Option<usize> {
        let Self::Upcoming(drawn, id) = self else {
            return None;
        };
        let rows = &s.player.as_ref()?.upcoming;
        if rows.ids().get(drawn) == Some(&id) {
            Some(drawn)
        } else {
            rows.row(id)
        }
    }

    /// Where it is among how many. Rune counts only what lies right in a list.
    fn place(self, s: &State) -> (usize, usize) {
        let coming = || s.player.as_ref().map_or(0, |p| p.upcoming.len());
        match self {
            Self::Current(_) => (0, 1),
            Self::Previous(i, _) => (i, s.queue.previous.tracks.len()),
            Self::Upcoming(i, _) => (i, coming()),
            Self::Related(i, _) => (i, related::rows(s).map_or(0, <[Track]>::len)),
        }
    }

    pub(crate) fn menu(self, s: &mut State, source: &Arc<Source>) {
        if let Some(track) = self.track(s).cloned()
            && s.transport.catalog.accepts_write(source)
        {
            match self {
                Self::Upcoming(_, id) => {
                    crate::menus::open_upcoming(s, track, source.clone(), id);
                }
                _ => s.open_track_menu(track, source.clone()),
            }
        }
    }

    pub(crate) fn press(self, s: &mut State, source: &Arc<Source>, tx: &mut Tx) {
        let Some(track) = self.track(s) else { return };
        if s.following() {
            self.menu(s, source);
            crate::menus::anchor(s, tx);
            return;
        }
        match self {
            Self::Current(_) => {
                s.send(Action::Toggle);
            }
            Self::Previous(..) => {
                s.edit_queue(QueueAction::Replay(track.clone()), source.clone());
            }
            Self::Upcoming(..) if tx.mods().cmd || tx.mods().shift => {
                if let Some(i) = self.row(s) {
                    picks::pick(s, i, tx.mods().cmd, tx.mods().shift);
                }
            }
            Self::Upcoming(_, id) => {
                s.queue.picks.clear();
                let visible = s.queue_visible();
                let held = s.wheel.held();
                s.wheel.stop();
                if visible {
                    travel::return_home(s, tx);
                }
                // The controller will refresh the rows. A failed send or ending
                // middle scrolling can also change the notice or marker on this
                // frame.
                let sent = s.edit_queue(QueueAction::SkipTo(id), source.clone());
                if sent && visible && !held {
                    tx.live_only();
                }
            }
            Self::Related(i, _) => related::play(s, i, source.clone()),
        }
    }
}

fn skip_reason(s: &State, track: &Track) -> Option<&'static str> {
    if s.refused.contains(&track.id) {
        return Some("This song isn't available.");
    }
    if s.following() {
        return None;
    }
    match s.filters.why(track)? {
        Filtered::Artist => Some("Skipped: you blocked this artist"),
        Filtered::Explicit => Some("Skipped: explicit"),
    }
}

fn song_label(track: &Track) -> (String, String) {
    let by = track
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    (plain(&track.display_title()).into_owned(), by)
}

pub(super) fn song(s: &State, entry: Song, track: &Track, source: &Arc<Source>) -> El {
    let look = &s.look;
    // The list has a place for each row, and what is in it is one song's own. So
    // a press never goes over to the next one.
    let (key, action, own) = match entry {
        Song::Current(r) => ("current".to_owned(), "Play or pause", r),
        Song::Previous(i, r) => (format!("replay-{r}-{i}"), /* tr */ "Replay", r),
        Song::Upcoming(i, id) => (format!("{}{i}", picks::ROW_KEY), "Play", id.0),
        Song::Related(i, r) => (format!("related-{i}"), "Play", r),
    };
    let (name, by) = song_label(track);
    let mut label = format!("{name} · {by}");
    let reason = match entry {
        Song::Upcoming(..) | Song::Related(..) => skip_reason(s, track).map(|r| s.tr(r)),
        _ => None,
    };
    if let Some(reason) = &reason {
        label.push_str(&format!(" · {reason}"));
    }
    let current = matches!(entry, Song::Current(_));
    let upcoming = matches!(entry, Song::Upcoming(..));
    let editable = upcoming && !s.following();
    let picked = matches!(entry, Song::Upcoming(_, id) if s.queue.picks.has(id));
    let dragging = super::dragging(s);
    // The pointer has not chosen what came to lie under it.
    let still = upcoming && s.queue.still;
    let hover = !s.theme.hover_held && !dragging && !still;
    let action = s.tr(if s.following() { "Song menu" } else { action });
    let high = if current { CURRENT } else { ROW };
    // What stands at the end in place of the length, and beside it.
    let (tools, beside) = tools(s, entry, track, &key, &label, source, editable, dragging);
    let over = tools.len() as f32;
    let over = over * TOOL + (over - 1.).max(0.) * TOOLS.0 + TOOLS.1;
    let edge = if beside.is_some() { TOOL + 10. } else { 12. };
    let covered = (over + edge - 12. - (edge + TIME)).max(0.) + 6.;

    // A row of a list is called what it holds, and the list counts it.
    let name_of = if current || s.following() || matches!(entry, Song::Previous(..)) {
        format!("{action} · {label}")
    } else {
        label.clone()
    };
    let mut play = parts::target(look, Say::new(&key, &name_of), true)
        .w_full()
        .h(high)
        .radius(if current { 12. } else { 10. })
        .gap(12.)
        .pl(8.)
        .pr(edge)
        .justify_start()
        .child(cover(s, track, entry))
        .child(travel::parts(s).name(details(
            s,
            entry,
            &name,
            &by,
            reason.as_deref(),
            (hover && !tools.is_empty()).then_some(covered),
        )))
        .on_press({
            let source = source.clone();
            move |s: &mut State, tx: &mut Tx| entry.press(s, &source, tx)
        })
        .on_secondary_press({
            let source = source.clone();
            crate::menus::opener::secondary(move |s| entry.menu(s, &source))
        });
    play = match entry {
        Song::Previous(i, r) => prepare::Row::Previous(r, i).watch(play),
        Song::Related(i, r) => prepare::Row::Related(r, i).watch(play),
        _ => play,
    };
    let mut line = row()
        .key(format!("line-{own}-{key}"))
        .w_full()
        .h(high)
        .center_y();
    if current {
        play = play.fill(look.tone);
        if let Some(edge) = look.edge {
            play = play.border(1., edge);
        }
    } else {
        if upcoming {
            play = play.a11y_selected(picked);
        }
        if picked {
            play = play.fill(look.tone);
            if let Some(edge) = look.edge {
                play = play.border(1., edge);
            }
        }
        // Rune dispatches Menu and Shift+F10 through on_secondary_press, and
        // Enter is the press.
        let source = source.clone();
        let (i, count) = entry.place(s);
        play = play
            .role("listitem")
            .position_in_set(i + 1, count)
            .on_key_preview(move |s, event, tx| {
                let s: &mut State = s;
                // It picks a song, or presses one that cannot be picked. It never
                // pauses, or falls to the window.
                if matches!(&event.key, Key::Text(k) if k == " ")
                    && matches!(event.mods, Mods::NONE | Mods::SHIFT)
                {
                    if tx.key_repeat() {
                        return true;
                    }
                    match entry.row(s).filter(|_| !s.following()) {
                        Some(i) => picks::pick(s, i, true, event.mods.shift),
                        None => entry.press(s, &source, tx),
                    }
                    return true;
                }
                if let Song::Upcoming(_, id) = entry
                    && picks::key(s, Some(id), &source, event, tx)
                {
                    return true;
                }
                if event.key == Key::Down && event.mods.alt {
                    if !tx.key_repeat() && s.queue.dragging.is_none() {
                        entry.menu(s, &source);
                        crate::menus::anchor(s, tx);
                    }
                    return true;
                }
                false
            });
    }
    if hover {
        // The whole row is lit, over either of its buttons too.
        play = play.group_fill(if current || picked {
            look.tone_hover
        } else {
            look.hover
        });
        line = motion::row(line.hover_group());
    } else {
        line = line.hover_passes_below();
    }
    let ends = travel::ends(s);
    if let Some(duration) = track.duration {
        let clock = parts::say(&clock(duration), Type::Time, second(s, current || picked))
            .min_w(TIME)
            .align(Align::End)
            .live_offset(&ends);
        let clock = if hover && !tools.is_empty() {
            clock.group_opacity(1., 0.)
        } else {
            clock
        };
        play = play.child(travel::parts(s).end(row().child(clock)));
    }
    if let Song::Upcoming(i, id) = entry
        && editable
    {
        play = s.queue.making.aside(i, draggable(play, entry, id));
        line = reorder(line, i, id, source);
    }
    line = line.child(play);
    let at = |right: f32| {
        let line = row()
            .absolute(0., (high - TOOL) * 0.5)
            .h(TOOL)
            .w_full()
            .justify_end()
            .pr(right)
            .gap(TOOLS.0)
            .live_offset(&ends);
        travel::parts(s).end(line)
    };
    if !tools.is_empty() {
        let shown = tools.into_iter().map(|tool| {
            // They go where the row goes.
            let tool = match entry {
                Song::Upcoming(i, _) if editable => s.queue.making.aside(i, tool),
                _ => tool,
            };
            el().group_opacity(0., 1.).child(tool)
        });
        line = line.child(at(edge - 12. + TOOLS.1).children(shown));
    }
    line.children(beside.map(|tool| at(TOOLS.1).child(tool)))
}

/// The buttons that come with the pointer or the keyboard, and the one that is
/// always there.
#[allow(clippy::too_many_arguments)]
fn tools(
    s: &State,
    entry: Song,
    track: &Track,
    key: &str,
    label: &str,
    source: &Arc<Source>,
    editable: bool,
    dragging: bool,
) -> (Vec<El>, Option<El>) {
    let look = &s.look;
    let inks = Inks::lit(look);
    let button = |key: &str, action: &'static str, glyph: Glyph| {
        let action = s.tr(action);
        // A song can be there twice.
        let name = match entry {
            Song::Upcoming(i, _) => format!("{action} · {} · {label}", i + 1),
            _ => format!("{action} · {label}"),
        };
        round(
            look,
            inks,
            Spot::Row,
            Say::new(key, &name),
            glyph,
            On::Never,
        )
        // The list is one stop for Tab. Its keys and the menu do the same.
        .focusable(false)
        .help(action)
    };
    let menu = || {
        let source = source.clone();
        let of = format!("menu-{key}");
        button(&of, "Song menu", Glyph::More).on_press(crate::menus::opener::of_row(
            of.clone(),
            key.to_owned(),
            move |s| entry.menu(s, &source),
        ))
    };
    match entry {
        Song::Current(_) => (Vec::new(), None),
        Song::Previous(..) => (vec![menu()], None),
        Song::Related(i, r) => {
            let source = source.clone();
            let id = track.id.clone();
            let add = button(&format!("add-{key}"), "Add to queue", Glyph::Plus).on_press(
                move |s: &mut State| {
                    let song = Song::Related(i, r).track(s).filter(|t| t.id == id).cloned();
                    if let Some(song) = song {
                        let edit = QueueAction::Enqueue(vec![song]);
                        crate::messages::queue(s, edit, None, &[], source.clone());
                    }
                },
            );
            let add = if s.following() { Vec::new() } else { vec![add] };
            (add, Some(menu()))
        }
        Song::Upcoming(i, id) if editable && !dragging => {
            let edit = |edit: Edit| {
                let source = source.clone();
                move |s: &mut State, tx: &mut Tx| {
                    // A press where a button was is for no other one.
                    if s.wheel.meant(tx) {
                        edit.apply(s, &source);
                    }
                }
            };
            let first = (i > 0).then(|| {
                button(
                    &format!("play-next-{i}"),
                    /* tr */ "Play next",
                    Glyph::First,
                )
                .on_press(edit(Edit::One(id, Act::Next)))
            });
            let remove = button(
                &format!("remove-{i}"),
                /* tr */ "Remove from queue",
                Glyph::Close,
            )
            .on_press(edit(Edit::One(id, Act::Remove)));
            (first.into_iter().chain([remove]).collect(), None)
        }
        Song::Upcoming(..) if s.following() => (vec![menu()], None),
        Song::Upcoming(..) => (Vec::new(), None),
    }
}

pub(crate) fn clock(duration: std::time::Duration) -> String {
    let sec = duration.as_secs();
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{}:{:02}", sec / 60, sec % 60)
    }
}

/// The second ink. On a raised row it is a step nearer to the first.
fn second(s: &State, raised: bool) -> Color {
    let light = &s.look.light;
    if raised {
        light.ink2.mix(light.ink, 0.5)
    } else {
        light.ink2
    }
}

fn cover(s: &State, track: &Track, entry: Song) -> El {
    let image = s.cover(track, COVER).radius(4.);
    if s.following() {
        return image;
    }
    let playing = matches!(entry, Song::Current(_)) && s.player.as_ref().is_some_and(|p| p.playing);
    let glyph = if playing { Glyph::Pause } else { Glyph::Play };
    el().size(COVER, COVER).child(image).child(
        row()
            .absolute(0., 0.)
            .size(COVER, COVER)
            .center()
            .radius(4.)
            .fill(Color::BLACK.alpha(0.6))
            .group_opacity(0., 1.)
            .child(glyph.el(18., Color::WHITE)),
    )
}

/// `covered` is how much of the text the buttons take while they are there.
fn details(
    s: &State,
    entry: Song,
    name: &str,
    artist: &str,
    reason: Option<&str>,
    covered: Option<f32>,
) -> El {
    let light = &s.look.light;
    let current = matches!(entry, Song::Current(_));
    let picked = matches!(entry, Song::Upcoming(_, id) if s.queue.picks.has(id));
    let ink = if reason.is_some() {
        second(s, current || picked)
    } else {
        light.ink
    };
    let dot = current.then(|| {
        let dot = el().size(7., 7.).radius(3.5);
        if s.player.as_ref().is_some_and(|p| p.playing) {
            dot.fill(s.look.accent)
        } else {
            dot.border(1.5, s.look.accent)
        }
    });
    let text = |base: El, artist: &str, dot: Option<El>| {
        let mut title = row().w_full().gap(7.).center_y();
        if let Some(dot) = dot {
            title = title.child(dot);
        }
        let title = title.child(
            parts::say(name, Type::RowTitle, ink)
                .min_w(0.)
                .help_when_truncated(name),
        );
        base.child(title.h(19.)).child(
            parts::say(artist, Type::SecondLine, second(s, current || picked))
                .group_color(second(s, true))
                .h(17.)
                .w_full()
                .help_when_truncated(artist),
        )
    };
    let info = col().grow(1.).min_w(0.);
    // Why it will be skipped is worth more than who it is by.
    let line = reason.unwrap_or(artist);
    if covered.is_none_or(|covered| covered <= 6.) {
        return text(info, line, dot);
    }
    // Both widths are fixed, so the buttons never cause a layout of the list.
    info.child(text(col().w_full(), line, dot).group_opacity(1., 0.))
        .child(
            col()
                .absolute(0., 0.)
                .w_full()
                .pr(covered.unwrap_or(0.))
                .group_opacity(0., 1.)
                .child(text(col().w_full(), line, None)),
        )
}

/// A song that is no longer in the list, on its way out.
pub(super) fn ghost(s: &State, track: &Track) -> El {
    let (name, by) = song_label(track);
    let entry = Song::Previous(usize::MAX, 0);
    row()
        .w_full()
        .h(ROW)
        .center_y()
        .gap(12.)
        .px(8.)
        .child(s.cover(track, COVER).radius(4.))
        .child(details(s, entry, &name, &by, None, None))
}

fn draggable(play: El, entry: Song, id: EntryId) -> El {
    play.drag_payload(DragRow(id))
        .drag_threshold(4.)
        .drag_preview_opacity(1.)
        .drag_preview(move |s: &State| {
            let Some(song) = entry.track(s) else {
                return el();
            };
            let (name, mut by) = song_label(song);
            let held = s.queue.dragging.as_ref().map(|drag| drag.rows.len());
            let n = held.unwrap_or_else(|| s.queue.picks.with(id));
            if n > 1 {
                by = trn!("{n} song" | "{n} songs" % n);
            }
            let lifted = row()
                .w_full()
                .h(ROW)
                .center_y()
                .gap(12.)
                .px(8.)
                .radius(10.)
                .fill(crate::frosted::lifted(s))
                .child(s.cover(song, COVER).radius(4.))
                .child(details(s, entry, &name, &by, None, None));
            floating(&s.look, lifted)
        })
        .on_payload_drag_start(move |s: &mut State, _, _| {
            if !s.following() {
                s.queue.dragging = picks::drag(s, id);
                room::aim(s, None);
            }
        })
        .on_payload_drag_end(|s: &mut State, _, _| room::let_go(s))
}

struct DragRow(EntryId);

/// The rows make room while a song is over them. What takes it stays in its
/// place, so the room never moves away from the pointer.
fn reorder(line: El, i: usize, id: EntryId, source: &Arc<Source>) -> El {
    let origin = source.clone();
    line.accepts_payload(move |s: &State, payload| {
        let held = payload.downcast_ref::<DragRow>();
        // Another list let go of it.
        s.queue.dragging.is_some() && held.is_some_and(|held| held.0 != id)
    })
    .on_payload_hover(move |s: &mut State, e, tx| {
        if !e.entered() && !e.left() {
            tx.live_only();
            return;
        }
        if e.entered() {
            room::aim(s, Some(i));
        } else if s.queue.making.aims(i) {
            room::aim(s, None);
        }
    })
    .on_payload_drop_as(move |s: &mut State, _: &DragRow, at, tx| {
        // It can come before a hover here, or after the drag was said to have left.
        if !s.queue.making.aims(i) {
            room::aim(s, Some(i));
        }
        if picks::drop(s, i, &origin) {
            room::rest(s, at.window_y, tx);
        }
    })
}
