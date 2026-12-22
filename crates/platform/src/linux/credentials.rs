//! The Secret Service store behind `keyring-core`: GNOME Keyring, KWallet, or whichever
//! program owns `org.freedesktop.secrets` on the session bus (`zbus-secret-service-keyring-store`).
//!
//! Items go in the default collection (the login keyring), which the desktop unlocks at
//! login; a locked one makes the service ask for its password itself. Any program running as
//! this user can read them, as on Windows.
//!
//! The service is reached once, on first use, and the answer kept for the run: with no
//! session bus, or no answer from the Secret Service on it, [`store`] is an error that says so, every secret
//! is refused, and the app keeps a sign-in for this run only (in memory: nothing is ever
//! written to a plain file). [`available`] is that answer, and
//! `supports(Feature::SecretStorage)` reads it.
//!
//! The store is wrapped so that a keyring which lists an item it no longer has doesn't fail
//! every write: see `stale.rs`.

mod stale;

use std::sync::{Arc, OnceLock, mpsc};
use std::time::Duration;

use keyring_core::{CredentialStore, Error};
use zbus_secret_service_keyring_store::Store;

/// The modifiers every entry is made with: none (items get the store's label,
/// `keyring:{user}@{service}`, and go in the default collection).
pub const MODIFIERS: &[(&str, &str)] = &[];

/// The most bytes one entry's secret holds. Windows' limit, so a value splits the same way
/// on every OS.
pub const MAX_SECRET_BYTES: usize = 2560;

/// The store opens its own D-Bus connection without our session bus's method timeout.
/// Only bound the initial session negotiation. Looking up an item or writing one can
/// legitimately wait for the user to unlock the collection.
fn connect<T: Send + 'static>(
    timeout: Duration,
    open: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("featherplay-keyring-open".into())
        .spawn(move || {
            let _ = tx.send(open().map_err(|e| no_service(&e)));
        })
        .map_err(|e| format!("couldn't start Secret Service connection: {e}"))?;
    // A late answer is dropped. Only the caller can install the store, and the OnceLock
    // below limits even a permanently silent service to one worker for the whole run.
    rx.recv_timeout(timeout).map_err(|e| match e {
        mpsc::RecvTimeoutError::Timeout => "Secret Service didn't answer in time".to_owned(),
        mpsc::RecvTimeoutError::Disconnected => "Secret Service connection interrupted".to_owned(),
    })?
}

/// The Secret Service, reached on first use; or why it couldn't be.
fn opened() -> &'static Result<Arc<CredentialStore>, String> {
    static STORE: OnceLock<Result<Arc<CredentialStore>, String>> = OnceLock::new();
    STORE.get_or_init(|| {
        let store =
            connect(Duration::from_secs(5), Store::new).inspect_err(|why| log::warn!("{why}"))?;
        Ok(Arc::new(stale::Store::new(
            store,
            Arc::new(stale::ServiceCreate::default()),
        )))
    })
}

/// What the log and Copy diagnostics say when there's no store: the service's own error,
/// which holds no secret (no secret has been sent yet).
fn no_service(e: &Error) -> String {
    format!("no Secret Service (GNOME Keyring, KWallet) on the session bus: {e}")
}

/// The OS's credential store, the Secret Service, to make `keyring-core`'s default; an
/// error with the reason when there's none.
pub fn store() -> Result<Arc<CredentialStore>, Error> {
    match opened() {
        Ok(store) => Ok(store.clone()),
        Err(why) => Err(Error::NoStorageAccess(why.clone().into())),
    }
}

