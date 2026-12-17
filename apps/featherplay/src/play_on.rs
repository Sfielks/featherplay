//! Play on (`PlayOn` in ui/play_on.slint): the bar's button and its popup, which plays on
//! This PC's output devices or on a speaker on the network, and opens Listen together. The
//! speakers are the controller's (`controller/speakers.rs`): the popup asks it to search
//! while open, to play on a speaker or to come back (`Action::Speakers`), and it answers
//! with `UiEvent::Speakers`, from which this module fills the popup and the bar and says
//! in a toast what changed: playing on a speaker (with its delay, the first time), the
//! speaker gone (with Resume), one that couldn't be reached (with Why?, which opens the popup
//! on the reason), and back on This PC when asked. Settings › Sound › Output device's menu
//! lists the speakers found too, after this PC's devices (`outputs_changed`).

use std::cell::RefCell;
use std::rc::Rc;

use featherplay_core::tr;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::app::Ctx;
use crate::controller::{Action, LostWhy, SpeakerAction, SpeakerOutput, SpeakersState};
use crate::pages::settings;
use crate::toast;
use crate::ui::{PlayOn, PlayOnSpeaker, SettingsData};

#[derive(Default)]
struct Shown {
    state: Option<SpeakersState>,
    /// The delay was said once this run.
    told_delay: bool,
    /// The user picked a device of this PC while on a speaker: "Playing on this PC" follows.
    asked_back: bool,
    /// Playback wants to play (`PlayerState::playing`): the PC is kept awake only then.
    playing: bool,
    /// The system was asked to keep the PC awake.
    awake: bool,
    /// A search answered since the popup opened: its re-searches (every 10 s) keep showing
    /// the last result, not "Looking for speakers…" again, so its height holds.
    answered: bool,
}

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
}

pub fn init(ctx: &Rc<Ctx>) {
    let Some(ui) = ctx.window() else { return };
    let play_on = ui.global::<PlayOn>();
    let c = ctx.clone();
    play_on.on_toggled(move |open| {
        if !open {
            c.send(Action::Speakers(SpeakerAction::StopDiscovery));
            return;
        }
        SHOWN.with(|s| s.borrow_mut().answered = false);
        settings::load_devices(&c);
        if settings::find_speakers() {
            c.send(Action::Speakers(SpeakerAction::StartDiscovery));
        }
    });
    let c = ctx.clone();
    play_on.on_pick_device(move |i| pick_device(&c, i));
    let c = ctx.clone();
    play_on.on_pick_speaker(move |i| pick_speaker(&c, i));
    play_on.on_help(|| {
        let page = SHOWN.with(|s| match s.borrow().state.as_ref().map(|s| &s.output) {
            Some(SpeakerOutput::Lost { why, .. }) => why.help_page(),
            _ => None,
        });
        if let Some(page) = page
            && let Err(e) = featherplay_platform::open::url(page)
        {
            log!("play on: opening {page}: {e}");
        }
    });
    let c = ctx.clone();
    play_on.on_start_room(move || start_room(&c));
    let c = ctx.clone();
    play_on.on_join_room(move || join_room(&c));
}

/// This PC's device `i` picked, in the popup or Output device's menu: back from a speaker
/// first.
fn pick_device(ctx: &Ctx, i: i32) {
    if casting() {
        SHOWN.with(|s| s.borrow_mut().asked_back = true);
        ctx.send(Action::Speakers(SpeakerAction::Disconnect));
    }
    settings::pick_output_device(ctx, i);
}

/// Speaker `i` (of the speakers found) picked: played on, unless it already is.
fn pick_speaker(ctx: &Ctx, i: i32) {
    let pick = SHOWN.with(|s| {
        let s = s.borrow();
        let state = s.state.as_ref()?;
        let speaker = state.speakers.get(usize::try_from(i).ok()?)?;
        (in_use(&state.output) != Some(speaker.id.as_str())).then(|| speaker.id.clone())
    });
    if let Some(id) = pick {
        ctx.send(Action::Speakers(SpeakerAction::Connect(id)));
    }
}

