//! Every song of Up next is one entry, also beside a copy of itself. What is
//! picked, focused, dragged or removed is that one, whatever the list does.
use featherplay_controller::controller::Action;
use featherplay_core::model::TrackId;
use rune::{Env, Key, KeyEvent, Mods, Runtime, tooling::HeadlessScopeGuard};

use crate::{State, probe, shell};

struct Desk {
    rt: Runtime<State>,
    _scope: HeadlessScopeGuard,
}

impl Desk {
    fn new() -> Self {
        let scope = HeadlessScopeGuard::enter();
        let state = probe::start("queue", true).unwrap();
        let mut rt = shell::app(state).headless_runtime((1100., 760.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt.frame(0.15);
        Self { rt, _scope: scope }
    }

    fn ids(&self) -> Vec<TrackId> {
        let coming = &self.rt.state.player.as_ref().unwrap().upcoming;
        coming.iter().map(|t| t.id.clone()).collect()
    }

    /// Until the list is another one than this.
    fn changed(&mut self, was: &[TrackId]) {
        let ids = |s: &State| -> Vec<_> {
            let coming = &s.player.as_ref().unwrap().upcoming;
            coming.iter().map(|t| t.id.clone()).collect()
        };
        probe::wait(&mut self.rt.state, |s| Ok(ids(s) != was)).unwrap();
        self.settle();
    }

    fn settle(&mut self) {
        self.rt.update(|_, _| {});
        self.rt.frame(0.15);
        self.rt.frame(0.15);
    }

    fn press(&mut self, key: Key, mods: Mods) {
        let event = KeyEvent { key, mods };
        self.rt.key(event.clone());
        self.rt.key_up(event);
        self.rt.frame(0.15);
    }

    fn focus(&mut self, i: usize) {
        self.rt
            .update(move |_, tx| tx.focus(format!("upcoming-{i}"), true));
        self.rt.frame(0.15);
    }

    fn pick(&mut self, rows: &[usize]) {
        for &i in rows {
            self.focus(i);
            self.press(Key::Text(" ".into()), Mods::NONE);
        }
    }

    /// The rows that say they are picked.
    fn picked(&self) -> Vec<usize> {
        fn look(node: &rune::rune_json::Value, out: &mut Vec<usize>) {
            let states = node["states"].as_array();
            let on = states.is_some_and(|all| all.iter().any(|s| s.as_str() == Some("selected")));
            let key = node["key"]
                .as_str()
                .and_then(|k| k.strip_prefix("upcoming-"));
            out.extend(key.filter(|_| on).and_then(|i| i.parse::<usize>().ok()));
            for child in node["children"].as_array().into_iter().flatten() {
                look(child, out);
            }
        }
        let mut out = Vec::new();
        look(&self.rt.accessibility_json(), &mut out);
        out
    }
}

/// The two are the same recording, so only which one it is tells them apart.
#[test]
fn a_copy_does_not_take_over_the_pick_of_the_one_that_was_removed() {
    let mut d = Desk::new();
    let was = d.ids();
    let song = d.rt.state.player.as_ref().unwrap().upcoming[0].clone();
    d.rt.state.send(Action::PlayNext(song));
    d.changed(&was);
    let was = d.ids();
    assert_eq!(was[0], was[1]);
    d.pick(&[0]);
    assert_eq!(d.picked(), [0]);
    d.rt.click("picks-remove");
    d.changed(&was);
    assert_eq!(d.ids(), was[1..]);
    assert!(d.picked().is_empty(), "the copy is picked now");
}

#[test]
fn an_edit_that_changed_nothing_has_no_part_in_the_next_one() {
    let mut d = Desk::new();
    // It is first already, so the list stays as it is.
    d.pick(&[0]);
    d.rt.click("picks-next");
    std::thread::sleep(std::time::Duration::from_millis(100));
    d.settle();
    d.press(Key::Escape, Mods::NONE);
    d.pick(&[2]);
    let was = d.ids();
    d.focus(1);
    d.press(Key::ContextMenu, Mods::NONE);
    d.rt.click("song-down");
    d.changed(&was);
    assert_eq!(d.ids()[1], was[2]);
    assert_eq!(d.picked(), [1]);
}

#[test]
fn picks_stay_on_their_songs_when_another_one_goes_to_the_front() {
    let mut d = Desk::new();
    d.pick(&[0, 2]);
    assert_eq!(d.picked(), [0, 2]);
    let was = d.ids();
    let (x, y) = d.rt.find("upcoming-3").unwrap();
    d.rt.pointer_move(x, y);
    d.rt.frame(0.15);
    d.rt.click("play-next-3");
    d.changed(&was);
    assert_eq!(d.picked(), [1, 3]);
}

#[test]
fn the_focus_returns_from_a_menu_to_its_song_and_delete_removes_that_one() {
    let mut d = Desk::new();
    let was = d.ids();
    d.focus(1);
    d.press(Key::ContextMenu, Mods::NONE);
    assert!(d.rt.find("song-next").is_some());
    d.rt.state.send(Action::Next);
    d.changed(&was);
    d.press(Key::Escape, Mods::NONE);
    d.rt.frame(0.15);
    assert_eq!(d.rt.presented_focus_key(), Some("upcoming-0"));
    d.press(Key::Delete, Mods::NONE);
    d.changed(&was[1..]);
    assert_eq!(d.ids(), was[2..], "another song was removed");
}

#[test]
fn a_drag_moves_what_it_took_hold_of() {
    let mut d = Desk::new();
    d.pick(&[0, 1]);
    d.focus(0);
    let was = d.ids();
    let at = |d: &Desk, i: usize| d.rt.find(&format!("upcoming-{i}")).unwrap();
    let ((x, from), (_, to)) = (at(&d, 0), at(&d, 3));
    d.rt.pointer_down(x, from);
    d.rt.pointer_move(x, from + 8.);
    d.rt.frame(0.1);
    d.rt.pointer_move(x, to);
    d.rt.frame(0.1);
    d.press(
        Key::Text("a".into()),
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );
    d.rt.pointer_up(x, to);
    d.rt.frame(0.1);
    d.changed(&was);
    let moved = [2, 3, 0, 1].map(|i: usize| was[i].clone());
    assert_eq!(d.ids()[..4], moved);
}

/// Windows sends moves without a movement too.
#[test]
fn a_second_click_does_not_remove_the_song_that_came_under_the_pointer() {
    let mut d = Desk::new();
    let was = d.ids();
    let (x, y) = d.rt.find("upcoming-1").unwrap();
    d.rt.pointer_move(x, y);
    d.rt.frame(0.15);
    let (x, y) = d.rt.find("remove-1").unwrap();
    let click = |d: &mut Desk, x: f32| {
        d.rt.pointer_move(x, y);
        d.rt.frame(0.15);
        d.rt.pointer_down(x, y);
        d.rt.pointer_up(x, y);
        d.rt.frame(0.15);
    };
    click(&mut d, x);
    d.changed(&was);
    let left = d.ids();
    assert_eq!(left.len(), was.len() - 1);
    click(&mut d, x);
    std::thread::sleep(std::time::Duration::from_millis(100));
    probe::wait(&mut d.rt.state, |_| Ok(true)).unwrap();
    d.settle();
    assert_eq!(d.ids(), left, "the next song went too");
    // Once the pointer has moved it is meant.
    click(&mut d, x + 2.);
    d.changed(&left);
    assert_eq!(d.ids().len(), left.len() - 1);
}
