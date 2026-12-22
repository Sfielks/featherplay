//! A remote renderer depends on this PC even when the window is hidden.
//! The Windows power request belongs to the calling thread. Both polling
//! and shutdown run on the main window thread.
use crate::State;

#[derive(Default)]
pub(crate) struct KeepAwake {
    requested: bool,
}

impl KeepAwake {
    fn set(&mut self, on: bool) {
        if self.requested != on {
            self.requested = on;
            #[cfg(not(any(test, feature = "probe")))]
            featherplay_platform::system::keep_awake(on);
        }
    }

    pub(crate) fn release(&mut self) {
        self.set(false);
    }
}

pub(crate) fn sync(s: &mut State) {
    let remote = crate::controls::active_speaker(s).is_some();
    // The local output can be silent while the speaker is buffering.
    let playing = s.player.as_ref().is_some_and(|p| p.playing);
    s.keep_awake
        .set(!s.quit && s.settings.keep_awake_on_speaker && playing && remote);
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn hidden_speaker_playback_releases_and_reacquires_the_power_request() {
    use featherplay_controller::controller::{LostWhy, SpeakerOutput, SpeakersState, UiEvent};

    let mut s = crate::probe::start("still-home", true).unwrap();
    let mut player = s.player.clone().unwrap();
    let output = |output| {
        UiEvent::Speakers(SpeakersState {
            output,
            speakers: Vec::new(),
            searching: false,
        })
    };
    let connecting = SpeakerOutput::Connecting {
        id: "uuid:one".into(),
        name: "Kitchen".into(),
    };
    let playing = SpeakerOutput::Playing {
        id: "uuid:one".into(),
        name: "Kitchen".into(),
        volume: None,
    };
    let poll = |s: &mut State| {
        s.poll(&mut rune::Tx::default());
        s.keep_awake.requested
    };
    s.settings.keep_awake_on_speaker = true;
    assert!(!poll(&mut s));
    s.event(output(connecting.clone()));
    assert!(poll(&mut s));
    s.desktop.hidden = true;
    s.event(output(playing.clone()));
    assert!(poll(&mut s));
    assert!(s.hidden);
    player.playing = false;
    s.event(UiEvent::Player(player.clone()));
    assert!(!poll(&mut s));
    player.playing = true;
    s.event(UiEvent::Player(player.clone()));
    assert!(poll(&mut s));
    s.settings.keep_awake_on_speaker = false;
    assert!(!poll(&mut s));
    s.settings.keep_awake_on_speaker = true;
    assert!(poll(&mut s));
    s.event(output(SpeakerOutput::Lost {
        name: "Kitchen".into(),
        why: LostWhy::Gone,
    }));
    assert!(!poll(&mut s));
    s.event(output(connecting));
    assert!(poll(&mut s));
    s.event(output(SpeakerOutput::ThisPc));
    assert!(!poll(&mut s));
    s.event(output(playing));
    assert!(poll(&mut s));
    let mut idle = player.clone();
    idle.current = None;
    idle.playing = false;
    s.event(UiEvent::Player(idle));
    assert!(!poll(&mut s));
    s.event(UiEvent::Player(player));
    assert!(poll(&mut s));
    s.quit();
    assert!(!poll(&mut s));
}