/// A Secret Service answered on the session bus: secrets are kept across runs.
pub fn available() -> bool {
    opened().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    use keyring_core::Entry;

    #[test]
    fn a_silent_service_cannot_block_startup_or_install_a_late_answer() {
        let (resume, wait) = mpsc::channel();
        let (store, dropped) = mpsc::channel::<()>();
        let result = connect(Duration::ZERO, move || {
            wait.recv().unwrap();
            Ok(store)
        });
        assert!(result.unwrap_err().contains("didn't answer"));
        resume.send(()).unwrap();
        assert_eq!(
            dropped.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn opening_the_service_does_not_wait_for_an_unlock() {
        // The connection succeeds. Its first operation still needs a user response.
        let (unlock, locked) = mpsc::channel();
        let store = connect(Duration::from_secs(5), move || Ok(locked)).unwrap();
        unlock.send("ready").unwrap();
        assert_eq!(store.recv().unwrap(), "ready");
    }

    /// A dummy entry through the real Secret Service: stored, read back, deleted. The
    /// service and user are this test's own, so nothing of the app's is touched.
    /// `cargo nextest run -p featherplay-platform --lib --run-ignored only -E 'test(live_secret_service)'`
    #[test]
    #[ignore = "writes a dummy item to the session's Secret Service"]
    fn live_secret_service_stores_reads_and_deletes_a_dummy_entry() {
        assert!(available(), "no Secret Service: {:?}", store().err());
        // As the store crate makes its entries: keyring-core's default store, the modifiers.
        keyring_core::set_default_store(store().unwrap());
        let modifiers: HashMap<&str, &str> = MODIFIERS.iter().copied().collect();
        let entry = || Entry::new_with_modifiers("featherplay-test", "dummy", &modifiers).unwrap();
        let secret = "k=v; ".repeat(400) + "é";
        entry().set_secret(secret.as_bytes()).unwrap();
        assert_eq!(entry().get_secret().unwrap(), secret.as_bytes());
        // A second write replaces the first, as on Windows.
        entry().set_secret(b"short").unwrap();
        assert_eq!(entry().get_secret().unwrap(), b"short");
        entry().delete_credential().unwrap();
        assert!(matches!(entry().get_secret(), Err(Error::NoEntry)));
        assert!(matches!(entry().delete_credential(), Err(Error::NoEntry)));
    }

    /// A gone item through the real Secret Service: a dummy item is made, found, then deleted,
    /// so the path the search gave is gone, as in a keyring that lists an item it no longer
    /// has. A write there makes the item anew; a read or delete there finds no entry.
    /// `cargo nextest run -p featherplay-platform --lib --run-ignored only -E 'test(live_secret_service)'`
    #[test]
    #[ignore = "writes a dummy item to the session's Secret Service"]
    fn live_secret_service_remakes_an_item_the_keyring_no_longer_has() {
        use keyring_core::api::CredentialStoreApi;

        assert!(available(), "no Secret Service: {:?}", store().err());
        let (service, user) = ("featherplay-test", "gone");
        let plain = Store::new().unwrap();
        plain
            .build(service, user, None)
            .unwrap()
            .set_secret(b"old")
            .unwrap();
        let spec = HashMap::from([("service", service), ("username", user)]);
        let [held]: [Entry; 1] = plain.search(&spec).unwrap().try_into().unwrap();
        plain
            .build(service, user, None)
            .unwrap()
            .delete_credential()
            .unwrap();
        // The service's own answer for the gone item.
        let e = held.get_secret().unwrap_err();
        assert!(stale::is_missing_item(&e), "{e}");

        let healing = Entry::new_with_credential(Arc::new(stale::Healing {
            entry: held,
            label: format!("keyring:{user}@{service}"),
            service: service.to_owned(),
            user: user.to_owned(),
            create: Arc::new(stale::ServiceCreate::default()),
        }));
        assert!(matches!(healing.get_secret(), Err(Error::NoEntry)));
        assert!(matches!(healing.delete_credential(), Err(Error::NoEntry)));
        healing.set_secret(b"new").unwrap();
        // Found by the plain store's search: one item, the new secret, the store's label.
        let found = plain.build(service, user, None).unwrap();
        assert_eq!(found.get_secret().unwrap(), b"new");
        let label = found
            .as_any()
            .downcast_ref::<zbus_secret_service_keyring_store::cred::Specifier>();
        assert_eq!(
            label.unwrap().get_label().unwrap(),
            format!("keyring:{user}@{service}")
        );
        found.delete_credential().unwrap();
        assert!(matches!(found.get_secret(), Err(Error::NoEntry)));
    }

    /// The test below runs in a child process of this test program, so the session bus it
    /// can't reach is that process's alone.
    #[test]
    fn with_no_session_bus_nothing_is_kept_and_the_error_says_why() {
        let exe = std::env::current_exe().unwrap();
        let out = std::process::Command::new(exe)
            .args([
                "linux::credentials::tests::without_a_bus",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                "unix:path=/nonexistent/featherplay-test-bus",
            )
            .env_remove("XDG_RUNTIME_DIR")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{said}");
        // The child really ran the test (a filter that matches nothing passes too).
        assert!(said.contains("1 passed"), "{said}");
    }

    #[test]
    #[ignore = "run by the test above, with a session bus that isn't there"]
    fn without_a_bus() {
        assert!(!available());
        assert!(!crate::supports(crate::Feature::SecretStorage));
        let Err(e) = store() else {
            panic!("a store without a session bus")
        };
        assert!(matches!(e, Error::NoStorageAccess(_)), "{e:?}");
        assert!(e.to_string().contains("no Secret Service"), "{e}");
    }
}
