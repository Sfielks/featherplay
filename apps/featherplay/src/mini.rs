//! The tray player shares the main window's transport and lyric lookup. Only
//! its pin and what moves in it belong to the lifetime of an opening.

use std::sync::Arc;
use std::time::{Duration, Instant};

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{AccountAction, Action, Change};
use featherplay_core::model::{LikeStatus, Track, TrackId};
use featherplay_core::tr;
use featherplay_integrations::UiCommand;
use rune::{Key, KeyEvent, Tx};

#[cfg(feature = "probe")]
use crate::art;
use crate::controls::{self, Turned};
use crate::lyrics::{self, MiniLines};
use crate::ui::Theme;
use crate::ui::look::Look;
use crate::ui::small::{Kind, Tone, Toned};
use crate::{Page, State};

mod cover;
#[cfg(not(feature = "probe"))]
mod live;
mod moves;
mod seek;
mod view;
mod volume;
#[cfg(not(feature = "probe"))]
pub(crate) use live::{attach, tick};

use moves::Moves;

const WIDTH: f32 = 384.;
/// The player, and the words over or under it.
const DECK: f32 = 202.;
const WORDS: f32 = 200.;
pub(crate) const COMPACT: (f32, f32) = (WIDTH, DECK);
const EXPANDED: (f32, f32) = (WIDTH, DECK + WORDS);
const REOPEN_GUARD: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(crate) struct Mini {
    open: bool,
    pinned: bool,
    dismissed: Option<Instant>,
    /// The colour of the cover that is shown, which stays until the next one
    /// has some.
    tone: Option<Toned>,
    #[cfg(not(feature = "probe"))]
    host: live::Host,
    #[cfg(feature = "probe")]
    moves: Moves,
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
    Volume(Turned),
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
        Command::Volume(turned) => controls::turn_volume(s, turned),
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

/// Both Rune models use the same controls. A live overlay posts to the main
/// window. The probe already runs there and can issue the command directly.
trait Target: 'static {
    fn issue(&mut self, command: Command);
    fn moves(&mut self) -> &mut Moves;
}

// Rune offers Space to the focused button before the overlay's key handler.
// Catch it on the panel as well, leaving Enter to activate the focused control.
fn panel_key<T: Target>(model: &mut T, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key == Key::Escape && event.mods.is_empty() {
        let (open, back) = model.moves().volume.dismiss();
        if let Some(level) = back {
            model.issue(Command::Volume(Turned::Set(level)));
        }
        if open {
            tx.request_poll();
            return true;
        }
    }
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

/// What one state of the player looks like. It crosses over to the window.
struct Frame {
    theme: Theme,
    look: Look,
    tone: Tone,
    reduced: bool,
    #[cfg_attr(all(feature = "probe", not(test)), expect(dead_code))]
    source: Arc<Source>,
    track: Option<Arc<Track>>,
    position: u64,
    playing: bool,
    /// How fast the song's clock runs, if it does.
    speed: Option<f64>,
    /// Why this listener can't choose the song or the place in it.
    why: Option<String>,
    /// The level, and whether it is off.
    volume: (f32, bool),
    /// Where the song came from: 1 from the right, -1 from the left.
    side: f32,
    pinned: bool,
    offered: bool,
    stage: Option<MiniLines>,
    /// The words lie under the player, away from the taskbar.
    below: bool,
}

impl Frame {
    fn new(s: &State, old: Option<&Self>) -> Self {
        let track = s.current().map(|track| {
            old.and_then(|f| f.track.as_ref())
                .filter(|t| t.as_ref() == track)
                .cloned()
                .unwrap_or_else(|| Arc::new(track.clone()))
        });
        let theme = s.theme.for_overlay();
        let tone = Toned::of(s, s.mini.tone.as_ref(), Kind::Mini);
        let player = s.player.as_deref();
        let restricted = crate::rooms::controls_hidden(s);
        Self {
            look: tone.look(&theme),
            theme,
            tone,
            reduced: !s.settings.reduce_motion.motion(!s.wheel.reduced.get()),
            source: s.source(),
            track,
            position: s.position_ms,
            playing: player.is_some_and(|p| p.playing),
            speed: player
                .filter(|p| p.audible && p.playing && !p.loading)
                .map(|p| f64::from(p.speed.clamp(0.1, 4.))),
            why: restricted
                .then(|| tr!("{} chooses the songs", crate::rooms::host_name(s)).to_string()),
            volume: controls::volume_shows(s),
            side: s.controls.names.from,
            pinned: s.mini.pinned,
            offered: s.settings.lyrics,
            stage: (s.settings.lyrics && s.settings.mini_lyrics).then(|| MiniLines::new(s)),
            below: false,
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
            Command::Close
                | Command::Pin
                | Command::Show
                | Command::ShowLyrics
                | Command::Expand
                | Command::Volume(_)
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
                let current = MiniLines::new(s);
                expanded(s)
                    && old.revision == current.revision
                    && match command {
                        Command::Line(i) => old.synced && current.synced && i < current.len(),
                        _ => current.state == lyrics::Match::Failed,
                    }
            }
            _ => true,
        }
    }
}

/// The ground that Mini has for the song, for what else shows its colour.
#[cfg(feature = "probe")]
pub(crate) fn ground(s: &State) -> rune::Color {
    Toned::of(s, s.mini.tone.as_ref(), Kind::Mini).ground
}

pub(crate) fn song_ground(s: &mut State) -> rune::Color {
    take_tone(s);
    s.mini
        .tone
        .as_ref()
        .expect("the one just taken")
        .tone
        .ground
}

