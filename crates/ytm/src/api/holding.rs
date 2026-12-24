//! Which of the account's playlists have a song already, for "Add to playlist".
//!
//! The web player's own dialog asks `playlist/get_add_to_playlist`. YouTube Music's client
//! is answered with the playlists alone; youtube.com's web client is also told of each
//! whether it has the song (`containsSelectedVideos`). So this one read goes to youtube.com,
//! signed for it, with the same session. It isn't documented, and an answer in another shape
//! is an error that only costs the marks.

use featherplay_core::model::{PlaylistId, TrackId};
use sha1::{Digest, Sha1};
use ytmapi_rs::auth::AuthToken;

use super::http::sized_body;
use super::{Boxed, Session, YtMusic, page};
use crate::convert::{self, map_error};
use crate::{ApiError, Holds};

const ORIGIN: &str = "https://www.youtube.com";
const PATH: &str = "/youtubei/v1/playlist/get_add_to_playlist?prettyPrint=false";
/// youtube.com's web client. A version it takes no more costs the marks.
const VERSION: &str = "2.20251120.01.00";

fn body(ids: &[TrackId]) -> serde_json::Value {
    let ids: Vec<_> = ids.iter().map(|id| id.0.as_str()).collect();
    serde_json::json!({
        "context": { "client": { "clientName": "WEB", "clientVersion": VERSION, "hl": "en" } },
        "videoIds": ids,
        "excludeWatchLater": true,
    })
}

/// The session's signature for `origin`, `at` seconds since 1970. ytmapi-rs only signs for
/// YouTube Music.
fn signature(sapisid: &str, origin: &str, at: u64) -> String {
    let hash = Sha1::digest(format!("{at} {sapisid} {origin}"));
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    format!("SAPISIDHASH {at}_{hex}")
}

impl YtMusic {
    /// The account's playlists that have all or some of `ids`: one read, never sent again.
    /// The service leaves out what lies beyond its limit (about 200 playlists), so a
    /// playlist that isn't named may have them too. Boxed (`raw_post`).
    #[inline(never)]
    pub fn playlists_with<'a>(&'a self, ids: &'a [TrackId]) -> Boxed<'a, Vec<(PlaylistId, Holds)>> {
        Box::pin(async move { convert::playlists_with(&self.ask_playlists(ids).await?) })
    }

