//! Play on speakers: UPnP AV / DLNA media renderers on the local network (TVs, AV receivers,
//! network speakers, gmediarender) play featherplay's own mix.
//!
//! - **Finding them** (`discover`): one SSDP search for media renderers (`ssdp`), then each
//!   answer's device description (`description`). Only on request: the app searches while
//!   its Play on menu is open, and nothing listens or sends between searches.
//! - **The sound** (`StreamServer`): the app's mix after the master bus (equalizer,
//!   compressor, Skip silence and SponsorBlock's skips included), as an endless WAV stream
//!   (or DLNA's LPCM where a renderer lists only that) on an HTTP listener bound to the
//!   address that reaches the speaker, under a random path, only while playing on it.
//!   PCM rather than FLAC or MP3: no encoder in the exe and no CPU to encode, at 1.4 Mbit/s,
//!   which any home network carries. WAV first: LPCM is the format DLNA requires renderers
//!   to play, and a WAV header carries the rate and channels itself, so renderers that ignore
//!   the MIME type's parameters (as many do for `audio/L16`) still play it right.
//! - **Control** (`Renderer`): SOAP to its AVTransport (set the stream, play, pause, stop,
//!   the transport's state, which the app polls while playing to notice the speaker going
//!   away) and RenderingControl (the speaker's own volume).
//!
//! Every answer comes from a device on the network: only from private, link-local or
//! loopback addresses, never through a redirect, and read up to a size cap.
//!
//! `Kind` leaves room for a second sort of speaker (Google Cast); only DLNA is built.

mod description;
mod serve;
mod soap;
mod ssdp;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

pub use description::{Description, Service};
pub use serve::{Listen, StreamServer};
pub use soap::Format;

/// How long a request to a speaker may take: they answer on the LAN, within milliseconds.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);
/// The largest device description read.
const MAX_DESCRIPTION: usize = 256 * 1024;
/// The largest SOAP answer read: they hold a value or two.
const MAX_ANSWER: usize = 64 * 1024;

/// What sort of speaker it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A UPnP AV / DLNA media renderer.
    Dlna,
}

/// Why a request to a speaker failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// It didn't answer, or not over HTTP: it went away, or the network keeps us apart.
    Unreachable(String),
    /// It answered with a SOAP fault: UPnP's error code, when given, and its text.
    Refused(Option<u32>, String),
    /// It answered with something that isn't SOAP.
    Garbled,
    /// It has no such service (no volume control, for one).
    Unsupported,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unreachable(e) => write!(f, "unreachable: {e}"),
            Error::Refused(Some(code), text) => write!(f, "refused ({code}): {text}"),
            Error::Refused(None, text) => write!(f, "refused: {text}"),
            Error::Garbled => f.write_str("an answer that isn't SOAP"),
            Error::Unsupported => f.write_str("not supported by the speaker"),
        }
    }
}

/// A speaker found on the network. Cloning it shares it.
#[derive(Clone, Debug)]
pub struct Renderer {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    desc: Description,
    /// Where it answered from; the stream listens on the address that reaches it.
    addr: IpAddr,
    http: reqwest::Client,
}

impl Renderer {
    /// A renderer from its description and the address it answered from.
    pub fn new(desc: Description, addr: IpAddr, http: reqwest::Client) -> Renderer {
        Renderer {
            inner: Arc::new(Inner { desc, addr, http }),
        }
    }

    /// Its unique device name: the same across searches and restarts.
    pub fn id(&self) -> &str {
        &self.inner.desc.udn
    }

    pub fn name(&self) -> &str {
        &self.inner.desc.name
    }

    pub fn kind(&self) -> Kind {
        Kind::Dlna
    }

    pub fn addr(&self) -> IpAddr {
        self.inner.addr
    }

    /// The format to send it: what its `GetProtocolInfo` lists (`Format::pick`), WAV when it
    /// doesn't say.
    pub async fn format(&self) -> Format {
        let Some(cm) = &self.inner.desc.connection else {
            return Format::Wav;
        };
        let answer = self.call(cm, soap::protocol_info(&cm.kind)).await;
        Format::pick(answer.as_ref().ok().and_then(|a| a.get("Sink")))
    }

    /// Plays the stream at `url`: sets it as the transport's URI, then plays.
    pub async fn play(&self, url: &str, format: Format) -> Result<(), Error> {
        let avt = &self.inner.desc.transport;
        self.call(avt, soap::set_uri(&avt.kind, url, format))
            .await?;
        self.call(avt, soap::play(&avt.kind)).await?;
        Ok(())
    }

