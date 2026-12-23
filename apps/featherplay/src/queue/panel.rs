//! What Up next holds: the tabs, where the songs come from, the song that
//! plays, and the list of the coming ones. `stage` places it.
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Change, PlayerState, PlayingFrom};
use featherplay_core::model::Track;
use featherplay_core::text::plain;
use featherplay_core::{tr, trn};
use rune::{Cx, El, GrowthSpec, Tx, col, el, row};

use super::song::{Song, song};
use super::{Edit, Tab, open_source, parts, picks, related, tab, travel};
use crate::State;
use crate::prepare;
use crate::ui::parts::button::words;
use crate::ui::parts::choice::switch;
use crate::ui::parts::{Can, Glyph, Inks, Say, button, felt, list, say, target};
use crate::ui::scroll;
use crate::ui::tokens::Type;

pub(crate) const ROW: f32 = 48.;
const TABS: f32 = 36.;
pub(super) const HEAD: f32 = 58.;
/// The song that plays.
pub(super) const CURRENT: f32 = 52.;
/// The name of a part of the list.
const PART: f32 = 38.;
/// The line that leads to the earlier songs.
const EARLIER: f32 = 28.;

/// The room Up next has, inside its margins.
#[derive(Clone, Copy)]
pub(crate) struct Room {
    pub width: f32,
    pub height: f32,
    /// Between its sides and the surface's.
    pub margin: f32,
    /// What the player bar takes of its foot, and a little more. A list runs on
    /// there, and its last row can be scrolled clear of it.
    pub end: f32,
    /// How far above its foot a list begins to fade.
    pub fade: f32,
}

impl State {
    pub(crate) fn previous_song(&self, revision: u64, index: usize) -> Option<&Track> {
        if !self.queue_visible() || tab(self) != Tab::UpNext || crate::lyrics::immersive(self) {
            return None;
        }
        self.queue.previous.shown(index, revision)
    }

    pub(crate) fn panel_song(&self, related: bool, index: usize) -> Option<&Track> {
        if !self.queue_visible() || crate::lyrics::immersive(self) {
            return None;
        }
        match tab(self) {
            Tab::Related if related => related::rows(self)?.get(index),
            Tab::UpNext if !related => self.player.as_ref()?.upcoming.get(index),
            _ => None,
        }
    }
}

pub(crate) fn view(s: &State, cx: &mut Cx<State>, room: Room) -> El {
    let source = s.source();
    let (key, contents) = match tab(s) {
        Tab::UpNext => ("up-next-pane", up_next(s, source, room)),
        Tab::Related => ("related-pane", recommendations(s, source, room)),
        Tab::Lyrics => (
            "lyrics-pane",
            // The words end above the bar.
            parts(s).name(crate::lyrics::side(s, cx, room.width).pb((room.end - 8.).max(0.))),
        ),
    };
    let pane = col().key(key).w_full().grow(1.).min_h(0.).child(contents);
    col()
        .key("queue-content")
        .size(room.width, room.height)
        .child(parts(s).name(super::tabs::view(s, room.width)))
        .child(pane)
        .children(travel::back(s, room.end))
}

fn up_next(s: &State, source: Arc<Source>, room: Room) -> El {
    let look = &s.look;
    let coming = s.player.as_ref().map_or(0, |p| p.upcoming.len());
    s.queue.making.drawn();
    let head = picks::head(s, &source).unwrap_or_else(|| header(s, &source));
    let mut pane = col().w_full().grow(1.).min_h(0.).child(head);
    let current = s
        .current()
        .map(|track| song(s, Song::Current(s.queue.revision), track, &source));
    // In a short window the song that plays goes with the list, so that the
    // next ones stay in reach.
    let above = TABS + HEAD + CURRENT;
    let pinned = room.height - room.end >= above + 3. * ROW;
    let mut list = scroll(travel::UP_NEXT)
        .w_full()
        .clip_fade(0., 6., 0., room.fade)
        .scroll_margin(room.end + 8.);
    list = crate::wheel::past_bar(s, list, room.end);
    let mut top = above;
    if pinned {
        pane = pane.children(current);
    } else {
        top -= CURRENT;
        list = list.children(current);
    }
    if !s.queue.previous.tracks.is_empty() {
        list = list.child(previous(s, &source));
    }
    if coming == 0 {
        list = list.child(nothing(s));
    } else {
        // Position keys keep edits from moving the viewport. The inner
        // controls are keyed by revision so a press can't transfer to a
        // replacement song (including a second copy of the same recording).
        let source = source.clone();
        let rows = col()
            .key("queue-rows")
            .role("list")
            .label(s.tr("Up next"))
            .focus_group()
            .focus_group_memory(true)
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                coming,
                ROW,
                |_: &State, i| format!("queue-slot-{i}").into(),
                move |s: &State, i| upcoming(s, i, &source),
            )
            // Queue rows also mount their menus and drag targets. Keep
            // about a fifth of a viewport ready on either side while moving.
            .virtual_overscan(0.18, 0.02)
            .virtual_rows_version((coming, s.queue.revision, s.settings.autoplay));
        list = list.child(prepare::List::Upcoming.watch(rows));
        // A list that ends says what comes then.
        let player = s.player.as_deref();
        if player.is_some_and(|p| !p.radio && p.queue.autoplay_at.is_none()) && !s.following() {
            // It follows the last row, wherever that is on its way.
            list = list.child(s.queue.making.ride(coming, autoplay(s)));
        }
    }
    let end = el().w_full().h(room.end).a11y_hidden();
    let rail = room.height - top - room.end;
    pane.child(
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .child(list.child(end))
            .child(travel::mark(
                s,
                travel::UP_NEXT,
                room.width,
                room.margin,
                rail,
            )),
    )
    .color(look.light.ink)
}

