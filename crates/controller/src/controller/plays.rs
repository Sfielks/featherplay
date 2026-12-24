//! The play record (`featherplay_store::stats`): each song heard 5 s is one line, appended
//! when it's left (`Effect::Listened`) on the saves' thread, and at quit on this one. Where
//! the queue came from is taken when the song starts, since by its end the queue may be
//! another's. Off with "Listening stats".
//!
//! Settings › Stats brings the ListenBrainz listens in from here, one task at a time
//! (`stats::import`), saying how it goes (`UiEvent::PastListens`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use featherplay_core::model::{TrackId, VideoType};
use featherplay_core::player::{LeftBy, Listen};
use featherplay_store::stats::{self, Album, Artist, End, FromKind, PlayRecord, Source};

use featherplay_listenbrainz::{ListenBrainz, ListensPage, MAX_COUNT};
use featherplay_store::{SecretKey, get_secret};

use super::messages::Msg;
use super::room_songs::{Waiting, Word};
use super::{Controller, PastListens, UiEvent};
use crate::place::Place;
use crate::stats::import;

pub(super) struct PlayLog {
    dir: PathBuf,
    /// Where the song playing now came from.
    from: Option<Source>,
    /// Bringing the ListenBrainz listens in: set to stop it.
    import: Option<Arc<AtomicBool>>,
}

impl PlayLog {
    pub(super) fn new(paths: &featherplay_store::Paths) -> PlayLog {
        PlayLog {
            dir: stats::dir(paths),
            from: None,
            import: None,
        }
    }
}

impl Controller {
    /// `Effect::TrackStarted`: notes where the song came from.
    pub(super) fn play_started(&mut self) {
        let info = self.queue_info();
        let queue = self.player.queue();
        self.play_log.from = match info.playing_from.page {
            Some(Place::Album(id)) => source(FromKind::Album, id.0),
            Some(Place::Playlist(id)) => source(FromKind::Playlist, id.0),
            Some(Place::Artist(id)) => source(FromKind::Artist, id.0),
            Some(Place::History) => Some(Source {
                kind: FromKind::History,
                id: None,
            }),
            None if queue.is_radio() => Some(Source {
                kind: FromKind::Radio,
                id: None,
            }),
            None if queue.current_is_autoplay() => Some(Source {
                kind: FromKind::Autoplay,
                id: None,
            }),
            None => None,
        };
    }

    /// Records `listen`: off this loop, or here (`now`, at quit). A room's song goes by the
    /// catalogue's words, once they're there.
    pub(super) fn listened(&mut self, listen: Listen, now: bool) {
        let who = self
            .api
            .is_some()
            .then(|| self.settings.identity.clone().unwrap_or_default());
        self.listened_by(who, listen, now);
    }

    /// `listened`, by the account `who`: another may have signed in since.
    pub(super) fn listened_by(&mut self, who: Option<String>, mut listen: Listen, now: bool) {
        if !self.settings.keep_listening_stats {
            return;
        }
        let play = self.player.play_id(&listen.track);
        let mut from = self.play_log.from.clone();
        if listen.track.video_type == VideoType::Room {
            // Another song may play by now.
            from = None;
            listen.track = match self.room_songs.word(&listen.track) {
                Word::Say(t) => t.clone(),
                Word::Never => return,
                Word::Wait => {
                    self.room_songs.wait(Waiting::Listened(listen, who));
                    return;
                }
            };
        }
        let r = record(&listen, play, from, who, utc_offset());
        let dir = self.play_log.dir.clone();
        if now {
            save(&dir, &r);
        } else {
            crate::task::write_in_order(move || save(&dir, &r));
        }
    }
}