    /// Pauses it. It may keep the stream's connection open meanwhile, or drop it.
    pub async fn pause(&self) -> Result<(), Error> {
        let avt = &self.inner.desc.transport;
        self.call(avt, soap::pause(&avt.kind)).await.map(drop)
    }

    /// Plays again after `pause`: `Play` while it still holds the stream (`connected`, and
    /// paused or playing), else the stream at `url` set again, then `Play`, as a renderer
    /// that dropped the connection, or stopped, would play nothing on a bare `Play`. Also
    /// when it refuses the bare `Play`. `Ok(true)`: the stream was set again, so it is
    /// fetched anew.
    pub async fn resume(&self, url: &str, format: Format, connected: bool) -> Result<bool, Error> {
        let avt = &self.inner.desc.transport;
        let state = self.state().await?;
        if connected
            && matches!(
                state.as_str(),
                "PAUSED_PLAYBACK" | "PLAYING" | "TRANSITIONING"
            )
        {
            match self.call(avt, soap::play(&avt.kind)).await {
                Ok(_) => return Ok(false),
                Err(Error::Refused(..)) => {}
                Err(e) => return Err(e),
            }
        }
        self.play(url, format).await.map(|()| true)
    }

    pub async fn stop(&self) -> Result<(), Error> {
        let avt = &self.inner.desc.transport;
        self.call(avt, soap::stop(&avt.kind)).await.map(drop)
    }

    /// The transport's state (`CurrentTransportState`): `PLAYING`, `TRANSITIONING`,
    /// `STOPPED`, `PAUSED_PLAYBACK`, `NO_MEDIA_PRESENT`, …
    pub async fn state(&self) -> Result<String, Error> {
        let avt = &self.inner.desc.transport;
        let answer = self.call(avt, soap::transport_info(&avt.kind)).await?;
        answer
            .get("CurrentTransportState")
            .map(str::to_owned)
            .ok_or(Error::Garbled)
    }

    /// Its master volume, 0 to 100.
    pub async fn volume(&self) -> Result<u8, Error> {
        let rc = self
            .inner
            .desc
            .rendering
            .as_ref()
            .ok_or(Error::Unsupported)?;
        let answer = self.call(rc, soap::volume(&rc.kind)).await?;
        answer
            .get("CurrentVolume")
            .and_then(|v| v.parse::<u32>().ok())
            .map(|v| v.min(100) as u8)
            .ok_or(Error::Garbled)
    }

    pub async fn set_volume(&self, volume: u8) -> Result<(), Error> {
        let rc = self
            .inner
            .desc
            .rendering
            .as_ref()
            .ok_or(Error::Unsupported)?;
        self.call(rc, soap::set_volume(&rc.kind, volume))
            .await
            .map(drop)
    }

    async fn call(&self, service: &Service, req: soap::Request) -> Result<soap::Answer, Error> {
        let unreachable = |e: reqwest::Error| Error::Unreachable(e.without_url().to_string());
        let response = self
            .inner
            .http
            .post(&service.control)
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .header("SOAPACTION", req.action)
            .body(req.body)
            .send()
            .await
            .map_err(unreachable)?;
        let text = read_capped(response, MAX_ANSWER)
            .await
            .map_err(|e| e.map_or(Error::Garbled, unreachable))?;
        match soap::parse_answer(&text) {
            Some(soap::Answer::Fault(code, text)) => Err(Error::Refused(code, text)),
            Some(answer) => Ok(answer),
            None => Err(Error::Garbled),
        }
    }
}

/// The client for speakers: straight to them, never through a proxy, and never redirected
/// (a redirect could point anywhere, this PC included).
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .build()
        .unwrap_or_default()
}

/// Searches the network for media renderers (about 2.5 s) and reads their descriptions.
/// Each one once, by name. A description whose host isn't the address that answered, or
/// an answer from outside the local network, is passed over, so an answer can't send
/// featherplay to fetch from elsewhere.
pub async fn discover() -> Vec<Renderer> {
    let answers = match ssdp::search(ssdp::MEDIA_RENDERER).await {
        Ok(a) => a,
        Err(e) => {
            log::warn!("speakers: search failed: {e}");
            return Vec::new();
        }
    };
    let http = client();
    let fetches: Vec<_> = answers
        .into_iter()
        .filter(|(a, from)| on_lan(*from) && location_host(&a.location) == Some(*from))
        .map(|(a, from)| {
            let http = http.clone();
            tokio::spawn(async move {
                let xml = fetch_description(&http, &a.location).await?;
                let desc = description::parse(&xml, &a.location)?;
                Some(Renderer::new(desc, from, http))
            })
        })
        .collect();
    let mut found: Vec<Renderer> = Vec::new();
    for f in fetches {
        if let Ok(Some(r)) = f.await
            && !found.iter().any(|x| x.id() == r.id())
        {
            found.push(r);
        }
    }
    found.sort_by_key(|r| r.name().to_lowercase());
    log::info!("speakers: found {}", found.len());
    found
}

