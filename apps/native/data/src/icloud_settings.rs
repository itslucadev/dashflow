//! iCloud sync of the appearance settings with `NSUbiquitousKeyValueStore`.
//!
//! This is the Swift recipe for the key-value store: `synchronize` when sync starts, one observer
//! for `NSUbiquitousKeyValueStoreDidChangeExternallyNotification`, and a reaction to each change
//! reason (server change, initial sync, quota violation, account change). The settings themselves
//! are runner-owned state (`state ... persist`), so the Contract is the only writer of them:
//!
//! - Inbound: the `icloudSettings` resource returns the valid remote values with a revision. The
//!   revision grows with every answer, so the Contract's `adoptSettings` task runs for each
//!   snapshot and applies only the keys listed in `present`.
//! - Outbound: the `pushSettings` mutation carries the current local values. A key is written to
//!   the store only when it differs, so applying a remote change never echoes back (the store does
//!   not notify for its own writes either). A payload built before the newest snapshot was adopted
//!   names an older revision and is dropped, so a stale local value never overwrites a newer remote
//!   one.
//!
//! With sync switched on and nothing in the store, the first push uploads the local values; with
//! values already in the store they win. A store written by a newer schema is left alone.
//! `icloudSync` itself is not a synced key.
use block2::RcBlock;
use exact_runner::{Native, Value};
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_foundation::{NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSString};
use std::{
    ptr::NonNull,
    sync::{Mutex, Once},
};

/// Announced when the store changed from another device (or the account changed), so the resource
/// answers again.
pub const TOPIC: &str = "settings.sync";

const SCHEMA_KEY: &str = "settings.schema";
const SCHEMA: f64 = 1.0;
const PREFIX: &str = "settings.";

const CHANGE_NOTIFICATION: &str = "NSUbiquitousKeyValueStoreDidChangeExternallyNotification";
const REASON_KEY: &str = "NSUbiquitousKeyValueStoreChangeReasonKey";
const REASON_QUOTA: i64 = 2;

/// What a synced key may hold. Anything else in the store is ignored.
enum Kind {
    Choice(&'static [&'static str]),
    Set(&'static [f64]),
    Range(f64, f64),
    Flag,
}

/// The synced keys, in the order of the `SyncedSettings` shape in `app.contract`. Appearance only:
/// shortcuts, module switches, paths, hidden and excluded apps and permissions stay on the Mac.
const KEYS: &[(&str, Kind)] = &[
    ("tone", Kind::Set(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0])),
    ("emojiColumns", Kind::Set(&[6.0, 7.0, 8.0, 9.0, 10.0])),
    ("animationsEnabled", Kind::Flag),
    ("compactMode", Kind::Flag),
    ("appearance", Kind::Choice(&["system", "light", "dark"])),
    ("launcherTheme", Kind::Choice(&["glass", "light", "dark"])),
    (
        "interfaceSize",
        Kind::Choice(&["standard", "large", "larger"]),
    ),
    ("clipShape", Kind::Choice(&["sharp", "soft", "round"])),
    ("clipMaterial", Kind::Choice(&["glass", "solid"])),
    (
        "clipLocation",
        Kind::Choice(&["bottom", "top", "left", "right", "center"]),
    ),
    ("clipMargin", Kind::Set(&[0.0, 12.0, 16.0, 24.0])),
    ("clipColumns", Kind::Set(&[1.0, 2.0])),
    (
        "clipMotion",
        Kind::Choice(&["spring", "glide", "zoom", "fade"]),
    ),
    (
        "clipPreset",
        Kind::Choice(&["custom", "focused", "default", "airy", "edge"]),
    ),
    ("cardSize", Kind::Choice(&["small", "medium", "large"])),
    ("clipWidth", Kind::Set(&[0.5, 0.75, 1.0])),
    ("clipPadding", Kind::Set(&[10.0, 14.0, 18.0, 24.0])),
    (
        "clipRetention",
        Kind::Choice(&["day", "week", "month", "3months", "year"]),
    ),
    (
        "switcherStyle",
        Kind::Choice(&["titles", "thumbnails", "appIcons"]),
    ),
    (
        "switcherTitles",
        Kind::Choice(&["windowTitle", "appName", "appNameAndWindowTitle"]),
    ),
    (
        "switcherTruncation",
        Kind::Choice(&["end", "middle", "start"]),
    ),
    ("switcherTitleChars", Kind::Range(4.0, 100.0)),
    ("switcherStatusIcons", Kind::Flag),
    ("switcherSpaceLabels", Kind::Flag),
    ("keycastStyle", Kind::Choice(&["keycaps", "native", "pill"])),
    (
        "keycastBackground",
        Kind::Choice(&["white", "black", "glass"]),
    ),
    ("keycastScale", Kind::Range(12.0, 96.0)),
    ("keycastSeconds", Kind::Range(0.2, 10.0)),
    (
        "keycastPosition",
        Kind::Choice(&["left", "center", "right", "custom"]),
    ),
];

