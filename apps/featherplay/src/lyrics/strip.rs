//! The independent desktop window and the offscreen strip share the same
//! projected line pair. A probe cannot register a native overlay.
use super::{AccountAction, Action, view::status_text};
use crate::{
    State,
    ui::{Icon, Theme, font, motion, target},
};
use featherplay_controller::controller::Change;
use featherplay_core::tr;
#[cfg(any(not(feature = "probe"), test))]
use featherplay_store::ReduceMotion;
use featherplay_store::{DesktopLyrics, StripSize};
use rune::{
    Align, Beat, Color, Curve, El, Family, Sequence, TextStyle, Transition, col, el, icon, row,
    text,
};
use std::{borrow::Cow, time::Duration};

#[cfg(not(feature = "probe"))]
mod live;
#[cfg(not(feature = "probe"))]
pub(crate) use live::{Host, attach, flush_place};

#[cfg(feature = "probe")]
#[derive(Default)]
pub(super) struct Host {
    hint: bool,
    hovering: bool,
}

#[cfg(feature = "probe")]
impl Host {
    pub fn hide(&mut self) {
        *self = Self::default();
    }
}

pub(crate) fn tick(s: &mut State) {
    let audible = s.player.as_ref().is_some_and(|p| p.audible);
    if audible && !s.lyrics.grace.audible {
        strip_seek(s);
    } else if !audible || s.position_ms >= s.lyrics.grace.until_ms {
        s.lyrics.grace.until_ms = 0;
    }
    s.lyrics.grace.audible = audible;
    #[cfg(not(feature = "probe"))]
    live::tick(s);
    #[cfg(feature = "probe")]
    if super::desktop_visible(s) {
        sync_hint(s);
        if s.settings.desktop_lyrics.locked {
            s.lyrics.strip.hovering = false;
        }
    } else {
        s.lyrics.strip.hide();
    }
}

// A restored strip can appear without a settings edit. Record its first
// hint here without recursively synchronizing the overlay.
fn sync_hint(s: &mut State) {
    let prefs = &s.settings.desktop_lyrics;
    if prefs.locked {
        s.lyrics.strip.hint = false;
    } else if !prefs.hinted && !s.lyrics.strip.hint {
        s.lyrics.strip.hint = true;
        write_desktop(s, prefs.clone());
    }
}

fn write_desktop(s: &mut State, mut prefs: DesktopLyrics) -> bool {
    // When the user turns it on, persist the hint together with the toggle.
    let first = prefs.on && !prefs.locked && !prefs.hinted && super::desktop_offered(s);
    prefs.hinted |= first;
    let change = Change::DesktopLyrics(prefs);
    if !s.send(Action::Account(AccountAction::Set(change.clone()))) {
        return false;
    }
    s.lyrics.strip.hint |= first;
    change.apply(&mut s.settings);
    true
}

pub(crate) fn set_desktop(s: &mut State, prefs: DesktopLyrics) -> bool {
    if !write_desktop(s, prefs) {
        return false;
    }
    super::sync(s);
    true
}

pub(super) fn supported() -> bool {
    cfg!(feature = "probe")
        || featherplay_platform::supports(featherplay_platform::Feature::DesktopLyrics)
}

pub(crate) fn edit_desktop(s: &mut State, f: impl FnOnce(&mut DesktopLyrics)) {
    let mut prefs = s.settings.desktop_lyrics.clone();
    f(&mut prefs);
    set_desktop(s, prefs);
}

#[derive(Default)]
pub(super) struct Grace {
    audible: bool,
    until_ms: u64,
}

// Keep the last line briefly when resuming or seeking into a solo.
// The clock wakes in song time, so scale the three seconds by playback speed.
pub(crate) fn strip_seek(s: &mut State) {
    s.lyrics.grace.until_ms = 0;
    if super::desktop_visible(s)
        && let Some(p) = &s.player
        && p.audible
        && let Some(i) = s.lyrics.active(s.position_ms)
        && let Some((enter, lead_in)) = solo(s, i)
        && s.position_ms >= enter
    {
        let delay = (3_000. * p.speed).round() as u64;
        s.lyrics.grace.until_ms = s.position_ms.saturating_add(delay).min(lead_in);
    }
}