impl Controller {
    /// Settings › Stats: bring the ListenBrainz listens in (`go`), or stop.
    pub(super) fn past_listens(&mut self, go: bool) {
        if !go {
            if let Some(stop) = &self.play_log.import {
                stop.store(true, Ordering::Relaxed);
            }
            return;
        }
        if self.play_log.import.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.play_log.import = Some(stop.clone());
        let (tx, dir, tz) = (self.tx.clone(), self.play_log.dir.clone(), utc_offset());
        crate::task::spawn_detached(async move {
            let said = |p| {
                let _ = tx.send(Msg::PastListens(p));
            };
            // Off the loop: a Linux keyring may ask to be unlocked first.
            let token = crate::task::blocking(|| get_secret(SecretKey::ListenbrainzToken))
                .await
                .ok()
                .flatten();
            let Some(token) = token else {
                log!("past listens: no ListenBrainz token");
                said(PastListens::Failed);
                return;
            };
            let result = async {
                let lb = ListenBrainz::new(&token).map_err(|e| e.to_string())?;
                let user = lb.validate_token().await.map_err(|e| e.to_string())?;
                let total = lb.listen_count(&user).await.ok();
                said(PastListens::Going(0, total));
                let pages = Lb { lb, user };
                import::bring_in(&pages, &dir, MAX_COUNT, tz, &stop, |n| {
                    said(PastListens::Going(n, total));
                })
                .await
            }
            .await;
            said(match result {
                Ok(n) => {
                    log!("past listens: {n} brought in from ListenBrainz");
                    PastListens::Done(n)
                }
                Err(e) => {
                    log!("past listens: stopped: {e}");
                    PastListens::Failed
                }
            });
        });
    }

    pub(super) fn past_listens_news(&mut self, p: PastListens) {
        if !matches!(p, PastListens::Going(..)) {
            self.play_log.import = None;
        }
        (self.ui.events)(UiEvent::PastListens(p));
    }
}

/// ListenBrainz's pages of `user`'s listens.
struct Lb {
    lb: ListenBrainz,
    user: String,
}

impl import::Pages for Lb {
    async fn page(&self, max_ts: Option<i64>, count: u32) -> Result<ListensPage, String> {
        self.lb
            .listens(&self.user, max_ts, count)
            .await
            .map_err(|e| e.to_string())
    }
}

fn source(kind: FromKind, id: String) -> Option<Source> {
    Some(Source { kind, id: Some(id) })
}

fn save(dir: &Path, r: &PlayRecord) {
    if let Err(e) = crate::stats::save(dir, std::slice::from_ref(r)) {
        log!("play record not saved: {e}");
    }
}

fn whole_seconds(d: Duration) -> u32 {
    d.as_secs_f64().round() as u32
}

/// The line for `l`, which played as `play`.
fn record(
    l: &Listen,
    play: TrackId,
    from: Option<Source>,
    who: Option<String>,
    tz: i16,
) -> PlayRecord {
    let t = &l.track;
    let (heard, song) = (whole_seconds(l.heard), whole_seconds(l.song));
    let start = l
        .started
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    PlayRecord {
        v: stats::VERSION,
        start,
        tz,
        id: t.id.0.clone(),
        play: (play != t.id).then_some(play.0),
        list: t.video_version().map(|v| v.0.clone()),
        title: t.title.clone(),
        artists: t
            .artists
            .iter()
            .map(|a| Artist {
                name: a.name.clone(),
                id: a.id.as_ref().map(|i| i.0.clone()),
            })
            .collect(),
        album: t.album.as_ref().map(|a| Album {
            id: a.id.0.clone(),
            title: a.title.clone(),
        }),
        duration: t.duration.and_then(|d| u32::try_from(d.as_secs()).ok()),
        kind: t.video_type.into(),
        thumb: t.thumbnail.clone(),
        heard,
        song: (song != heard).then_some(song),
        end: match l.left_by {
            LeftBy::Ended => End::Ended,
            LeftBy::Next => End::Next,
            LeftBy::Previous => End::Previous,
            LeftBy::Picked => End::Picked,
            LeftBy::Stopped => End::Stopped,
            LeftBy::Quit => End::Quit,
        },
        from,
        who,
        src: None,
    }
}

