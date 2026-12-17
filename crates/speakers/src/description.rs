//! A renderer's device description (UPnP Device Architecture 1.1, section 2.3): its name,
//! its unique name and where its services take their SOAP requests. The XML comes from a
//! device on the network, so it is outside input: anything missing or odd makes it `None`,
//! never a panic, and every control URL must stay on the host the description came from.

use reqwest::Url;
use roxmltree::{Document, Node};

/// The longest name shown, in characters.
const MAX_NAME: usize = 64;

/// A service a renderer offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    /// Its type, such as `urn:schemas-upnp-org:service:AVTransport:1`: SOAP requests name it.
    pub kind: String,
    /// Where its SOAP requests go: an absolute `http://` URL.
    pub control: String,
}

/// What featherplay needs of a renderer's description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    /// The name its owner gave it, for the list (`friendlyName`).
    pub name: String,
    /// Its unique device name (`UDN`), which stays the same across restarts.
    pub udn: String,
    /// Playback: set the stream, play, stop, the transport's state.
    pub transport: Service,
    /// The volume, if it has one.
    pub rendering: Option<Service>,
    /// What it plays (`GetProtocolInfo`), if it says.
    pub connection: Option<Service>,
}

/// Reads the description fetched from `location`. The device is the first, at any depth,
/// that has an AVTransport service: a TV's root device may hold its renderer as an embedded
/// device.
pub fn parse(xml: &str, location: &str) -> Option<Description> {
    let doc = Document::parse(xml).ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "root" {
        return None;
    }
    let location = Url::parse(location).ok()?;
    // UPnP 1.0's URLBase, if given, is what relative URLs are relative to.
    let base = child(root, "URLBase")
        .and_then(|n| n.text())
        .and_then(|t| Url::parse(t.trim()).ok())
        .filter(|b| same_host(b, &location))
        .unwrap_or_else(|| location.clone());
    root.descendants()
        .filter(|n| n.has_tag_name_local("device"))
        .find_map(|device| read_device(device, &base, &location))
}

fn read_device(device: Node, base: &Url, location: &Url) -> Option<Description> {
    let services: Vec<Service> = child(device, "serviceList")?
        .children()
        .filter(|n| n.has_tag_name_local("service"))
        .filter_map(|s| {
            let kind = text(s, "serviceType")?;
            let control = base.join(&text(s, "controlURL")?).ok()?;
            (control.scheme() == "http" && same_host(&control, location)).then(|| Service {
                kind,
                control: control.to_string(),
            })
        })
        .collect();
    let find = |name: &str| {
        services
            .iter()
            .find(|s| {
                s.kind
                    .strip_prefix("urn:schemas-upnp-org:service:")
                    .and_then(|rest| rest.strip_prefix(name))
                    .and_then(|rest| rest.strip_prefix(':'))
                    .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
            })
            .cloned()
    };
    let transport = find("AVTransport")?;
    let udn = text(device, "UDN").unwrap_or_else(|| location.to_string());
    let name = text(device, "friendlyName")
        .map(|n| clean_name(&n))
        .filter(|n| !n.is_empty())
        .or_else(|| text(device, "modelName").map(|n| clean_name(&n)))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| location.host_str().unwrap_or("Speaker").to_owned());
    Some(Description {
        name,
        udn,
        transport,
        rendering: find("RenderingControl"),
        connection: find("ConnectionManager"),
    })
}

/// A name as the list shows it: no control, bidi/format or private-use characters, spaces
/// joined, `MAX_NAME` at most.
fn clean_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_NAME * 4));
    let mut chars = 0usize;
    let mut pending_space = false;
    for c in raw.chars() {
        if c.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if hidden(c) {
            continue;
        }
        if pending_space {
            if chars + 1 >= MAX_NAME {
                break;
            }
            out.push(' ');
            chars += 1;
            pending_space = false;
        }
        if chars >= MAX_NAME {
            break;
        }
        out.push(c);
        chars += 1;
    }
    out
}