/// Why nothing comes next, and what would change that.
fn nothing(s: &State) -> El {
    let look = &s.look;
    let playing = s.current().is_some();
    let label = s.tr(if playing {
        "Nothing up next"
    } else {
        "Nothing playing"
    });
    let line = if s.settings.autoplay || !playing || s.following() {
        s.tr(/* tr */ "Add a song with Play next or Add to queue.")
    } else {
        s.tr(
            /* tr */ "Autoplay goes on with similar songs when a list ends.",
        )
    };
    let act = if s.settings.autoplay || !playing || s.following() {
        el()
    } else {
        let label = s.tr(/* tr */ "Turn on autoplay");
        button::pill(look, Say::new("queue-autoplay-on", &label), false, None)
            .on_press(toggle_autoplay)
    };
    row()
        .w_full()
        .px(8.)
        .pt(24.)
        .child(list::empty(look, &label, &line, act))
}

fn toggle_autoplay(s: &mut State) {
    let on = !s.settings.autoplay;
    crate::preferences::save(s, Change::Autoplay(on));
}

fn recommendations(s: &State, source: Arc<Source>, room: Room) -> El {
    let look = &s.look;
    let ink2 = look.light.ink2;
    let mut content = col().w_full().grow(1.).min_h(0.);
    let status = || row().w_full().h(56.).gap(8.).px(8.).center_y();
    let quiet = |text: &str| say(text, Type::Text, ink2);
    let Some(seed) = s.current() else {
        return content.child(status().child(quiet(&s.tr("Nothing playing"))));
    };
    let caption = s.tr("Similar to {}").replace("{}", &seed.display_title());
    content = content.child(part(s, &caption, None));
    let Some(tracks) = related::rows(s) else {
        return content.child(if s.queue.related.loading() {
            status().child(quiet(&s.tr("Loading…")))
        } else {
            let again = s.tr("Try again");
            status()
                .child(
                    quiet(&s.tr("Couldn't load related tracks"))
                        .grow(1.)
                        .min_w(0.),
                )
                .child(
                    button::pill(look, Say::new("related-retry", &again), false, None)
                        .on_press(related::retry),
                )
        });
    };
    if tracks.is_empty() {
        return content.child(status().child(quiet(&s.tr("Nothing related found"))));
    }
    let revision = s.queue.revision;
    let rows = col()
        .role("list")
        .label(&caption)
        .focus_group()
        .focus_group_memory(true)
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            tracks.len(),
            ROW,
            move |_: &State, i| format!("related-slot-{revision}-{i}").into(),
            move |s: &State, i| {
                let entry = Song::Related(i, revision);
                entry
                    .track(s)
                    .map_or_else(el, |track| song(s, entry, track, &source))
            },
        )
        .virtual_rows_version(revision);
    content
        .child(
            scroll(travel::RELATED)
                .w_full()
                .clip_fade(0., 6., 0., room.fade)
                .scroll_margin(room.end + 8.)
                .child(prepare::List::Related.watch(rows))
                .child(el().w_full().h(room.end).a11y_hidden()),
        )
        .child(
            col()
                .absolute(0., PART)
                .size(room.width, 0.)
                .child(travel::mark(
                    s,
                    travel::RELATED,
                    room.width,
                    room.margin,
                    room.height - TABS - PART - room.end,
                )),
        )
}