/// A parsed value of a synced key.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Text(String),
    Number(f64),
    Flag(bool),
}

impl Kind {
    /// The value if it is one this key accepts.
    fn valid(&self, item: Item) -> Option<Item> {
        let ok = match (self, &item) {
            (Kind::Choice(allowed), Item::Text(text)) => allowed.contains(&text.as_str()),
            (Kind::Set(allowed), Item::Number(n)) => allowed.iter().any(|a| same(*a, *n)),
            (Kind::Range(low, high), Item::Number(n)) => {
                n.is_finite() && (*low..=*high).contains(n)
            }
            (Kind::Flag, Item::Flag(_)) => true,
            _ => false,
        };
        ok.then_some(item)
    }

    /// What the shape carries for a key the store does not have.
    fn placeholder(&self) -> Value {
        match self {
            Kind::Choice(_) => Value::str(""),
            Kind::Set(_) | Kind::Range(..) => Value::Number(0.0),
            Kind::Flag => Value::Bool(false),
        }
    }

    /// A local value as the Contract writes it into the payload (`key=value`).
    fn parse(&self, text: &str) -> Option<Item> {
        let item = match self {
            Kind::Choice(_) => Item::Text(text.to_string()),
            Kind::Set(_) | Kind::Range(..) => Item::Number(text.parse().ok()?),
            Kind::Flag => Item::Flag(match text {
                "true" | "1" => true,
                "false" | "0" => false,
                _ => return None,
            }),
        };
        self.valid(item)
    }
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

struct State {
    revision: u64,
    error: String,
    /// The store is owned by another iCloud account or a newer Dashflow wrote it.
    ignored: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    revision: 0,
    error: String::new(),
    ignored: false,
});
static OBSERVE: Once = Once::new();

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn log(message: &str) {
    super::cloud_sync::log(&format!("settings {message}"));
}

fn store() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"NSUbiquitousKeyValueStore")?;
    // SAFETY: A class method without arguments that returns the shared store.
    unsafe { msg_send![class, defaultStore] }
}

fn namespaced(key: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{PREFIX}{key}"))
}

/// Asks the system to bring the store up to date (documented to call once at launch).
fn synchronize(store: &AnyObject) {
    // SAFETY: Documented instance method.
    let _: Bool = unsafe { msg_send![store, synchronize] };
}

fn read(store: &AnyObject, key: &str, kind: &Kind) -> Option<Item> {
    let name = namespaced(key);
    // SAFETY: Documented accessor; returns an object of the stored property-list type or nil.
    let object: Option<Retained<AnyObject>> = unsafe { msg_send![store, objectForKey: &*name] };
    let object = object?;
    let item = match kind {
        Kind::Choice(_) => Item::Text(object.downcast::<NSString>().ok()?.to_string()),
        Kind::Set(_) | Kind::Range(..) => {
            let number = object.downcast::<NSNumber>().ok()?;
            // SAFETY: Plain accessor on an NSNumber.
            Item::Number(unsafe { msg_send![&*number, doubleValue] })
        }
        Kind::Flag => {
            let number = object.downcast::<NSNumber>().ok()?;
            // SAFETY: Plain accessor on an NSNumber.
            let flag: Bool = unsafe { msg_send![&*number, boolValue] };
            Item::Flag(flag.as_bool())
        }
    };
    kind.valid(item)
}

fn write(store: &AnyObject, key: &str, item: &Item) {
    let name = namespaced(key);
    // SAFETY: Documented setters with the matching Objective-C argument types.
    unsafe {
        match item {
            Item::Text(text) => {
                let value = NSString::from_str(text);
                let _: () = msg_send![store, setString: &*value, forKey: &*name];
            }
            Item::Number(number) => {
                let _: () = msg_send![store, setDouble: *number, forKey: &*name];
            }
            Item::Flag(flag) => {
                let _: () = msg_send![store, setBool: Bool::new(*flag), forKey: &*name];
            }
        }
    }
}

fn schema(store: &AnyObject) -> Option<f64> {
    let name = NSString::from_str(SCHEMA_KEY);
    // SAFETY: Documented accessor.
    let object: Option<Retained<AnyObject>> = unsafe { msg_send![store, objectForKey: &*name] };
    let number = object?.downcast::<NSNumber>().ok()?;
    // SAFETY: Plain accessor on an NSNumber.
    Some(unsafe { msg_send![&*number, doubleValue] })
}

fn write_schema(store: &AnyObject) {
    let name = NSString::from_str(SCHEMA_KEY);
    // SAFETY: Documented setter.
    let _: () = unsafe { msg_send![store, setDouble: SCHEMA, forKey: &*name] };
}

