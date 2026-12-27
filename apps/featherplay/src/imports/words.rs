//! What is said about a song of a file: worked out from its answers, never from a search.
use std::time::Duration;

use featherplay_controller::playlist_import::{
    Counts, Doubt, Item, Offer, Song, Version, Wish, version_in,
};
use featherplay_core::model::Track;
use featherplay_core::tr;

use super::Stand;
use crate::stats::count;

/// Up to this it is the same length, as for a song that is sure.
const SAME: i64 = 3;
/// The nearest answer is called so when it is this close.
const CLOSE: i64 = 20;

pub(super) use crate::ui::times::clock as time;

pub(super) fn length(track: &Track) -> Option<u64> {
    let length = track.duration.unwrap_or(Duration::ZERO).as_secs_f64();
    (length > 0.).then_some(length.round() as u64)
}

fn apart(song: &Song, track: &Track) -> Option<i64> {
    Some(length(track)? as i64 - i64::from(song.seconds?))
}

/// "0:27 longer", if that is more than nothing.
pub(super) fn difference(song: &Song, track: &Track) -> Option<String> {
    let apart = apart(song, track).filter(|apart| apart.abs() > SAME)?;
    let by = apart.unsigned_abs();
    let by = if by < 60 {
        tr!("{} s", by).to_owned()
    } else {
        time(by)
    };
    Some(if apart > 0 {
        tr!("{} longer", by)
    } else {
        tr!("{} shorter", by)
    })
}

/// Whether the first answer stands out: it alone is the same song as far as the file says,
/// and close in length.
pub(super) fn closest(song: &Song, offers: &[Offer]) -> bool {
    let fits = |offer: &Offer| {
        let same = offer
            .doubts
            .iter()
            .all(|d| matches!(d, Doubt::OtherLength(_)));
        same && apart(song, &offer.track).is_some_and(|apart| apart.abs() <= CLOSE)
    };
    let mut near = offers.iter().map(fits);
    offers.len() > 1 && near.next() == Some(true) && !near.any(|fits| fits)
}

fn version(of: Version) -> &'static str {
    match of {
        Version::Live => tr!("Live"),
        Version::Remix => tr!("Remix"),
        Version::Acoustic => tr!("Acoustic"),
        Version::Karaoke => tr!("Karaoke"),
        Version::Instrumental => tr!("Instrumental"),
        Version::Cover => tr!("Cover version"),
        Version::Fast => tr!("Sped up"),
        Version::Slow => tr!("Slowed down"),
        Version::EightD => tr!("8D"),
        Version::Demo => tr!("Demo"),
        Version::Short => tr!("Short version"),
        Version::Long => tr!("Long version"),
        Version::Acapella => tr!("A cappella"),
        Version::Other => tr!("Other version"),
    }
}

/// The one word that tells an answer from what the file asks for.
pub(super) fn mark(offer: &Offer) -> Option<&'static str> {
    offer.doubts.first().and_then(|doubt| match doubt {
        Doubt::OtherVersion => {
            let found = version_in(&offer.track.title);
            Some(found.map_or(tr!("Other version"), version))
        }
        Doubt::OtherArtist => Some(tr!("Other artist")),
        Doubt::Album(of) => Some(version(*of)),
        Doubt::Video => Some(tr!("Video")),
        _ => None,
    })
}

/// Why nobody could say it was this song: a sentence, and the same in two words.
pub(super) fn reason(s: &super::State, at: usize, item: &Item) -> (String, String) {
    let offers = item.offers();
    // How far off says more than that it is.
    if let Some(first) = offers.first()
        && matches!(first.doubts.first(), Some(Doubt::OtherLength(_)))
        && let Some(apart) = difference(&item.song, &first.track)
    {
        return (tr!("The closest one is {}", apart), apart);
    }
    let (sentence, short) = why(offers);
    if let Some(first) = offers.first()
        && first.doubts.first() == Some(&Doubt::NoLength)
        && s.imports.page.uncertain.contains(&at)
    {
        let why = tr!("No exact match");
        let sentence = if item.song.seconds.is_none() {
            format!("{why}. {sentence}")
        } else {
            why.to_owned()
        };
        return (sentence, why.to_owned());
    }
    (sentence.to_owned(), short.to_owned())
}

