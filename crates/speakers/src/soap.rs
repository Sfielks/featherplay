//! The SOAP requests featherplay sends a renderer (UPnP AV: AVTransport, RenderingControl,
//! ConnectionManager) and what it reads from the answers. Built and read as text: each
//! request is one small envelope, each answer gives one or two values.

use roxmltree::Document;

/// How the stream is sent: the formats a renderer may take, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// A WAV header, then 16-bit little-endian PCM. Self-describing: a renderer that
    /// ignores the MIME type's parameters still plays it at the right rate.
    Wav,
    /// DLNA's LPCM: raw 16-bit big-endian PCM, its rate and channels in the MIME type.
    L16,
}

impl Format {
    pub fn mime(self) -> &'static str {
        match self {
            Format::Wav => "audio/wav",
            Format::L16 => "audio/L16;rate=44100;channels=2",
        }
    }

    /// The stream's file name in its URL; some renderers look at the extension.
    pub fn file(self) -> &'static str {
        match self {
            Format::Wav => "stream.wav",
            Format::L16 => "stream.pcm",
        }
    }

    /// The `contentfeatures.dlna.org` header value for the stream.
    pub fn features_header(self) -> &'static str {
        match self {
            Format::Wav => FEATURES,
            Format::L16 => L16_FEATURES,
        }
    }

    /// The `protocolInfo` the metadata and the stream's headers give: an HTTP stream that
    /// can't seek (`DLNA.ORG_OP=00`), in streaming mode, with no length.
    pub fn protocol_info(self) -> &'static str {
        match self {
            Format::Wav => WAV_PROTOCOL_INFO,
            Format::L16 => L16_PROTOCOL_INFO,
        }
    }

    /// The format to send to a renderer whose `GetProtocolInfo` sink list is `sink`: WAV
    /// unless the list names L16 but no WAV. With no list (it didn't say) WAV.
    pub fn pick(sink: Option<&str>) -> Format {
        let Some(sink) = sink else {
            return Format::Wav;
        };
        let mut has_l16 = false;
        for entry in sink.split(',') {
            let Some(mime) = entry.split(':').nth(2).map(str::trim) else {
                continue;
            };
            if starts_ignore_ascii_case(mime, "audio/wav")
                || starts_ignore_ascii_case(mime, "audio/x-wav")
            {
                return Format::Wav;
            }
            if starts_ignore_ascii_case(mime, "audio/l16") {
                has_l16 = true;
            }
        }
        if has_l16 { Format::L16 } else { Format::Wav }
    }
}

fn starts_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// DLNA's flags for a live stream: no seeking, streaming transfer mode, DLNA 1.5.
pub const FEATURES: &str =
    "DLNA.ORG_OP=00;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const L16_FEATURES: &str =
    "DLNA.ORG_PN=LPCM;DLNA.ORG_OP=00;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const WAV_PROTOCOL_INFO: &str = "http-get:*:audio/wav:DLNA.ORG_OP=00;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const L16_PROTOCOL_INFO: &str = "http-get:*:audio/L16;rate=44100;channels=2:DLNA.ORG_PN=LPCM;DLNA.ORG_OP=00;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";

/// A request: the `SOAPACTION` header and the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub action: String,
    pub body: String,
}

/// `action` of `service` (its full type) with these arguments, in order. Values are
/// escaped here.
pub fn request(service: &str, action: &str, args: &[(&str, &str)]) -> Request {
    let mut action_hdr = String::with_capacity(service.len() + action.len() + 3);
    action_hdr.push('"');
    action_hdr.push_str(service);
    action_hdr.push('#');
    action_hdr.push_str(action);
    action_hdr.push('"');

    const PREFIX: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:";
    const SUFFIX: &str = "></s:Body></s:Envelope>";
    let args_len: usize = args.iter().map(|(n, v)| n.len() * 2 + v.len() + 5).sum();
    let mut body = String::with_capacity(
        PREFIX.len() + action.len() * 2 + service.len() + args_len + SUFFIX.len() + 20,
    );
    body.push_str(PREFIX);
    body.push_str(action);
    body.push_str(" xmlns:u=\"");
    push_escaped(&mut body, service);
    body.push_str("\">");
    for (name, value) in args {
        body.push('<');
        body.push_str(name);
        body.push('>');
        push_escaped(&mut body, value);
        body.push_str("</");
        body.push_str(name);
        body.push('>');
    }
    body.push_str("</u:");
    body.push_str(action);
    body.push_str(SUFFIX);
    Request {
        action: action_hdr,
        body,
    }
}

/// `SetAVTransportURI` for the stream at `url`, with metadata naming it.
pub fn set_uri(service: &str, url: &str, format: Format) -> Request {
    let meta = didl(url, format);
    request(
        service,
        "SetAVTransportURI",
        &[
            ("InstanceID", "0"),
            ("CurrentURI", url),
            ("CurrentURIMetaData", &meta),
        ],
    )
}