    pub(super) async fn ask_playlists(&self, ids: &[TrackId]) -> Result<String, ApiError> {
        let (_, http, token) = self.account_snapshot()?;
        let Session::Account { cookies, .. } = &self.session else {
            return Err(ApiError::SignInRequired);
        };
        let header = cookies.header();
        let sapisid = page::sapisid(&header).ok_or(ApiError::AuthExpired)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut request = http.post(format!("{ORIGIN}{PATH}")).json(&body(ids));
        for (name, value) in token.headers().map_err(map_error)? {
            request = match name {
                "Origin" | "X-Origin" => request.header(name, ORIGIN),
                "Authorization" => request.header(name, signature(sapisid, ORIGIN, now)),
                // `json` and the client say these themselves.
                "Content-Type" | "Accept-Encoding" => request,
                _ => request.header(name, value.as_ref()),
            };
        }
        // A network error's text names the request's URL: say what failed instead.
        let answer = request
            .send()
            .await
            .map_err(|_| ApiError::Network("asking which playlists have a song failed".into()))?;
        let status = answer.status();
        if !status.is_success() {
            return Err(ApiError::Network(format!(
                "which playlists have a song: status {status}"
            )));
        }
        sized_body(answer).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The signature that a browser makes of the same three, worked out by hand.
    #[test]
    fn the_session_is_signed_for_the_site_that_is_asked() {
        let signed = |origin| signature("cookie", origin, 1_700_000_000);
        assert_eq!(signed(ORIGIN), EXPECTED);
        assert_ne!(signed(ORIGIN), signed("https://music.youtube.com"));
    }

    const EXPECTED: &str = "SAPISIDHASH 1700000000_6d36004c2fa649b5de21ef2ff00f96a50d7215f8";

    /// Prints the shape alone: how many playlists, which values the mark has, and the names
    /// of the fields. No titles, no ids.
    fn shape(raw: &str) -> String {
        fn find<'v>(v: &'v serde_json::Value, key: &str) -> Option<&'v serde_json::Value> {
            match v {
                serde_json::Value::Object(m) => {
                    m.get(key).or_else(|| m.values().find_map(|v| find(v, key)))
                }
                serde_json::Value::Array(a) => a.iter().find_map(|v| find(v, key)),
                _ => None,
            }
        }
        let names = |v: &serde_json::Value| {
            let names = v.as_object().into_iter().flat_map(|m| m.keys().cloned());
            names.collect::<std::collections::BTreeSet<_>>()
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
            return "not JSON".into();
        };
        let lists = find(&v, "addToPlaylistRenderer").and_then(|r| r.get("playlists"));
        let Some(lists) = lists.and_then(serde_json::Value::as_array) else {
            return format!("no list of playlists; top fields {:?}", names(&v));
        };
        let (mut kinds, mut fields, mut marks) = <(
            std::collections::BTreeSet<_>,
            std::collections::BTreeSet<_>,
            std::collections::BTreeMap<_, usize>,
        )>::default();
        for list in lists {
            for (kind, option) in list.as_object().into_iter().flatten() {
                kinds.insert(kind.clone());
                fields.extend(names(option));
                // A value that isn't one of the known words could say something of the account.
                let mark = match option.get("containsSelectedVideos").map(|v| v.as_str()) {
                    None => "(absent)".to_owned(),
                    Some(Some(word))
                        if word.len() < 24
                            && word.chars().all(|c| c.is_ascii_uppercase() || c == '_') =>
                    {
                        word.to_owned()
                    }
                    Some(_) => "(something else)".to_owned(),
                };
                *marks.entry(mark).or_default() += 1;
            }
        }
        format!(
            "{} playlists, {kinds:?}\n  marks {marks:?}\n  fields {fields:?}",
            lists.len()
        )
    }

    /// Two reads for one song, the same question as two clients: YouTube Music's own, which
    /// is said to leave the marks out, and youtube.com's, which the app asks. Prints `shape`
    /// of each. Put `FEATHERPLAY_TEST_SONG` to a song that one of the playlists has.
    #[tokio::test]
    #[ignore = "live: needs FEATHERPLAY_COOKIES_FILE; two reads"]
    #[allow(clippy::print_stdout, reason = "the shape is what it is run for")]
    async fn live_which_playlists_have_a_song() {
        let path = std::env::var("FEATHERPLAY_COOKIES_FILE").expect("set FEATHERPLAY_COOKIES_FILE");
        let cookies = std::fs::read_to_string(path).expect("cookie file is not readable");
        let yt = YtMusic::from_cookie_header(cookies.trim())
            .await
            .expect("sign in");
        let song = std::env::var("FEATHERPLAY_TEST_SONG").unwrap_or("Jb6gcoR266U".into());
        let ids = [TrackId(song)];
        println!("youtube.com:");
        match yt.ask_playlists(&ids).await {
            Ok(raw) => println!("  {}\n  read as {:?}", shape(&raw), counts(&raw)),
            Err(e) => println!("  failed: {e}"),
        }
        println!("YouTube Music:");
        let query = AsMusic(&ids);
        match yt
            .account_post(&super::super::query::Post::of(&query))
            .await
        {
            Ok(raw) => println!("  {}", shape(&raw)),
            Err(e) => println!("  failed: {e}"),
        }
    }

    /// How many have all of it and how many some, as the app reads them.
    fn counts(raw: &str) -> Result<(usize, usize), String> {
        let found = convert::playlists_with(raw).map_err(|e| e.to_string())?;
        let all = found.iter().filter(|(_, h)| *h == Holds::All).count();
        Ok((all, found.len() - all))
    }

    struct AsMusic<'a>(&'a [TrackId]);

    impl ytmapi_rs::query::PostQuery for AsMusic<'_> {
        fn header(&self) -> serde_json::Map<String, serde_json::Value> {
            let ids: Vec<_> = self.0.iter().map(|id| id.0.as_str()).collect();
            serde_json::Map::from_iter([("videoIds".to_string(), serde_json::json!(ids))])
        }
        fn params(&self) -> Vec<(&str, std::borrow::Cow<'_, str>)> {
            vec![]
        }
        fn path(&self) -> &str {
            "playlist/get_add_to_playlist"
        }
    }
}