/// Settings › Sound › Output device's choice `i`: one of this PC's devices, then the speakers
/// (`outputs_changed`).
pub fn pick_output(ctx: &Ctx, i: i32) {
    let Some(ui) = ctx.window() else { return };
    let devices = i32::try_from(ui.global::<SettingsData>().get_devices().row_count()).unwrap_or(0);
    if i < devices {
        pick_device(ctx, i);
    } else {
        pick_speaker(ctx, i - devices);
    }
}

/// Output device's menu: this PC's devices and, with Find speakers on the network on, the
/// speakers Play on found this run, each "Network speaker"; the one in use picked.
pub fn outputs_changed(ctx: &Ctx) {
    let Some(ui) = ctx.window() else { return };
    let data = ui.global::<SettingsData>();
    let mut labels: Vec<SharedString> = data.get_devices().iter().collect();
    let mut details: Vec<SharedString> = data.get_device_details().iter().collect();
    let mut index = data.get_device_index();
    if settings::find_speakers() {
        SHOWN.with(|s| {
            let s = s.borrow();
            let Some(state) = s.state.as_ref() else {
                return;
            };
            let using = in_use(&state.output);
            for speaker in &state.speakers {
                if using == Some(speaker.id.as_str()) {
                    index = labels.len() as i32;
                }
                labels.push(speaker.name.as_str().into());
                details.push(tr!("Network speaker").into());
            }
        });
    }
    data.set_outputs(ModelRc::new(VecModel::from(labels)));
    data.set_output_details(ModelRc::new(VecModel::from(details)));
    data.set_output_index(index);
}

/// Start a room: it starts at once, the share sheet over it (`together.rs`).
fn start_room(ctx: &Ctx) {
    crate::together::start(ctx);
}

/// Join a room: its box, for a link or a code (`together.rs`).
fn join_room(ctx: &Ctx) {
    crate::together::open_join(ctx);
}

/// The speaker played on or being handed to (`Speaker::id`): speakers are told apart by
/// their device id, as two can share a name.
fn in_use(output: &SpeakerOutput) -> Option<&str> {
    match output {
        SpeakerOutput::Connecting { id, .. } | SpeakerOutput::Playing { id, .. } => {
            Some(id.as_str())
        }
        _ => None,
    }
}

/// Playing on a speaker, or being handed to one.
fn casting() -> bool {
    SHOWN.with(|s| {
        matches!(
            s.borrow().state.as_ref().map(|s| &s.output),
            Some(SpeakerOutput::Connecting { .. } | SpeakerOutput::Playing { .. })
        )
    })
}

/// The controller's news: the popup's rows, the bar's chip and a toast for what changed.
pub fn apply(ctx: &Ctx, state: SpeakersState) {
    let (before, told_delay, asked_back, answered) = SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        s.answered |= !state.searching;
        let before = s.state.replace(state).map(|s| s.output);
        (before, s.told_delay, s.asked_back, s.answered)
    });
    show(ctx, answered);
    keep_awake();
    let changed = SHOWN.with(|s| {
        let s = s.borrow();
        let output = &s.state.as_ref().expect("stored above").output;
        if before.as_ref() == Some(output) {
            None
        } else {
            Some(output.clone())
        }
    });
    let Some(output) = changed else { return };
    match &output {
        SpeakerOutput::Playing { name, .. }
            if !told_delay && !matches!(before, Some(SpeakerOutput::Playing { .. })) =>
        {
            SHOWN.with(|s| s.borrow_mut().told_delay = true);
            toast::show(ctx, &tr!("Playing on {}. It's a few seconds behind.", name));
        }
        SpeakerOutput::Lost {
            name,
            why: LostWhy::Gone,
        } => {
            let still_playing =
                settings::keep_playing_on_device_change() && SHOWN.with(|s| s.borrow().playing);
            if still_playing {
                toast::show_with(
                    ctx,
                    &tr!("{} stopped answering. Playing on this PC.", name),
                    tr!("Pause"),
                    |c| {
                        if SHOWN.with(|s| s.borrow().playing) {
                            c.send(Action::Toggle);
                        }
                    },
                );
            } else {
                toast::show_with(
                    ctx,
                    &tr!("{} stopped answering. Paused on this PC.", name),
                    tr!("Resume"),
                    |c| c.send(Action::Toggle),
                );
            }
        }
        SpeakerOutput::Lost { name, .. } => toast::show_with(
            ctx,
            &tr!("Couldn't reach {}. Still playing here.", name),
            tr!("Why?"),
            |c| {
                if let Some(ui) = c.window() {
                    ui.global::<PlayOn>().set_open(true);
                }
            },
        ),
        SpeakerOutput::ThisPc if asked_back => {
            toast::show(ctx, tr!("Playing on this PC"));
        }
        _ => {}
    }
    if matches!(output, SpeakerOutput::ThisPc | SpeakerOutput::Lost { .. }) {
        SHOWN.with(|s| s.borrow_mut().asked_back = false);
    }
}