async fn fetch_description(http: &reqwest::Client, location: &str) -> Option<String> {
    let response = http.get(location).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    read_capped(response, MAX_DESCRIPTION).await.ok()
}

/// A response's body as text, if it is `max` bytes at most: read as it comes, so a device
/// that sends on and on is cut off at `max`. `Err(None)`: it was longer.
async fn read_capped(
    mut response: reqwest::Response,
    max: usize,
) -> Result<String, Option<reqwest::Error>> {
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err(None);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(Some)? {
        if body.len() + chunk.len() > max {
            return Err(None);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// An address on the local network: private, link-local or this PC's own. Speakers are
/// found there only.
fn on_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_loopback(),
        IpAddr::V6(a) => a.is_loopback() || a.is_unicast_link_local() || a.is_unique_local(),
    }
}

/// The IP address a `LOCATION` URL names, if it names one.
fn location_host(location: &str) -> Option<IpAddr> {
    let url = reqwest::Url::parse(location).ok()?;
    url.host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_names_its_address() {
        assert_eq!(
            location_host("http://192.168.1.20:49494/d.xml"),
            Some("192.168.1.20".parse().unwrap())
        );
        assert_eq!(location_host("http://speaker.local/d.xml"), None);
        assert_eq!(location_host("nonsense"), None);
    }

    #[test]
    fn only_local_addresses_are_on_the_lan() {
        for ip in [
            "192.168.1.20",
            "10.0.0.5",
            "172.31.82.190",
            "169.254.3.4",
            "127.0.0.1",
            "fe80::1",
            "fd00::5",
        ] {
            assert!(on_lan(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["203.0.113.9", "8.8.8.8", "100.64.0.1", "2001:db8::1"] {
            assert!(!on_lan(ip.parse().unwrap()), "{ip}");
        }
    }

    /// A tiny HTTP server on loopback that gives every connection `answer`, then closes.
    fn answering(answer: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for mut s in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let _ = s.write_all(&answer);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn a_redirect_is_not_followed() {
        let target = answering(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n<root/>".to_vec());
        let redirect = answering(
            format!("HTTP/1.1 302 Found\r\nLocation: {target}/d.xml\r\nContent-Length: 0\r\n\r\n")
                .into_bytes(),
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let got = rt.block_on(fetch_description(&client(), &format!("{redirect}/d.xml")));
        assert_eq!(got, None);
    }

    #[test]
    fn an_answer_past_the_cap_is_cut_off() {
        // No length given: read until the cap, then given up on.
        let mut answer = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
        answer.extend(std::iter::repeat_n(b'x', MAX_ANSWER + 1));
        let url = answering(answer);
        let short = answering(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let http = client();
            let long = http.get(&url).send().await.unwrap();
            assert!(matches!(read_capped(long, MAX_ANSWER).await, Err(None)));
            let short = http.get(&short).send().await.unwrap();
            assert_eq!(
                read_capped(short, MAX_ANSWER).await.ok().as_deref(),
                Some("ok")
            );
        });
    }
}

/// Against a real renderer on the network, by hand: `FEATHERPLAY_SPEAKER` names its
/// description's URL; without it the first one a search finds plays. Run with
/// `cargo nextest run -p featherplay-speakers --run-ignored only -E 'test(live)'`.
#[cfg(test)]
#[allow(clippy::print_stderr, reason = "a run by hand reports what it found")]
mod live {
    use std::sync::Mutex;

    use bytes::Bytes;
    use tokio::sync::mpsc;

    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "needs a renderer on the network"]
    async fn live_renderer_plays_a_tone() {
        let renderer = match std::env::var("FEATHERPLAY_SPEAKER") {
            Ok(location) => {
                let http = client();
                let xml = fetch_description(&http, &location)
                    .await
                    .expect("a description");
                let desc = description::parse(&xml, &location).expect("a renderer");
                let addr = location_host(&location).expect("an IP address");
                Renderer::new(desc, addr, http)
            }
            Err(_) => discover()
                .await
                .into_iter()
                .next()
                .expect("a renderer on the network"),
        };
        eprintln!("renderer {} at {}", renderer.name(), renderer.addr());
        let format = renderer.format().await;
        // A 440 Hz tone, a quarter of full scale, fed in real time as the engine's pump does.
        let (tx, rx) = mpsc::channel::<Bytes>(50);
        let rx = Mutex::new(Some(rx));
        let listen: Listen = Arc::new(move || {
            rx.lock()
                .unwrap()
                .take()
                .unwrap_or_else(|| mpsc::channel(1).1)
        });
        let server = StreamServer::start(renderer.addr(), format, listen).expect("a listener");
        let feed = tokio::spawn(async move {
            let mut n = 0u64;
            let mut tick = tokio::time::interval(Duration::from_millis(40));
            loop {
                tick.tick().await;
                let mut chunk = Vec::with_capacity(1764 * 4);
                for _ in 0..1764 {
                    let t = n as f64 / 44_100.0;
                    let s = ((t * 440.0 * std::f64::consts::TAU).sin() * 8000.0) as i16;
                    chunk.extend_from_slice(&s.to_le_bytes());
                    chunk.extend_from_slice(&s.to_le_bytes());
                    n += 1;
                }
                if tx.send(Bytes::from(chunk)).await.is_err() {
                    return n;
                }
            }
        });
        renderer.play(server.url(), format).await.expect("it plays");
        let mut playing = false;
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if renderer.state().await.as_deref() == Ok("PLAYING") {
                playing = true;
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(4)).await;
        let volume = renderer.volume().await;
        eprintln!("format {format:?}, playing {playing}, volume {volume:?}");
        renderer.stop().await.expect("it stops");
        drop(server);
        feed.abort();
        assert!(playing, "the renderer never said PLAYING");
        assert!(volume.is_ok(), "its volume: {volume:?}");
    }

    /// Pause and play again as the controller does: `Pause` and no more feeding, then
    /// `resume` after `FEATHERPLAY_PAUSE_SECS` (20 by default), which sets the stream
    /// again if the renderer let its connection go meanwhile.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "needs a renderer on the network"]
    async fn live_renderer_pauses_and_plays_again() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let renderer = discover()
            .await
            .into_iter()
            .next()
            .expect("a renderer on the network");
        let format = renderer.format().await;
        // As `RemoteOut`: each fetch gets a channel of its own, the feed the latest.
        let current: Arc<Mutex<Option<mpsc::Sender<Bytes>>>> = Arc::default();
        let listen: Listen = {
            let current = Arc::clone(&current);
            Arc::new(move || {
                let (tx, rx) = mpsc::channel(50);
                *current.lock().unwrap() = Some(tx);
                rx
            })
        };
        let feeding = Arc::new(AtomicBool::new(true));
        let server = StreamServer::start(renderer.addr(), format, listen).expect("a listener");
        let feed = {
            let (current, feeding) = (Arc::clone(&current), Arc::clone(&feeding));
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_millis(40));
                loop {
                    tick.tick().await;
                    let tx = current.lock().unwrap().clone();
                    if let Some(tx) = tx.filter(|_| feeding.load(Ordering::Relaxed)) {
                        let _ = tx.try_send(Bytes::from(vec![0u8; 1764 * 4]));
                    }
                }
            })
        };
        let playing = async || {
            for _ in 0..20 {
                tokio::time::sleep(Duration::from_millis(500)).await;
                if renderer.state().await.as_deref() == Ok("PLAYING") {
                    return true;
                }
            }
            false
        };
        renderer.play(server.url(), format).await.expect("it plays");
        assert!(playing().await, "the renderer never said PLAYING");
        tokio::time::sleep(Duration::from_secs(2)).await;
        renderer.pause().await.expect("it pauses");
        feeding.store(false, Ordering::Relaxed);
        let secs = std::env::var("FEATHERPLAY_PAUSE_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(20);
        tokio::time::sleep(Duration::from_secs(secs)).await;
        let paused = renderer.state().await;
        let connected = current
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|tx| !tx.is_closed());
        let fetches = server.fetches();
        let set_again = renderer
            .resume(server.url(), format, connected)
            .await
            .expect("it plays again");
        feeding.store(true, Ordering::Relaxed);
        let again = playing().await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let after = server.fetches();
        eprintln!(
            "after {secs} s paused: state {paused:?}, connected {connected}, set again {set_again}, \
             fetches {fetches} then {after}, playing again {again}"
        );
        renderer.stop().await.expect("it stops");
        drop(server);
        feed.abort();
        assert!(again, "the renderer didn't play again");
        assert!(!set_again || after > fetches, "set again but not fetched");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "needs a renderer on the network"]
    async fn live_search_finds_renderers() {
        let found = discover().await;
        let names: Vec<_> = found
            .iter()
            .map(|r| format!("{} at {}", r.name(), r.addr()))
            .collect();
        assert!(!found.is_empty(), "no renderer answered");
        eprintln!("found {names:?}");
    }
}
