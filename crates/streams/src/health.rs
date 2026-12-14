//! How each InnerTube client's stream URLs fare, keyed by the client's name as a URL's `c=`
//! names it (`VISIONOS`, `TVHTML5`, `WEB_EMBEDDED_PLAYER`, ...), whichever step gave the
//! URL: the native step asks only the clients that are on, a yt-dlp URL from a client that
//! is off counts as a failed step, and the controller hands out a kept URL only while its
//! client is on (`YtDlpResolver::usable`).
//!
//! The rules, for each client:
//!
//! - **Answers without a stream** (a sign-in it asks for, an error, a config YouTube no
//!   longer takes) `FAILURES` in a row turn it off for `OFF_FOR`. Songs it can't give (made
//!   for kids, no such format, an age check) don't count, and "This video is unavailable"
//!   counts once it's said of `FAILURES` different songs in a row.
//! - **Answers whose format has no URL** (SABR only) for `NO_URL_SONGS` songs in a row turn
//!   it off for `NO_URL_OFF`, kept across restarts (`{home}/resolver/health.json`): the
//!   embedded client has answered so for every song since 2026-12-14, and each answer cost a
//!   request and a fresh embed page.
//! - **A URL refused at its first byte**: the first within `REFUSALS_WITHIN` leaves the
//!   client on, its next URL checked first (on 2026-11-18 one visionOS URL of 22 from one
//!   visitor was refused, the others played, and 30 min without visionOS cost 6-7 s on each
//!   song whose other answer had ads); a second turns it off for `OFF_FOR`, a third and
//!   later ones for `REFUSED_FOR`.
//! - **A URL refused past its first byte** (served only so far: visionOS URLs from byte
//!   262144 and 1048576 on 2026-12-14, in one install while a fresh one's played to the
//!   end): the visitor that got it is dropped (`NativeResolver::drop_visitor`, its URLs no
//!   longer handed out) and the client goes on probation: its next URL is checked with a
//!   read past the first MiB (`FarCheck`). A second such refusal within `REFUSALS_WITHIN`,
//!   or a refused check, turns it off for `REFUSED_FOR`.
//! - **When a time off ends** the client comes back on probation, and one more failure of
//!   the kind that turned it off turns it off again.
//!
//! `epoch` goes up each time a client goes off or a visitor is dropped, so the controller
//! knows to drop the kept streams that are no longer usable.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use featherplay_core::sync::LockExt;

use crate::ResolvedStream;
use crate::chain::Check;
use crate::expiry::query_param;
use crate::native::{NativeError, song_not_client};

/// Answers in a row without a stream that turn a client off.
pub(crate) const FAILURES: u32 = 3;
/// How long a client stays off after failing answers or a second refused URL.
pub(crate) const OFF_FOR: Duration = Duration::from_secs(5 * 60);
/// Refused URLs this close count together.
const REFUSALS_WITHIN: Duration = Duration::from_secs(30 * 60);
/// How long a client stays off after a third refused URL at its first byte, a second one
/// refused past it, or a refused check: the way YouTube refuses URLs it wants a PO token for.
const REFUSED_FOR: Duration = Duration::from_secs(30 * 60);
/// Songs in a row answered without a URL that turn a client off for `NO_URL_OFF`.
const NO_URL_SONGS: usize = 3;
/// SABR-only answers last: the embedded client's had for weeks of spells before its formats
/// lost their URLs for good. Long, so a client gone SABR-only costs nothing per song, and
/// not forever, so one that comes back is found within the day.
const NO_URL_OFF: Duration = Duration::from_secs(6 * 3600);
/// Native URLs remembered with the page (visitor) that got them, for `drop_page`.
const ISSUED: usize = 256;

/// Why a client is off: what turns it off again at once once it's back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Failures,
    Refused,
    NoUrl,
}

