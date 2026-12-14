//! How each InnerTube client fares, keyed by the client's name as a URL's `c=` names it
//! (`VISIONOS`, `TVHTML5`, `WEB_EMBEDDED_PLAYER`, ...). Two things are kept apart:
//!
//! - **its answers** to the native step (`on`): failing ones only stop the native step
//!   asking it. They say nothing of the URLs the same client gives yt-dlp, which asks it
//!   with its own version, player and visitor.
//! - **its URLs** (`urls_on`, `usable`), whichever step gave them: refused ones stop every
//!   URL from it being handed over, a yt-dlp URL included, and the native step doesn't ask
//!   it either. A URL whose own far check played (`Chain::default_ready`: the route left
//!   when the native step gave nothing) is handed over all the same, until it expires; its
//!   client's other URLs stay off.
//!
//! The signed-in music web player (`SIGNED`, `WEB_REMIX`) isn't tracked: it's the only
//! route for the songs it's asked for, and its URLs are never turned down here.
//!
//! The rules, for each client:
//!
//! - **Answers without a stream** (a sign-in it asks for, an error, a config YouTube no
//!   longer takes) `FAILURES` in a row turn its answers off for `OFF_FOR`. Songs it can't
//!   give (made for kids, no such format, an age check) don't count, nor does a request
//!   that got no answer (the connection's doing, not the client's), and "This video is
//!   unavailable" counts once it's said of `FAILURES` different songs in a row.
//! - **Answers whose format has no URL** (SABR only) for `NO_URL_SONGS` songs in a row turn
//!   its answers off for `NO_URL_OFF`, kept across restarts (`{home}/resolver/health.json`): the
//!   embedded client has answered so for every song since 2026-12-14, and each answer cost a
//!   request and a fresh embed page.
//! - **A URL refused at its first byte**: the first within `REFUSALS_WITHIN` leaves the
//!   client on, its next URL checked first (on 2026-11-18 one visionOS URL of 22 from one
//!   visitor was refused, the others played, and 30 min without visionOS cost 6-7 s on each
//!   song whose other answer had ads); a second turns its URLs off for `OFF_FOR`, a third
//!   and later ones for `REFUSED_FOR`.
//! - **A URL refused past its first byte** (served only so far: visionOS URLs from byte
//!   262144 and 1048576 on 2026-12-14, in one install while a fresh one's played to the
//!   end): the visitor that got it is dropped (`NativeResolver::drop_visitor`, its URLs no
//!   longer handed out) and the client goes on probation: its next URL is checked with a
//!   read past the first MiB (`ytdlp::far_check`), and only such a read of a native URL
//!   that plays ends it (yt-dlp asks the same `c=` with its own version and visitor, and
//!   a song shorter than a MiB isn't read past it). A second such refusal within
//!   `REFUSALS_WITHIN`, or a refused check, turns its URLs off for `REFUSED_FOR`. A refusal
//!   of a URL from a visitor dropped already says nothing new and doesn't count.
//! - **When a time off ends** the client comes back on probation, and one more failure of
//!   the kind that turned it off turns it off again (a refused URL: for `REFUSED_FOR`).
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
use crate::chain::{Check, Probed, Reach};
use crate::expiry::query_param;
use crate::native::{NativeError, song_not_client, write_atomic};

/// The signed-in account's music web player (`NativeResolver::resolve_signed`): not tracked.
pub(crate) const SIGNED: &str = "WEB_REMIX";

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
/// URLs whose own far check played, handed over while their client's URLs are off.
const VERIFIED: usize = 16;
/// `health.json` past this size isn't read: it holds a few entries of ~40 bytes.
const SAVED_MAX: u64 = 64 * 1024;
/// Entries of `health.json` read at most, and the longest client name taken.
const SAVED_CLIENTS: usize = 32;
const NAME_MAX: usize = 64;

/// Why a client is off: what turns it off again at once once it's back. `Failures` and
/// `NoUrl` turn its answers off, `Refused` its URLs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Failures,
    Refused,
    NoUrl,
}

