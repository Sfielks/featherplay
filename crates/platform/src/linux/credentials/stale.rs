//! A keyring that lists an item it no longer has.
//!
//! The Secret Service store finds an entry's item by searching for its attributes (service
//! and user), then reads, writes or deletes the item at the path the search gave. Some GNOME
//! Keyrings answer that search with a path whose object is gone ("Object does not exist at
//! path .../collection/login/4"), and the store, which makes an item only when the search
//! finds none, then fails every write the same way: a sign-in lasts one run.
//!
//! [`Store`] wraps the store and survives it. A write that hits such an item makes the item
//! anew in the default collection, replacing any with the same attributes, with the label,
//! attributes and content type the store gives its own; a read or a delete that hits one finds
//! no entry. When the search lists both a gone item and a live one (the keyring kept the stale
//! path after the new item was made), the live one is the entry's.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use keyring_core::api::{Credential, CredentialApi, CredentialPersistence, CredentialStoreApi};
use keyring_core::{CredentialStore, Entry, Error, Result};
use secret_service::EncryptionType;
use secret_service::blocking::SecretService;

/// Makes an entry's item in the default collection, replacing one with the same attributes.
pub(super) trait CreateItem: Send + Sync {
    fn create(&self, label: &str, attributes: &HashMap<&str, &str>, secret: &[u8]) -> Result<()>;
}

/// The Secret Service's `CreateItem`, on a connection of its own opened on first use (only a
/// keyring with a gone item ever needs it).
#[derive(Default)]
pub(super) struct ServiceCreate {
    service: Mutex<Option<SecretService<'static>>>,
}

impl CreateItem for ServiceCreate {
    fn create(&self, label: &str, attributes: &HashMap<&str, &str>, secret: &[u8]) -> Result<()> {
        let mut service = self.service.lock().unwrap_or_else(|e| e.into_inner());
        if service.is_none() {
            *service = Some(SecretService::connect(EncryptionType::Dh).map_err(failure)?);
        }
        let ss = service.as_ref().expect("connected above");
        let collection = ss.get_default_collection().map_err(failure)?;
        if collection.is_locked().map_err(failure)? {
            collection.unlock().map_err(failure)?;
        }
        // With replace first, so later searches find one item; if the keyring's replace trips
        // over the same gone item (it looks for items with these attributes), a plain new one.
        let make = |replace: bool| {
            collection
                .create_item(
                    label,
                    attributes.clone(),
                    secret,
                    replace,
                    // What the store gives its own items.
                    "application/octet-stream",
                )
                .map(drop)
                .map_err(failure)
        };
        match make(true) {
            Err(e) if is_missing_item(&e) => make(false),
            done => done,
        }
    }
}

/// As the store maps the service's errors: locked or refused is no access, the rest a failure.
fn failure(e: secret_service::Error) -> Error {
    match e {
        secret_service::Error::Locked
        | secret_service::Error::NoResult
        | secret_service::Error::Prompt => Error::NoStorageAccess(Box::new(e)),
        e => Error::PlatformFailure(Box::new(e)),
    }
}

/// The error says the item at the path the search gave doesn't exist. GNOME Keyring answers
/// `org.freedesktop.DBus.Error.UnknownMethod` "Object does not exist at path ..."; others
/// `UnknownObject` or the Secret Service's `NoSuchObject` ("No such secret item"). An
/// `UnknownMethod` that names no missing object is a method the service lacks, not this.
pub(super) fn is_missing_item(e: &Error) -> bool {
    let (Error::PlatformFailure(inner) | Error::NoStorageAccess(inner)) = e else {
        return false;
    };
    let mut text = String::new();
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(inner.as_ref());
    while let Some(e) = source {
        text.push_str(&e.to_string().to_ascii_lowercase());
        text.push('\n');
        source = e.source();
    }
    // The same errors can name the service, an expired session or an unlock prompt.
    // A missing collection isn't evidence that its items are gone either. Keep those
    // failures visible instead of reporting a signed-out user or creating a new item.
    if let Some((_, rest)) = text.split_once("/org/freedesktop/secrets") {
        let path = rest
            .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '/')))
            .next()
            .unwrap_or_default();
        if !path
            .strip_prefix("/collection/")
            .is_some_and(|tail| tail.contains('/'))
        {
            return false;
        }
    }
    [
        "org.freedesktop.dbus.error.unknownobject",
        "org.freedesktop.secret.error.nosuchobject",
        "object does not exist",
        "item does not exist",
        "no such secret item",
        "no such object",
    ]
    .iter()
    .any(|sign| text.contains(sign))
}

/// The Secret Service store, surviving a keyring that lists an item it no longer has.
pub(super) struct Store {
    inner: Arc<CredentialStore>,
    create: Arc<dyn CreateItem>,
}

