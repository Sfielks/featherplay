//! An import while it lasts: the search for its songs, what a person answers, and its file.
use std::sync::Mutex;
use std::time::Duration;

use featherplay_controller::playlist_import::*;
use featherplay_controller::playlist_write::{Account, Listed, New, check, create, write_rest};
use featherplay_core::model::{ArtistRef, LikeStatus, PlaylistId, Track, TrackId, VideoType};
use featherplay_ytm::{ApiError, PlaylistPrivacy};
use tokio::time::Instant;

fn track(title: &str, seconds: u64) -> Track {
    Track {
        id: TrackId(format!("{title}-{seconds}")),
        title: title.into(),
        artists: vec![ArtistRef {
            id: None,
            name: "Ana".into(),
        }],
        album: None,
        duration: Some(Duration::from_secs(seconds)),
        video_type: VideoType::Song,
        thumbnail: None,
        like: LikeStatus::Indifferent,
        counterpart: None,
        library: None,
        explicit: false,
    }
}

fn song(title: &str) -> Song {
    Song {
        title: title.into(),
        artist: "Ana".into(),
        seconds: Some(200),
        ..Song::default()
    }
}

fn job(titles: &str) -> Job {
    let lists = vec![List {
        name: "Mixed".into(),
        songs: titles.split(' ').map(song).collect(),
    }];
    let import = Import {
        lists,
        left_out: LeftOut::default(),
        sides_guessed: false,
    };
    Job::new(7, "mixed.csv", import, |_| true)
}

/// "gone" is nowhere, "near" has another length, "bad" never has an answer. The first calls
/// answer with `fails`.
#[derive(Default)]
struct Shop {
    fails: Mutex<Vec<ApiError>>,
    asked: Mutex<Vec<(String, Instant)>>,
}

impl Shop {
    fn answer(&self, words: &str, video: bool) -> Result<Vec<Track>, ApiError> {
        let mut asked = self.asked.lock().unwrap();
        asked.push((words.to_owned(), Instant::now()));
        let mut fails = self.fails.lock().unwrap();
        if !fails.is_empty() {
            return Err(fails.remove(0));
        }
        let title = words.split(' ').next().unwrap();
        if title.starts_with("bad") {
            return Err(ApiError::Parse("a broken answer".into()));
        }
        Ok(match title {
            _ if video => Vec::new(),
            "gone" => Vec::new(),
            "near" => vec![track(title, 260), track(title, 100)],
            _ => vec![track(title, 200)],
        })
    }
}

impl Catalogue for Shop {
    async fn songs(&self, words: &str) -> Result<Vec<Track>, ApiError> {
        self.answer(words, false)
    }
    async fn videos(&self, words: &str) -> Result<Vec<Track>, ApiError> {
        self.answer(words, true)
    }
    async fn track(&self, id: &TrackId) -> Result<Option<Track>, ApiError> {
        let mut found = self.answer(&id.0, false)?;
        Ok(found.pop().filter(|_| id.0 != "nameless"))
    }
}

#[tokio::test(start_paused = true)]
async fn it_asks_slowly_waits_when_told_and_ends_without_the_service() {
    let shop = Shop::default();
    let busy = || ApiError::Network("API error code 429".into());
    shop.fails.lock().unwrap().extend([busy(), busy()]);
    let mut job = job("one two one gone");
    let mut steps = Vec::new();
    let waiting = job.lists[0].waiting();
    let each = |step| steps.push(step);
    search(&shop, waiting.clone(), each).await.unwrap();
    // A song that is there twice is asked for once.
    let words: Vec<_> = shop
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|a| a.0.clone())
        .collect();
    assert_eq!(
        words,
        [
            "one Ana", "one Ana", "one Ana", "two Ana", "gone Ana", "gone Ana"
        ]
    );
    let times: Vec<_> = shop.asked.lock().unwrap().iter().map(|a| a.1).collect();
    let gaps: Vec<_> = times.windows(2).map(|t| t[1] - t[0]).collect();
    assert!(gaps[..2].iter().all(|gap| *gap >= REST), "{gaps:?}");
    assert!(gaps[2..].iter().all(|gap| *gap >= PACE), "{gaps:?}");
    assert_eq!(
        steps[..4],
        [
            Step::Rests(REST),
            Step::GoesOn,
            Step::Rests(REST),
            Step::GoesOn
        ]
    );
    for step in steps {
        if let Step::Found(at, found) = step {
            job.lists[0].found(at, &found);
        }
    }
    let counts = job.lists[0].counts();
    assert_eq!((counts.ready, counts.missing, counts.waits), (3, 1, 0));
}

/// What the search says of the songs that wait, in the order it says it.
async fn searched(shop: &Shop, wish: &mut Wish) -> bool {
    let mut steps = Vec::new();
    let end = search(shop, wish.waiting(), |step| steps.push(step)).await;
    for step in steps {
        match step {
            Step::Found(at, found) => wish.found(at, &found),
            Step::Failed(at) => wish.failed(at),
            _ => {}
        }
    }
    end.is_ok()
}

/// One song without an answer keeps no other one waiting. Only several different ones in a
/// row say that the service can't be reached, and then the others still wait.
#[tokio::test(start_paused = true)]
async fn a_song_without_an_answer_does_not_stop_the_others() {
    let shop = Shop::default();
    let mut job = job("one bad two bad2 bad3 three");
    let wish = &mut job.lists[0];
    assert!(searched(&shop, wish).await);
    let counts = wish.counts();
    assert_eq!((counts.ready, counts.failed, counts.waits), (3, 3, 0));
    let tries = |shop: &Shop| {
        let asked = shop.asked.lock().unwrap();
        asked.iter().filter(|(words, _)| words == "bad Ana").count()
    };
    assert_eq!(tries(&shop), 3);
    assert!(wish.waiting().is_empty());
    // It is asked for again when a person says so.
    wish.search_again(|at, _| at == 1);
    assert_eq!(wish.waiting().len(), 1);
    assert!(searched(&shop, wish).await);
    assert_eq!((tries(&shop), wish.counts().failed), (6, 3));

    let mut job = self::job("one bad bad2 bad3 two three");
    let wish = &mut job.lists[0];
    assert!(!searched(&shop, wish).await);
    let counts = wish.counts();
    assert_eq!((counts.ready, counts.failed, counts.waits), (1, 3, 2));
}

