//! Most-recently-used window tracking, fed by real activation notifications.
//!
//! Switchy keeps a `lastFocusOrder` per window from AX focus events. This does the same with
//! public APIs only: `NSWorkspace` app activation notifications plus one `AXObserver` per app
//! (`AXFocusedWindowChanged`, `AXWindowCreated`), all delivered on the main run loop.
//!
//! Windows are keyed by `(pid, CFHash(AXUIElement))`; `CFHash` is stable for a window and
//! consistent with the `CFEqual` the window snapshot already uses to identify windows.
use core_foundation::{
    base::{CFType, TCFType},
    number::CFNumber,
    runloop::{CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes},
    string::{CFString, CFStringRef},
};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidLaunchApplicationNotification,
    NSWorkspaceDidTerminateApplicationNotification,
};
use objc2_foundation::{NSNotification, NSNotificationName};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    ptr::NonNull,
    sync::{
        LazyLock, Mutex, MutexGuard,
        atomic::{AtomicI32, Ordering},
    },
};

type AXElement = *const c_void;
type AXObserverRef = *mut c_void;
type AXObserverCallback = extern "C" fn(AXObserverRef, AXElement, CFStringRef, *mut c_void);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> AXElement;
    fn AXUIElementSetMessagingTimeout(element: AXElement, seconds: f32) -> i32;
    fn AXObserverCreate(
        pid: i32,
        callback: AXObserverCallback,
        observer: *mut AXObserverRef,
    ) -> i32;
    fn AXObserverAddNotification(
        observer: AXObserverRef,
        element: AXElement,
        notification: CFStringRef,
        refcon: *mut c_void,
    ) -> i32;
    fn AXObserverGetRunLoopSource(
        observer: AXObserverRef,
    ) -> core_foundation::runloop::CFRunLoopSourceRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFHash(value: *const c_void) -> usize;
}

/// More entries than any realistic desktop has windows; the oldest are dropped first.
const CAPACITY: usize = 4096;

type Key = (i32, usize);

#[derive(Default)]
struct State {
    /// Monotonic activation counter. Real events are positive, so they always outrank seeds.
    tick: i64,
    /// Last tick each window was focused.
    stamp: HashMap<Key, i64>,
    /// Per app ordering seed: z-order at startup (negative, frontmost = -1), or the first
    /// tick for apps that appeared later. Never updated, so a window that was actually
    /// focused always outranks windows that never were.
    floor: HashMap<i32, i64>,
    creation: HashMap<Key, u64>,
    next_creation: u64,
    observed: HashSet<i32>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn state() -> MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn own_pid() -> i32 {
    std::process::id() as i32
}

fn trim<V>(map: &mut HashMap<Key, V>, order: impl Fn(&V) -> i64) {
    if map.len() <= CAPACITY {
        return;
    }
    let mut ranked: Vec<(i64, Key)> = map.iter().map(|(k, v)| (order(v), *k)).collect();
    ranked.sort_unstable();
    for (_, key) in ranked.into_iter().take(map.len() - CAPACITY * 3 / 4) {
        map.remove(&key);
    }
}

fn stamp_window(pid: i32, hash: usize) {
    let mut state = state();
    state.tick += 1;
    let tick = state.tick;
    state.stamp.insert((pid, hash), tick);
    trim(&mut state.stamp, |tick| *tick);
}

fn note_created(pid: i32, hash: usize) {
    let mut state = state();
    state.next_creation += 1;
    let order = state.next_creation;
    state.creation.entry((pid, hash)).or_insert(order);
    trim(&mut state.creation, |order| *order as i64);
}

fn focused_window_hash(pid: i32) -> Option<usize> {
    if !unsafe { AXIsProcessTrusted() } {
        return None;
    }
    let ptr = unsafe { AXUIElementCreateApplication(pid) };
    if ptr.is_null() {
        return None;
    }
    let app = unsafe { CFType::wrap_under_create_rule(ptr) };
    unsafe { AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.05) };
    let window = crate::macos::attribute(app.as_CFTypeRef(), "AXFocusedWindow")?;
    Some(unsafe { CFHash(window.as_CFTypeRef()) })
}

