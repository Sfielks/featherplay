//! What a hand brings from a page, over Up next and its button.
use std::cell::RefCell;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{Action, Change, QueueAction};
use featherplay_core::model::{Track, TrackId};
use featherplay_core::queue::EntryId;
use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

use super::ROW;
use crate::{State, probe, shell};

struct Desk {
    rt: Runtime<State>,
    _scope: HeadlessScopeGuard,
}

impl Desk {
    /// A page beside Up next, which has the songs of a radio.
    fn new(page: &str, open: bool) -> Self {
        let scope = HeadlessScopeGuard::enter();
        let mut state = probe::start(page, true).unwrap();
        // Nothing is to come but these.
        crate::preferences::save(&mut state, Change::Autoplay(false));
        let source = state.source();
        let Source::Fixtures(fixtures) = &*source else {
            unreachable!()
        };
        let songs = fixtures.radio().unwrap();
        let n = songs.len();
        assert!(state.play_tracks(songs, 0, state.source()));
        let ready = |s: &State| Ok(s.player.as_ref().is_some_and(|p| p.upcoming.len() + 1 == n));
        probe::wait(&mut state, ready).unwrap();
        // They end after 10 s, and a slow run takes longer than that.
        state.send(Action::Toggle);
        probe::wait(&mut state, |s| Ok(!s.player.as_ref().unwrap().playing)).unwrap();
        state.settings.queue_open = open;
        let mut rt = shell::app(state).headless_runtime((1280., 900.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        let mut d = Self { rt, _scope: scope };
        d.settle();
        d
    }

    fn settle(&mut self) {
        self.rt.update(|_, _| {});
        self.rt.frame(0.15);
        self.rt.frame(0.15);
    }

    fn coming(&self) -> (Vec<EntryId>, Vec<TrackId>) {
        let coming = &self.rt.state.player.as_ref().unwrap().upcoming;
        let songs = coming.iter().map(|t: &Track| t.id.clone());
        (coming.ids().to_vec(), songs.collect())
    }

    fn until(&mut self, ready: impl Fn(&State) -> bool) {
        probe::wait(&mut self.rt.state, |s| Ok(ready(s))).unwrap();
        self.settle();
    }

    fn answered(&mut self) {
        self.until(|s| s.player.as_ref().unwrap().queue.answered == s.queue.asked);
    }

    fn middle(&self, key: &str) -> (f32, f32) {
        let [x, y, w, h] = self.rt.presented(key).unwrap().0;
        (x + w * 0.5, y + h * 0.5)
    }

    fn top(&self, row: usize) -> f32 {
        self.rt.presented(&format!("upcoming-{row}")).unwrap().0[1]
    }

    /// Takes hold of this and holds it there.
    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.rt.pointer_down(from.0, from.1);
        self.rt.pointer_move(from.0 + 12., from.1);
        self.rt.frame(1. / 60.);
        self.over(to);
    }

    fn over(&mut self, to: (f32, f32)) {
        self.rt.pointer_move(to.0, to.1);
        self.rt.frame(0.1);
        self.rt.frame(0.1);
    }

    fn let_go(&mut self, at: (f32, f32)) {
        self.rt.pointer_up(at.0, at.1);
        self.rt.frame(0.1);
    }

    fn said(&mut self) -> Option<String> {
        self.settle();
        self.settle();
        let all = self.rt.elements();
        let said = all.iter().find(|e| e.key.as_deref() == Some("said"));
        said.and_then(|e| e.label.as_ref().map(|label| label.to_string()))
    }

    /// The first song of the playlist, where a hand takes it.
    fn song(&self) -> (f32, f32) {
        let ([left, ..], _) = self.rt.presented("playlist-pick-0").unwrap();
        (left + 100., self.middle("playlist-pick-0").1)
    }
}

/// The rows make room where the song is over them. It goes there and nowhere
/// else, and Undo takes it out again.
#[test]
fn a_song_goes_between_the_two_it_was_let_go_between() {
    let mut d = Desk::new("playlist", true);
    let (ids, songs) = d.coming();
    let rest = [1, 2, 3].map(|i| d.top(i));
    assert!(d.rt.presented("remove-2").is_some());
    let (from, to) = (d.song(), d.middle("upcoming-2"));
    d.drag(from, to);
    let now = [1, 2, 3].map(|i| d.top(i));
    assert_eq!(now, [rest[0], rest[1] + ROW, rest[2] + ROW]);
    // The row under it offers nothing: the pointer is there for the drop.
    assert!(d.rt.presented("remove-2").is_none());
    // Beside the list there is no room for it.
    d.over((from.0, from.1 + 8.));
    assert_eq!([1, 2, 3].map(|i| d.top(i)), rest);
    d.over(to);
    d.let_go(to);
    d.until(|s| s.player.as_ref().unwrap().upcoming.len() > ids.len());
    let (new, titles) = d.coming();
    assert_eq!(new.len(), ids.len() + 1);
    assert_eq!((&new[..2], &new[3..]), (&ids[..2], &ids[2..]));
    let first = crate::browse::playlist(&d.rt.state).unwrap().tracks[0]
        .id
        .clone();
    assert_eq!(titles[2], first);
    assert!(d.said().unwrap().contains("Added to queue"));
    d.rt.click("said-act");
    d.until(|s| s.player.as_ref().unwrap().upcoming.len() == ids.len());
    assert_eq!(d.coming(), (ids, songs));
}

/// The hand rests while the list becomes another one. The place is the one
/// between the songs, and not the one on the screen.
#[test]
fn the_place_goes_with_its_songs_or_there_is_none() {
    for gone in [false, true] {
        let mut d = Desk::new("playlist", true);
        let (ids, _) = d.coming();
        let to = d.middle("upcoming-2");
        d.drag(d.song(), to);
        let edit = if gone {
            // Both of its neighbours.
            QueueAction::Remove(ids[1..3].to_vec())
        } else {
            QueueAction::PlayNextUpcoming(vec![ids[4]])
        };
        let source = d.rt.state.source();
        assert!(d.rt.state.edit_queue(edit, source));
        d.answered();
        let (now, _) = d.coming();
        let apart = |d: &Desk, i: usize| d.top(i + 1) - d.top(i);
        assert_eq!((1..now.len()).any(|i| apart(&d, i - 1) > ROW), !gone);
        d.let_go(to);
        if gone {
            assert!(d.said().unwrap().contains("Nothing was added"));
            assert_eq!(d.coming().0, now);
            continue;
        }
        d.until(|s| s.player.as_ref().unwrap().upcoming.len() > now.len());
        let (new, _) = d.coming();
        let at = new.iter().position(|id| *id == ids[2]).unwrap();
        assert_eq!((new[at - 2], at), (ids[1], 4));
        assert!(!ids.contains(&new[at - 1]));
    }
}

/// Cards bring all their songs, in their order. On the button they go to the
/// end, whether Up next is open or not.
#[test]
fn picked_cards_go_to_the_end_by_the_button() {
    let mut d = Desk::new("library", false);
    d.rt.click("library-albums");
    d.until(|s| crate::browse::perf_ready(s) == Ok(true));
    let cards = d.rt.elements();
    let keys = cards.iter().filter_map(|e| e.key.as_deref());
    let keys: Vec<_> = keys
        .filter(|key| key.starts_with("card-demo-"))
        .take(2)
        .collect();
    let keys: Vec<_> = keys.into_iter().map(str::to_owned).collect();
    d.rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::CTRL));
    for key in &keys {
        d.rt.click(key);
    }
    d.rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods::NONE));
    d.settle();
    let (ids, _) = d.coming();
    let to = d.middle("queue");
    let sent = RefCell::new(d.rt.state.transport.capture_actions());
    d.drag(d.middle(&keys[1]), to);
    d.let_go(to);
    let taken = RefCell::new(None);
    crate::browse::tests::wait_for(&mut d.rt, "the songs of both", |_| {
        while let Ok(action) = sent.borrow_mut().try_recv() {
            if matches!(&action, Action::QueueFrom(QueueAction::Insert { .. }, ..)) {
                taken.replace(Some(action));
            }
        }
        taken.borrow().is_some()
    });
    d.rt.state.transport.restore_actions();
    let action = taken.into_inner().unwrap();
    let Action::QueueFrom(QueueAction::Insert { tracks, gap }, ..) = &action else {
        unreachable!()
    };
    assert_eq!(*gap, None);
    let albums: std::collections::HashSet<_> = tracks
        .iter()
        .map(|t| t.album.as_ref().map(|a| &a.title))
        .collect();
    assert_eq!(albums.len(), 2, "only one of the cards came");
    let want: Vec<_> = tracks.iter().map(|t| t.id.clone()).collect();
    d.rt.state.send(action);
    d.until(|s| s.player.as_ref().unwrap().upcoming.len() > ids.len());
    let (new, songs) = d.coming();
    assert_eq!(
        (&new[..ids.len()], &songs[ids.len()..]),
        (&ids[..], &want[..])
    );
    assert!(d.said().is_some() && d.rt.find("said-act").is_some());
}
