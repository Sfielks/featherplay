//! `read`: which form a file has, and the songs it names.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use super::csv::Rows;
use super::{Import, LeftOut, List, Song, Unreadable};
use crate::link::id_chars;

pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// Rows that are no songs count too.
pub const MAX_SONGS: usize = 10_000;
/// In a title, the artists, an album or a list's name.
pub const MAX_LETTERS: usize = 500;

/// How many rows are looked at to tell a file's form.
const SAMPLE: usize = 20;

/// The lists in a file: CSV by the names of its columns, tabs, Google Takeout, Spotify's data
/// file, M3U, or lines of "artist - title". `file_name` names a list the file doesn't.
pub fn read(bytes: &[u8], file_name: &str) -> Result<Import, Unreadable> {
    if bytes.len() > MAX_BYTES {
        return Err(Unreadable::TooLarge);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return Err(Unreadable::Packed);
    }
    let text = decode(bytes);
    let text = text.trim_matches([' ', '\r', '\n']);
    if text.is_empty() {
        return Err(Unreadable::NoSongs);
    }
    if text.contains('\0') {
        return Err(Unreadable::NotAList);
    }
    let mut found = Found::new(file_name);
    let table = header(text);
    let names_artists = table.as_ref().is_some_and(|(_, c)| c.artist.is_some());
    if text.starts_with('{') {
        found.spotify_data(text)?;
    } else if text.starts_with("#EXTM3U") || text.starts_with("#EXTINF:") {
        found.m3u(text)?;
    } else if !names_artists && is_takeout(text) {
        found.takeout(text)?;
    } else if let Some((separator, columns)) = table {
        found.table(text, separator, &columns, true)?;
    } else if mostly_two_sides(text) {
        found.lines(text)?;
    } else if let Some(separator) = bare_table(text) {
        found.sides_guessed = true;
        found.table(text, separator, &Columns::BARE, false)?;
    } else {
        return Err(Unreadable::NotAList);
    }
    found.lists.retain(|l| !l.songs.is_empty());
    if found.lists.is_empty() {
        return Err(Unreadable::NoSongs);
    }
    Ok(Import {
        lists: found.lists,
        left_out: found.left_out,
        sides_guessed: found.sides_guessed,
    })
}

/// UTF-8, UTF-16 with its mark, else Windows-1252.
fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units = rest.as_chunks::<2>().0.iter().map(|&b| unit(b));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect::<String>()
    };
    if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        return Cow::Owned(utf16(rest, u16::from_le_bytes));
    }
    if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        return Cow::Owned(utf16(rest, u16::from_be_bytes));
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().map(|&b| windows_1252(b)).collect()),
    }
}

