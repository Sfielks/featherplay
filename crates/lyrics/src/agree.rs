//! Whether two sources' timed lines are the same lyrics, timed alike: what keeps a source
//! that is preferred, but wrong for this song, from replacing lyrics that match it. Unison is
//! timed by anyone; an entry can carry another text (vandalised, or another song's) or be
//! timed for another cut of the song (a music video's longer intro), and a word-timed answer
//! otherwise wins over every answer timed by the line.
//!
//! The words are compared, not the lines: sources break lines differently ("I'm your number
//! one, I'm your number one" as one line or two), spell sung words differently ("livin'",
//! "living"), and keep or drop ad-libs in brackets. Each line's words are looked for among
//! the other lyrics' lines sung at about the same time.

use std::time::Duration;

use crate::lrc::Line;

/// How far apart in the song two sources may put the same words.
const DRIFT: Duration = Duration::from_secs(2);
/// How long the last line is taken to last.
const LAST_LINE: Duration = Duration::from_secs(10);
/// Below this many lines with words there is too little to judge: the lyrics agree.
const MIN_LINES: usize = 6;
/// The share of lines, in tenths, whose words must mostly be found nearby for the lyrics to
/// agree. Sources for the same recording came to all of them (LRCLIB's 20 records for a song,
/// Lyrictified's and YouTube Music's against them); a quarter of the lines made up came to
/// 0.81 even when timed right, and 0.33 timed 10 s off.
const AGREE_TENTHS: usize = 9;

/// Whether `lines` are `reference`'s lyrics, timed alike: nearly every line's words are mostly
/// sung at about the same time in `reference` (see the module's notes). Lyrics too short to
/// judge agree.
pub fn agrees(lines: &[Line], reference: &[Line]) -> bool {
    let (found, of) = lines_found(lines, reference);
    of < MIN_LINES || found * 10 >= of * AGREE_TENTHS
}

/// How many of `lines` with words have them mostly in `reference` at about the same time, and
/// how many have words.
fn lines_found(lines: &[Line], reference: &[Line]) -> (usize, usize) {
    let theirs = spans(reference);
    let mine = spans(lines);
    let found = mine
        .iter()
        .filter(|(start, end, words)| {
            let (from, to) = (start.saturating_sub(DRIFT), *end + DRIFT);
            let near: Vec<&str> = theirs
                .iter()
                .filter(|(s, e, _)| *s <= to && *e >= from)
                .flat_map(|(_, _, w)| w.iter().map(String::as_str))
                .collect();
            let hits = words
                .iter()
                .filter(|w| near.iter().any(|n| same_word(w, n)))
                .count();
            2 * hits >= words.len()
        })
        .count();
    (found, mine.len())
}

/// Each line with words: when it starts, when the next line starts, and its words.
fn spans(lines: &[Line]) -> Vec<(Duration, Duration, Vec<String>)> {
    let mut out = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let w = words(&line.text);
        if w.is_empty() {
            continue;
        }
        let end = lines
            .get(i + 1)
            .map_or(line.start + LAST_LINE, |next| next.start.max(line.start));
        out.push((line.start, end, w));
    }
    out
}

/// A line's words, lower case, without punctuation or what's in brackets (ad-libs, notes);
/// each character of a script written without spaces (Chinese, Japanese) a word of its own.
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '(' | '[' | '（' => depth += 1,
            ')' | ']' | '）' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            // An apostrophe joins a word: "it's", "livin'".
            '\'' | '’' => {}
            _ if c.is_alphanumeric() && u32::from(c) >= 0x2E80 => {
                take(&mut word, &mut out);
                out.push(c.to_lowercase().collect());
            }
            _ if c.is_alphanumeric() => word.extend(c.to_lowercase()),
            _ => take(&mut word, &mut out),
        }
        if depth > 0 {
            take(&mut word, &mut out);
        }
    }
    take(&mut word, &mut out);
    out
}

fn take(word: &mut String, out: &mut Vec<String>) {
    if !word.is_empty() {
        out.push(std::mem::take(word));
    }
}

/// The same word, as sources spell it: equal, or one a letter longer ("livin", "living";
/// "bank", "banks").
fn same_word(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    long.starts_with(short) && long[short.len()..].chars().count() <= 1 && !short.is_empty()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn line(start_ms: u64, text: &str) -> Line {
        Line {
            start: Duration::from_millis(start_ms),
            text: text.into(),
        }
    }

    /// Made-up lyrics, a line every four seconds from `first` ms.
    fn song(first: u64) -> Vec<Line> {
        [
            "Placeholder morning over the harbour",
            "Every light along the water",
            "I'm your lantern, I'm your lantern",
            "Keep the window open (open)",
            "Paper boats are drifting slowly",
            "Nobody counts the hours",
            "I'm your lantern, yeah, I'm livin' that",
            "Sing it back across the river",
        ]
        .iter()
        .enumerate()
        .map(|(i, t)| line(first + 4000 * i as u64, t))
        .collect()
    }

    #[test]
    fn the_same_lyrics_from_another_source_should_agree() {
        let reference = song(500);
        // Spelt and broken into lines differently, an ad-lib dropped, half a second later.
        let mut other = song(1000);
        other[6].text = "I'm your lantern, yeah, I'm living that".into();
        other[3].text = "Keep the window open".into();
        let split = other.remove(2);
        other.insert(2, line(split.start.as_millis() as u64, "I'm your lantern"));
        other.insert(
            3,
            line(split.start.as_millis() as u64 + 2000, "I'm your lantern"),
        );
        assert!(agrees(&other, &reference));
        assert!(agrees(&reference, &other));
    }

    #[test]
    fn lyrics_timed_for_another_cut_or_with_lines_made_up_should_not_agree() {
        let reference = song(500);
        // Ten seconds later throughout: a music video's intro.
        assert!(!agrees(&song(10_500), &reference));
        // On time, but a third of the lines replaced.
        let mut vandalised = song(500);
        for i in [1, 4, 7] {
            vandalised[i].text = "Send a parcel to the moon tonight".into();
        }
        assert!(!agrees(&vandalised, &reference));
    }

    #[test]
    fn lyrics_too_short_to_judge_should_agree() {
        let reference = song(500);
        assert!(agrees(&[line(0, "Something else entirely")], &reference));
        assert!(agrees(&[], &reference));
    }

    #[test]
    fn words_should_drop_brackets_and_punctuation_and_split_scripts_without_spaces() {
        assert_eq!(
            words("Livin' (livin') that LIFE!"),
            ["livin", "that", "life"]
        );
        assert_eq!(words("夜に駆ける"), ["夜", "に", "駆", "け", "る"]);
        assert_eq!(words("[Chorus]"), Vec::<String>::new());
    }

    proptest! {
        /// Any lyrics agree with themselves, and the check never panics on any text.
        #[test]
        fn any_lyrics_agree_with_themselves(
            lines in prop::collection::vec((0u64..300_000, ".{0,40}"), 0..60)
        ) {
            let mut lines: Vec<Line> = lines.iter().map(|(ms, t)| line(*ms, t)).collect();
            lines.sort_by_key(|l| l.start);
            prop_assert!(agrees(&lines, &lines));
        }
    }
}