extern "C" fn observed(
    _: AXObserverRef,
    element: AXElement,
    notification: CFStringRef,
    refcon: *mut c_void,
) {
    if element.is_null() || notification.is_null() {
        return;
    }
    let pid = refcon as usize as i32;
    let name = unsafe { CFString::wrap_under_get_rule(notification) }.to_string();
    let hash = unsafe { CFHash(element) };
    match name.as_str() {
        "AXFocusedWindowChanged" => stamp_window(pid, hash),
        "AXWindowCreated" => note_created(pid, hash),
        _ => {}
    }
}

/// Observes one app's focus and window-creation events. Safe to call repeatedly; apps that
/// could not be observed yet (Accessibility not granted, app still launching) are retried.
pub fn attach(pid: i32) {
    if pid == own_pid() || !unsafe { AXIsProcessTrusted() } || state().observed.contains(&pid) {
        return;
    }
    let mut observer: AXObserverRef = std::ptr::null_mut();
    if unsafe { AXObserverCreate(pid, observed, &mut observer) } != 0 || observer.is_null() {
        return;
    }
    let app = unsafe { AXUIElementCreateApplication(pid) };
    if app.is_null() {
        return;
    }
    let app = unsafe { CFType::wrap_under_create_rule(app) };
    unsafe { AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.05) };
    let mut added = 0;
    for name in ["AXFocusedWindowChanged", "AXWindowCreated"] {
        let code = unsafe {
            AXObserverAddNotification(
                observer,
                app.as_CFTypeRef(),
                CFString::new(name).as_concrete_TypeRef(),
                pid as usize as *mut c_void,
            )
        };
        if code == 0 {
            added += 1;
        }
    }
    if added == 0 {
        return;
    }
    let source = unsafe { AXObserverGetRunLoopSource(observer) };
    if source.is_null() {
        return;
    }
    let source = unsafe { CFRunLoopSource::wrap_under_get_rule(source) };
    CFRunLoop::get_main().add_source(&source, unsafe { kCFRunLoopCommonModes });
    // The observer lives as long as the app does; the run loop owns the source.
    state().observed.insert(pid);
}

/// The last regular app other than Dashflow that became frontmost.
static FRONT: AtomicI32 = AtomicI32::new(0);

/// The frontmost app for the switcher's filters. While Dashflow's own panel is frontmost this is
/// the app that was active before it opened.
pub fn frontmost() -> i32 {
    match NSWorkspace::sharedWorkspace().frontmostApplication() {
        Some(app) if app.processIdentifier() != own_pid() => app.processIdentifier(),
        _ => FRONT.load(Ordering::Relaxed),
    }
}

fn activated(app: &NSRunningApplication) {
    let pid = app.processIdentifier();
    if pid == own_pid() || app.activationPolicy() != NSApplicationActivationPolicy::Regular {
        return;
    }
    FRONT.store(pid, Ordering::Relaxed);
    {
        let mut state = state();
        state.tick += 1;
        let tick = state.tick;
        state.floor.entry(pid).or_insert(tick);
    }
    attach(pid);
    if let Some(hash) = focused_window_hash(pid) {
        stamp_window(pid, hash);
    }
}

fn forget(pid: i32) {
    let mut state = state();
    state.floor.remove(&pid);
    state.observed.remove(&pid);
    state.stamp.retain(|(p, _), _| *p != pid);
    state.creation.retain(|(p, _), _| *p != pid);
}

