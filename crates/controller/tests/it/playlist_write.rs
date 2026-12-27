use std::sync::Mutex;

use featherplay_controller::playlist_write::*;
use featherplay_core::model::{PlaylistId, TrackId};
use featherplay_ytm::{ApiError, PlaylistPrivacy};

/// What happens to a write.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Works,
    /// It is written, and the answer is lost.
    Unanswered,
    /// The request never arrived.
    Lost,
    Refused,
    /// It has no room for them.
    Full,
}
use Fate::*;

/// Behaves as the service did when it was tried: a create drops doubles and dead songs
/// without a word, an add only dead ones.
#[derive(Default)]
struct Service {
    lists: Mutex<Vec<(String, Vec<TrackId>)>>,
    /// What happens to the writes, one after another. All work after these.
    fates: Mutex<Vec<Fate>>,
    writes: Mutex<Vec<String>>,
    kept: Mutex<Option<Made>>,
    revoke_on_save: bool,
}

impl Service {
    fn write(&self, what: String, act: impl FnOnce()) -> Result<(), ApiError> {
        self.writes.lock().unwrap().push(what);
        let mut fates = self.fates.lock().unwrap();
        let fate = if fates.is_empty() {
            Works
        } else {
            fates.remove(0)
        };
        if matches!(fate, Works | Unanswered) {
            act();
        }
        match fate {
            Works => Ok(()),
            Refused => Err(ApiError::AuthExpired),
            Full => Err(ApiError::Network("API error code 400".into())),
            _ => Err(ApiError::Network("reset".into())),
        }
    }
}

impl Account for Service {
    fn may(&self) -> bool {
        !self.revoke_on_save || self.kept.lock().unwrap().is_none()
    }
    async fn playlists(&self, name: Option<&str>) -> Result<Option<Vec<PlaylistId>>, ApiError> {
        let lists = self.lists.lock().unwrap();
        let here = lists
            .iter()
            .enumerate()
            .filter(|(_, list)| name.is_none_or(|name| list.0 == name));
        Ok(Some(here.map(|(i, _)| PlaylistId(i.to_string())).collect()))
    }
    async fn create(&self, new: &New, songs: &[TrackId]) -> Result<PlaylistId, ApiError> {
        let mut lists = self.lists.lock().unwrap();
        let id = PlaylistId(lists.len().to_string());
        self.write(format!("create {}", songs.len()), || {
            let mut kept: Vec<TrackId> = Vec::new();
            for song in songs {
                if song.0 != "dead" && !kept.contains(song) {
                    kept.push(song.clone());
                }
            }
            lists.push((new.name.clone(), kept));
        })?;
        Ok(id)
    }
    async fn append(&self, list: &PlaylistId, songs: &[TrackId]) -> Result<usize, ApiError> {
        let mut lists = self.lists.lock().unwrap();
        let there = &mut lists[list.0.parse::<usize>().unwrap()].1;
        let before = there.len();
        self.write(format!("add {}", songs.len()), || {
            let songs = songs.iter().filter(|song| song.0 != "dead");
            there.extend(songs.cloned());
        })?;
        Ok(there.len() - before)
    }
    async fn keep(&self, made: &Made) -> bool {
        *self.kept.lock().unwrap() = Some(made.clone());
        true
    }
    async fn songs(&self, list: &PlaylistId) -> Result<Listed, ApiError> {
        let lists = self.lists.lock().unwrap();
        let songs = lists[list.0.parse::<usize>().unwrap()].1.iter();
        // One that doesn't play in this country is there, without its name.
        let named = songs.map(|song| Some(song.clone()).filter(|song| song.0 != "abroad"));
        Ok(Listed(named.collect(), Some(PlaylistPrivacy::Private)))
    }
}

fn new(songs: impl IntoIterator<Item = String>) -> New {
    New {
        name: "Slow mornings".into(),
        privacy: PlaylistPrivacy::Private,
        songs: songs.into_iter().map(TrackId).collect(),
    }
}

/// All of it, as the app does it. An older playlist has the same name.
async fn run(fates: &[Fate], new: &New) -> (Service, Result<(Made, Result<(), Halt>), Unmade>) {
    let service = Service::default();
    let older = (new.name.clone(), Vec::new());
    service.lists.lock().unwrap().push(older);
    *service.fates.lock().unwrap() = fates.to_vec();
    let made = match create(&service, new).await {
        Err(e) => Err(e),
        Ok(mut made) => {
            let rest = write_rest(&service, &mut made, &new.songs, |_| ()).await;
            Ok((made, rest))
        }
    };
    (service, made)
}