// The note starts 800 ms after the last word. On a seek, grace ends
// no later than the 1.2 s lead-in to the next vocal.
fn solo(s: &State, i: usize) -> Option<(u64, u64)> {
    const GAP: Duration = Duration::from_secs(10);
    const ESTIMATE: Duration = Duration::from_secs(6);
    let lyrics = &s.lyrics;
    let lines = lyrics.lines();
    let line = &lines[i];
    if line.text.trim().is_empty() {
        return None;
    }
    let following = lines.get(i + 1);
    let parts = lyrics
        .sheet
        .as_ref()?
        .words
        .get(i)
        .filter(|p| !p.is_empty());
    let next = if following.is_some_and(|n| n.text.trim().is_empty()) {
        // A blank timestamp already changes the line. Only a known
        // word end could put the note earlier.
        parts?;
        lyrics.next_sung(Some(i)).map(|n| &lines[n])
    } else {
        following
    };
    let start = lyrics.timing.to_song(line.start);
    let resume = match next {
        Some(next) => lyrics.timing.to_song(next.start),
        None => s.current()?.duration?,
    };
    if resume.saturating_sub(start) < GAP {
        return None;
    }
    let last = parts.and_then(|parts| parts.iter().max_by_key(|p| (p.end, p.start)));
    let end = if let Some(part) = last {
        // A missing closing stamp can stretch the final word across the solo.
        let end = if following.is_some_and(|n| n.start == part.end)
            && part.end.saturating_sub(part.start) >= GAP
        {
            part.start
                .saturating_add(Duration::from_secs(1))
                .max(line.start.saturating_add(ESTIMATE))
                .min(part.end)
        } else {
            part.end
        };
        lyrics.timing.to_song(end).max(start)
    } else {
        start.saturating_add(ESTIMATE)
    };
    if resume.saturating_sub(end) < GAP {
        return None;
    }
    let lead_in = if next.is_some() {
        (resume.as_millis() as u64).saturating_sub(1_200)
    } else {
        u64::MAX
    };
    Some((end.as_millis() as u64 + 800, lead_in))
}

fn note_at(s: &State, i: usize) -> Option<u64> {
    let (enter, _) = solo(s, i)?;
    Some(enter.max(s.lyrics.grace.until_ms))
}

pub(crate) fn strip_cue(s: &State, ms: u64) -> Option<u64> {
    note_at(s, s.lyrics.active(ms)?).filter(|&at| at > ms)
}

fn lines(s: &State) -> (Option<usize>, &str, Cow<'_, str>) {
    project(s, "")
}

