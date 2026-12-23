//! Up next shares the controller's tracks. Previously played is a bounded
//! record of audible starts, independent of selections and restored queues.
use std::cell::OnceCell;
use std::collections::VecDeque;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{
    PlayerState, QueueAction, TogetherPhase, TogetherView, UiEvent,
};
use featherplay_core::model::Track;

use crate::State;

mod mark;
pub(crate) use mark::cover_mark;
mod panel;
mod picks;
pub(crate) use picks::let_go;
mod related;
mod room;
mod song;
mod tabs;
mod travel;
#[cfg(all(test, feature = "probe"))]
pub(crate) use panel::ROW;
pub(crate) use panel::{Room, view};
pub(crate) use related::{home_rows, request_for_home, sync};
pub(crate) use song::Song;
pub(crate) use travel::{ends, parts, scrolled};
#[cfg(test)]
mod tests;

const LIMIT: usize = 50;

#[derive(Default)]
pub(crate) struct Queue {
    pub(crate) revision: u64,
    previous: Previous,
    login: Option<u64>,
    dragging: Option<usize>,
    picks: picks::Picks,
    making: room::Making,
    tab: Tab,
    tabs: OnceCell<tabs::Motion>,
    mark: mark::Mark,
    related: related::Related,
    travel: travel::Travel,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    UpNext,
    Related,
    Lyrics,
}

fn tab(s: &State) -> Tab {
    if s.queue.tab == Tab::Lyrics && (!s.settings.lyrics || crate::lyrics::showing(s)) {
        Tab::UpNext
    } else {
        s.queue.tab
    }
}

pub(crate) fn side_lyrics(s: &State) -> bool {
    !s.hidden && s.queue_visible() && tab(s) == Tab::Lyrics
}

pub(crate) fn dragging(s: &State) -> bool {
    s.queue.dragging.is_some()
}

pub(crate) fn poll(s: &mut State, tx: &mut rune::Tx) {
    let visible = !s.hidden
        && s.queue_visible()
        && !crate::lyrics::immersive(s)
        && !crate::account::pending(s);
    tabs::poll(s, tx, visible);
    mark::poll(s, tx);
    let listed = visible && tab(s) == Tab::UpNext;
    picks::poll(s, tx, listed);
    room::poll(s, tx, listed);
    travel::poll(s, tx, visible);
}

fn select(s: &mut State, tab: Tab) {
    s.queue.tab = tab;
    s.queue.dragging = None;
    sync(s);
    crate::lyrics::sync(s);
}

pub(crate) fn open_source(s: &mut State) {
    let Some(player) = &s.player else { return };
    if let Some(place) = player.queue.playing_from.page.clone() {
        if crate::menus::current(s, &s.source()) {
            crate::browse::open_place(s, place);
        }
    } else {
        // Radio and Autoplay have no page of their own.
        select(s, Tab::UpNext);
        if !s.queue_visible() {
            s.toggle_queue();
        }
    }
}

#[derive(Default)]
struct Previous {
    last: Option<Track>,
    tracks: VecDeque<Track>,
    expanded: bool,
    revision: u64,
}

impl Previous {
    fn started(&mut self, track: Track) {
        let Some(old) = self.last.replace(track) else {
            return;
        };
        if self.tracks.len() == LIMIT {
            self.tracks.pop_front();
        }
        self.tracks.push_back(old);
        self.revision = self.revision.wrapping_add(1);
    }

    fn refresh(&mut self, current: &Track) {
        // Room artwork and credits can arrive late. A player snapshot can
        // also carry an optimistic rating, which must not survive rejection.
        if let Some(last) = &mut self.last
            && last.id == current.id
        {
            let confirmed = last.like;
            last.clone_from(current);
            last.like = confirmed;
        }
    }

