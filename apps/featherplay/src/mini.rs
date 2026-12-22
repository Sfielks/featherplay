//! The tray player shares the main window's transport and lyric lookup. Only
//! its pin, lyric scroll and drag preview belong to the lifetime of an opening.

use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(any(not(feature = "probe"), test))]
use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{AccountAction, Action, Change};
use featherplay_core::model::{LikeStatus, Track, TrackId};
use featherplay_integrations::UiCommand;
use rune::{Key, KeyEvent, Tx};

use crate::{
    Page, State,
    lyrics::{self, MiniLines as Stage},
    ui::Theme,
};

#[cfg(any(not(feature = "probe"), test))]
mod cover;
#[cfg(not(feature = "probe"))]
mod live;
mod seek;
mod view;
#[cfg(not(feature = "probe"))]
pub(crate) use live::{attach, tick};

pub(crate) const COMPACT: (f32, f32) = (340., 170.);
const EXPANDED: (f32, f32) = (368., 332.);
const REOPEN_GUARD: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(crate) struct Mini {
    open: bool,
    pinned: bool,
    dismissed: Option<Instant>,
    #[cfg(not(feature = "probe"))]
    host: live::Host,
    #[cfg(feature = "probe")]
    seek: Seek,
    #[cfg(feature = "probe")]
    follow: Follow,
}

pub(crate) fn is_open(s: &State) -> bool {
    s.mini.open
}

pub(crate) fn expanded(s: &State) -> bool {
    is_open(s) && s.settings.lyrics && s.settings.mini_lyrics
}

pub(crate) fn toggle(s: &mut State) {
    if is_open(s) {
        close(s);
        return;
    }
    // Taking focus away from the flyout can precede the same tray click.
    if s.mini
        .dismissed
        .take()
        .is_some_and(|at| at.elapsed() < REOPEN_GUARD)
    {
        return;
    }
    s.mini.open = true;
    s.mini.pinned = false;
    lyrics::sync(s);
    tick(s);
}

fn close(s: &mut State) {
    if !is_open(s) {
        return;
    }
    s.mini.open = false;
    s.mini.pinned = false;
    #[cfg(not(feature = "probe"))]
    live::hide(s);
    #[cfg(feature = "probe")]
    {
        s.mini.seek = Seek::default();
        s.mini.follow = Follow::default();
    }
    lyrics::sync(s);
}

pub(crate) fn close_unpinned(s: &mut State) {
    if !s.mini.pinned {
        close(s);
    }
}

#[derive(Clone, Copy)]
enum Command {
    Close,
    Pin,
    Expand,
    Show,
    ShowLyrics,
    Retry,
    Line(usize),
    Previous,
    Toggle,
    Next,
    Rate(LikeStatus),
    Seek(u64),
    SeekBy(i64),
}

fn apply(s: &mut State, command: Command) {
    match command {
        Command::Close => close(s),
        Command::Pin => s.mini.pinned = !s.mini.pinned,
        Command::Show | Command::ShowLyrics => {
            if matches!(command, Command::ShowLyrics) && s.settings.lyrics {
                s.navigate(Page::Lyrics);
            }
            close_unpinned(s);
            let _ = s.transport.commands.send(UiCommand::Show);
        }
        Command::Expand => {
            if s.settings.lyrics {
                let change = Change::MiniLyrics(!s.settings.mini_lyrics);
                if s.send(Action::Account(AccountAction::Set(change.clone()))) {
                    change.apply(&mut s.settings);
                    lyrics::sync(s);
                }
            }
        }
        Command::Retry => lyrics::reload(s),
        Command::Line(i) => lyrics::press_line(s, i),
        Command::Seek(ms) => s.seek(ms),
        Command::SeekBy(delta) => s.seek_by(delta),
        Command::Previous | Command::Toggle | Command::Next => {
            if s.current().is_some() {
                s.send(match command {
                    Command::Previous => Action::Previous,
                    Command::Next => Action::Next,
                    _ => Action::Toggle,
                });
            }
        }
        Command::Rate(rating) => {
            if let Some(track) = s.current().cloned() {
                let next = toggled(track.like, rating);
                if next == LikeStatus::Dislike {
                    crate::undo::skip(s, track);
                } else {
                    s.rate(&track, next, s.source());
                }
            }
        }
    }
    tick(s);
}