fn windows_1252(byte: u8) -> char {
    /// 0x80 to 0x9F; the rest is Latin-1.
    const HIGH: [char; 32] = [
        '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž',
        '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{FFFD}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// Where a table has what.
#[derive(Default)]
struct Columns {
    title: Option<usize>,
    artist: Option<usize>,
    album: Option<usize>,
    list: Option<usize>,
    isrc: Option<usize>,
    id: Option<usize>,
    /// The column that says song, album or artist.
    kind: Option<usize>,
    length: Option<usize>,
    /// `length` is in milliseconds.
    millis: bool,
}

impl Columns {
    /// Two or three columns without a header.
    const BARE: Self = Self {
        title: Some(0),
        artist: Some(1),
        album: Some(2),
        list: None,
        isrc: None,
        id: None,
        kind: None,
        length: None,
        millis: false,
    };

    /// By the header's words, their letters only: "Artist Name(s)" is `artistnames`. The ids
    /// and addresses of other services aren't looked at.
    fn named(header: &[String]) -> Self {
        let header: Vec<String> = header
            .iter()
            .map(|h| {
                let letters = h.chars().filter(|c| c.is_alphabetic());
                letters.flat_map(char::to_lowercase).collect()
            })
            .collect();
        let at = |names: &[&str]| {
            names
                .iter()
                .find_map(|name| header.iter().position(|h| h == name))
        };
        let millis = at(&["trackdurationms", "durationms"]);
        Self {
            title: at(&[
                "trackname",
                "tracktitle",
                "songname",
                "title",
                "song",
                "name",
            ]),
            artist: at(&["artistnames", "artistname", "artists", "artist"]),
            album: at(&["albumname", "albumtitle", "album"]),
            list: at(&["playlistname", "playlist"]),
            isrc: at(&["isrc"]),
            id: at(&["videoid"]),
            kind: at(&["type"]),
            length: millis.or_else(|| at(&["duration", "length", "time"])),
            millis: millis.is_some(),
        }
    }

    fn count(&self) -> usize {
        [
            self.title,
            self.artist,
            self.album,
            self.list,
            self.isrc,
            self.id,
            self.kind,
            self.length,
        ]
        .iter()
        .flatten()
        .count()
    }
}

/// The table's separator and columns, if its first row names them.
fn header(text: &str) -> Option<(char, Columns)> {
    let mut best: Option<(char, Columns)> = None;
    for separator in [',', ';', '\t', '|'] {
        let Some(row) = rows(text, separator).next() else {
            continue;
        };
        let mut columns = Columns::named(&row);
        // The Music app writes its many columns' names in the person's language.
        if separator == '\t' && row.len() >= 20 && columns.artist.is_none() {
            columns = Columns {
                title: Some(0),
                artist: Some(1),
                album: Some(3),
                length: (row.len() == 31).then_some(11),
                ..Columns::default()
            };
        }
        if (columns.title.is_some() || columns.id.is_some())
            && best
                .as_ref()
                .is_none_or(|(_, b)| columns.count() > b.count())
        {
            best = Some((separator, columns));
        }
    }
    best
}

/// The rows that hold anything.
fn rows(text: &str, separator: char) -> impl Iterator<Item = Vec<String>> {
    Rows::new(text, separator).filter(|row| row.iter().any(|c| !c.is_empty()))
}

/// The separator of a table without a header: every row has as many columns, two at least.
fn bare_table(text: &str) -> Option<char> {
    ['\t', ';', ','].into_iter().find(|&separator| {
        let mut widths = rows(text, separator).take(SAMPLE).map(|row| row.len());
        let first = widths.next().unwrap_or(0);
        first >= 2 && widths.all(|w| w == first)
    })
}

/// The id and the time it was added, as Google Takeout lists a playlist's songs. The header is
/// in the person's language, and older files have rows about the playlist above it.
fn takeout_id(row: &[String]) -> Option<&str> {
    let [id, added, ..] = row else { return None };
    let year = added.as_bytes().first_chunk::<5>()?;
    (id.len() == 11 && id_chars(id) && year[..4].iter().all(u8::is_ascii_digit) && year[4] == b'-')
        .then_some(id)
}

fn is_takeout(text: &str) -> bool {
    rows(text, ',')
        .take(SAMPLE)
        .any(|row| takeout_id(&row).is_some())
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\r', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
}

/// "Artist - Title", cut at the first dash with a space on both sides, without the number of
/// a numbered list ("12. ").
fn two_sides(line: &str) -> Option<(&str, &str)> {
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let line = match digits.strip_prefix(['.', ')']) {
        Some(rest) if digits.len() < line.len() && rest.starts_with(' ') => rest,
        _ => line,
    };
    let (at, dash) = [" - ", " – ", " — "]
        .into_iter()
        .filter_map(|dash| Some((line.find(dash)?, dash)))
        .min()?;
    Some((line[..at].trim(), line[at + dash.len()..].trim()))
}

fn mostly_two_sides(text: &str) -> bool {
    let (mut all, mut with) = (0, 0);
    for line in lines(text) {
        all += 1;
        with += usize::from(two_sides(line).is_some());
    }
    with * 2 > all
}

/// `3:53`, `1:02:07`, `157s`, seconds, or milliseconds: when the column says so, or by the
/// size of the number. Nothing for no time at all and for more than a day.
fn seconds(text: &str, millis: bool) -> Option<u32> {
    let text = text.trim_end_matches(['s', 'S']).trim_end();
    // Some write whole numbers as "269186.0".
    let text = text.split_once('.').map_or(text, |(whole, _)| whole);
    let mut total: u64 = 0;
    let mut parts = 0;
    for part in text.split(':') {
        total = total * 60 + u64::from(part.parse::<u32>().ok()?);
        parts += 1;
        if parts > 3 {
            return None;
        }
    }
    if parts == 1 && (millis || total > 10_000) {
        total = (total + 500) / 1000;
    }
    u32::try_from(total)
        .ok()
        .filter(|s| (1..=86_400).contains(s))
}

/// Two letters of a country, three of the owner, seven digits.
fn isrc(text: &str) -> Option<String> {
    let code: String = text
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let bytes = code.as_bytes();
    (bytes.len() == 12
        && bytes[..2].iter().all(u8::is_ascii_uppercase)
        && bytes[2..5].iter().all(u8::is_ascii_alphanumeric)
        && bytes[5..].iter().all(u8::is_ascii_digit))
    .then_some(code)
}

/// The lists as they fill.
struct Found {
    /// For a list the file doesn't name.
    file: String,
    lists: Vec<List>,
    left_out: LeftOut,
    sides_guessed: bool,
    /// Songs and what was left out.
    rows: usize,
}

impl Found {
    fn new(file_name: &str) -> Self {
        let stem = Path::new(file_name).file_stem().unwrap_or_default();
        Self {
            file: clean(
                &stem
                    .to_string_lossy()
                    .chars()
                    .take(MAX_LETTERS)
                    .collect::<String>(),
            ),
            lists: Vec::new(),
            left_out: LeftOut::default(),
            sides_guessed: false,
            rows: 0,
        }
    }

    /// A new list. Without a name, or with an endless one, it's named as the file is.
    fn open(&mut self, name: &str) -> usize {
        let mut name = clean(name);
        if name.is_empty() || too_long(&name) {
            name.clone_from(&self.file);
        }
        self.lists.push(List {
            name,
            songs: Vec::new(),
        });
        self.lists.len() - 1
    }

    fn count_row(&mut self) -> Result<(), Unreadable> {
        self.rows += 1;
        if self.rows > MAX_SONGS {
            return Err(Unreadable::TooManySongs);
        }
        Ok(())
    }

    fn not_a_song(&mut self) -> Result<(), Unreadable> {
        self.left_out.not_songs += 1;
        self.count_row()
    }

    fn add(&mut self, list: usize, song: Song) -> Result<(), Unreadable> {
        self.count_row()?;
        let song = Song {
            title: clean(&song.title),
            artist: clean(&song.artist),
            album: clean(&song.album),
            ..song
        };
        if song.title.is_empty() && song.id.is_none() {
            self.left_out.no_title += 1;
        } else if [&song.title, &song.artist, &song.album]
            .into_iter()
            .any(|s| too_long(s))
        {
            self.left_out.too_long += 1;
        } else {
            self.lists[list].songs.push(song);
        }
        Ok(())
    }

    fn table(
        &mut self,
        text: &str,
        separator: char,
        columns: &Columns,
        header: bool,
    ) -> Result<(), Unreadable> {
        let mut by_name: HashMap<String, usize> = HashMap::new();
        for mut row in rows(text, separator).skip(usize::from(header)) {
            let mut take = |column: Option<usize>| {
                column
                    .and_then(|c| row.get_mut(c))
                    .map(std::mem::take)
                    .unwrap_or_default()
            };
            let kind = take(columns.kind).to_lowercase();
            if matches!(kind.as_str(), "album" | "albums" | "artist" | "artists") {
                self.not_a_song()?;
                continue;
            }
            let name = take(columns.list);
            let list = match by_name.get(&name) {
                Some(&list) => list,
                None => {
                    let list = self.open(&name);
                    by_name.insert(name, list);
                    list
                }
            };
            let song = Song {
                title: take(columns.title),
                artist: take(columns.artist),
                album: take(columns.album),
                seconds: seconds(&take(columns.length), columns.millis),
                isrc: isrc(&take(columns.isrc)),
                id: Some(take(columns.id)).filter(|id| id.len() == 11 && id_chars(id)),
            };
            self.add(list, song)?;
        }
        Ok(())
    }

    fn takeout(&mut self, text: &str) -> Result<(), Unreadable> {
        if let Some(name) = self.file.strip_suffix("-videos") {
            self.file = name.to_owned();
        }
        let list = self.open("");
        for row in rows(text, ',').skip_while(|row| takeout_id(row).is_none()) {
            let id = takeout_id(&row).map(str::to_owned);
            self.add(
                list,
                Song {
                    id,
                    ..Song::default()
                },
            )?;
        }
        Ok(())
    }

    fn lines(&mut self, text: &str) -> Result<(), Unreadable> {
        self.sides_guessed = true;
        let list = self.open("");
        for line in lines(text) {
            // A line without two sides has no title to trust.
            let (artist, title) = two_sides(line).unwrap_or_default();
            self.add(
                list,
                Song {
                    title: title.to_owned(),
                    artist: artist.to_owned(),
                    ..Song::default()
                },
            )?;
        }
        Ok(())
    }

    /// Only the lines that describe a song; the paths stay unread.
    fn m3u(&mut self, text: &str) -> Result<(), Unreadable> {
        let name = lines(text).find_map(|l| l.strip_prefix("#PLAYLIST:"));
        let list = self.open(name.unwrap_or_default());
        for info in lines(text).filter_map(|l| l.strip_prefix("#EXTINF:")) {
            let (length, song) = info.split_once(',').unwrap_or((info, ""));
            // Attributes can follow the length.
            let length = length.split(' ').next().unwrap_or_default();
            let (artist, title) = two_sides(song).unwrap_or(("", song));
            self.add(
                list,
                Song {
                    title: title.to_owned(),
                    artist: artist.to_owned(),
                    seconds: seconds(length, false),
                    ..Song::default()
                },
            )?;
        }
        Ok(())
    }

    /// `Playlist1.json`, or `YourLibrary.json` for the liked songs.
    fn spotify_data(&mut self, text: &str) -> Result<(), Unreadable> {
        #[derive(Deserialize)]
        struct Data {
            #[serde(default)]
            playlists: Vec<Playlist>,
            #[serde(default)]
            tracks: Vec<Track>,
        }
        #[derive(Deserialize)]
        struct Playlist {
            name: Option<String>,
            #[serde(default)]
            items: Vec<Item>,
        }
        /// An episode or a file of the person's own has no `track`.
        #[derive(Deserialize)]
        struct Item {
            track: Option<Track>,
        }
        #[derive(Deserialize)]
        struct Track {
            #[serde(rename = "trackName", alias = "track")]
            title: Option<String>,
            #[serde(rename = "artistName", alias = "artist")]
            artist: Option<String>,
            #[serde(rename = "albumName", alias = "album")]
            album: Option<String>,
        }
        let song = |track: Track| Song {
            title: track.title.unwrap_or_default(),
            artist: track.artist.unwrap_or_default(),
            album: track.album.unwrap_or_default(),
            ..Song::default()
        };

        let data: Data = serde_json::from_str(text).map_err(|_| Unreadable::NotAList)?;
        for playlist in data.playlists {
            let list = self.open(&playlist.name.unwrap_or_default());
            for item in playlist.items {
                match item.track {
                    Some(track) => self.add(list, song(track))?,
                    None => self.not_a_song()?,
                }
            }
        }
        if !data.tracks.is_empty() {
            let list = self.open("");
            for track in data.tracks {
                self.add(list, song(track))?;
            }
        }
        Ok(())
    }
}

/// On one line, without control characters.
fn clean(text: &str) -> String {
    text.replace(char::is_control, " ").trim().to_owned()
}

fn too_long(text: &str) -> bool {
    text.len() > MAX_LETTERS && text.chars().count() > MAX_LETTERS
}
