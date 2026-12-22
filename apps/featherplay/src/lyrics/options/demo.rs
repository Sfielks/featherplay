use featherplay_controller::fixtures::Fixtures;
use featherplay_core::model::Track;
use featherplay_lyrics::{Line, lrclib::Record};

use super::lookup::DEMO_RECORD;

/// `--fixtures`: LRCLIB's matches for the playing song, made from the demo song's own
/// lines (as board B draws them): the record in use, a live recording, a plain record from
/// another album and a near-duplicate.
pub(super) fn records(f: &Fixtures, track: &Track) -> Vec<Record> {
    let Ok(Some((lines, _))) = f.demo_lyrics(&track.id) else {
        return Vec::new();
    };
    if lines.is_empty() {
        return Vec::new();
    }
    let artist = track
        .artists
        .first()
        .map(|a| a.name.clone())
        .unwrap_or_default();
    let album = track.album.as_ref().map(|a| a.title.clone());
    // Whole seconds, as the song's length shows.
    let secs = track.duration.map_or(0.0, |d| d.as_secs() as f64);
    let short = match artist.split_once(' ') {
        Some((first, rest)) => format!("{}. {rest}", first.chars().next().unwrap_or(' ')),
        None => artist.clone(),
    };
    let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    let rotated: Vec<Line> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| Line {
            start: l.start,
            text: texts[(i + texts.len() / 3) % texts.len()].to_string(),
        })
        .collect();
    let record = |id: u64, title: String, artist: String, album: Option<String>, d: f64| Record {
        id: Some(id),
        track_name: Some(title),
        artist_name: Some(artist),
        album_name: album,
        duration: Some(d),
        instrumental: Some(false),
        ..Record::default()
    };
    vec![
        Record {
            synced_lyrics: Some(lrc_text(&lines)),
            ..record(
                DEMO_RECORD,
                track.title.clone(),
                artist.clone(),
                album,
                secs,
            )
        },
        Record {
            synced_lyrics: Some(lrc_text(&rotated)),
            ..record(
                2,
                format!("{} (Live)", track.title),
                artist.clone(),
                Some("Live in the Living Room".into()),
                secs + 138.0,
            )
        },
        Record {
            plain_lyrics: Some(texts[texts.len() / 2..].join("\n")),
            ..record(
                3,
                track.title.clone(),
                artist,
                Some("Breadcrumbs".into()),
                secs + 167.0,
            )
        },
        Record {
            synced_lyrics: Some(lrc_text(&lines)),
            ..record(4, track.title.clone(), short, None, secs + 1.0)
        },
    ]
}

/// Lines in LRC, as LRCLIB stores them.
fn lrc_text(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|l| {
            let cs = l.start.as_millis() / 10;
            format!(
                "[{:02}:{:02}.{:02}]{}",
                cs / 6000,
                cs / 100 % 60,
                cs % 100,
                l.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn demo_matches_keep_centisecond_stamps_and_verse_breaks(
        stamps in proptest::collection::vec(0u64..600_000, 1..32),
    ) {
        let mut stamps = stamps;
        stamps.sort_unstable();
        let lines: Vec<_> = stamps.into_iter().enumerate().map(|(i, stamp)| Line {
            start: std::time::Duration::from_millis(stamp * 10),
            text: if i % 4 == 3 { String::new() } else { format!("Verse {i}") },
        }).collect();
        let record = Record { synced_lyrics: Some(lrc_text(&lines)), ..Record::default() };
        assert_eq!(record.lyrics(), Some(featherplay_lyrics::Lyrics::Synced(lines)));
    }
}