/// Take the colour of the cover once it is there.
fn take_tone(s: &mut State) {
    if let Some(new) = Toned::take(s, s.mini.tone.as_ref(), Kind::Mini) {
        s.mini.tone = Some(new);
    }
}

#[cfg(feature = "probe")]
impl Target for State {
    fn issue(&mut self, command: Command) {
        apply(self, command);
    }

    fn moves(&mut self) -> &mut Moves {
        &mut self.mini.moves
    }
}

/// The probe draws the window's view in its own, on its own frames.
#[cfg(feature = "probe")]
pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if !is_open(s) && !s.mini.moves.shown() {
        return false;
    }
    take_tone(s);
    let frame = Frame::new(s, None);
    let picture = picture(s);
    let open = is_open(s);
    let moves = &mut s.mini.moves;
    moves.clock = crate::ui::small::Clock {
        ms: frame.position as f64,
        since: tx.clock(),
        speed: frame.speed,
    };
    moves.poll(&frame, &picture, open, tx)
}

#[cfg(feature = "probe")]
fn picture(s: &State) -> cover::Picture {
    let track = s.current();
    let url = track.and_then(art::track_url);
    match track.zip(url) {
        Some((track, url)) => cover::Picture::Song(url.as_ref().into(), Arc::new(track.clone())),
        None => cover::Picture::None,
    }
}

#[cfg(feature = "probe")]
pub(crate) fn tick(_: &mut State) {}

#[cfg(feature = "probe")]
pub(crate) fn view(s: &State) -> rune::El {
    let frame = Frame::new(s, None);
    let draw = |picture: &cover::Picture| match picture {
        cover::Picture::Song(_, track) => s.cover(track, cover::SIDE),
        _ => rune::el(),
    };
    frame.render::<State>(&s.mini.moves, &draw, s.position_ms, s.desk)
}

/// The window with its clock, for the tests.
#[cfg(all(test, feature = "probe"))]
pub(crate) fn runtime(s: State) -> rune::Runtime<State> {
    let size = Frame::new(&s, None).size();
    let mut spec = rune::AppSpec::without_init("mini", size, |s: &State, _: &mut _| view(s));
    spec.poll = Some(|s, _, tx| poll(s, tx));
    let mut rt = rune::App::new(spec)
        .with_state(s)
        .headless_runtime(size, rune::Env::new(true, 1.));
    // It fades in first.
    for _ in 0..40 {
        rt.frame(1. / 60.);
    }
    rt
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
            moves: Moves,
        }
        impl Target for Recorder {
            fn issue(&mut self, command: Command) {
                self.commands.push(command);
            }
            fn moves(&mut self) -> &mut Moves {
                &mut self.moves
            }
        }
        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("mini-player", true).unwrap();
        let model = Recorder {
            frame: Frame::new(&s, None),
            commands: Vec::new(),
            moves: Moves::default(),
        };
        let mut rt = Runtime::new(
            model,
            |m, _| {
                m.frame
                    .render::<Recorder>(&m.moves, &|_| rune::el(), 0, false)
            },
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
        use rune::{Mods, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("still-mini-player", true).unwrap();
        let mut rt = runtime(s);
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
        use rune::tooling::HeadlessScopeGuard;

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-mini-player", true).unwrap();
        let track = s.player.as_mut().unwrap().current.as_mut().unwrap();
        track.like = LikeStatus::Indifferent;
        let id = track.id.clone();
        let quarter = track.duration.unwrap() / 4;
        let mut rt = runtime(s);
        rt.frame(0.);
        rt.settle_all();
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
        use rune::tooling::HeadlessScopeGuard;

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("mini-player", true).unwrap();
        let duration = s.current().unwrap().duration.unwrap();
        let mut actions = s.transport.capture_actions();
        let mut rt = runtime(s);
        rt.frame(0.);
        rt.settle_all();
        rt.click("mini-pin");
        let (x, y) = rt.find("mini-seek").unwrap();
        rt.pointer_down(x - 50., y);
        rt.pointer_move(x, y + 2.);
        rt.frame(0.01);
        assert!(rt.state.mini.moves.seek.held());
        assert!(actions.is_empty());
        rt.pointer_up(x, y + 2.);
        rt.frame(0.01);
        assert!(!rt.state.mini.moves.seek.held());
        let Ok(Action::SeekTo(at)) = actions.try_recv() else {
            panic!("expected a seek on release");
        };
        assert!(at.abs_diff(duration / 2) <= Duration::from_millis(1));
        assert!(actions.is_empty());
    }

    #[cfg(feature = "probe")]
    #[test]
    fn pinned_player_keeps_its_lyrics_preference_but_reopens_unpinned() {
        use rune::tooling::HeadlessScopeGuard;

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-lyrics", true).unwrap();
        s.position_ms = 0;
        toggle(&mut s);
        let mut rt = runtime(s);
        rt.frame(0.);
        rt.settle_all();
        assert!(rt.find("mini-stage").is_none());
        rt.click("mini-pin");
        rt.click("mini-lyrics");
        rt.settle_all();
        assert!(rt.find("mini-stage").is_some());
        let line = lyrics::regressions::line_key(&rt).unwrap();
        assert!(line.ends_with("-line-0"));
        rt.click(&line);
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
    fn hidden_main_has_the_lines_and_rejects_stale_overlay_commands() {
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
        let shown = Frame::new(&s, None);
        assert!(shown.stage.as_ref().is_some_and(|stage| stage.synced));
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
