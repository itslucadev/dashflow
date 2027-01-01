//! iCloud sync of the clipboard history (clips, pins, pinboards) with `CKSyncEngine`.
//!
//! This follows Apple's sample app (`sample-cloudkit-sync-engine`) and the WWDC23 session "Sync to
//! iCloud with CKSyncEngine": one private-database zone, one `CKRecord` per clip and per pinboard,
//! the engine's serialized state persisted on every `stateUpdate`, pending changes handed to the
//! engine's state, and the batch of records built on demand from the local database. There is no
//! custom protocol: the engine does scheduling, retries, push registration and change tokens.
//!
//! One worker thread owns the single engine. It starts and stops with the `icloudWork` resource,
//! keeps the delegate alive (the engine holds it weakly) and serves three kinds of messages: a local
//! change (hand `sync_pending` to the engine), a fetch (app activation, wake, the 15 minute timer)
//! and stop. The delegate runs on CloudKit's threads and has its own SQLite connection.
//!
//! A clip's representations travel in ONE `CKAsset` (a record is limited to 1 MB, a clip may be
//! 64 MB). Retention is local: expiry never sends a delete, and a received clip older than the
//! local retention is not stored. A deletion made by the user is the one thing that propagates, and
//! it wins over an edit made elsewhere.
use super::{
    clipboard::{self, Item, Rep},
    license,
};
use block2::RcBlock;
use exact_runner::{Native, Value};
use objc2::{
    AnyThread, ClassType, DefinedClass, Message, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSApplicationDidBecomeActiveNotification, NSWorkspace, NSWorkspaceDidWakeNotification,
};
use objc2_cloud_kit::{
    CKAccountStatus, CKAsset, CKContainer, CKDatabase, CKErrorCode,
    CKFetchRecordZoneChangesConfiguration, CKFetchRecordZoneChangesOperation, CKRecord, CKRecordID,
    CKRecordValue, CKRecordZone, CKRecordZoneID, CKServerChangeToken, CKSyncEngine,
    CKSyncEngineAccountChangeType, CKSyncEngineConfiguration, CKSyncEngineDelegate,
    CKSyncEngineEvent, CKSyncEngineEventType, CKSyncEngineFetchChangesOptions,
    CKSyncEngineFetchChangesScope, CKSyncEnginePendingDatabaseChange,
    CKSyncEnginePendingRecordZoneChange, CKSyncEnginePendingRecordZoneChangeType,
    CKSyncEnginePendingZoneSave, CKSyncEngineRecordZoneChangeBatch, CKSyncEngineSendChangesContext,
    CKSyncEngineStateSerialization,
};
use objc2_foundation::{
    NSArray, NSData, NSDate, NSDictionary, NSError, NSKeyedArchiver, NSKeyedUnarchiver,
    NSNotification, NSNotificationCenter, NSNumber, NSObject, NSQualityOfService, NSSet, NSString,
    NSURL,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::PathBuf,
    ptr::NonNull,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

unsafe extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
    fn dlopen(path: *const std::ffi::c_char, mode: i32) -> *mut std::ffi::c_void;
    fn dlsym(handle: *mut std::ffi::c_void, name: *const std::ffi::c_char)
    -> *mut std::ffi::c_void;
}

const RTLD_LAZY: i32 = 1;

/// Loads CloudKit by path and returns its handle. The Swift host links no CloudKit, and a `#[link]`
/// on a Rust static library does not reach its link line, so nothing may reference a CloudKit symbol
/// directly: classes are found by the runtime once loaded and the exported constants through `dlsym`.
fn cloudkit() -> usize {
    static HANDLE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *HANDLE.get_or_init(|| {
        // SAFETY: A system framework path; the handle is intentionally kept open for the process.
        unsafe {
            dlopen(
                c"/System/Library/Frameworks/CloudKit.framework/CloudKit".as_ptr(),
                RTLD_LAZY,
            ) as usize
        }
    })
}

/// An exported `NSString` constant of CloudKit (`CKErrorDomain` and the like), or `fallback`.
fn constant(name: &std::ffi::CStr, fallback: &str) -> Retained<NSString> {
    let handle = cloudkit();
    // SAFETY: The symbol is a `NSString * const`, so the address holds a pointer to a live string.
    unsafe {
        let address = dlsym(handle as *mut _, name.as_ptr()) as *const *mut NSString;
        if !address.is_null()
            && let Some(string) = Retained::retain(*address)
        {
            return string;
        }
    }
    NSString::from_str(fallback)
}

fn error_domain() -> Retained<NSString> {
    constant(c"CKErrorDomain", "CKErrorDomain")
}

/// A CloudKit error with this code.
fn is_ck_error(error: &NSError, code: CKErrorCode) -> bool {
    error.code() == code.0 && error.domain().to_string() == error_domain().to_string()
}

const QOS_CLASS_UTILITY: u32 = 0x11;

/// Announced when a fetch changed clips or pinboards, so the shelf and the pinboards read again.
pub const TOPIC: &str = "clipboard.sync";
/// Announced when the account status, the last sync, the last error or the pending count changed.
pub const STATUS_TOPIC: &str = "clipboard.sync.status";

const CONTAINER: &str = "iCloud.app.lucabecker.dashflow";
const ZONE: &str = "Clipboard";
const CLIP: &str = "Clip";
const BOARD: &str = "Board";
/// Records handed to the engine per batch.
const BATCH: usize = 50;
/// A longer text is only in the asset, so the record stays well under CloudKit's 1 MB limit.
const INLINE_TEXT: usize = 100_000;
/// The fetch that backs up silent pushes, which are not guaranteed to arrive.
const FALLBACK: Duration = Duration::from_secs(15 * 60);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn upcast<T>(value: &T) -> &AnyObject {
    // SAFETY: Every Objective-C object reference is a valid `AnyObject` reference.
    unsafe { &*(value as *const T as *const AnyObject) }
}

// ----------------------------------------------------------------------------------------------
// Status and control
// ----------------------------------------------------------------------------------------------

struct Status {
    account: String,
    last_sync: Option<i64>,
    error: String,
    running: bool,
}

static STATUS: Mutex<Status> = Mutex::new(Status {
    account: String::new(),
    last_sync: None,
    error: String::new(),
    running: false,
});
static PENDING: AtomicI64 = AtomicI64::new(0);
static RETENTION: Mutex<String> = Mutex::new(String::new());
/// Serializes workers, so a worker that is stopping has released the engine before the next starts.
static RUN: Mutex<()> = Mutex::new(());
static WORKER: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
/// A zone pull is in flight; the next trigger waits for it instead of starting a second one.
static PULLING: AtomicBool = AtomicBool::new(false);
/// Bumped when what a pull in flight would write no longer belongs: the worker stopped, the account
/// changed or the zone was lost. A pull applies nothing once the value it started with is gone.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Makes every pull in flight stale. Called with the database lock held where the caller also
/// resets sync state, so a pull either finished before the reset or sees the new generation.
fn invalidate_pulls() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

fn is_current(generation: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) == generation
}

enum Msg {
    Local,
    Fetch,
    /// "Sync now" in the settings: like a fetch, and the engine is also asked to send.
    SyncNow,
    Stop,
}

fn retention() -> String {
    lock(&RETENTION).clone()
}

/// The status the settings tab shows: account, last successful sync, last error, pending changes.
pub fn status() -> Value {
    let status = lock(&STATUS);
    let last = status
        .last_sync
        .map(clipboard::observed_at)
        .unwrap_or_default();
    Value::record(vec![
        Value::str(&status.account),
        Value::str(&last),
        Value::str(&status.error),
        Value::Number(PENDING.load(Ordering::SeqCst) as f64),
        Value::Bool(status.running),
    ])
}

/// Diagnostics for end-to-end runs: appended to the file named by `DASHFLOW_ICLOUD_LOG`.
pub(crate) fn log(message: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("DASHFLOW_ICLOUD_LOG")
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = writeln!(file, "{} {message}", clipboard::now_ms());
    }
}

fn set_error(native: &Native, message: String) {
    log(&format!("error: {message}"));
    lock(&STATUS).error = message;
    native.changed(STATUS_TOPIC);
}

fn synced(native: &Native) {
    {
        let mut status = lock(&STATUS);
        status.last_sync = Some(clipboard::now());
        status.error.clear();
    }
    native.changed(STATUS_TOPIC);
}

fn describe(error: &NSError) -> String {
    format!("{} ({})", error.localizedDescription(), error.code())
}

/// Whether anything may be exchanged with iCloud, clips or settings: it needs the Pro Features. Sync
/// also never runs from an agent's test run unless an end-to-end run asks for it explicitly.
pub(crate) fn allowed() -> bool {
    license::unlocked()
        && (std::env::var_os("EXACT_AGENT").is_none()
            || std::env::var("DASHFLOW_ICLOUD_E2E").is_ok_and(|v| v == "1"))
}

