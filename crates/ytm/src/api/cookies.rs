//! Only accept session renewals for the site we signed in to. The browser header has
//! no domain metadata, so it must never be replayed against accounts.google.com.

use std::sync::{Arc, Mutex, PoisonError};

use cookie::Cookie;
use featherplay_core::session::MUSIC_HOST;
use reqwest::{Url, cookie::CookieStore, header::HeaderValue};

use super::{Session, YtMusic};

type Save = Box<dyn Fn(String, String) + Send + Sync>;

pub(super) struct Cookies(Mutex<Jar>);

struct Jar {
    header: Arc<str>,
    save: Option<Save>,
}

impl Cookies {
    pub(super) fn new(header: &str) -> Arc<Self> {
        Arc::new(Self(Mutex::new(Jar {
            header: header.into(),
            save: None,
        })))
    }

    pub(super) fn header(&self) -> Arc<str> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .header
            .clone()
    }
}

impl YtMusic {
    /// The current credential for the initial save after a successful sign-in.
    pub fn cookie_header(&self) -> Option<String> {
        match &self.session {
            Session::Account { cookies, .. } => Some(cookies.header().to_string()),
            Session::Guest(_) => None,
        }
    }

    /// Enqueue saves in response order, including a change during connect. The callback
    /// gets the previous and replacement headers and must not block or call back into us.
    pub fn on_cookie_change(
        &self,
        stored: &str,
        save: impl Fn(String, String) + Send + Sync + 'static,
    ) {
        if let Session::Account { cookies, .. } = &self.session {
            let mut jar = cookies.0.lock().unwrap_or_else(PoisonError::into_inner);
            if stored != &*jar.header {
                save(stored.to_owned(), jar.header.to_string());
            }
            jar.save = Some(Box::new(save));
        }
    }
}

impl CookieStore for Cookies {
    // BrowserToken supplies Cookie explicitly. In particular never add it to public
    // mobile requests, or restore a header stripped by a cross-origin redirect.
    fn cookies(&self, _: &Url) -> Option<HeaderValue> {
        None
    }

    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        let trusted =
            url.scheme() == "https" && url.host_str() == Some(MUSIC_HOST) && url.port().is_none();
        #[cfg(test)]
        let trusted = trusted || url.host_str() == Some("127.0.0.1");
        if !trusted {
            return;
        }
        let mut jar = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = jar.header.to_string();
        for line in headers.filter_map(|h| h.to_str().ok()) {
            if let Ok(cookie) = Cookie::parse(line) {
                merge(&mut next, &cookie, url.path());
            }
        }
        if next != *jar.header {
            if let Some(save) = &jar.save {
                save(jar.header.to_string(), next.clone());
            }
            jar.header = next.into();
        }
    }
}

fn merge(header: &mut String, cookie: &Cookie<'_>, request_path: &str) {
    let name = cookie.name();
    // Never let a consent page add arbitrary cookies or a deletion on a transient
    // refusal destroy the credential we need for the retry.
    if !matches!(
        name,
        "SID"
            | "HSID"
            | "SSID"
            | "APISID"
            | "SAPISID"
            | "SIDCC"
            | "LOGIN_INFO"
            | "__Secure-1PSID"
            | "__Secure-3PSID"
            | "__Secure-1PAPISID"
            | "__Secure-3PAPISID"
            | "__Secure-1PSIDCC"
            | "__Secure-3PSIDCC"
            | "__Secure-1PSIDTS"
            | "__Secure-3PSIDTS"
    ) || cookie.value().is_empty()
        || cookie.value().contains([',', ' ', '\t'])
        || cookie.partitioned() == Some(true)
        || cookie.domain().is_some_and(|d| {
            !d.eq_ignore_ascii_case("youtube.com") && !d.eq_ignore_ascii_case(MUSIC_HOST)
        })
        || match cookie.path() {
            Some(path) => path != "/",
            None => request_path.trim_start_matches('/').contains('/'),
        }
        || cookie.max_age().map_or_else(
            || {
                cookie
                    .expires_datetime()
                    .is_some_and(|t| t <= cookie::time::OffsetDateTime::now_utc())
            },
            |age| age.whole_seconds() <= 0,
        )
    {
        return;
    }
    let mut parts: Vec<_> = header
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let pair = format!("{name}={}", cookie.value());
    let matches = |part: &&str| part.split_once('=').is_some_and(|(key, _)| key == name);
    let at = parts.iter().position(matches).unwrap_or(parts.len());
    parts.retain(|part| !matches(part));
    parts.insert(at, &pair);
    *header = parts.join("; ");
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn renewal_replaces_only_the_named_cookie_and_is_idempotent(
            other in "[A-Za-z0-9_=-]{1,60}",
            value in "[A-Za-z0-9_=-]{1,60}",
        ) {
            let mut header = format!("SAPISID={other}; SIDCC=old; XSIDCC={other}; SIDCC=older");
            let fresh = Cookie::new("SIDCC", value.clone());
            let expected = format!("SAPISID={other}; SIDCC={value}; XSIDCC={other}");
            for _ in 0..2 {
                merge(&mut header, &fresh, "/");
                prop_assert_eq!(&header, &expected);
            }
        }
    }

    #[test]
    fn unrelated_or_expired_cookies_do_not_replace_the_session() {
        let jar = Cookies::new("SAPISID=old");
        let url = Url::parse("https://music.youtube.com/youtubei/v1/browse").unwrap();
        for line in [
            "SAPISID=wrong; Domain=.google.com; Path=/",
            "SAPISID=wrong; Path=/account",
            "SAPISID=wrong",
            "SAPISID=wrong; Path=/; Partitioned",
            "SAPISID=wrong; Path=/; Max-Age=0",
            "SAPISID=wrong; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
            "SAPISID=; Path=/",
            "OTHER=value; Path=/",
        ] {
            jar.set_cookies(&mut std::iter::once(&HeaderValue::from_static(line)), &url);
        }
        let other = Url::parse("https://accounts.google.com/").unwrap();
        jar.set_cookies(
            &mut std::iter::once(&HeaderValue::from_static("SAPISID=wrong; Path=/")),
            &other,
        );
        assert_eq!(&*jar.header(), "SAPISID=old");
        assert!(jar.cookies(&url).is_none());
    }
}