impl Store {
    pub(super) fn new(inner: Arc<CredentialStore>, create: Arc<dyn CreateItem>) -> Self {
        Self { inner, create }
    }
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Store").field(&self.inner).finish()
    }
}

impl CredentialStoreApi for Store {
    fn vendor(&self) -> String {
        self.inner.vendor()
    }

    fn id(&self) -> String {
        self.inner.id()
    }

    fn build(
        &self,
        service: &str,
        user: &str,
        modifiers: Option<&HashMap<&str, &str>>,
    ) -> Result<Entry> {
        let entry = self.inner.build(service, user, modifiers)?;
        let modifier = |key| modifiers.and_then(|m| m.get(key)).copied();
        // An item in a collection of its own is the store's alone: featherplay makes none.
        if modifier("target").is_some() {
            return Ok(entry);
        }
        let label =
            modifier("label").map_or_else(|| format!("keyring:{user}@{service}"), str::to_owned);
        Ok(Entry::new_with_credential(Arc::new(Healing {
            entry,
            label,
            service: service.to_owned(),
            user: user.to_owned(),
            create: self.create.clone(),
        })))
    }

    fn search(&self, spec: &HashMap<&str, &str>) -> Result<Vec<Entry>> {
        self.inner.search(spec)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn persistence(&self) -> CredentialPersistence {
        self.inner.persistence()
    }

    fn debug_fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

/// One entry: the store's, and what to make when its item is gone.
pub(super) struct Healing {
    pub(super) entry: Entry,
    pub(super) label: String,
    pub(super) service: String,
    pub(super) user: String,
    pub(super) create: Arc<dyn CreateItem>,
}

impl std::fmt::Debug for Healing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Healing").field(&self.entry).finish()
    }
}

/// What a failed call on the store's entry found.
enum Found {
    /// Only gone items, or the error itself says the item is gone.
    Gone,
    /// The one live item among gone ones.
    Live(Entry),
    Error(Error),
}

/// Sorts out an error from the store's entry: a gone item, or a search that listed gone items
/// beside one live item, is not an error of its own.
fn found(e: Error) -> Found {
    if is_missing_item(&e) {
        log::warn!("the keyring lists an item it no longer has: {e}");
        return Found::Gone;
    }
    let Error::Ambiguous(items) = e else {
        return Found::Error(e);
    };
    let mut live = Vec::with_capacity(items.len());
    for item in items {
        match item.get_attributes() {
            Err(e) if is_missing_item(&e) => {
                log::warn!("the keyring lists an item it no longer has: {e}")
            }
            // Locked or failing, it's there.
            _ => live.push(item),
        }
    }
    match live.len() {
        0 => Found::Gone,
        1 => Found::Live(live.remove(0)),
        _ => Found::Error(Error::Ambiguous(live)),
    }
}

/// A gone item read or deleted: no entry.
fn gone_is_none(e: Error) -> Error {
    if is_missing_item(&e) {
        Error::NoEntry
    } else {
        e
    }
}

impl Healing {
    /// `call` on the store's entry; if that finds only gone items, `gone`; if it finds one
    /// live item among gone ones, `call` on that.
    fn with<T>(
        &self,
        call: impl Fn(&Entry) -> Result<T>,
        gone: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        match call(&self.entry) {
            Err(e) => match found(e) {
                Found::Gone => gone(),
                Found::Live(item) => call(&item),
                Found::Error(e) => Err(e),
            },
            ok => ok,
        }
    }

    fn create(&self, secret: &[u8]) -> Result<()> {
        let attributes = HashMap::from([
            ("service", self.service.as_str()),
            ("username", self.user.as_str()),
        ]);
        self.create.create(&self.label, &attributes, secret)
    }
}

impl CredentialApi for Healing {
    fn set_secret(&self, secret: &[u8]) -> Result<()> {
        self.with(|e| e.set_secret(secret), || self.create(secret))
    }

    fn get_secret(&self) -> Result<Vec<u8>> {
        self.with(Entry::get_secret, || Err(Error::NoEntry))
            .map_err(gone_is_none)
    }

    fn get_attributes(&self) -> Result<HashMap<String, String>> {
        self.with(Entry::get_attributes, || Err(Error::NoEntry))
            .map_err(gone_is_none)
    }

    fn update_attributes(&self, attributes: &HashMap<&str, &str>) -> Result<()> {
        self.with(|e| e.update_attributes(attributes), || Err(Error::NoEntry))
            .map_err(gone_is_none)
    }

    fn delete_credential(&self) -> Result<()> {
        self.with(Entry::delete_credential, || Err(Error::NoEntry))
            .map_err(gone_is_none)
    }

    /// The entry is its own credential: each call searches again, which is what finds an item
    /// made after a gone one.
    fn get_credential(&self) -> Result<Option<Arc<Credential>>> {
        self.with(|e| e.get_credential().map(|_| ()), || Err(Error::NoEntry))
            .map_err(gone_is_none)?;
        Ok(None)
    }