/// The local time's offset from UTC now, in minutes.
fn utc_offset() -> i16 {
    let t = featherplay_platform::system::local_time();
    let local = stats::days_from_civil(t.year.into(), t.month.into(), t.day.into()) * 86_400
        + i64::from(t.hour) * 3600
        + i64::from(t.minute) * 60
        + i64::from(t.second);
    let utc = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    // The two clocks were read a moment apart: to the nearest minute.
    i16::try_from((local - utc + 30).div_euclid(60)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use featherplay_core::model::{LikeStatus, Track};
    use featherplay_core::player::{Effect, Input, Player, StreamInfo};

    use super::*;

    fn track(s: &str) -> Track {
        Track {
            id: TrackId(s.into()),
            title: s.into(),
            artists: Vec::new(),
            album: None,
            duration: Some(Duration::from_secs(200)),
            video_type: VideoType::Song,
            thumbnail: None,
            like: LikeStatus::Indifferent,
            counterpart: None,
            explicit: false,
            library: None,
        }
    }

    /// Plays `a` for `secs` seconds of ticks, stalled from `stall` on, then presses Next; the
    /// listens left.
    fn listen_then_next(secs: u64, speed_percent: u16, stall: u64) -> Vec<Listen> {
        let prefs = featherplay_core::player::PlaybackPrefs {
            speed_percent,
            ..super::super::prefs(&featherplay_store::Settings::default())
        };
        let mut p = Player::new(prefs);
        let t0 = UNIX_EPOCH + Duration::from_secs(1_764_000_000);
        let tick = |p: &mut Player, s: u64| {
            p.handle(Input::Tick {
                position: Duration::from_secs(s),
                now: t0 + Duration::from_secs(s),
                music_end: None,
            })
        };
        p.handle(Input::PlayTracks {
            tracks: vec![track("a"), track("b")],
            start: 0,
            radio: false,
        });
        tick(&mut p, 0);
        p.handle(Input::Resolved {
            id: TrackId("a".into()),
            result: Ok(StreamInfo {
                expires_at: t0 + Duration::from_secs(3600),
                duration: Some(Duration::from_secs(200)),
            }),
        });
        let mut effects = p.handle(Input::AudioStarted);
        for s in 1..=secs {
            effects.extend(tick(&mut p, s));
            p.stall(s >= stall);
        }
        effects.extend(p.handle(Input::Next));
        effects
            .into_iter()
            .filter_map(|e| match e {
                Effect::Listened(l) => Some(l),
                _ => None,
            })
            .collect()
    }

    /// A song heard 5 s and skipped is one line, with its seconds heard and how it ended.
    #[test]
    fn a_five_second_listen_writes_one_line() {
        let dir = crate::test_home("plays-five");
        let listens = listen_then_next(5, 100, 99);
        assert_eq!(listens.len(), 1);
        let from = source(FromKind::Album, "MPRE1".into());
        for l in &listens {
            save(&dir, &record(l, l.track.id.clone(), from.clone(), None, 60));
        }
        let rows = stats::load(&dir, 0, i64::MAX);
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(
            (r.id.as_str(), r.heard, r.end, r.tz),
            ("a", 5, End::Next, 60)
        );
        assert_eq!(
            (r.start, r.play.as_deref(), r.from.clone()),
            (1_764_000_000, None, from)
        );
    }

    /// The time listened is the person's, what counts as a play the song's, and neither goes
    /// on while the sound stands still.
    #[test]
    fn speed_and_stalls_count_as_they_were_heard() {
        // (seconds, speed, stalled from, heard, a play)
        for (secs, speed, stall, heard, play) in [
            (20, 200, 99, 20, true),
            (40, 50, 99, 40, false),
            (60, 100, 10, 10, false),
        ] {
            let listens = listen_then_next(secs, speed, stall);
            let r = record(&listens[0], TrackId("a".into()), None, None, 0);
            assert_eq!(
                (r.heard, r.is_play()),
                (heard, play),
                "{secs} s at {speed}%"
            );
        }
    }

    /// A room's song counts for the account that heard it, also when the catalogue's answer
    /// comes after another one signed in.
    #[cfg(feature = "test-support")]
    #[tokio::test]
    async fn a_listen_that_waited_is_the_accounts_that_heard_it() {
        let home = crate::test_home("plays-account");
        let paths = featherplay_store::Paths::from_home(&home);
        let mut c = crate::controller::tests::offline(paths).await;
        c.api = Some(featherplay_ytm::YtMusic::guest().expect("a client"));
        c.settings.identity = Some("first".into());
        let mut listen = listen_then_next(5, 100, 99).remove(0);
        listen.track.video_type = VideoType::Room;
        c.listened(listen, false);
        c.settings.identity = Some("second".into());
        c.together_filled(TrackId("a".into()), Ok(Some(track("a"))));
        assert!(crate::task::writes_done(Duration::from_secs(5)).await);
        let rows = stats::load(&c.play_log.dir, 0, i64::MAX);
        let who: Vec<_> = rows.iter().map(|r| r.who.as_deref()).collect();
        assert_eq!(who, [Some("first")]);
    }

    /// 3 s is no listen: nothing to write.
    #[test]
    fn a_three_second_listen_writes_nothing() {
        assert!(listen_then_next(3, 100, 99).is_empty());
    }
}
