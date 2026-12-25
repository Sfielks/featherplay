use std::path::Path;
use std::sync::Mutex;

use featherplay_controller::controller::Aside;
use featherplay_core::model::TrackId;
use rune::tooling::HeadlessScopeGuard;
use rune::{Env, Runtime};

use featherplay_ytm::PlaylistPrivacy;

use featherplay_controller::playlist_import::{Found, Offer, State as Answer};

use super::*;
use crate::playlists::copy::Book;

type Shared = Arc<Mutex<Book>>;

/// The library, an account that writes down what it gets, and where imports are kept.
fn library(book: Book, folder: &Path) -> (Runtime<State>, Shared) {
    let mut s = crate::probe::start("library", true).unwrap();
    let book = Arc::new(Mutex::new(book));
    s.playlists.pretend = Some(book.clone());
    s.imports.folder = Some(folder.to_owned());
    s.imports.loaded = false;
    load(&mut s);
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.1);
    (rt, book)
}

fn until(rt: &mut Runtime<State>, done: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(&rt.state) {
        assert!(Instant::now() < deadline, "it does not come");
        std::thread::park_timeout(Duration::from_millis(2));
        rt.frame(0.02);
    }
    rt.frame(0.1);
}

fn stands(s: &State) -> Option<Stand> {
    s.imports.shown().map(|(job, at)| stand(s, job, at))
}

fn songs(s: &State) -> Vec<featherplay_core::model::Track> {
    let source = s.source();
    let featherplay_controller::catalog::Source::Fixtures(fixtures) = &*source else {
        panic!("a real catalogue");
    };
    fixtures.radio().unwrap()
}

/// Only the search is a pretended one: the file, its import and the playlist are real.
#[test]
fn a_file_becomes_a_playlist_with_the_songs_a_person_chose() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let (mut rt, book) = library(Book::default(), folder.path());
    let tracks = songs(&rt.state);
    let file = folder.path().join("Night drives.csv");
    let rows: String = tracks[..4]
        .iter()
        .map(|t| format!("\"{}\",\"{}\"\n", t.title, crate::controls::artists(t)))
        .collect();
    std::fs::write(&file, format!("Title,Artist\n{rows}")).unwrap();
    rt.update(move |s, _| take(s, file));
    until(&mut rt, |s| s.imports.shown().is_some());
    // The first is sure, the next two are doubtful, and the last one is nowhere.
    let offer = |i: usize| Offer::from(tracks[i].clone());
    let answers = [
        Found::Sure(tracks[0].clone()),
        Found::Doubtful(vec![offer(1), offer(4)]),
        Found::Doubtful(vec![offer(2), offer(5)]),
        Found::Missing,
    ];
    rt.update(move |s, tx| {
        stop(s);
        // The search may have looked for the first one already.
        for item in &mut s.imports.jobs[0].lists[0].songs {
            item.state = Answer::Waits;
        }
        let number = s.imports.next_number();
        let id = s.imports.jobs[0].id;
        let never = s.transport.runtime.spawn(std::future::pending::<()>());
        s.imports.run = Some(Run {
            job: id,
            list: 0,
            number,
            rests: None,
            task: never.abort_handle(),
        });
        for (at, found) in answers.into_iter().enumerate() {
            came(s, number, Step::Found(at, found));
        }
        ended(s, number, Ok(()));
        tx.request_poll();
    });
    rt.frame(0.1);
    assert_eq!(stands(&rt.state), Some(Stand::Done));

    // "To check" opens the first one. A figure answers it, and the next one opens.
    rt.click("import-tab-1");
    rt.frame(0.1);
    assert_eq!(rt.state.imports.page.open(), Some(1));
    rt.key(rune::KeyEvent::from(rune::Key::Text("2".into())));
    until(&mut rt, |s| s.imports.page.open() == Some(2));
    rt.key(rune::KeyEvent::from(rune::Key::Text("1".into())));
    until(&mut rt, |s| s.imports.page.open().is_none());

    rt.click("import-create");
    rt.frame(0.1);
    rt.click("playlist-submit");
    until(&mut rt, |s| stands(s) == Some(Stand::Written));
    let made = book.lock().unwrap().made.clone();
    let wanted: Vec<TrackId> = [0, 4, 2].map(|i| tracks[i].id.clone()).into();
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].0.as_str(), &made[0].2), ("Night drives", &wanted));
    // Undo takes the playlist back, and not the answers.
    rt.click("notice-act");
    until(&mut rt, |s| stands(s) == Some(Stand::Done));
    assert_eq!(rt.state.imports.wish().unwrap().counts().ready, 3);
}

#[test]
fn only_the_chosen_playlists_of_a_file_are_imported() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let (mut rt, _) = library(Book::default(), folder.path());
    rt.update(|s, tx| preview(s, "which", tx).unwrap());
    rt.frame(0.1);
    rt.click("import-which-1");
    rt.frame(0.1);
    rt.click("import-which-2");
    rt.frame(0.1);
    rt.click("import-which-go");
    rt.frame(0.1);
    let names = rt.state.imports.jobs[0].lists.iter().map(|list| &list.name);
    assert_eq!(names.collect::<Vec<_>>(), ["Night drives", "Gym"]);
}

