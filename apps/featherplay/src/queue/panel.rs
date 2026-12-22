use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Action, PlayingFrom, QueueAction};
use featherplay_core::filters::Filtered;
use featherplay_core::model::Track;
use featherplay_core::text::plain;
use rune::{
    Align, AnimExt, Color, Cx, El, GrowthSpec, Key, ScrollSpec, Transition, Tx, col, el, row,
};

use super::{Edit, Tab, open_source, related, tab};
use crate::State;
use crate::prepare;
use crate::ui::{
    Icon, Theme, body, button, hit, line, motion, muted, scroll, title, track_duration,
};

pub(crate) const ROW: f32 = 56.;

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

pub(crate) fn view(s: &State, cx: &mut Cx<State>, width: f32, sheet: bool) -> El {
    let panel = col()
        .key("queue-content")
        .w(width)
        .min_h(0.)
        .px(16.)
        .child(super::tabs::view(s, width, sheet));
    let source = s.source();
    let (key, contents) = match tab(s) {
        Tab::UpNext => ("up-next-pane", up_next(s, cx, source, sheet)),
        Tab::Related => ("related-pane", recommendations(s, source)),
        Tab::Lyrics => ("lyrics-pane", crate::lyrics::side(s, cx, width - 32.)),
    };
    let mut pane = col()
        .key(key)
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(contents.instant_changes());
    if !s.stage.moving() {
        let (transition, fade) = if cx.is_reduced_motion() {
            (
                Transition::opacity(),
                motion::REDUCED_FAST.merge().preserve_reduced_easing(),
            )
        } else {
            (
                Transition::opacity().combined(Transition::offset(0., 4.)),
                motion::FAST.merge(),
            )
        };
        pane = pane
            .animated_changes()
            .transition(transition)
            .transition_motion(fade, fade);
    }
    panel.child(pane)
}

fn up_next(s: &State, cx: &Cx<State>, source: Arc<Source>, sheet: bool) -> El {
    let t = &s.theme;
    let mut panel = col().w_full().grow(1.).min_h(0.).child(header(s, &source));
    let mut list = scroll("queue-scroll").w_full();
    // Pin the live row. In a short window let it scroll
    // together with previous plays so the next song stays reachable.
    let pin = cx.window_size().1 >= 580.;
    let mut top = col().w_full().pr(8.);
    if !s.queue.previous.tracks.is_empty() {
        // Leave the current song and upcoming rows in reach in a short window.
        let labelled = s
            .player
            .as_ref()
            .is_some_and(|p| !p.queue.playing_from.label.is_empty());
        let header = if labelled { 64. } else { 40. };
        // Share the height left below the tabs, header and history toggle
        // with the current and upcoming rows. Cap the history at four.
        let top_inset = if sheet { 92. } else { 44. };
        let available = cx.window_size().1 - top_inset - 98. - 64. - header - 44. - 8.;
        let visible = ((available / (2. * ROW)) as usize).clamp(1, 4);
        top = top.child(previous(s, source.clone(), visible));
    }
    if let Some(track) = s.current() {
        top = top.child(song(s, Song::Current(s.queue.revision), track, &source));
        top = top.pb(8.);
    }
    if pin {
        panel = panel.child(top);
    } else {
        list = list.child(top);
    }
    let len = s.player.as_ref().map_or(0, |p| p.upcoming.len());
    if len == 0 {
        let label = if s.current().is_some() {
            "Nothing up next"
        } else {
            "Nothing playing"
        };
        list = list.child(
            row()
                .w_full()
                .h(ROW)
                .px(8.)
                .center_y()
                .child(body(t, &s.tr(label)).color(quiet(s))),
        );
    } else {
        // Position keys keep edits from moving the viewport. The inner
        // controls are keyed by revision so a press can't transfer to a
        // replacement song (including a second copy of the same recording).
        let rows = col()
            .key("queue-rows")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                len,
                ROW,
                |_: &State, i| format!("queue-slot-{i}").into(),
                move |s: &State, i| upcoming(s, i, &source),
            )
            // Queue rows also mount their menus and drag targets. Keep
            // about a fifth of a viewport ready on either side while moving.
            .virtual_overscan(0.18, 0.02)
            .virtual_rows_version((len, s.queue.revision));
        list = list.child(prepare::List::Upcoming.watch(rows));
    }
    panel.child(list)
}

