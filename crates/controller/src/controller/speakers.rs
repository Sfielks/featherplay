//! Play on speakers (`featherplay_speakers`): the window's Play on menu finds DLNA speakers
//! on the network and moves playback to one and back.
//!
//! - **Finding them:** only while the menu is open (`SpeakerAction::StartDiscovery` to
//!   `StopDiscovery`): a search at once, then one every `RESEARCH` while it stays open. No
//!   search otherwise, and no traffic between searches.
//! - **Playing on one:** the engine's output becomes the speaker's (`AudioEngine::play_to`),
//!   so the PC goes quiet, and the speaker is given the stream's URL. The mix stands still
//!   until the speaker connects, then reaches it a few seconds late (its own buffer). Seeks,
//!   skips, the equalizer and SponsorBlock all act on the mix, so they reach it too.
//! - **Pause:** the speaker is paused too (AVTransport `Pause`) and the mix stops being
//!   sent; nothing is asked of it while paused, so no timer runs. The play sends `Play`, or
//!   sets the stream again first if the speaker dropped its connection or stopped meanwhile
//!   (`Renderer::resume`). One request at a time, the latest wish last.
//! - **Volume:** each output keeps its own. While on a speaker the engine plays at full
//!   level and the volume slider (`Action::SetVolume`, `PlayerState::volume`) is the
//!   speaker's own (RenderingControl), not saved in the settings; back on This PC the
//!   slider is the PC's again.
//! - **The speaker going away:** while playing on one its transport's state is asked every
//!   `POLL`.
//!   Two unanswered asks in a row, or a stop the app didn't send, and playback pauses and
//!   moves back to This PC (`SpeakerOutput::Lost`, for a toast with Resume). A speaker that
//!   says it plays but hasn't fetched the stream `FETCH_WITHIN` after taking it (Windows
//!   Firewall's prompt declined, most likely) hands back to This PC too, without the pause;
//!   `LostWhy::message` says why and `LostWhy::help_page` where to allow featherplay.
//!
//! Everything that talks to a speaker runs in a task and answers as `Msg::Speakers`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use featherplay_audio::RemoteOut;
use featherplay_speakers::{Format, Renderer, StreamServer};

pub use featherplay_speakers::Kind as SpeakerKind;

use super::{Controller, Msg, UiEvent};

/// How often the search runs again while the menu stays open.
const RESEARCH: Duration = Duration::from_secs(10);
/// How often the transport's state is asked while playing on a speaker.
const POLL: Duration = Duration::from_secs(5);
/// Unanswered asks in a row that mean the speaker is gone.
const MISSES: u8 = 2;
/// How long a speaker that took the stream has to fetch it.
const FETCH_WITHIN: Duration = Duration::from_secs(10);
/// How long the speaker has to take the stop at quit.
const STOP_AT_QUIT: Duration = Duration::from_millis(1500);

/// What the Play on menu asks for.
#[derive(Debug)]
pub enum SpeakerAction {
    /// The menu opened: search now, and again every few seconds while it stays open.
    StartDiscovery,
    /// The menu closed: no more searches.
    StopDiscovery,
    /// Play on this speaker (`Speaker::id`).
    Connect(String),
    /// Back to This PC.
    Disconnect,
}

/// A speaker the menu lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Speaker {
    /// Stays the same across searches and restarts.
    pub id: String,
    pub name: String,
    pub kind: SpeakerKind,
}

/// Where playback goes, for the menu and the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpeakerOutput {
    /// This PC's output device.
    ThisPc,
    /// Being handed to this speaker; the PC is quiet meanwhile.
    Connecting { name: String },
    /// On this speaker. `volume` (0 to 100) is its own, `None` when it has no volume control.
    Playing { name: String, volume: Option<u8> },
    /// Back on This PC after this speaker went away or wouldn't play; see `LostWhy`.
    Lost { name: String, why: LostWhy },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LostWhy {
    /// It stopped answering, or stopped playing, while on it: playback paused (the window
    /// offers Resume).
    Gone,
    /// It wouldn't take the stream, or couldn't be reached to start: playback carries on on
    /// This PC as before.
    Refused,
    /// It took the stream but never fetched it: most likely Windows Firewall keeps it off
    /// this PC (its prompt declined). Playback carries on on This PC; nothing was heard.
    Unfetched,
}