#[derive(Default)]
struct Client {
    off_until: Option<(Instant, Why)>,
    /// The next URL is checked before it's handed over (`FarCheck`).
    probation: bool,
    failures: u32,
    /// The songs "This video is unavailable" was said of since the last stream.
    unavailable: Vec<String>,
    /// The songs answered without a URL in a row.
    no_url: Vec<String>,
    /// Back from a time off for answers without URLs: the next one turns it off again.
    no_url_again: bool,
    /// Refused at their first byte within `REFUSALS_WITHIN` of each other, and the last.
    refusals: u32,
    refused_at: Option<Instant>,
    /// The last URL refused past its first byte.
    midstream_at: Option<Instant>,
}

impl Client {
    fn is_off(&self, now: Instant) -> bool {
        self.off_until.is_some_and(|(until, _)| now < until)
    }

    /// Off for `time` (or longer, if it's off for longer already).
    fn off(&mut self, time: Duration, why: Why) {
        let until = Instant::now() + time;
        if self.off_until.is_none_or(|(t, _)| t < until) {
            self.off_until = Some((until, why));
        }
        self.probation = false;
    }

    /// A time off that ended: back on probation, one failure from off again.
    fn back(&mut self, now: Instant) {
        let Some((until, why)) = self.off_until else {
            return;
        };
        if now < until {
            return;
        }
        self.off_until = None;
        self.probation = true;
        match why {
            Why::Failures => self.failures = FAILURES - 1,
            Why::Refused => {}
            Why::NoUrl => self.no_url_again = true,
        }
    }
}

/// Native URLs by hash, with the page that got them, and the pages dropped after a URL was
/// refused past its first byte, whose URLs aren't handed out.
#[derive(Default)]
struct Issued {
    urls: VecDeque<(u64, u64)>,
    dropped: HashSet<u64>,
}

/// The health of every client, shared by the resolver's steps (`YtDlpResolver::clients`).
pub(crate) struct Clients {
    clients: Mutex<HashMap<String, Client>>,
    epoch: AtomicU64,
    /// Which page got each native URL, and the dropped pages.
    issued: Mutex<Issued>,
    /// Where the long times off are kept (`NO_URL_OFF`); `None` in tests that don't care.
    file: Option<PathBuf>,
}