fn toggled(current: LikeStatus, pressed: LikeStatus) -> LikeStatus {
    if current == pressed {
        LikeStatus::Indifferent
    } else {
        pressed
    }
}

#[derive(Default)]
struct Seek {
    drag: Option<(TrackId, u64)>,
    hovered: bool,
    pointer: f32,
}

// Keep following local to this viewport. Its song can advance while the
// listener reads ahead, and a paused player has no playback wake to resume it.
#[derive(Default)]
struct Follow {
    until: Option<f64>,
    marker: String,
}

impl Follow {
    const RESUME: rune::WakeKey = rune::WakeKey::new(u64::from_be_bytes(*b"mini-lyr"));

    fn place(&mut self, key: &str, tx: &mut Tx) {
        key.clone_into(&mut self.marker);
        if self.until.is_none() {
            tx.scroll_center_in("mini-lines", key);
        }
    }

    fn resume(&mut self, tx: &mut Tx) {
        if self.until.take().is_some() {
            tx.cancel_wake(Self::RESUME);
        }
    }

    fn hold(&mut self, tx: &mut Tx) {
        let end = tx.clock() + 5.;
        self.until = Some(end);
        tx.wake_at_key(Self::RESUME, end);
    }

    fn poll(&mut self, tx: &mut Tx) {
        if self.until.is_some_and(|end| tx.clock() >= end) {
            self.until = None;
            tx.scroll_center_in("mini-lines", self.marker.clone());
        }
    }
}

/// Both Rune models use the same controls. A live overlay posts to the main
/// window. The probe already runs there and can issue the command directly.
trait Target: 'static {
    fn issue(&mut self, command: Command);
    fn seek_preview(&mut self) -> &mut Seek;
    fn follow(&mut self) -> &mut Follow;
}