fn project<'a>(s: &'a State, shown: &'a str) -> (Option<usize>, &'a str, Cow<'a, str>) {
    let Some(track) = s.current() else {
        return (
            None,
            tr!("Nothing playing"),
            tr!("Play a song to see its lyrics here").into(),
        );
    };
    let lines = s.lyrics.lines();
    if lines.is_empty() {
        let status = if s.lyrics.sheet.is_none() {
            "Finding lyrics…"
        } else {
            status_text(s)
        };
        let missing = status == "No lyrics for this song";
        let status = featherplay_core::i18n::text("", status);
        let (line, detail) = if missing {
            (track.title.as_str(), status)
        } else {
            (status, track.title.as_str())
        };
        let mut artists = track
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .filter(|a| !a.is_empty());
        let Some(first) = artists.next() else {
            return (None, line, detail.into());
        };
        // A live strip checks its text at every clock tick. Compare the
        // pieces in place and join them only when the caption changes.
        let parts = (!missing)
            .then_some([detail, " · "])
            .into_iter()
            .flatten()
            .chain([first])
            .chain(artists.flat_map(|a| [", ", a]))
            .chain(missing.then_some([" · ", detail]).into_iter().flatten());
        let next = if parts.clone().try_fold(shown, str::strip_prefix) == Some("") {
            Cow::Borrowed(shown)
        } else {
            Cow::Owned(parts.collect())
        };
        return (None, line, next);
    }
    let active = s.lyrics.active(s.position_ms);
    let singing = active.filter(|&i| !lines[i].text.trim().is_empty());
    let sung = singing.filter(|&i| {
        s.player.as_ref().is_none_or(|p| !p.audible)
            || note_at(s, i).is_none_or(|at| s.position_ms < at)
    });
    let current = sung.map_or("♪", |i| lines[i].text.trim());
    let next = s
        .lyrics
        .next_sung(active)
        .map_or("", |i| lines[i].text.trim());
    (sung, current, next.into())
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn strip_names_the_song_without_synced_lyrics() {
    use crate::lyrics::{Sheet, install};
    use featherplay_core::model::ArtistRef;

    let mut s = crate::probe::start("still-desktop-lyrics", true).unwrap();
    let track = s.player.as_mut().unwrap().current.as_mut().unwrap();
    track.title = "Origami".into();
    track.artists = vec![ArtistRef {
        id: None,
        name: "Scott Buckley".into(),
    }];
    let mut sheet = Sheet::default();
    sheet.plain.push("One".into());
    install(&mut s, sheet.into(), true);
    assert_eq!(lines(&s).1, "Lines aren't synced for this song");
    let caption = "Origami · Scott Buckley";
    assert_eq!(lines(&s).2, caption);
    assert!(matches!(project(&s, caption).2, Cow::Borrowed(_)));
    assert_eq!(project(&s, "Origami · Scott Buckley, stale").2, caption);
    install(&mut s, Sheet::default().into(), true);
    assert_eq!(lines(&s).1, "Origami");
    assert_eq!(lines(&s).2, "Scott Buckley · No lyrics for this song");
    install(&mut s, Sheet::failed().into(), true);
    assert_eq!(lines(&s).2, "Origami · Scott Buckley");
    s.player
        .as_mut()
        .unwrap()
        .current
        .as_mut()
        .unwrap()
        .artists
        .clear();
    s.lyrics.sheet = None;
    assert_eq!(lines(&s).1, "Finding lyrics…");
    assert_eq!(lines(&s).2, "Origami");
    s.player = None;
    assert_eq!(lines(&s).1, "Nothing playing");
    assert_eq!(lines(&s).2, "Play a song to see its lyrics here");
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn strip_marks_a_solo_without_blank_timestamps() {
    use crate::lyrics::{Sheet, install};
    use featherplay_lyrics::Line;

    let mut s = crate::probe::start("still-desktop-lyrics", true).unwrap();
    s.hidden = true;
    let mut sheet = Sheet::default();
    for (sec, value) in [(1, "One"), (25, "Two")] {
        sheet.lines.push(Line {
            start: Duration::from_secs(sec),
            text: value.into(),
        });
    }
    s.position_ms = 11_000;
    install(&mut s, sheet.into(), true);
    assert_eq!(strip_cue(&s, 0), None, "no extra wake in the intro");
    assert_eq!(strip_cue(&s, 1_000), Some(7_800));
    assert_eq!(strip_cue(&s, 7_800), None);
    assert_eq!(lines(&s).1, "One", "paused in a solo");
    s.player.as_mut().unwrap().audible = true;
    tick(&mut s);
    assert_eq!(lines(&s).1, "One", "just resumed");
    assert_eq!(strip_cue(&s, 11_000), Some(14_000));
    s.position_ms = 14_000;
    tick(&mut s);
    assert_eq!(strip_cue(&s, 14_000), None);
    assert_eq!(lines(&s).1, "♪");
    assert_eq!(lines(&s).2, "Two");
    s.player.as_mut().unwrap().speed = 2.;
    s.position_ms = 15_000;
    strip_seek(&mut s);
    assert_eq!(strip_cue(&s, 15_000), Some(21_000));
    s.position_ms = 22_000;
    strip_seek(&mut s);
    assert_eq!(strip_cue(&s, 22_000), Some(23_800));
    s.position_ms = 23_800;
    assert_eq!(lines(&s).1, "♪");
    s.position_ms = 25_000;
    assert_eq!(lines(&s).1, "Two");
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn strip_uses_word_ends_and_ignores_short_gaps() {
    use crate::lyrics::{Sheet, install};
    use featherplay_lyrics::{Line, Part};

    let mut s = crate::probe::start("still-desktop-lyrics", true).unwrap();
    let mut sheet = Sheet::default();
    for (start, end) in [(0, 3), (12, 14), (24, 45), (45, 50)] {
        let start = Duration::from_secs(start);
        sheet.lines.push(Line {
            start,
            text: "One".into(),
        });
        sheet.words.push(vec![Part {
            start,
            end: Duration::from_secs(end),
            text: "One".into(),
            spaced: false,
        }]);
    }
    let track = s.player.as_mut().unwrap().current.as_mut().unwrap();
    track.duration = Some(Duration::from_secs(65));
    install(&mut s, sheet.into(), true);
    s.lyrics.nudge(1);
    assert_eq!(strip_cue(&s, 500), None, "nine seconds of silence");
    assert_eq!(strip_cue(&s, 12_500), Some(15_300), "ten seconds");
    assert_eq!(strip_cue(&s, 24_500), Some(31_300), "stretched word");
    assert_eq!(strip_cue(&s, 45_500), Some(51_300), "outro");
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn strip_follows_nudged_lines_across_gaps_while_the_main_window_is_hidden() {
    use crate::lyrics::{Sheet, install, sync};
    use featherplay_lyrics::Line;
    use std::{sync::Arc, time::Duration};

    let mut s = crate::probe::start("desktop-lyrics", true).unwrap();
    s.hidden = true;
    sync(&mut s);
    assert!(s.lyrics.request.is_some());
    let mut sheet = Sheet::default();
    for (sec, value) in [(1, " One "), (2, ""), (3, "  "), (4, "Two"), (5, "")] {
        sheet.lines.push(Line {
            start: Duration::from_secs(sec),
            text: value.into(),
        });
    }
    install(&mut s, Arc::new(sheet), true);
    s.lyrics.nudge(1);
    for (ms, pair) in [
        (1499, ("♪", "One")),
        (1500, ("One", "Two")),
        (2500, ("♪", "Two")),
        (4500, ("Two", "")),
        (5500, ("♪", "")),
    ] {
        s.position_ms = ms;
        let (_, current, next) = lines(&s);
        assert_eq!((current, next.as_ref()), pair, "at {ms} ms");
    }
    s.settings.lyrics = false;
    sync(&mut s);
    assert!(s.lyrics.request.is_none());
}

fn scale(size: StripSize) -> (f32, f32, f32) {
    match size {
        StripSize::Small => (600., 22., 14.),
        StripSize::Medium => (760., 26., 17.),
        StripSize::Large => (920., 32., 20.),
    }
}

fn display(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .family(Family::Named("Manrope"))
        .lh(size * 1.25)
}

fn lead(size: f32) -> TextStyle {
    display(size, 700.).tracking(-0.01 * size)
}

struct Words<'a> {
    line: &'a str,
    next: &'a str,
    quiet: bool,
    hint: bool,
    turn: Option<u64>,
    opening: u64,
}

const FADE: Curve = Curve::linear(0.15);

fn content(t: &Theme, words: Words<'_>, size: StripSize, hovering: bool) -> El {
    let (_, px, smaller) = scale(size);
    let next = if words.hint {
        tr!("Drag to move it · lock it to let clicks through")
    } else {
        words.next
    };
    let quiet = words.hint || words.quiet;
    let style = if quiet {
        font(13., 600.).lh(18.)
    } else {
        display(smaller, 600.)
    };
    let group = col()
        .w_full()
        .gap(4.)
        .child(
            text(words.line)
                .w_full()
                .font(lead(px))
                .color(t.text)
                .align(Align::Center)
                .max_lines(2)
                .help(words.line),
        )
        .child(
            row()
                .w_full()
                .h(24.)
                .center()
                .opacity(f32::from(!hovering))
                .opacity_motion(FADE)
                .child(text(next).font(style).color(t.dim).truncate().help(next)),
        );
    // Both lines travel as a unit. The controls keep their position and focus.
    let Some(turn) = words.turn else { return group };
    let rise = Transition::asymmetric(Transition::offset(0., 14.), Transition::offset(0., -14.));
    let curve = Curve::tween(0.23, crate::ui::motion::EASE_OUT);
    group
        .key(format!("strip-line-{turn}"))
        .transition(rise.combined(Transition::opacity()))
        .transition_motion(curve, curve)
}

#[cfg(any(not(feature = "probe"), test))]
fn change_line(tx: &mut rune::Tx, motion: ReduceMotion) {
    // A wrapped line changes height. Suppress the layout spring as well as the rise.
    if motion == ReduceMotion::On {
        tx.instant();
    } else {
        tx.animated();
    }
}

#[cfg(feature = "probe")]
pub(crate) fn desktop(s: &State) -> El {
    let (at, line, next) = lines(s);
    let prefs = &s.settings.desktop_lyrics;
    let turn = s
        .settings
        .reduce_motion
        .motion(true)
        .then_some(at.map_or(0, |i| i as u64 + 1));
    let words = Words {
        line,
        next: &next,
        quiet: at.is_none(),
        hint: s.lyrics.strip.hint,
        turn,
        opening: 0,
    };
    let strip = panel(
        &s.theme,
        words,
        prefs.size,
        prefs.locked,
        s.lyrics.strip.hovering,
        apply,
        |s, inside| s.lyrics.strip.hovering = inside,
    );
    col().w_full().h_full().center().child(strip)
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn strip_wraps_at_two_rows_and_spends_the_hint_once() {
    use crate::lyrics::{Sheet, install};
    use featherplay_lyrics::Line;
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    use std::{sync::Arc, time::Duration};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-desktop-lyrics", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::On;
    let mut sheet = Sheet::default();
    for (i, text) in [
        "A short line".into(),
        "Whenever the long road home is calling out my name again, I follow the river down".into(),
        "Whenever the long road home is calling ".repeat(8),
    ]
    .into_iter()
    .enumerate()
    {
        sheet.lines.push(Line {
            start: Duration::from_secs(i as u64),
            text,
        });
    }
    // Reopening loads the first cached match. Replace the demo sheet so
    // that both openings use this test's lines for the same track.
    s.lyrics.cache.clear();
    install(&mut s, Arc::new(sheet), true);
    s.position_ms = 0;
    apply(&mut s, Command::Resize(1));
    let mut rt = Runtime::new(
        s,
        |s, cx| {
            cx.reduced_motion(true);
            desktop(s)
        },
        (1100., 180.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    let hint = |rt: &Runtime<State>| {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Drag to move it · lock it to let clicks through"))
    };
    assert!(hint(&rt));
    assert!(rt.state.settings.desktop_lyrics.hinted);
    let one = rt.presented("desktop-strip").unwrap().0;
    assert_eq!(one[2], 920.);
    assert!(rt.find("strip-lock").is_none());
    rt.pointer_move(550., 90.);
    rt.frame(0.);
    assert_eq!(rt.presented("desktop-strip").unwrap().0, one);
    rt.click("strip-lock");
    rt.frame(0.);
    assert!(rt.state.settings.desktop_lyrics.locked);
    assert!(!hint(&rt));
    assert!(rt.find("strip-lock").is_none());
    rt.update(|s, tx| {
        apply(s, Command::Close);
        edit_desktop(s, |d| {
            d.on = true;
            d.locked = false;
        });
        s.position_ms = 1000;
        tx.instant();
    });
    rt.frame(0.);
    assert!(!hint(&rt));
    assert!(lines(&rt.state).1.starts_with("Whenever the long road"));
    let two = rt.presented("desktop-strip").unwrap().0;
    assert!(two[3] >= one[3] + 32., "{one:?} / {two:?}");
    rt.update(|s, tx| {
        s.position_ms = 2000;
        tx.instant();
    });
    rt.frame(0.);
    assert_eq!(lines(&rt.state).0, Some(2));
    assert_eq!(rt.presented("desktop-strip").unwrap().0[3], two[3]);
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn repeated_lines_rise_together_then_settle_and_reduced_motion_lands_at_once() {
    use crate::lyrics::{Sheet, install};
    use featherplay_lyrics::Line;
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    use std::{sync::Arc, time::Duration};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-desktop-lyrics", true).unwrap();
    s.hidden = true;
    s.settings.reduce_motion = ReduceMotion::Off;
    let mut sheet = Sheet::default();
    for (i, text) in ["Again", "Again", "Again", "Last"].into_iter().enumerate() {
        sheet.lines.push(Line {
            start: Duration::from_secs(i as u64),
            text: text.into(),
        });
    }
    install(&mut s, Arc::new(sheet), true);
    s.position_ms = 0;
    let mut rt = Runtime::new(
        s,
        |s, cx| {
            cx.reduced_motion(!s.settings.reduce_motion.motion(!cx.system_reduced_motion()));
            desktop(s)
        },
        (760., 90.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    // At time zero the entrance is transparent. Rune discards an outgoing
    // layer that has never been visible. Change lines during the entrance,
    // after two painted frames, as on the desktop.
    let (start, hidden) = rt.presented("strip-line-1").unwrap();
    assert_eq!(hidden, 0.);
    rt.frame(0.016);
    rt.frame(0.016);
    let (entering, visible) = rt.presented("strip-line-1").unwrap();
    assert!(0. < visible && visible < 1.);
    let y = entering[1];
    assert!(y < start[1]);
    let advance = |rt: &mut Runtime<State>, ms| {
        rt.update(|s, tx| {
            s.position_ms = ms;
            change_line(tx, s.settings.reduce_motion);
        });
        rt.frame(0.);
    };
    advance(&mut rt, 1000);
    rt.frame(0.06);
    let (old, fading) = rt.presented("strip-line-1").unwrap();
    let (new, rising) = rt.presented("strip-line-2").unwrap();
    assert!(old[1] < y && y < new[1]);
    assert!(0. < fading && fading < 1. && 0. < rising && rising < 1.);
    advance(&mut rt, 2000);
    rt.frame(0.12);
    assert!(rt.presented("strip-line-3").unwrap().1 < 1.);
    for _ in 0..18 {
        rt.frame(1. / 60.);
    }
    assert!(rt.presented("strip-line-2").is_none());
    assert_eq!(rt.presented("strip-line-3").unwrap().1, 1.);
    assert!(!rt.frame(1. / 60.));

    rt.update(|s, tx| {
        s.settings.reduce_motion = ReduceMotion::On;
        tx.instant();
    });
    rt.frame(0.);
    advance(&mut rt, 3000);
    let elements = rt.elements();
    assert!(elements.iter().any(|e| e.text.as_deref() == Some("Last")));
    assert!(!elements.iter().any(|e| e.text.as_deref() == Some("Again")));
    assert!(!rt.frame(1. / 60.));
}

#[derive(Clone, Copy)]
enum Command {
    Resize(i32),
    Open,
    Lock,
    Close,
}

fn apply(s: &mut State, command: Command) {
    match command {
        Command::Resize(step) => edit_desktop(s, |d| {
            if let Some(size) = d.size.step(step) {
                d.size = size;
            }
        }),
        Command::Lock => edit_desktop(s, |d| d.locked = true),
        Command::Close => edit_desktop(s, |d| d.on = false),
        Command::Open => {
            #[cfg(not(feature = "probe"))]
            crate::desktop::show(s);
            #[cfg(feature = "probe")]
            {
                s.hidden = false;
            }
        }
    }
}

static LOCK: rune::Icon = rune::Icon {
    name: "strip-lock",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.6" d="M7 10.5 H17 A1.5 1.5 0 0 1 18.5 12 V18 A1.5 1.5 0 0 1 17 19.5 H7 A1.5 1.5 0 0 1 5.5 18 V12 A1.5 1.5 0 0 1 7 10.5 Z M8.5 10.5 V8 A3.5 3.5 0 0 1 15.5 8 V10.5"/>"#,
};
static GRIP: rune::Icon = rune::Icon {
    name: "strip-grip",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" d="M9 7 h.01 M15 7 h.01 M9 12 h.01 M15 12 h.01 M9 17 h.01 M15 17 h.01"/>"#,
};

const ENTER: &[Beat] = &[
    Beat::new(0.).translate(0., 4.).opacity(0.),
    Beat::new(0.18).easing(motion::EASE_OUT),
];

fn panel<S: 'static>(
    t: &Theme,
    words: Words<'_>,
    size: StripSize,
    locked: bool,
    hovering: bool,
    issue: fn(&mut S, Command),
    hover: fn(&mut S, bool),
) -> El {
    let hovering = hovering && !locked;
    let moving = words.turn.is_some();
    let opening = words.opening;
    let mut pair = col().w_full().child(content(t, words, size, hovering));
    if moving {
        pair = pair
            .key(format!("strip-opening-{opening}"))
            .sequence(Sequence::new(ENTER));
    }
    let mut panel = col()
        .key("desktop-strip")
        .w(scale(size).0)
        .px(28.)
        .py(14.)
        .radius(8.)
        .fill(t.panel)
        .border(
            1.,
            if hovering {
                t.text.alpha(0.35)
            } else {
                t.border
            },
        )
        .child(pair);
    if locked {
        return panel;
    }
    panel = panel
        .hit()
        .window_drag_only()
        .hover_delays(Duration::ZERO, Duration::from_secs(1))
        .on_hover_change(move |s: &mut S, inside, tx| {
            if moving {
                tx.animated();
            } else {
                tx.instant();
            }
            hover(s, inside);
        });
    if !hovering {
        return panel;
    }
    let ink = t.text;
    let mut tools = row()
        .h(32.)
        .padding(2.)
        .gap(2.)
        .center()
        .radius(16.)
        .fill(Color::BLACK.alpha(if t.dark { 0.18 } else { 0.08 }))
        .no_window_drag();
    for (command, key, label, glyph) in [
        (
            Command::Resize(-1),
            "strip-smaller",
            tr!("Smaller"),
            text(tr!("A−")).font(font(12., 700.)).color(ink),
        ),
        (
            Command::Resize(1),
            "strip-larger",
            tr!("Larger"),
            text(tr!("A+")).font(font(12., 700.)).color(ink),
        ),
        (
            Command::Lock,
            "strip-lock",
            tr!("Lock: let clicks through"),
            icon(&LOCK, 16.).color(ink),
        ),
        (
            Command::Open,
            "strip-open",
            tr!("Open featherplay"),
            Icon::Open.element(16., ink),
        ),
        (
            Command::Close,
            "strip-close",
            tr!("Turn off desktop lyrics"),
            Icon::Close.element(16., ink),
        ),
    ] {
        if matches!(command, Command::Lock) {
            tools = tools.child(
                row()
                    .w(9.)
                    .center()
                    .child(el().size(1., 16.).fill(ink.alpha(0.25))),
            );
        }
        let disabled = matches!(command, Command::Resize(step) if size.step(step).is_none());
        let button = target(t, key, label)
            .size(28., 28.)
            .radius(14.)
            .center()
            .help(t.tooltip(label))
            .child(glyph);
        tools = tools.child(if disabled {
            button.disabled(true).opacity(0.4)
        } else {
            button
                .hover(ink.alpha(0.18))
                .on_press(move |s: &mut S| issue(s, command))
        });
    }
    let chrome = col()
        .key("strip-controls")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .child(
            row()
                .pin(Some(12.), Some(0.), None, Some(0.))
                .center_y()
                .child(icon(&GRIP, 20.).color(ink.alpha(0.55))),
        )
        .child(
            row()
                .pin(Some(0.), None, Some(0.), Some(10.))
                .center()
                .child(tools),
        );
    panel.child(
        chrome
            .transition(Transition::opacity())
            .transition_motion(FADE, FADE),
    )
}