fn why(offers: &[Offer]) -> (&'static str, &'static str) {
    let Some(first) = offers.first().and_then(|offer| offer.doubts.first()) else {
        return (tr!("No exact match"), tr!("No exact match"));
    };
    let all = |doubt: fn(&Doubt) -> bool| offers.iter().all(|o| o.doubts.iter().any(doubt));
    match first {
        Doubt::OtherVersion => (tr!("Only another version was found"), tr!("Other version")),
        Doubt::OtherLength(_) => (tr!("The length is different"), tr!("Other length")),
        Doubt::OtherArtist => (tr!("Found only by another artist"), tr!("Other artist")),
        Doubt::NoArtist => (tr!("Your file names no artist"), tr!("No artist")),
        Doubt::OtherTitle => (tr!("The title is written differently"), tr!("Other title")),
        Doubt::OtherScript => (
            tr!("The title is written in another script"),
            tr!("Another script"),
        ),
        Doubt::MoreWords => (tr!("The title says something else"), tr!("Other title")),
        Doubt::WhichConcert => (
            tr!("Your file doesn't say which concert"),
            tr!("Which concert?"),
        ),
        Doubt::WhichRecording => (tr!("Your file doesn't name who plays"), tr!("Who plays?")),
        Doubt::Album(Version::Live) if all(|d| matches!(d, Doubt::Album(Version::Live))) => {
            (tr!("Found only on a live album"), tr!("Live album"))
        }
        Doubt::Album(_) => (
            tr!("Found only on another kind of album"),
            tr!("Other album"),
        ),
        Doubt::Video => (tr!("Found only as a video"), tr!("Video")),
        Doubt::CommonTitle => (
            tr!("Many albums have a song of this name"),
            tr!("Common title"),
        ),
        Doubt::NoLength if offers.len() == 1 => (
            tr!("Your file doesn't give the song length"),
            tr!("No length"),
        ),
        Doubt::NoLength => (
            tr!("Your file has no length, and more than one version fits"),
            tr!("No length"),
        ),
    }
}

/// About how long the search for so many songs takes.
pub(super) fn minutes(songs: usize) -> usize {
    let pace = featherplay_controller::playlist_import::PACE.as_secs_f64();
    let seconds = songs as f64 * pace;
    if seconds < 30. {
        0
    } else {
        (seconds / 60.).ceil() as usize
    }
}

pub(super) fn part(n: usize, of: usize) -> String {
    tr!("{} of {}", count(n as u64), count(of as u64))
}

pub(super) fn minutes_left(songs: usize) -> String {
    match minutes(songs) {
        0 => String::new(),
        1 => tr!("About a minute left").to_owned(),
        n => tr!("About {} minutes left", n),
    }
}

/// Under the name of an import in the library.
pub(super) fn line(stand: &Stand, wish: &Wish) -> String {
    if wish.deleted && *stand != Stand::Other {
        return tr!("Playlist deleted").to_owned();
    }
    let counts = &wish.counts();
    let seen = (counts.all - counts.waits) as u64;
    let (n, of) = (count(seen), count(counts.all as u64));
    match stand {
        Stand::Runs | Stand::Rests(_) => tr!("Finding songs, {} of {}", n, of),
        Stand::Away => tr!("Waiting for a connection, {} of {} songs", n, of),
        Stand::Offline | Stand::Stopped => tr!("Import not finished, {} of {} songs", n, of),
        Stand::Writes(done, of) => {
            let (n, of) = (count(*done as u64), count(*of as u64));
            tr!("Adding songs, {} of {}", n, of)
        }
        Stand::Checks(_) => tr!("Checking the playlist…").to_owned(),
        Stand::Half(..) if wish.pending() => tr!("No answer from the music service").to_owned(),
        Stand::Half(..) if wish.lacks().is_none() => tr!("Adding songs stopped").to_owned(),
        Stand::Half(done, of) => {
            let has = wish
                .writing
                .as_ref()
                .and_then(|w| w.measured)
                .unwrap_or(*done);
            crate::playlists::copy::counted(has, *of)
        }
        Stand::Unseen => tr!("In your library, but not checked yet").to_owned(),
        Stand::Lost => tr!("No answer from the music service").to_owned(),
        Stand::Done if wish.exact() && wish.unasked() => {
            let songs = count(counts.ready as u64);
            tr!("{} songs from your file, not in your library yet", songs)
        }
        Stand::Done => {
            let found = count(counts.ready as u64);
            tr!("{} of {} songs found, not in your library yet", found, of)
        }
        Stand::Written => {
            let open = count(open(counts) as u64);
            tr!("In your library, {} still open", open)
        }
        Stand::Other => tr!("This import belongs to another account").to_owned(),
    }
}

/// How many songs of a playlist that was made a person can still do something about.
pub(super) fn open(counts: &Counts) -> usize {
    counts.waits + counts.check + counts.missing + counts.failed + counts.new
}

/// What a row says of its song, for a reader.
pub(super) fn state(s: &super::State, at: usize, item: &Item) -> String {
    use featherplay_controller::playlist_import::State::*;
    if item.added() {
        return tr!("Added").to_owned();
    }
    if item.unconfirmed() {
        return tr!("Not confirmed").to_owned();
    }
    match &item.state {
        Waits => tr!("Not searched yet").to_owned(),
        Sure(_) if item.unasked() => tr!("From your file").to_owned(),
        Sure(_) => tr!("Found").to_owned(),
        Check(_) => format!("{}. {}", tr!("To check"), reason(s, at, item).0),
        Missing => tr!("Not found").to_owned(),
        Failed => tr!("Not looked up").to_owned(),
        Chosen { .. } => tr!("Chosen").to_owned(),
        LeftOut(_) => tr!("Left out").to_owned(),
    }
}
