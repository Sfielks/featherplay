//! Short-lived bar dialogs. Discovery and timer updates belong to the controller.
use featherplay_controller::controller::{
    AccountAction, Action, Change, SleepAction, SleepKind, SleepState, SpeakerAction,
    SpeakerOutput, SpeakersState,
};
use featherplay_controller::place::Place;
use featherplay_core::tr;
use featherplay_platform::system::{ClockFormat, LocalTime, clock_format, local_time};
use rune::{Align, El, Side, col, row};
use std::time::Duration;

use crate::State;
use crate::ui::{Icon, body, button, icon_button, scroll, section};

mod speakers;
pub(crate) use speakers::{
    SpeakerNotice, SpeakerUi, active_speaker, network_speakers, pick_device, pick_speaker,
    speaker_notice,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
    Sleep,
    PlayOn,
    Speed,
}

pub(crate) fn play_on(s: &mut State) {
    s.controls.panel = Some(Panel::PlayOn);
    s.controls.speaker_ui.answered = false;
    crate::preferences::scan_devices(s);
    if s.settings.find_speakers {
        s.send(Action::Speakers(SpeakerAction::StartDiscovery));
    }
}

fn close(s: &mut State) {
    if s.controls.panel.take() == Some(Panel::PlayOn) {
        s.send(Action::Speakers(SpeakerAction::StopDiscovery));
    }
}

pub(super) fn active(output: &SpeakerOutput) -> Option<&str> {
    match output {
        SpeakerOutput::Connecting { id, .. } | SpeakerOutput::Playing { id, .. } => Some(id),
        SpeakerOutput::Lost { .. } | SpeakerOutput::ThisPc => None,
    }
}

pub(super) fn speakers_changed(s: &mut State, next: &SpeakersState) {
    let old = s.controls.speakers.as_ref().map(|state| &state.output);
    if old.and_then(active) != active(&next.output) {
        // A gesture or saved mute level for one output must not change another.
        s.controls.volume_drag = None;
        s.controls.volume_hint = super::sliders::VolumeHint::Off;
        s.controls.unmuted = None;
    }
    s.controls.speaker_ui.answered |= !next.searching;
    if old != Some(&next.output) {
        speakers::changed(s, &next.output);
    }
    s.controls.speakers = Some(next.clone());
}

pub(super) fn remaining(s: &State, timer: SleepState) -> String {
    if timer.fading {
        s.tr("Fading out")
    } else {
        tr!("{} min left", timer.minutes)
    }
}

fn pause_time(now: LocalTime, left: Duration, format: ClockFormat) -> String {
    let minutes = u64::from(now.hour) * 60 + u64::from(now.minute);
    let seconds = Duration::new(u64::from(now.second), u32::from(now.millis) * 1_000_000);
    format.time(minutes + (seconds + left).as_secs() / 60)
}

pub(super) fn sleep_changed(s: &mut State, timer: Option<SleepState>) {
    // The controller sends the exact time left only when the displayed minute
    // changes. Adding it to the clock on each popup open would move the deadline.
    if let Some(t) = timer.filter(|t| t.kind == SleepKind::Time && !t.fading) {
        s.controls.sleep_at = pause_time(local_time(), t.left, clock_format());
    }
    s.controls.sleep = timer;
}

fn sleep_line(s: &State, timer: SleepState, album: bool) -> String {
    if timer.fading {
        return s.tr("Fading out");
    }
    let minutes = timer.minutes;
    match timer.kind {
        SleepKind::Time => tr!("Pauses at {} (in {} min)", s.controls.sleep_at, minutes),
        SleepKind::SongEnd => tr!("Pauses when this song ends (in {} min)", minutes),
        SleepKind::ListEnd if album => tr!("Pauses when this album ends (in {} min)", minutes),
        SleepKind::ListEnd => tr!("Pauses when this playlist ends (in {} min)", minutes),
    }
}

pub(super) fn popup(s: &State, panel: Panel) -> El {
    let t = &s.theme;
    let (trigger, label, content) = match panel {
        Panel::Speed => ("bar-speed", "Playback speed", speed(s)),
        Panel::Sleep => ("sleep", "Sleep timer", sleep(s)),
        Panel::PlayOn => ("play-on", "Play on", speakers::view(s)),
    };
    let label = s.tr(label);
    let popup = crate::ui::transient_popup(close)
        .key("bar-popup")
        .w(if panel == Panel::Speed { 408. } else { 324. })
        .h(match panel {
            Panel::Sleep => {
                if s.controls.sleep.is_some() {
                    284.
                } else {
                    216.
                }
            }
            Panel::PlayOn => 312.,
            Panel::Speed => 108.,
        })
        .px(14.)
        .py(14.)
        .gap(12.)
        .fill(t.raised)
        .border(1., t.border)
        .radius(16.)
        .anchored_fit("player-bar", Side::Top, Align::End, 6.)
        .focus_return(trigger)
        .role("dialog")
        .label(&label)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(section(t, &label).grow(1.))
                .child(
                    icon_button(t, "bar-popup-close", &s.tr("Close"), Icon::Close, false)
                        .on_press(close),
                ),
        )
        .child(scroll("bar-popup-content").gap(6.).child(content));
    let popup = crate::frosted::Surface::Popover.apply(s, popup);
    crate::ui::motion::menu(popup, s.wheel.reduced.get())
}