fn many(n: usize) -> New {
    new((0..n).map(|i| format!("song-{i}")))
}

#[tokio::test(start_paused = true)]
async fn every_song_lands_at_its_place_doubles_too() {
    let doubles = new("a b a c a".split(' ').map(String::from));
    let mut long = many(2300);
    long.songs[1700] = long.songs[3].clone();
    for (new, writes) in [
        (doubles, "create 2, add 3"),
        (long, "create 1000, add 500, add 500, add 300"),
    ] {
        let (service, made) = run(&[], &new).await;
        let (mut made, rest) = made.unwrap();
        assert_eq!(rest, Ok(()));
        assert_eq!(service.lists.lock().unwrap()[1].1, new.songs);
        assert_eq!(service.writes.lock().unwrap().join(", "), writes);
        let has = check(&service, &mut made, &new.songs).await;
        assert_eq!((has, made.missing), (Ok(new.songs.len()), Vec::new()));
    }
}

/// Only what is in the playlist counts, whatever the service answered and wherever the
/// answer was lost, and the others are known by their places. One that is there and doesn't
/// play is none of them.
#[tokio::test(start_paused = true)]
async fn songs_that_did_not_come_are_known_by_name() {
    let mut new = many(1300);
    for at in [7, 1005] {
        new.songs[at] = TrackId("dead".into());
    }
    new.songs[500] = TrackId("abroad".into());
    for fates in [vec![], vec![Works, Unanswered]] {
        let (service, made) = run(&fates, &new).await;
        let (mut made, rest) = made.unwrap();
        assert_eq!((rest, made.sent), (Ok(()), 1300));
        assert_eq!(
            service.writes.lock().unwrap().len(),
            2,
            "none is sent twice"
        );
        let has = check(&service, &mut made, &new.songs).await;
        assert_eq!((has, &made.missing[..]), (Ok(1298), &[7, 1005][..]));
        // Once more, after the others.
        let mut songs = new.songs.clone();
        for at in made.drop_missing().into_iter().rev() {
            songs.remove(at);
        }
        songs.push(TrackId("another".into()));
        made.again();
        let rest = write_rest(&service, &mut made, &songs, |_| ()).await;
        assert_eq!((rest, made.sent), (Ok(()), 1299));
        assert_eq!(service.lists.lock().unwrap()[1].1, songs);
    }
}

/// A person says that the playlist without an answer is there.
#[tokio::test(start_paused = true)]
async fn a_playlist_is_found_by_its_songs() {
    let new = many(40);
    let (service, _) = run(&[], &new).await;
    let before = [PlaylistId("0".into())];
    let found = find(&service, &new, Some(&before)).await.unwrap().unwrap();
    assert_eq!((found.id.0.as_str(), found.sent), ("1", 40));
    let old = [PlaylistId("0".into()), PlaylistId("1".into())];
    assert_eq!(find(&service, &new, Some(&old)).await, Ok(None));
    assert_eq!(find(&service, &new, None).await, Ok(None));
    let mut public = new.clone();
    public.privacy = PlaylistPrivacy::Public;
    assert_eq!(find(&service, &public, Some(&before)).await, Ok(None));
    service.lists.lock().unwrap()[1].1.clear();
    assert_eq!(find(&service, &new, Some(&before)).await, Ok(None));
    service.lists.lock().unwrap()[1].1 = vec![TrackId("other".into()); 40];
    assert_eq!(find(&service, &new, Some(&before)).await, Ok(None));
}

#[tokio::test(start_paused = true)]
async fn an_empty_playlist_whose_answer_was_lost_is_found_too() {
    let service = Service {
        fates: Mutex::new(vec![Fate::Unanswered]),
        ..Service::default()
    };
    let made = create_once(&service, &many(0)).await;
    assert_eq!(made, Ok(PlaylistId("0".into())));
}