pub fn play(service: &str) -> Request {
    request(service, "Play", &[("InstanceID", "0"), ("Speed", "1")])
}

pub fn pause(service: &str) -> Request {
    request(service, "Pause", &[("InstanceID", "0")])
}

pub fn stop(service: &str) -> Request {
    request(service, "Stop", &[("InstanceID", "0")])
}

pub fn transport_info(service: &str) -> Request {
    request(service, "GetTransportInfo", &[("InstanceID", "0")])
}

/// `SetVolume` on the master channel, 0 to 100.
pub fn set_volume(service: &str, volume: u8) -> Request {
    let v = volume.min(100).to_string();
    request(
        service,
        "SetVolume",
        &[
            ("InstanceID", "0"),
            ("Channel", "Master"),
            ("DesiredVolume", &v),
        ],
    )
}

pub fn volume(service: &str) -> Request {
    request(
        service,
        "GetVolume",
        &[("InstanceID", "0"), ("Channel", "Master")],
    )
}

pub fn protocol_info(service: &str) -> Request {
    request(service, "GetProtocolInfo", &[])
}

/// The DIDL-Lite metadata for the stream: one music item, its resource the stream. The
/// title is the app's, as the stream goes on across songs.
pub fn didl(url: &str, format: Format) -> String {
    const HEAD: &str = "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
         <item id=\"featherplay\" parentID=\"0\" restricted=\"1\">\
         <dc:title>featherplay</dc:title>\
         <upnp:class>object.item.audioItem.musicTrack</upnp:class>\
         <res protocolInfo=\"";
    const TAIL: &str = "</res></item></DIDL-Lite>";
    let info = format.protocol_info();
    let mut out = String::with_capacity(HEAD.len() + info.len() + url.len() + TAIL.len() + 2);
    out.push_str(HEAD);
    push_escaped(&mut out, info);
    out.push_str("\">");
    push_escaped(&mut out, url);
    out.push_str(TAIL);
    out
}

/// What an answer says: the named value, or the fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Ok(Vec<(String, String)>),
    /// A SOAP fault: UPnP's error code and description, when given.
    Fault(Option<u32>, String),
}

impl Answer {
    /// The value of the argument `name` in an `Ok` answer.
    pub fn get(&self, name: &str) -> Option<&str> {
        match self {
            Answer::Ok(args) => args
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str()),
            Answer::Fault(..) => None,
        }
    }
}

/// Reads an answer's body: the arguments of the `...Response` element in the SOAP body,
/// or its fault. `None` when it is neither.
pub fn parse_answer(xml: &str) -> Option<Answer> {
    let doc = Document::parse(xml).ok()?;
    let body = doc
        .root_element()
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "Body")?;
    let reply = body.children().find(|n| n.is_element())?;
    if reply.tag_name().name() == "Fault" {
        let find = |name: &str| {
            reply
                .descendants()
                .find(|n| n.is_element() && n.tag_name().name() == name)
                .and_then(|n| n.text())
                .map(str::trim)
        };
        let code = find("errorCode").and_then(|c| c.parse().ok());
        let text = find("errorDescription")
            .or_else(|| find("faultstring"))
            .unwrap_or("")
            .chars()
            .take(200)
            .collect();
        return Some(Answer::Fault(code, text));
    }
    if !reply.tag_name().name().ends_with("Response") {
        return None;
    }
    Some(Answer::Ok(
        reply
            .children()
            .filter(|n| n.is_element())
            .map(|n| {
                let value = n.text().unwrap_or("").trim().to_owned();
                (n.tag_name().name().to_owned(), value)
            })
            .collect(),
    ))
}

