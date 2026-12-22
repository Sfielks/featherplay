//! The transport, current track and Now playing page share the controller's projection.

mod bar;
pub(crate) use bar::{bar, cover_middle, measured, outer};
mod cover;
pub(crate) use cover::{pending as pending_cover, poll as poll_cover};
mod light;
mod more;
mod now_playing;
pub(crate) use now_playing::{transport_button, view as now_playing};
mod panels;
#[cfg(all(test, feature = "probe"))]
mod parity;
pub(crate) use panels::play_on;
pub(crate) use panels::{
    SpeakerNotice, active_speaker, network_speakers, pick_device, pick_speaker, speaker_notice,
};
mod sliders;
pub(crate) use sliders::{flush_volume, step as step_volume, wheel_step};
mod visualizer;
mod volume;
mod words;

use std::sync::Arc;

use featherplay_controller::catalog::Source;
use featherplay_controller::controller::{SleepState, SpeakersState, UiEvent};
use featherplay_core::model::{LikeStatus, RepeatMode, Track, TrackId};
use rune::{El, LiveShape, Shape};

use crate::State;
use crate::ui::motion::{self, Followers, Swell, Trail};
use crate::ui::parts::slide::Slide;

#[derive(Default)]
pub(crate) struct Controls {
    releases: now_playing::Releases,
    cover: cover::Dissolve,
    morph_play: bool,
    /// Play into Pause and back.
    play: Swell,
    /// What follows the moves in the last view of the bar.
    followers: Followers<Moves>,
    light: light::Light,
    /// The song a drag on the seek line began in.
    scrub: Option<TrackId>,
    seek: Slide,
    /// When the line moves on by a pixel.
    seek_due: Option<f64>,
    volume: Slide,
    /// Its knob, on the way to a level that no hand holds it at.
    level: Trail,
    /// How far it is off: the speaker's waves, its cross and the hollow knob.
    off: Swell,
    /// How far a hand has taken the knob.
    taken: Swell,
    volume_popup: volume::Popup,
    more_volume: Slide,
    silences: Vec<featherplay_controller::controller::Mark>,
    volume_hint: sliders::VolumeHint,
    /// The level a drag began at, and whether it was off by Mute.
    volume_drag: Option<(f32, bool)>,
    volume_wake: Option<f64>,
    unmuted: Option<f32>,
    /// Off by Mute, rather than turned down to nothing.
    silenced: bool,
    panel: Option<panels::Open>,
    /// The song that could not be played.
    failed: Option<TrackId>,
    /// Something changed that the bar may have to tell.
    news: bool,
    told_song: Option<TrackId>,
    told_word: String,
    sleep: Option<SleepState>,
    sleep_at: String,
    speakers: Option<SpeakersState>,
    speaker_ui: panels::SpeakerUi,
    visualizer: visualizer::Visualizer,
}

/// What moves in the bar without a new view, each from 0 to 1.
#[derive(Clone, Copy, PartialEq)]
struct Moves {
    play: f32,
    /// The capsule's size, and what it holds.
    volume: [f32; 2],
    off: f32,
}

impl Controls {
    fn moves(&self) -> Moves {
        Moves {
            play: self.play.value(),
            volume: self.volume_popup.opening().at(),
            off: self.off.value(),
        }
    }

    fn shape(&self, draw: impl Fn(&Moves, Shape) -> Shape + 'static) -> LiveShape {
        self.followers.shape(&self.moves(), draw)
    }
}

pub(crate) fn busy(s: &State) -> bool {
    s.controls.panel.is_some() || s.controls.scrub.is_some() || s.controls.volume_drag.is_some()
}

/// Escape gives a drag up, or else closes the volume's capsule.
pub(crate) fn let_go(s: &mut State, tx: &mut rune::Tx) -> bool {
    sliders::let_go(s) || volume::escape(s, tx)
}

/// A press anywhere in the window.
pub(crate) fn pressed(s: &mut State, at: [f32; 2]) {
    volume::pressed(s, at);
}

fn visible(s: &State) -> bool {
    !s.hidden && !crate::account::pending(s) && crate::lyrics::controls_visible(s)
}

