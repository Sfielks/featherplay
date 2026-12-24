//! Playlists out of a file that another app or service wrote. Pure and offline: `read` turns
//! the file's bytes into lists of songs as the file names them, and `decide` says which of the
//! catalogue's answers is such a song: sure, doubtful with the reasons, or missing.

mod csv;
mod matching;
mod read;
mod words;

pub use matching::{Answer, Candidate, Doubt, MAX_ANSWERS, Verdict, decide};
pub use read::{MAX_BYTES, MAX_LETTERS, MAX_SONGS, read};
pub use words::Version;

/// A song as a file names it. What the file doesn't say is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
}

impl Import {
    /// Artists for titles and titles for artists, in every song that has both.
    pub fn swap_sides(&mut self) {
        for song in self.lists.iter_mut().flat_map(|l| &mut l.songs) {
            if !song.artist.is_empty() {
                std::mem::swap(&mut song.title, &mut song.artist);
            }
        }
    }
}

/// Rows of the file that are no song in `Import::lists`, to be told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Albums, artists, podcast episodes and files of the other service's own.
    pub not_songs: usize,
    /// No title that could be read.
    pub no_title: usize,
    /// A name of more than `MAX_LETTERS`.
    pub too_long: usize,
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