fn recommendations(s: &State, source: Arc<Source>) -> El {
    let t = &s.theme;
    let mut content = col().w_full().grow(1.).min_h(0.);
    let Some(seed) = s.current() else {
        return content.px(8.).child(muted(t, &s.tr("Nothing playing")));
    };
    let caption = s.tr("Similar to {}").replace("{}", &seed.display_title());
    content = content.child(
        row().w_full().h(32.).px(8.).center_y().child(
            meta(t, &caption)
                .color(quiet(s))
                .w_full()
                .help_when_truncated(&caption),
        ),
    );
    let Some(tracks) = related::rows(s) else {
        let status = row().w_full().h(56.).gap(8.).px(8.).center_y();
        return content.child(if s.queue.related.loading() {
            status.child(muted(t, &s.tr("Loading…")))
        } else {
            status
                .child(
                    muted(t, &s.tr("Couldn't load related tracks"))
                        .grow(1.)
                        .min_w(0.),
                )
                .child(
                    button(t, "related-retry", &s.tr("Try again"), false).on_press(related::retry),
                )
        });
    };
    if tracks.is_empty() {
        return content.child(
            row()
                .w_full()
                .h(56.)
                .px(8.)
                .center_y()
                .child(muted(t, &s.tr("Nothing related found"))),
        );
    }
    let revision = s.queue.revision;
    let rows = col()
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
    content.child(
        scroll("related-scroll")
            .w_full()
            .child(prepare::List::Related.watch(rows)),
    )
}

fn quiet(s: &State) -> Color {
    if s.page.is_stage() || s.theme.high_contrast {
        s.theme.dim
    } else {
        s.theme
            .dim
            .mix(s.theme.panel, if s.theme.dark { 0.31 } else { 0.04 })
    }
}

fn meta(t: &Theme, text: &str) -> El {
    line(&plain(text), 12., 400., t.dim)
}

fn header(s: &State, source: &Arc<Source>) -> El {
    let t = &s.theme;
    let revision = s.queue.revision;
    let player = s.player.as_deref();
    let from = player
        .map(|p| &p.queue.playing_from)
        .filter(|f| !f.label.is_empty());
    let head = row()
        .key(format!("queue-header-{revision}"))
        .w_full()
        .pb(8.)
        .center_y();
    let mut head = match from {
        Some(from) => head.h(64.).child(origin(s, from, source.clone())),
        None => head.h(40.).child(el().grow(1.)),
    };
    let action = |id: &str, label: &'static str, enabled: bool, last: bool| {
        let label = s.tr(label);
        motion::press(hit(t, id, &label), 0.96)
            .pl(12.)
            .pr(if last { 8. } else { 12. })
            .radius(10.)
            .h(32.)
            .hover_group_pointer()
            .disabled(!enabled)
            .opacity(if enabled { 1. } else { 0.4 })
            .child(title(t, &label, 14.).color(t.dim).group_color(t.text))
    };
    let guest = s.following();
    let savable = player.is_some_and(|p| p.queue_savable());
    let origin = source.clone();
    head = head.child(
        action("save-queue", /* tr */ "Save", savable, guest)
            .label(s.tr("Save Up next as a playlist"))
            .on_press(move |s: &mut State| {
                if revision == s.queue.revision
                    && s.transport.catalog.accepts_write(&origin)
                    && s.player.as_ref().is_some_and(|p| p.queue_savable())
                {
                    crate::playlists::save_queue(s);
                }
            }),
    );
    if !guest {
        let source = source.clone();
        let enabled = player.is_some_and(|p| !p.upcoming.is_empty());
        head = head.child(
            action("clear-queue", /* tr */ "Clear", enabled, true)
                .on_press(move |s: &mut State| Edit::Clear.apply(s, revision, &source)),
        );
    }
    head
}

fn origin(s: &State, from: &PlayingFrom, source: Arc<Source>) -> El {
    let t = &s.theme;
    let label = s.tr("Playing from {}").replace("{}", &from.label);
    let origin = if from.page.is_some() {
        let revision = s.queue.revision;
        hit(t, "queue-origin", &label).on_press(move |s: &mut State| {
            if revision == s.queue.revision && Arc::ptr_eq(&source, &s.source()) {
                open_source(s);
            }
        })
    } else {
        row().center_y()
    };
    origin.grow(1.).min_w(0.).px(8.).h(48.).child(
        col()
            .min_w(0.)
            .grow(1.)
            .gap(2.)
            .offset(0., -1.)
            .child(
                meta(t, &s.tr("Playing from"))
                    .color(quiet(s))
                    .h(16.)
                    .w_full(),
            )
            .child(
                title(t, &from.label, 14.)
                    .h(20.)
                    .w_full()
                    .help_when_truncated(&from.label),
            ),
    )
}

