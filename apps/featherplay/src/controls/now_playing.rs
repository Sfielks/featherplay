//! What only a release's own page knows about the playing song, and the mini
//! player's round button.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use featherplay_core::model::AlbumId;
use rune::El;

use crate::ui::{Icon, Theme, face, motion, target};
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
    let task = s.transport.runtime.spawn(async move {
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

/// The mini player's round button.
pub(crate) fn transport_button(t: &Theme, id: &str, label: &str, icon: Icon, active: bool) -> El {
    let bright = active || matches!(icon, Icon::Previous | Icon::Next | Icon::Unlike);
    let ink = if bright { t.text } else { t.dim };
    let glyph = match icon {
        Icon::Unlike => {
            const POP: &[rune::Beat] = &[
                rune::Beat::new(0.).scale(0.8),
                rune::Beat::new(0.24).scale(1.).easing(motion::EASE_OUT),
            ];
            icon.element(20., ink)
                .key("liked-heart")
                .sequence(rune::Sequence::new(POP).release())
        }
        Icon::Dislike if active => {
            static FILLED: rune::Icon = rune::Icon {
                name: "bar-disliked",
                view: 24.,
                body: r#"<path fill="currentColor" d="M7.4 3.55 H16.1 V14.45 H15.9 C15.75 14.55 15.65 14.7 15.55 14.85 L12.85 20 C12.6 20.35 12.3 20.45 12 20.45 C9.9 20.45 8.45 18.3 8.8 16.1 L9.15 14.45 H5.9 C4.2 14.45 3 12.95 3.33 11.2 L4.67 5.7 C5 4.4 6.1 3.55 7.4 3.55 Z M17.1 3.55 H18.6 C19.9 3.55 20.95 4.6 20.95 5.9 V12.1 C20.95 13.4 19.9 14.45 18.6 14.45 H17.1 Z"/>"#,
            };
            rune::icon(&FILLED, 20.).color(ink)
        }
        _ => icon.element(20., ink).group_color(t.text),
    };
    let base = face(
        t,
        target(t, id, label),
        18.,
        0.96,
        (t.hover, t.overlay(0.2, 0.169)),
    )
    .size(36., 36.)
    .help(t.tooltip(label));
    if icon == Icon::Dislike {
        base.a11y_selected(active).child(glyph)
    } else if active {
        base.fill(t.selected()).a11y_selected(true).child(glyph)
    } else {
        base.child(glyph)
    }
}