    fn get_specifiers(&self) -> Option<(String, String)> {
        Some((self.service.clone(), self.user.clone()))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn debug_fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the user's GNOME Keyring answered (featherplay 0.10.1, Zorin OS 18).
    const GONE: &str = "zbus error: org.freedesktop.DBus.Error.UnknownMethod: Object does not \
                        exist at path \"/org/freedesktop/secrets/collection/login/4\"";

    /// A keyring whose search lists a gone item beside the live ones (when `stale`), the
    /// worst case: it keeps doing so after a new item is made.
    #[derive(Debug, Default)]
    struct Keyring {
        stale: bool,
        locked: bool,
        items: HashMap<String, Vec<u8>>,
        made: Vec<(String, Vec<(String, String)>)>,
    }

    type Shared = Arc<Mutex<Keyring>>;

    /// The item at one path the search gave: gone, or the user's live one.
    #[derive(Debug)]
    struct Item {
        keyring: Shared,
        user: String,
        gone: bool,
    }

    impl Item {
        fn live(&self) -> Result<std::sync::MutexGuard<'_, Keyring>> {
            if self.gone {
                return Err(Error::PlatformFailure(GONE.into()));
            }
            let keyring = self.keyring.lock().unwrap();
            if keyring.locked {
                return Err(Error::NoStorageAccess("SS Error: object locked".into()));
            }
            Ok(keyring)
        }
    }

