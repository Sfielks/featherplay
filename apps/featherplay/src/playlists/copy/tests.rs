use std::sync::Mutex;
use std::time::Duration;

use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

use super::*;

/// The page of a playlist with doubles in it, and an account that writes down what it gets.
fn page(book: Book) -> (Runtime<State>, Arc<Mutex<Book>>, Vec<Track>) {
    let mut s = crate::probe::start("playlist", true).unwrap();
    let book = Arc::new(Mutex::new(book));
    s.playlists.pretend = Some(book.clone());
    let songs = browse::playlist(&s).unwrap().tracks.clone();
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.1);
    rt.click("playlist-tools");
    rt.click(dialog::COPY);
    until(&mut rt, |s| asked(s).unwrap().ready() == Ready::Yes);
    (rt, book, songs)
}

fn until(rt: &mut Runtime<State>, done: impl Fn(&State) -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done(&rt.state) {
        assert!(std::time::Instant::now() < deadline, "it does not come");
        std::thread::park_timeout(Duration::from_millis(2));
        rt.frame(0.02);
    }
    rt.frame(0.1);
}

fn copied(rt: &mut Runtime<State>) -> String {
    rt.click("playlist-submit");
    until(rt, |s| s.playlists.copying.is_none());
    rt.state.said().unwrap()
}

#[test]
fn a_copy_has_the_order_that_was_chosen_and_undo_takes_it_back() {
    let _scope = HeadlessScopeGuard::enter();
    let (mut rt, book, songs) = page(Book::default());
    let name = rt.state.playlists.draft.text.clone();
    assert!(rt.state.playlists.sheet.has_place());
    rt.click("playlist-order-1");
    let said = copied(&mut rt);
    let n = songs.len();
    assert_eq!(said, format!("{name}: In your library, {n} songs"));
    let back: Vec<_> = songs.iter().rev().map(|song| song.id.clone()).collect();
    let made = (name.clone(), PlaylistPrivacy::Private, back);
    assert_eq!(book.lock().unwrap().made, [made]);
    let new = PlaylistId("PLcopy1".into());
    assert!(rt.state.playlists.created.contains(&new));
    rt.frame(0.5);
    rt.click("notice-act");
    until(&mut rt, |s| !s.playlists.created.contains(&new));
    let said = rt.state.said().unwrap();
    assert_eq!(said, format!("{name}: Removed from your library"));
}

/// The number is the one that the playlist has, and a lost answer makes no second one.
#[test]
fn what_did_not_go_well_is_said() {
    let _scope = HeadlessScopeGuard::enter();
    let (mut rt, _, songs) = page(Book {
        dead: vec![0, 2],
        ..Book::default()
    });
    let n = songs.len();
    let said = copied(&mut rt);
    let end = format!("In your library, {} of {n} songs", n - 2);
    assert!(said.ends_with(&end), "{said}");
    let (mut rt, book, _) = page(Book {
        loses: Some(1),
        ..Book::default()
    });
    let said = copied(&mut rt);
    assert!(said.contains("No answer came"), "{said}");
    assert_eq!(book.lock().unwrap().writes, 1);
}

/// What can't be copied is said before, and a list that did not come whole is not copied.
#[test]
fn a_list_that_is_cut_or_did_not_come_is_told_before_the_copy() {
    let _scope = HeadlessScopeGuard::enter();
    let (mut rt, book, _) = page(Book::default());
    let mut says = |change: fn(&mut Copy)| {
        rt.update(move |s, _| change(asked_mut(s).unwrap()));
        rt.frame(0.1);
        let note = asked(&rt.state).unwrap().note().1;
        assert!(rt.find_by_role("status", &note).is_ok(), "{note}");
        rt.click("playlist-submit");
        (note, dialog_open(&rt.state))
    };
    let (note, stays) = says(|copy| copy.songs = Songs::Come(1200));
    assert_eq!((note.as_str(), stays), ("Reading the songs… 1,200", true));
    // The button reads it again.
    let (note, stays) = says(|copy| copy.songs = Songs::Failed);
    let failed = "Couldn't read all of the playlist.";
    assert_eq!((note.as_str(), stays), (failed, true));
    until(&mut rt, |s| asked(s).unwrap().ready() == Ready::Yes);
    let mut says = |change: fn(&mut Playlist)| {
        rt.update(move |s, _| {
            let Songs::Whole(p) = &mut asked_mut(s).unwrap().songs else {
                panic!("it is not read");
            };
            change(p);
        });
        asked(&rt.state).unwrap().note().1
    };
    let gone = says(|p| p.gone = 3);
    assert_eq!(gone, "3 songs no longer play. They are left out.");
    let cut = says(|p| {
        let song = p.tracks[0].clone();
        p.tracks.resize(4997, song);
        (p.pages, p.summary.count) = (50, Some(7240));
    });
    assert_eq!(cut, "Only the first 5,000 of 7,240 songs can be copied.");
    assert_eq!(book.lock().unwrap().writes, 0);
}
