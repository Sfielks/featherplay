//! The stream a speaker fetches: an HTTP/1.1 listener on the address that reaches it (not
//! every interface), under a path with a random token, that answers `GET` and `HEAD` for
//! that one path (its token compared in constant time). Handshake / wrong-path connections
//! are bounded separately (per peer IP and, but for the speaker's own, globally, and dropped
//! after `HEAD_TIMEOUT`) so they can never consume the stream slots (`MAX_STREAMS`). Dropped,
//! it stops listening and closes every connection it serves.
//!
//! A `GET` takes the mix over from the one before (`listen`), so a renderer that probes and
//! then connects again gets the sound on its second connection. Any device on the network can
//! ask the speaker for the URL, so who may take it over depends on where it asks from
//! (`Turns`): the address the speaker was found at always may. Another one, as a speaker with
//! two network cards or a group's leader may fetch from, gets it when nobody else has it: it
//! waits up to `TURN` for that, then gets a 503 to try again on.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpListener as StdListener, UdpSocket};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use hyper::body::{Body, Frame, Incoming};
use hyper::header::HeaderValue;
use hyper::http::request::Parts;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::task::{JoinHandle, JoinSet};

use crate::soap::Format;

/// Authenticated streams open at once, for the speaker's address and for all others: a
/// renderer uses one or two.
const MAX_STREAMS: usize = 4;
/// Unauthenticated / handshake connections allowed at once across all LAN peers but the
/// speaker's address.
const MAX_PENDING: usize = 32;
/// Unauthenticated / handshake connections allowed at once from any single peer IP.
const MAX_PENDING_PER_IP: usize = 4;
/// How long a client has to send a request's head and finish a non-streaming exchange.
const HEAD_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a fetch from another address than the speaker's waits for the stream to be free;
/// within `HEAD_TIMEOUT`.
const TURN: Duration = Duration::from_secs(2);
/// The largest request head read: hyper's smallest buffer.
const MAX_HEAD: usize = 8 * 1024;

/// Gives a new listener of the mix: chunks of 16-bit little-endian stereo PCM at 44.1 kHz.
pub type Listen = Arc<dyn Fn() -> mpsc::Receiver<Bytes> + Send + Sync>;

/// The running stream. Dropping it stops the listener and ends its connections.
pub struct StreamServer {
    local: IpAddr,
    url: String,
    shared: Arc<Shared>,
    task: JoinHandle<()>,
}

impl StreamServer {
    /// Listens on the address of this PC that reaches `speaker`, on a free port, and serves
    /// the mix in `format` there. Must be called within a tokio runtime.
    pub fn start(speaker: IpAddr, format: Format, listen: Listen) -> io::Result<StreamServer> {
        Self::bind(local_address_towards(speaker)?, speaker, format, listen)
    }

    /// Before resuming, check whether this PC still reaches the speaker from the
    /// same address. A replacement needs a fresh SetAVTransportURI even if the old
    /// connection still looks open. The route probe sends no packets.
    pub fn refresh_route(&mut self, speaker: IpAddr) -> io::Result<bool> {
        let local = local_address_towards(speaker)?;
        if self.local == local {
            return Ok(false);
        }
        *self = Self::bind(
            local,
            speaker,
            self.format(),
            Arc::clone(&self.shared.listen),
        )?;
        Ok(true)
    }

    fn bind(
        local: IpAddr,
        speaker: IpAddr,
        format: Format,
        listen: Listen,
    ) -> io::Result<StreamServer> {
        let socket = StdListener::bind(SocketAddr::new(local, 0))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        let listener = TcpListener::from_std(socket)?;
        let path = format!("/{}/{}", token()?, format.file());
        let host = match local {
            IpAddr::V6(a) => format!("[{a}]"),
            IpAddr::V4(a) => a.to_string(),
        };
        let url = format!("http://{host}:{port}{path}");
        let shared = Arc::new(Shared {
            path,
            format,
            listen,
            fetches: AtomicU32::new(0),
            turns: Arc::new(Turns::new(speaker)),
        });
        let task = tokio::spawn(accept(
            async move || listener.accept().await,
            Arc::clone(&shared),
        ));
        Ok(StreamServer {
            local,
            url,
            shared,
            task,
        })
    }