/// Windows Security's firewall page, where "Allow an app through firewall" is.
#[cfg(windows)]
const FIREWALL_PAGE: &str = "windowsdefender://network/";

impl LostWhy {
    /// Why the speaker was lost, as the window says it.
    pub fn message(self) -> &'static str {
        match self {
            LostWhy::Gone => "The speaker stopped answering.",
            LostWhy::Refused => "The speaker wouldn't play featherplay.",
            #[cfg(windows)]
            LostWhy::Unfetched => {
                "The speaker couldn't reach featherplay. Windows Firewall may be blocking it."
            }
            #[cfg(not(windows))]
            LostWhy::Unfetched => {
                "The speaker couldn't reach featherplay. A firewall on this PC may be blocking it."
            }
        }
    }

    /// A page of the system's to open for a fix (`open::url`): the firewall's, where
    /// featherplay can be allowed, when the speaker couldn't reach it.
    pub fn help_page(self) -> Option<&'static str> {
        #[cfg(windows)]
        if self == LostWhy::Unfetched {
            return Some(FIREWALL_PAGE);
        }
        None
    }
}

/// The Play on menu's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeakersState {
    /// A search is running.
    pub searching: bool,
    /// The speakers the last search found, by name.
    pub speakers: Vec<Speaker>,
    pub output: SpeakerOutput,
}

/// What the speakers' tasks answer.
pub(super) enum SpeakerMsg {
    Found(Vec<Renderer>),
    /// The speaker took the stream (with its volume, if it has one) or why not.
    Started(u64, Result<(StreamServer, Option<u8>), String>),
    /// The transport's state, or that the speaker didn't answer (`true`: unreachable).
    State(u64, Result<String, bool>),
    /// A pause (`true`) or play went through: for a play, whether the stream was set again.
    Transport(u64, bool, Result<bool, String>),
    VolumeSet(u64),
}

/// The controller's side of Play on speakers.
pub(super) struct Speakers {
    found: Vec<Renderer>,
    searching: bool,
    /// The menu is open: searches run.
    open: bool,
    next_search: Option<Instant>,
    /// Counts sessions, so a late answer from an old one is dropped.
    session_no: u64,
    session: Option<Session>,
    output: SpeakerOutput,
}

struct Session {
    renderer: Renderer,
    /// The mix's way out, to see whether the speaker still holds the stream.
    out: RemoteOut,
    /// Serving once the speaker took it.
    server: Option<StreamServer>,
    /// The stream's fetches when it was last given to the speaker.
    fetches_at: u32,
    /// Playback is paused here, the pause sent last, and whether one is on its way.
    paused: bool,
    paused_sent: bool,
    transport_busy: bool,
    /// The speaker's volume, as last set or read.
    volume: Option<u8>,
    /// The volume sent last and whether a set is on its way.
    volume_sent: Option<u8>,
    volume_busy: bool,
    next_poll: Option<Instant>,
    polling: bool,
    misses: u8,
    /// It has reported playing since it took the stream.
    seen_playing: bool,
    /// When it took the stream.
    started: Option<Instant>,
}

impl Session {
    /// Takes the transport's state, or that the speaker didn't answer (`true`: unreachable),
    /// and says whether the speaker is gone: two unanswered asks in a row, or stopped after
    /// it played (stopped from its own remote, or by another app).
    fn heard(&mut self, state: Result<&str, bool>) -> bool {
        match state {
            Ok("PLAYING" | "TRANSITIONING") => {
                self.misses = 0;
                self.seen_playing = true;
                false
            }
            Ok(other) => {
                self.misses = 0;
                self.seen_playing && matches!(other, "STOPPED" | "NO_MEDIA_PRESENT")
            }
            Err(true) => {
                self.misses += 1;
                self.misses >= MISSES
            }
            // An answer that isn't one: it's there.
            Err(false) => false,
        }
    }
}

