//! Play on and the output choices shared with Sound settings.
use featherplay_controller::controller::{
    Action, Change, LostWhy, Speaker, SpeakerAction, SpeakerOutput,
};
use featherplay_core::tr;
use rune::{El, col};

use super::{active, close, play_on};
use crate::state::ToastAction;
use crate::ui::{Icon, body, button, hit, muted, section};
use crate::{Page, State, preferences};

#[derive(Default)]
pub(crate) struct SpeakerUi {
    pub(super) answered: bool,
    told_delay: bool,
    asked_back: bool,
}

pub(crate) fn active_speaker(s: &State) -> Option<&str> {
    active(&s.controls.speakers.as_ref()?.output)
}

pub(crate) fn network_speakers(s: &State) -> &[Speaker] {
    s.controls
        .speakers
        .as_ref()
        .filter(|_| s.settings.find_speakers)
        .map_or(&[], |state| &state.speakers)
}

pub(crate) fn pick_device(s: &mut State, id: Option<String>) {
    if active_speaker(s).is_some() {
        if !s.send(Action::Speakers(SpeakerAction::Disconnect)) {
            return;
        }
        s.controls.speaker_ui.asked_back = true;
    }
    if s.settings.output_device != id {
        preferences::save(s, Change::OutputDevice(id));
    }
}

