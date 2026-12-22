//! WebSocket framing shared by the local API server and the Listen Together client.

use std::io;

use base64::Engine;
use sha1::{Digest, Sha1};
use tokio::io::{AsyncRead, AsyncReadExt};

pub(crate) const CONTINUATION: u8 = 0x0;
pub(crate) const TEXT: u8 = 0x1;
pub(crate) const BINARY: u8 = 0x2;
pub(crate) const CLOSE: u8 = 0x8;
pub(crate) const PING: u8 = 0x9;
pub(crate) const PONG: u8 = 0xA;

/// `Sec-WebSocket-Accept` for a client's key.
pub(crate) fn accept_key(key: &str) -> String {
    const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    let hash = Sha1::digest(format!("{key}{GUID}").as_bytes());
    base64::engine::general_purpose::STANDARD.encode(hash)
}

/// Start a final frame. The client appends a fresh mask before its encoded payload.
pub(crate) fn header(out: &mut Vec<u8>, opcode: u8, len: usize, masked: bool) {
    let flag = if masked { 0x80 } else { 0 };
    out.push(0x80 | opcode);
    match len {
        n @ 0..=125 => out.push(flag | n as u8),
        n @ 126..=0xFFFF => {
            out.push(flag | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(flag | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
}

/// A server frame: final, unmasked.
pub(crate) fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 10);
    header(&mut out, opcode, payload.len(), false);
    out.extend_from_slice(payload);
    out
}

#[derive(Debug, PartialEq)]
pub(crate) struct Frame {
    pub(crate) fin: bool,
    pub(crate) opcode: u8,
    pub(crate) payload: Vec<u8>,
}

pub(crate) enum Peer {
    Client,
    Server,
}

/// Check the peer's masking rule and the data limit before allocating the payload.
/// Control frames are always final and at most 125 bytes.
pub(crate) async fn read_frame<R: AsyncRead + Unpin>(
    rd: &mut R,
    peer: Peer,
    max_data: usize,
) -> io::Result<Frame> {
    let masked = matches!(peer, Peer::Client);
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let mut head = [0u8; 2];
    rd.read_exact(&mut head).await?;
    let (fin, opcode) = (head[0] & 0x80 != 0, head[0] & 0x0F);
    if head[0] & 0x70 != 0 {
        return Err(bad("reserved bits"));
    }
    if (head[1] & 0x80 != 0) != masked {
        return Err(bad(if masked {
            "an unmasked client frame"
        } else {
            "a masked server frame"
        }));
    }
    let len = match head[1] & 0x7F {
        126 => {
            let mut b = [0u8; 2];
            rd.read_exact(&mut b).await?;
            u64::from(u16::from_be_bytes(b))
        }
        127 => {
            let mut b = [0u8; 8];
            rd.read_exact(&mut b).await?;
            u64::from_be_bytes(b)
        }
        n => u64::from(n),
    };
    match opcode {
        CONTINUATION | TEXT | BINARY if len <= max_data as u64 => {}
        CLOSE | PING | PONG if len <= 125 && fin => {}
        _ => return Err(bad("a frame featherplay doesn't take")),
    }
    let mut mask = [0u8; 4];
    if masked {
        rd.read_exact(&mut mask).await?;
    }
    let mut payload = vec![0u8; len as usize];
    rd.read_exact(&mut payload).await?;
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Ok(Frame {
        fin,
        opcode,
        payload,
    })
}
