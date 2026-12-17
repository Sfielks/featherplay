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
//! - **Control** (`Renderer`): SOAP to its AVTransport (set the stream, play, stop, the
//!   transport's state, which the app polls while playing to notice the speaker going away)
//!   and RenderingControl (the speaker's own volume).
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
        let text = response.text().await.map_err(unreachable)?;
        match soap::parse_answer(&text) {
            Some(soap::Answer::Fault(code, text)) => Err(Error::Refused(code, text)),
            Some(answer) => Ok(answer),
            None => Err(Error::Garbled),
        }
    }
}

/// The client for speakers: straight to them, never through a proxy.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .unwrap_or_default()
}

/// Searches the network for media renderers (about 2.5 s) and reads their descriptions.
/// Each one once, by name. A description whose host isn't the address that answered is
/// passed over, so an answer can't send featherplay to fetch from elsewhere.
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
        .filter(|(a, from)| location_host(&a.location) == Some(*from))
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
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|n| n > MAX_DESCRIPTION as u64)
    {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    (bytes.len() <= MAX_DESCRIPTION).then(|| String::from_utf8_lossy(&bytes).into_owned())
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
