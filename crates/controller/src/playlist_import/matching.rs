//! Which of the catalogue's answers is the song a file names. A song is sure only when nothing
//! is left over: every word, every bracket and every name is accounted for, and the length
//! agrees. What is only alike is asked. The order of the answers is never a reason.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use featherplay_core::model::{Track, VideoType};
use serde::{Deserialize, Serialize};

use super::Song;
use super::words::{
    Script, Title, Version, album_versions, is_composer, is_tail, likeness, names, plain, script,
};

/// The most answers a doubt is asked with.
pub const MAX_ANSWERS: usize = 5;

/// Two lengths of one recording can be this far apart, in seconds.
const SAME_LENGTH: u32 = 3;
/// Without a length in the file, the lengths of the songs that fit can be this far apart.
const FITTING_LENGTHS: u32 = 10;

/// What a first match would ask us to accept. Only a gap in the file
/// qualifies for the smaller of the two choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    NoLength,
    Live,
    Video,
    Other,
}

pub(super) fn first(wanted: &Song, offers: &[super::Offer]) -> First {
    let Some((one, others)) = offers.split_first() else {
        return First::Other;
    };
    let track = &one.track;
    if matches!(
        track.video_type,
        VideoType::MusicVideo | VideoType::UserVideo
    ) {
        return First::Video;
    }
    let a = Answer::from(track);
    let answer = Side::new(&a.title, &a.artist, &a.album, a.seconds);
    if answer.title.versions.contains(&Version::Live) {
        return First::Live;
    }
    // NoLength can also mean the catalogue omitted it. CommonTitle and
    // WhichRecording are real ambiguities even when the file has no album.
    let Some(seconds) = a.seconds else {
        return First::Other;
    };
    if one.doubts != [Doubt::NoLength]
        || a.video
        || wanted.seconds.is_some()
        || wanted.title.trim().is_empty()
        || wanted.id.is_some()
    {
        return First::Other;
    }
    let song = Side::new(&wanted.title, &wanted.artist, &wanted.album, wanted.seconds);
    // Also look for unbracketed versions, even when both titles say the same thing.
    if judge(&song, &answer, false).fit != Fit::NoLength
        || !song.album.is_empty() && !song.same_album(&answer)
        || super::words::marked(&answer.title_plain)
        || !album_versions(&answer.title_plain).is_empty()
        || !album_versions(&answer.album).is_empty()
        || !answer.title.others.is_empty()
    {
        return First::Other;
    }
    let (mut short, mut long) = (seconds, seconds);
    for offer in others.iter().filter(|o| o.doubts == [Doubt::NoLength]) {
        let Some(s) = Answer::from(&offer.track).seconds else {
            return First::Other;
        };
        short = short.min(s);
        long = long.max(s);
    }
    if long - short > FITTING_LENGTHS {
        return First::Other;
    }
    First::NoLength
}
/// Below these a title or an artist is somebody else's.
const LIKE_TITLE: f64 = 0.72;
const LIKE_ARTIST: f64 = 0.55;

/// A song or a video the catalogue answered with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub title: String,
    /// All of them, with commas or "&" between.
    pub artist: String,
    pub album: String,
    pub seconds: Option<u32>,
    /// Not a song of the catalogue. It's never sure.
    pub video: bool,
}