/// Starts or stops the engine with the `icloudWork` resource and says which. `on` is the person's switch;
/// without the Pro Features the engine stops whatever it says. Stopping keeps the engine's state, the
/// local clips and the zone, and local changes wait in `sync_pending` for the next start. A changed
/// retention is picked up by the running engine.
pub fn configure(on: bool, retention: &str, native: &Native) -> bool {
    *lock(&RETENTION) = retention.to_string();
    let on = on && license::unlocked();
    let mut worker = lock(&WORKER);
    if on {
        if worker.is_some() || !allowed() {
            return on;
        }
        let (tx, rx) = channel();
        let native = native.clone();
        let spawned = std::thread::Builder::new()
            .name("clipboard-icloud".into())
            .spawn(move || run(rx, native));
        if spawned.is_ok() {
            *worker = Some(tx);
        }
    } else if let Some(tx) = worker.take() {
        invalidate_pulls();
        let _ = tx.send(Msg::Stop);
    }
    on
}

/// Hands a message to the running worker. A no-op while sync is off.
fn tell(message: Msg) {
    if let Some(tx) = lock(&WORKER).as_ref() {
        let _ = tx.send(message);
    }
}

/// "Sync now": fetch the zone and send what is pending. A no-op while sync is off.
pub fn sync_now() {
    tell(Msg::SyncNow);
}

/// The clipboard shelf opened: fetch what the other Macs changed. Without push notifications this
/// is when fresh clips matter; the accessory app rarely becomes active. A no-op while sync is off.
pub fn fetch_now() {
    tell(Msg::Fetch);
}

/// A local change was committed: hand it to the engine. A no-op while sync is off.
pub fn local_changed() {
    tell(Msg::Local);
}

// ----------------------------------------------------------------------------------------------
// The delegate
// ----------------------------------------------------------------------------------------------

struct Ctx {
    native: Native,
    db: Mutex<Connection>,
    /// Where assets are written until CloudKit has uploaded them.
    assets: PathBuf,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "DashflowSyncEngineDelegate"]
    #[ivars = Arc<Ctx>]
    struct SyncDelegate;

    unsafe impl NSObjectProtocol for SyncDelegate {}

    unsafe impl CKSyncEngineDelegate for SyncDelegate {
        #[unsafe(method(syncEngine:handleEvent:))]
        fn sync_engine_handle_event(&self, engine: &CKSyncEngine, event: &CKSyncEngineEvent) {
            // SAFETY: Plain accessor.
            log(&format!("event {}", unsafe { event.r#type() }.0));
            autoreleasepool(|_| handle_event(self.ivars(), engine, event));
        }

        #[unsafe(method_id(syncEngine:nextRecordZoneChangeBatchForContext:))]
        fn sync_engine_next_batch(
            &self,
            engine: &CKSyncEngine,
            context: &CKSyncEngineSendChangesContext,
        ) -> Option<Retained<CKSyncEngineRecordZoneChangeBatch>> {
            next_batch(self.ivars(), engine, context)
        }
    }
);

impl SyncDelegate {
    fn new(ctx: Arc<Ctx>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ctx);
        // SAFETY: `NSObject`'s designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

// ----------------------------------------------------------------------------------------------
// Worker
// ----------------------------------------------------------------------------------------------

fn run(rx: Receiver<Msg>, native: Native) {
    let _run = lock(&RUN);
    // SAFETY: Lowers the priority of this thread only.
    unsafe { pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0) };
    // Switched off again while this worker waited for the previous one.
    if matches!(rx.try_recv(), Ok(Msg::Stop)) {
        return;
    }
    autoreleasepool(|_| work(&rx, &native));
    lock(&STATUS).running = false;
    native.changed(STATUS_TOPIC);
}

fn work(rx: &Receiver<Msg>, native: &Native) {
    cloudkit();
    let db = match clipboard::open(&clipboard::directory()) {
        Ok(db) => db,
        Err(error) => return set_error(native, error),
    };
    // From now on every local change is also written to `sync_pending`.
    clipboard::track_changes(true);
    let assets = std::env::temp_dir().join("dashflow-icloud-assets");
    let _ = std::fs::remove_dir_all(&assets);
    let _ = std::fs::create_dir_all(&assets);
    let state = load_state(&db);
    let first = state.is_none();
    let ctx = Arc::new(Ctx {
        native: native.clone(),
        db: Mutex::new(db),
        assets,
    });
    // The configuration holds the delegate weakly, so this binding keeps it alive.
    let delegate = SyncDelegate::new(ctx.clone());
    // SAFETY: Documented CloudKit initializers; the container identifier is the app's entitlement.
    let (container, database, engine) = unsafe {
        let container = CKContainer::containerWithIdentifier(&NSString::from_str(CONTAINER));
        let database = container.privateCloudDatabase();
        let configuration = CKSyncEngineConfiguration::initWithDatabase_stateSerialization_delegate(
            CKSyncEngineConfiguration::alloc(),
            &database,
            state.as_deref(),
            ProtocolObject::from_ref(&*delegate),
        );
        let engine = CKSyncEngine::initWithConfiguration(CKSyncEngine::alloc(), &configuration);
        (container, database, engine)
    };
    lock(&STATUS).running = true;
    native.changed(STATUS_TOPIC);
    refresh_account(&container, native);
    if first {
        // Without state the engine also reports a sign-in; both paths are idempotent.
        save_zone(&engine);
        enqueue_all(&ctx, &engine);
    } else {
        // The engine's persisted state may lag behind the flags: hand everything over again.
        let _ = lock(&ctx.db).execute("UPDATE sync_pending SET queued=0", []);
        flush_pending(&ctx, &engine);
    }
    fetch(&engine);
    // The latest pull started; cancelled on stop, as the engine's cancel does not reach it.
    let mut operation = pull(&ctx, &database);

    let observers = observe(rx_sender(), &container, native);
    loop {
        let message = rx.recv_timeout(FALLBACK);
        // Offline Grace can end up to a minute before `license::TOPIC` stops this worker, for example
        // while the Mac sleeps. What is skipped here is sent and fetched after the next start.
        if !allowed() && !matches!(message, Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected)) {
            continue;
        }
        match message {
            Ok(Msg::Local) => {
                while matches!(rx.try_recv(), Ok(Msg::Local)) {}
                flush_pending(&ctx, &engine);
            }
            Ok(message @ (Msg::Fetch | Msg::SyncNow)) => {
                refresh_account(&container, native);
                flush_pending(&ctx, &engine);
                if matches!(message, Msg::SyncNow) {
                    send(&engine);
                }
                fetch(&engine);
                operation = pull(&ctx, &database).or(operation);
            }
            Err(RecvTimeoutError::Timeout) => {
                refresh_account(&container, native);
                flush_pending(&ctx, &engine);
                fetch(&engine);
                operation = pull(&ctx, &database).or(operation);
            }
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    // Deactivation drops the engine and keeps its state, which was persisted on every update.
    let center = NSNotificationCenter::defaultCenter();
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    for (token, on_workspace) in &observers {
        let center = if *on_workspace { &workspace } else { &center };
        // SAFETY: The token was returned by `addObserverForName:...` on this center.
        unsafe { center.removeObserver(upcast(&**token)) };
    }
    // Whatever a pull in flight still delivers is dropped; its completion releases `PULLING`.
    {
        let _db = lock(&ctx.db);
        invalidate_pulls();
    }
    // Cancelling a finished operation does nothing.
    if let Some(operation) = operation {
        operation.cancel();
    }
    // SAFETY: Documented; stops in-flight operations before the engine is released.
    unsafe { engine.cancelOperationsWithCompletionHandler(None) };
    drop(engine);
    drop(delegate);
    let _ = std::fs::remove_dir_all(&ctx.assets);
}

/// The sender the notification observers use to wake the worker.
fn rx_sender() -> Sender<Msg> {
    lock(&WORKER)
        .as_ref()
        .cloned()
        .unwrap_or_else(|| channel().0)
}

type Observer = (Retained<ProtocolObject<dyn NSObjectProtocol>>, bool);

/// Fetch fallbacks next to silent pushes: app activation and system wake. The account
/// notification refreshes the status.
fn observe(tx: Sender<Msg>, container: &CKContainer, native: &Native) -> Vec<Observer> {
    let mut observers: Vec<Observer> = Vec::new();
    let center = NSNotificationCenter::defaultCenter();
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: Documented notification names and observer blocks that outlive their registration:
    // they own what they capture and are removed on stop.
    unsafe {
        let fetch_tx = tx.clone();
        let active = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = fetch_tx.send(Msg::Fetch);
        });
        observers.push((
            center.addObserverForName_object_queue_usingBlock(
                Some(NSApplicationDidBecomeActiveNotification),
                None,
                None,
                &active,
            ),
            false,
        ));
        let wake = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = tx.send(Msg::Fetch);
        });
        observers.push((
            workspace.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidWakeNotification),
                None,
                None,
                &wake,
            ),
            true,
        ));
        let container = container.retain();
        let native = native.clone();
        let changed = RcBlock::new(move |_: NonNull<NSNotification>| {
            refresh_account(&container, &native);
        });
        observers.push((
            center.addObserverForName_object_queue_usingBlock(
                Some(&*constant(
                    c"CKAccountChangedNotification",
                    "CKAccountChangedNotification",
                )),
                None,
                None,
                &changed,
            ),
            false,
        ));
    }
    observers
}