/// Playback started, paused or ended: the PC is kept awake only while music plays on a
/// speaker.
pub fn player_changed(playing: bool) {
    let changed =
        SHOWN.with(|s| std::mem::replace(&mut s.borrow_mut().playing, playing) != playing);
    if changed {
        keep_awake();
    }
}

/// Settings › Sound's Play on switches changed (the popup's network group follows
/// `SettingsData.find-speakers` by itself): the PC is kept awake or not, and Output device's
/// menu lists the speakers or not.
pub fn setting_changed(ctx: &Ctx) {
    keep_awake();
    outputs_changed(ctx);
}

/// Whether featherplay is currently asking the system to keep the PC awake.
#[doc(hidden)]
pub fn keeping_awake() -> bool {
    SHOWN.with(|s| s.borrow().awake)
}

/// Asks the system to keep the PC awake while music plays on a speaker with the setting on,
/// and lets it sleep again otherwise; only when that changes.
fn keep_awake() {
    let on = SHOWN.with(|s| {
        let s = s.borrow();
        should_keep_awake(
            s.state.as_ref().map(|s| &s.output),
            s.playing,
            settings::keep_awake_on_speaker(),
        )
    });
    if SHOWN.with(|s| std::mem::replace(&mut s.borrow_mut().awake, on)) != on {
        featherplay_platform::system::keep_awake(on);
    }
}

fn should_keep_awake(output: Option<&SpeakerOutput>, playing: bool, setting: bool) -> bool {
    setting
        && playing
        && matches!(
            output,
            Some(SpeakerOutput::Connecting { .. } | SpeakerOutput::Playing { .. })
        )
}

/// Fills `PlayOn` from the stored `SpeakersState`.
fn show(ctx: &Ctx, answered: bool) {
    let Some(ui) = ctx.window() else { return };
    let play_on = ui.global::<PlayOn>();
    SHOWN.with(|s| {
        let s = s.borrow();
        let Some(state) = s.state.as_ref() else {
            return;
        };
        let (code, name) = match &state.output {
            SpeakerOutput::ThisPc | SpeakerOutput::Lost { .. } => (0, ""),
            SpeakerOutput::Connecting { name, .. } => (1, name.as_str()),
            SpeakerOutput::Playing { name, .. } => (2, name.as_str()),
        };
        let using = in_use(&state.output);
        let mut rows: Vec<PlayOnSpeaker> = state
            .speakers
            .iter()
            .map(|s| PlayOnSpeaker {
                name: s.name.as_str().into(),
                tv: reads_as_tv(&s.name),
                state: if using == Some(s.id.as_str()) {
                    code
                } else {
                    0
                },
            })
            .collect();
        // The speaker in use stays listed when a search no longer finds it.
        if code != 0 && !state.speakers.iter().any(|s| using == Some(s.id.as_str())) {
            rows.push(PlayOnSpeaker {
                name: name.into(),
                tv: reads_as_tv(name),
                state: code,
            });
        }
        let (hint, action) = match &state.output {
            SpeakerOutput::Lost { why, .. } if *why != LostWhy::Gone => (
                hint(*why),
                if why.help_page().is_some() {
                    tr!("Open firewall settings")
                } else {
                    ""
                },
            ),
            _ => ("", ""),
        };
        play_on.set_state(code);
        play_on.set_name(name.into());
        // Only the first search since the popup opened reads as one.
        play_on.set_searching(state.searching && !answered);
        play_on.set_speakers(ModelRc::new(VecModel::from(rows)));
        play_on.set_hint(hint.into());
        play_on.set_hint_action(action.into());
    });
    outputs_changed(ctx);
}