pub(crate) fn pick_speaker(s: &mut State, id: &str) {
    if active_speaker(s) != Some(id) && network_speakers(s).iter().any(|speaker| speaker.id == id) {
        s.send(Action::Speakers(SpeakerAction::Connect(id.to_owned())));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeakerNotice {
    Resume,
    Pause,
    Why,
}

pub(super) fn changed(s: &mut State, output: &SpeakerOutput) {
    if matches!(s.toast_action, Some(ToastAction::Speaker(_))) {
        s.dismiss_notice();
    }
    let ui = &mut s.controls.speaker_ui;
    let asked_back = ui.asked_back;
    if matches!(output, SpeakerOutput::ThisPc | SpeakerOutput::Lost { .. }) {
        ui.asked_back = false;
    }
    match output {
        SpeakerOutput::Playing { name, .. } if !ui.told_delay => {
            ui.told_delay = true;
            s.notice(tr!("Playing on {}. It's a few seconds behind.", name));
        }
        SpeakerOutput::ThisPc if asked_back => s.notice(s.tr("Playing on this PC")),
        SpeakerOutput::Lost { name, why } => {
            let (message, action) = if *why != LostWhy::Gone {
                (
                    tr!("Couldn't reach {}. Still playing here.", name),
                    SpeakerNotice::Why,
                )
            } else if s.settings.keep_playing_on_output_device_change
                && s.player.as_ref().is_some_and(|p| p.playing)
            {
                (
                    tr!("{} stopped answering. Playing on this PC.", name),
                    SpeakerNotice::Pause,
                )
            } else {
                (
                    tr!("{} stopped answering. Paused on this PC.", name),
                    SpeakerNotice::Resume,
                )
            };
            s.notice(message);
            s.toast_action = Some(ToastAction::Speaker(action));
        }
        _ => {}
    }
}

pub(crate) fn speaker_notice(s: &State, action: SpeakerNotice) -> El {
    let label = s.tr(match action {
        SpeakerNotice::Resume => "Resume",
        SpeakerNotice::Pause => "Pause",
        SpeakerNotice::Why => "Why?",
    });
    let expires = s.toast.as_ref().map(|(_, end)| *end);
    button(&s.theme, "speaker-notice", &label, true).on_press(move |s: &mut State| {
        if !s.consume_notice(ToastAction::Speaker(action), expires) {
            return;
        }
        if action == SpeakerNotice::Why {
            play_on(s);
        } else if s
            .player
            .as_ref()
            .is_some_and(|p| p.current.is_some() && p.playing == (action == SpeakerNotice::Pause))
        {
            s.send(Action::Toggle);
        }
    })
}

fn output_row(s: &State, key: &str, name: &str, checked: bool, detail: Option<String>) -> El {
    let t = &s.theme;
    let mut labels = col()
        .grow(1.)
        .min_w(0.)
        .child(body(t, name).help_when_truncated(name));
    if let Some(detail) = detail {
        labels = labels.child(muted(t, &detail).help_when_truncated(detail));
    }
    let item = hit(t, key, name)
        .w_full()
        .min_h(36.)
        .px(10.)
        .gap(6.)
        .a11y_selected(checked)
        .child(labels);
    if checked {
        item.fill(t.active)
            .child(Icon::Check.element(18., t.accent))
    } else {
        item
    }
}

fn local(s: &State) -> El {
    let selected = s.settings.output_device.as_deref();
    let using_pc = active_speaker(s).is_none();
    let device = |key: &str, id: Option<&str>, name: &str, detail| {
        let item = output_row(s, key, name, using_pc && selected == id, detail);
        let id = id.map(str::to_owned);
        item.on_press(move |s: &mut State| {
            pick_device(s, id.clone());
            close(s);
        })
    };
    let mut list = col()
        .w_full()
        .gap(6.)
        .child(section(&s.theme, &s.tr("This PC")))
        .child(device("play-local", None, &s.tr("System default"), None));
    let devices = preferences::devices(s);
    for (i, d) in devices.iter().enumerate() {
        list = list.child(device(
            &format!("play-device-{i}"),
            Some(&d.id),
            &d.name,
            None,
        ));
    }
    if let Some(id) = selected
        && !devices.iter().any(|d| d.id == id)
    {
        list = list.child(device(
            "play-device-missing",
            Some(id),
            id,
            Some(s.tr("Not connected")),
        ));
    }
    list
}

fn speaker_row(s: &State, id: &str, name: &str, output: &SpeakerOutput) -> El {
    let selected = active(output) == Some(id);
    let connecting = selected && matches!(output, SpeakerOutput::Connecting { .. });
    let detail = selected.then(|| {
        s.tr(if connecting {
            "Connecting…"
        } else {
            "A few seconds behind"
        })
    });
    let item = output_row(s, &format!("play-speaker-{id}"), name, selected, detail);
    let id = id.to_owned();
    item.on_press(move |s: &mut State| {
        if !connecting {
            pick_speaker(s, &id);
            close(s);
        }
    })
}

fn hint(output: &SpeakerOutput) -> Option<LostWhy> {
    match output {
        SpeakerOutput::Lost { why, .. } if *why != LostWhy::Gone => Some(*why),
        _ => None,
    }
}

fn help(s: &mut State) {
    let Some(page) = s
        .controls
        .speakers
        .as_ref()
        .and_then(|state| hint(&state.output))
        .and_then(LostWhy::help_page)
    else {
        return;
    };
    close(s);
    if !cfg!(feature = "probe") {
        let post = s.post();
        s.transport.runtime.spawn_blocking(move || {
            if featherplay_platform::open::url(page).is_err() {
                post.send(|s| s.notice(s.tr("Couldn't open the link.")));
            }
        });
    }
}

fn network(s: &State, mut list: El) -> El {
    let t = &s.theme;
    let output = s
        .controls
        .speakers
        .as_ref()
        .map_or(&SpeakerOutput::ThisPc, |state| &state.output);
    let found = network_speakers(s);
    list = list.child(section(t, &s.tr("On your network")));
    for speaker in found {
        list = list.child(speaker_row(s, &speaker.id, &speaker.name, output));
    }
    // A renderer can still be playing even when it misses a discovery scan.
    if let SpeakerOutput::Connecting { id, name } | SpeakerOutput::Playing { id, name, .. } = output
        && !found.iter().any(|speaker| speaker.id == *id)
    {
        list = list.child(speaker_row(s, id, name, output));
    }
    let reason = hint(output);
    if found.is_empty() && active(output).is_none() {
        if !s.controls.speaker_ui.answered {
            list = list.child(muted(t, &s.tr("Looking for speakers…")).key("play-looking"));
        } else if reason.is_none() {
            list = list
                .child(body(t, &s.tr("No speakers found")).key("play-empty"))
                .child(
                    muted(t, &s.tr("They need to be on the same network as this PC."))
                        .max_lines(0)
                        .wrap_anywhere(),
                );
        }
    }
    if let Some(why) = reason {
        list = list.child(
            muted(t, &s.tr(why.message()))
                .key("play-why")
                .max_lines(0)
                .wrap_anywhere(),
        );
        if why.help_page().is_some() {
            list = list.child(
                button(t, "play-help", &s.tr("Open firewall settings"), false).on_press(help),
            );
        }
    }
    list
}

pub(super) fn view(s: &State) -> El {
    let t = &s.theme;
    let mut list = local(s);
    if s.settings.find_speakers {
        list = network(s, list);
    }
    list.child(
        button(t, "play-settings", &s.tr("Settings"), false).on_press(|s: &mut State| {
            close(s);
            s.navigate(Page::Settings);
        }),
    )
    .child(
        button(t, "play-room", &s.tr("Listen together"), false).on_press(|s: &mut State| {
            close(s);
            s.navigate(Page::Room);
        }),
    )
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use featherplay_controller::controller::{AccountAction, SpeakersState, UiEvent};
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

    fn window() -> Runtime<State> {
        let mut s = crate::probe::start("still-home", true).unwrap();
        s.settings.find_speakers = true;
        let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt
    }

    fn report(rt: &mut Runtime<State>, output: SpeakerOutput, searching: bool) {
        rt.update(|s, _| {
            s.event(UiEvent::Speakers(SpeakersState {
                output,
                searching,
                speakers: Vec::new(),
            }))
        });
        rt.frame(0.);
    }

    fn lost(why: LostWhy) -> SpeakerOutput {
        SpeakerOutput::Lost {
            name: "Kitchen".into(),
            why,
        }
    }

    #[test]
    fn lost_speaker_controls_never_reverse_a_later_playback_change() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = window();
        let mut actions = rt.state.transport.capture_actions();
        for keep in [false, true] {
            for playing in [false, true] {
                report(&mut rt, SpeakerOutput::ThisPc, false);
                rt.state.settings.keep_playing_on_output_device_change = keep;
                rt.state.player.as_mut().unwrap().playing = true;
                report(&mut rt, lost(LostWhy::Gone), false);
                let expected = if keep {
                    SpeakerNotice::Pause
                } else {
                    SpeakerNotice::Resume
                };
                assert!(rt.state.toast_action == Some(ToastAction::Speaker(expected)));
                rt.state.player.as_mut().unwrap().playing = playing;
                rt.click("speaker-notice");
                assert_eq!(
                    matches!(actions.try_recv(), Ok(Action::Toggle)),
                    keep == playing
                );
                assert!(rt.state.toast.is_none());
            }
        }
    }

    #[test]
    fn failed_handoff_explains_why_during_search_and_only_links_to_available_help() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = window();
        for why in [LostWhy::Refused, LostWhy::Unfetched] {
            report(&mut rt, lost(why), false);
            assert!(rt.state.toast_action == Some(ToastAction::Speaker(SpeakerNotice::Why)));
            rt.click("speaker-notice");
            report(&mut rt, lost(why), true);
            assert!(rt.state.toast_action.is_none());
            assert!(rt.find("play-why").is_some());
            assert_eq!(rt.find("play-help").is_some(), why.help_page().is_some());
            rt.click("bar-popup-close");
        }
    }

    #[test]
    fn repeat_search_keeps_the_last_answer_and_a_missing_active_output() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = window();
        rt.click("play-on");
        assert!(
            rt.find("bar-popup").is_some(),
            "focus {:?}",
            rt.presented_focus_key()
        );
        for (searching, looking) in [(true, true), (false, false), (true, false)] {
            report(&mut rt, SpeakerOutput::ThisPc, searching);
            assert_eq!(
                rt.find("play-looking").is_some(),
                looking,
                "searching {searching}, answered {}, popup {:?}, speakers {:?}",
                rt.state.controls.speaker_ui.answered,
                rt.presented("bar-popup"),
                rt.state.controls.speakers,
            );
            assert_eq!(rt.find("play-empty").is_some(), !looking);
        }
        rt.click("bar-popup-close");
        rt.click("play-on");
        report(&mut rt, SpeakerOutput::ThisPc, true);
        assert!(rt.find("play-looking").is_some());
        let playing = SpeakerOutput::Playing {
            id: "tv".into(),
            name: "Kitchen".into(),
            volume: None,
        };
        report(&mut rt, playing.clone(), false);
        assert!(rt.find("play-speaker-tv").is_some());
        assert!(rt.find("play-empty").is_none());
        assert!(rt.state.toast.as_ref().unwrap().0.contains("Kitchen"));
        let mut actions = rt.state.transport.capture_actions();
        rt.state.settings.output_device = Some("previous".into());
        rt.click("play-local");
        assert!(matches!(
            actions.try_recv(),
            Ok(Action::Speakers(SpeakerAction::Disconnect))
        ));
        assert!(matches!(
            actions.try_recv(),
            Ok(Action::Account(AccountAction::Set(Change::OutputDevice(
                None
            ))))
        ));
        assert!(matches!(
            actions.try_recv(),
            Ok(Action::Speakers(SpeakerAction::StopDiscovery))
        ));
        report(&mut rt, SpeakerOutput::ThisPc, false);
        assert_eq!(rt.state.toast.as_ref().unwrap().0, "Playing on this PC");
        rt.state.dismiss_notice();
        report(&mut rt, playing, false);
        assert!(rt.state.toast.is_none(), "delay already announced");
    }
}