    fn toggle(&mut self, revision: u64) {
        if self.revision == revision && !self.tracks.is_empty() {
            self.expanded = !self.expanded;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    fn fold(&mut self) {
        if self.expanded {
            self.toggle(self.revision);
        }
    }

    fn shown(&self, index: usize, revision: u64) -> Option<&Track> {
        if self.expanded && self.revision == revision {
            self.tracks.get(index)
        } else {
            None
        }
    }
}

impl Queue {
    /// The coming songs are others. All but one stretch is as it was.
    fn listed(&mut self, before: Option<&PlayerState>, next: &PlayerState) {
        let old = before.map_or(&[][..], |p| &p.upcoming);
        let new = &next.upcoming[..];
        let same = |(a, b): &(&Track, &Track)| a.id == b.id;
        let start = old.iter().zip(new).take_while(same).count();
        if start == old.len() && start == new.len() {
            // Only what is said about them. An edit is still on its way.
            return;
        }
        let most = old.len().min(new.len()) - start;
        let ends = old.iter().rev().zip(new.iter().rev());
        let kept = ends.take(most).take_while(same).count();
        let end = old.len() - kept;
        let moved = self.picks.follow(old, new, start, end);
        let heads = |player| panel::heads(player);
        let was = moved.as_ref().and(before).map(heads).unwrap_or_default();
        let is = moved.as_ref().map(|_| heads(next)).unwrap_or_default();
        self.making.landed(moved.as_ref(), &was, &is);
        self.making.changed(start, old, end, new.len() - kept);
    }

    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.dragging = None;
        self.making.release();
    }

    fn forget(&mut self) {
        self.changed();
        self.previous = Previous {
            revision: self.previous.revision.wrapping_add(1),
            ..Default::default()
        };
    }

    fn account(&mut self, login: Option<u64>) {
        // A reconnect can pick up credentials changed by another process.
        if login.is_none() || self.login != login {
            self.forget();
        }
        self.login = login;
    }

    fn room(&mut self, old: Option<&TogetherView>, new: Option<&TogetherView>) {
        if owner(old) != owner(new) {
            self.forget();
        }
    }

    fn observe(&mut self, event: &UiEvent) {
        match event {
            UiEvent::TrackStarted(track) => self.previous.started((**track).clone()),
            UiEvent::RatingResult(id, Some(status))
            | UiEvent::AlbumRating {
                id,
                result: Ok(status),
                ..
            } => {
                let p = &mut self.previous;
                for track in p.last.iter_mut().chain(&mut p.tracks) {
                    if track.id == *id {
                        track.like = *status;
                    }
                }
            }
            UiEvent::AskIdentity | UiEvent::Identity(_) => self.forget(),
            _ => {}
        }
    }
}

// Pausing locally or reconnecting leaves the host in charge. A host
// keeps their own history, and a guest regains a local queue on loss.
fn owner(room: Option<&TogetherView>) -> Option<&str> {
    room.filter(|v| !v.host && v.phase != TogetherPhase::Lost)
        .map(|v| v.code.as_deref().unwrap_or_default())
}

pub(crate) fn event(s: &mut State, event: &UiEvent) {
    if matches!(
        event,
        UiEvent::Account { .. }
            | UiEvent::AskIdentity
            | UiEvent::Identity(_)
            | UiEvent::Unreachable
    ) {
        s.queue.related.reset();
    }
    match event {
        UiEvent::Together(next) => {
            s.queue.room(s.rooms.view.as_deref(), next.as_deref());
        }
        UiEvent::Account { signed_in } => {
            let login = match s.source().as_ref() {
                Source::Live(api) if *signed_in => Some(api.session_number()),
                _ => None,
            };
            s.queue.account(login);
        }
        UiEvent::Player(next) => {
            let old = s.player.as_deref();
            if old.is_none_or(|p| {
                p.upcoming != next.upcoming
                    || p.current.as_ref().map(|t| &t.id) != next.current.as_ref().map(|t| &t.id)
                    || p.queue != next.queue
            }) {
                s.queue.listed(old, next);
                s.queue.changed();
            }
            if next.audible
                && let Some(track) = &next.current
                && old.and_then(|p| p.current.as_ref()) != Some(track)
            {
                s.queue.previous.refresh(track);
            }
        }
        _ => s.queue.observe(event),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Play(usize),
    Next(usize),
    Remove(usize),
    Move { from: usize, to: usize },
    Clear,
}

impl Edit {
    fn resolve(self, shown: u64, current: u64, len: usize, guest: bool) -> Option<QueueAction> {
        if guest || shown != current {
            return None;
        }
        Some(match self {
            Self::Play(i) if i < len => QueueAction::SkipTo(i),
            Self::Next(i) if i < len => QueueAction::PlayNextUpcoming(vec![i]),
            Self::Remove(i) if i < len => QueueAction::Remove(vec![i]),
            Self::Move { from, to } if from < len && to < len && from != to => QueueAction::Move {
                from: vec![from],
                to,
            },
            Self::Clear if len > 0 => QueueAction::Clear,
            _ => return None,
        })
    }

    pub(crate) fn apply(self, s: &mut State, revision: u64, source: &Arc<Source>) {
        let Some(player) = &s.player else { return };
        if let Some(action) = self.resolve(
            revision,
            s.queue.revision,
            player.upcoming.len(),
            s.following(),
        ) {
            // The controller also checks the displayed SharedTracks against
            // its own queue, covering a second edit before the first reply.
            s.edit_queue(action, source.clone());
        }
    }
}
