//! Saves to the Keychain and waits until that is done. Exact's `Store::set` answers before the host has
//! written and tells nobody of a failure, but whether a license was saved decides what happens to its
//! Activation. So this writes under Exact's lease on the secret, which reports the result, and then brings
//! the store's copy up to date. A refused write leaves the lease's fence up: the next save under a lease
//! replaces the item whole, so every save of an item goes through here.
use exact_runner::{SharedSecrets, Store};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Duration;

/// Only another running copy of Dashflow saving at the same moment makes a lease wait.
const PATIENCE: Duration = Duration::from_secs(2);

static SECRETS: Mutex<Option<Arc<dyn SharedSecrets>>> = Mutex::new(None);

/// Takes the host's secrets, before any source answers.
pub fn configure(secrets: Arc<dyn SharedSecrets>) {
    *SECRETS.lock().unwrap_or_else(PoisonError::into_inner) = Some(secrets);
}

/// Keeps `value` under `name`, or deletes it. An error names no value.
pub fn save(store: &mut Store, name: &str, value: Option<&str>) -> Result<(), String> {
    let secrets = SECRETS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or("the host has no Keychain")?;
    let (wake, woken) = mpsc::channel();
    let mut wait = secrets.acquire(name, Arc::new(move || _ = wake.send(())));
    let lease = loop {
        if let Some(lease) = wait.take() {
            break lease?;
        }
        woken
            .recv_timeout(PATIENCE)
            .map_err(|_| "the Keychain item is in use")?;
    };
    lease.write(value)?;
    lease.finish()?;
    match value {
        Some(value) => store.set_durable(name, value),
        None => store.forget_durable(name),
    }
    .map_err(|_| "the store refused the item".into())
}