fn previous(s: &State, source: Arc<Source>, visible: usize) -> El {
    let t = &s.theme;
    let p = &s.queue.previous;
    let count = p.tracks.len();
    let revision = p.revision;
    let label = s
        .tr("Previously played ({})")
        .replace("{}", &count.to_string());
    let icon = if p.expanded {
        Icon::Down
    } else {
        Icon::Forward
    };
    let toggle = hit(t, "previous-toggle", &label)
        .w_full()
        .h(40.)
        .px(8.)
        .radius(10.)
        .expanded(p.expanded)
        .child(icon.element(16., t.dim).mr(6.))
        .child(Icon::History.element(18., t.dim).mr(8.))
        .child(
            title(t, &label, 14.)
                .min_w(0.)
                .grow(1.)
                .help_when_truncated(&label),
        )
        .on_press(move |s: &mut State| s.queue.previous.toggle(revision));
    let block = col().w_full().pb(4.).child(toggle);
    if !p.expanded {
        return block;
    }

    // Keep the newest occurrence next to the current song, including
    // after eviction at the cap when the number of rows no longer changes.
    let key = format!("previous-list-{revision}");
    let list = col().key(&key).w_full().h(ROW * count.min(visible) as f32);
    let list = if count > visible {
        crate::wheel::listen(list.scroll(ScrollSpec { stick_bottom: true }), &key)
    } else {
        list
    };
    block.child(
        list.child(
            col()
                .key("previous-rows")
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
                ),
        ),
    )
}

fn upcoming(s: &State, i: usize, source: &Arc<Source>) -> El {
    let Some(player) = &s.player else { return el() };
    let Some(track) = player.upcoming.get(i) else {
        return el();
    };
    let mut slot = col().w_full().pr(8.);
    if player.queue.autoplay_at == Some(i) {
        slot = slot.child(
            row()
                .h(36.)
                .w_full()
                .px(8.)
                .gap(12.)
                .center_y()
                .child(meta(&s.theme, &s.tr("Autoplay: similar tracks")).color(quiet(s)))
                .child(el().grow(1.).h(1.).fill(s.theme.border)),
        );
    }
    slot.child(song(s, Song::Upcoming(i, s.queue.revision), track, source))
}

#[derive(Clone, Copy)]
pub(crate) enum Song {
    Current(u64),
    Previous(usize, u64),
    Upcoming(usize, u64),
    Related(usize, u64),
}

impl Song {
    fn track(self, s: &State) -> Option<&Track> {
        match self {
            Self::Current(r) if r == s.queue.revision => s.current(),
            Self::Previous(i, r) => s.queue.previous.shown(i, r),
            Self::Upcoming(i, r) if r == s.queue.revision => s.player.as_ref()?.upcoming.get(i),
            Self::Related(i, r) if r == s.queue.revision => related::rows(s)?.get(i),
            _ => None,
        }
    }

