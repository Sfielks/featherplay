//! The Related tab plays an ordered radio starting at the selected row.
use std::collections::VecDeque;
use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{PlayingFrom, QueueAction};
use featherplay_controller::task;
use featherplay_core::model::{Track, TrackId};
use tokio::task::JoinHandle;

use super::{State, Tab, tab};

const CAPACITY: usize = 32;

#[derive(Default)]
pub(super) struct Related {
    generation: u64,
    seed: Option<TrackId>,
    task: Option<JoinHandle<()>>,
    // Keep successful radios across tab switches, skips and replays.
    recent: VecDeque<(TrackId, Vec<Track>)>,
}

impl Related {
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.seed = None;
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }

    pub(super) fn reset(&mut self) {
        self.cancel();
        self.recent.clear();
    }

    fn cached(&self, seed: &TrackId) -> Option<&[Track]> {
        self.recent
            .iter()
            .rev()
            .find(|(id, _)| id == seed)
            .map(|(_, rows)| rows.as_slice())
    }

    pub(super) fn loading(&self) -> bool {
        self.task.is_some()
    }
}

impl Drop for Related {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub(crate) fn sync(s: &mut State) {
    request(s, false);
}

// A Home card can fit the full column only after layout. Mounting the
// column shares the Related request and never asks for a full queue.
pub(crate) fn request_for_home(s: &mut State, tx: &mut rune::Tx) {
    request(s, true);
    tx.live_only();
}

fn request(s: &mut State, column: bool) {
    if s.queue.related.seed.as_ref() != s.current().map(|t| &t.id) && s.queue.related.seed.is_some()
    {
        s.queue.related.cancel();
    }
    if s.hidden || s.queue.related.seed.is_some() {
        return;
    }
    let panel = s.queue_visible();
    let short = s.page == crate::Page::Home
        && (panel || column)
        && s.player.as_ref().is_some_and(|p| p.upcoming.len() < 3);
    if !(short || panel && tab(s) == Tab::Related) {
        return;
    }
    let Some(seed) = s.current().map(|t| t.id.clone()) else {
        return;
    };
    let source = s.source();
    if !crate::menus::current(s, &source) {
        return;
    }
    let post = s.post();
    let related = &mut s.queue.related;
    // Keep failures until a deliberate retry. Player ticks must never loop requests.
    related.seed = Some(seed.clone());
    if related.cached(&seed).is_some() {
        return;
    }
    let generation = related.generation;
    related.task = Some(task::boxed_on(&s.transport.runtime, async move {
        let tracks = source.radio(&seed).await.ok();
        post.send(move |s| {
            if s.queue.related.generation != generation {
                return;
            }
            s.queue.related.task = None;
            if !Arc::ptr_eq(&source, &s.source())
                || !crate::menus::current(s, &source)
                || s.current().is_none_or(|t| t.id != seed)
            {
                return;
            }
            if let Some(mut tracks) = tracks {
                tracks.retain(|t| t.id != seed);
                let cache = &mut s.queue.related.recent;
                if cache.len() == CAPACITY {
                    cache.pop_front();
                }
                cache.push_back((seed, tracks));
            }
        });
    }));
}

pub(super) fn retry(s: &mut State) {
    if !s.queue.related.loading() && rows(s).is_none() {
        s.queue.related.cancel();
        sync(s);
    }
}

pub(crate) fn home_rows(s: &State) -> Option<&[Track]> {
    s.queue.related.cached(&s.current()?.id)
}

pub(super) fn rows(s: &State) -> Option<&[Track]> {
    if s.queue_visible() {
        if tab(s) != Tab::Related {
            return None;
        }
    } else if s.page != crate::Page::Home {
        return None;
    }
    home_rows(s)
}

pub(super) fn play(s: &mut State, start: usize, source: Arc<Source>) {
    let Some(tracks) = rows(s) else { return };
    let Some(seed) = s.current() else { return };
    if start >= tracks.len() || s.following() {
        return;
    }
    let from = PlayingFrom::named(s.tr("{} radio").replace("{}", &seed.display_title()));
    s.edit_queue(
        QueueAction::PlayFrom {
            tracks: tracks.to_vec(),
            start,
            radio: true,
            from,
        },
        source,
    );
}