/// Whatever the answer is, also one that a person gave by hand, none is asked for again.
#[tokio::test(start_paused = true)]
async fn a_song_of_the_file_itself_is_asked_for_once() {
    let shop = Shop::default();
    let songs = ["one", "nameless", "bad", "two"].map(|id| Song {
        id: Some(id.into()),
        ..Song::default()
    });
    let lists = vec![List {
        name: "Mine".into(),
        songs: songs.into(),
    }];
    let import = Import {
        lists,
        left_out: LeftOut::default(),
        sides_guessed: false,
    };
    let mut job = Job::new(8, "mine.csv", import, |_| true);
    let wish = &mut job.lists[0];
    let mut named = track("two", 0);
    (named.id, named.title) = (TrackId("two".into()), String::new());
    wish.choose(3, vec![named.into()], 0);
    assert_eq!(wish.waiting().len(), 4);
    assert!(searched(&shop, wish).await);
    assert!(wish.waiting().is_empty());
    let counts = wish.counts();
    // Without a name it can still go in.
    assert_eq!((counts.ready, counts.missing, counts.failed), (3, 1, 0));
}

/// Takes everything but the song called "near-260", without a word.
#[derive(Default)]
struct Library(Mutex<Vec<TrackId>>);

impl Account for Library {
    fn may(&self) -> bool {
        true
    }
    async fn named(&self, _: &str) -> Result<Option<Vec<PlaylistId>>, ApiError> {
        Ok(Some(Vec::new()))
    }
    async fn create(&self, _: &New, songs: &[TrackId]) -> Result<PlaylistId, ApiError> {
        self.0.lock().unwrap().extend_from_slice(songs);
        Ok(PlaylistId("PL1".into()))
    }
    async fn append(&self, _: &PlaylistId, songs: &[TrackId]) -> Result<usize, ApiError> {
        let songs = songs.iter().filter(|song| song.0 != "near-260");
        let mut there = self.0.lock().unwrap();
        let before = there.len();
        there.extend(songs.cloned());
        Ok(there.len() - before)
    }
    async fn songs(&self, _: &PlaylistId) -> Result<Listed, ApiError> {
        let songs = self.0.lock().unwrap().clone();
        Ok(Listed { songs, gone: 0 })
    }
}

/// Made with what was sure, closed, opened again, and the rest added after it.
#[tokio::test(start_paused = true)]
async fn what_was_answered_later_goes_in_once_after_a_restart_too() {
    let home = crate::test_home("import-job");
    let shop = Shop::default();
    let mut before = job("one near two gone");
    assert!(searched(&shop, &mut before.lists[0]).await);
    let library = Library::default();
    let write = async |wish: &mut Wish| {
        let writing = wish.writing.clone().unwrap();
        let mut made = match writing.made {
            Some(made) => made,
            None => create(&library, &writing.new).await.unwrap(),
        };
        let rest = write_rest(&library, &mut made, &writing.new.songs, |_| ()).await;
        rest.unwrap();
        check(&library, &mut made, &writing.new.songs).await;
        wish.came(made);
    };
    let wish = &mut before.lists[0];
    wish.begin("Mixed".into(), PlaylistPrivacy::Private);
    write(wish).await;
    before.save(&home).unwrap();

    let (mut jobs, bad) = Job::load_all(&home);
    assert_eq!((jobs.len(), bad), (1, 0));
    let after = &mut jobs[0];
    assert_eq!(*after, before);
    let wish = &mut after.lists[0];
    assert!(!wish.go_on());
    // What is in the playlist is changed there.
    wish.choose(0, vec![track("other", 200).into()], 0);
    wish.leave_out(2);
    assert_eq!((wish.counts().new, wish.counts().ready), (0, 2));
    // The first answer doesn't come, which is known, and the second one goes in for it.
    let offers = wish.songs[1].offers().to_vec();
    for (one, lacks) in [(0, 1), (1, 0)] {
        wish.choose(1, offers.clone(), one);
        assert_eq!(wish.counts().new, 1);
        assert!(wish.go_on());
        write(wish).await;
        assert_eq!((wish.lacks(), wish.counts().new), (Some(lacks), lacks));
    }
    let ids: Vec<_> = library
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|id| id.0.clone())
        .collect();
    assert_eq!(ids, ["one-200", "two-200", "near-100"]);
    assert_eq!((wish.counts().new, after.finished()), (0, false));

    // A file that can't be read is put aside, and the others open.
    std::fs::write(home.join("imports/8.json"), b"{").unwrap();
    let (jobs, bad) = Job::load_all(&home);
    assert_eq!((jobs.len(), bad), (1, 1));
    Job::remove(7, &home);
    assert_eq!(Job::load_all(&home).0, []);

    // However many there are, none is left out.
    for id in 100..160 {
        before.id = id;
        before.save(&home).unwrap();
    }
    assert_eq!(Job::load_all(&home).0.len(), 60);
    // All of them go, with the one that was put aside.
    Job::remove_all(&home).unwrap();
    assert!(!home.join("imports").exists());
    Job::remove_all(&home).unwrap();
}