/// Without an answer nobody knows whether there is a playlist, also after the app was closed.
#[test]
fn a_lost_answer_is_still_lost_the_next_time_and_makes_no_second_playlist() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let loses = Book {
        loses: Some(1),
        ..Book::default()
    };
    let (mut rt, book) = library(loses, folder.path());
    rt.update(|s, tx| preview(s, "done", tx).unwrap());
    rt.frame(0.1);
    rt.click("import-create");
    rt.frame(0.1);
    rt.click("playlist-submit");
    until(&mut rt, |s| stands(s) == Some(Stand::Lost));
    assert_eq!(book.lock().unwrap().writes, 1);
    let runtime = rt.state.transport.runtime.clone();
    assert!(runtime.block_on(task::writes_done(Duration::from_secs(10))));
    drop(rt);

    let (mut rt, book) = library(Book::default(), folder.path());
    until(&mut rt, |s| !s.imports.jobs.is_empty());
    rt.click("library-import-7");
    rt.frame(0.1);
    assert_eq!(stands(&rt.state), Some(Stand::Lost));
    assert!(rt.presented("import-create").is_none());
    // Only a person can say that it isn't there.
    rt.click("import-not-there");
    rt.frame(0.1);
    assert_eq!(stands(&rt.state), Some(Stand::Done));
    assert_eq!(book.lock().unwrap().writes, 0);
}

/// Another account can sign in between any two steps, also without the app being told. What
/// belongs to the first one is only shown there, and nothing of it is written.
#[test]
fn an_import_goes_on_only_in_its_own_account() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let to_check = |s: &State| s.imports.wish().unwrap().counts().check;
    let mine = Book {
        whose: "me".into(),
        ..Book::default()
    };
    let (mut rt, book) = library(mine, folder.path());
    rt.update(|s, tx| preview(s, "many", tx).unwrap());
    until(&mut rt, |s| s.imports.jobs[0].owner.is_some());
    let before = to_check(&rt.state);
    book.lock().unwrap().whose = "you".into();
    rt.click("import-create");
    rt.frame(0.1);
    rt.click("playlist-submit");
    until(&mut rt, |s| s.imports.writes.is_none());
    assert_eq!(stands(&rt.state), Some(Stand::Other));
    assert!(rt.presented("import-create").is_none() && rt.presented("import-away").is_some());

    // What was to make itself waits for its own account too.
    rt.update(|s, tx| {
        s.imports.jobs[0].lists[1].follows = Some((PlaylistPrivacy::Private, true));
        write::follow(s);
        page::choose(s, 2, page::Pick::One(0), tx);
        run(s, 7);
    });
    rt.frame(0.1);
    assert!(rt.state.imports.writes.is_none() && rt.state.imports.run.is_none());
    assert_eq!(to_check(&rt.state), before);
    assert_eq!(book.lock().unwrap().writes, 0);

    book.lock().unwrap().whose = "me".into();
    rt.update(|s, _| {
        s.navigate(Page::Home);
        s.event(UiEvent::Unreachable);
        s.playlists.pretend = Some(book);
        open_job(s, 7, false);
    });
    until(&mut rt, |s| s.imports.whose.as_deref() == Some("me"));
    assert_eq!(stands(&rt.state), Some(Stand::Done));
}

/// What the service said yes to and didn't put in is named, and nothing at all is written
/// that a restart wouldn't know of.
#[test]
fn only_what_is_in_the_playlist_is_added_and_only_what_is_kept_is_written() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let book = Book {
        dead: vec![1],
        ..Book::default()
    };
    let (mut rt, book) = library(book, folder.path());
    let nowhere = folder.path().join("a file");
    std::fs::write(&nowhere, b"").unwrap();
    rt.update(|s, tx| {
        preview(s, "failed", tx).unwrap();
        s.imports.folder = Some(nowhere);
    });
    let make = |rt: &mut Runtime<State>| {
        rt.click("import-create");
        rt.frame(0.1);
        rt.click("playlist-submit");
        until(rt, |s| s.imports.writes.is_none());
    };
    make(&mut rt);
    assert_eq!(book.lock().unwrap().writes, 0);
    assert_eq!(stands(&rt.state), Some(Stand::Done));

    let folder = folder.path().to_owned();
    rt.update(|s, _| s.imports.folder = Some(folder));
    make(&mut rt);
    let all = rt.state.imports.wish().unwrap().counts().ready;
    assert_eq!(stands(&rt.state), Some(Stand::Half(all - 1, all)));
    rt.click("import-tab-3");
    rt.frame(0.1);
    let [row] = rt.state.imports.page.rows[..] else {
        panic!("not one: {:?}", rt.state.imports.page.rows);
    };
    // The file has the same song further down too, so it goes by the id.
    let missing = page::item(&rt.state, row).and_then(Item::track).unwrap();
    assert_eq!(missing.id, book.lock().unwrap().made[0].2[1]);
    // Those that are there have nothing to press any more.
    rt.update(|s, tx| page::show(s, 0, tx));
    assert_eq!(rt.state.imports.page.open(), None);
    rt.click(&format!("import-song-{row}"));
    rt.frame(0.1);
    rt.click("import-out");
    until(&mut rt, |s| stands(s) == Some(Stand::Written));
}