/// Why a speaker went back to This PC, under the network's list.
fn hint(why: LostWhy) -> &'static str {
    match why {
        LostWhy::Gone => "",
        LostWhy::Refused => tr!("The speaker wouldn't play featherplay."),
        #[cfg(windows)]
        LostWhy::Unfetched => {
            tr!("The speaker couldn't reach featherplay. Windows Firewall may be blocking it.")
        }
        #[cfg(not(windows))]
        LostWhy::Unfetched => {
            tr!("The speaker couldn't reach featherplay. A firewall on this PC may be blocking it.")
        }
    }
}

/// A speaker named like a television ("Bedroom TV") gets the screen glyph.
fn reads_as_tv(name: &str) -> bool {
    name.split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case("tv") || w.eq_ignore_ascii_case("television"))
}

/// Settings › Sound › Output device's choices were shown: which ones read as headphones,
/// for their glyph in the popup.
pub fn devices_shown(ctx: &Ctx, labels: &[SharedString]) {
    let Some(ui) = ctx.window() else { return };
    let phones: Vec<bool> = labels
        .iter()
        .map(|l| {
            let l = l.to_lowercase();
            ["headphone", "headset", "earbud", "airpods"]
                .iter()
                .any(|w| l.contains(w))
        })
        .collect();
    ui.global::<PlayOn>()
        .set_headphones(ModelRc::new(VecModel::from(phones)));
}

/// `--snapshot`: the popup and the bar in `state`, the popup open or not, and the toast its
/// change from This PC brings.
pub fn show_for_snapshot(ctx: &Rc<Ctx>, state: SpeakersState, open: bool) {
    settings::load_devices(ctx);
    apply(ctx, state);
    if let Some(ui) = ctx.window() {
        ui.global::<PlayOn>().set_open(open);
    }
}

#[cfg(test)]
mod tests {
    use super::{SpeakerOutput, reads_as_tv, should_keep_awake};

    #[test]
    fn only_a_name_with_tv_as_a_word_reads_as_a_tv() {
        assert!(reads_as_tv("Bedroom TV"));
        assert!(reads_as_tv("[TV] Samsung 7 Series"));
        assert!(!reads_as_tv("Living room"));
        assert!(!reads_as_tv("Tvål speaker"));
    }

    #[test]
    fn keep_awake_holds_only_while_playing_on_a_speaker() {
        let playing = SpeakerOutput::Playing {
            id: "uuid:1".into(),
            name: "Kitchen".into(),
            volume: None,
        };
        let connecting = SpeakerOutput::Connecting {
            id: "uuid:1".into(),
            name: "Kitchen".into(),
        };
        assert!(should_keep_awake(Some(&playing), true, true));
        assert!(should_keep_awake(Some(&connecting), true, true));
        assert!(
            !should_keep_awake(Some(&playing), false, true),
            "paused or idle"
        );
        assert!(
            !should_keep_awake(Some(&connecting), false, true),
            "connecting while idle"
        );
        assert!(
            !should_keep_awake(Some(&playing), true, false),
            "setting off"
        );
        assert!(
            !should_keep_awake(Some(&SpeakerOutput::ThisPc), true, true),
            "on this PC"
        );
        assert!(!should_keep_awake(None, true, true));
    }
}
