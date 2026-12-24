//! What the user chose for a song's lyrics, per video id: the timing ("0.5 s later", or a
//! speed and an offset synced by tapping) and a pick in "Choose other lyrics" (an LRCLIB
//! record, or none at all): `{config}/lyrics.json`. Kept on this PC only; nothing about the
//! account. A song with none of these isn't stored. At most `CAP` songs; the ones changed
//! longest ago go first.
//!
//! Read leniently, as a hand-edited file or a newer featherplay's may hold anything: an
//! offset past `MAX_OFFSET_MS` is clamped and one that isn't a number is 0, a speed outside
//! `MIN_SPEED..=MAX_SPEED` is clamped and one that isn't a number is 1, a pick this build
//! doesn't know is no pick, and a song entry that can't be read is skipped; a file that
//! isn't JSON at all is no choices. Never an error. Builds before the speed ignore its key
//! and read the offset alone (clamped to their 10 s).

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Paths, atomic};

/// Songs kept. A pick holds its words (a few kB); a nudge alone is a few bytes.
pub const CAP: usize = 1000;
/// The most the lines move either way with the menu's − and +, in milliseconds.
pub const MAX_NUDGE_MS: i32 = 10_000;
/// The most a song's offset may be, in milliseconds: synced by tapping, an extended intro
/// moves the lines further than − and + do.
pub const MAX_OFFSET_MS: i32 = 60_000;
/// The slowest and fastest a song's lines may be stretched (as `featherplay_lyrics::tap`
/// keeps them).
pub const MIN_SPEED: f64 = 0.8;
pub const MAX_SPEED: f64 = 1.25;
/// The speed's precision as kept: a ten-thousandth, 0.03 s over five minutes.
pub const SPEED_STEP: f64 = 1e-4;

/// One song's choices. The lines play at `speed × their time + nudge_ms` in the song.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LyricsChoice {
    /// How much later (positive) or sooner (negative) the lines show, in milliseconds, on
    /// top of any `[offset:]` their LRC carries: the menu's − and + move it, and syncing by
    /// tapping sets it.
    #[serde(
        default,
        skip_serializing_if = "is_zero",
        deserialize_with = "lenient_nudge"
    )]
    pub nudge_ms: i32,
    /// How much the lines' times are stretched (above 1: the song is slower than they were
    /// timed for), set by syncing by tapping; 1 otherwise.
    #[serde(
        default = "one",
        skip_serializing_if = "is_one",
        deserialize_with = "lenient_speed"
    )]
    pub speed: f64,
    /// The song was synced by tapping: lines timed for another version of it, shown untimed
    /// on their own, show timed again with this timing.
    #[serde(
        default,
        skip_serializing_if = "std::ops::Not::not",
        deserialize_with = "lenient_bool"
    )]
    pub tapped: bool,
    /// The lyrics picked for the song instead of the automatic match.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_pick"
    )]
    pub pick: Option<LyricsPick>,
}

impl Default for LyricsChoice {
    fn default() -> LyricsChoice {
        LyricsChoice {
            nudge_ms: 0,
            speed: 1.0,
            tapped: false,
            pick: None,
        }
    }
}

fn is_zero(n: &i32) -> bool {
    *n == 0
}

fn one() -> f64 {
    1.0
}

fn is_one(f: &f64) -> bool {
    *f == 1.0
}

/// A whole number of milliseconds, clamped to `MAX_OFFSET_MS` either way; anything else 0.
fn lenient_nudge<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let ms = value
        .as_i64()
        .or_else(|| value.as_f64().filter(|f| f.is_finite()).map(|f| f as i64))
        .unwrap_or(0)
        .clamp(i64::from(-MAX_OFFSET_MS), i64::from(MAX_OFFSET_MS));
    Ok(i32::try_from(ms).unwrap_or(0))
}

/// A number clamped to `MIN_SPEED..=MAX_SPEED`; anything else 1.
fn lenient_speed<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_f64()
        .filter(|f| f.is_finite())
        .map_or(1.0, |f| f.clamp(MIN_SPEED, MAX_SPEED)))
}

/// `true`, or else `false`.
fn lenient_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_bool() == Some(true))
}

