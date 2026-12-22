//! Check 4: at most 12 view commits in 10 seconds of playback with the song
//! in the bar, over the window, and with lyrics timed by the word.
use std::collections::BTreeSet;

use rune::{Runtime, tooling::HeadlessScopeGuard};

use super::{counting_window, play_ten_seconds};
use crate::{Page, State, lyrics};

const START_MS: u64 = 22_050;
const COMMIT_LIMIT: u64 = 12;

/// How many views ten seconds of the song took.
fn views(start: &str, page: Page, words: bool, look: impl FnMut(&Runtime<State>)) -> u64 {
    let _scope = HeadlessScopeGuard::enter();
    let mut state = super::super::start(start, true).unwrap();
    state.settings.lyrics_word_timed = words;
    lyrics::sync(&mut state);
    super::super::wait(&mut state, |s| Ok(lyrics::ready(s))).unwrap();
    if words {
        lyrics::regressions::time_words(&mut state);
    }
    // Pause the frozen snapshot so the initial window settles (the playing wave
    // in Up next animates at 30 Hz whenever `playing` is true).
    state.player.as_mut().unwrap().playing = false;
    let mut rt = counting_window(state, (1280., 800.), true, 1.);
    assert_eq!(rt.state.page, page);
    play_ten_seconds(&mut rt, START_MS, start, look)
}

#[test]
fn song_in_the_bar_commits_at_most_12_times_in_10_seconds() {
    let commits = views("still-home", Page::Home, false, |_| ());
    assert!(commits <= COMMIT_LIMIT, "{commits} commits");
}

#[test]
fn song_over_the_window_commits_at_most_12_times_in_10_seconds() {
    let commits = views("still-now-playing", Page::NowPlaying, false, |_| ());
    assert!(commits <= COMMIT_LIMIT, "{commits} commits");
}

/// Every word that begins still builds the view, so with words the limit is
/// that much higher. Their sweep builds nothing.
#[test]
fn synced_lyrics_commit_only_for_the_clock_a_line_and_a_word() {
    for words in [false, true] {
        let mut sung = BTreeSet::new();
        let commits = views("still-lyrics", Page::Lyrics, words, |rt| {
            sung.insert(lyrics::regressions::sung(&rt.state));
        });
        let lines: BTreeSet<_> = sung.iter().map(|(line, _)| line).collect();
        assert!(lines.len() > 1, "no line gave way to the next: {sung:?}");
        assert_eq!(sung.len() > lines.len(), words, "words: {sung:?}");
        let begun = (sung.len() - lines.len()) as u64;
        assert!(
            commits <= COMMIT_LIMIT + begun,
            "{commits} commits, {begun} words"
        );
    }
}