pub(crate) fn poll(s: &mut State, tx: &mut rune::Tx) -> bool {
    // The controller acknowledges a toggle on a later poll. Rune normally
    // snaps changes on frames without input, including a media-key toggle.
    let flips = std::mem::take(&mut s.controls.morph_play) && visible(s);
    if flips {
        tx.animated();
    }
    let was = s.controls.moves();
    let playing = s
        .player
        .as_deref()
        .is_some_and(|p| p.current.is_some() && p.playing);
    let turns = !s.wheel.reduced.get() && (flips || s.controls.play.moving());
    s.controls
        .play
        .step(playing, motion::speed::MARK, tx.clock(), turns);
    now_playing::poll(s);
    words::poll(s, tx);
    sliders::poll(s, tx);
    let dirty = visualizer::poll(s, tx) | sliders::poll_hint(s, tx) | volume::poll(s, tx);
    let moves = s.controls.moves();
    if moves != was {
        s.controls.followers.at(&moves);
    }
    let c = &s.controls;
    let volume =
        c.volume_popup.opening().moving() || c.level.moving() || c.off.moving() || c.taken.moving();
    if c.play.moving() || volume {
        tx.wake_after(std::time::Duration::ZERO);
    }
    dirty
}

pub(crate) fn event(s: &mut State, event: &UiEvent) {
    words::event(s, event);
    match event {
        UiEvent::Player(p) => {
            cover::change(s, p.current.as_ref());
            // A poll can drain several updates. A second flip cancels the
            // first, and a track replacement starts with a fresh disc.
            if let Some(old) = &s.player
                && let (Some(a), Some(b)) = (&old.current, &p.current)
                && a.id == b.id
            {
                s.controls.morph_play ^= old.playing != p.playing;
            } else {
                s.controls.morph_play = false;
            }
            if s.controls.scrub.as_ref().is_some_and(|id| {
                p.current
                    .as_ref()
                    .is_none_or(|t| &t.id != id || t.duration.is_none_or(|d| d.is_zero()))
            }) {
                s.controls.scrub = None;
                s.controls.seek.let_go();
            }
            if s.current().map(|t| &t.id) != p.current.as_ref().map(|t| &t.id) {
                s.controls.speaker_ui.see_lost();
            }
        }
        UiEvent::Silences(marks) => s.controls.silences.clone_from(marks),
        UiEvent::Sleep(timer) => panels::sleep_changed(s, *timer),
        UiEvent::Speakers(state) => panels::speakers_changed(s, state),
        UiEvent::Account { .. }
        | UiEvent::Identity(_)
        | UiEvent::AskIdentity
        | UiEvent::Unreachable => {
            s.controls.releases = Default::default();
            s.controls.cover = cover::Dissolve::Clear;
        }
        _ => {}
    }
}

fn artists(track: &Track) -> String {
    track
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn like_action(s: &State, track: &Track, button: El) -> El {
    let source = s.source();
    let track_id = track.id.clone();
    button.on_press(move |s: &mut State| {
        if let Some(track) = s.current().filter(|t| t.id == track_id).cloned() {
            rate_like(s, &track, source.clone());
        }
    })
}

fn rate_like(s: &mut State, track: &Track, source: Arc<Source>) {
    let status = if track.like == LikeStatus::Like {
        LikeStatus::Indifferent
    } else {
        LikeStatus::Like
    };
    s.rate(track, status, source);
}

fn dislike_action(s: &State, track: &Track, button: El) -> El {
    let source = s.source();
    let track_id = track.id.clone();
    button.on_press(move |s: &mut State| {
        if let Some(track) = s.current().filter(|t| t.id == track_id).cloned() {
            rate_dislike(s, track, source.clone());
        }
    })
}

fn rate_dislike(s: &mut State, track: Track, source: Arc<Source>) {
    if !crate::menus::current(s, &source) {
        return;
    }
    if track.like == LikeStatus::Dislike {
        s.rate(&track, LikeStatus::Indifferent, source);
    } else {
        crate::undo::skip(s, track);
    }
}

pub(crate) fn next_repeat(mode: RepeatMode) -> RepeatMode {
    match mode {
        RepeatMode::Off => RepeatMode::All,
        RepeatMode::All => RepeatMode::One,
        RepeatMode::One => RepeatMode::Off,
    }
}