// Rune offers Space to the focused button before the overlay's key handler.
// Catch it on the panel as well, leaving Enter to activate the focused control.
fn panel_key<T: Target>(model: &mut T, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key == Key::Escape || crate::shell::mini_shortcut(event) {
        if !tx.key_repeat() {
            model.issue(Command::Close);
        }
        return true;
    }
    if !matches!(&event.key, Key::Text(k) if k == " ")
        || event.mods.ctrl
        || event.mods.alt
        || event.mods.logo
        || event.mods.cmd
    {
        return false;
    }
    if !tx.key_repeat() {
        model.issue(Command::Toggle);
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Progress {
    active: Option<usize>,
    sung: usize,
    timing: (i64, u64),
    effects: bool,
}

impl Stage {
    fn progress(&self, moving: bool) -> Progress {
        Progress {
            active: self.active,
            // Animated words advance through a live clip without rebuilding text.
            sung: if moving { 0 } else { self.sung },
            timing: self.timing_key(),
            effects: self.effects,
        }
    }

    fn version(&self, moving: bool) -> (u64, bool, Progress, &'static str) {
        (
            self.revision,
            self.synced,
            self.progress(moving),
            self.status,
        )
    }
}

struct Frame {
    theme: Theme,
    reduce_motion: featherplay_store::ReduceMotion,
    #[cfg(any(not(feature = "probe"), test))]
    source: Arc<Source>,
    track: Option<Arc<Track>>,
    position: u64,
    playing: bool,
    restricted: bool,
    pinned: bool,
    offered: bool,
    stage: Option<Stage>,
    defer_stage: bool,
}

impl Frame {
    fn new(s: &State, old: Option<&Self>) -> Self {
        let track = s.current().map(|track| {
            old.and_then(|f| f.track.as_ref())
                .filter(|t| t.as_ref() == track)
                .cloned()
                .unwrap_or_else(|| Arc::new(track.clone()))
        });
        let stage = (s.settings.lyrics && s.settings.mini_lyrics).then(|| Stage::new(s));
        Self {
            theme: s.theme.for_overlay(),
            reduce_motion: s.settings.reduce_motion,
            #[cfg(any(not(feature = "probe"), test))]
            source: s.source(),
            track,
            position: s.position_ms,
            playing: s.player.as_ref().is_some_and(|p| p.playing),
            restricted: crate::rooms::controls_hidden(s),
            pinned: s.mini.pinned,
            offered: s.settings.lyrics,
            defer_stage: stage.is_some() && old.is_none_or(|f| f.defer_stage),
            stage,
        }
    }

    fn size(&self) -> (f32, f32) {
        if self.stage.is_some() {
            EXPANDED
        } else {
            COMPACT
        }
    }

    fn id(&self) -> Option<&TrackId> {
        self.track.as_ref().map(|track| &track.id)
    }

    #[cfg(any(not(feature = "probe"), test))]
    fn apply_posted(&self, s: &mut State, command: Command) {
        if self.accepts(s, command) {
            apply(s, command);
        }
    }

    /// An overlay command can wait behind a player or account notification.
    #[cfg(any(not(feature = "probe"), test))]
    fn accepts(&self, s: &State, command: Command) -> bool {
        if matches!(
            command,
            Command::Close | Command::Pin | Command::Show | Command::ShowLyrics | Command::Expand
        ) {
            return true;
        }
        let Some(track) = s.current() else {
            return false;
        };
        if self.id() != Some(&track.id) || !Arc::ptr_eq(&self.source, &s.source()) {
            return false;
        }
        match command {
            // Like toggles the latest intent. Not for me can skip the song,
            // so the button must still offer the action the listener saw.
            Command::Rate(LikeStatus::Like) => true,
            Command::Rate(rating) => self
                .track
                .as_ref()
                .is_some_and(|shown| toggled(shown.like, rating) == toggled(track.like, rating)),
            Command::Toggle => self.playing == s.player.as_ref().is_some_and(|p| p.playing),
            Command::Line(_) | Command::Retry => {
                let Some(old) = &self.stage else { return false };
                let current = Stage::new(s);
                expanded(s)
                    && old.revision == current.revision
                    && match command {
                        Command::Line(i) => old.synced && current.synced && i < current.len(),
                        _ => current.status == "Couldn't load lyrics",
                    }
            }
            _ => true,
        }
    }
}

#[cfg(feature = "probe")]
impl Target for State {
    fn issue(&mut self, command: Command) {
        apply(self, command);
    }

    fn seek_preview(&mut self) -> &mut Seek {
        &mut self.mini.seek
    }

    fn follow(&mut self) -> &mut Follow {
        &mut self.mini.follow
    }
}

#[cfg(feature = "probe")]
pub(crate) fn poll_follow(s: &mut State, tx: &mut Tx) {
    s.mini.follow.poll(tx);
}

#[cfg(feature = "probe")]
pub(crate) fn tick(s: &mut State) {
    if let Some((id, _)) = &s.mini.seek.drag
        && s.current().is_none_or(|t| t.id != *id)
    {
        s.mini.seek = Seek::default();
    }
}

#[cfg(feature = "probe")]
pub(crate) fn view(s: &State, width: f32) -> rune::El {
    let frame = Frame::new(s, None);
    let cover = s.current().map(|track| s.cover(track, frame.cover_size()));
    frame.render::<State>(
        width.min(frame.size().0),
        cover,
        &s.mini.seek,
        frame.reduce_motion.motion(true),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "probe")]
    #[test]
    fn mini_space_after_clicking_next_toggles_once_and_enter_still_skips() {
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        // Run the same view as the overlay without the main window's
        // playback shortcut, and record exactly what it sends.
        struct Recorder {
            frame: Frame,
            commands: Vec<Command>,
            seek: Seek,
            follow: Follow,
        }
        impl Target for Recorder {
            fn issue(&mut self, command: Command) {
                self.commands.push(command);
            }
            fn seek_preview(&mut self) -> &mut Seek {
                &mut self.seek
            }
            fn follow(&mut self) -> &mut Follow {
                &mut self.follow
            }
        }
        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("mini-player", true).unwrap();
        let model = Recorder {
            frame: Frame::new(&s, None),
            commands: Vec::new(),
            seek: Seek::default(),
            follow: Follow::default(),
        };
        let mut rt = Runtime::new(
            model,
            |m, _| m.frame.render::<Recorder>(COMPACT.0, None, &m.seek, true),
            COMPACT,
            Env::new(true, 1.),
        );
        rt.frame(0.);
        rt.settle_all();
        rt.click("mini-next");
        assert_eq!(rt.presented_focus_key(), Some("mini-next"));
        let space = KeyEvent::from(Key::Text(" ".into()));
        rt.key(space.clone());
        rt.repeat_key(space.clone());
        rt.key_up(space);
        rt.key(Key::Enter.into());
        rt.key_up(Key::Enter.into());
        rt.frame(1. / 60.);
        assert!(matches!(
            rt.state.commands.as_slice(),
            [Command::Next, Command::Toggle, Command::Next]
        ));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn mini_close_shortcut_ignores_extra_modifiers_and_repeats() {
        use rune::{Env, Mods, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("still-mini-player", true).unwrap();
        let mut rt = Runtime::new(s, |s, _| view(s, COMPACT.0), COMPACT, Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        rt.click("mini-pin");
        let shortcut = |mods| KeyEvent {
            key: Key::Command('m'),
            mods,
        };
        for extra in [Mods::SHIFT, Mods::ALT] {
            let chord = shortcut(Mods::CMD | extra);
            rt.key(chord.clone());
            rt.key_up(chord);
            rt.frame(0.);
            assert!(is_open(&rt.state), "closed with {extra:?}");
        }
        let key = shortcut(Mods::CMD);
        rt.repeat_key(key.clone());
        rt.key_up(key.clone());
        rt.frame(0.);
        assert!(is_open(&rt.state));
        rt.key(key.clone());
        rt.key_up(key);
        rt.frame(0.);
        assert!(!is_open(&rt.state));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn compact_controls_seek_immediately_and_send_playback_and_rating_actions_once() {
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-mini-player", true).unwrap();
        let track = s.player.as_mut().unwrap().current.as_mut().unwrap();
        track.like = LikeStatus::Indifferent;
        let id = track.id.clone();
        let quarter = track.duration.unwrap() / 4;
        let mut rt = Runtime::new(s, |s, _| view(s, COMPACT.0), COMPACT, Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        // The first frame still has transparent chrome. Present the settled
        // controls before reading the rail's hit bounds or pressing it.
        rt.frame(0.);
        let ([left, top, width, height], opacity) = rt.presented("mini-seek").unwrap();
        assert_eq!(opacity, 1.);
        let mut actions = rt.state.transport.capture_actions();
        let (x, y) = (left + width / 4., top + height / 2.);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.);
        let sent = actions.try_recv();
        let Ok(Action::SeekTo(at)) = sent else {
            panic!("expected a seek on click, got {sent:?}");
        };
        assert!(at.abs_diff(quarter) <= Duration::from_millis(1));
        assert_eq!(u128::from(rt.state.position_ms), at.as_millis());
        rt.click("mini-play");
        rt.click("mini-prev");
        rt.click("mini-next");
        rt.click("mini-like");
        rt.click("mini-dislike");
        assert!(matches!(actions.try_recv(), Ok(Action::Toggle)));
        assert!(matches!(actions.try_recv(), Ok(Action::Previous)));
        assert!(matches!(actions.try_recv(), Ok(Action::Next)));
        for expected in [LikeStatus::Like, LikeStatus::Dislike] {
            assert!(
                matches!(actions.try_recv(), Ok(Action::RateFrom(song, rating, origin))
                if song == id && rating == expected && Arc::ptr_eq(&origin, &rt.state.source()))
            );
        }
        assert!(matches!(actions.try_recv(), Ok(Action::Next)));
        assert!(actions.is_empty());
        assert!(rt.state.undo.is_some());
        rt.key(Key::Escape.into());
        rt.key_up(Key::Escape.into());
        rt.frame(0.);
        assert!(!is_open(&rt.state));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn posted_mini_likes_follow_each_press_but_never_cross_tracks_or_accounts() {
        use LikeStatus::{Dislike, Indifferent, Like};
        use featherplay_controller::controller::UiEvent;

        let mut s = crate::probe::start("still-mini-player", true).unwrap();
        let mut player = s.player.clone().unwrap();
        player.current.as_mut().unwrap().like = Indifferent;
        s.event(UiEvent::Player(player.clone()));
        let shown = Arc::new(Frame::new(&s, None));
        let post = s.post();
        let press = |rating| {
            let frame = shown.clone();
            post.send(move |s| frame.apply_posted(s, Command::Rate(rating)));
        };
        let mut actions = s.transport.capture_actions();

        // Both presses left the overlay before it received an updated frame.
        for (second, result) in [(Like, Indifferent), (Dislike, Dislike)] {
            press(Like);
            press(second);
            s.drain();
            for expected in [Like, result] {
                let sent = actions.try_recv();
                assert!(
                    matches!(&sent, Ok(Action::RateFrom(id, rating, origin))
                        if Some(id) == shown.id() && *rating == expected && Arc::ptr_eq(origin, &shown.source)),
                    "expected {expected:?}, got {sent:?}"
                );
            }
            if second == Dislike {
                assert!(matches!(actions.try_recv(), Ok(Action::Next)));
            }
            assert_eq!(s.current().unwrap().like, result);
            assert!(actions.is_empty());
        }

        // A stale Not for me must not undo the dislike, nor can a stale
        // Remove dislike turn into a skip after a Like.
        let disliked = Frame::new(&s, None);
        press(Dislike);
        press(Like);
        post.send(move |s| disliked.apply_posted(s, Command::Rate(Dislike)));
        s.drain();
        assert!(matches!(
            actions.try_recv(),
            Ok(Action::RateFrom(_, Like, _))
        ));
        assert!(actions.is_empty());

        press(Like);
        let mut other = player.clone();
        other.current.as_mut().unwrap().id.0.push_str("-other");
        s.event(UiEvent::Player(other));
        s.drain();
        assert!(actions.is_empty());

        s.event(UiEvent::Player(player));
        press(Like);
        s.event(UiEvent::Account { signed_in: true });
        s.drain();
        assert_eq!(shown.id(), s.current().map(|track| &track.id));
        assert!(actions.is_empty());
    }

    #[cfg(feature = "probe")]
    #[test]
    fn pinned_seek_previews_the_drag_and_sends_one_seek_on_release() {
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("mini-player", true).unwrap();
        let duration = s.current().unwrap().duration.unwrap();
        let mut actions = s.transport.capture_actions();
        let mut rt = Runtime::new(s, |s, _| view(s, COMPACT.0), COMPACT, Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        rt.click("mini-pin");
        let (x, y) = rt.find("mini-seek").unwrap();
        rt.pointer_down(x - 50., y);
        rt.pointer_move(x, y + 2.);
        rt.frame(0.01);
        assert!(rt.state.mini.seek.drag.is_some());
        assert!(actions.is_empty());
        rt.pointer_up(x, y + 2.);
        rt.frame(0.01);
        assert!(rt.state.mini.seek.drag.is_none());
        let Ok(Action::SeekTo(at)) = actions.try_recv() else {
            panic!("expected a seek on release");
        };
        assert!(at.abs_diff(duration / 2) <= Duration::from_millis(1));
        assert!(actions.is_empty());
    }

    #[cfg(feature = "probe")]
    #[test]
    fn pinned_player_keeps_its_lyrics_preference_but_reopens_unpinned() {
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-lyrics", true).unwrap();
        s.position_ms = 0;
        toggle(&mut s);
        let mut rt = Runtime::new(s, |s, _| view(s, EXPANDED.0), EXPANDED, Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        assert!(rt.find("mini-stage").is_none());
        rt.click("mini-pin");
        rt.click("mini-lyrics");
        rt.settle_all();
        assert!(rt.find("mini-stage").is_some());
        rt.click("mini-line-0");
        assert_eq!(rt.state.position_ms, 22_930);
        close_unpinned(&mut rt.state);
        assert!(expanded(&rt.state));
        rt.update(|s, _| {
            s.settings.lyrics = false;
            lyrics::sync(s);
        });
        rt.frame(0.);
        assert!(rt.find("mini-stage").is_none());
        assert!(rt.find("mini-lyrics").is_none());
        assert!(rt.state.settings.mini_lyrics);
        rt.click("mini-close");
        assert!(!is_open(&rt.state));
        rt.state.settings.lyrics = true;
        toggle(&mut rt.state);
        assert!(expanded(&rt.state));
        close_unpinned(&mut rt.state);
        assert!(!is_open(&rt.state));
    }

    #[cfg(feature = "probe")]
    #[test]
    fn hidden_main_follows_synced_lines_and_rejects_stale_overlay_commands() {
        use featherplay_controller::controller::UiEvent;
        let mut s = crate::probe::start("mini-player", true).unwrap();
        s.hidden = true;
        apply(&mut s, Command::Expand);
        assert!(expanded(&s));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !lyrics::ready(&s) {
            assert!(Instant::now() < deadline);
            s.drain();
            std::thread::park_timeout(Duration::from_millis(2));
        }
        // Bracket the first two California Lullabye timestamps. A line can
        // change within one 100 ms clock step, so the rows must update too.
        let mut player = s.player.clone().unwrap();
        player.playing = true;
        player.audible = true;
        let mut shown = Frame::new(&s, None);
        for (ms, active) in [
            (22_899, None),
            (22_900, Some(0)),
            (28_419, Some(0)),
            (28_420, Some(1)),
        ] {
            player.position = Duration::from_millis(ms);
            s.event(UiEvent::Player(player.clone()));
            let next = Frame::new(&s, Some(&shown));
            let stage = next.stage.as_ref().unwrap();
            assert_eq!(next.position, ms);
            assert!(stage.synced);
            assert_eq!(stage.active, active, "at {ms} ms");
            let old = shown.stage.as_ref().unwrap();
            if old.active != active {
                assert_ne!(
                    stage.version(true),
                    old.version(true),
                    "stale rows at {ms} ms"
                );
            }
            shown = next;
        }
        assert!(shown.accepts(&s, Command::Line(0)));
        assert!(shown.accepts(&s, Command::Seek(200)));
        lyrics::reload(&mut s);
        assert!(!shown.accepts(&s, Command::Line(0)));
        s.event(UiEvent::Account { signed_in: true });
        assert_eq!(shown.id(), s.current().map(|track| &track.id));
        assert!(!shown.accepts(&s, Command::Seek(200)));
        assert!(!shown.accepts(&s, Command::Next));
        assert!(shown.accepts(&s, Command::Close));
        close(&mut s);
        assert!(!expanded(&s));
        assert!(lyrics::ready(&s));
    }

    #[test]
    fn only_a_new_dislike_skips_the_song() {
        use LikeStatus::*;
        assert_eq!(toggled(Like, Dislike), Dislike);
        assert_eq!(toggled(Indifferent, Dislike), Dislike);
        assert_eq!(toggled(Dislike, Dislike), Indifferent);
        assert_eq!(toggled(Dislike, Like), Like);
        assert_eq!(toggled(Like, Like), Indifferent);
    }
}
