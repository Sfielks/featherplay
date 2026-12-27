//! What was picked last, newest first. It is kept with the account's own lists,
//! so another account never sees it, and without an account in a place that no
//! account reads. The disk is read and written in order, off the main thread.

use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::task;
use featherplay_store::{LibraryCache, LibraryList};
use featherplay_ytm::{HomeItem, SuggestedResult};

use super::{RESULTS, Rows, Status, id, publish};
use crate::State;

#[derive(Default)]
pub(super) struct Recent {
    pub(super) picks: Vec<SuggestedResult>,
    read: Read,
}

#[derive(Default, PartialEq)]
enum Read {
    #[default]
    No,
    Reading,
    Yes,
}

type Kept = Vec<(HomeItem, String)>;

impl Recent {
    pub(super) fn picks(&self) -> &[SuggestedResult] {
        &self.picks
    }

    pub(super) fn reading(&self) -> bool {
        self.read == Read::Reading
    }

    /// Behind those that were picked while it was read.
    fn merge(&mut self, kept: Kept) {
        self.read = Read::Yes;
        for (item, subtitle) in kept {
            if self.picks.iter().all(|r| id(&r.item) != id(&item)) {
                self.picks.push(SuggestedResult { item, subtitle });
            }
        }
        self.picks.truncate(RESULTS);
    }
}

fn place(s: &State) -> Option<(LibraryCache, String)> {
    let source = s.source();
    match &*source {
        // The probe leaves the listener's own files alone.
        Source::SignedOut(_) if !cfg!(feature = "probe") => {
            let paths = featherplay_store::Paths::resolve();
            Some((LibraryCache::guest(&paths), String::new()))
        }
        _ => crate::home::storage(s, &source),
    }
}

/// Later picks are kept in memory too, so this happens once.
pub(super) fn read(s: &mut State) {
    if s.quick.recent.read != Read::No {
        return;
    }
    let Some((cache, key)) = place(s) else {
        s.quick.recent.read = Read::Yes;
        return;
    };
    s.quick.recent.read = Read::Reading;
    let (source, post) = (s.source(), s.post());
    task::write_in_order(move || {
        let kept: Kept = cache.load(&key, LibraryList::Picked).unwrap_or_default();
        post.send(move |s| {
            if Arc::ptr_eq(&source, &s.source()) && s.quick.recent.reading() {
                took(s, kept);
            }
        });
    });
}

fn took(s: &mut State, mut kept: Kept) {
    let now = std::time::Instant::now();
    kept.retain_mut(|(item, _)| s.browse.saves.card(item, now));
    s.quick.recent.merge(kept);
    let waits = |session: &super::Session| session.rows.status == Status::Reading;
    if s.quick.session.as_ref().is_some_and(waits) {
        let rows = Rows::recent(&s.quick.recent);
        publish(s, rows);
    }
}

pub(super) fn add(s: &mut State, pick: SuggestedResult) {
    let recent = &mut s.quick.recent;
    recent.picks.retain(|r| id(&r.item) != id(&pick.item));
    recent.picks.insert(0, pick.clone());
    recent.picks.truncate(RESULTS);
    let Some((cache, key)) = place(s) else {
        return;
    };
    // The first read may still be pending or may have failed.
    task::write_in_order(move || {
        if let Err(e) = cache.update(&key, LibraryList::Picked, |picks: &mut Kept| {
            picks.retain(|(item, _)| id(item) != id(&pick.item));
            picks.insert(0, (pick.item, pick.subtitle));
            picks.truncate(RESULTS);
            true
        }) {
            log::warn!("saving Quick search picks: {}", e.kind());
        }
    });
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;

    #[test]
    fn picks_made_while_the_disk_is_read_come_first_and_only_once() {
        let mut s = crate::probe::start("quick-search", true).unwrap();
        let Source::Fixtures(f) = s.source().as_ref().clone() else {
            panic!()
        };
        let all = f.search_suggestions("josh").unwrap().results;
        s.quick.recent = Recent {
            picks: Vec::new(),
            read: Read::Reading,
        };
        super::super::begin(&mut s);
        let shown = |s: &State| s.quick.session.as_ref().unwrap().rows.clone();
        assert!(shown(&s).status == Status::Reading && shown(&s).count() == 0);
        add(&mut s, all[1].clone());
        let kept = [&all[0], &all[1]].map(|r| (r.item.clone(), r.subtitle.clone()));
        took(&mut s, kept.into());
        let picks: Vec<_> = shown(&s)
            .music
            .results
            .iter()
            .map(|r| r.item.clone())
            .collect();
        assert_eq!(picks, [all[1].item.clone(), all[0].item.clone()]);
        assert!(shown(&s).status == Status::Recent);
    }
}