    /// The stream's URL, for the speaker.
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn format(&self) -> Format {
        self.shared.format
    }

    /// How many times the stream has been fetched (a `GET` of its path). A speaker that says
    /// it plays but never fetches is most likely kept off this PC by a firewall.
    pub fn fetches(&self) -> u32 {
        self.shared.fetches.load(Ordering::Relaxed)
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Shared {
    path: String,
    format: Format,
    listen: Listen,
    fetches: AtomicU32,
    turns: Arc<Turns>,
}

/// Whose fetch has the mix, and who may take it over.
struct Turns {
    /// The address the speaker was found at.
    speaker: IpAddr,
    speaker_slots: Arc<Semaphore>,
    other_slots: Arc<Semaphore>,
    /// The last fetch's number, and its address while it has the mix.
    now: Mutex<(u64, Option<IpAddr>)>,
    /// The mix was let go.
    free: Notify,
}

/// A fetch's hold on the mix, until its connection closes or another takes the mix over.
struct Turn {
    turns: Arc<Turns>,
    no: u64,
    _slot: OwnedSemaphorePermit,
}

impl Turns {
    fn new(speaker: IpAddr) -> Turns {
        Turns {
            speaker: speaker.to_canonical(),
            speaker_slots: Arc::new(Semaphore::new(MAX_STREAMS)),
            other_slots: Arc::new(Semaphore::new(MAX_STREAMS)),
            now: Mutex::new((0, None)),
            free: Notify::new(),
        }
    }

    /// The mix for a fetch from `peer`, if it may have it now: the speaker's address always
    /// (while it has a slot), another only from itself or when nobody has it. `listen` runs
    /// under the lock, so the mix goes to the fetch whose turn it is.
    fn take(
        self: &Arc<Self>,
        peer: IpAddr,
        listen: &Listen,
    ) -> Option<(Turn, mpsc::Receiver<Bytes>)> {
        let mut now = self.now.lock().unwrap_or_else(|e| e.into_inner());
        let slots = if peer == self.speaker {
            &self.speaker_slots
        } else if now.1.is_none_or(|holder| holder == peer) {
            &self.other_slots
        } else {
            return None;
        };
        let slot = Arc::clone(slots).try_acquire_owned().ok()?;
        *now = (now.0 + 1, Some(peer));
        let turn = Turn {
            turns: Arc::clone(self),
            no: now.0,
            _slot: slot,
        };
        Some((turn, listen()))
    }

    /// `take`, waiting up to `TURN` for the mix to be free.
    async fn wait(
        self: &Arc<Self>,
        peer: IpAddr,
        listen: &Listen,
    ) -> Option<(Turn, mpsc::Receiver<Bytes>)> {
        let by = tokio::time::Instant::now() + TURN;
        loop {
            // Before the try, so a hold let go right after it still wakes this.
            let freed = self.free.notified();
            if let Some(taken) = self.take(peer, listen) {
                return Some(taken);
            }
            tokio::time::timeout_at(by, freed).await.ok()?;
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut now = self.turns.now.lock().unwrap_or_else(|e| e.into_inner());
        if now.0 == self.no {
            now.1 = None;
            drop(now);
            self.turns.free.notify_waiters();
        }
    }
}

/// Bounds in-flight unauthenticated / pre-stream connections per peer IP and, but for the
/// speaker's own, globally, so stalled sockets or wrong-path probes from other LAN hosts
/// cannot starve the speaker, however many there are.
struct PendingGate {
    speaker: IpAddr,
    state: Mutex<PendingState>,
}

#[derive(Default)]
struct PendingState {
    /// Those not from the speaker's address.
    others: usize,
    per_ip: HashMap<IpAddr, usize>,
}

struct PendingGuard {
    gate: Arc<PendingGate>,
    ip: IpAddr,
}

impl PendingGate {
    fn new(speaker: IpAddr) -> PendingGate {
        PendingGate {
            speaker,
            state: Mutex::default(),
        }
    }

    fn try_acquire(self: &Arc<Self>, ip: IpAddr) -> Option<PendingGuard> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let count = state.per_ip.get(&ip).copied().unwrap_or(0);
        let other = ip != self.speaker;
        if count >= MAX_PENDING_PER_IP || (other && state.others >= MAX_PENDING) {
            return None;
        }
        state.others += usize::from(other);
        state.per_ip.insert(ip, count + 1);
        Some(PendingGuard {
            gate: Arc::clone(self),
            ip,
        })
    }
}

impl Drop for PendingGuard {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.ip != self.gate.speaker {
            state.others = state.others.saturating_sub(1);
        }
        if let Some(count) = state.per_ip.get_mut(&self.ip) {
            if *count <= 1 {
                state.per_ip.remove(&self.ip);
            } else {
                *count -= 1;
            }
        }
    }
}

/// The address of this PC that the system routes to `to` from: a UDP socket "connected"
/// there (which sends nothing) is bound to it.
fn local_address_towards(to: IpAddr) -> io::Result<IpAddr> {
    let any = match to {
        IpAddr::V4(_) => SocketAddr::from(([0, 0, 0, 0], 0)),
        IpAddr::V6(_) => SocketAddr::from(([0u16; 8], 0)),
    };
    let probe = UdpSocket::bind(any)?;
    probe.connect(SocketAddr::new(to, 1900))?;
    Ok(probe.local_addr()?.ip())
}

/// 16 bytes from the system's CSPRNG, as 32 hex digits.
fn token() -> io::Result<String> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    Ok(out)
}

