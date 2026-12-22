//! The session preference and what is currently drawable are separate.
//! A lookup that finds no lines leaves the cover on stage and the side tab usable.
use rune::{Tx, WakeKey};

use super::{Page, State};

#[derive(Default)]
pub(super) struct Panel {
    preferred: bool,
    hold: bool,
    asked: bool,
    /// The microphone opened the song from the library, and goes back there.
    way_back: bool,
    /// The pointer or the keyboard is on the microphone, which shows a line.
    peek: bool,
    hint_until: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Match {
    Looking,
    Found,
    Missing,
    Failed,
}

fn status(s: &State) -> Match {
    let l = &s.lyrics;
    match &l.sheet {
        Some(sheet)
            if !l.lines().is_empty()
                || !sheet.plain.is_empty()
                || (sheet.picked && !sheet.failed) =>
        {
            Match::Found
        }
        _ if l.loading.is_some() || l.sheet.is_none() => Match::Looking,
        Some(sheet) if sheet.failed => Match::Failed,
        _ => Match::Missing,
    }
}

pub(crate) fn showing(s: &State) -> bool {
    s.page == Page::Lyrics
        && s.settings.lyrics
        && s.current().is_some()
        && match status(s) {
            Match::Found => true,
            Match::Looking => s.lyrics.panel.hold,
            _ => false,
        }
}

pub(crate) fn destination(s: &State) -> Page {
    if s.settings.lyrics && s.lyrics.panel.preferred && s.current().is_some() {
        Page::Lyrics
    } else {
        Page::NowPlaying
    }
}

pub(super) fn dismiss(s: &mut State) {
    s.lyrics.panel.asked = false;
    s.lyrics.panel.hint_until = None;
}

pub(crate) fn entering(s: &mut State, next: Page) {
    if s.page != next {
        s.lyrics.panel.way_back = false;
        dismiss(s);
        if next == Page::Lyrics {
            s.lyrics.panel.hold = !s.page.is_stage();
        }
    }
    if next.is_stage() {
        s.lyrics.panel.preferred = next == Page::Lyrics;
    }
}

pub(crate) fn toggle(s: &mut State) {
    if !s.settings.lyrics || s.current().is_none() {
        return;
    }
    if showing(s) {
        s.navigate(Page::NowPlaying);
        return;
    }
    match status(s) {
        Match::Missing => {
            if !s.page.is_stage() {
                s.navigate(destination(s));
            }
            s.lyrics.panel.hint_until = Some(0.);
        }
        Match::Looking if s.page == Page::Lyrics => s.navigate(Page::NowPlaying),
        state => {
            s.navigate(Page::Lyrics);
            if state == Match::Failed {
                s.lyrics.panel.hold = false;
                super::reload(s);
            }
            s.lyrics.panel.asked = state != Match::Found;
        }
    }
}

/// The bar's microphone and its shortcut. Pressed twice, it leaves you where
/// you were.
pub(crate) fn microphone(s: &mut State) {
    if s.lyrics.panel.way_back && s.page.is_stage() {
        s.back();
        return;
    }
    let library = !s.page.is_stage();
    toggle(s);
    s.lyrics.panel.way_back = library && s.page.is_stage();
}

pub(super) fn peeking(s: &State) -> bool {
    s.lyrics.panel.peek && !s.hidden
}

/// Looks the words up while the microphone's tip shows.
pub(crate) fn peek(s: &mut State, on: bool) {
    if s.lyrics.panel.peek != on {
        s.lyrics.panel.peek = on;
        super::sync(s);
    }
}

/// The line that is being sung, or that there are none.
pub(crate) fn sung(s: &State) -> Option<String> {
    let l = &s.lyrics;
    match status(s) {
        Match::Missing => Some(s.tr("No lyrics for this song")),
        Match::Found => {
            let line = &l.lines().get(l.active(s.position_ms)?)?.text;
            (!line.is_empty()).then(|| line.to_string())
        }
        Match::Looking | Match::Failed => None,
    }
}

pub(crate) fn poll_panel(s: &mut State, tx: &mut Tx) -> bool {
    const NOTE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"lyr-note"));
    let state = status(s);
    let shown = showing(s);
    let panel = &mut s.lyrics.panel;
    let had_hint = panel.hint_until.is_some();
    // Only keep the skeleton open across a lookup if it replaces visible lines.
    panel.hold = shown;
    if s.hidden || !s.page.is_stage() || !s.settings.lyrics {
        panel.hint_until = None;
        panel.asked = false;
    } else if matches!(state, Match::Looking | Match::Found) {
        panel.hint_until = None;
        if state == Match::Found {
            panel.asked = false;
        }
    } else if std::mem::take(&mut panel.asked) && s.page == Page::Lyrics {
        panel.hint_until = Some(0.);
    }
    if let Some(deadline) = &mut panel.hint_until {
        if *deadline == 0. {
            *deadline = tx.clock() + 4.;
            tx.wake_at_key(NOTE, *deadline);
        } else if tx.clock() >= *deadline {
            panel.hint_until = None;
        }
    }
    if had_hint && panel.hint_until.is_none() {
        tx.cancel_wake(NOTE);
    }
    had_hint != panel.hint_until.is_some()
}

pub(crate) fn pill_label(s: &State) -> &'static str {
    if !showing(s) {
        match status(s) {
            Match::Failed => return "Retry lyrics",
            Match::Missing => return "No lyrics",
            Match::Looking if s.page == Page::Lyrics => return "Finding lyrics…",
            _ => (),
        }
    }
    "Lyrics"
}

pub(crate) fn note(s: &State) -> Option<&'static str> {
    s.lyrics.panel.hint_until?;
    match status(s) {
        Match::Missing => Some(searched(s)),
        Match::Failed => Some("Couldn't load lyrics"),
        _ => None,
    }
}

pub(super) fn searched(s: &State) -> &'static str {
    match (s.settings.lyrics_word_timed, s.settings.lyrics_lrclib) {
        (true, true) => "Searched Lyrictified, Unison, LRCLIB and YouTube Music.",
        (true, false) => {
            "Searched Lyrictified, Unison and YouTube Music. LRCLIB is off in Settings."
        }
        (false, true) => "Searched LRCLIB and YouTube Music.",
        (false, false) => "Searched YouTube Music. LRCLIB is off in Settings.",
    }
}