#[tokio::test(start_paused = true)]
async fn a_sixth_namesake_can_make_recovery_ambiguous() {
    let new = many(2);
    let service = Service::default();
    for i in 0..6 {
        let songs = if i == 0 || i == 5 {
            new.songs.clone()
        } else {
            vec![]
        };
        service
            .lists
            .lock()
            .unwrap()
            .push((new.name.clone(), songs));
    }
    assert_eq!(find(&service, &new, Some(&[])).await, Ok(None));
}

#[tokio::test(start_paused = true)]
async fn a_switch_during_the_checkpoint_stops_the_next_write() {
    let new = new("a b a c".split(' ').map(String::from));
    let mut service = Service {
        revoke_on_save: true,
        ..Service::default()
    };
    let mut made = create(&service, &new).await.unwrap();
    let rest = write_rest(&service, &mut made, &new.songs, |_| ()).await;
    assert_eq!(rest, Err(Halt::Failed(ApiError::SignInRequired)));
    assert_eq!(service.writes.lock().unwrap().len(), 1);
    assert_eq!(made.settled(4), 4);
    service.revoke_on_save = false;
    write_rest(&service, &mut made, &new.songs, |_| ())
        .await
        .unwrap();
    assert_eq!(service.lists.lock().unwrap()[0].1, new.songs);
}

/// Whatever gets lost, there is no second playlist and no song too many.
#[tokio::test(start_paused = true)]
async fn a_lost_answer_is_looked_for_before_anything_is_written_again() {
    let new = many(1600);
    for (fates, writes, whole) in [
        (vec![Unanswered], "create 1000, add 500, add 100", true),
        (
            vec![Works, Unanswered],
            "create 1000, add 500, add 100",
            true,
        ),
        (
            vec![Works, Lost],
            "create 1000, add 500, add 500, add 100",
            true,
        ),
        (
            vec![Works, Lost, Lost],
            "create 1000, add 500, add 500",
            false,
        ),
        (
            vec![Works, Works, Refused],
            "create 1000, add 500, add 100",
            false,
        ),
        (vec![Works, Full], "create 1000, add 500", false),
    ] {
        let (service, made) = run(&fates, &new).await;
        let (mut made, rest) = made.unwrap();
        assert_eq!(service.writes.lock().unwrap().join(", "), writes);
        assert_eq!(rest.is_ok(), whole, "{writes}");
        let all = |service: &Service| {
            let lists = service.lists.lock().unwrap();
            assert_eq!(lists.len(), 2);
            lists[1].1 == new.songs
        };
        assert_eq!(all(&service), whole);
        // It can go on later.
        let again = write_rest(&service, &mut made, &new.songs, |_| ()).await;
        assert_eq!(again, Ok(()));
        assert!(all(&service));
    }
    for (fate, why) in [
        (Lost, Unmade::Unsure),
        (Refused, Unmade::Failed(ApiError::AuthExpired)),
        (
            Full,
            Unmade::Failed(ApiError::Network("API error code 400".into())),
        ),
    ] {
        let (service, made) = run(&[fate], &new).await;
        assert_eq!(made.unwrap_err(), why);
        assert_eq!(service.writes.lock().unwrap().len(), 1);
    }
}

/// The app went away after a part was sent. What it had kept is from before that.
#[tokio::test(start_paused = true)]
async fn a_part_that_was_on_its_way_at_the_end_is_not_sent_again() {
    let new = many(1300);
    let (service, _) = run(&[], &new).await;
    let mut kept = service.kept.lock().unwrap().take().unwrap();
    assert_eq!(kept.sent, 1000);
    kept.again();
    let rest = write_rest(&service, &mut kept, &new.songs, |_| ()).await;
    assert_eq!((rest, kept.sent), (Ok(()), 1300));
    assert_eq!(service.lists.lock().unwrap()[1].1, new.songs);
}

#[test]
fn a_name_that_the_service_refuses_is_known_before() {
    let long = "é".repeat(151);
    assert_eq!(bad_name(&long[2..]), None);
    assert_eq!(bad_name(&long), Some(BadName::Long));
    assert_eq!(bad_name("a > b < c"), None);
    assert_eq!(bad_name("I <3 you > me"), Some(BadName::Brackets));
    for name in [long.as_str(), "I <3 you > me", " <a> "] {
        let fits = fitting_name(name);
        assert!(bad_name(&fits).is_none() && !fits.is_empty(), "{fits}");
    }
}