fn subscribe(name: &'static NSNotificationName, handle: fn(&NSRunningApplication)) {
    let block = block2::RcBlock::new(move |notification: NonNull<NSNotification>| {
        let notification = unsafe { notification.as_ref() };
        let app = notification
            .userInfo()
            .and_then(|info| info.objectForKey(unsafe { NSWorkspaceApplicationKey }))
            .and_then(|value| value.downcast::<NSRunningApplication>().ok());
        if let Some(app) = app {
            handle(&app);
        }
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
    };
    // The observation lasts for the whole run.
    std::mem::forget(token);
}

/// z-order of regular apps at startup, front to back. Pids and layers are readable without
/// Screen Recording permission.
fn z_order() -> Vec<i32> {
    use core_foundation::dictionary::CFDictionaryGetValue;
    use core_graphics::window::{
        copy_window_info, kCGNullWindowID, kCGWindowLayer, kCGWindowListExcludeDesktopElements,
        kCGWindowListOptionOnScreenOnly, kCGWindowOwnerPID,
    };
    let Some(list) = copy_window_info(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID,
    ) else {
        return Vec::new();
    };
    let number = |dict: *const c_void, key: CFStringRef| {
        let value = unsafe { CFDictionaryGetValue(dict as _, key as *const c_void) };
        (!value.is_null())
            .then(|| unsafe { CFNumber::wrap_under_get_rule(value as _) }.to_i32())
            .flatten()
    };
    let mut order = Vec::new();
    for dict in list.iter() {
        let dict = *dict;
        if number(dict, unsafe { kCGWindowLayer }) != Some(0) {
            continue;
        }
        if let Some(pid) = number(dict, unsafe { kCGWindowOwnerPID })
            && !order.contains(&pid)
        {
            order.push(pid);
        }
    }
    order
}

fn seed() {
    let order = z_order();
    let apps = NSWorkspace::sharedWorkspace().runningApplications();
    let regular: Vec<i32> = apps
        .iter()
        .filter(|app| {
            app.processIdentifier() != own_pid()
                && app.activationPolicy() == NSApplicationActivationPolicy::Regular
        })
        .map(|app| app.processIdentifier())
        .collect();
    {
        let mut state = state();
        for &pid in &regular {
            let rank = order
                .iter()
                .position(|p| *p == pid)
                .unwrap_or(order.len() + 1);
            state.floor.insert(pid, -(rank as i64 + 1));
        }
    }
    for pid in regular {
        attach(pid);
    }
    if let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() {
        activated(&app);
    }
}

/// Starts tracking. Idempotent; must run on any thread (work is scheduled on the main queue,
/// where the workspace notifications and AX observer callbacks are delivered).
pub fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        dispatch2::DispatchQueue::main().exec_async(|| {
            subscribe(
                unsafe { NSWorkspaceDidActivateApplicationNotification },
                activated,
            );
            subscribe(
                unsafe { NSWorkspaceDidLaunchApplicationNotification },
                |app| {
                    if app.processIdentifier() != own_pid() {
                        attach(app.processIdentifier());
                    }
                },
            );
            subscribe(
                unsafe { NSWorkspaceDidTerminateApplicationNotification },
                |app| forget(app.processIdentifier()),
            );
            seed();
        });
    });
}

/// Records that Dashflow itself focused this window, ahead of the activation notification.
pub fn note_focused(pid: i32, element: *const c_void) {
    stamp_window(pid, unsafe { CFHash(element) });
}

/// What the order resolver needs for one window.
pub struct Ranking {
    /// Larger is more recently focused.
    pub focus: f64,
    /// Larger is newer.
    pub creation: u64,
}

/// Ranks one app's windows. `hashes` are the windows' `CFHash`es in AX order (front to back).
pub fn rank(pid: i32, hashes: &[usize]) -> Vec<Ranking> {
    attach(pid);
    let mut state = state();
    let tick = state.tick;
    let floor = *state.floor.entry(pid).or_insert_with(|| tick + 1) as f64;
    // Windows seen for the first time are numbered oldest-first from the back of the AX list.
    for hash in hashes.iter().rev() {
        if !state.creation.contains_key(&(pid, *hash)) {
            state.next_creation += 1;
            let order = state.next_creation;
            state.creation.insert((pid, *hash), order);
        }
    }
    hashes
        .iter()
        .enumerate()
        .map(|(index, hash)| Ranking {
            focus: state
                .stamp
                .get(&(pid, *hash))
                .map(|tick| *tick as f64)
                .unwrap_or(floor - 0.01 * (index as f64 + 1.0)),
            creation: state
                .creation
                .get(&(pid, *hash))
                .copied()
                .unwrap_or_default(),
        })
        .collect()
}

pub fn hash(element: *const c_void) -> usize {
    unsafe { CFHash(element) }
}