/// A pick this build knows; anything else is no pick (the automatic match).
fn lenient_pick<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<LyricsPick>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// What "Choose other lyrics" picked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LyricsPick {
    /// "None of these": no lyrics for this song.
    None,
    /// An LRCLIB record, its words kept as LRCLIB gave them, so it shows without asking.
    Lrclib {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        synced: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plain: Option<String>,
        /// The optional word timing, so a manual choice stays usable offline: empty when
        /// LRCLIB has none for the record, missing when it wasn't asked for yet (a pick
        /// 0.11.1 kept).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lyricsfile: Option<Arc<str>>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    id: String,
    #[serde(flatten)]
    choice: LyricsChoice,
}

/// The file as written: the songs borrowed, not copied.
#[derive(Serialize)]
struct File<'a> {
    songs: &'a [Entry],
}

/// The file as read: each entry on its own, so one that can't be read is skipped alone.
#[derive(Deserialize)]
struct RawFile {
    #[serde(default)]
    songs: Vec<serde_json::Value>,
}

/// The choices in memory, oldest change first. Cheap to clone, to save it off the
/// caller's thread.
#[derive(Clone, Debug)]
pub struct LyricsChoices {
    path: PathBuf,
    songs: Vec<Entry>,
}

impl LyricsChoices {
    /// The choices saved last; none if there's no file, or if it can't be used: then the
    /// next save doesn't overwrite it (`atomic::read_or_set_aside`). A song's entry that can't be read is skipped.
    pub fn load(paths: &Paths) -> LyricsChoices {
        let path = paths.config.join("lyrics.json");
        let songs = atomic::read_or_set_aside(&path, |b| {
            serde_json::from_slice::<RawFile>(b).map_err(|e| crate::json_where(&e))
        })
        .map(|f| {
            f.songs
                .into_iter()
                .filter_map(|e| serde_json::from_value::<Entry>(e).ok())
                .collect()
        })
        .unwrap_or_default();
        LyricsChoices { path, songs }
    }

    /// No choices, whatever is saved: the next save replaces it.
    pub fn none(paths: &Paths) -> LyricsChoices {
        LyricsChoices {
            path: paths.config.join("lyrics.json"),
            songs: Vec::new(),
        }
    }

    /// `id`'s choices; the defaults (on time, the automatic match) when it has none.
    pub fn get(&self, id: &str) -> LyricsChoice {
        self.songs
            .iter()
            .rev()
            .find(|e| e.id == id)
            .map(|e| e.choice.clone())
            .unwrap_or_default()
    }

    /// Sets `id`'s choices as the newest change; the defaults forget the song. Past `CAP`,
    /// the oldest go. The speed is kept to `SPEED_STEP` (a few milliseconds over a song),
    /// as JSON reads a short decimal back exactly and a long one not always.
    pub fn set(&mut self, id: &str, mut choice: LyricsChoice) {
        // Divided, not multiplied by the step: the nearest double to the decimal, as JSON
        // reads it back.
        choice.speed = (choice.speed / SPEED_STEP).round() / (1.0 / SPEED_STEP).round();
        choice.speed = choice.speed.clamp(MIN_SPEED, MAX_SPEED);
        self.songs.retain(|e| e.id != id);
        if choice != LyricsChoice::default() {
            self.songs.push(Entry {
                id: id.to_owned(),
                choice,
            });
        }
        let over = self.songs.len().saturating_sub(CAP);
        self.songs.drain(..over);
    }

    /// Whether a file of choices is there (without reading it): `save` removes it once it
    /// holds none.
    pub fn saved(paths: &Paths) -> bool {
        paths.config.join("lyrics.json").is_file()
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    /// Forgets every song's choices.
    pub fn clear(&mut self) {
        self.songs.clear();
    }

    /// Writes the choices (atomically, so a crash leaves the old file), or removes the file
    /// when there are none.
    pub fn save(&self) -> io::Result<()> {
        if self.songs.is_empty() {
            return atomic::remove(&self.path);
        }
        let file = File { songs: &self.songs };
        let bytes = serde_json::to_vec(&file).map_err(io::Error::other)?;
        atomic::write(&self.path, &bytes)
    }
}