    impl CredentialApi for Item {
        fn set_secret(&self, secret: &[u8]) -> Result<()> {
            self.live()?
                .items
                .insert(self.user.clone(), secret.to_vec());
            Ok(())
        }
        fn get_secret(&self) -> Result<Vec<u8>> {
            self.live()?
                .items
                .get(&self.user)
                .cloned()
                .ok_or(Error::NoEntry)
        }
        fn get_attributes(&self) -> Result<HashMap<String, String>> {
            self.live().map(|_| HashMap::new())
        }
        fn delete_credential(&self) -> Result<()> {
            self.live()?
                .items
                .remove(&self.user)
                .map(|_| ())
                .ok_or(Error::NoEntry)
        }
        fn get_credential(&self) -> Result<Option<Arc<Credential>>> {
            Ok(None)
        }
        fn get_specifiers(&self) -> Option<(String, String)> {
            None
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// The store's entry: searches, then calls the one item found, as the real store does.
    #[derive(Debug)]
    struct Spec {
        keyring: Shared,
        user: String,
    }

    impl Spec {
        fn found(&self) -> Result<Item> {
            let k = self.keyring.lock().unwrap();
            let item = |gone| Item {
                keyring: self.keyring.clone(),
                user: self.user.clone(),
                gone,
            };
            let mut items: Vec<Item> = Vec::new();
            if k.stale {
                items.push(item(true));
            }
            if k.items.contains_key(&self.user) {
                items.push(item(false));
            }
            match items.len() {
                0 => Err(Error::NoEntry),
                1 => Ok(items.remove(0)),
                _ => Err(Error::Ambiguous(
                    items
                        .into_iter()
                        .map(|i| Entry::new_with_credential(Arc::new(i)))
                        .collect(),
                )),
            }
        }
    }

    impl CredentialApi for Spec {
        fn set_secret(&self, secret: &[u8]) -> Result<()> {
            match self.found() {
                Err(Error::NoEntry) => {
                    let mut k = self.keyring.lock().unwrap();
                    k.items.insert(self.user.clone(), secret.to_vec());
                    Ok(())
                }
                found => found?.set_secret(secret),
            }
        }
        fn get_secret(&self) -> Result<Vec<u8>> {
            self.found()?.get_secret()
        }
        fn get_attributes(&self) -> Result<HashMap<String, String>> {
            self.found()?.get_attributes()
        }
        fn delete_credential(&self) -> Result<()> {
            self.found()?.delete_credential()
        }
        fn get_credential(&self) -> Result<Option<Arc<Credential>>> {
            Ok(None)
        }
        fn get_specifiers(&self) -> Option<(String, String)> {
            None
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[derive(Debug)]
    struct FakeStore(Shared);

    impl CredentialStoreApi for FakeStore {
        fn vendor(&self) -> String {
            "fake".into()
        }
        fn id(&self) -> String {
            "fake".into()
        }
        fn build(&self, _: &str, user: &str, _: Option<&HashMap<&str, &str>>) -> Result<Entry> {
            Ok(Entry::new_with_credential(Arc::new(Spec {
                keyring: self.0.clone(),
                user: user.to_owned(),
            })))
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// `CreateItem` with replace: the user's item is the secret, and what was made is noted.
    struct FakeCreate(Shared);

    impl CreateItem for FakeCreate {
        fn create(
            &self,
            label: &str,
            attributes: &HashMap<&str, &str>,
            secret: &[u8],
        ) -> Result<()> {
            let mut k = self.0.lock().unwrap();
            k.items
                .insert(attributes["username"].to_owned(), secret.to_vec());
            let mut attributes: Vec<_> = attributes
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            attributes.sort();
            k.made.push((label.to_owned(), attributes));
            Ok(())
        }
    }

    /// A keyring that lists a gone item, and the store around it.
    fn stale_keyring() -> (Shared, Store) {
        let keyring = Shared::new(Mutex::new(Keyring {
            stale: true,
            ..Keyring::default()
        }));
        let store = Store::new(
            Arc::new(FakeStore(keyring.clone())),
            Arc::new(FakeCreate(keyring.clone())),
        );
        (keyring, store)
    }

    #[test]
    fn a_gone_item_is_told_from_other_errors() {
        let failure = |text: &str| Error::PlatformFailure(text.to_owned().into());
        assert!(is_missing_item(&failure(GONE)));
        assert!(is_missing_item(&failure(
            "zbus error: org.freedesktop.Secret.Error.NoSuchObject: No such secret item at path: /x"
        )));
        assert!(is_missing_item(&Error::NoStorageAccess(
            "zbus fdo error: org.freedesktop.DBus.Error.UnknownObject: /x".into()
        )));
        // A method the service lacks, a locked keyring, and the store's own answers are not.
        assert!(!is_missing_item(&failure(
            "zbus error: org.freedesktop.DBus.Error.UnknownMethod: Unknown method 'Foo'"
        )));
        assert!(!is_missing_item(&failure(
            "The name org.freedesktop.secrets does not exist"
        )));
        for path in ["", "/collection/login", "/session/s1", "/prompt/p2"] {
            let error = GONE.replace("/collection/login/4", path);
            assert!(matches!(found(failure(&error)), Found::Error(_)), "{error}");
            assert!(matches!(
                gone_is_none(failure(&error)),
                Error::PlatformFailure(_)
            ));
        }
        assert!(!is_missing_item(&Error::NoStorageAccess(
            "SS Error: object locked".into()
        )));
        assert!(!is_missing_item(&Error::NoEntry));
        assert!(!is_missing_item(&Error::Ambiguous(Vec::new())));
    }

    #[test]
    fn a_write_to_a_gone_item_makes_it_anew_and_later_calls_find_that() {
        let (keyring, store) = stale_keyring();
        let entry = || store.build("featherplay-test", "dummy", None).unwrap();
        entry().set_secret(b"one").unwrap();
        let made = keyring.lock().unwrap().made.clone();
        let attributes = vec![
            ("service".to_owned(), "featherplay-test".to_owned()),
            ("username".to_owned(), "dummy".to_owned()),
        ];
        assert_eq!(
            made,
            [("keyring:dummy@featherplay-test".to_owned(), attributes)]
        );
        // The search now lists the gone item and the new one: the new one is the entry's.
        assert_eq!(entry().get_secret().unwrap(), b"one");
        entry().set_secret(b"two").unwrap();
        assert_eq!(
            keyring.lock().unwrap().made.len(),
            1,
            "written in place, not made again"
        );
        assert_eq!(entry().get_secret().unwrap(), b"two");
        entry().delete_credential().unwrap();
        assert!(matches!(entry().get_secret(), Err(Error::NoEntry)));
        assert!(matches!(entry().delete_credential(), Err(Error::NoEntry)));
    }

    #[test]
    fn a_locked_item_among_gone_ones_is_never_replaced() {
        let (keyring, store) = stale_keyring();
        let entry = store.build("featherplay-test", "dummy", None).unwrap();
        entry.set_secret(b"original").unwrap();
        keyring.lock().unwrap().locked = true;
        assert!(matches!(entry.get_secret(), Err(Error::NoStorageAccess(_))));
        assert!(matches!(
            entry.set_secret(b"new"),
            Err(Error::NoStorageAccess(_))
        ));
        assert!(matches!(
            entry.delete_credential(),
            Err(Error::NoStorageAccess(_))
        ));
        keyring.lock().unwrap().locked = false;
        assert_eq!(entry.get_secret().unwrap(), b"original");
        assert_eq!(keyring.lock().unwrap().made.len(), 1);
    }

    #[test]
    fn a_gone_item_read_or_deleted_is_no_entry() {
        let (keyring, store) = stale_keyring();
        let entry = store.build("featherplay-test", "dummy#1", None).unwrap();
        assert!(matches!(entry.get_secret(), Err(Error::NoEntry)));
        assert!(matches!(entry.delete_credential(), Err(Error::NoEntry)));
        assert!(keyring.lock().unwrap().made.is_empty());
    }
}