impl Clients {
    /// The health kept in `file`, if any: clients still off for SABR-only answers stay off.
    pub(crate) fn load(file: Option<PathBuf>) -> Self {
        let mut clients = HashMap::new();
        let saved = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str::<HashMap<String, u64>>(&s).ok())
            .unwrap_or_default();
        let (now, wall) = (Instant::now(), SystemTime::now());
        for (name, until) in saved {
            let left = crate::unix_secs(until)
                .and_then(|t| t.duration_since(wall).ok())
                .filter(|left| *left <= NO_URL_OFF);
            if let Some(left) = left {
                clients.insert(
                    name,
                    Client {
                        off_until: Some((now + left, Why::NoUrl)),
                        ..Client::default()
                    },
                );
            }
        }
        Self {
            clients: Mutex::new(clients),
            epoch: AtomicU64::new(0),
            issued: Mutex::default(),
            file,
        }
    }

    /// Goes up each time a client goes off or a visitor is dropped.
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    fn bump(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
    }

    /// `f` on `name`'s state, made if new; its time off is ended first if it's over.
    fn with<T>(&self, name: &str, f: impl FnOnce(&mut Client) -> T) -> T {
        let mut clients = self.clients.lock_or_recover();
        let c = clients.entry(name.to_string()).or_default();
        c.back(Instant::now());
        f(c)
    }

    /// Whether the native step may ask `name`, or a URL from it may be handed over.
    pub(crate) fn on(&self, name: &str) -> bool {
        self.with(name, |c| !c.is_off(Instant::now()))
    }

    /// Whether `name`'s next URL is to be checked before it's handed over.
    pub(crate) fn on_probation(&self, name: &str) -> bool {
        self.with(name, |c| c.probation)
    }

    /// Off for `time` from now (`why` decides what turns it off again once it's back).
    fn off(&self, name: &str, time: Duration, why: Why) {
        self.with(name, |c| c.off(time, why));
        log::info!("client {name} off for {} min", time.as_secs().div_ceil(60));
        self.bump();
        if why == Why::NoUrl {
            self.save();
        }
    }

    /// The chain turned `name` off for `time` (`Chain::after_embedded`).
    pub(crate) fn turn_off(&self, name: &str, time: Duration) {
        self.off(name, time, Why::Refused);
    }

    /// Whether `url` may be handed out: its client (`c=`) is on, and the visitor that got it
    /// wasn't dropped after a URL refused past its first byte.
    pub(crate) fn usable(&self, url: &str) -> bool {
        let on = query_param(url, "c").is_none_or(|name| {
            let clients = self.clients.lock_or_recover();
            clients.get(&name).is_none_or(|c| !c.is_off(Instant::now()))
        });
        on && {
            let issued = self.issued.lock_or_recover();
            let h = hash(url);
            !issued
                .urls
                .iter()
                .any(|(u, page)| *u == h && issued.dropped.contains(page))
        }
    }

    /// `url` came from the native step with `page`'s visitor.
    pub(crate) fn issued(&self, url: &str, page: u64) {
        let urls = &mut self.issued.lock_or_recover().urls;
        urls.push_back((hash(url), page));
        if urls.len() > ISSUED {
            urls.pop_front();
        }
    }

    /// The page (visitor) that got `url`, if the native step did.
    pub(crate) fn page_of(&self, url: &str) -> Option<u64> {
        let h = hash(url);
        let issued = self.issued.lock_or_recover();
        issued
            .urls
            .iter()
            .rev()
            .find(|(u, _)| *u == h)
            .map(|(_, p)| *p)
    }

    /// `page`'s visitor was dropped after a URL it got was refused past its first byte: its
    /// other URLs aren't handed out.
    pub(crate) fn drop_page(&self, page: u64) {
        self.issued.lock_or_recover().dropped.insert(page);
        self.bump();
    }

    /// Counts `name`'s answer for `video` (see the module docs). `counts`: false for a song
    /// prepared aside (`NativeResolver::resolve_aside`), so a page of them can't turn the
    /// client off for the clicks.
    pub(crate) fn answered(
        &self,
        name: &str,
        video: &str,
        answer: &Result<ResolvedStream, NativeError>,
        counts: bool,
    ) {
        let off = self.with(name, |c| match answer {
            Ok(_) => {
                c.failures = 0;
                c.unavailable.clear();
                c.no_url.clear();
                c.no_url_again = false;
                None
            }
            Err(_) if !counts => None,
            Err(NativeError::NoUrl(_)) => {
                if !c.no_url.iter().any(|v| v == video) {
                    c.no_url.push(video.to_string());
                }
                let off = c.no_url_again || c.no_url.len() >= NO_URL_SONGS;
                off.then_some((NO_URL_OFF, Why::NoUrl))
            }
            Err(NativeError::Failed(m)) if m.starts_with("ERROR:") => {
                let songs = &mut c.unavailable;
                if !songs.iter().any(|v| v == video) {
                    songs.push(video.to_string());
                    if songs.len() > FAILURES as usize {
                        songs.remove(0);
                    }
                }
                (songs.len() >= FAILURES as usize).then(|| {
                    c.failures = FAILURES - 1;
                    (OFF_FOR, Why::Failures)
                })
            }
            Err(e) if song_not_client(e) => None,
            Err(_) => {
                c.no_url.clear();
                c.failures += 1;
                (c.failures >= FAILURES).then(|| {
                    c.failures = FAILURES - 1;
                    (OFF_FOR, Why::Failures)
                })
            }
        });
        if let Some((time, why)) = off {
            self.off(name, time, why);
        }
    }

    /// A URL from `name` was refused (HTTP 403) at its first byte (see the module docs).
    pub(crate) fn refused_at_start(&self, name: &str) {
        let off = self.with(name, |c| {
            let now = Instant::now();
            if c.refused_at
                .is_none_or(|at| now.duration_since(at) > REFUSALS_WITHIN)
            {
                c.refusals = 0;
            }
            c.refused_at = Some(now);
            c.refusals += 1;
            c.probation = true;
            match c.refusals {
                1 => None,
                2 => Some(OFF_FOR),
                _ => Some(REFUSED_FOR),
            }
        });
        match off {
            Some(time) => self.off(name, time, Why::Refused),
            None => log::info!("a {name} URL was refused: its next one is checked first"),
        }
    }

    /// A URL from `name` was refused past its first byte (see the module docs). The caller
    /// drops the visitor that got it.
    pub(crate) fn refused_midstream(&self, name: &str) {
        let off = self.with(name, |c| {
            let now = Instant::now();
            let again = c.probation
                || c.midstream_at
                    .is_some_and(|at| now.duration_since(at) <= REFUSALS_WITHIN);
            c.midstream_at = Some(now);
            c.probation = true;
            again
        });
        if off {
            self.off(name, REFUSED_FOR, Why::Refused);
        } else {
            log::info!("a {name} URL was refused partway: its next one is checked past 1 MiB");
            self.bump();
        }
    }

    /// What the check of a URL from `name` on probation said: one that plays ends the
    /// probation; a refused one turns the client off (a refusal past the first byte if one
    /// put it on probation, else one at its first byte); no answer leaves it as it was.
    pub(crate) fn checked(&self, name: &str, check: Check) {
        match check {
            Check::Plays => self.with(name, |c| c.probation = false),
            Check::Unknown => {}
            Check::Refused => {
                let midstream = self.with(name, |c| {
                    c.midstream_at
                        .is_some_and(|at| at.elapsed() <= REFUSALS_WITHIN)
                });
                if midstream {
                    self.off(name, REFUSED_FOR, Why::Refused);
                } else {
                    self.refused_at_start(name);
                }
            }
        }
    }

    /// The route to YouTube changed (DoH, proxy, VPN): what the clients' URLs did from the
    /// old route says nothing of the new one. A client off for SABR-only answers stays off:
    /// that's the client's, not the route's.
    pub(crate) fn route_changed(&self) {
        self.clients
            .lock_or_recover()
            .retain(|_, c| matches!(c.off_until, Some((_, Why::NoUrl))));
        self.issued.lock_or_recover().dropped.clear();
    }

    /// Writes the clients off for SABR-only answers, until when (unix seconds).
    fn save(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let (now, wall) = (Instant::now(), SystemTime::now());
        let saved: HashMap<String, u64> = self
            .clients
            .lock_or_recover()
            .iter()
            .filter_map(|(name, c)| match c.off_until {
                Some((until, Why::NoUrl)) if now < until => {
                    let at = wall + (until - now);
                    let secs = at.duration_since(UNIX_EPOCH).ok()?.as_secs();
                    Some((name.clone(), secs))
                }
                _ => None,
            })
            .collect();
        let Ok(json) = serde_json::to_string(&saved) else {
            return;
        };
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, json)
            .and_then(|()| std::fs::rename(&tmp, file))
            .is_err()
        {
            log::warn!("couldn't save the clients' health to {}", file.display());
        }
    }

    /// For tests: `name` off for `time`, as after failing answers.
    #[cfg(test)]
    pub(crate) fn set_off(&self, name: &str, time: Duration) {
        self.off(name, time, Why::Failures);
    }

    /// For tests: `name`'s time off ends now.
    #[cfg(test)]
    pub(crate) fn end_off(&self, name: &str) {
        let mut clients = self.clients.lock_or_recover();
        if let Some((until, _)) = clients.get_mut(name).and_then(|c| c.off_until.as_mut()) {
            *until = Instant::now();
        }
    }
}

fn hash(url: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests;