/// Observes the external-change notification once. The reasons follow the documentation: a server
/// change and the first sync after launch carry new values, an account change swaps the whole
/// store, and a quota violation means this Mac's writes are not all kept.
fn observe(native: &Native) {
    OBSERVE.call_once(|| {
        let native = native.clone();
        let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
            // SAFETY: The notification is valid for the duration of the call.
            let info: Option<Retained<NSDictionary<NSString, AnyObject>>> =
                unsafe { notification.as_ref() }.userInfo().map(|info| {
                    // SAFETY: The user info is a dictionary of string keys.
                    unsafe { Retained::cast_unchecked(info) }
                });
            let reason = info
                .and_then(|info| info.objectForKey(&NSString::from_str(REASON_KEY)))
                .and_then(|value| value.downcast::<NSNumber>().ok())
                // SAFETY: Plain accessor on an NSNumber.
                .map(|number| unsafe { msg_send![&*number, longLongValue] })
                .unwrap_or(-1_i64);
            log(&format!("external change, reason {reason}"));
            {
                let mut state = lock(&STATE);
                state.error = if reason == REASON_QUOTA {
                    "iCloud storage is full, so some settings may not sync.".to_string()
                } else {
                    String::new()
                };
            }
            native.changed(TOPIC);
        });
        let center = NSNotificationCenter::defaultCenter();
        let name = NSString::from_str(CHANGE_NOTIFICATION);
        // SAFETY: A documented notification name; the block owns what it captures and the observer
        // lives for the process, so the token is leaked on purpose.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
        };
        std::mem::forget(token);
    });
}

/// The `icloudSettings` resource: the valid values in the store with a revision that grows with
/// every answer. Without the entitlement or in an agent run the store is not touched.
pub fn answer(native: &Native) -> Value {
    let mut present = Vec::new();
    let mut values = Vec::new();
    let mut error = String::new();
    let revision;
    match store().filter(|_| super::cloud_sync::allowed()) {
        Some(store) => {
            observe(native);
            synchronize(&store);
            let newer = schema(&store).is_some_and(|version| version > SCHEMA);
            {
                let mut state = lock(&STATE);
                state.revision += 1;
                state.ignored = newer;
                if newer {
                    state.error = "These settings come from a newer Dashflow.".to_string();
                }
                revision = state.revision;
                error = state.error.clone();
            }
            for (key, kind) in KEYS {
                let item = if newer { None } else { read(&store, key, kind) };
                match item {
                    Some(item) => {
                        present.push(Value::str(key));
                        values.push(match item {
                            Item::Text(text) => Value::str(&text),
                            Item::Number(number) => Value::Number(number),
                            Item::Flag(flag) => Value::Bool(flag),
                        });
                    }
                    None => values.push(kind.placeholder()),
                }
            }
            log(&format!(
                "answer revision {revision}, {} remote keys",
                present.len()
            ));
        }
        None => {
            revision = 0;
            values.extend(KEYS.iter().map(|(_, kind)| kind.placeholder()));
        }
    }
    let mut record = vec![
        Value::Number(revision as f64),
        Value::str(&error),
        Value::list(present),
    ];
    record.extend(values);
    Value::record(record)
}

/// The `pushSettings` mutation. The payload is `r=<revision the Contract adopted>` followed by one
/// `key=value` line per synced key. Only differing values are written.
pub fn push(payload: &str) -> Result<(), String> {
    let Some(store) = store().filter(|_| super::cloud_sync::allowed()) else {
        return Ok(());
    };
    let mut adopted = None;
    let mut local = Vec::new();
    for line in payload.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key == "r" {
            adopted = value.parse::<u64>().ok();
        } else if let Some((name, kind)) = KEYS.iter().find(|(name, _)| *name == key)
            && let Some(item) = kind.parse(value)
        {
            local.push((*name, kind, item));
        }
    }
    {
        let state = lock(&STATE);
        if state.ignored || adopted != Some(state.revision) {
            // A newer snapshot is waiting to be adopted: these values are older than the store.
            log(&format!(
                "push dropped, adopted {adopted:?}, current {}",
                state.revision
            ));
            return Ok(());
        }
    }
    let mut written = 0;
    for (key, kind, item) in local {
        if read(&store, key, kind).as_ref() != Some(&item) {
            write(&store, key, &item);
            written += 1;
        }
    }
    if schema(&store) != Some(SCHEMA) {
        write_schema(&store);
    }
    if written > 0 {
        synchronize(&store);
    }
    log(&format!("push wrote {written} keys"));
    Ok(())
}

/// "Sync now": asks the store to synchronize and makes the Contract read it again.
pub fn sync_now(native: &Native) {
    if let Some(store) = store().filter(|_| super::cloud_sync::allowed()) {
        synchronize(&store);
    }
    super::cloud_sync::sync_now();
    native.changed(TOPIC);
}
