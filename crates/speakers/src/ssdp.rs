//! SSDP's search (UPnP Device Architecture 1.1, section 1.3.2): one `M-SEARCH` for media
//! renderers sent to the multicast group from a port of our own, and the unicast answers
//! read back for a few seconds. Nothing is bound to port 1900 and nothing listens between
//! searches, so there is no traffic but the one a search makes.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::net::UdpSocket;

/// SSDP's multicast group and port.
const GROUP: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(239, 255, 255, 250)), 1900);
/// What the search asks for: devices that play media.
pub const MEDIA_RENDERER: &str = "urn:schemas-upnp-org:device:MediaRenderer:1";
/// The most seconds a device may wait before it answers (`MX`).
const MX: u64 = 2;
/// How often the search is sent: UDP may lose one.
const SENDS: u32 = 2;
/// The most devices one search takes: a home has a few; a device that answers again and
/// again under new names doesn't get a description fetched for each.
const MAX_ANSWERS: usize = 32;

/// The search, as the spec words it.
pub fn search_request(target: &str) -> String {
    format!(
        "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\n\
         MX: {MX}\r\nST: {target}\r\nUSER-AGENT: featherplay UPnP/1.1\r\n\r\n"
    )
}

/// One device's answer to a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// Where its device description is.
    pub location: String,
    /// Its unique name (`USN`), for telling answers apart.
    pub usn: String,
}

/// Reads an answer to a search: `HTTP/1.1 200 OK` and its headers, of which `LOCATION`
/// must be an `http://` URL. Anything else (a `NOTIFY`, another status, a broken packet)
/// is `None`.
pub fn parse_answer(packet: &[u8]) -> Option<Answer> {
    let text = std::str::from_utf8(packet).ok()?;
    let mut lines = text.split("\r\n").flat_map(|l| l.split('\n'));
    let status = lines.next()?;
    let mut words = status.split_whitespace();
    if !words.next()?.starts_with("HTTP/1.") || words.next()? != "200" {
        return None;
    }
    let (mut location, mut usn) = (None, None);
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.trim().eq_ignore_ascii_case("location") {
            location = Some(value);
        } else if name.trim().eq_ignore_ascii_case("usn") {
            usn = Some(value);
        }
    }
    let location = location?;
    if !location
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
    {
        return None;
    }
    Some(Answer {
        location: location.to_owned(),
        usn: usn.unwrap_or(location).to_owned(),
    })
}

/// Sends the search for `target` and gathers the answers for `MX` seconds and a half, each
/// device once, with the address it answered from.
pub async fn search(target: &str) -> std::io::Result<Vec<(Answer, IpAddr)>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
    socket.set_multicast_ttl_v4(2)?;
    let request = search_request(target);
    let mut found: Vec<(Answer, IpAddr)> = Vec::new();
    let end = tokio::time::Instant::now() + Duration::from_millis(MX * 1000 + 500);
    let mut buf = vec![0u8; 2048];
    let mut sent = 0;
    let mut next_send = tokio::time::Instant::now();
    loop {
        if sent < SENDS && tokio::time::Instant::now() >= next_send {
            socket.send_to(request.as_bytes(), GROUP).await?;
            sent += 1;
            next_send += Duration::from_millis(300);
        }
        let wake = if sent < SENDS {
            next_send.min(end)
        } else {
            end
        };
        match tokio::time::timeout_at(wake, socket.recv_from(&mut buf)).await {
            Ok(Ok((n, from))) => {
                if let Some(answer) = parse_answer(&buf[..n])
                    && found.len() < MAX_ANSWERS
                    && !found.iter().any(|(a, _)| a.usn == answer.usn)
                {
                    found.push((answer, from.ip()));
                }
            }
            // A port unreachable from an earlier send, on Windows: read on.
            Ok(Err(_)) => {}
            Err(_) if tokio::time::Instant::now() >= end => break,
            Err(_) => {}
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_names_the_group_and_the_target() {
        let r = search_request(MEDIA_RENDERER);
        assert!(r.starts_with("M-SEARCH * HTTP/1.1\r\n"));
        assert!(r.contains("\r\nMAN: \"ssdp:discover\"\r\n"));
        assert!(r.contains("\r\nST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n"));
        assert!(r.ends_with("\r\n\r\n"));
    }

    #[test]
    fn an_answer_gives_its_location_and_name() {
        let packet = b"HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nEXT:\r\n\
            location: http://192.168.1.20:49494/description.xml\r\nSERVER: Linux UPnP/1.0 x/1\r\n\
            ST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n\
            USN: uuid:1234::urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n";
        assert_eq!(
            parse_answer(packet),
            Some(Answer {
                location: "http://192.168.1.20:49494/description.xml".into(),
                usn: "uuid:1234::urn:schemas-upnp-org:device:MediaRenderer:1".into(),
            })
        );
    }

    #[test]
    fn other_packets_are_not_answers() {
        for p in [
            &b"NOTIFY * HTTP/1.1\r\nLOCATION: http://a/\r\n\r\n"[..],
            b"HTTP/1.1 404 Not Found\r\nLOCATION: http://a/\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nUSN: x\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nLOCATION: file:///etc/passwd\r\n\r\n",
            b"\xff\xfe",
            b"",
        ] {
            assert_eq!(parse_answer(p), None, "{:?}", String::from_utf8_lossy(p));
        }
    }

    proptest::proptest! {
        #[test]
        fn any_packet_reads_without_panicking(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..512)) {
            let _ = parse_answer(&bytes);
        }

        #[test]
        fn any_http_location_is_read_back(host in "[a-z0-9.]{1,20}", port in 1u16.., path in "[a-zA-Z0-9/._-]{0,40}") {
            let location = format!("http://{host}:{port}/{path}");
            let packet = format!("HTTP/1.1 200 OK\r\nLocation: {location}\r\n\r\n");
            let answer = parse_answer(packet.as_bytes()).expect("an answer");
            proptest::prop_assert_eq!(answer.location, location);
        }
    }
}