impl From<&Track> for Answer {
    fn from(track: &Track) -> Self {
        let artists: Vec<&str> = track.artists.iter().map(|a| a.name.as_str()).collect();
        Self {
            title: track.title.clone(),
            artist: artists.join(", "),
            album: track
                .album
                .as_ref()
                .map(|a| a.title.clone())
                .unwrap_or_default(),
            seconds: track
                .duration
                .and_then(|d| u32::try_from(d.as_secs()).ok())
                .filter(|&s| s > 0),
            video: track.video_type != VideoType::Song,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// This answer, by its place.
    Sure(usize),
    /// This answer of the search for the file's code.
    SureByCode(usize),
    /// Up to `MAX_ANSWERS`, the nearest first.
    Doubtful(Vec<Candidate>),
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Its place among the answers.
    pub at: usize,
    /// Why it isn't sure, the weightiest first. Never empty.
    pub doubts: Vec<Doubt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doubt {
    /// One is live, a remix, sped up... and the other isn't, or in another way.
    OtherVersion,
    /// By so many seconds.
    OtherLength(u32),
    OtherArtist,
    /// The file names no artist.
    NoArtist,
    OtherTitle,
    /// The same artist and length, and a title that can't be compared.
    OtherScript,
    /// One has a bracket the other hasn't: "(Taylor's Version)", "(Reprise)".
    MoreWords,
    /// Both are live, and it isn't said that it was the same evening.
    WhichConcert,
    /// The file names only the composer.
    WhichRecording,
    /// Only one of the two is on an album whose name says it.
    Album(Version),
    Video,
    /// "Intro", and the albums differ.
    CommonTitle,
    /// One of the two has no length, and the answers don't settle it.
    NoLength,
}

/// How far an answer fits. The better ones are greater.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    No,
    Doubtful,
    /// Sure but for the length, which the file doesn't have.
    NoLength,
    Sure,
}

/// The verdict on `wanted` over the answers of a search for its title and artist. `by_code`
/// has the answers of a second search, for its `isrc`, worth asking for only when the first
/// one isn't sure; they count only when sure, with a length.
pub fn decide(wanted: &Song, answers: &[Answer], by_code: &[Answer]) -> Verdict {
    let song = Side::new(&wanted.title, &wanted.artist, &wanted.album, wanted.seconds);
    let judged: Vec<(Side, Judged)> = answers
        .iter()
        .map(|a| {
            let answer = Side::new(&a.title, &a.artist, &a.album, a.seconds);
            let judged = judge(&song, &answer, a.video);
            (answer, judged)
        })
        .collect();
    let mut order: Vec<usize> = (0..judged.len())
        .filter(|&i| judged[i].1.fit != Fit::No)
        .collect();
    order.sort_by_key(|&i| (Reverse(judged[i].1.fit), Reverse(judged[i].1.points)));

    let best = order.first().map(|&i| judged[i].1.fit);
    if best == Some(Fit::Sure) {
        return Verdict::Sure(order[0]);
    }
    if best == Some(Fit::NoLength)
        && let Some(at) = without_length(&song, &judged, &order)
    {
        return Verdict::Sure(at);
    }
    let by_code = by_code.iter().position(|a| {
        let answer = Side::new(&a.title, &a.artist, &a.album, a.seconds);
        judge(&song, &answer, a.video).fit == Fit::Sure
    });
    if let Some(at) = by_code {
        return Verdict::SureByCode(at);
    }
    if order.is_empty() {
        return Verdict::Missing;
    }
    let candidates = order.into_iter().take(MAX_ANSWERS).map(|at| Candidate {
        at,
        doubts: judged[at].1.doubts.clone(),
    });
    Verdict::Doubtful(candidates.collect())
}

/// Without a length, the song of its album is sure. If the file names no album, two songs
/// that fit and last the same are, on albums that are known: one alone could be any recording.
fn without_length(song: &Side, judged: &[(Side, Judged)], order: &[usize]) -> Option<usize> {
    let fits = || {
        order
            .iter()
            .copied()
            .filter(|&i| judged[i].1.fit == Fit::NoLength)
    };
    let own: Vec<usize> = fits().filter(|&i| song.same_album(&judged[i].0)).collect();
    let on_album = !own.is_empty();
    let known = |i: &usize| !judged[*i].0.album.is_empty();
    let fitting: Vec<usize> = if on_album {
        own
    } else {
        fits().filter(known).collect()
    };
    let lengths: Vec<u32> = fitting
        .iter()
        .filter_map(|&i| judged[i].0.seconds)
        .collect();
    let (short, long) = (lengths.iter().min()?, lengths.iter().max()?);
    (long - short <= FITTING_LENGTHS && (on_album || (lengths.len() > 1 && song.album.is_empty())))
        .then(|| fitting[0])
}

/// What the file or the catalogue says of a song, taken apart.
struct Side {
    title: Title,
    title_as_written: String,
    title_plain: String,
    /// The title's own words in a row.
    name: String,
    names: Vec<String>,
    /// The artist line says "&" or "and": the names are of people who sing together.
    together: bool,
    /// As `plain` has it; empty when none is said.
    album: String,
    album_words: Vec<String>,
    seconds: Option<u32>,
}

impl Side {
    fn new(title: &str, artist: &str, album: &str, seconds: Option<u32>) -> Self {
        let parts = Title::new(title);
        Self {
            title_as_written: title.trim().to_lowercase(),
            title_plain: plain(title, false),
            name: parts.words.join(" "),
            title: parts,
            names: names(artist),
            together: artist.contains('&')
                || artist
                    .split_whitespace()
                    .any(|w| w.eq_ignore_ascii_case("and")),
            album: plain(album, false),
            album_words: Title::new(album).words,
            seconds: seconds.filter(|&s| s > 0),
        }
    }

    fn same_album(&self, other: &Self) -> bool {
        !self.album.is_empty() && !other.album.is_empty() && self.album_words == other.album_words
    }

    /// The versions that its album says. One with the song's own name says nothing more.
    fn album_says(&self) -> BTreeSet<Version> {
        if self.album == self.title_plain {
            return BTreeSet::new();
        }
        album_versions(&self.album)
    }

    /// The artists and the guests the title names.
    fn everyone(&self) -> Vec<&String> {
        self.names.iter().chain(&self.title.guests).collect()
    }
}

struct Judged {
    fit: Fit,
    /// Only to put answers of one `fit` in order, in hundredths.
    points: i64,
    doubts: Vec<Doubt>,
}

/// One answer against the wanted song.
fn judge(song: &Side, answer: &Side, video: bool) -> Judged {
    let (a, b) = (&song.title, &answer.title);
    let apart = song.seconds.zip(answer.seconds).map(|(x, y)| x.abs_diff(y));
    let same_length = apart.is_some_and(|d| d <= SAME_LENGTH);

    // The title, and the brackets that only one of the two has.
    let mut same_title = if a.words.is_empty() || b.words.is_empty() {
        song.title_as_written == answer.title_as_written
    } else {
        same_words(&a.words, &b.words)
    };
    let mut more = [
        a.others.difference(&b.others).collect::<Vec<_>>(),
        b.others.difference(&a.others).collect(),
    ];
    if !a.words.is_empty() && a.flat == b.flat {
        same_title = true;
        more = [Vec::new(), Vec::new()];
    }
    let scripts = [script(&song.name), script(&answer.name)];
    let other_script = scripts[0].is_some() && scripts[1].is_some() && scripts[0] != scripts[1];
    // "강남스타일 (Gangnam Style)": the bracket is the title in the other script.
    if !same_title && other_script {
        if let Some(at) = more[1].iter().position(|words| **words == a.words) {
            same_title = true;
            more[1].remove(at);
        } else if let Some(at) = more[0].iter().position(|words| **words == b.words) {
            same_title = true;
            more[0].remove(at);
        }
    }
    // "Gangnam Style (강남스타일)": one says it once more in another script.
    if same_length {
        let again = |words: &[String], of: Option<Script>| {
            let text = words.join(" ");
            of == Some(Script::Latin) && script(&text) == Some(Script::Other) && !is_tail(&text)
        };
        let said = [0, 1].map(|i| more[i].iter().any(|words| again(words, scripts[i])));
        if said[0] != said[1] {
            for i in [0, 1] {
                more[i].retain(|words| !again(words, scripts[i]));
            }
        }
    }
    let more_words = more.iter().any(|m| !m.is_empty());
    let like_title = match same_title {
        true => 1.0,
        false if a.words.is_empty() || b.words.is_empty() => 0.0,
        false => likeness(&song.name, &answer.name),
    };

    // The names: the same letters, or nothing. "The Weekend" is somebody else, and so is a
    // "Tribute to" somebody. Everybody whom the file names has to be there, but a guest on
    // the album that it names: without one it can be another recording. The file can leave one
    // out, as many do.
    let same_album = song.same_album(answer);
    let (all_a, all_b) = (song.everyone(), answer.everyone());
    let within = |x: &[&String], y: &[&String]| x.iter().all(|n| y.contains(n));
    let same_artist = match (song.names.first(), answer.names.first()) {
        (Some(first), Some(other_first)) => {
            answer.names.contains(first)
                && all_a.contains(&other_first)
                && (within(&all_a, &all_b)
                    || same_album && !song.together && within(&all_b, &all_a))
        }
        _ => false,
    };
    let like_artist = if same_artist {
        1.0
    } else if all_a.iter().any(|n| all_b.contains(n)) {
        0.9
    } else if song.names.is_empty() {
        0.6
    } else {
        all_a
            .iter()
            .flat_map(|x| all_b.iter().map(|y| likeness(x, y)))
            .fold(0.0, f64::max)
    };

    // The version. A place that only one of two live ones names is asked below.
    let live = a.versions.contains(&Version::Live);
    let one_place = a.version_words.is_empty() || b.version_words.is_empty();
    let same_version = a.versions == b.versions
        && (a.version_words == b.version_words || (live && a.versions.len() == 1 && one_place));
    // What only the album says. Two live albums are still two.
    let (albums_a, albums_b) = (song.album_says(), answer.album_says());
    let one = albums_a.symmetric_difference(&albums_b);
    let both = albums_a.intersection(&albums_b).filter(|_| !same_album);
    let hidden = one
        .chain(both)
        .find(|v| !a.versions.contains(v) && !b.versions.contains(v))
        .copied();

    let mut points = (5000.0 * like_title + 3000.0 * like_artist).round() as i64;
    points += if same_length { 1000 } else { 0 };
    points += if same_album { 600 } else { 0 };
    points += if video { 0 } else { 400 };
    // Two can be sure, with a guest and without. The one that says what the file says is first.
    let same_people = within(&all_a, &all_b) && within(&all_b, &all_a);
    points += if same_people { 200 } else { 0 };
    points += if a.flat == b.flat { 100 } else { 0 };
    points -= if same_version { 0 } else { 2500 };
    points -= if more_words { 500 } else { 0 };
    // Where the titles say the version, the word on the album decides nothing.
    points -= if hidden.is_some() && a.versions.is_empty() && b.versions.is_empty() {
        500
    } else {
        0
    };
    let judged = |fit, doubts| Judged {
        fit,
        points,
        doubts,
    };

    if !same_title && other_script && same_artist && same_version && same_length {
        return judged(Fit::Doubtful, vec![Doubt::OtherScript]);
    }
    if like_title < LIKE_TITLE || like_artist < LIKE_ARTIST {
        return judged(Fit::No, Vec::new());
    }
    let composer_only = !song.names.is_empty() && song.names.iter().all(|n| is_composer(n));
    let doubts: Vec<Doubt> = [
        (!same_version).then_some(Doubt::OtherVersion),
        apart.filter(|_| !same_length).map(Doubt::OtherLength),
        (!same_artist).then_some(if song.names.is_empty() {
            Doubt::NoArtist
        } else {
            Doubt::OtherArtist
        }),
        (!same_title).then_some(Doubt::OtherTitle),
        more_words.then_some(Doubt::MoreWords),
        // Two concerts can last the same to the second.
        (same_version && live && !same_album && one_place).then_some(Doubt::WhichConcert),
        (composer_only && !same_album).then_some(Doubt::WhichRecording),
        hidden.map(Doubt::Album),
        video.then_some(Doubt::Video),
        (same_title && !same_album && is_common(&song.name)).then_some(Doubt::CommonTitle),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !doubts.is_empty() {
        judged(Fit::Doubtful, doubts)
    } else if apart.is_none() {
        judged(Fit::NoLength, vec![Doubt::NoLength])
    } else {
        judged(Fit::Sure, Vec::new())
    }
}

/// Many songs of one artist can have these titles.
fn is_common(title: &str) -> bool {
    [
        "intro",
        "outro",
        "interlude",
        "skit",
        "untitled",
        "prelude",
        "prologue",
        "epilogue",
        "introduction",
        "overture",
    ]
    .contains(&title)
}

/// The same words. A `*` is any letter, if half of its word is there.
fn same_words(a: &[String], b: &[String]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            if x == y {
                return true;
            }
            let (x, y): (Vec<char>, Vec<char>) = (x.chars().collect(), y.chars().collect());
            let shown = |w: &[char]| w.iter().filter(|c| **c != '*').count();
            x.len() == y.len()
                && x.iter()
                    .zip(&y)
                    .all(|(p, q)| p == q || *p == '*' || *q == '*')
                && shown(&x).min(shown(&y)) * 2 >= x.len()
        })
}