/// The name of a part of the list, with what belongs to it at its end.
fn part(s: &State, name: &str, end: Option<El>) -> El {
    row()
        .w_full()
        .h(PART)
        .pt(10.)
        .px(8.)
        .gap(12.)
        .center_y()
        .child(
            parts(s).name(
                say(name, Type::Label, s.look.light.ink2)
                    .grow(1.)
                    .min_w(0.)
                    .role("heading")
                    .label(name)
                    .help_when_truncated(name),
            ),
        )
        .children(end.map(|end| parts(s).end(end)))
}

fn autoplay(s: &State) -> El {
    let label = s.tr("Autoplay");
    // Nobody but the host decides about their list.
    let end = (!s.following()).then(|| {
        switch(
            &s.look,
            Say::new("queue-autoplay", &label),
            s.settings.autoplay,
            s.wheel.reduced.get(),
        )
        .on_press(toggle_autoplay)
    });
    part(s, &label, end)
}

fn minutes(total: Duration) -> String {
    let minutes = (total.as_secs() + 30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => tr!("{} min", m.max(1)).to_string(),
        (h, m) => tr!("{} h {} min", h, m).to_string(),
    }
}

/// How many songs the list has, and how long they are.
fn amount(songs: &[Track]) -> String {
    let n = songs.len();
    let count = trn!("{n} song" | "{n} songs" % n);
    let long: Duration = songs.iter().filter_map(|t| t.duration).sum();
    if long.is_zero() {
        count
    } else {
        format!("{count}, {}", minutes(long))
    }
}

fn header(s: &State, source: &Arc<Source>) -> El {
    let look = &s.look;
    let revision = s.queue.revision;
    let player = s.player.as_deref();
    let from = player
        .map(|p| &p.queue.playing_from)
        .filter(|f| !f.label.is_empty());
    let amount = player
        .map(|p| &p.upcoming[..p.queue.autoplay_at.unwrap_or(p.upcoming.len())])
        .filter(|songs| !songs.is_empty())
        .map(amount);
    let action = |id: &str, name: &str, enabled: bool| {
        let can = if enabled { Can::Yes } else { Can::Busy };
        words(Inks::lit(look), look, Say::new(id, name).can(can), false)
            .px(8.)
            .disabled(!enabled)
            .opacity(if enabled { 1. } else { 0.42 })
    };
    let guest = s.following();
    let savable = player.is_some_and(|p| p.queue_savable());
    let origin_of = source.clone();
    let head = row()
        .key(format!("queue-header-{revision}"))
        .w_full()
        .h(HEAD)
        .center_y()
        .child(parts(s).name(origin(s, from, amount, source.clone())));
    let mut tools = row().child(
        action("save-queue", &s.tr("Save"), savable)
            .label(s.tr("Save Up next as a playlist"))
            .on_press(move |s: &mut State| {
                if revision == s.queue.revision
                    && s.transport.catalog.accepts_write(&origin_of)
                    && s.player.as_ref().is_some_and(|p| p.queue_savable())
                {
                    crate::playlists::save_queue(s);
                }
            }),
    );
    if !guest {
        let source = source.clone();
        let enabled = player.is_some_and(|p| !p.upcoming.is_empty());
        tools = tools.child(
            action("clear-queue", &s.tr("Clear"), enabled)
                .on_press(move |s: &mut State| Edit::Clear.apply(s, revision, &source)),
        );
    }
    head.child(parts(s).end(tools))
}

fn origin(
    s: &State,
    from: Option<&PlayingFrom>,
    amount: Option<String>,
    source: Arc<Source>,
) -> El {
    let look = &s.look;
    let light = &look.light;
    let amount = amount.map(|text| say(&text, Type::SecondLine, light.ink2).shrink_by(0.));
    let Some(from) = from else {
        return row().grow(1.).min_w(0.).px(8.).children(amount);
    };
    let label = s.tr("Playing from {}").replace("{}", &from.label);
    let name = plain(&from.label);
    let mut words = say(&name, Type::RowTitle, light.ink)
        .min_w(0.)
        .help_when_truncated(name.as_ref());
    let place = if from.page.is_some() {
        let revision = s.queue.revision;
        words = words.group_color(light.ink2);
        felt(target(look, Say::new("queue-origin", &label), true), 1.).on_press(
            move |s: &mut State| {
                if revision == s.queue.revision && Arc::ptr_eq(&source, &s.source()) {
                    open_source(s);
                }
            },
        )
    } else {
        row()
    };
    place
        .grow(1.)
        .min_w(0.)
        .h(44.)
        .px(8.)
        .radius(10.)
        .justify_start()
        .center_y()
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .child(say(&s.tr("Playing from"), Type::SecondLine, light.ink2))
                .child(
                    row()
                        .w_full()
                        .gap(10.)
                        .center_y()
                        .child(words)
                        .children(amount),
                ),
        )
}

