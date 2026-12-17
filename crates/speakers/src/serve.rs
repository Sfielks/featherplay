//! The stream a speaker fetches: an HTTP/1.1 listener on the address that reaches it (not
//! every interface), under a path with a random token, that answers `GET` and `HEAD` for
//! that one path (its token compared in constant time). Each `GET` takes the mix over
//! (`listen`), so a renderer that probes and then connects again gets the sound on its
//! second connection. Dropped, it stops listening and closes every connection it serves.

use std::convert::Infallible;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpListener as StdListener, UdpSocket};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use hyper::body::{Body, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::{JoinHandle, JoinSet};

use crate::soap::{FEATURES, Format};

/// Connections served at once: a renderer uses one or two.
const MAX_CONNECTIONS: usize = 4;
/// How long a client has to send a request's head.
const HEAD_TIMEOUT: Duration = Duration::from_secs(5);
/// The largest request head read: hyper's smallest buffer.
const MAX_HEAD: usize = 8 * 1024;

/// Gives a new listener of the mix: chunks of 16-bit little-endian stereo PCM at 44.1 kHz.
pub type Listen = Arc<dyn Fn() -> mpsc::Receiver<Bytes> + Send + Sync>;

/// The running stream. Dropping it stops the listener and ends its connections.
pub struct StreamServer {
    url: String,
    shared: Arc<Shared>,
    task: JoinHandle<()>,
}

impl StreamServer {
    /// Listens on the address of this PC that reaches `speaker`, on a free port, and serves
    /// the mix in `format` there. Must be called within a tokio runtime.
    pub fn start(speaker: IpAddr, format: Format, listen: Listen) -> io::Result<StreamServer> {
        let local = local_address_towards(speaker)?;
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
        });
        let task = tokio::spawn(accept(listener, Arc::clone(&shared)));
        Ok(StreamServer { url, shared, task })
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
}

/// The address of this PC that the system routes to `to` from: a UDP socket "connected"
/// there (which sends nothing) is bound to it.
fn local_address_towards(to: IpAddr) -> io::Result<IpAddr> {
    let any: SocketAddr = match to {
        IpAddr::V4(_) => "0.0.0.0:0".parse().expect("an address"),
        IpAddr::V6(_) => "[::]:0".parse().expect("an address"),
    };
    let probe = UdpSocket::bind(any)?;
    probe.connect(SocketAddr::new(to, 1900))?;
    Ok(probe.local_addr()?.ip())
}

/// 16 bytes from the system's CSPRNG, as 32 hex digits.
fn token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Takes connections until aborted; the connections are this task's own (`JoinSet`), so
/// aborting it ends them too.
async fn accept(listener: TcpListener, shared: Arc<Shared>) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut connections = JoinSet::new();
    loop {
        // Reaps the finished ones, so the set holds only open connections.
        while connections.try_join_next().is_some() {}
        let stream = match listener.accept().await {
            Ok((stream, from)) => {
                log::info!("speakers: stream connection from {}", from.ip());
                stream
            }
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(slot) = Arc::clone(&slots).try_acquire_owned() else {
            continue;
        };
        let shared = Arc::clone(&shared);
        connections.spawn(async move {
            let _slot = slot;
            let service = service_fn(move |req| {
                let reply = answer(&req, &shared);
                async move { Ok::<_, Infallible>(reply) }
            });
            let _ = http1::Builder::new()
                .keep_alive(false)
                .auto_date_header(false)
                .timer(TokioTimer::new())
                .header_read_timeout(HEAD_TIMEOUT)
                .max_buf_size(MAX_HEAD)
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

/// The answer to one request: the stream for its path, 404 for any other, 405 for any
/// method but `GET` and `HEAD`.
fn answer(req: &Request<Incoming>, shared: &Shared) -> Response<Pcm> {
    let status = |code: StatusCode| {
        let mut r = Response::new(Pcm::Empty);
        *r.status_mut() = code;
        r
    };
    if !same(req.uri().path().as_bytes(), shared.path.as_bytes()) {
        return status(StatusCode::NOT_FOUND);
    }
    let head = match *req.method() {
        Method::HEAD => true,
        Method::GET => false,
        _ => return status(StatusCode::METHOD_NOT_ALLOWED),
    };
    let format = shared.format;
    let features = match format {
        Format::Wav => FEATURES.to_owned(),
        Format::L16 => format!("DLNA.ORG_PN=LPCM;{FEATURES}"),
    };
    let body = if head {
        Pcm::Empty
    } else {
        shared.fetches.fetch_add(1, Ordering::Relaxed);
        Pcm::Live {
            header: (format == Format::Wav).then(wav_header),
            chunks: (shared.listen)(),
            big_endian: format == Format::L16,
        }
    };
    let mut r = Response::new(body);
    let h = r.headers_mut();
    h.insert("content-type", format.mime().parse().expect("a header"));
    h.insert("cache-control", "no-cache".parse().expect("a header"));
    h.insert("accept-ranges", "none".parse().expect("a header"));
    h.insert(
        "transfermode.dlna.org",
        "Streaming".parse().expect("a header"),
    );
    h.insert(
        "contentfeatures.dlna.org",
        features.parse().expect("a header"),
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
fn wav_header() -> Bytes {
    const RATE: u32 = 44_100;
    const CHANNELS: u16 = 2;
    const BITS: u16 = 16;
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&u32::MAX.to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    // PCM.
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&CHANNELS.to_le_bytes());
    h.extend_from_slice(&RATE.to_le_bytes());
    h.extend_from_slice(&(RATE * u32::from(CHANNELS) * u32::from(BITS) / 8).to_le_bytes());
    h.extend_from_slice(&(CHANNELS * BITS / 8).to_le_bytes());
    h.extend_from_slice(&BITS.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&(u32::MAX - 36).to_le_bytes());
    Bytes::from(h)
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
            } => {
                if let Some(h) = header.take() {
                    return Poll::Ready(Some(Ok(Frame::data(h))));
                }
                chunks.poll_recv(cx).map(|chunk| {
                    chunk.map(|c| Ok(Frame::data(if *big_endian { swap_bytes(&c) } else { c })))
                })
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        matches!(self, Pcm::Empty)
    }
}

/// 16-bit samples with their bytes swapped: little-endian to big-endian.
fn swap_bytes(le: &[u8]) -> Bytes {
    let mut out = Vec::with_capacity(le.len());
    for [a, b] in le.as_chunks::<2>().0 {
        out.extend_from_slice(&[*b, *a]);
    }
    Bytes::from(out)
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
        assert_eq!(&swap_bytes(&[1, 2, 3, 4])[..], &[2, 1, 4, 3]);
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
