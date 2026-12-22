use featherplay_integrations::together::is_cover;

use super::Crop;

pub(super) fn request_url(url: &str, edge: u32, crop: Crop) -> Option<String> {
    // Account photos and some older channel art come from this exact CDN.
    // Room metadata is separately checked by the relay's stricter is_cover.
    let photo = url
        .strip_prefix("https://yt3.ggpht.com/")
        .is_some_and(|path| {
            !path.is_empty() && url.len() <= 400 && path.bytes().all(|b| b.is_ascii_graphic())
        });
    if !photo && !is_cover(url) {
        return None;
    }
    let (host, _) = url.strip_prefix("https://")?.split_once('/')?;
    let Some((base, params)) = url.rsplit_once('=') else {
        return Some(url.into());
    };
    if url.contains(['?', '#']) || !(photo || host.ends_with(".googleusercontent.com")) {
        return Some(url.into());
    }
    let mut out = format!("{base}=");
    let size = edge.to_string();
    for (i, part) in params.split('-').enumerate() {
        if i > 0 {
            out.push('-');
        }
        match part.as_bytes() {
            [kind @ (b'w' | b'h' | b's'), digits @ ..]
                if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit) =>
            {
                out.push(*kind as char);
                if *kind == b'h' && crop == Crop::Video {
                    out.push_str(&crop.height(edge).to_string());
                } else {
                    out.push_str(&size);
                }
            }
            _ => out.push_str(part),
        }
    }
    (out.len() <= 400).then_some(out)
}

#[test]
fn only_resize_recognised_cdn_dimensions_without_a_query() {
    for host in ["lh3.googleusercontent.com", "yt3.ggpht.com"] {
        let url = format!("https://{host}/photo=w60-h60-c-s0-rj");
        assert_eq!(
            request_url(&url, 226, Crop::Square).unwrap(),
            format!("https://{host}/photo=w226-h226-c-s226-rj")
        );
        assert_eq!(
            request_url(&url, 320, Crop::Video).unwrap(),
            format!("https://{host}/photo=w320-h180-c-s320-rj")
        );
        let signed = format!("{url}?token=s123");
        assert_eq!(request_url(&signed, 120, Crop::Square).unwrap(), signed);
    }
    for url in [
        "http://i.ytimg.com/vi/a/hqdefault.jpg",
        "https://yt3.ggpht.com.example.org/x",
        "https://yt3.ggpht.com@localhost/photo",
        "https://i.ytimg.com/cover\r\nheader",
        "demo://origami",
    ] {
        assert!(request_url(url, 226, Crop::Square).is_none());
    }
}