/// Takes connections until aborted; the connections are this task's own (`JoinSet`), so
/// aborting it ends them too.
async fn accept(
    mut next: impl AsyncFnMut() -> io::Result<(tokio::net::TcpStream, SocketAddr)>,
    shared: Arc<Shared>,
) {
    let pending_gate = Arc::new(PendingGate::new(shared.turns.speaker));
    let mut connections = JoinSet::new();
    loop {
        // Reaps the finished ones, so the set holds only open connections.
        while connections.try_join_next().is_some() {}
        let (stream, from) = match next().await {
            Ok(accepted) => accepted,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let peer = from.ip().to_canonical();
        let Some(pending) = pending_gate.try_acquire(peer) else {
            continue;
        };
        let shared = Arc::clone(&shared);
        connections.spawn(async move {
            let pending = Arc::new(Mutex::new(Some(pending)));
            let upgraded = Arc::new(AtomicBool::new(false));
            let service = {
                let pending = Arc::clone(&pending);
                let upgraded = Arc::clone(&upgraded);
                service_fn(move |req: Request<Incoming>| {
                    let (head, _) = req.into_parts();
                    let shared = Arc::clone(&shared);
                    let pending = Arc::clone(&pending);
                    let upgraded = Arc::clone(&upgraded);
                    async move {
                        Ok::<_, Infallible>(answer(&head, &shared, peer, &pending, &upgraded).await)
                    }
                })
            };
            let mut serve = std::pin::pin!(
                http1::Builder::new()
                    .keep_alive(false)
                    .auto_date_header(false)
                    .timer(TokioTimer::new())
                    .header_read_timeout(HEAD_TIMEOUT)
                    .max_buf_size(MAX_HEAD)
                    .serve_connection(TokioIo::new(stream), service)
            );
            tokio::select! {
                _ = &mut serve => {}
                _ = tokio::time::sleep(HEAD_TIMEOUT) => {
                    if upgraded.load(Ordering::Acquire) {
                        let _ = serve.await;
                    }
                }
            }
        });
    }
}

/// The answer to one request: the stream for its path, 404 for any other, 405 for any
/// method but `GET` and `HEAD`, 503 for a `GET` whose turn didn't come (`Turns`). Only an
/// authenticated `GET` upgrades from a pending slot to a stream slot.
async fn answer(
    req: &Parts,
    shared: &Shared,
    peer: IpAddr,
    pending: &Mutex<Option<PendingGuard>>,
    upgraded: &AtomicBool,
) -> Response<Pcm> {
    let status = |code: StatusCode| {
        let mut r = Response::new(Pcm::Empty);
        *r.status_mut() = code;
        r
    };
    if !same(req.uri.path().as_bytes(), shared.path.as_bytes()) {
        return status(StatusCode::NOT_FOUND);
    }
    let head = match req.method {
        Method::HEAD => true,
        Method::GET => false,
        _ => return status(StatusCode::METHOD_NOT_ALLOWED),
    };
    let format = shared.format;
    let body = if head {
        Pcm::Empty
    } else {
        let Some((turn, chunks)) = shared.turns.wait(peer, &shared.listen).await else {
            log::info!("speakers: stream busy");
            let mut busy = status(StatusCode::SERVICE_UNAVAILABLE);
            busy.headers_mut()
                .insert("retry-after", HeaderValue::from_static("2"));
            return busy;
        };
        // Authenticated stream: leave the pending pool and lift the handshake deadline.
        upgraded.store(true, Ordering::Release);
        drop(pending.lock().unwrap_or_else(|e| e.into_inner()).take());
        log::info!("speakers: stream connection");
        shared.fetches.fetch_add(1, Ordering::Relaxed);
        Pcm::Live {
            header: (format == Format::Wav).then(wav_header),
            chunks,
            big_endian: format == Format::L16,
            _turn: turn,
        }
    };
    let mut r = Response::new(body);
    let h = r.headers_mut();
    h.insert("content-type", HeaderValue::from_static(format.mime()));
    h.insert("cache-control", HeaderValue::from_static("no-cache"));
    h.insert("accept-ranges", HeaderValue::from_static("none"));
    h.insert(
        "transfermode.dlna.org",
        HeaderValue::from_static("Streaming"),
    );
    h.insert(
        "contentfeatures.dlna.org",
        HeaderValue::from_static(format.features_header()),
    );
    r
}

/// `a == b`, in a time that depends on their lengths only: the path's token can't be found
/// a byte at a time by timing the answers.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A WAV header for an endless stream: 16-bit stereo PCM at 44.1 kHz, its sizes the
/// largest there are, as no length is known.
const WAV_HEADER: [u8; 44] = {
    const RATE: u32 = 44_100;
    const CHANNELS: u16 = 2;
    const BITS: u16 = 16;
    const BYTE_RATE: [u8; 4] = (RATE * (CHANNELS as u32) * (BITS as u32) / 8).to_le_bytes();
    const ALIGN: [u8; 2] = (CHANNELS * BITS / 8).to_le_bytes();
    const MAX: [u8; 4] = u32::MAX.to_le_bytes();
    const DATA: [u8; 4] = (u32::MAX - 36).to_le_bytes();
    const CH: [u8; 2] = CHANNELS.to_le_bytes();
    const R: [u8; 4] = RATE.to_le_bytes();
    const B: [u8; 2] = BITS.to_le_bytes();
    [
        b'R',
        b'I',
        b'F',
        b'F',
        MAX[0],
        MAX[1],
        MAX[2],
        MAX[3],
        b'W',
        b'A',
        b'V',
        b'E',
        b'f',
        b'm',
        b't',
        b' ',
        16,
        0,
        0,
        0,
        1,
        0,
        CH[0],
        CH[1],
        R[0],
        R[1],
        R[2],
        R[3],
        BYTE_RATE[0],
        BYTE_RATE[1],
        BYTE_RATE[2],
        BYTE_RATE[3],
        ALIGN[0],
        ALIGN[1],
        B[0],
        B[1],
        b'd',
        b'a',
        b't',
        b'a',
        DATA[0],
        DATA[1],
        DATA[2],
        DATA[3],
    ]
};

fn wav_header() -> Bytes {
    Bytes::from_static(&WAV_HEADER)
}

/// A response's body: nothing, or the live mix.
enum Pcm {
    Empty,
    Live {
        /// The WAV header, until sent.
        header: Option<Bytes>,
        chunks: mpsc::Receiver<Bytes>,
        /// L16 is big-endian; the mix comes little-endian.
        big_endian: bool,
        /// Held until the live stream closes.
        _turn: Turn,
    },
}

impl Body for Pcm {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match self.get_mut() {
            Pcm::Empty => Poll::Ready(None),
            Pcm::Live {
                header,
                chunks,
                big_endian,
                ..
            } => {
                if let Some(h) = header.take() {
                    return Poll::Ready(Some(Ok(Frame::data(h))));
                }
                chunks.poll_recv(cx).map(|chunk| {
                    chunk.map(|c| Ok(Frame::data(if *big_endian { swap_bytes(c) } else { c })))
                })
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        matches!(self, Pcm::Empty)
    }
}

/// 16-bit samples with their bytes swapped: little-endian to big-endian. Swaps in place
/// when the chunk has a single owner (the normal case from `RemoteOut`).
fn swap_bytes(le: Bytes) -> Bytes {
    match le.try_into_mut() {
        Ok(mut buf) => {
            let even = buf.len() & !1;
            for pair in buf[..even].as_chunks_mut::<2>().0 {
                pair.swap(0, 1);
            }
            buf.truncate(even);
            buf.freeze()
        }
        Err(le) => {
            let mut out = Vec::with_capacity(le.len() & !1);
            for [a, b] in le.as_chunks::<2>().0 {
                out.extend_from_slice(&[*b, *a]);
            }
            Bytes::from(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    #[test]
    fn the_wav_header_describes_cd_audio() {
        let h = &wav_header();
        assert_eq!(h.len(), 44);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(&h[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([h[22], h[23]]), 2);
        assert_eq!(u32::from_le_bytes([h[24], h[25], h[26], h[27]]), 44_100);
        assert_eq!(u32::from_le_bytes([h[28], h[29], h[30], h[31]]), 176_400);
        assert_eq!(u16::from_le_bytes([h[34], h[35]]), 16);
        assert_eq!(&h[36..40], b"data");
    }

    #[test]
    fn l16_swaps_each_sample() {
        // Owned buffer (swapped in place) and static/shared buffer (copied).
        assert_eq!(
            &swap_bytes(Bytes::from(vec![1, 2, 3, 4]))[..],
            &[2, 1, 4, 3]
        );
        assert_eq!(
            &swap_bytes(Bytes::from_static(&[1, 2, 3, 4]))[..],
            &[2, 1, 4, 3]
        );
    }

    #[tokio::test]
    async fn resume_replaces_the_listener_only_when_the_route_changed() {
        let speaker = IpAddr::from([127, 0, 0, 1]);
        let listen: Listen = Arc::new(|| mpsc::channel(1).1);
        let mut server = StreamServer::start(speaker, Format::Wav, listen.clone()).unwrap();
        let url = server.url().to_owned();
        server.shared.fetches.store(1, Ordering::Relaxed);
        assert!(!server.refresh_route(speaker).unwrap());
        assert_eq!(server.url(), url);
        assert_eq!(server.fetches(), 1);

        // Simulate the address we had before sleep. Only bind real loopback sockets.
        server.local = [192, 0, 2, 1].into();
        assert!(server.refresh_route(speaker).unwrap());
        assert_ne!(server.url(), url);
        assert_eq!(server.local, speaker);
        assert_eq!(
            server.fetches(),
            0,
            "the old fetch can't satisfy a new deadline"
        );
        assert_eq!(server.format(), Format::Wav);
        assert!(Arc::ptr_eq(&server.shared.listen, &listen));
    }

    /// The server answers its path with the WAV header and the mix, and nothing else.
    #[test]
    fn the_stream_serves_its_path_only() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let (tx, rx) = mpsc::channel(4);
        let rx = std::sync::Mutex::new(Some(rx));
        let listen: Listen = Arc::new(move || {
            rx.lock()
                .unwrap()
                .take()
                .unwrap_or_else(|| mpsc::channel(1).1)
        });
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let server = rt
            .block_on(async { StreamServer::start(loopback, Format::Wav, listen) })
            .unwrap();
        let url = reqwest::Url::parse(server.url()).unwrap();
        assert_eq!(
            url.host_str(),
            Some("127.0.0.1"),
            "on the address towards the speaker"
        );
        let addr = format!("127.0.0.1:{}", url.port().unwrap());
        let get = |path: &str| {
            let mut s = std::net::TcpStream::connect(&addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            s
        };
        let mut wrong = String::new();
        get("/nope/stream.wav").read_to_string(&mut wrong).unwrap();
        assert!(wrong.starts_with("HTTP/1.1 404"), "{wrong}");
        assert_eq!(server.fetches(), 0);
        let mut s = get(url.path());
        tx.blocking_send(Bytes::from_static(&[7, 0, 8, 0])).unwrap();
        drop(tx);
        let mut got = Vec::new();
        s.read_to_end(&mut got).unwrap();
        let text = String::from_utf8_lossy(&got);
        assert!(text.starts_with("HTTP/1.1 200"), "{text}");
        assert!(
            text.to_ascii_lowercase()
                .contains("content-type: audio/wav")
        );
        assert!(text.contains("RIFF"), "the header");
        assert!(got.windows(4).any(|w| w == [7, 0, 8, 0]), "the mix");
        assert_eq!(server.fetches(), 1);
        drop(server);
    }

    #[test]
    fn paths_compare_whole() {
        assert!(same(b"/ab/stream.wav", b"/ab/stream.wav"));
        assert!(!same(b"/ab/stream.wav", b"/ac/stream.wav"));
        assert!(!same(b"/ab", b"/ab/stream.wav"));
        assert!(!same(b"", b"/"));
    }

    #[test]
    fn pending_gate_caps_one_peer_without_blocking_another() {
        let gate = Arc::new(PendingGate::new("192.168.1.20".parse().unwrap()));
        let peer_a: IpAddr = "192.168.1.50".parse().unwrap();
        let speaker_alt: IpAddr = "192.168.1.21".parse().unwrap();
        let held_a: Vec<_> = (0..MAX_PENDING_PER_IP)
            .map(|_| gate.try_acquire(peer_a).expect("up to per-IP cap"))
            .collect();
        assert!(
            gate.try_acquire(peer_a).is_none(),
            "one peer cannot exceed MAX_PENDING_PER_IP"
        );
        // Another peer (e.g. a speaker's second interface) still gets pending slots.
        let speaker_guard = gate
            .try_acquire(speaker_alt)
            .expect("another IP is unaffected");
        drop(speaker_guard);
        drop(held_a);
        let state = gate.state.lock().unwrap();
        assert_eq!(state.others, 0);
        assert!(state.per_ip.is_empty());
    }

    #[test]
    fn wrong_path_requests_do_not_consume_stream_slots() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listen: Listen = Arc::new(|| {
            let (tx, rx) = mpsc::channel(4);
            let _ = tx.try_send(Bytes::from_static(&[1, 2, 3, 4]));
            rx
        });
        let server = rt
            .block_on(async { StreamServer::start([127, 0, 0, 1].into(), Format::Wav, listen) })
            .unwrap();
        let url = reqwest::Url::parse(server.url()).unwrap();
        let addr = ("127.0.0.1", url.port().unwrap());

        // More than MAX_STREAMS wrong-path connections (kept open on the client side) must not
        // consume stream slots or block the real speaker.
        let mut held = Vec::new();
        for i in 0..(MAX_STREAMS + 2) {
            let mut s = std::net::TcpStream::connect(addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(s, "GET /wrong/{i} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut resp = String::new();
            s.read_to_string(&mut resp).unwrap();
            assert!(resp.starts_with("HTTP/1.1 404"), "{resp}");
            held.push(s);
        }
        assert_eq!(server.fetches(), 0);
        assert_eq!(
            server.shared.turns.speaker_slots.available_permits(),
            MAX_STREAMS,
            "wrong-path requests never took a stream slot"
        );

        let mut good = std::net::TcpStream::connect(addr).unwrap();
        good.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(good, "GET {} HTTP/1.1\r\nHost: x\r\n\r\n", url.path()).unwrap();
        let mut got = Vec::new();
        good.read_to_end(&mut got).unwrap();
        assert!(String::from_utf8_lossy(&got).starts_with("HTTP/1.1 200"));
        assert_eq!(server.fetches(), 1);
        drop(held);
        drop(server);
    }

    /// Neither silent connections nor a fetch from another address keep the stream from the
    /// speaker; a speaker that fetches from another address gets it once it's free.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_speaker_always_gets_the_stream_and_others_wait_their_turn() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpStream;

        let mix: Arc<Mutex<Option<mpsc::Sender<Bytes>>>> = Arc::default();
        let out = Arc::clone(&mix);
        let listen: Listen = Arc::new(move || {
            let (tx, rx) = mpsc::channel(4);
            *out.lock().unwrap() = Some(tx);
            rx
        });
        let server = StreamServer::start([127, 0, 0, 1].into(), Format::L16, listen).unwrap();
        let url = reqwest::Url::parse(server.url()).unwrap();
        #[cfg(not(target_os = "macos"))]
        let connect = async |last: u8| -> TcpStream {
            let to = SocketAddr::from(([127, 0, 0, 1], url.port().unwrap()));
            let socket = tokio::net::TcpSocket::new_v4().unwrap();
            socket.bind(([127, 0, 0, last], 0).into()).unwrap();
            socket.connect(to).await.unwrap()
        };
        // macOS assigns only 127.0.0.1 by default. Clients connect one at a time,
        // so supply each peer address in order alongside the real sockets.
        #[cfg(target_os = "macos")]
        let connect = {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let to = listener.local_addr().unwrap();
            let (send, mut peers) = mpsc::channel(1);
            let next = async move || {
                let (stream, mut from) = listener.accept().await?;
                from.set_ip(peers.recv().await.unwrap());
                Ok((stream, from))
            };
            tokio::spawn(accept(next, Arc::clone(&server.shared)));
            async move |last: u8| {
                send.send([127, 0, 0, last].into()).await.unwrap();
                TcpStream::connect(to).await.unwrap()
            }
        };
        let request = format!("GET {} HTTP/1.1\r\nHost: x\r\n\r\n", url.path());
        let fetch = async |last: u8| {
            let mut s = connect(last).await;
            let _ = s.write_all(request.as_bytes()).await;
            let mut head = [0u8; 12];
            let read = tokio::time::timeout(HEAD_TIMEOUT, s.read_exact(&mut head)).await;
            let read = read.expect("answered in time");
            (
                s,
                read.map(|_| String::from_utf8_lossy(&head[9..]).into_owned()),
            )
        };

        let mut silent = Vec::new();
        for last in 2..10 {
            for _ in 0..MAX_PENDING_PER_IP {
                silent.push(connect(last).await);
            }
        }
        assert_eq!(silent.len(), MAX_PENDING);
        let (mut speaker, status) = fetch(1).await;
        assert_eq!(status.expect("a place of its own"), "200");
        drop(silent);

        // Another address meanwhile: turned away, and the speaker keeps the mix.
        let refused = loop {
            if let (_, Ok(status)) = fetch(20).await {
                break status;
            }
        };
        assert_eq!(refused, "503");
        let tx = mix.lock().unwrap().clone().unwrap();
        tx.send(Bytes::from_static(b"\x01\xEE")).await.unwrap();
        let mut got = Vec::new();
        while !got.windows(2).any(|w| w == b"\xEE\x01") {
            let read = tokio::time::timeout(HEAD_TIMEOUT, speaker.read_buf(&mut got)).await;
            assert_ne!(
                read.expect("in time").unwrap(),
                0,
                "the speaker's stream ended"
            );
        }

        // It gets the stream once the speaker's fetch ends, and hands it back to the speaker.
        let let_go = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            drop(speaker);
        };
        let ((mut other, status), ()) = tokio::join!(fetch(20), let_go);
        assert_eq!(status.unwrap(), "200", "a little later");
        assert_eq!(fetch(1).await.1.unwrap(), "200");
        let mut rest = Vec::new();
        let ended = tokio::time::timeout(HEAD_TIMEOUT, other.read_to_end(&mut rest)).await;
        ended.expect("the other's stream ended").unwrap();
        assert_eq!(server.fetches(), 3);
    }

    /// Stopping the stream closes a speaker's open connection, though the mix's sender
    /// lives on (the engine holds it until its output moves back to a device).
    #[test]
    fn dropping_the_server_ends_open_connections() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let (tx, rx) = mpsc::channel(4);
        let rx = std::sync::Mutex::new(Some(rx));
        let listen: Listen = Arc::new(move || {
            rx.lock()
                .unwrap()
                .take()
                .unwrap_or_else(|| mpsc::channel(1).1)
        });
        let server = rt
            .block_on(async { StreamServer::start([127, 0, 0, 1].into(), Format::Wav, listen) })
            .unwrap();
        let url = reqwest::Url::parse(server.url()).unwrap();
        let mut s = std::net::TcpStream::connect(("127.0.0.1", url.port().unwrap())).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(s, "GET {} HTTP/1.1\r\nHost: x\r\n\r\n", url.path()).unwrap();
        let mut head = [0u8; 12];
        s.read_exact(&mut head).unwrap();
        assert_eq!(&head, b"HTTP/1.1 200");
        drop(server);
        let mut rest = Vec::new();
        s.read_to_end(&mut rest)
            .expect("the connection ends instead of hanging");
        drop(tx);
    }
}
