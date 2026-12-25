use featherplay_integrations::together::is_cover;

use super::Crop;

/// The rooms' picture hosts, and the app's own: account photos, the art of mixes and the
/// pictures of lists the service makes. Each has its exact host and folder here. A room's
/// covers and the relay keep the stricter `is_cover`.
fn ours(url: &str) -> bool {
    const PHOTOS: &str = "https://yt3.ggpht.com/";
    const MIXES: &str = "https://music.youtube.com/image/mixart?r=";
    const LISTS: &str = "https://www.gstatic.com/youtube/media/";
    let rest = |start| url.strip_prefix(start).filter(|rest| !rest.is_empty());
    let only = |rest: &str, also: &[u8]| {
        rest.bytes()
            .all(|b| b.is_ascii_alphanumeric() || also.contains(&b))
    };
    is_cover(url)
        || url.len() <= 400
            && (rest(PHOTOS).is_some_and(|path| path.bytes().all(|b| b.is_ascii_graphic()))
                || rest(MIXES).is_some_and(|art| only(art, b"-_=%"))
                || rest(LISTS).is_some_and(|path| only(path, b"-_./") && !path.contains("..")))
}

/// Names the host of an address the app doesn't load, once a run: never the address.
#[cfg(not(any(test, feature = "probe")))]
pub(super) fn refused(url: &str) {
    use std::sync::Mutex;
    static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let host = url.split_once("://").map_or("no host", |(_, rest)| {
        rest.split(['/', '?', '#']).next().unwrap_or_default()
    });
    // What stands before an @ is a login.
    let host = host.rsplit('@').next().unwrap_or_default();
    let host: String = host.escape_default().take(80).collect();
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    if told.len() < 16 && !told.contains(&host) {
        let long = if url.len() > 400 { " (too long)" } else { "" };
        featherplay_controller::log!("covers: an address of {host} isn't loaded{long}");
        told.push(host);
    }
}

pub(super) fn request_url(url: &str, edge: u32, crop: Crop) -> Option<String> {
    if !ours(url) {
        return None;
    }
    let (host, _) = url.strip_prefix("https://")?.split_once('/')?;
    let Some((base, params)) = url.rsplit_once('=') else {
        return Some(url.into());
    };
    let sized = host == "yt3.ggpht.com" || host.ends_with(".googleusercontent.com");
    if url.contains(['?', '#']) || !sized {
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

/// The recordings never went through this rule: their covers come from files. So every
/// picture address in them is asked here.
#[test]
fn every_picture_the_service_named_is_loaded() {
    fn addresses(v: &serde_json::Value, found: &mut Vec<String>) {
        if let Some(object) = v.as_object() {
            let list = object.get("thumbnails").and_then(|t| t.as_array());
            let urls = list.into_iter().flatten().filter_map(|t| t["url"].as_str());
            found.extend(urls.map(str::to_owned));
            object.values().for_each(|v| addresses(v, found));
        }
        for v in v.as_array().into_iter().flatten() {
            addresses(v, found);
        }
    }
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/ytm/tests/fixtures"
    );
    let mut found = Vec::new();
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let page = std::fs::read_to_string(path).unwrap();
            addresses(&serde_json::from_str(&page).unwrap(), &mut found);
        }
    }
    found.retain(|url| url != "REDACTED");
    for host in ["music.youtube.com/image/", "www.gstatic.com/youtube/"] {
        assert!(found.iter().any(|url| url.contains(host)), "none of {host}");
    }
    found.retain(|url| request_url(url, 226, Crop::Square).is_none());
    assert!(found.is_empty(), "refused: {found:#?}");

    let mix = "https://music.youtube.com/image/mixart?r=EMgBGMgB";
    assert_eq!(request_url(mix, 226, Crop::Square).unwrap(), mix);
    assert!(!is_cover(mix), "a room takes no more than before");
    for url in [
        "http://music.youtube.com/image/mixart?r=a",
        "https://music.youtube.com/image/mixart?r=",
        "https://music.youtube.com/image/mixart?r=a&next=b",
        "https://music.youtube.com/image/other?r=a",
        "https://music.youtube.com.example.org/image/mixart?r=a",
        "https://www.gstatic.com/other/a.png",
        "https://www.gstatic.com/youtube/media/../../a.png",
        "https://www.gstatic.com@localhost/youtube/media/a.png",
    ] {
        assert!(request_url(url, 226, Crop::Square).is_none(), "{url}");
    }
}
