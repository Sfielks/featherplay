//! Play on in the player bar, on the offscreen platform (no window is shown): the button
//! opens the popup, which asks for a search while open and plays on the speaker picked;
//! playing on one, the button becomes the chip with its name and a toast says the delay; a
//! speaker gone says so with Resume; Start a room raises Listen together's action. Its
//! re-searches keep the last result, a long list scrolls inside a popup kept in a short
//! window, and two speakers of one name are told apart by their device id.

use featherplay::app;
use featherplay::controller::{
    Action, LostWhy, Speaker, SpeakerAction, SpeakerOutput, SpeakersState, TogetherAction, UiEvent,
};
use featherplay::snapshot::Scene;
use featherplay::ui::{PlayOn, Toast};
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc, SharedString, VecModel};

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
        id: "uuid:living".into(),
        name: "Living room".into(),
    }));
    scene.settle();
    let playing = || {
        speakers(SpeakerOutput::Playing {
            id: "uuid:living".into(),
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
        id: "uuid:living".into(),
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
        id: "uuid:living".into(),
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

#[test]
fn re_searches_keep_the_last_result() {
    let scene = playing();
    click(&scene, "Play on");
    let none = |searching| {
        UiEvent::Speakers(SpeakersState {
            searching,
            speakers: Vec::new(),
            output: SpeakerOutput::ThisPc,
        })
    };
    app::on_event(none(true));
    scene.settle();
    assert!(centre(&scene, "Looking for speakers…").is_some());
    // Where the words start, not the row they name.
    let left = |name: &str| {
        label::shown_where(&scene, |item, l| {
            l == name && item.accessible_role() == i_slint_core::items::AccessibleRole::Text
        })
        .first()
        .map(|item| label::rect(item).origin.x)
    };
    let words = left("Looking for speakers…");
    app::on_event(none(false));
    scene.settle();
    // Nothing found says so where the search row's words were, why under it, in the rows'
    // columns.
    assert_eq!(left("No speakers found"), words);
    assert_eq!(
        left("They need to be on the same network as this PC."),
        words
    );
    // The next search (every 10 s while open) leaves "No speakers found" in place.
    app::on_event(none(true));
    scene.settle();
    assert!(!scene.ui.global::<PlayOn>().get_searching());
    assert!(
        centre(&scene, "Looking for speakers…").is_none(),
        "a re-search swapped the result for the search row"
    );
    // Opened again, the first search reads as one.
    click(&scene, "Play on");
    assert!(!scene.ui.global::<PlayOn>().get_open());
    click(&scene, "Play on");
    app::on_event(none(true));
    scene.settle();
    assert!(scene.ui.global::<PlayOn>().get_searching());
}

#[test]
fn a_long_list_scrolls_inside_a_popup_kept_in_a_short_window() {
    let scene = Scene::new(1280, 440, true, false).expect("scene");
    scene.play(false).expect("player");
    scene.settle();
    click(&scene, "Play on");
    // Many output devices, as Windows often lists, and two speakers.
    let names: Vec<SharedString> = (1..=12).map(|i| format!("Output {i}").into()).collect();
    let data = scene.ui.global::<featherplay::ui::SettingsData>();
    data.set_devices(ModelRc::new(VecModel::from(names)));
    app::on_event(speakers(SpeakerOutput::ThisPc));
    scene.settle();
    let panel = |scene: &Scene| {
        let lists = label::shown_where(scene, |item, l| {
            l == "Play on" && item.accessible_role() == i_slint_core::items::AccessibleRole::List
        });
        label::rect(lists.first().expect("no popup"))
    };
    let r = panel(&scene);
    let bar_top =
        support::bar_y(&scene) - scene.ui.global::<featherplay::ui::Theme>().get_bar_h() / 2.0;
    assert!(r.origin.y >= 8.0, "the popup runs off the top: {r:?}");
    assert!(r.max_y() <= bar_top, "the popup covers the bar: {r:?}");
    // The list's last row, under the panel's foot until scrolled to.
    let last = |scene: &Scene| {
        let rows = label::any_where(scene, |_, l| l == "Join a room");
        label::rect(rows.last().expect("no Join a room")).origin.y
    };
    let below = last(&scene);
    assert!(below > r.max_y(), "the list isn't longer than the popup");
    let middle = LogicalPosition::new(r.center().x, r.center().y);
    support::point(&scene, middle);
    featherplay::offscreen::wheel(scene.ui.window(), middle, -3.0);
    scene.settle();
    assert!(
        scene.ui.global::<PlayOn>().get_open(),
        "the wheel over the popup closed it"
    );
    assert!(last(&scene) < below, "the list didn't scroll");
}

#[test]
fn two_speakers_of_one_name_are_told_apart() {
    let scene = playing();
    let kitchen = |id: &str| Speaker {
        id: id.into(),
        name: "Kitchen".into(),
    };
    app::on_event(UiEvent::Speakers(SpeakersState {
        searching: false,
        speakers: vec![kitchen("uuid:one"), kitchen("uuid:two")],
        output: SpeakerOutput::Playing {
            id: "uuid:two".into(),
            name: "Kitchen".into(),
            volume: None,
        },
    }));
    scene.settle();
    let play_on = scene.ui.global::<PlayOn>();
    let states: Vec<i32> = play_on.get_speakers().iter().map(|s| s.state).collect();
    assert_eq!(states, [0, 2], "only the one played on is lit");
    scene.take_actions();
    play_on.invoke_pick_speaker(1);
    assert!(
        scene.take_actions().is_empty(),
        "the one in use was asked again"
    );
    play_on.invoke_pick_speaker(0);
    let sent = scene.take_actions();
    assert!(
        sent.iter()
            .any(|a| matches!(a, Action::Speakers(SpeakerAction::Connect(id)) if id == "uuid:one")),
        "{sent:?}"
    );
}

#[test]
fn keep_awake_runs_only_while_music_plays_on_a_speaker() {
    let scene = playing();
    app::on_event(speakers(SpeakerOutput::Playing {
        id: "uuid:living".into(),
        name: "Living room".into(),
        volume: None,
    }));
    scene.settle();
    assert!(
        featherplay::play_on::keeping_awake(),
        "playing on a speaker holds the PC awake"
    );

    // Pausing releases the wake lock while still connected to the speaker.
    scene.sound(false).expect("paused");
    scene.settle();
    assert!(
        !featherplay::play_on::keeping_awake(),
        "paused on a speaker lets the PC sleep"
    );

    // Resuming on the speaker takes it again.
    scene.sound(true).expect("playing");
    scene.settle();
    assert!(featherplay::play_on::keeping_awake());

    // Queue end (idle) releases it.
    scene.play(true).expect("idle");
    scene.settle();
    assert!(
        !featherplay::play_on::keeping_awake(),
        "idle at queue end lets the PC sleep"
    );

    // Leave clean for the thread.
    app::on_event(speakers(SpeakerOutput::ThisPc));
    scene.settle();
    assert!(!featherplay::play_on::keeping_awake());
}

#[test]
fn a_speaker_gone_with_keep_playing_on_says_playing_and_offers_pause() {
    let scene = playing();
    scene
        .ui
        .global::<featherplay::ui::SettingsData>()
        .invoke_toggled(featherplay::ui::SettingKey::KeepPlayingOnDeviceChange, true);
    scene.settle();
    app::on_event(speakers(SpeakerOutput::Playing {
        id: "uuid:living".into(),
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
        "Living room stopped answering. Playing on this PC."
    );
    scene.take_actions();
    click(&scene, "Pause");
    let sent = scene.take_actions();
    assert!(
        sent.iter().any(|a| matches!(a, Action::Toggle)),
        "Pause should toggle playback off while playing: {sent:?}"
    );

    // If playback already paused before Pause is pressed, it does not accidentally resume.
    app::on_event(speakers(SpeakerOutput::Playing {
        id: "uuid:living".into(),
        name: "Living room".into(),
        volume: None,
    }));
    app::on_event(speakers(SpeakerOutput::Lost {
        name: "Living room".into(),
        why: LostWhy::Gone,
    }));
    scene.sound(false).expect("paused");
    scene.settle();
    scene.take_actions();
    click(&scene, "Pause");
    // Only a Toggle would unpause. Other actions can land in this window on a slow machine
    // (Windows ARM64 in CI sent one), and aren't this check's business.
    let sent = scene.take_actions();
    assert!(
        !sent.iter().any(|a| matches!(a, Action::Toggle)),
        "Pause while already paused must not unpause: {sent:?}"
    );
}