#[derive(Default)]
struct Client {
    /// Until when the native step doesn't ask it (`Why::Failures` or `Why::NoUrl`).
    answers_off: Option<(Instant, Why)>,
    /// Until when no URL from it is handed over, nor is it asked (`Why::Refused`).
    urls_off: Option<Instant>,
    /// The next URL is checked before it's handed over (`ytdlp::far_check`).
    probation: bool,
    /// Back from a time off for refused URLs: the next refusal turns them off again.
    refused_again: bool,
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
    fn urls_off(&self, now: Instant) -> bool {
        self.urls_off.is_some_and(|until| now < until)
    }

    /// Whether the native step may not ask it.
    fn is_off(&self, now: Instant) -> bool {
        self.urls_off(now) || self.answers_off.is_some_and(|(until, _)| now < until)
    }

    /// Off for `time` (or longer, if it's off for longer already): its URLs for
    /// `Why::Refused`, else its answers.
    fn off(&mut self, time: Duration, why: Why) {
        let until = Instant::now() + time;
        if why == Why::Refused {
            if self.urls_off.is_none_or(|t| t < until) {
                self.urls_off = Some(until);
            }
            self.probation = false;
            self.refused_again = false;
        } else if self.answers_off.is_none_or(|(t, _)| t < until) {
            self.answers_off = Some((until, why));
        }
    }

