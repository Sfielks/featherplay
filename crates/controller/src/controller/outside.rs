//! What signing in to a service, signing out of YouTube Music and the local API's token
//! reach outside the app: the credential store, Last.fm, ListenBrainz and the browser. In
//! one place, so the tests of late answers can stand in for it.
//!
//! Not all of it: a scrobbler that starts (`Service::connect`), bringing past listens in
//! (`plays.rs`), the YouTube sign-in and the proxy's login read the real store and reach the
//! network themselves. The tests of late answers touch no real account only because they
//! leave scrobbling off and do none of the others.

use std::future::Future;
use std::pin::Pin;

use featherplay_lastfm::{LastFm, LastFmError};
use featherplay_listenbrainz::{ListenBrainz, ListenBrainzError};
use featherplay_store::{SecretKey, delete_secret, read_secret, set_secret};

use crate::scrobbler::LastfmKeys;

pub(super) type Answer<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The store's calls and `open` block.
pub(super) trait Outside: Send + Sync {
    /// `Ok(None)` only when it isn't set.
    fn read(&self, key: SecretKey) -> Result<Option<String>, String>;
    /// `None` also when it can't be read.
    fn get(&self, key: SecretKey) -> Option<String> {
        self.read(key).ok().flatten()
    }
    fn set(&self, key: SecretKey, value: &str) -> Result<(), String>;
    fn delete(&self, key: SecretKey) -> Result<(), String>;
    /// Opens a page in the default browser.
    fn open(&self, url: &str) -> Result<(), String>;
    /// A request token, and the page that approves it.
    fn lastfm_token<'a>(
        &'a self,
        keys: &'a LastfmKeys,
    ) -> Answer<'a, Result<(String, String), LastFmError>>;
    /// The session's key and its user's name.
    fn lastfm_session<'a>(
        &'a self,
        keys: &'a LastfmKeys,
        token: &'a str,
    ) -> Answer<'a, Result<(String, Option<String>), LastFmError>>;
    /// Whose token it is.
    fn listenbrainz_user<'a>(
        &'a self,
        token: &'a str,
    ) -> Answer<'a, Result<String, ListenBrainzError>>;
}

struct Real;

impl Default for &'static dyn Outside {
    fn default() -> Self {
        &Real
    }
}

impl Outside for Real {
    fn read(&self, key: SecretKey) -> Result<Option<String>, String> {
        read_secret(key).map_err(|e| e.to_string())
    }

    fn set(&self, key: SecretKey, value: &str) -> Result<(), String> {
        set_secret(key, value).map_err(|e| e.to_string())
    }

    fn delete(&self, key: SecretKey) -> Result<(), String> {
        delete_secret(key).map_err(|e| e.to_string())
    }

    fn open(&self, url: &str) -> Result<(), String> {
        featherplay_platform::open::url(url)
    }

    fn lastfm_token<'a>(
        &'a self,
        keys: &'a LastfmKeys,
    ) -> Answer<'a, Result<(String, String), LastFmError>> {
        Box::pin(async {
            let client = LastFm::new(&keys.key, &keys.secret, None)?;
            let token = client.get_token().await?;
            Ok((client.auth_url(&token), token))
        })
    }

    fn lastfm_session<'a>(
        &'a self,
        keys: &'a LastfmKeys,
        token: &'a str,
    ) -> Answer<'a, Result<(String, Option<String>), LastFmError>> {
        Box::pin(async {
            LastFm::new(&keys.key, &keys.secret, None)?
                .get_session(token)
                .await
        })
    }

    fn listenbrainz_user<'a>(
        &'a self,
        token: &'a str,
    ) -> Answer<'a, Result<String, ListenBrainzError>> {
        Box::pin(async { ListenBrainz::new(token)?.validate_token().await })
    }
}
