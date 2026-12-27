//! Playlists out of a file that another app or service wrote. `read` turns
//! the file's bytes into lists of songs as the file names them, and `decide` says which of the
//! catalogue's answers is such a song: sure, doubtful with the reasons, or missing. Both are
//! pure. `search` asks the catalogue for one song after another, and `Job` keeps an import.

mod csv;
mod matching;
mod read;
mod search;
mod state;
mod words;

pub use matching::{Answer, Candidate, Doubt, First, MAX_ANSWERS, Verdict, decide};
pub use read::{MAX_BYTES, MAX_LETTERS, MAX_SONGS, read};
pub use search::{Catalogue, PACE, REST, Step, by_hand, search};
pub use state::{
    Counts, Delivery, FirstChoice, Found, Item, Job, Missing, Offer, Save, State, Status, Wish,
    Writing,
};
pub use words::Version;

use serde::{Deserialize, Serialize};

/// A song as a file names it. What the file doesn't say is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Song {
    /// Empty only when the file has just the song's `id`.
    pub title: String,
    /// All of them, joined as the file joins them.
    pub artist: String,
    pub album: String,
    pub seconds: Option<u32>,
    /// The recording's code, in capitals: `USUG11601012`.
    pub isrc: Option<String>,
    /// The song's own id here: there is nothing to look for.
    pub id: Option<String>,
}

impl Song {
    /// What a search for it asks.
    pub fn words(&self) -> String {
        format!("{} {}", self.title, self.artist).trim().to_owned()
    }
}

/// Which other recording a title says it is.
pub fn version_in(title: &str) -> Option<Version> {
    words::Title::new(title).versions.first().copied()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    /// The file's name when nothing in it names the list.
    pub name: String,
    /// At least one.
    pub songs: Vec<Song>,
}

/// What a file holds, in its own order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    /// At least one.
    pub lists: Vec<List>,
    pub left_out: LeftOut,
    /// Nothing in the file says which side is the artist's: `swap_sides` turns them round.
    pub sides_guessed: bool,
    /// The file has titles and doesn't say whose. What the columns that can be the artist's
    /// have, for every song in order: `take_artist` says which it is.
    pub artists: Vec<Vec<String>>,
}

impl Import {
    /// The column at `one` is the artist's, or none of them is.
    pub fn take_artist(&mut self, one: Option<usize>) {
        let mut artists = std::mem::take(&mut self.artists);
        let Some(one) = one.filter(|one| *one < artists.len()) else {
            return;
        };
        let songs = self.lists.iter_mut().flat_map(|l| &mut l.songs);
        for (song, artist) in songs.zip(artists.swap_remove(one)) {
            if artist.chars().count() <= MAX_LETTERS {
                song.artist = artist;
            }
        }
    }

    /// Artists for titles and titles for artists, in every song that has both.
    pub fn swap_sides(&mut self) {
        for song in self.lists.iter_mut().flat_map(|l| &mut l.songs) {
            if !song.artist.is_empty() {
                std::mem::swap(&mut song.title, &mut song.artist);
            }
        }
    }
}

/// Rows of the file that are no song in `Import::lists`: albums, artists, podcast episodes,
/// lines without a title, and names of more than `MAX_LETTERS`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    pub count: usize,
    /// The first ones, shortened. An empty line stands for a network address.
    pub lines: Vec<String>,
}

/// Why a file gave no list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// More than `MAX_BYTES`.
    TooLarge,
    /// More than `MAX_SONGS` rows.
    TooManySongs,
    /// A zip, or a spreadsheet, which is one too.
    Packed,
    /// No form that is known here.
    NotAList,
    /// A known form without a song in it.
    NoSongs,
}