/// The songs that played before. They are above the list, behind one quiet
/// line that says how many there are.
fn previous(s: &State, source: &Arc<Source>) -> El {
    let p = &s.queue.previous;
    let count = p.tracks.len();
    let revision = p.revision;
    let look = &s.look;
    let label = trn!("{n} earlier song" | "{n} earlier songs" % count);
    let toggle = target(look, Say::new("previous-toggle", &label), true)
        .w_full()
        .h(EARLIER)
        .px(8.)
        .gap(6.)
        .radius(8.)
        .justify_start()
        .expanded(p.expanded)
        .child(if p.expanded { Glyph::Down } else { Glyph::Up }.el(14., look.light.ink2))
        .child(parts(s).name(say(&label, Type::Label, look.light.ink2).group_color(look.light.ink)))
        .on_press(move |s: &mut State, tx: &mut Tx| travel::earlier(s, revision, tx));
    let toggle = felt(toggle, 1.).hover(look.hover);
    if !p.expanded {
        return toggle;
    }
    let source = source.clone();
    col()
        .w_full()
        .child(
            col()
                .key("previous-rows")
                .role("list")
                .label(&label)
                .focus_group()
                .focus_group_memory(true)
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count,
                    ROW,
                    |_: &State, i| format!("previous-slot-{i}").into(),
                    move |s: &State, i| {
                        let entry = Song::Previous(i, revision);
                        entry
                            .track(s)
                            .map_or_else(el, |track| song(s, entry, track, &source))
                    },
                )
                .virtual_rows_version(revision),
        )
        .child(toggle)
}

/// Whose doing it is that a song comes next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Why {
    Added,
    List,
    Autoplay,
}

fn why(added: &[Range<usize>], autoplay_at: Option<usize>, i: usize) -> Why {
    let next = added.partition_point(|range| range.end <= i);
    if added.get(next).is_some_and(|range| range.contains(&i)) {
        Why::Added
    } else if autoplay_at.is_some_and(|at| at <= i) {
        Why::Autoplay
    } else {
        Why::List
    }
}

fn upcoming(s: &State, i: usize, source: &Arc<Source>) -> El {
    let Some(player) = &s.player else { return el() };
    let Some(track) = player.upcoming.get(i) else {
        return el();
    };
    let queue = &player.queue;
    let of = |i| why(&queue.added, queue.autoplay_at, i);
    let mut slot = col().w_full();
    if i == 0 || of(i) != of(i - 1) {
        slot = slot.children(match of(i) {
            Why::Added => Some(part(s, &s.tr(/* tr */ "Added by you"), None)),
            Why::Autoplay => Some(autoplay(s)),
            // Its name is in the head already.
            Why::List if i == 0 && queue.added.is_empty() => None,
            Why::List => {
                let from = &queue.playing_from.label;
                let name = if from.is_empty() {
                    s.tr("Up next")
                } else {
                    s.tr(/* tr */ "From {}").replace("{}", &plain(from))
                };
                Some(part(s, &name, None))
            }
        });
    }
    let row = song(s, Song::Upcoming(i, s.queue.revision), track, source);
    let making = &s.queue.making;
    let slot = if making.first(i) {
        let row = making.ride(i, row);
        // The songs that went are where the first of these comes from.
        slot.child(col().w_full().children(making.gone(s, 0.)).child(row))
    } else {
        making.ride(i, slot.child(row))
    };
    // Or under the last one.
    if making.last(i, player.upcoming.len()) {
        slot.children(making.gone(s, ROW))
    } else {
        slot
    }
}

/// The rows under the name of a part of the list.
pub(super) fn heads(player: &PlayerState) -> Vec<usize> {
    let queue = &player.queue;
    let of = |i| why(&queue.added, queue.autoplay_at, i);
    (0..player.upcoming.len())
        .filter(|&i| match i {
            0 => of(0) != Why::List || !queue.added.is_empty(),
            _ => of(i) != of(i - 1),
        })
        .collect()
}

/// Where a row is in the list, below the names over it.
pub(super) fn top(heads: &[usize], i: usize) -> f32 {
    i as f32 * ROW + heads.partition_point(|&head| head <= i) as f32 * PART
}
