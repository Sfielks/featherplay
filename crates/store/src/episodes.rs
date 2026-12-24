//! Local podcast resume points, kept apart from the last queue and the play log.

use std::{fs, io};

use featherplay_core::player::EpisodeMarks;

use crate::{Paths, atomic, json_where};

pub fn load(paths: &Paths) -> EpisodeMarks {
    let path = paths.config.join("episodes.json");
    // Even 256 entries of the longest accepted, fully escaped keys fit this limit.
    let read = || atomic::read_cache(&path, 512 * 1024);
    let mut marks: EpisodeMarks = atomic::parse_or_set_aside(
        &path,
        atomic::PATIENCE,
        atomic::held_by_another,
        read,
        |bytes| serde_json::from_slice(bytes).map_err(|e| json_where(&e)),
    )
    .unwrap_or_default();
    if paths
        .config
        .join("episodes.invalid")
        .try_exists()
        .unwrap_or(true)
    {
        marks.forget_signed_in();
    }
    marks
}

pub fn save(marks: &EpisodeMarks, paths: &Paths) -> io::Result<()> {
    let path = paths.config.join("episodes.json");
    if atomic::is_held(&path) {
        // The file keeps the marks it had, so a marker against them stays too.
        return Ok(());
    }
    let bytes = serde_json::to_vec(marks).map_err(io::Error::other)?;
    atomic::write(&path, &bytes)?;
    remove(&paths.config.join("episodes.invalid"))
}

/// Before replacing a login, make the preceding account's file unreadable to the
/// next start, even if the app stops before the new account reaches the player.
pub fn invalidate(paths: &Paths) -> io::Result<()> {
    let path = paths.config.join("episodes.json");
    if path.try_exists().is_ok_and(|exists| !exists) {
        return Ok(());
    }
    let marker = paths.config.join("episodes.invalid");
    if marker.try_exists().unwrap_or(false) {
        return Ok(());
    }
    atomic::write(&marker, b"").or_else(|_| remove(&path))
}

fn remove(path: &std::path::Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