/// Lets the engine fetch what it knows changed in the clipboard zone. Without a silent push (the app
/// has no push entitlement) the engine believes nothing changed and returns without asking the
/// server, so `pull` is what brings another Mac's changes to a running app.
fn fetch(engine: &CKSyncEngine) {
    // The completion handler only reports why a fetch failed; successful fetches surface as events.
    let block = RcBlock::new(|error: *mut NSError| {
        // SAFETY: CloudKit passes nil or a valid error for the duration of the call.
        if let Some(error) = unsafe { error.as_ref() } {
            log(&format!("fetch failed: {}", describe(error)));
        } else {
            log("fetch done");
        }
    });
    // SAFETY: Documented initializers; the options and the block are copied by the call.
    unsafe {
        let zones = NSSet::from_retained_slice(&[zone_id()]);
        let scope = CKSyncEngineFetchChangesScope::initWithZoneIDs(
            CKSyncEngineFetchChangesScope::alloc(),
            Some(&zones),
        );
        let options = CKSyncEngineFetchChangesOptions::initWithScope(
            CKSyncEngineFetchChangesOptions::alloc(),
            Some(&scope),
        );
        engine.fetchChangesWithOptions_completionHandler(&options, Some(&block));
    }
}

/// Asks the engine to send now. Its own scheduling waits for the system to pick a moment, which
/// for an accessory app that is never frontmost can be minutes; a clipboard history should reach the
/// other Macs promptly, and `sendChanges` is the documented way to ask.
fn send(engine: &CKSyncEngine) {
    // SAFETY: Documented; no completion handler.
    unsafe { engine.sendChangesWithCompletionHandler(None) };
}

fn refresh_account(container: &CKContainer, native: &Native) {
    let native = native.clone();
    let block = RcBlock::new(move |status: CKAccountStatus, error: *mut NSError| {
        let text = if status == CKAccountStatus::Available {
            "Signed in"
        } else if status == CKAccountStatus::NoAccount {
            "No iCloud account"
        } else if status == CKAccountStatus::Restricted {
            "iCloud is restricted"
        } else if status == CKAccountStatus::TemporarilyUnavailable {
            "iCloud is temporarily unavailable"
        } else {
            "Could not determine"
        };
        {
            let mut state = lock(&STATUS);
            state.account = text.to_string();
            // SAFETY: CloudKit passes nil or a valid error for the duration of the call.
            if let Some(error) = unsafe { error.as_ref() } {
                state.error = describe(error);
            }
        }
        native.changed(STATUS_TOPIC);
    });
    // SAFETY: Documented; the block is copied by CloudKit.
    unsafe { container.accountStatusWithCompletionHandler(&block) };
}

// ----------------------------------------------------------------------------------------------
// State persistence
// ----------------------------------------------------------------------------------------------

/// The `sync_state` row of the engine's serialized state.
const ENGINE_STATE: i64 = 1;

fn load_state(db: &Connection) -> Option<Retained<CKSyncEngineStateSerialization>> {
    let data: Vec<u8> = db
        .query_row(
            "SELECT data FROM sync_state WHERE id=?1",
            [ENGINE_STATE],
            |r| r.get(0),
        )
        .ok()?;
    let data = NSData::with_bytes(&data);
    // SAFETY: Secure unarchiving restricted to the serialization class.
    let object = unsafe {
        NSKeyedUnarchiver::unarchivedObjectOfClass_fromData_error(
            CKSyncEngineStateSerialization::class(),
            &data,
        )
    }
    .ok()?;
    object.downcast::<CKSyncEngineStateSerialization>().ok()
}

fn store_state(ctx: &Ctx, state: &CKSyncEngineStateSerialization) {
    // SAFETY: The serialization is `NSSecureCoding`.
    let data = unsafe {
        NSKeyedArchiver::archivedDataWithRootObject_requiringSecureCoding_error(upcast(state), true)
    };
    let Ok(data) = data else { return };
    let _ = lock(&ctx.db).execute(
        "INSERT OR REPLACE INTO sync_state(id,data) VALUES(?1,?2)",
        params![ENGINE_STATE, data.to_vec()],
    );
}

/// The pull's own change token for the clipboard zone, next to the engine's state, so an
/// account change, which clears `sync_state`, starts the pull over too.
const PULL_TOKEN: i64 = 2;

fn load_pull_token(db: &Connection) -> Option<Retained<CKServerChangeToken>> {
    let data: Vec<u8> = db
        .query_row(
            "SELECT data FROM sync_state WHERE id=?1",
            [PULL_TOKEN],
            |r| r.get(0),
        )
        .ok()?;
    let data = NSData::with_bytes(&data);
    // SAFETY: Secure unarchiving restricted to the token class.
    let object = unsafe {
        NSKeyedUnarchiver::unarchivedObjectOfClass_fromData_error(
            CKServerChangeToken::class(),
            &data,
        )
    }
    .ok()?;
    object.downcast::<CKServerChangeToken>().ok()
}

fn store_pull_token(db: &Connection, token: Option<&CKServerChangeToken>) {
    let Some(token) = token else {
        let _ = db.execute("DELETE FROM sync_state WHERE id=?1", [PULL_TOKEN]);
        return;
    };
    // SAFETY: The token is `NSSecureCoding`.
    let data = unsafe {
        NSKeyedArchiver::archivedDataWithRootObject_requiringSecureCoding_error(upcast(token), true)
    };
    if let Ok(data) = data {
        let _ = db.execute(
            "INSERT OR REPLACE INTO sync_state(id,data) VALUES(?1,?2)",
            params![PULL_TOKEN, data.to_vec()],
        );
    }
}

/// What a pull received since the last applied batch.
#[derive(Default)]
struct Pulled {
    records: Vec<Retained<CKRecord>>,
    deletions: Vec<(String, String)>,
}

// SAFETY: The records are only handed between the operation's serial callbacks and read, never
// mutated, once applied.
unsafe impl Send for Pulled {}