/// Unicode's control, format (including bidi overrides/isolates and zero-width) and
/// private-use characters (categories Cc, Cf, Co).
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{AD}'
                | '\u{600}'..='\u{605}'
                | '\u{61C}'
                | '\u{6DD}'
                | '\u{70F}'
                | '\u{890}'..='\u{891}'
                | '\u{8E2}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206F}'
                | '\u{FEFF}'
                | '\u{FFF9}'..='\u{FFFB}'
                | '\u{110BD}'
                | '\u{110CD}'
                | '\u{13430}'..='\u{1343F}'
                | '\u{1BCA0}'..='\u{1BCA3}'
                | '\u{1D173}'..='\u{1D17A}'
                | '\u{E0001}'
                | '\u{E0020}'..='\u{E007F}'
                | '\u{E000}'..='\u{F8FF}'
                | '\u{F0000}'..='\u{10FFFF}'
        )
}

fn same_host(a: &Url, b: &Url) -> bool {
    a.host_str().is_some() && a.host_str() == b.host_str()
}

trait LocalName {
    fn has_tag_name_local(&self, name: &str) -> bool;
}

impl LocalName for Node<'_, '_> {
    fn has_tag_name_local(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.has_tag_name_local(name))
}

/// A child's trimmed text, if it has any.
fn text(node: Node, name: &str) -> Option<String> {
    let t = child(node, name)?.text()?.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCATION: &str = "http://192.168.1.20:49494/description.xml";

    /// gmediarender's description, trimmed.
    const GMEDIARENDER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<root xmlns="urn:schemas-upnp-org:device-1-0">
  <specVersion><major>1</major><minor>0</minor></specVersion>
  <device>
    <deviceType>urn:schemas-upnp-org:device:MediaRenderer:1</deviceType>
    <friendlyName>Kitchen
      speaker</friendlyName>
    <manufacturer>gmrender-resurrect</manufacturer>
    <modelName>gmediarender</modelName>
    <UDN>uuid:2b3c-4d5e</UDN>
    <serviceList>
      <service>
        <serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType>
        <serviceId>urn:upnp-org:serviceId:ConnectionManager</serviceId>
        <SCPDURL>/upnp/renderconnmgrSCPD.xml</SCPDURL>
        <controlURL>/upnp/control/renderconnmgr1</controlURL>
        <eventSubURL>/upnp/event/renderconnmgr1</eventSubURL>
      </service>
      <service>
        <serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType>
        <serviceId>urn:upnp-org:serviceId:AVTransport</serviceId>
        <SCPDURL>/upnp/rendertransportSCPD.xml</SCPDURL>
        <controlURL>/upnp/control/rendertransport1</controlURL>
        <eventSubURL>/upnp/event/rendertransport1</eventSubURL>
      </service>
      <service>
        <serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType>
        <serviceId>urn:upnp-org:serviceId:RenderingControl</serviceId>
        <SCPDURL>/upnp/rendercontrolSCPD.xml</SCPDURL>
        <controlURL>/upnp/control/rendercontrol1</controlURL>
        <eventSubURL>/upnp/event/rendercontrol1</eventSubURL>
      </service>
    </serviceList>
  </device>
</root>"#;

    #[test]
    fn a_renderer_gives_its_name_and_services() {
        let d = parse(GMEDIARENDER, LOCATION).expect("a renderer");
        assert_eq!(d.name, "Kitchen speaker");
        assert_eq!(d.udn, "uuid:2b3c-4d5e");
        assert_eq!(
            d.transport,
            Service {
                kind: "urn:schemas-upnp-org:service:AVTransport:1".into(),
                control: "http://192.168.1.20:49494/upnp/control/rendertransport1".into(),
            }
        );
        assert_eq!(
            d.rendering.map(|s| s.control).as_deref(),
            Some("http://192.168.1.20:49494/upnp/control/rendercontrol1")
        );
        assert!(d.connection.is_some());
    }

    #[test]
    fn an_embedded_renderer_and_url_base_are_found() {
        let xml = r#"<root xmlns="urn:schemas-upnp-org:device-1-0">
          <URLBase>http://192.168.1.20:8080/dmr/</URLBase>
          <device><friendlyName>TV</friendlyName><UDN>uuid:root</UDN>
            <deviceList><device><friendlyName>TV renderer</friendlyName><UDN>uuid:dmr</UDN>
              <serviceList><service>
                <serviceType>urn:schemas-upnp-org:service:AVTransport:2</serviceType>
                <controlURL>avt/control</controlURL>
              </service></serviceList>
            </device></deviceList>
          </device></root>"#;
        let d = parse(xml, LOCATION).expect("a renderer");
        assert_eq!(d.name, "TV renderer");
        assert_eq!(d.udn, "uuid:dmr");
        assert_eq!(
            d.transport.control,
            "http://192.168.1.20:8080/dmr/avt/control"
        );
        assert_eq!(d.rendering, None);
    }

    #[test]
    fn control_urls_on_another_host_are_refused() {
        let xml = GMEDIARENDER.replace(
            "/upnp/control/rendertransport1",
            "http://203.0.113.9/upnp/control/rendertransport1",
        );
        assert_eq!(parse(&xml, LOCATION), None, "no AVTransport left");
        let base = GMEDIARENDER.replace(
            "<specVersion>",
            "<URLBase>http://203.0.113.9/</URLBase><specVersion>",
        );
        assert_eq!(
            parse(&base, LOCATION)
                .map(|d| d.transport.control)
                .as_deref(),
            Some("http://192.168.1.20:49494/upnp/control/rendertransport1"),
            "a URLBase on another host is ignored"
        );
    }

    #[test]
    fn a_device_without_transport_is_not_a_renderer() {
        let xml = GMEDIARENDER.replace("AVTransport:1", "Other:1");
        assert_eq!(parse(&xml, LOCATION), None);
        assert_eq!(parse("<html/>", LOCATION), None);
        assert_eq!(parse("not xml", LOCATION), None);
    }

    #[test]
    fn service_types_with_non_numeric_versions_are_refused() {
        for bad in [
            "AVTransport:",
            "AVTransport:1\" xmlns:x=\"y",
            "AVTransport:1><evil/>",
            "AVTransport:one",
        ] {
            let xml = GMEDIARENDER.replace("AVTransport:1", bad);
            assert_eq!(
                parse(&xml, LOCATION),
                None,
                "accepted bad serviceType {bad}"
            );
        }
    }

    #[test]
    fn names_are_cleaned_and_cut() {
        assert_eq!(clean_name("  a\u{7}\tb  "), "a b");
        assert_eq!(
            clean_name("\u{202E}Living\u{200B} \u{2066}room\u{2069}\u{200F}"),
            "Living room"
        );
        assert_eq!(clean_name("\u{202E}\u{2066}\u{200E}"), "");
        assert_eq!(clean_name(&"x".repeat(200)).len(), MAX_NAME);
        // Truncating right before a space leaves no trailing space.
        let at_edge = format!("{} y", "x".repeat(MAX_NAME - 1));
        assert_eq!(clean_name(&at_edge), "x".repeat(MAX_NAME - 1));
    }

    proptest::proptest! {
        #[test]
        fn any_text_parses_without_panicking(xml in ".{0,400}") {
            let _ = parse(&xml, LOCATION);
        }

        /// A description with any name and any control paths: the name comes back cleaned,
        /// and every control URL stays on the description's host.
        #[test]
        fn any_renderer_reads_back(
            name in "[^<>&]{0,100}",
            path in "/?[a-zA-Z0-9_./-]{0,30}",
            version in 1u8..4,
        ) {
            let xml = format!(
                "<root><device><friendlyName>{name}</friendlyName><UDN>uuid:x</UDN><serviceList>\
                 <service><serviceType>urn:schemas-upnp-org:service:AVTransport:{version}</serviceType>\
                 <controlURL>{path}</controlURL></service></serviceList></device></root>"
            );
            if let Some(d) = parse(&xml, LOCATION) {
                proptest::prop_assert!(d.name.chars().count() <= MAX_NAME);
                proptest::prop_assert!(!d.name.chars().any(hidden));
                proptest::prop_assert!(d.transport.control.starts_with("http://192.168.1.20"));
            }
        }

        /// Cleaning any name is idempotent and strips every control, bidi and format character.
        #[test]
        fn clean_name_is_idempotent_and_strips_hidden(
            raw in "(\\PC|[\u{0}-\u{1F}\u{AD}\u{61C}\u{200B}-\u{200F}\u{202A}-\u{202E}\u{2066}-\u{2069}\u{FEFF}\u{E000} \t\n]){0,100}"
        ) {
            let cleaned = clean_name(&raw);
            proptest::prop_assert!(cleaned.chars().count() <= MAX_NAME);
            proptest::prop_assert!(!cleaned.chars().any(hidden));
            proptest::prop_assert_eq!(cleaned.trim(), cleaned.as_str());
            proptest::prop_assert!(!cleaned.contains("  "));
            proptest::prop_assert_eq!(clean_name(&cleaned), cleaned);
        }
    }
}