pub(super) fn speed_label(value: u8) -> String {
    format!("{}×", f32::from(value) / 100.)
}

fn speed(s: &State) -> El {
    let mut choices = row().w_full().gap(4.);
    for value in featherplay_store::Settings::SPEEDS {
        let label = speed_label(value);
        let selected = s.settings.playback_speed == value;
        choices = choices.child(
            button(&s.theme, &format!("speed-{value}"), &label, selected)
                .px(6.)
                .grow(1.)
                .on_press(move |s: &mut State| {
                    let change = Change::PlaybackSpeed(value);
                    if !crate::rooms::following(s)
                        && s.send(Action::Account(AccountAction::Set(change.clone())))
                    {
                        change.apply(&mut s.settings);
                    }
                    close(s);
                }),
        );
    }
    choices
}

fn sleep(s: &State) -> El {
    let t = &s.theme;
    let timer = s.controls.sleep;
    let player = s.player.as_deref().filter(|p| p.current.is_some());
    let album = player
        .is_some_and(|p| !p.radio && matches!(p.queue.playing_from.page, Some(Place::Album(_))));
    let pick = |key: &str, label: &'static str, action, selected| {
        button(t, key, &s.tr(label), selected)
            .px(8.)
            .on_press(move |s: &mut State| {
                if s.send(Action::Sleep(action)) {
                    close(s);
                }
            })
    };
    let mut options = col().w_full().gap(8.);
    if let Some(timer) = timer {
        options = options.child(body(t, &sleep_line(s, timer, album)).w_full().max_lines(0));
    }
    let mut times = row().w_full().gap(4.);
    for (minutes, label) in [
        (15, "15 min"),
        (30, "30 min"),
        (45, "45 min"),
        (60, "1 hour"),
    ] {
        times = times.child(
            pick(
                &format!("sleep-{minutes}"),
                label,
                SleepAction::Minutes(minutes),
                false,
            )
            .grow(1.),
        );
    }
    options = options.child(times);
    if let Some(p) = player {
        options = options.child(pick(
            "sleep-song",
            "End of song",
            SleepAction::SongEnd,
            timer.is_some_and(|t| t.kind == SleepKind::SongEnd),
        ));
        if !p.radio {
            let label = if album {
                "End of album"
            } else {
                "End of playlist"
            };
            options = options.child(pick(
                "sleep-list",
                label,
                SleepAction::ListEnd,
                timer.is_some_and(|t| t.kind == SleepKind::ListEnd),
            ));
        }
    }
    if timer.is_some() {
        options = options.child(
            row()
                .w_full()
                .gap(8.)
                .child(pick("sleep-add", "+15 min", SleepAction::AddQuarter, false).grow(1.))
                .child(pick("sleep-off", "Turn off", SleepAction::Off, false).grow(1.)),
        );
    }
    options
}

#[test]
fn pause_time_uses_the_exact_time_left_across_midnight() {
    let now = LocalTime {
        hour: 23,
        minute: 50,
        second: 59,
        millis: 900,
        ..Default::default()
    };
    let left = Duration::from_millis(22 * 60_000 + 200);
    assert_eq!(pause_time(now, left, ClockFormat::H12), "12:13 AM");
    assert_eq!(pause_time(now, left, ClockFormat::H24), "00:13");
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn outside_wheel_closes_bar_popups_without_scrolling_or_changing_volume() {
    use rune::{Env, WheelEvent, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-home", true).unwrap();
    s.settings.sleep_timer = true;
    s.settings.playback_speed = 125;
    s.settings.find_speakers = false;
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    let wheel = WheelEvent::new(0., -60.).notch(true).ticks(Some(-1.));
    let (page_x, page_y) = rt.find("home-feed").unwrap();
    let (bar_x, bar_y) = rt.find("volume").unwrap();
    let volume = rt.state.player.as_ref().unwrap().volume;
    let offset = rt.scroll_offset_f64("home-feed").unwrap().1;
    for (trigger, x, y) in [
        ("sleep", page_x, page_y),
        ("play-on", page_x, page_y),
        ("bar-speed", bar_x, bar_y),
    ] {
        rt.click(trigger);
        rt.frame(0.);
        assert!(rt.find("bar-popup").is_some(), "{trigger}");
        rt.wheel_event(wheel.at(x, y));
        rt.frame(0.);
        assert!(rt.state.controls.panel.is_none(), "{trigger}");
        assert_eq!(rt.scroll_offset_f64("home-feed").unwrap().1, offset);
        assert_eq!(rt.state.player.as_ref().unwrap().volume, volume);
    }

    // Both targets should respond to subsequent notches.
    rt.wheel_event(wheel.at(bar_x, bar_y));
    rt.frame(0.);
    assert!(
        rt.state.player.as_ref().unwrap().volume < volume,
        "volume at {:?} after wheel at ({bar_x}, {bar_y}), popup {:?}, reduced {}",
        rt.presented("volume"),
        rt.presented("bar-popup"),
        rt.state.wheel.reduced.get(),
    );
    rt.frame(0.5);
    rt.wheel_event(wheel.at(page_x, page_y));
    rt.frame(0.);
    assert!(rt.scroll_offset_f64("home-feed").unwrap().1 > offset);
}