/// Pulls the clipboard zone's changes since the pull's own token and applies them like the
/// engine's fetches (idempotent with them: `apply_record` keeps the newer side). CKSyncEngine only
/// fetches zones a silent push marked as changed, and pushes need the push entitlement, which the
/// app does not have; even with it they are not guaranteed. Runs on start, activation, wake,
/// "Sync now" and the timer. The first pull without a token reads the whole zone once. Returns the
/// operation it started, `None` while another pull is in flight.
fn pull(
    ctx: &Arc<Ctx>,
    database: &CKDatabase,
) -> Option<Retained<CKFetchRecordZoneChangesOperation>> {
    if PULLING.swap(true, Ordering::SeqCst) {
        return None;
    }
    let started = clipboard::now();
    let (token, generation) = {
        let db = lock(&ctx.db);
        (load_pull_token(&db), GENERATION.load(Ordering::SeqCst))
    };
    let zone = zone_id();
    let pulled = Arc::new(Mutex::new(Pulled::default()));
    let commit = Arc::new(pull_commit(ctx.clone(), pulled.clone(), generation));
    // SAFETY: Documented CloudKit operation; the blocks own what they capture and CloudKit passes
    // valid (or nil where nullable) arguments for the duration of each call.
    unsafe {
        let configuration = CKFetchRecordZoneChangesConfiguration::new();
        configuration.setPreviousServerChangeToken(token.as_deref());
        let configurations = NSDictionary::from_retained_objects(&[&*zone], &[configuration]);
        let operation =
            CKFetchRecordZoneChangesOperation::initWithRecordZoneIDs_configurationsByRecordZoneID(
                CKFetchRecordZoneChangesOperation::alloc(),
                &NSArray::from_retained_slice(&[zone]),
                Some(&configurations),
            );
        let changed = {
            let pulled = pulled.clone();
            RcBlock::new(
                move |_: NonNull<CKRecordID>, record: *mut CKRecord, _: *mut NSError| {
                    if let Some(record) = record.as_ref() {
                        lock(&pulled).records.push(record.retain());
                    }
                },
            )
        };
        operation.setRecordWasChangedBlock(Some(&changed));
        let deleted = {
            let pulled = pulled.clone();
            RcBlock::new(move |id: NonNull<CKRecordID>, kind: NonNull<NSString>| {
                let name = id.as_ref().recordName().to_string();
                lock(&pulled)
                    .deletions
                    .push((name, kind.as_ref().to_string()));
            })
        };
        operation.setRecordWithIDWasDeletedBlock(Some(&deleted));
        let updated = {
            let commit = commit.clone();
            RcBlock::new(
                move |_: NonNull<CKRecordZoneID>,
                      token: *mut CKServerChangeToken,
                      _: *mut NSData| {
                    commit(token.as_ref());
                },
            )
        };
        operation.setRecordZoneChangeTokensUpdatedBlock(Some(&updated));
        let zone_done = {
            let ctx = ctx.clone();
            RcBlock::new(
                move |_: NonNull<CKRecordZoneID>,
                      token: *mut CKServerChangeToken,
                      _: *mut NSData,
                      _: Bool,
                      error: *mut NSError| {
                    match error.as_ref() {
                        None => commit(token.as_ref()),
                        Some(error) => pull_zone_failed(&ctx, &pulled, generation, error),
                    }
                },
            )
        };
        operation.setRecordZoneFetchCompletionBlock(Some(&zone_done));
        let done = {
            let ctx = ctx.clone();
            RcBlock::new(move |error: *mut NSError| {
                PULLING.store(false, Ordering::SeqCst);
                let current = is_current(generation);
                match error.as_ref() {
                    Some(error) => log(&format!("pull failed: {}", describe(error))),
                    None if !current => log("pull done, stale"),
                    None => {
                        log("pull done");
                        // Universal Clipboard copies no synced clip replaced by now came from a
                        // device without Dashflow sync; they are uploaded like normal clips.
                        // Checked again under the lock that an account change also takes.
                        let promoted = {
                            let db = lock(&ctx.db);
                            if is_current(generation) {
                                clipboard::promote_remote_copies(&db, started)
                            } else {
                                Ok(0)
                            }
                        };
                        match promoted {
                            Ok(0) => {}
                            Ok(promoted) => {
                                log(&format!("promoted {promoted} Universal Clipboard copies"));
                                local_changed();
                            }
                            Err(error) => set_error(&ctx.native, error),
                        }
                        synced(&ctx.native);
                    }
                }
                // What this pull brought was dropped; a running worker pulls again for the
                // account or zone it now has.
                if !current {
                    tell(Msg::Fetch);
                }
            })
        };
        operation.setFetchRecordZoneChangesCompletionBlock(Some(&done));
        // Utility and Default become discretionary while the app is in the background, which an
        // accessory app nearly always is: the system then defers the pull for hours (seen on a
        // MacBook on battery). UserInitiated is never discretionary; a network error fails the pull
        // and the next fetch trigger tries again.
        operation.setQualityOfService(NSQualityOfService::UserInitiated);
        database.addOperation(&operation);
        Some(operation)
    }
}

/// Applies what a pull received since the last batch, then keeps the token that covers it, both
/// under one database lock and only while the pull's generation is current.
fn pull_commit(
    ctx: Arc<Ctx>,
    pulled: Arc<Mutex<Pulled>>,
    generation: u64,
) -> impl Fn(Option<&CKServerChangeToken>) {
    move |token| {
        let batch = std::mem::take(&mut *lock(&pulled));
        let any = !batch.records.is_empty() || !batch.deletions.is_empty();
        let failure = {
            let db = lock(&ctx.db);
            if !is_current(generation) {
                log("pull: stale batch dropped");
                return;
            }
            log(&format!(
                "pulled: {} modifications, {} deletions",
                batch.records.len(),
                batch.deletions.len()
            ));
            let failure = if any {
                apply_batch(&db, &batch.records, &batch.deletions)
            } else {
                None
            };
            if token.is_some() {
                store_pull_token(&db, token);
            }
            failure
        };
        if any {
            applied(&ctx, failure);
        }
    }
}

/// A pull of the zone failed. An expired token or a zone the user deleted starts the next pull
/// over with the whole zone; the engine recreates a missing zone when it next sends.
fn pull_zone_failed(ctx: &Ctx, pulled: &Mutex<Pulled>, generation: u64, error: &NSError) {
    let expired = is_ck_error(error, CKErrorCode::ChangeTokenExpired);
    let deleted = is_ck_error(error, CKErrorCode::UserDeletedZone);
    if expired || deleted {
        *lock(pulled) = Pulled::default();
        let db = lock(&ctx.db);
        if !is_current(generation) {
            return;
        }
        store_pull_token(&db, None);
        if deleted {
            // The stored system fields name records that are gone; a save on top of them would be
            // answered with unknownItem. Saves start fresh instead.
            let _ = db.execute("DELETE FROM sync_records", []);
        }
        log(if expired {
            "pull: change token expired, reset"
        } else {
            "pull: zone deleted by the user, reset"
        });
    } else if is_ck_error(error, CKErrorCode::ZoneNotFound) {
        // Nothing uploaded yet; the engine saves the zone.
        log("pull: zone not found");
    } else if is_current(generation) {
        set_error(&ctx.native, describe(error));
    }
}

fn encode_system_fields(record: &CKRecord) -> Vec<u8> {
    // SAFETY: Documented secure archiving of a record's system fields.
    unsafe {
        let archiver = NSKeyedArchiver::initRequiringSecureCoding(NSKeyedArchiver::alloc(), true);
        record.encodeSystemFieldsWithCoder(&archiver);
        archiver.finishEncoding();
        archiver.encodedData().to_vec()
    }
}

fn decode_system_fields(data: &[u8]) -> Option<Retained<CKRecord>> {
    let data = NSData::with_bytes(data);
    // SAFETY: The data was written by `encode_system_fields`.
    unsafe {
        let unarchiver =
            NSKeyedUnarchiver::initForReadingFromData_error(NSKeyedUnarchiver::alloc(), &data)
                .ok()?;
        unarchiver.setRequiresSecureCoding(true);
        let record: Option<Retained<CKRecord>> =
            msg_send![CKRecord::alloc(), initWithCoder: &*unarchiver];
        unarchiver.finishDecoding();
        record
    }
}

fn store_system_fields(db: &Connection, record: &CKRecord) {
    // SAFETY: Plain accessors.
    let (name, kind) = unsafe { (record.recordID().recordName(), record.recordType()) };
    let _ = db.execute(
        "INSERT OR REPLACE INTO sync_records(record_name,record_type,system_fields) VALUES(?1,?2,?3)",
        params![name.to_string(), kind.to_string(), encode_system_fields(record)],
    );
}

// ----------------------------------------------------------------------------------------------
// Pending changes
// ----------------------------------------------------------------------------------------------

fn zone_id() -> Retained<CKRecordZoneID> {
    // SAFETY: The private database's own zone, owned by the current user.
    unsafe {
        CKRecordZoneID::initWithZoneName_ownerName(
            CKRecordZoneID::alloc(),
            &NSString::from_str(ZONE),
            &constant(c"CKCurrentUserDefaultName", "__defaultOwner__"),
        )
    }
}

fn record_id(name: &str) -> Retained<CKRecordID> {
    // SAFETY: Documented initializer.
    unsafe {
        CKRecordID::initWithRecordName_zoneID(
            CKRecordID::alloc(),
            &NSString::from_str(name),
            &zone_id(),
        )
    }
}

fn pending_change(name: &str, delete: bool) -> Retained<CKSyncEnginePendingRecordZoneChange> {
    let kind = if delete {
        CKSyncEnginePendingRecordZoneChangeType::DeleteRecord
    } else {
        CKSyncEnginePendingRecordZoneChangeType::SaveRecord
    };
    // SAFETY: Documented initializer.
    unsafe {
        CKSyncEnginePendingRecordZoneChange::initWithRecordID_type(
            CKSyncEnginePendingRecordZoneChange::alloc(),
            &record_id(name),
            kind,
        )
    }
}

fn save_zone(engine: &CKSyncEngine) {
    // SAFETY: Documented initializers; the engine creates the zone before it sends records.
    unsafe {
        let zone = CKRecordZone::initWithZoneID(CKRecordZone::alloc(), &zone_id());
        let change =
            CKSyncEnginePendingZoneSave::initWithZone(CKSyncEnginePendingZoneSave::alloc(), &zone);
        let changes: Retained<NSArray<CKSyncEnginePendingDatabaseChange>> =
            NSArray::from_retained_slice(&[change.into_super()]);
        engine.state().addPendingDatabaseChanges(&changes);
    }
}

/// Adds changes to the engine's state. A save and a delete of one record replace each other.
fn enqueue(engine: &CKSyncEngine, changes: &[(String, bool)]) {
    if changes.is_empty() {
        return;
    }
    let add: Vec<_> = changes
        .iter()
        .map(|(name, delete)| pending_change(name, *delete))
        .collect();
    let opposite: Vec<_> = changes
        .iter()
        .map(|(name, delete)| pending_change(name, !*delete))
        .collect();
    // SAFETY: Documented state mutation, safe from any thread.
    unsafe {
        let state = engine.state();
        state.removePendingRecordZoneChanges(&NSArray::from_retained_slice(&opposite));
        state.addPendingRecordZoneChanges(&NSArray::from_retained_slice(&add));
    }
}