    /// Times off that ended: back on probation, one failure from off again.
    fn back(&mut self, now: Instant) {
        if let Some((until, why)) = self.answers_off
            && now >= until
        {
            self.answers_off = None;
            self.probation = true;
            match why {
                Why::NoUrl => self.no_url_again = true,
                Why::Failures | Why::Refused => self.failures = FAILURES - 1,
            }
        }
        if self.urls_off.is_some_and(|until| now >= until) {
            self.urls_off = None;
            self.probation = true;
            self.refused_again = true;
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
    /// URLs (by hash) whose far check played, until they expire (`checked`).
    verified: Mutex<VecDeque<(u64, SystemTime)>>,
    /// Where the long times off are kept (`NO_URL_OFF`); `None` in tests that don't care.
    file: Option<PathBuf>,
    /// Held across a save, so an older snapshot never lands after a newer one.
    saving: Mutex<()>,
}

impl Clients {
    /// The health kept in `file`, if any: clients still off for SABR-only answers stay off.
    pub(crate) fn load(file: Option<PathBuf>) -> Self {
        let mut clients = HashMap::new();
        let saved = file.as_deref().map(read_saved).unwrap_or_default();
        let (now, wall) = (Instant::now(), SystemTime::now());
        for (name, until) in saved {
            let left = crate::unix_secs(until)
                .and_then(|t| t.duration_since(wall).ok())
                .filter(|left| *left <= NO_URL_OFF);
            if let Some(left) = left {
                clients.insert(
                    name,
                    Client {
                        answers_off: Some((now + left, Why::NoUrl)),
                        ..Client::default()
                    },
                );
            }
        }
        Self {
            clients: Mutex::new(clients),
            epoch: AtomicU64::new(0),
            issued: Mutex::default(),
            verified: Mutex::default(),
            file,
            saving: Mutex::new(()),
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

    /// Whether the native step may ask `name`: neither its answers nor its URLs are off.
    pub(crate) fn on(&self, name: &str) -> bool {
        self.with(name, |c| !c.is_off(Instant::now()))
    }

    /// Whether `name`'s URLs may be handed over, whichever step got them.
    pub(crate) fn urls_on(&self, name: &str) -> bool {
        name == SIGNED || self.with(name, |c| !c.urls_off(Instant::now()))
    }

    /// Whether `name`'s answers are off for being SABR only (`NO_URL_OFF`).
    pub(crate) fn sabr_only(&self, name: &str) -> bool {
        self.with(
            name,
            |c| matches!(c.answers_off, Some((until, Why::NoUrl)) if Instant::now() < until),
        )
    }

    /// Whether `name`'s next URL is to be checked before it's handed over.
    pub(crate) fn on_probation(&self, name: &str) -> bool {
        name != SIGNED && self.with(name, |c| c.probation)
    }

    /// Whether a URL from `name` is read past its first MiB before it's handed over: on
    /// probation, or its URLs are off (a yt-dlp URL that plays then is the only route left).
    pub(crate) fn far_check(&self, name: &str) -> bool {
        name != SIGNED && self.with(name, |c| c.probation || c.urls_off(Instant::now()))
    }

    /// Off for `time` from now (`why` decides what turns it off again once it's back).
    fn off(&self, name: &str, time: Duration, why: Why) {
        if name == SIGNED {
            return;
        }
        self.with(name, |c| c.off(time, why));
        let what = if why == Why::Refused {
            "URLs"
        } else {
            "answers"
        };
        log::info!(
            "client {name}'s {what} off for {} min",
            time.as_secs().div_ceil(60)
        );
        self.bump();
        if why == Why::NoUrl {
            self.save();
        }
    }

    /// The chain turned `name` off for `time` (`Chain::after_embedded`).
    pub(crate) fn turn_off(&self, name: &str, time: Duration) {
        self.off(name, time, Why::Refused);
    }

    /// Whether `url` may be handed out: its client (`c=`) is on, or its own far check played
    /// (`checked`), and the visitor that got it wasn't dropped after a URL refused past its
    /// first byte.
    pub(crate) fn usable(&self, url: &str) -> bool {
        let on = query_param(url, "c").is_none_or(|name| {
            let clients = self.clients.lock_or_recover();
            name == SIGNED
                || clients
                    .get(&name)
                    .is_none_or(|c| !c.urls_off(Instant::now()))
        });
        (on || self.verified(url)) && {
            let issued = self.issued.lock_or_recover();
            let h = hash(url);
            !issued
                .urls
                .iter()
                .any(|(u, page)| *u == h && issued.dropped.contains(page))
        }
    }

    /// Whether `url`'s own far check played, and it hasn't expired.
    fn verified(&self, url: &str) -> bool {
        let h = hash(url);
        let now = SystemTime::now();
        self.verified
            .lock_or_recover()
            .iter()
            .any(|(u, until)| *u == h && now < *until)
    }

    /// `url`'s far check played: it's handed over until it expires, whatever its client.
    fn verify(&self, url: &str) {
        let h = hash(url);
        let until = crate::expiry::expires_at_from_url(url, SystemTime::now());
        let mut verified = self.verified.lock_or_recover();
        verified.retain(|(u, _)| *u != h);
        verified.push_back((h, until));
        if verified.len() > VERIFIED {
            verified.pop_front();
        }
    }

    /// `url` was refused after all: it's no longer handed over for its far check. Raises the
    /// epoch when it was, so the controller drops it.
    pub(crate) fn unverify(&self, url: &str) {
        let h = hash(url);
        let mut verified = self.verified.lock_or_recover();
        let before = verified.len();
        verified.retain(|(u, _)| *u != h);
        let removed = verified.len() < before;
        drop(verified);
        if removed {
            self.bump();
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
    /// other URLs aren't handed out. False when it was dropped already (nothing changes).
    pub(crate) fn drop_page(&self, page: u64) -> bool {
        let fresh = self.issued.lock_or_recover().dropped.insert(page);
        if fresh {
            self.bump();
        }
        fresh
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
        if name == SIGNED {
            return;
        }
        let off = self.with(name, |c| match answer {
            Ok(_) => {
                c.failures = 0;
                c.unavailable.clear();
                c.no_url.clear();
                c.no_url_again = false;
                None
            }
            // The connection's doing: says nothing of the client.
            Err(_) if !counts => None,
            Err(NativeError::Network(_)) => None,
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
        if name == SIGNED {
            return;
        }
        let off = self.with(name, |c| {
            let now = Instant::now();
            if c.refused_again {
                return Some(REFUSED_FOR);
            }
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
        if name == SIGNED {
            return;
        }
        let off = self.with(name, |c| {
            let now = Instant::now();
            let again = c.probation
                || c.refused_again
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

    /// What the far check (`far_check`) of `url`, from `name`, said, once per URL. One that
    /// plays makes that URL usable until it expires (`usable`), whatever its client; and
    /// ends the client's probation when it read past the first MiB (`Reach::Far`) of a URL
    /// the native step gave (`native`). It never turns URLs that are off back on: their
    /// time off runs out. A refused one turns its URLs off (for `REFUSED_FOR` if a refusal
    /// past the first byte or a time off put it on probation, else as one at its first
    /// byte); no answer leaves it as it was.
    pub(crate) fn checked(&self, name: &str, url: &str, probed: Probed, native: bool) {
        if name == SIGNED {
            return;
        }
        match probed.check {
            Check::Plays => {
                self.verify(url);
                if native && probed.reach == Reach::Far {
                    self.with(name, |c| {
                        c.probation = false;
                        c.refused_again = false;
                    });
                }
            }
            Check::Unknown => {}
            Check::Refused => {
                let now = Instant::now();
                let (off, midstream) = self.with(name, |c| {
                    let midstream = c.refused_again
                        || c.midstream_at
                            .is_some_and(|at| now.duration_since(at) <= REFUSALS_WITHIN);
                    (c.urls_off(now), midstream)
                });
                // Off already: nothing new.
                match (off, midstream) {
                    (true, _) => {}
                    (false, true) => self.off(name, REFUSED_FOR, Why::Refused),
                    (false, false) => self.refused_at_start(name),
                }
            }
        }
    }

    /// The route to YouTube changed (DoH, proxy, VPN): what the clients' URLs did from the
    /// old route says nothing of the new one. A client off for SABR-only answers stays off:
    /// that's the client's, not the route's.
    pub(crate) fn route_changed(&self) {
        let mut clients = self.clients.lock_or_recover();
        clients.retain(|_, c| matches!(c.answers_off, Some((_, Why::NoUrl))));
        for c in clients.values_mut() {
            *c = Client {
                answers_off: c.answers_off,
                ..Client::default()
            };
        }
        drop(clients);
        self.issued.lock_or_recover().dropped.clear();
        self.verified.lock_or_recover().clear();
    }

    /// Writes the clients off for SABR-only answers, until when (unix seconds).
    fn save(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let _saving = self.saving.lock_or_recover();
        let (now, wall) = (Instant::now(), SystemTime::now());
        let saved: HashMap<String, u64> = self
            .clients
            .lock_or_recover()
            .iter()
            .filter_map(|(name, c)| match c.answers_off {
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
        let written = match file.parent() {
            Some(dir) => std::fs::create_dir_all(dir),
            None => Ok(()),
        }
        .and_then(|()| write_atomic(file, json.as_bytes()));
        if let Err(e) = written {
            log::warn!(
                "couldn't save the clients' health to {}: {e}",
                file.display()
            );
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
        if let Some(c) = clients.get_mut(name) {
            let now = Instant::now();
            if let Some((until, _)) = c.answers_off.as_mut() {
                *until = now;
            }
            if let Some(until) = c.urls_off.as_mut() {
                *until = now;
            }
        }
    }

    /// For tests: `name`'s URLs off for `time`, as after refused ones.
    #[cfg(test)]
    pub(crate) fn set_urls_off(&self, name: &str, time: Duration) {
        self.off(name, time, Why::Refused);
    }
}

/// The entries of `file` (`health.json`), if it's there and not too big.
fn read_saved(file: &std::path::Path) -> Vec<(String, u64)> {
    use std::io::Read;
    let mut text = String::new();
    let read =
        std::fs::File::open(file).and_then(|f| f.take(SAVED_MAX + 1).read_to_string(&mut text));
    if read.is_err() || text.len() as u64 > SAVED_MAX {
        return Vec::new();
    }
    parse_saved(&text)
}

/// `health.json`'s entries (client name, until when in unix seconds), leniently: an entry
/// whose name isn't a client's (`A-Z`, `0-9`, `_`) or whose value isn't a whole number of
/// seconds is skipped, and only the first `SAVED_CLIENTS` are taken.
fn parse_saved(text: &str) -> Vec<(String, u64)> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(text) else {
        return Vec::new();
    };
    map.into_iter()
        .filter(|(name, _)| client_name(name))
        .filter_map(|(name, until)| Some((name, until.as_u64()?)))
        .take(SAVED_CLIENTS)
        .collect()
}

/// Whether `name` looks like an InnerTube client's name, as a URL's `c=` has it.
fn client_name(name: &str) -> bool {
    (1..=NAME_MAX).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

fn hash(url: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests;
