use featherplay_integrations::together::is_cover;

use super::Crop;

/// Longer addresses aren't asked for.
pub(super) const LONGEST: usize = 2048;

/// The rooms' picture hosts, and the app's own: account photos, the art the service draws
/// for mixes and radios, and its pictures for the lists it makes (a Recap's are in `music`).
/// Each has its exact host and folders here, also for where an answer sends on to. A room's
/// covers and the relay keep the stricter `is_cover`.
pub(super) fn ours(url: &str) -> bool {
    let address = url.strip_prefix("https://").and_then(|r| r.split_once('/'));
    let Some((host, path)) = address else {
        return false;
    };
    if url.len() > LONGEST || path.is_empty() || !path.bytes().all(|b| b.is_ascii_graphic()) {
        return false;
    }
    let file = path.split('?').next().unwrap_or_default();
    let within = |folders: &[&str]| {
        folders.iter().any(|folder| file.starts_with(folder))
            && !file.contains("..")
            && file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_./@".contains(&b))
    };
    match host {
        "yt3.ggpht.com" => true,
        "music.youtube.com" => within(&["image/"]),
        "www.gstatic.com" => within(&["youtube/media/", "music/"]),
        _ => is_cover(&format!("https://{host}/x")),
    }
}

/// Leaves the host of a cover that didn't load in the log, with why and how often: the
/// first time, then the second, the fourth, the eighth. Never the address.
#[cfg(not(any(test, feature = "probe")))]
pub(super) fn failed(url: &str, why: &str) {
    if let Some(line) = line(url, why) {
        featherplay_controller::log!("{line}");
    }
}

fn line(url: &str, why: &str) -> Option<String> {
    use std::sync::Mutex;
    static TOLD: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());
    let host = url.split_once("://").map_or("no host", |(_, rest)| {
        rest.split(['/', '?', '#']).next().unwrap_or_default()
    });
    // What stands before an @ is a login.
    let host = host.rsplit('@').next().unwrap_or_default();
    let host: String = host.escape_default().take(80).collect();
    let what = format!("covers: one of {host} didn't load: {why}");
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let at = told.iter().position(|(known, _)| *known == what);
    let at = match at {
        Some(at) => at,
        None if told.len() < 32 => {
            told.push((what, 0));
            told.len() - 1
        }
        None => return None,
    };
    let (what, times) = &mut told[at];
    *times = times.saturating_add(1);
    match *times {
        1 => Some(what.clone()),
        n if n.is_power_of_two() => Some(format!("{what} ({n} times)")),
        _ => None,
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
    (out.len() <= LONGEST).then_some(out)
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
    for host in [
        "music.youtube.com/image/",
        "www.gstatic.com/youtube/",
        "www.gstatic.com/music/",
    ] {
        assert!(found.iter().any(|url| url.contains(host)), "none of {host}");
    }
    found.retain(|url| request_url(url, 226, Crop::Square).is_none());
    assert!(found.is_empty(), "refused: {found:#?}");

    let mix = "https://music.youtube.com/image/mixart?r=EMgBGMgB";
    assert_eq!(request_url(mix, 226, Crop::Square).unwrap(), mix);
    assert!(!is_cover(mix), "a room takes no more than before");
    for url in [
        "http://music.youtube.com/image/mixart?r=a",
        "https://music.youtube.com/watch?v=a",
        "https://music.youtube.com/image/../watch?v=a",
        "https://music.youtube.com/image/%2e%2e/watch?v=a",
        "https://music.youtube.com.example.org/image/mixart?r=a",
        "https://www.gstatic.com/other/a.png",
        "https://www.gstatic.com/youtube/media/../../a.png",
        "https://www.gstatic.com@localhost/youtube/media/a.png",
    ] {
        assert!(request_url(url, 226, Crop::Square).is_none(), "{url}");
    }
}

/// Answers of the service on 2026-12-25: the library's own card, and where it sends a mix
/// whose songs have no picture. No recording had either.
#[test]
fn a_mix_without_pictures_is_followed_to_its_plain_one_and_nowhere_else() {
    let lists = "https://www.gstatic.com/youtube/media/ytm/images/pbg";
    let plain = format!("{lists}/mix-art-fallback-1@1200.png");
    assert!(ours(&plain));
    assert!(
        request_url(
            &format!("{lists}/create-playlist-@210.png"),
            226,
            Crop::Square
        )
        .is_some()
    );
    for url in [
        "https://example.org/mix-art-fallback-1@1200.png",
        "http://www.gstatic.com/youtube/media/a.png",
        "https://consent.youtube.com/image/a.png",
        "/image/a.png",
    ] {
        assert!(!ours(url), "{url}");
    }
}

#[test]
fn a_cover_that_fails_leaves_its_host_why_and_how_often() {
    let url = "https://name:word@covers.invalid/secret.png?token=1";
    let lines: Vec<String> = (0..5).filter_map(|_| line(url, "status 404")).collect();
    let once = "covers: one of covers.invalid didn't load: status 404";
    assert_eq!(
        lines,
        [
            once.into(),
            format!("{once} (2 times)"),
            format!("{once} (4 times)")
        ]
    );
    assert_eq!(
        line(url, "timed out").unwrap(),
        "covers: one of covers.invalid didn't load: timed out"
    );
}