/// Appends `text` escaped for XML content and attribute values into `out`.
fn push_escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AVT: &str = "urn:schemas-upnp-org:service:AVTransport:1";
    const RC: &str = "urn:schemas-upnp-org:service:RenderingControl:1";

    #[test]
    fn play_is_one_envelope_with_its_action() {
        let r = play(AVT);
        assert_eq!(
            r.action,
            "\"urn:schemas-upnp-org:service:AVTransport:1#Play\""
        );
        assert!(r.body.contains(
            "<u:Play xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\">\
             <InstanceID>0</InstanceID><Speed>1</Speed></u:Play>"
        ));
        assert!(Document::parse(&r.body).is_ok());
    }

    #[test]
    fn set_uri_carries_the_url_and_escaped_metadata() {
        let url = "http://192.168.1.5:50123/abcd/stream.wav";
        let r = set_uri(AVT, url, Format::Wav);
        let doc = Document::parse(&r.body).expect("XML");
        let value = |name: &str| {
            doc.descendants()
                .find(|n| n.tag_name().name() == name)
                .and_then(|n| n.text())
                .unwrap_or("")
                .to_owned()
        };
        assert_eq!(value("CurrentURI"), url);
        // The metadata is DIDL-Lite of its own, escaped inside the envelope.
        let meta = value("CurrentURIMetaData");
        let didl = Document::parse(&meta).expect("DIDL-Lite");
        let res = didl
            .descendants()
            .find(|n| n.tag_name().name() == "res")
            .expect("a resource");
        assert_eq!(res.text(), Some(url));
        assert_eq!(
            res.attribute("protocolInfo"),
            Some(
                "http-get:*:audio/wav:DLNA.ORG_OP=00;DLNA.ORG_CI=0;\
                 DLNA.ORG_FLAGS=01700000000000000000000000000000"
            )
        );
    }

    #[test]
    fn set_volume_is_clamped_to_100_on_the_master_channel() {
        let r = set_volume(RC, 250);
        assert!(
            r.body
                .contains("<Channel>Master</Channel><DesiredVolume>100</DesiredVolume>")
        );
        assert_eq!(r.action, format!("\"{RC}#SetVolume\""));
    }

    #[test]
    fn an_answer_gives_its_values() {
        let xml = r#"<?xml version="1.0"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body>
<u:GetTransportInfoResponse xmlns:u="urn:schemas-upnp-org:service:AVTransport:1">
<CurrentTransportState>PLAYING</CurrentTransportState>
<CurrentTransportStatus>OK</CurrentTransportStatus><CurrentSpeed>1</CurrentSpeed>
</u:GetTransportInfoResponse></s:Body></s:Envelope>"#;
        let a = parse_answer(xml).expect("an answer");
        assert_eq!(a.get("CurrentTransportState"), Some("PLAYING"));
        assert_eq!(a.get("Missing"), None);
    }

    #[test]
    fn a_fault_gives_its_code() {
        let xml = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body>
<s:Fault><faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail>
<UPnPError xmlns="urn:schemas-upnp-org:control-1-0"><errorCode>714</errorCode>
<errorDescription>Illegal MIME-type</errorDescription></UPnPError></detail></s:Fault>
</s:Body></s:Envelope>"#;
        assert_eq!(
            parse_answer(xml),
            Some(Answer::Fault(Some(714), "Illegal MIME-type".into()))
        );
        assert_eq!(parse_answer("<a/>"), None);
    }

    #[test]
    fn wav_goes_unless_only_l16_is_listed() {
        assert_eq!(Format::pick(None), Format::Wav);
        assert_eq!(
            Format::pick(Some(
                "http-get:*:audio/mpeg:*,http-get:*:audio/L16;rate=44100;channels=2:*"
            )),
            Format::L16
        );
        assert_eq!(
            Format::pick(Some("http-get:*:audio/L16:*,http-get:*:audio/x-wav:*")),
            Format::Wav
        );
        assert_eq!(Format::pick(Some("http-get:*:audio/mpeg:*")), Format::Wav);
        assert_eq!(Format::pick(Some("")), Format::Wav);
    }

    #[test]
    fn service_is_escaped_in_soap_xml() {
        let evil = "urn:x\" injected=\"1\"><evil/>&'";
        let r = request(evil, "Play", &[("InstanceID", "0")]);
        let doc = Document::parse(&r.body).expect("escaped service stays valid XML");
        let play = doc
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "Play")
            .expect("Play element");
        assert_eq!(play.tag_name().namespace(), Some(evil));
        assert_eq!(play.attribute("injected"), None);
        assert!(
            !doc.descendants().any(|n| n.tag_name().name() == "evil"),
            "no injected element"
        );
    }

    proptest::proptest! {
        #[test]
        fn any_text_reads_without_panicking(xml in ".{0,300}") {
            let _ = parse_answer(&xml);
        }

        /// Any service URI and argument value survive the envelope escaped: valid XML going
        /// out, the same namespace and text coming back.
        #[test]
        fn any_value_round_trips(
            service in "[\\PC&&[^ \t\r\n]]{1,60}",
            value in "\\PC{0,60}",
        ) {
            let r = request(&service, "SetAVTransportURI", &[("CurrentURI", &value)]);
            let doc = Document::parse(&r.body).expect("XML");
            let action = doc
                .descendants()
                .find(|n| n.is_element() && n.tag_name().name() == "SetAVTransportURI")
                .expect("action element");
            proptest::prop_assert_eq!(action.tag_name().namespace(), Some(service.as_str()));
            let got = doc
                .descendants()
                .find(|n| n.tag_name().name() == "CurrentURI")
                .map(|n| n.text().unwrap_or("").to_owned());
            proptest::prop_assert_eq!(got.as_deref(), Some(value.as_str()));
        }
    }
}