impl Default for Speakers {
    fn default() -> Self {
        Speakers {
            found: Vec::new(),
            searching: false,
            open: false,
            next_search: None,
            session_no: 0,
            session: None,
            output: SpeakerOutput::ThisPc,
        }
    }
}

impl Speakers {
    /// On a speaker (or being handed to one): the engine plays at full level, and the
    /// volume slider is the speaker's.
    pub(super) fn active(&self) -> bool {
        self.session.is_some()
    }

    /// The speaker's volume as the slider shows it, while on one.
    pub(super) fn slider(&self) -> Option<f32> {
        self.session
            .as_ref()
            .map(|s| f32::from(s.volume.unwrap_or(100)) / 100.0)
    }

    /// When the controller's loop must wake for the speakers: the next search while the
    /// menu is open, the next state ask while playing on a speaker. `None`: no timer.
    pub(super) fn due(&self) -> Option<Instant> {
        let search = self.next_search.filter(|_| self.open && !self.searching);
        let poll = self
            .session
            .as_ref()
            .filter(|s| !s.polling && !s.paused)
            .and_then(|s| s.next_poll);
        match (search, poll) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn state(&self) -> SpeakersState {
        SpeakersState {
            searching: self.searching,
            speakers: self
                .found
                .iter()
                .map(|r| Speaker {
                    id: r.id().to_owned(),
                    name: r.name().to_owned(),
                    kind: r.kind(),
                })
                .collect(),
            output: self.output.clone(),
        }
    }
}

impl Controller {
    pub(super) fn speaker_action(&mut self, action: SpeakerAction) {
        match action {
            SpeakerAction::StartDiscovery => {
                self.speakers.open = true;
                if !self.speakers.searching {
                    self.search_speakers();
                }
            }
            SpeakerAction::StopDiscovery => {
                self.speakers.open = false;
                self.speakers.next_search = None;
            }
            SpeakerAction::Connect(id) => self.connect_speaker(&id),
            SpeakerAction::Disconnect => {
                if self.speakers.session.is_some() {
                    self.leave_speaker(None);
                }
            }
        }
    }

    /// The loop's timer for the speakers fired (`Speakers::due`).
    pub(super) fn speakers_due(&mut self) {
        let now = Instant::now();
        if self.speakers.open
            && !self.speakers.searching
            && self.speakers.next_search.is_some_and(|t| t <= now)
        {
            self.search_speakers();
        }
        let no = self.speakers.session_no;
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        if s.polling || s.next_poll.is_none_or(|t| t > now) {
            return;
        }
        s.polling = true;
        s.next_poll = None;
        let renderer = s.renderer.clone();
        let tx = self.tx.clone();
        crate::task::spawn_detached(async move {
            let state = renderer
                .state()
                .await
                .map_err(|e| matches!(e, featherplay_speakers::Error::Unreachable(_)));
            let _ = tx.send(Msg::Speakers(SpeakerMsg::State(no, state)));
        });
    }

    pub(super) fn speakers_message(&mut self, msg: SpeakerMsg) {
        match msg {
            SpeakerMsg::Found(found) => {
                self.speakers.searching = false;
                self.speakers.found = found;
                if self.speakers.open {
                    self.speakers.next_search = Some(Instant::now() + RESEARCH);
                }
                self.push_speakers();
            }
            SpeakerMsg::Started(no, result) if no == self.speakers.session_no => {
                self.speaker_started(result);
            }
            SpeakerMsg::State(no, state) if no == self.speakers.session_no => {
                self.speaker_state(state);
            }
            SpeakerMsg::Transport(no, pause, result) if no == self.speakers.session_no => {
                self.speaker_transport(pause, result);
            }
            SpeakerMsg::VolumeSet(no) if no == self.speakers.session_no => {
                if let Some(s) = self.speakers.session.as_mut() {
                    s.volume_busy = false;
                }
                self.send_speaker_volume();
            }
            // From a session that's over.
            SpeakerMsg::Started(..)
            | SpeakerMsg::State(..)
            | SpeakerMsg::Transport(..)
            | SpeakerMsg::VolumeSet(_) => {}
        }
    }

