//! Play on in the player bar, on the offscreen platform (no window is shown): the button
//! opens the popup, which asks for a search while open and plays on the speaker picked;
//! playing on one, the button becomes the chip with its name and a toast says the delay; a
//! speaker gone says so with Resume; Start a room raises Listen together's action.

use featherplay::app;
use featherplay::controller::{
    Action, LostWhy, Speaker, SpeakerAction, SpeakerOutput, SpeakersState, TogetherAction, UiEvent,
};
use featherplay::snapshot::Scene;
use featherplay::ui::{PlayOn, Toast};
use slint::{ComponentHandle, LogicalPosition, Model};

use crate::support::{self, label};

/// The centre of the visible element named `name`, the lowest one if several are.
fn centre(scene: &Scene, name: &str) -> Option<LogicalPosition> {
    label::rects(scene, name)
        .iter()
        .map(|r| LogicalPosition::new(r.origin.x + r.width() / 2.0, r.origin.y + r.height() / 2.0))
        .reduce(|low, c| if c.y > low.y { c } else { low })
}

fn click(scene: &Scene, name: &str) {
    let at = centre(scene, name).unwrap_or_else(|| panic!("no {name:?} to press"));
    support::click(scene, at);
    scene.settle();
}

fn playing() -> Scene {
    let scene = Scene::new(1280, 800, true, false).expect("scene");
    scene.play(false).expect("player");
    scene.settle();
    scene
}

fn speakers(output: SpeakerOutput) -> UiEvent {
    UiEvent::Speakers(SpeakersState {
        searching: false,
        speakers: vec![
            Speaker {
                id: "uuid:living".into(),
                name: "Living room".into(),
            },
            Speaker {
                id: "uuid:bedroom".into(),
                name: "Bedroom TV".into(),
            },
        ],
        output,
    })
}

#[test]
fn the_popup_searches_while_open_and_plays_on_the_speaker_picked() {
    let scene = playing();
    scene.take_actions();
    click(&scene, "Play on");
    assert!(
        scene.ui.global::<PlayOn>().get_open(),
        "the popup didn't open"
    );
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Speakers(SpeakerAction::StartDiscovery))),
        "{sent:?}"
    );

    app::on_event(speakers(SpeakerOutput::ThisPc));
    scene.settle();
    click(&scene, "Living room");
    let sent = scene.take_actions();
    assert!(
        sent.iter().any(
            |a| matches!(a, Action::Speakers(SpeakerAction::Connect(id)) if id == "uuid:living")
        ),
        "{sent:?}"
    );
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Speakers(SpeakerAction::StopDiscovery))),
        "closing it didn't stop the search: {sent:?}"
    );
    assert!(
        !scene.ui.global::<PlayOn>().get_open(),
        "the pick left it open"
    );
}

#[test]
fn on_a_speaker_the_button_is_its_chip_and_the_delay_is_said_once() {
    let scene = playing();
    app::on_event(speakers(SpeakerOutput::Connecting {
        name: "Living room".into(),
    }));
    scene.settle();
    let playing = || {
        speakers(SpeakerOutput::Playing {
            name: "Living room".into(),
            volume: Some(30),
        })
    };
    app::on_event(playing());
    scene.settle();
    let toast = scene.ui.global::<Toast>();
    assert_eq!(
        toast.get_text().as_str(),
        "Playing on Living room. It's a few seconds behind."
    );
    let play_on = scene.ui.global::<PlayOn>();
    assert!(play_on.get_playing());
    assert_eq!(play_on.get_name().as_str(), "Living room");
    // The chip is wider than the idle button: it holds the name.
    let chip = label::rects(&scene, "Play on");
    assert!(
        chip.iter().any(|r| r.width() > 60.0),
        "no chip with the name: {chip:?}"
    );

    // Back on This PC and on the speaker again: no second delay toast.
    app::on_event(speakers(SpeakerOutput::ThisPc));
    toast.set_text("".into());
    app::on_event(playing());
    scene.settle();
    assert_eq!(toast.get_text().as_str(), "");
}

#[test]
fn a_speaker_gone_offers_resume_and_start_a_room_starts_one() {
    let scene = playing();
    app::on_event(speakers(SpeakerOutput::Playing {
        name: "Living room".into(),
        volume: None,
    }));
    app::on_event(speakers(SpeakerOutput::Lost {
        name: "Living room".into(),
        why: LostWhy::Gone,
    }));
    scene.settle();
    assert_eq!(
        scene.ui.global::<Toast>().get_text().as_str(),
        "Living room stopped answering. Paused on this PC."
    );
    scene.take_actions();
    click(&scene, "Resume");
    let sent = scene.take_actions();
    assert!(sent.iter().any(|a| matches!(a, Action::Toggle)), "{sent:?}");

    click(&scene, "Play on");
    click(&scene, "Start a room");
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Together(TogetherAction::Start))),
        "{sent:?}"
    );
}

#[test]
fn why_a_speaker_failed_stays_in_the_popup_while_it_searches() {
    let scene = playing();
    app::on_event(speakers(SpeakerOutput::Playing {
        name: "Living room".into(),
        volume: None,
    }));
    app::on_event(speakers(SpeakerOutput::Lost {
        name: "Living room".into(),
        why: LostWhy::Refused,
    }));
    scene.settle();
    click(&scene, "Why?");
    assert!(
        scene.ui.global::<PlayOn>().get_open(),
        "Why? opened no popup"
    );
    // Opening the popup starts a search: the reason stays through it.
    app::on_event(UiEvent::Speakers(SpeakersState {
        searching: true,
        speakers: Vec::new(),
        output: SpeakerOutput::Lost {
            name: "Living room".into(),
            why: LostWhy::Refused,
        },
    }));
    scene.settle();
    assert!(
        centre(&scene, "The speaker wouldn't play featherplay.").is_some(),
        "the reason hides while searching"
    );
}

#[test]
fn with_find_speakers_off_the_popup_neither_searches_nor_lists_the_network() {
    let scene = playing();
    // As the switch in Settings › Sound does.
    scene
        .ui
        .global::<featherplay::ui::SettingsData>()
        .invoke_toggled(featherplay::ui::SettingKey::FindSpeakers, false);
    scene.settle();
    scene.take_actions();
    click(&scene, "Play on");
    let sent = scene.take_actions();
    assert!(
        !sent
            .iter()
            .any(|a| matches!(a, Action::Speakers(SpeakerAction::StartDiscovery))),
        "{sent:?}"
    );
    assert!(
        centre(&scene, "Looking for speakers…").is_none(),
        "the network group shows"
    );
}

#[test]
fn output_device_lists_the_speakers_found_and_plays_on_the_one_picked() {
    let scene = playing();
    app::on_event(speakers(SpeakerOutput::ThisPc));
    scene.settle();
    let data = scene.ui.global::<featherplay::ui::SettingsData>();
    let devices = data.get_devices().row_count();
    let outputs: Vec<String> = data.get_outputs().iter().map(|s| s.to_string()).collect();
    assert_eq!(&outputs[devices..], ["Living room", "Bedroom TV"]);
    scene.take_actions();
    // As Output device's menu does with its pick.
    data.invoke_pick_device(devices as i32 + 1);
    let sent = scene.take_actions();
    assert!(
        sent.iter().any(
            |a| matches!(a, Action::Speakers(SpeakerAction::Connect(id)) if id == "uuid:bedroom")
        ),
        "{sent:?}"
    );
}