#[test]
fn listening_shows_in_the_bar_and_ends_with_the_page() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let (mut rt, _) = library(Book::default(), folder.path());
    let mut actions = rt.state.transport.capture_actions();
    let track = songs(&rt.state)[3].clone();
    let heard = Aside {
        track: track.clone(),
        at: Duration::from_secs(4),
        sounds: true,
    };
    rt.update(move |s, tx| {
        preview(s, "check", tx).unwrap();
        s.event(UiEvent::Aside(Some(Box::new(heard))));
    });
    rt.frame(0.1);
    let label = format!("Listening to {}", track.title);
    assert!(rt.find_by_role("group", &label).is_ok());
    assert!(rt.presented("like").is_none());
    rt.click("play");
    assert!(matches!(actions.try_recv(), Ok(Action::ListenedEnough)));
    rt.update(|s, _| s.navigate(Page::Library));
    assert!(matches!(actions.try_recv(), Ok(Action::ListenedEnough)));
}

/// Nobody presses anything when a song is found, and Rune shows such a change at once unless
/// it is told that this one moves.
#[test]
fn a_song_that_is_found_comes_up_in_its_row() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let (mut rt, _) = library(Book::default(), folder.path());
    rt.set_system_reduced_motion(false);
    rt.update(|s, tx| preview(s, "begins", tx).unwrap());
    for _ in 0..60 {
        rt.frame(1. / 60.);
    }
    // It is posted, as from the network.
    rt.update(|s, tx| preview(s, "found", tx).unwrap());
    let ink = |rt: &Runtime<State>| {
        let mut all = rt.elements().into_iter().filter(|e| !e.exiting);
        let picture = all.find(|e| e.key.as_deref() == Some("import-came-picture"));
        picture.map(|e| e.opacity)
    };
    rt.frame(1. / 60.);
    rt.frame(1. / 60.);
    let first = ink(&rt).expect("it is not in its row");
    assert!(first < 0.9, "it is there at once: {first}");
    for _ in 0..60 {
        rt.frame(1. / 60.);
    }
    assert_eq!(ink(&rt), Some(1.));
}

/// A sign-out that clears leaves nothing of what a person brought, on the disk either, and
/// nothing that was under way brings it back.
#[test]
fn a_clearing_sign_out_takes_the_imports_along() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let imports = folder.path().join("imports");
    std::fs::create_dir_all(&imports).unwrap();
    std::fs::write(imports.join("8.json"), b"{").unwrap();
    let (mut rt, _) = library(Book::default(), folder.path());
    let runtime = rt.state.transport.runtime.clone();
    let written = || assert!(runtime.block_on(task::writes_done(Duration::from_secs(10))));
    // One was removed and can come back from its card, and another one is searched.
    rt.update(|s, tx| {
        preview(s, "done", tx).unwrap();
        let id = s.imports.jobs[0].id;
        save(s, id);
        remove(s, id);
        preview(s, "begins", tx).unwrap();
        let id = s.imports.jobs[0].id;
        save(s, id);
    });
    rt.frame(0.1);
    written();
    assert!(std::fs::read_dir(&imports).unwrap().count() >= 2);
    let number = rt.state.imports.run.as_ref().unwrap().number;

    rt.update(|s, _| clear(s));
    rt.frame(0.1);
    rt.update(move |s, _| came(s, number, Step::Found(0, Found::Missing)));
    rt.click("notice-act");
    rt.frame(0.1);
    written();
    assert!(rt.state.imports.jobs.is_empty() && rt.state.imports.run.is_none());
    assert!(!imports.exists());
}

/// Nothing of the link is asked for, kept or shown.
#[test]
fn a_link_of_another_service_opens_its_steps() {
    let _scope = HeadlessScopeGuard::enter();
    let folder = tempfile::tempdir().unwrap();
    let (mut rt, _) = library(Book::default(), folder.path());
    let mut actions = rt.state.transport.capture_actions();
    let link = "https://open.spotify.com/playlist/4kQ2vN8sLr?si=1f";
    rt.update(move |s, _| crate::search::search(s, link.into()));
    rt.frame(0.1);
    assert_eq!(rt.state.library(), Page::Import);
    let title = "This playlist is on Spotify";
    assert!(rt.find_by_role("heading", title).is_ok());
    // The other way has steps of its own.
    rt.click("import-way-1");
    rt.frame(0.1);
    assert!(rt.presented("import-steps-1").is_some() && rt.presented("import-bring").is_some());
    assert!(actions.try_recv().is_err());
    // In another account there may be no file, and then none is asked for.
    rt.update(|s, _| open(s));
    rt.frame(0.1);
    rt.click("import-from-2");
    rt.frame(0.1);
    assert!(rt.presented("import-paste").is_some() && rt.presented("import-bring").is_none());
    rt.click("import-services");
    rt.frame(0.1);
    assert!(rt.presented("import-from-0").is_some());
}