    /// Playback paused (`true`) or played here: the speaker follows (`send_speaker_transport`).
    pub(super) fn speaker_paused(&mut self, paused: bool) {
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        s.paused = paused;
        if paused {
            // No asks while paused: the play finds out whether the speaker is still there.
            s.next_poll = None;
        }
        self.send_speaker_transport();
    }

    /// Sends the speaker the pause or play last asked for, one request at a time.
    fn send_speaker_transport(&mut self) {
        let no = self.speakers.session_no;
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        let Some(server) = s.server.as_ref() else {
            return;
        };
        if s.transport_busy || s.paused == s.paused_sent {
            return;
        }
        s.transport_busy = true;
        s.paused_sent = s.paused;
        let pause = s.paused;
        let (url, format): (String, Format) = (server.url().to_owned(), server.format());
        let connected = s.out.listening();
        let renderer = s.renderer.clone();
        let tx = self.tx.clone();
        crate::task::spawn_detached(async move {
            let result = if pause {
                renderer.pause().await.map(|()| false)
            } else {
                renderer.resume(&url, format, connected).await
            };
            let result = result.map_err(|e| e.to_string());
            let _ = tx.send(Msg::Speakers(SpeakerMsg::Transport(no, pause, result)));
        });
    }

    fn speaker_transport(&mut self, pause: bool, result: Result<bool, String>) {
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        s.transport_busy = false;
        match result {
            // A speaker that missed the pause is seen to on the play.
            Err(e) if pause => log!("speakers: pause: {e}"),
            Err(e) => {
                log!("speakers: {} wouldn't play again: {e}", s.renderer.name());
                self.leave_speaker(Some(LostWhy::Gone));
                return;
            }
            Ok(set_again) => {
                if set_again && let Some(server) = &s.server {
                    log!(
                        "speakers: {} had let the stream go: set again",
                        s.renderer.name()
                    );
                    s.fetches_at = server.fetches();
                    s.started = Some(Instant::now());
                    s.seen_playing = false;
                }
                if !pause && !s.paused {
                    s.next_poll = Some(Instant::now() + POLL);
                }
            }
        }
        self.send_speaker_transport();
    }

    /// The volume slider while on a speaker: the speaker's own volume, not saved here.
    pub(super) fn set_speaker_volume(&mut self, value: f32) {
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        let volume = (value.clamp(0.0, 1.0) * 100.0).round() as u8;
        s.volume = Some(volume);
        if let SpeakerOutput::Playing { volume: shown, .. } = &mut self.speakers.output {
            *shown = Some(volume);
        }
        self.send_speaker_volume();
    }

    /// Sends the speaker the volume asked for, one request at a time: a slider's drag
    /// sends the latest value once the one before is through.
    fn send_speaker_volume(&mut self) {
        let no = self.speakers.session_no;
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        if s.volume_busy || s.server.is_none() || s.volume == s.volume_sent {
            return;
        }
        let Some(volume) = s.volume else {
            return;
        };
        s.volume_busy = true;
        s.volume_sent = Some(volume);
        let renderer = s.renderer.clone();
        let tx = self.tx.clone();
        crate::task::spawn_detached(async move {
            if let Err(e) = renderer.set_volume(volume).await {
                log!("speakers: volume: {e}");
            }
            let _ = tx.send(Msg::Speakers(SpeakerMsg::VolumeSet(no)));
        });
    }

    fn search_speakers(&mut self) {
        self.speakers.searching = true;
        self.speakers.next_search = None;
        self.push_speakers();
        let tx = self.tx.clone();
        crate::task::spawn_detached(async move {
            let found = featherplay_speakers::discover().await;
            let _ = tx.send(Msg::Speakers(SpeakerMsg::Found(found)));
        });
    }

