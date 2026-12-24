//! What only a release's own page knows about the playing song.

use featherplay_controller::task;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use featherplay_core::model::AlbumId;

use crate::{State, menus};

#[derive(Default)]
struct Release {
    year: Option<String>,
    single: bool,
}

#[derive(Default)]
pub(super) struct Releases {
    known: HashMap<AlbumId, Release>,
    order: VecDeque<AlbumId>,
    pending: Option<Lookup>,
}

struct Lookup {
    id: Arc<AlbumId>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Lookup {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Only the release page knows the year and whether a self-titled song is
/// a single. Keep one read in flight and remember misses for this session.
pub(super) fn poll(s: &mut State) {
    if !s.page.is_stage() || !super::visible(s) {
        s.controls.releases.pending = None;
        return;
    }
    let Some(album) = s
        .current()
        .and_then(|t| t.album.as_ref())
        .filter(|a| !a.id.0.is_empty())
    else {
        s.controls.releases.pending = None;
        return;
    };
    let cache = &s.controls.releases;
    if cache.pending.as_ref().is_some_and(|p| *p.id == album.id) {
        return;
    }
    if cache.known.contains_key(&album.id) {
        s.controls.releases.pending = None;
        return;
    }
    let source = s.source();
    if !menus::current(s, &source) {
        s.controls.releases.pending = None;
        return;
    }
    let id = Arc::new(album.id.clone());
    let request = id.clone();
    let post = s.post();
    let task = task::boxed_on(&s.transport.runtime, async move {
        let release = source
            .album(&request)
            .await
            .map(|a| Release {
                year: a.summary.year,
                single: a.summary.single,
            })
            .unwrap_or_default();
        post.send(move |s| {
            // An aborted task may already have posted its result, even if a
            // new account is now listening to the very same record.
            if !s
                .controls
                .releases
                .pending
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(&p.id, &request))
            {
                return;
            }
            s.controls.releases.pending = None;
            if !menus::current(s, &source) {
                return;
            }
            let cache = &mut s.controls.releases;
            if cache.order.len() >= 512
                && let Some(old) = cache.order.pop_front()
            {
                cache.known.remove(&old);
            }
            cache.order.push_back((*request).clone());
            cache.known.insert((*request).clone(), release);
        });
    });
    s.controls.releases.pending = Some(Lookup { id, task });
}

/// The year of a release, and whether it is a single.
pub(crate) fn release<'a>(s: &'a State, id: &AlbumId) -> Option<(Option<&'a str>, bool)> {
    let release = s.controls.releases.known.get(id)?;
    Some((release.year.as_deref(), release.single))
}