fn refresh_pending(ctx: &Ctx) {
    let count: i64 = lock(&ctx.db)
        .query_row("SELECT COUNT(*) FROM sync_pending", [], |r| r.get(0))
        .unwrap_or(0);
    if PENDING.swap(count, Ordering::SeqCst) != count {
        ctx.native.changed(STATUS_TOPIC);
    }
}

/// Moves the `sync_pending` rows the engine has not seen yet into the engine's state. The rows stay
/// until the engine reports the send as done.
fn flush_pending(ctx: &Ctx, engine: &CKSyncEngine) {
    let changes: Vec<(String, bool)> = {
        let db = lock(&ctx.db);
        let Ok(mut statement) = db.prepare(
            "SELECT record_name,op='delete' FROM sync_pending WHERE queued=0 ORDER BY rowid",
        ) else {
            return;
        };
        let Ok(rows) = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) else {
            return;
        };
        let changes: Vec<(String, bool)> = rows.filter_map(Result::ok).collect();
        drop(statement);
        let _ = db.execute("UPDATE sync_pending SET queued=1 WHERE queued=0", []);
        changes
    };
    let any = !changes.is_empty();
    if any {
        log(&format!("flush_pending: {} changes", changes.len()));
    }
    enqueue(engine, &changes);
    refresh_pending(ctx);
    if any {
        send(engine);
    }
}

/// Queues every clip within the retention (and every pinned one) plus all pinboards, then hands the
/// whole pending table to the engine. Used on first activation, sign-in and a lost zone.
fn enqueue_all(ctx: &Ctx, engine: &CKSyncEngine) {
    {
        let db = lock(&ctx.db);
        let days = clipboard::retention_days(&retention());
        let cutoff = clipboard::now() - days * 86400;
        let _ = db.execute(
            "INSERT OR IGNORE INTO sync_pending(record_name,record_type,op)
             SELECT uuid,'Clip','save' FROM clips
             WHERE uuid<>'' AND remote<>1 AND (captured>=?1 OR id IN (SELECT clip FROM pins))",
            [cutoff],
        );
        let _ = db.execute(
            "INSERT OR IGNORE INTO sync_pending(record_name,record_type,op) SELECT id,'Board','save' FROM boards",
            [],
        );
        // Everything is handed to the engine again.
        let _ = db.execute("UPDATE sync_pending SET queued=0", []);
    }
    flush_pending(ctx, engine);
}

// ----------------------------------------------------------------------------------------------
// Record fields
// ----------------------------------------------------------------------------------------------

fn put(record: &CKRecord, key: &str, value: &ProtocolObject<dyn CKRecordValue>) {
    // SAFETY: Documented key-value setting with a `CKRecordValue`.
    unsafe { record.setObject_forKey(Some(value), &NSString::from_str(key)) };
}

fn put_string(record: &CKRecord, key: &str, value: &str) {
    let value = NSString::from_str(value);
    put(record, key, ProtocolObject::from_ref(&*value));
}

fn put_number(record: &CKRecord, key: &str, value: i64) {
    let value = NSNumber::new_i64(value);
    put(record, key, ProtocolObject::from_ref(&*value));
}

fn put_date(record: &CKRecord, key: &str, millis: i64) {
    let value = NSDate::dateWithTimeIntervalSince1970(millis as f64 / 1000.0);
    put(record, key, ProtocolObject::from_ref(&*value));
}

fn put_strings(record: &CKRecord, key: &str, values: &[String]) {
    let strings: Vec<Retained<NSString>> = values.iter().map(|v| NSString::from_str(v)).collect();
    let refs: Vec<&AnyObject> = strings.iter().map(|s| upcast(&**s)).collect();
    let array = NSArray::<AnyObject>::from_slice(&refs);
    put(record, key, ProtocolObject::from_ref(&*array));
}

fn get(record: &CKRecord, key: &str) -> Option<Retained<AnyObject>> {
    let key = NSString::from_str(key);
    // SAFETY: `objectForKey:` returns a record value or nil.
    unsafe { msg_send![record, objectForKey: &*key] }
}

fn get_string(record: &CKRecord, key: &str) -> Option<String> {
    get(record, key)?
        .downcast::<NSString>()
        .ok()
        .map(|s| s.to_string())
}

fn get_number(record: &CKRecord, key: &str) -> i64 {
    get(record, key)
        .and_then(|v| v.downcast::<NSNumber>().ok())
        .map(|n| n.as_i64())
        .unwrap_or(0)
}

fn get_millis(record: &CKRecord, key: &str) -> i64 {
    get(record, key)
        .and_then(|v| v.downcast::<NSDate>().ok())
        .map(|d| (d.timeIntervalSince1970() * 1000.0).round() as i64)
        .unwrap_or(0)
}

