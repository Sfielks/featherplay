//! A link of another music service, pasted into the search field. Which service it is, is
//! all that is taken from it: nothing of the link is sent, kept or logged.

/// The services that the import page has steps for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Spotify,
    AppleMusic,
    Deezer,
    Tidal,
    AmazonMusic,
    SoundCloud,
    Qobuz,
    Pandora,
}

/// Their hosts, each with all that stand before it, and the ones of their short links.
const HOSTS: [(&str, Service); 13] = [
    ("spotify.com", Service::Spotify),
    ("spotify.link", Service::Spotify),
    ("spoti.fi", Service::Spotify),
    ("music.apple.com", Service::AppleMusic),
    ("itunes.apple.com", Service::AppleMusic),
    ("deezer.com", Service::Deezer),
    ("deezer.page.link", Service::Deezer),
    ("tidal.com", Service::Tidal),
    ("soundcloud.com", Service::SoundCloud),
    ("soundcloud.app.goo.gl", Service::SoundCloud),
    ("qobuz.com", Service::Qobuz),
    ("pandora.com", Service::Pandora),
    ("pandora.app.link", Service::Pandora),
];

/// The first link of another service in `text`, which may be a sentence, and whether it
/// says itself that it is a playlist. A short link doesn't.
pub fn find(text: &str) -> Option<(Service, bool)> {
    if text.len() > super::MAX_LEN {
        return None;
    }
    text.split_whitespace().find_map(one)
}

fn one(word: &str) -> Option<(Service, bool)> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
    // What the app itself copies on some systems: `spotify:playlist:…`.
    if let Some(rest) = word.strip_prefix("spotify:") {
        return Some((Service::Spotify, rest.starts_with("playlist:")));
    }
    // Some put it right behind a bracket or a colon.
    let small = word.to_ascii_lowercase();
    let start = ["https://", "http://"].iter().find_map(|s| small.find(s));
    let url = match start {
        Some(at) => reqwest::Url::parse(&word[at..]).ok()?,
        None if word.contains("://") => return None,
        None => reqwest::Url::parse(&format!("https://{word}")).ok()?,
    };
    if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    let service = service(url.host_str()?.trim_end_matches('.'))?;
    let playlist = url.path_segments()?.any(|part| {
        matches!(part, "playlist" | "playlists" | "user-playlists")
            || part == "sets" && service == Service::SoundCloud
    });
    Some((service, playlist))
}

fn service(host: &str) -> Option<Service> {
    // This one has a host in every country.
    if let Some(country) = host.strip_prefix("music.amazon.") {
        let country = country
            .strip_prefix("co.")
            .or_else(|| country.strip_prefix("com."))
            .unwrap_or(country);
        let known = country == "com" || country.len() == 2;
        return known.then_some(Service::AmazonMusic);
    }
    let is = |of: &str| {
        host.strip_suffix(of)
            .is_some_and(|before| before.is_empty() || before.ends_with('.'))
    };
    HOSTS.iter().find(|(of, _)| is(of)).map(|(_, s)| *s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_says_its_service_and_whether_it_is_a_playlist() {
        use Service::*;
        for (text, service, playlist) in [
            (
                "https://open.spotify.com/playlist/4kQ2vN8sLr?si=1f",
                Spotify,
                true,
            ),
            (
                "https://open.spotify.com/intl-de/playlist/4kQ2vN8sLr",
                Spotify,
                true,
            ),
            ("https://open.spotify.com/track/4kQ2vN8sLr", Spotify, false),
            (
                "HTTPS://Open.Spotify.com/playlist/4kQ2vN8sLr",
                Spotify,
                true,
            ),
            ("spotify:playlist:4kQ2vN8sLr", Spotify, true),
            ("https://spotify.link/aB3dE", Spotify, false),
            (
                "music.apple.com/de/playlist/night-drives/pl.u-8aAVXo7",
                AppleMusic,
                true,
            ),
            ("www.deezer.com/en/playlist/908622995", Deezer, true),
            ("https://link.deezer.com/s/30abc", Deezer, false),
            (
                "https://tidal.com/browse/playlist/36ea71a8-445e",
                Tidal,
                true,
            ),
            (
                "https://listen.tidal.com/playlist/36ea71a8-445e",
                Tidal,
                true,
            ),
            (
                "https://music.amazon.co.uk/user-playlists/3f2a9c",
                AmazonMusic,
                true,
            ),
            (
                "https://music.amazon.com.au/playlists/B07",
                AmazonMusic,
                true,
            ),
            (
                "https://m.soundcloud.com/lowsignal/sets/night-drives",
                SoundCloud,
                true,
            ),
            (
                "https://soundcloud.com/lowsignal/night-drives",
                SoundCloud,
                false,
            ),
            ("https://open.qobuz.com/playlist/1452290", Qobuz, true),
            (
                "https://www.pandora.com/playlist/PL:1407374:12",
                Pandora,
                true,
            ),
            (
                "Night drives (https://open.spotify.com/playlist/4kQ2vN8sLr), listen!",
                Spotify,
                true,
            ),
            ("Mix:https://deezer.com/playlist/1", Deezer, true),
        ] {
            assert_eq!(find(text), Some((service, playlist)), "{text}");
        }
    }

    #[test]
    fn what_only_looks_like_one_is_none() {
        for text in [
            "https://notspotify.com/playlist/4kQ2vN8sLr",
            "https://spotify.com.example.org/playlist/4kQ2vN8sLr",
            "https://example.org/spotify.com/playlist/1",
            "https://spotify.com@example.org/playlist/1",
            "https://someone@open.spotify.com/playlist/1",
            "https://open.spotify.com:8080/playlist/1",
            "ftp://open.spotify.com/playlist/1",
            "https://music.amazon.example.org/playlists/1",
            "https://www.amazon.com/dp/B07",
            "https://www.apple.com/music",
            "https://music.youtube.com/playlist?list=PLx0sYbCqOb8TBPRdmBHs5Iftvv9TPboYG",
            "tidal wave",
            "Spotify",
            "",
        ] {
            assert_eq!(find(text), None, "{text}");
        }
    }
}
