//! Imports for the pictures and tests, as they would be after a while.
use featherplay_controller::catalog::Source;
use featherplay_controller::link::elsewhere::Service;
use featherplay_controller::playlist_import::{
    Doubt, Found, Import, LeftOut, List, Offer, Song, State as Answer,
};
use featherplay_core::model::PlaylistId;
use featherplay_core::model::{ArtistRef, Track};
use rune::Tx;

use super::*;

/// Real songs of the offline catalogue, as often as needed, each with an id of its own.
fn tracks(s: &State, n: usize) -> Vec<Track> {
    let source = s.source();
    let Source::Fixtures(fixtures) = &*source else {
        return Vec::new();
    };
    let songs = fixtures.radio().unwrap_or_default();
    let of = |(i, mut track): (usize, Track)| {
        track.id.0 = format!("{}-{i}", track.id.0);
        track
    };
    songs
        .into_iter()
        .cycle()
        .take(n)
        .enumerate()
        .map(of)
        .collect()
}

fn song(track: &Track, i: usize) -> Song {
    let length = track.duration.map(|time| time.as_secs() as u32);
    Song {
        title: track.title.clone(),
        artist: crate::controls::artists(track),
        seconds: length.map(|length| length + (i / 40) as u32),
        ..Song::default()
    }
}

/// Every eighth is doubtful, every thirteenth is missing.
fn answer(track: &Track, i: usize) -> Found {
    let as_if = |title: String, by: i64, doubt: Doubt| {
        let mut track = track.clone();
        track.id.0 = format!("{}{by}", track.id.0);
        track.title = title;
        track.duration = track
            .duration
            .map(|time| Duration::from_secs(time.as_secs().saturating_add_signed(by)));
        Offer {
            track,
            doubts: vec![doubt],
        }
    };
    let title = &track.title;
    let offers = match i / 8 % 3 {
        0 => vec![
            as_if(title.clone(), 18, Doubt::OtherLength(18)),
            as_if(format!("{title} (Radio Edit)"), -74, Doubt::OtherVersion),
            as_if(format!("{title} (Kaito Remix)"), 3, Doubt::OtherVersion),
        ],
        1 => vec![as_if(format!("{title} (Live)"), 41, Doubt::OtherVersion)],
        _ => {
            let mut other = as_if(title.clone(), 0, Doubt::OtherArtist);
            other.track.artists = vec![ArtistRef {
                id: None,
                name: "Somebody else".into(),
            }];
            vec![other, as_if(title.clone(), 9, Doubt::OtherLength(9))]
        }
    };
    match i {
        _ if i % 8 == 2 => Found::Doubtful(offers),
        _ if i % 13 == 5 => Found::Missing,
        _ => Found::Sure(track.clone()),
    }
}

/// `n` songs, of which `seen` were searched.
fn job(s: &State, id: u64, names: &[&str], n: usize, seen: usize) -> Job {
    let tracks = tracks(s, n);
    let songs: Vec<_> = tracks.iter().enumerate().map(|(i, t)| song(t, i)).collect();
    let lists = names.iter().map(|name| List {
        name: (*name).to_owned(),
        songs: songs.clone(),
    });
    let import = Import {
        lists: lists.collect(),
        left_out: LeftOut::default(),
        sides_guessed: false,
        artists: Vec::new(),
    };
    let mut job = Job::new(id, "night-drives.csv", import, |_| true);
    for (i, track) in tracks.iter().enumerate().take(seen) {
        job.lists[0].found(i, &answer(track, i));
    }
    job
}

/// A task that only waits, in the place of a search.
fn waits(s: &State) -> AbortHandle {
    let never = std::future::pending::<()>();
    s.transport.runtime.spawn(never).abort_handle()
}

