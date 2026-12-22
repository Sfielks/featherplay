//! The transport, current track and Now playing page share the controller's projection.

mod bar;
pub(crate) use bar::button as transport_button;
pub(crate) use bar::{bar, measured};
mod cover;
pub(crate) use cover::{pending as pending_cover, poll as poll_cover};
mod now_playing;
pub(crate) use now_playing::view as now_playing;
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

use featherplay_controller::controller::{SleepState, SpeakersState, UiEvent};
use featherplay_core::model::{LikeStatus, RepeatMode, Track, TrackId};
use rune::El;

use crate::State;

#[derive(Default)]
pub(crate) struct Controls {
    releases: now_playing::Releases,
    cover: cover::Dissolve,
    morph_play: bool,
    scrub: Option<(TrackId, u64)>,
    progress: sliders::Progress,
    silences: Vec<featherplay_controller::controller::Mark>,
    volume_hint: sliders::VolumeHint,
    volume_drag: Option<f32>,
    volume_wake: Option<f64>,
    unmuted: Option<f32>,
    panel: Option<panels::Panel>,
    sleep: Option<SleepState>,
    sleep_at: String,
    speakers: Option<SpeakersState>,
    speaker_ui: panels::SpeakerUi,
    visualizer: visualizer::Visualizer,
}

pub(crate) fn busy(s: &State) -> bool {
    s.controls.panel.is_some() || s.controls.scrub.is_some() || s.controls.volume_drag.is_some()
}

fn visible(s: &State) -> bool {
    !s.hidden && !crate::account::pending(s) && crate::lyrics::controls_visible(s)
}

pub(crate) fn poll(s: &mut State, tx: &mut rune::Tx) -> bool {
    // The controller acknowledges a toggle on a later poll. Rune normally
    // snaps changes on frames without input, including a media-key toggle.
    if std::mem::take(&mut s.controls.morph_play) && visible(s) {
        tx.animated();
    }
    now_playing::poll(s);
    sliders::poll(s, tx);
    visualizer::poll(s, tx) | sliders::poll_hint(s, tx)
}

pub(crate) fn event(s: &mut State, event: &UiEvent) {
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
            if s.controls.scrub.as_ref().is_some_and(|(id, _)| {
                p.current
                    .as_ref()
                    .is_none_or(|t| &t.id != id || t.duration.is_none_or(|d| d.is_zero()))
            }) {
                s.controls.scrub = None;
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
            let status = if track.like == LikeStatus::Like {
                LikeStatus::Indifferent
            } else {
                LikeStatus::Like
            };
            s.rate(&track, status, source.clone());
        }
    })
}

fn dislike_action(s: &State, track: &Track, button: El) -> El {
    let source = s.source();
    let track_id = track.id.clone();
    button.on_press(move |s: &mut State| {
        if let Some(track) = s.current().filter(|t| t.id == track_id).cloned()
            && crate::menus::current(s, &source)
        {
            if track.like == LikeStatus::Dislike {
                s.rate(&track, LikeStatus::Indifferent, source.clone());
            } else {
                crate::undo::skip(s, track);
            }
        }
    })
}

pub(crate) fn next_repeat(mode: RepeatMode) -> RepeatMode {
    match mode {
        RepeatMode::Off => RepeatMode::All,
        RepeatMode::All => RepeatMode::One,
        RepeatMode::One => RepeatMode::Off,
    }
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn volume_stays_usable_at_minimum_window_size_and_maximum_zoom() {
    let _scope = rune::tooling::HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("now-playing", true).unwrap();
    s.settings.zoom = 150;
    s.settings.sleep_timer = true;
    s.settings.lyrics = true;
    let mut rt = crate::shell::app(s).headless_runtime((860., 600.), rune::Env::new(true, 1.));
    rt.frame(0.);
    assert_eq!(rt.zoom(), 1.5);
    assert!(rt.find("sleep").is_some() && rt.find("bar-lyrics").is_some());
    let label = rt.state.tr("Volume");
    let volume = rt.find_by_role_in("player-bar", "slider", &label).unwrap();
    let [x, _, w, _] = volume.rect;
    assert!(
        volume.focusable && w >= 64. && x + w <= rt.viewport().0,
        "{:?}",
        volume.rect
    );
    rt.click_by_role_in("player-bar", "slider", &label);
    assert!((rt.state.player.as_ref().unwrap().volume - 0.5).abs() < 0.02);
}