    pub(crate) fn menu(self, s: &mut State, source: &Arc<Source>) {
        if let Some(track) = self.track(s).cloned()
            && s.transport.catalog.accepts_write(source)
        {
            match self {
                Self::Upcoming(index, revision) => {
                    crate::menus::open_upcoming(s, track, source.clone(), index, revision);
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
            Self::Upcoming(i, _) => {
                let visible = s.queue_visible();
                let held = s.wheel.held();
                s.wheel.stop();
                if visible {
                    tx.scroll_to_y("queue-scroll", 0.);
                }
                // track() checked the revision and index. The controller will
                // refresh the rows. A failed send or ending middle scrolling
                // can also change the notice or marker on this frame.
                let sent = s.edit_queue(QueueAction::SkipTo(i), source.clone());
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

fn song(s: &State, entry: Song, track: &Track, source: &Arc<Source>) -> El {
    let t = &s.theme;
    let (key, action, revision) = match entry {
        Song::Current(r) => ("current".to_owned(), "Play or pause", r),
        Song::Previous(i, r) => (format!("replay-{r}-{i}"), /* tr */ "Replay", r),
        Song::Upcoming(i, r) => (format!("upcoming-{i}"), "Play", r),
        Song::Related(i, r) => (format!("related-{i}"), "Play", r),
    };
    let name = plain(&track.display_title()).into_owned();
    let by = track
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut label = format!("{name} · {by}");
    if let Song::Previous(i, _) | Song::Upcoming(i, _) | Song::Related(i, _) = entry {
        label = format!("{} · {label}", i + 1);
    }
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
    let dragging = upcoming && s.queue.dragging.is_some();
    let hover = !t.hover_held && !dragging;
    let action = s.tr(if s.following() { "Song menu" } else { action });
    let trailing = if upcoming { 56. } else { 64. };
    let mut play = hit(t, &key, &format!("{action} · {label}"))
        .w_full()
        .h(ROW)
        .radius(10.)
        .gap(12.)
        .pl(8.)
        .pr(trailing)
        .child(cover(s, track, entry))
        .child(details(
            t,
            &name,
            &by,
            reason.as_deref(),
            editable && matches!(entry, Song::Upcoming(i, _) if i > 0) && hover,
        ))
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
        .key(format!("line-{revision}-{key}"))
        .w_full()
        .h(ROW)
        .center_y()
        .radius(10.);
    if current {
        line = line.fill(t.overlay(0.129, 0.102));
        play = play.hover(Color::TRANSPARENT).press(Color::TRANSPARENT);
    } else {
        // A focused song opens its menu on Return or Alt+Down. Rune
        // dispatches Menu and Shift+F10 through on_secondary_press.
        let source = source.clone();
        play = play.on_key_preview(move |s: &mut State, event, tx| {
            if event.key == Key::Enter || (event.key == Key::Down && event.mods.alt) {
                if !tx.key_repeat() && s.queue.dragging.is_none() {
                    entry.menu(s, &source);
                    crate::menus::anchor(s, tx);
                }
                return true;
            }
            false
        });
        if hover {
            // Keep the entire row lit over either of its tool buttons.
            play = play.hover(Color::TRANSPARENT).group_fill(t.hover);
        }
    }
    if hover {
        line = motion::row(line.hover_group());
    } else {
        line = line.hover_passes_below();
        play = play.hover(Color::TRANSPARENT);
    }
    let mut tools = row()
        .absolute(0., 10.)
        .h(36.)
        .w_full()
        .center_y()
        .justify_end()
        .pr(4.)
        .gap(4.);
    if current {
        play = play.child(
            row()
                .absolute(0., 0.)
                .w_full()
                .h(ROW)
                .pr(12.)
                .center_y()
                .justify_end()
                .child(super::mark::view(s)),
        );
    } else if let Some(duration) = track.duration {
        // Keep the usual tool space, but let hour-long clocks take more.
        // The row supplies a 12 px gap and 12 px of end padding.
        let clock = track_duration(t, duration)
            .color(quiet(s))
            .min_w(trailing - 24.)
            .h(ROW)
            .align(Align::End)
            .align_y(Align::Center);
        play = play.pr(12.).child(if hover {
            clock.group_opacity(1., 0.)
        } else {
            clock
        });
    }
    if let Song::Upcoming(i, r) = entry
        && editable
    {
        play = draggable(s, play, i, r);
        line = reorder(s, line, i, r, source);
        if !dragging {
            if i > 0 {
                let source = source.clone();
                tools = tools.child(
                    row_action(
                        s,
                        &format!("play-next-{i}"),
                        /* tr */ "Play next",
                        &label,
                        rune::icon(&PLAY_NEXT, 16.),
                    )
                    .on_press(move |s: &mut State| Edit::Next(i).apply(s, r, &source)),
                );
            }
            let source = source.clone();
            tools = tools.child(
                row_action(
                    s,
                    &format!("remove-{i}"),
                    /* tr */ "Remove from queue",
                    &label,
                    Icon::Close.element(16., t.dim),
                )
                .on_press(move |s: &mut State| Edit::Remove(i).apply(s, r, &source)),
            );
        }
    } else if !current {
        let source = source.clone();
        tools = tools.child(
            row_action(
                s,
                &format!("menu-{key}"),
                "Song menu",
                &label,
                Icon::More.element(20., t.dim),
            )
            .on_press(crate::menus::opener::button(move |s| {
                entry.menu(s, &source)
            })),
        );
    }
    line.child(play).child(tools)
}

fn cover(s: &State, track: &Track, entry: Song) -> El {
    let image = s.cover(track, 40.).radius(4.);
    if matches!(entry, Song::Upcoming(..)) || s.following() {
        return image;
    }
    let playing = matches!(entry, Song::Current(_)) && s.player.as_ref().is_some_and(|p| p.playing);
    let glyph = if playing { Icon::Pause } else { Icon::Play };
    el().size(40., 40.).child(image).child(
        row()
            .absolute(0., 0.)
            .size(40., 40.)
            .center()
            .radius(4.)
            .fill(Color::BLACK.alpha(0.6))
            .group_opacity(0., 1.)
            .child(glyph.element(20., Color::WHITE)),
    )
}

fn details(t: &Theme, name: &str, artist: &str, reason: Option<&str>, compact_hover: bool) -> El {
    let alpha = if reason.is_some() { 0.45 } else { 1. };
    let text = |base: El, artist: &str| {
        base.gap(1.)
            .child(
                title(t, name, 14.)
                    .h(19.)
                    .w_full()
                    .color(t.text.alpha(alpha))
                    .help_when_truncated(name),
            )
            .child(meta(t, artist).h(16.).w_full().help_when_truncated(artist))
    };
    let info = col().grow(1.).min_w(0.);
    if !compact_hover && reason.is_none() {
        return text(info, artist);
    }
    // Both label widths are fixed, so revealing Play next on hover
    // never triggers a layout pass over the queue.
    info.child(text(col().w_full(), artist).group_opacity(1., 0.))
        .child(
            col()
                .absolute(0., 0.)
                .w_full()
                .pr(if compact_hover { 32. } else { 0. })
                .group_opacity(0., 1.)
                .child(text(col().w_full(), reason.unwrap_or(artist))),
        )
}

static PLAY_NEXT: rune::Icon = rune::Icon {
    name: "featherplay-play-next",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" d="M4 6 H12.5 M4 12 H12.5 M4 18 H12.5 M17 19 V5 M14 8 L17 5 L20 8"/>"#,
};

fn row_action(s: &State, key: &str, action: &'static str, label: &str, icon: El) -> El {
    let t = &s.theme;
    let action = s.tr(action);
    motion::press(hit(t, key, &format!("{action} · {label}")), 0.96)
        .size(36., 36.)
        .center()
        .radius(18.)
        .help(t.tooltip(&action))
        .group_opacity(0., 1.)
        .hover_group_pointer()
        .child(icon.color(t.dim).group_color(t.text))
}

fn draggable(s: &State, play: El, i: usize, revision: u64) -> El {
    let lifted = s.queue.dragging == Some(i);
    play.drag_payload(DragRow { from: i, revision })
        .drag_threshold(4.)
        .drag_preview_opacity(1.)
        .opacity(if lifted { 0.35 } else { 1. })
        .drag_preview(move |s: &State| {
            let Some(song) = Song::Upcoming(i, revision).track(s) else {
                return el();
            };
            let by = song
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            row()
                .w_full()
                .h(ROW)
                .center_y()
                .gap(12.)
                .px(8.)
                .radius(10.)
                .fill(s.theme.raised)
                .shadow(
                    4.,
                    16.,
                    Color::BLACK.alpha(if s.theme.dark { 0.6 } else { 0.2 }),
                )
                .child(s.cover(song, 40.).radius(4.))
                .child(details(&s.theme, &song.display_title(), &by, None, false))
        })
        .on_payload_drag_start(move |s: &mut State, _, _| {
            if revision == s.queue.revision && !s.following() {
                s.queue.dragging = Some(i);
            }
        })
        .on_payload_drag_end(move |s: &mut State, _, _| {
            s.queue.dragging = None;
            s.queue.drop_target = None;
        })
}

struct DragRow {
    from: usize,
    revision: u64,
}

fn reorder(s: &State, mut line: El, i: usize, revision: u64, source: &Arc<Source>) -> El {
    let t = &s.theme;
    if s.queue.drop_target == Some(i)
        && let Some(from) = s.queue.dragging
    {
        let y = if from < i { ROW - 1. } else { -1. };
        line = line.child(
            row()
                .absolute(0., y)
                .w_full()
                .px(8.)
                .child(el().grow(1.).h(2.).radius(1.).fill(t.text)),
        );
    }
    let origin = source.clone();
    line.accepts_payload(move |s: &State, payload| {
        !s.following()
            && payload
                .downcast_ref::<DragRow>()
                .is_some_and(|drag| drag.revision == s.queue.revision && drag.from != i)
    })
    .on_payload_hover(move |s: &mut State, e, tx| {
        if revision != s.queue.revision || (!e.entered() && !e.left()) {
            tx.live_only();
            return;
        }
        if e.entered() {
            s.queue.drop_target = Some(i);
        }
        if e.left() && s.queue.drop_target == Some(i) {
            s.queue.drop_target = None;
        }
    })
    .on_payload_drop_as(move |s: &mut State, drag: &DragRow, _, _| {
        if drag.revision == revision {
            Edit::Move {
                from: drag.from,
                to: i,
            }
            .apply(s, revision, &origin);
        }
    })
}