fn get_strings(record: &CKRecord, key: &str) -> Vec<String> {
    get(record, key)
        .and_then(|v| v.downcast::<NSArray>().ok())
        .map(|array| {
            array
                .iter()
                .filter_map(|item| item.downcast::<NSString>().ok())
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

// ----------------------------------------------------------------------------------------------
// The asset: a clip's text and representations in one file
// ----------------------------------------------------------------------------------------------

const MAGIC: &[u8; 4] = b"DFC1";

fn pack(path: &std::path::Path, text: &str, items: &[Item]) -> std::io::Result<()> {
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    file.write_all(MAGIC)?;
    file.write_all(&(text.len() as u64).to_le_bytes())?;
    file.write_all(text.as_bytes())?;
    file.write_all(&(items.len() as u32).to_le_bytes())?;
    for item in items {
        file.write_all(&(item.len() as u32).to_le_bytes())?;
        for rep in item {
            file.write_all(&(rep.uti.len() as u32).to_le_bytes())?;
            file.write_all(rep.uti.as_bytes())?;
            file.write_all(&(rep.data.len() as u64).to_le_bytes())?;
            file.write_all(&rep.data)?;
        }
    }
    file.flush()
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }
    fn u32(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn u64(&mut self) -> Option<usize> {
        usize::try_from(u64::from_le_bytes(self.take(8)?.try_into().ok()?)).ok()
    }
}

fn unpack(bytes: &[u8]) -> Option<(String, Vec<Item>)> {
    let mut cursor = Cursor(bytes);
    if cursor.take(4)? != MAGIC {
        return None;
    }
    let length = cursor.u64()?;
    let text = String::from_utf8_lossy(cursor.take(length)?).into_owned();
    let mut items = Vec::new();
    for _ in 0..cursor.u32()? {
        let mut item = Vec::new();
        for _ in 0..cursor.u32()? {
            let length = cursor.u32()?;
            let uti = String::from_utf8_lossy(cursor.take(length)?).into_owned();
            let length = cursor.u64()?;
            item.push(Rep {
                uti,
                data: cursor.take(length)?.to_vec(),
            });
        }
        items.push(item);
    }
    Some((text, items))
}

fn read_asset(record: &CKRecord) -> Option<(String, Vec<Item>)> {
    let asset = get(record, "payload")?.downcast::<CKAsset>().ok()?;
    // SAFETY: Plain accessors; the asset's file is valid during the callback.
    let url: Retained<NSURL> = unsafe { asset.fileURL() }?;
    let path = url.path()?.to_string();
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .read_to_end(&mut bytes)
        .ok()?;
    unpack(&bytes)
}

fn remove_assets(ctx: &Ctx, name: &str) {
    let prefix = format!("{name}-");
    if let Ok(entries) = std::fs::read_dir(&ctx.assets) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

// ----------------------------------------------------------------------------------------------
// Local -> CloudKit
// ----------------------------------------------------------------------------------------------

/// Builds the record for a pending save from the local database, on top of the stored system fields
/// so the change tag is preserved. `None` when the record no longer exists locally.
fn build_record(ctx: &Ctx, id: &CKRecordID) -> Option<Retained<CKRecord>> {
    // SAFETY: Plain accessor.
    let name = unsafe { id.recordName() }.to_string();
    let db = lock(&ctx.db);
    let kind: String = db
        .query_row(
            "SELECT record_type FROM sync_pending WHERE record_name=?1 AND op='save'",
            [&name],
            |r| r.get(0),
        )
        .ok()?;
    let stored: Option<Vec<u8>> = db
        .query_row(
            "SELECT system_fields FROM sync_records WHERE record_name=?1",
            [&name],
            |r| r.get(0),
        )
        .optional()
        .ok()?;
    let record = stored
        .and_then(|data| decode_system_fields(&data))
        // SAFETY: Documented initializer.
        .unwrap_or_else(|| unsafe {
            CKRecord::initWithRecordType_recordID(CKRecord::alloc(), &NSString::from_str(&kind), id)
        });
    if kind == BOARD {
        let (title, color, modified): (String, String, i64) = db
            .query_row(
                "SELECT name,color,modified FROM boards WHERE id=?1",
                [&name],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok()?;
        put_string(&record, "name", &title);
        put_string(&record, "color", &color);
        put_date(&record, "modified", modified);
        return Some(record);
    }
    struct Row {
        id: i64,
        captured: i64,
        strings: Vec<String>,
        numbers: [i64; 3],
        modified: i64,
    }
    let row = db
        .query_row(
            "SELECT id,captured,kind,text,uti,preview,source,title,language,color,bundle,pages,width,height,modified
             FROM clips WHERE uuid=?1",
            [&name],
            |r| {
                let mut strings = Vec::new();
                for index in 2..11 {
                    strings.push(r.get::<_, String>(index)?);
                }
                Ok(Row {
                    id: r.get(0)?,
                    captured: r.get(1)?,
                    strings,
                    numbers: [r.get(11)?, r.get(12)?, r.get(13)?],
                    modified: r.get(14)?,
                })
            },
        )
        .ok()?;
    let [
        kind,
        text,
        uti,
        preview,
        source,
        title,
        language,
        color,
        bundle,
    ] = <[String; 9]>::try_from(row.strings).ok()?;
    let items = clipboard::stored_items(&db, row.id).unwrap_or_default();
    let boards: Vec<String> = db
        .prepare("SELECT board FROM pins WHERE clip=?1 ORDER BY board")
        .ok()?
        .query_map([row.id], |r| r.get(0))
        .ok()?
        .filter_map(Result::ok)
        .collect();
    // A promoted Universal Clipboard copy (`remote=2`), so the copying Mac's own clip still
    // replaces it on every Mac (see `clipboard::settle_synced`).
    let copy: i64 = db
        .query_row("SELECT remote=2 FROM clips WHERE id=?1", [row.id], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    drop(db);
    put_date(&record, "captured", row.captured * 1000);
    put_date(&record, "modified", row.modified);
    put_string(&record, "kind", &kind);
    if text.len() <= INLINE_TEXT {
        put_string(&record, "text", &text);
    }
    put_string(&record, "uti", &uti);
    put_string(&record, "preview", &preview);
    put_string(&record, "source", &source);
    put_string(&record, "bundle", &bundle);
    put_string(&record, "title", &title);
    put_string(&record, "language", &language);
    put_string(&record, "color", &color);
    put_number(&record, "pages", row.numbers[0]);
    put_number(&record, "width", row.numbers[1]);
    put_number(&record, "height", row.numbers[2]);
    put_strings(&record, "boards", &boards);
    put_number(&record, "copy", copy);
    if !items.is_empty() || text.len() > INLINE_TEXT {
        let path = ctx.assets.join(format!("{name}-{}.bin", row.modified));
        if pack(&path, &text, &items).is_ok() {
            // SAFETY: A file URL for a file that stays until the upload is done.
            let asset = unsafe {
                CKAsset::initWithFileURL(
                    CKAsset::alloc(),
                    &NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy())),
                )
            };
            put(&record, "payload", ProtocolObject::from_ref(&*asset));
        }
    }
    Some(record)
}

fn next_batch(
    ctx: &Arc<Ctx>,
    engine: &CKSyncEngine,
    context: &CKSyncEngineSendChangesContext,
) -> Option<Retained<CKSyncEngineRecordZoneChangeBatch>> {
    // SAFETY: Documented accessors; the provider runs while the batch is built.
    unsafe {
        let scope = context.options().scope();
        let state = engine.state();
        let chosen: Vec<Retained<CKSyncEnginePendingRecordZoneChange>> = state
            .pendingRecordZoneChanges()
            .iter()
            .filter(|change| scope.containsPendingRecordZoneChange(change))
            .take(BATCH)
            .collect();
        log(&format!(
            "next_batch: pending {} chosen {}",
            state.pendingRecordZoneChanges().len(),
            chosen.len()
        ));
        if chosen.is_empty() {
            return None;
        }
        let changes = NSArray::from_retained_slice(&chosen);
        let ctx = ctx.clone();
        let provider = RcBlock::new(move |id: NonNull<CKRecordID>| -> *mut CKRecord {
            let id = id.as_ref();
            match build_record(&ctx, id) {
                Some(record) => Retained::autorelease_ptr(record),
                None => {
                    log(&format!("build_record failed: {}", id.recordName()));
                    // The record is gone locally (deleted, or expired from the retention).
                    let name = id.recordName().to_string();
                    let _ = lock(&ctx.db).execute(
                        "DELETE FROM sync_pending WHERE record_name=?1 AND op='save'",
                        [&name],
                    );
                    state.removePendingRecordZoneChanges(&NSArray::from_retained_slice(&[
                        pending_change(&name, false),
                    ]));
                    std::ptr::null_mut()
                }
            }
        });
        CKSyncEngineRecordZoneChangeBatch::initWithPendingChanges_recordProvider(
            CKSyncEngineRecordZoneChangeBatch::alloc(),
            &changes,
            &provider,
        )
    }
}

// ----------------------------------------------------------------------------------------------
// CloudKit -> local
// ----------------------------------------------------------------------------------------------

enum Applied {
    /// Stored or updated locally.
    Stored,
    /// The local copy is newer; the server's system fields are kept so the next save wins.
    KeptLocal,
    /// Not stored: expired from the local retention, or deleted here.
    Skipped,
}

fn has_pending(db: &Connection, name: &str, op: &str) -> bool {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_pending WHERE record_name=?1 AND op=?2)",
        params![name, op],
        |r| r.get(0),
    )
    .unwrap_or(false)
}

/// The icon of the installed app a clip came from; the icon blob itself is never synced.
fn icon_for(bundle: &str, cache: &mut HashMap<String, String>) -> String {
    if bundle.is_empty() {
        return String::new();
    }
    cache
        .entry(bundle.to_string())
        .or_insert_with(|| {
            NSWorkspace::sharedWorkspace()
                .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))
                .and_then(|url| url.path())
                .map(|path| super::images::app_icon(std::path::Path::new(&path.to_string())))
                .unwrap_or_default()
        })
        .clone()
}