pub(crate) fn preview(s: &mut State, what: &str, tx: &mut Tx) -> Result<(), String> {
    use featherplay_ytm::PlaylistPrivacy::Private;
    let run = |s: &mut State, rests: Option<&str>, away: bool| {
        s.imports.run = Some(Run {
            job: 7,
            list: 0,
            number: 0,
            rests: rests.map(str::to_owned),
            away,
            task: waits(s),
        });
    };
    let put = |s: &mut State, job: Job| {
        s.imports.jobs.push(job);
        go(s, Shows::Job(7));
    };
    match what {
        "start" => open(s),
        // The service at a place of the list, and one of its ways.
        _ if what.starts_with("from-") => {
            open(s);
            guide::hold(s, what)?;
        }
        "link" => from_link(s, Service::Spotify, true),
        "link-short" => from_link(s, Service::AppleMusic, false),
        "wrong" => {
            open(s);
            let (name, line) = (
                "Couldn't read songs.xlsx",
                "Save it as a CSV file, then bring that.",
            );
            s.imports.start.reads = start::Reads::Wrong(name.into(), line.into());
        }
        "reads" => {
            open(s);
            s.imports.start.file = "night-drives.csv".into();
            s.imports.start.reads = start::Reads::Has(1, Some("500 songs".into()));
        }
        "which" | "sides" | "artist" => {
            open(s);
            let job = job(s, 7, &["Night drives", "Rainy Sundays", "Gym"], 120, 0);
            let lists = job.lists.into_iter().map(|wish| List {
                name: wish.name,
                songs: wish.songs.into_iter().map(|item| item.song).collect(),
            });
            let lists: Vec<_> = lists.collect();
            let songs = lists.iter().flat_map(|list| &list.songs);
            let artists = songs.clone().map(|song| song.artist.clone()).collect();
            let added = songs.map(|_| "Kaito".to_owned()).collect();
            s.imports.start.file = "takeout.csv".into();
            s.imports.start.chosen = vec![true, true, false];
            s.imports.start.import = Some(Import {
                lists,
                left_out: LeftOut::default(),
                sides_guessed: what == "sides",
                artists: match what {
                    "artist" => vec![artists, added],
                    _ => Vec::new(),
                },
            });
            go(
                s,
                match what {
                    "sides" => Shows::Sides,
                    "artist" => Shows::Artist,
                    _ => Shows::Which,
                },
            );
        }
        // A text list with no lengths. Two of the first results need a closer look.
        "first" | "uncertain" => {
            let names = [
                ("Overpass", "Hana Vale"),
                ("Blue Hours", "Rio Orchard"),
                ("Glass Birds", "Port Five"),
                ("Winter Ferry", "Hana Vale"),
                ("Light Leak", "Mira Tides"),
                ("Second Wind", "Port Five"),
                ("Eastbound", "Port Five"),
                ("Fern", "Rio Orchard"),
                ("After Rain", "Lio Lake"),
                ("New Maps", "Mira Tides"),
                ("Strange Coast", "Hana Vale"),
                ("Skyline", "East Avenue"),
                ("Low Sun", "Lio Lake"),
            ];
            let mut job = job(s, 7, &["Night drives"], names.len(), 0);
            job.file = "night-drives.txt".into();
            let wish = &mut job.lists[0];
            for (at, (mut track, (name, by))) in
                tracks(s, names.len()).into_iter().zip(names).enumerate()
            {
                track.title = name.into();
                track.album = None;
                track.artists = vec![ArtistRef {
                    id: None,
                    name: by.into(),
                }];
                wish.songs[at].song = Song {
                    title: name.into(),
                    artist: by.into(),
                    ..Song::default()
                };
                let doubt = match at {
                    1 => {
                        track.title.push_str(" (Live)");
                        Doubt::OtherVersion
                    }
                    3 => {
                        track.title.push_str(" (Video)");
                        track.video_type = featherplay_core::model::VideoType::MusicVideo;
                        Doubt::Video
                    }
                    10.. => {
                        wish.found(at, &Found::Sure(track));
                        continue;
                    }
                    _ => Doubt::NoLength,
                };
                let mut offers = vec![Offer {
                    track,
                    doubts: vec![doubt],
                }];
                if what == "uncertain" && at == 0 {
                    let mut other = offers[0].clone();
                    other.track.id.0.push_str("-long");
                    other.track.duration =
                        other.track.duration.map(|d| d + Duration::from_secs(60));
                    offers.push(other);
                }
                wish.found(at, &Found::Doubtful(offers));
            }
            put(s, job);
        }
        // Three are found, and the others are on the page still waiting.
        "begins" => {
            let job = job(s, 7, &["Night drives"], 40, 3);
            put(s, job);
            run(s, None, false);
        }
        // The answer for the next song, as it comes from the network.
        "found" => {
            let run = s.imports.run.as_ref().ok_or("Nothing is searched")?;
            let (id, list, number) = (run.job, run.list, run.number);
            let items = &s.imports.job(id).ok_or("No import")?.lists[list].songs;
            let next = items.iter().position(|item| item.state == Answer::Waits);
            let at = next.ok_or("Every song was found")?;
            let track = tracks(s, at + 1).pop().ok_or("No songs")?;
            let found = answer(&track, at);
            s.post()
                .send(move |s| came(s, number, Step::Found(at, found)));
            return Ok(());
        }
        "run" | "rests" | "away" => {
            let job = job(s, 7, &["Night drives"], 500, 214);
            put(s, job);
            run(s, (what == "rests").then_some("14:32"), what == "away");
        }
        "offline" | "stopped" => {
            let job = job(s, 7, &["Night drives"], 500, 214);
            put(s, job);
            s.imports.offline = (what == "offline").then_some(7);
        }
        "done" | "check" | "missing" | "many" => {
            let names: &[&str] = match what {
                "many" => &["Night drives", "Rainy Sundays", "Gym", "Dinner"],
                _ => &["Night drives"],
            };
            let job = job(s, 7, names, 500, 500);
            put(s, job);
            if what != "done" && what != "many" {
                let tab = if what == "check" {
                    page::Tab::Check
                } else {
                    page::Tab::Missing
                };
                page::turn_to(s, tab, tx);
            }
        }
        // One song had no answer, as often as it is there, and some lines are no songs.
        "failed" => {
            let mut job = job(s, 7, &["Night drives"], 120, 0);
            job.lists[0].failed(3);
            let songs = tracks(s, 120);
            for (at, track) in songs.iter().enumerate() {
                job.lists[0].found(at, &answer(track, at));
            }
            job.left_out = LeftOut {
                count: 23,
                lines: (1..=20).map(|i| format!("Podcast, episode {i}")).collect(),
            };
            put(s, job);
        }
        "other" => {
            let mut job = job(s, 7, &["Night drives"], 500, 214);
            job.owner = Some("another".into());
            s.imports.whose = Some("this".into());
            put(s, job);
        }
        // More than a playlist holds.
        "over-many" => {
            let job = job(s, 7, &["Night drives"], 14000, 14000);
            put(s, job);
        }
        "writes" | "checks" | "half" | "lost" | "written" | "unseen" | "refused" | "dead" => {
            let mut job = job(s, 7, &["Night drives"], 500, 500);
            job.lists[0].begin("Night drives".into(), Private);
            let all = job.lists[0].counts().ready;
            let wish = &mut job.lists[0];
            if what != "lost" {
                let writing = wish.writing.as_mut().unwrap();
                writing.id = Some(PlaylistId("PLmade".into()));
                writing.status = match what {
                    "written" => Status::Checked,
                    "unseen" => Status::Checking,
                    "dead" => Status::Short,
                    "refused" => Status::Refused,
                    _ => Status::Adding,
                };
                let n = if matches!(what, "written" | "unseen" | "dead") {
                    all
                } else {
                    200
                };
                let ready = wish.songs.iter_mut().filter(|item| item.track().is_some());
                for (i, item) in ready.take(n).enumerate() {
                    if what != "dead" || ![1, 4, 9].contains(&i) {
                        item.delivery = Delivery::Sent {
                            confirmed: what != "unseen",
                        };
                    }
                }
            }
            put(s, job);
            if what == "unseen" {
                // Nobody says whose it is, so it isn't read again.
                s.imports.asks = Some(0);
            }
            if matches!(what, "writes" | "checks") {
                let (done, checks) = if what == "checks" {
                    (all, true)
                } else {
                    (200, false)
                };
                s.imports.writes = Some(write::Writes::shown(7, done, all, checks));
            }
        }
        // A file whose songs are known without a search.
        "exact" => {
            let songs = tracks(s, 120)
                .into_iter()
                .enumerate()
                .map(|(i, track)| Song {
                    id: Some(track.id.0.clone()),
                    ..song(&track, i)
                });
            let import = Import {
                lists: vec![List {
                    name: "Night drives".into(),
                    songs: songs.collect(),
                }],
                left_out: LeftOut::default(),
                sides_guessed: false,
                artists: Vec::new(),
            };
            put(s, Job::new(7, "night-drives.csv", import, |_| true));
        }
        // Another playlist is being made, under whatever is open.
        "busy" => s.imports.writes = Some(write::Writes::shown(0, 200, 400, false)),
        // Two that wait in the library.
        "library" => {
            let second = job(s, 9, &["Rainy Sundays"], 120, 120);
            let first = job(s, 7, &["Night drives"], 500, 214);
            s.imports.jobs.extend([first, second]);
        }
        // The second answer of the song that is open.
        "hear" => {
            let at = s.imports.page.open().ok_or("No song is open")?;
            let offers = page::offers(s, at);
            let track = offers.get(1).ok_or("One answer")?.track.clone();
            let at = Duration::from_secs(4);
            let sounds = false;
            listen::heard(s, Some(Aside { track, at, sounds }));
        }
        "over" | "over-wrong" => files::hold(s, what == "over"),
        _ => return Err(format!("No import {what}")),
    }
    changed(s);
    Ok(())
}