    fn connect_speaker(&mut self, id: &str) {
        let Some(renderer) = self.speakers.found.iter().find(|r| r.id() == id).cloned() else {
            return;
        };
        if self.speakers.session.is_some() {
            self.stop_speaker();
        }
        log!(
            "speakers: playing on {} ({})",
            renderer.name(),
            renderer.addr()
        );
        self.speakers.session_no += 1;
        let no = self.speakers.session_no;
        let out = RemoteOut::new();
        self.audio.play_to(Some(out.clone()), false);
        self.speakers.session = Some(Session {
            renderer: renderer.clone(),
            out: out.clone(),
            server: None,
            fetches_at: 0,
            paused: matches!(
                self.player.status(),
                featherplay_core::player::Status::Paused
            ),
            paused_sent: false,
            transport_busy: false,
            volume: None,
            volume_sent: None,
            volume_busy: false,
            next_poll: None,
            polling: false,
            misses: 0,
            seen_playing: false,
            started: None,
        });
        self.audio.set_volume(self.engine_volume());
        self.speakers.output = SpeakerOutput::Connecting {
            name: renderer.name().to_owned(),
        };
        self.push_speakers();
        let tx = self.tx.clone();
        crate::task::spawn_detached(async move {
            let result = start(&renderer, out).await;
            let _ = tx.send(Msg::Speakers(SpeakerMsg::Started(no, result)));
        });
    }

    fn speaker_started(&mut self, result: Result<(StreamServer, Option<u8>), String>) {
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        let name = s.renderer.name().to_owned();
        match result {
            Ok((server, volume)) => {
                log!("speakers: {name} took the stream");
                s.server = Some(server);
                s.started = Some(Instant::now());
                s.volume = volume;
                s.volume_sent = volume;
                if !s.paused {
                    s.next_poll = Some(Instant::now() + POLL);
                }
                self.speakers.output = SpeakerOutput::Playing { name, volume };
                // Paused meanwhile, or before: the speaker pauses too.
                self.send_speaker_transport();
                self.push_speakers();
                self.push_state();
            }
            Err(e) => {
                log!("speakers: {name} didn't take the stream: {e}");
                self.leave_speaker(Some(LostWhy::Refused));
            }
        }
    }

    fn speaker_state(&mut self, state: Result<String, bool>) {
        let Some(s) = self.speakers.session.as_mut() else {
            return;
        };
        s.polling = false;
        if !s.paused {
            s.next_poll = Some(Instant::now() + POLL);
        }
        let was_playing = s.seen_playing;
        let gone = s.heard(state.as_deref().map_err(|&u| u));
        if !was_playing && s.seen_playing {
            log!("speakers: {} plays", s.renderer.name());
        }
        let unfetched = !gone
            && s.started.is_some_and(|t| t.elapsed() >= FETCH_WITHIN)
            && s.server
                .as_ref()
                .is_some_and(|server| server.fetches() == s.fetches_at);
        if gone {
            log!("speakers: {} went away", s.renderer.name());
            self.leave_speaker(Some(LostWhy::Gone));
        } else if unfetched {
            log!("speakers: {} never fetched the stream", s.renderer.name());
            self.leave_speaker(Some(LostWhy::Unfetched));
        }
    }

    /// Back to This PC: `None` as asked; else the speaker was lost, and playback pauses
    /// first if it was `Gone`.
    fn leave_speaker(&mut self, lost: Option<LostWhy>) {
        let Some(name) = self
            .speakers
            .session
            .as_ref()
            .map(|s| s.renderer.name().to_owned())
        else {
            return;
        };
        self.stop_speaker();
        self.audio
            .play_to(None, matches!(lost, Some(LostWhy::Gone)));
        self.audio.set_volume(self.engine_volume());
        self.speakers.output = match lost {
            None => SpeakerOutput::ThisPc,
            Some(why) => SpeakerOutput::Lost { name, why },
        };
        self.push_speakers();
        self.push_state();
    }

    /// Ends the session: the speaker is told to stop (it may be gone already) and the
    /// stream stops listening.
    fn stop_speaker(&mut self) {
        let Some(s) = self.speakers.session.take() else {
            return;
        };
        self.speakers.session_no += 1;
        let renderer = s.renderer;
        crate::task::spawn_detached(async move {
            let _ = renderer.stop().await;
        });
    }