fn apply_clip(
    db: &Connection,
    record: &CKRecord,
    name: &str,
    icons: &mut HashMap<String, String>,
) -> Result<Applied, String> {
    // A deletion made here wins over an edit made elsewhere.
    if has_pending(db, name, "delete") {
        return Ok(Applied::Skipped);
    }
    let modified = get_millis(record, "modified");
    let captured = get_millis(record, "captured") / 1000;
    let boards = get_strings(record, "boards");
    let local: Option<(i64, i64)> = db
        .query_row("SELECT id,modified FROM clips WHERE uuid=?1", [name], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some((_, local_modified)) = local
        && local_modified > modified
    {
        return Ok(Applied::KeptLocal);
    }
    if local.is_none() {
        let cutoff = clipboard::now() - clipboard::retention_days(&retention()) * 86400;
        if captured < cutoff && boards.is_empty() {
            return Ok(Applied::Skipped);
        }
    }
    let asset = read_asset(record);
    let text = get_string(record, "text")
        .or_else(|| asset.as_ref().map(|(text, _)| text.clone()))
        .unwrap_or_default();
    if local.is_none() && asset.is_none() && text.is_empty() {
        return Ok(Applied::Skipped);
    }
    let string = |key: &str| get_string(record, key).unwrap_or_default();
    let bundle = string("bundle");
    // Uploaded as a promoted Universal Clipboard copy; an edit anywhere makes it a normal clip.
    let copy = get_number(record, "copy") == 1;
    let id = match local {
        Some((id, _)) => {
            db.execute(
                "UPDATE clips SET captured=?2,kind=?3,text=?4,uti=?5,preview=?6,source=?7,title=?8,language=?9,
                 pages=?10,width=?11,height=?12,color=?13,bundle=?14,modified=?15,remote=?16 WHERE id=?1",
                params![
                    id, captured, string("kind"), text, string("uti"), string("preview"),
                    string("source"), string("title"), string("language"),
                    get_number(record, "pages"), get_number(record, "width"),
                    get_number(record, "height"), string("color"), bundle, modified,
                    if copy { 2 } else { 0 }
                ],
            )
            .map_err(|e| e.to_string())?;
            id
        }
        None => {
            db.execute(
                "INSERT INTO clips(captured,kind,text,uti,data,preview,source,icon,title,language,pages,width,height,color,bundle,uuid,modified)
                 VALUES(?1,?2,?3,?4,x'',?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
                params![
                    captured, string("kind"), text, string("uti"), string("preview"),
                    string("source"), icon_for(&bundle, icons), string("title"), string("language"),
                    get_number(record, "pages"), get_number(record, "width"),
                    get_number(record, "height"), string("color"), bundle, name, modified
                ],
            )
            .map_err(|e| e.to_string())?;
            db.last_insert_rowid()
        }
    };
    if let Some((_, items)) = asset {
        db.execute("DELETE FROM clip_reps WHERE clip=?1", [id])
            .map_err(|e| e.to_string())?;
        for (index, item) in items.iter().enumerate() {
            for (order, rep) in item.iter().enumerate() {
                db.execute(
                    "INSERT INTO clip_reps(clip,item,ord,uti,data) VALUES(?1,?2,?3,?4,?5)",
                    params![id, index as i64, order as i64, rep.uti, rep.data],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    // The same copy, already here over Universal Clipboard, gives way to the synced clip, and a
    // copy the user deleted here stays deleted. This may queue CloudKit deletes, unlike the rest of
    // applying a record (see `settle_synced`), so the worker is woken to send them.
    if local.is_none() {
        let settled = clipboard::settle_synced(db, id, name, copy, !boards.is_empty())?;
        if settled.queued {
            local_changed();
        }
        if !settled.kept {
            return Ok(Applied::Skipped);
        }
    }
    db.execute("DELETE FROM pins WHERE clip=?1", [id])
        .map_err(|e| e.to_string())?;
    for board in boards {
        db.execute(
            "INSERT OR IGNORE INTO pins(clip,board) VALUES(?1,?2)",
            params![id, board],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(Applied::Stored)
}

fn apply_board(db: &Connection, record: &CKRecord, id: &str) -> Result<Applied, String> {
    if has_pending(db, id, "delete") {
        return Ok(Applied::Skipped);
    }
    let modified = get_millis(record, "modified");
    let local: Option<i64> = db
        .query_row("SELECT modified FROM boards WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    if local.is_some_and(|local| local > modified) {
        return Ok(Applied::KeptLocal);
    }
    // Names are unique ignoring case; another pinboard with the name gets this one a suffix.
    let wanted = get_string(record, "name").unwrap_or_default();
    let name = clipboard::free_board_name(db, &wanted, id)?;
    let color = get_string(record, "color").unwrap_or_default();
    if local.is_some() {
        db.execute(
            "UPDATE boards SET name=?2,color=?3,modified=?4 WHERE id=?1",
            params![id, name, color, modified],
        )
    } else {
        db.execute(
            "INSERT INTO boards(id,name,color,modified) VALUES(?1,?2,?3,?4)",
            params![id, name, color, modified],
        )
    }
    .map_err(|e| e.to_string())?;
    Ok(Applied::Stored)
}

/// The server modified the stored version after this one: a pull can deliver a record the engine
/// has already fetched or saved in a newer version. Applying it would roll back the stored system
/// fields and cost the next save a conflict round-trip.
fn is_stale(db: &Connection, record: &CKRecord, name: &str) -> bool {
    let stored: Option<Vec<u8>> = db
        .query_row(
            "SELECT system_fields FROM sync_records WHERE record_name=?1",
            [name],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let modified = |record: &CKRecord| {
        // SAFETY: Plain accessor.
        unsafe { record.modificationDate() }.map(|date| date.timeIntervalSince1970())
    };
    match (
        stored.and_then(|data| decode_system_fields(&data)),
        modified(record),
    ) {
        (Some(stored), Some(incoming)) => modified(&stored).is_some_and(|stored| stored > incoming),
        _ => false,
    }
}

/// Applies a record from the server without queuing anything, so nothing echoes back. A version
/// older than the stored one is ignored.
fn apply_record(
    db: &Connection,
    record: &CKRecord,
    icons: &mut HashMap<String, String>,
) -> Result<(), String> {
    // SAFETY: Plain accessors.
    let (name, kind) = unsafe {
        (
            record.recordID().recordName().to_string(),
            record.recordType().to_string(),
        )
    };
    let applied = match kind.as_str() {
        _ if is_stale(db, record, &name) => return Ok(()),
        CLIP => apply_clip(db, record, &name, icons)?,
        BOARD => apply_board(db, record, &name)?,
        _ => return Ok(()),
    };
    if matches!(applied, Applied::Stored | Applied::KeptLocal) {
        store_system_fields(db, record);
        if matches!(applied, Applied::Stored) {
            db.execute(
                "DELETE FROM sync_pending WHERE record_name=?1 AND op='save'",
                [&name],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The server does not know a record this Mac has saved before. That is no deletion: the zone may have
/// been reset, or belong to another CloudKit environment (a development build's history in a release).
/// Real deletions arrive with a fetch. The stale system fields go and the row stays; `true` when it is to
/// be saved again, as a new record. Without stored fields the save already was one, and is not repeated.
fn save_as_new(db: &Connection, name: &str, kind: &str) -> bool {
    let forgotten = db
        .execute("DELETE FROM sync_records WHERE record_name=?1", [name])
        .unwrap_or(0);
    forgotten > 0 && local_modified(db, name, kind).is_some()
}

/// A deletion from the server: the row goes, nothing is queued.
fn delete_local(db: &Connection, name: &str, kind: &str) -> Result<(), String> {
    if kind == BOARD {
        if name != "clipboard" {
            db.execute("DELETE FROM pins WHERE board=?1", [name])
                .map_err(|e| e.to_string())?;
            db.execute("DELETE FROM boards WHERE id=?1", [name])
                .map_err(|e| e.to_string())?;
        }
    } else if let Some(id) = db
        .query_row("SELECT id FROM clips WHERE uuid=?1", [name], |r| {
            r.get::<_, i64>(0)
        })
        .optional()
        .map_err(|e| e.to_string())?
    {
        clipboard::remove_clip(db, id)?;
    }
    db.execute("DELETE FROM sync_pending WHERE record_name=?1", [name])
        .map_err(|e| e.to_string())?;
    db.execute("DELETE FROM sync_records WHERE record_name=?1", [name])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn local_modified(db: &Connection, name: &str, kind: &str) -> Option<i64> {
    let sql = if kind == BOARD {
        "SELECT modified FROM boards WHERE id=?1"
    } else {
        "SELECT modified FROM clips WHERE uuid=?1"
    };
    db.query_row(sql, [name], |r| r.get(0)).ok()
}

// ----------------------------------------------------------------------------------------------
// Events
// ----------------------------------------------------------------------------------------------

fn handle_event(ctx: &Arc<Ctx>, engine: &CKSyncEngine, event: &CKSyncEngineEvent) {
    // SAFETY: The accessors are valid for the event's type, which is checked first.
    unsafe {
        match event.r#type() {
            CKSyncEngineEventType::StateUpdate => {
                store_state(ctx, &event.stateUpdateEvent().stateSerialization());
            }
            CKSyncEngineEventType::AccountChange => match event.accountChangeEvent().changeType() {
                CKSyncEngineAccountChangeType::SignIn => {
                    // A pull from before the sign-in had no account to read from.
                    {
                        let _db = lock(&ctx.db);
                        invalidate_pulls();
                    }
                    save_zone(engine);
                    enqueue_all(ctx, engine);
                }
                other => {
                    // Signed out or another account: forget the engine's state and the record
                    // metadata, keep the local data. A new account gets everything again.
                    // A pull in flight belongs to the old account and writes nothing more.
                    {
                        let db = lock(&ctx.db);
                        invalidate_pulls();
                        let _ =
                            db.execute_batch("DELETE FROM sync_state; DELETE FROM sync_records;");
                    }
                    if other == CKSyncEngineAccountChangeType::SwitchAccounts {
                        save_zone(engine);
                        enqueue_all(ctx, engine);
                    }
                }
            },
            CKSyncEngineEventType::FetchedDatabaseChanges => {
                let lost = event
                    .fetchedDatabaseChangesEvent()
                    .deletions()
                    .iter()
                    .any(|deletion| deletion.zoneID().zoneName().to_string() == ZONE);
                if lost {
                    // The zone was deleted or purged remotely. The local data stays; it is uploaded
                    // again into a fresh zone.
                    // A pull in flight read the old zone and writes nothing more.
                    {
                        let db = lock(&ctx.db);
                        invalidate_pulls();
                        let _ = db.execute("DELETE FROM sync_records", []);
                        store_pull_token(&db, None);
                    }
                    save_zone(engine);
                    enqueue_all(ctx, engine);
                }
            }
            CKSyncEngineEventType::FetchedRecordZoneChanges => fetched_changes(ctx, event),
            CKSyncEngineEventType::DidFetchRecordZoneChanges => {
                if let Some(error) = event.didFetchRecordZoneChangesEvent().error() {
                    set_error(&ctx.native, describe(&error));
                }
            }
            CKSyncEngineEventType::DidFetchChanges => synced(&ctx.native),
            CKSyncEngineEventType::SentDatabaseChanges => {
                for failure in event.sentDatabaseChangesEvent().failedZoneSaves().iter() {
                    set_error(&ctx.native, describe(&failure.error()));
                }
            }
            CKSyncEngineEventType::SentRecordZoneChanges => sent_changes(ctx, engine, event),
            CKSyncEngineEventType::DidSendChanges => refresh_pending(ctx),
            _ => {}
        }
    }
}

fn fetched_changes(ctx: &Ctx, event: &CKSyncEngineEvent) {
    // SAFETY: Valid for a `FetchedRecordZoneChanges` event; plain accessors.
    let (records, deletions) = unsafe {
        let event = event.fetchedRecordZoneChangesEvent();
        let records: Vec<_> = event.modifications().iter().collect();
        let deletions: Vec<_> = event
            .deletions()
            .iter()
            .map(|deletion| {
                (
                    deletion.recordID().recordName().to_string(),
                    deletion.recordType().to_string(),
                )
            })
            .collect();
        (records, deletions)
    };
    log(&format!(
        "fetched: {} modifications, {} deletions",
        records.len(),
        deletions.len()
    ));
    apply_changes(ctx, &records, &deletions);
}

/// Upserts and deletes (record name, type) in one transaction, stores the system fields and never
/// queues an echo. Shared by the engine's fetches and `pull`.
fn apply_changes(ctx: &Ctx, records: &[Retained<CKRecord>], deletions: &[(String, String)]) {
    if records.is_empty() && deletions.is_empty() {
        return;
    }
    let failure = apply_batch(&lock(&ctx.db), records, deletions);
    applied(ctx, failure);
}

/// The transaction of `apply_changes`, for a caller that holds the database lock. Returns the last
/// failure.
fn apply_batch(
    db: &Connection,
    records: &[Retained<CKRecord>],
    deletions: &[(String, String)],
) -> Option<String> {
    let mut failure: Option<String> = None;
    {
        let Ok(transaction) = db.unchecked_transaction() else {
            return Some("Could not start a transaction".into());
        };
        let mut icons = HashMap::new();
        // Pinboards first, so a clip's pins find their board.
        for boards_first in [true, false] {
            for record in records {
                // SAFETY: Plain accessor.
                let is_board = unsafe { record.recordType() }.to_string() == BOARD;
                if is_board == boards_first
                    && let Err(error) = apply_record(&transaction, record, &mut icons)
                {
                    failure = Some(error);
                }
            }
        }
        for (name, kind) in deletions {
            if let Err(error) = delete_local(&transaction, name, kind) {
                failure = Some(error);
            }
        }
        if let Err(error) = transaction.commit() {
            failure = Some(error.to_string());
        }
        // Clears representations, pins and link metadata of what is gone.
        let _ = clipboard::prune(db, &retention());
    }
    failure
}

/// After a batch was applied: reports its failure and has the shelf and the pinboards read again.
fn applied(ctx: &Ctx, failure: Option<String>) {
    if let Some(error) = failure {
        set_error(&ctx.native, error);
    }
    // The shelf and the pinboards read again; clips without text or link metadata are scheduled
    // for OCR and metadata by the history read.
    ctx.native.changed(TOPIC);
}

fn sent_changes(ctx: &Arc<Ctx>, engine: &CKSyncEngine, event: &CKSyncEngineEvent) {
    // SAFETY: Valid for a `SentRecordZoneChanges` event; all accessors are plain.
    unsafe {
        let event = event.sentRecordZoneChangesEvent();
        log(&format!(
            "sent: {} saved, {} deleted, {} failed saves, {} failed deletes",
            event.savedRecords().count(),
            event.deletedRecordIDs().count(),
            event.failedRecordSaves().count(),
            event.failedRecordDeletes().count()
        ));
        let mut changed = false;
        let mut failed = false;
        let mut requeue: Vec<(String, bool)> = Vec::new();
        let mut icons = HashMap::new();
        {
            let db = lock(&ctx.db);
            for record in event.savedRecords().iter() {
                let name = record.recordID().recordName().to_string();
                let kind = record.recordType().to_string();
                store_system_fields(&db, &record);
                remove_assets(ctx, &name);
                // An edit made while this save was in flight stays pending.
                if local_modified(&db, &name, &kind)
                    .is_some_and(|m| m > get_millis(&record, "modified"))
                {
                    requeue.push((name, false));
                } else {
                    let _ = db.execute(
                        "DELETE FROM sync_pending WHERE record_name=?1 AND op='save'",
                        [&name],
                    );
                }
            }
            for failure in event.failedRecordSaves().iter() {
                let record = failure.record();
                let error = failure.error();
                let name = record.recordID().recordName().to_string();
                let kind = record.recordType().to_string();
                remove_assets(ctx, &name);
                if error.domain().to_string() != error_domain().to_string() {
                    failed = true;
                    set_error(&ctx.native, describe(&error));
                    continue;
                }
                match error.code() {
                    // serverRecordChanged: adopt the server's record; the newer `modified` wins.
                    code if code == CKErrorCode::ServerRecordChanged.0 => {
                        let server = error
                            .userInfo()
                            .objectForKey(&constant(
                                c"CKRecordChangedErrorServerRecordKey",
                                "ServerRecord",
                            ))
                            .and_then(|v| v.downcast::<CKRecord>().ok());
                        let Some(server) = server else { continue };
                        store_system_fields(&db, &server);
                        if get_millis(&server, "modified")
                            >= local_modified(&db, &name, &kind).unwrap_or(0)
                        {
                            match apply_record(&db, &server, &mut icons) {
                                Ok(()) => changed = true,
                                Err(message) => set_error(&ctx.native, message),
                            }
                        } else {
                            requeue.push((name, false));
                        }
                    }
                    code if code == CKErrorCode::UnknownItem.0 => {
                        if save_as_new(&db, &name, &kind) {
                            requeue.push((name, false));
                        } else if local_modified(&db, &name, &kind).is_some() {
                            failed = true;
                            set_error(&ctx.native, describe(&error));
                        }
                    }
                    // zoneNotFound: create the zone again and send everything.
                    code if code == CKErrorCode::ZoneNotFound.0 => {
                        let _ = db.execute("DELETE FROM sync_records", []);
                        drop(db);
                        save_zone(engine);
                        enqueue_all(ctx, engine);
                        return;
                    }
                    _ => {
                        failed = true;
                        set_error(&ctx.native, describe(&error));
                    }
                }
            }
            for id in event.deletedRecordIDs().iter() {
                let name = id.recordName().to_string();
                let _ = db.execute(
                    "DELETE FROM sync_pending WHERE record_name=?1 AND op='delete'",
                    [&name],
                );
                let _ = db.execute("DELETE FROM sync_records WHERE record_name=?1", [&name]);
            }
            let deletes = event.failedRecordDeletes();
            for id in deletes.allKeys().iter() {
                let name = id.recordName().to_string();
                let unknown = deletes
                    .objectForKey(&id)
                    .is_some_and(|e| is_ck_error(&e, CKErrorCode::UnknownItem));
                if unknown {
                    let _ = db.execute(
                        "DELETE FROM sync_pending WHERE record_name=?1 AND op='delete'",
                        [&name],
                    );
                    let _ = db.execute("DELETE FROM sync_records WHERE record_name=?1", [&name]);
                } else if let Some(error) = deletes.objectForKey(&id) {
                    failed = true;
                    set_error(&ctx.native, describe(&error));
                }
            }
        }
        enqueue(engine, &requeue);
        refresh_pending(ctx);
        if !failed {
            synced(&ctx.native);
        }
        if changed {
            ctx.native.changed(TOPIC);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_the_server_does_not_know_stays_here_and_is_saved_as_new() {
        let root =
            std::env::temp_dir().join(format!("dashflow-sync-unknown-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let db = clipboard::open(&root).unwrap();
        db.execute_batch(
            "INSERT INTO boards(id,name,color,modified) VALUES('board-1','Repos','pink',5);
             INSERT INTO pins(clip,board) VALUES(7,'board-1');
             INSERT INTO sync_records VALUES('board-1','Board',x'00'),('board-gone','Board',x'00');",
        )
        .unwrap();
        let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();

        assert!(save_as_new(&db, "board-1", BOARD));
        assert_eq!(count("SELECT COUNT(*) FROM boards WHERE name='Repos'"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM pins WHERE board='board-1'"), 1);
        assert_eq!(
            count("SELECT COUNT(*) FROM sync_records WHERE record_name='board-1'"),
            0
        );
        // Unknown even as a new record: not tried forever.
        assert!(!save_as_new(&db, "board-1", BOARD));
        // Deleted here meanwhile: nothing to save.
        assert!(!save_as_new(&db, "board-gone", BOARD));
        drop(db);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