    /// At quit: the speaker is told to stop, waiting a moment for it.
    pub(super) async fn speakers_quit(&mut self) {
        if let Some(s) = self.speakers.session.take() {
            let _ = tokio::time::timeout(STOP_AT_QUIT, s.renderer.stop()).await;
        }
    }

    fn push_speakers(&mut self) {
        (self.ui.events)(UiEvent::Speakers(self.speakers.state()));
    }
}

/// Hands the speaker the stream: the format it takes, the listener on the address that
/// reaches it, then the URL to play. Its volume comes back with the server.
async fn start(renderer: &Renderer, out: RemoteOut) -> Result<(StreamServer, Option<u8>), String> {
    let format = renderer.format().await;
    let listen: featherplay_speakers::Listen = Arc::new(move || out.listen());
    let server = StreamServer::start(renderer.addr(), format, listen)
        .map_err(|e| format!("couldn't listen for it: {e}"))?;
    log!("speakers: stream as {format:?}");
    renderer
        .play(server.url(), format)
        .await
        .map_err(|e| e.to_string())?;
    let volume = renderer.volume().await.ok();
    Ok((server, volume))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let desc = featherplay_speakers::Description {
            name: "Kitchen".into(),
            udn: "uuid:1".into(),
            transport: featherplay_speakers::Service {
                kind: "urn:schemas-upnp-org:service:AVTransport:1".into(),
                control: "http://192.168.1.20/c".into(),
            },
            rendering: None,
            connection: None,
        };
        Session {
            renderer: Renderer::new(
                desc,
                [192, 168, 1, 20].into(),
                featherplay_speakers::client(),
            ),
            out: RemoteOut::new(),
            server: None,
            fetches_at: 0,
            paused: false,
            paused_sent: false,
            transport_busy: false,
            volume: None,
            volume_sent: None,
            volume_busy: false,
            next_poll: None,
            polling: false,
            misses: 0,
            seen_playing: false,
            started: None,
        }
    }

    #[test]
    fn two_unanswered_asks_in_a_row_mean_gone() {
        let mut s = session();
        assert!(!s.heard(Err(true)));
        assert!(!s.heard(Ok("PLAYING")), "an answer resets the count");
        assert!(!s.heard(Err(true)));
        assert!(s.heard(Err(true)));
    }

    #[test]
    fn a_stop_counts_only_after_it_played() {
        let mut s = session();
        assert!(!s.heard(Ok("STOPPED")), "still starting");
        assert!(!s.heard(Ok("TRANSITIONING")));
        assert!(
            !s.heard(Ok("PAUSED_PLAYBACK")),
            "paused on the speaker: still there"
        );
        assert!(s.heard(Ok("STOPPED")));
        assert!(!s.heard(Err(false)), "a garbled answer is an answer");
    }

    #[test]
    fn an_unfetched_stream_says_why_and_where_to_fix_it() {
        let why = LostWhy::Unfetched;
        assert!(why.message().contains("couldn't reach featherplay"));
        #[cfg(windows)]
        {
            assert!(why.message().contains("Windows Firewall"));
            assert_eq!(why.help_page(), Some("windowsdefender://network/"));
        }
        assert_eq!(LostWhy::Gone.help_page(), None);
    }

    #[test]
    fn the_timer_runs_only_while_searching_or_on_a_speaker() {
        let mut sp = Speakers::default();
        assert_eq!(sp.due(), None, "idle: no timer");
        let at = Instant::now() + RESEARCH;
        sp.next_search = Some(at);
        assert_eq!(sp.due(), None, "menu closed: no search");
        sp.open = true;
        assert_eq!(sp.due(), Some(at));
        sp.searching = true;
        assert_eq!(sp.due(), None, "a search on its way");
        let mut s = session();
        let poll = Instant::now() + POLL;
        s.next_poll = Some(poll);
        sp.session = Some(s);
        assert_eq!(sp.due(), Some(poll));
        sp.session.as_mut().unwrap().paused = true;
        assert_eq!(sp.due(), None, "paused on a speaker: no timer");
        sp.session.as_mut().unwrap().paused = false;
        assert_eq!(
            sp.slider(),
            Some(1.0),
            "a speaker without volume shows full"
        );
    }
}
