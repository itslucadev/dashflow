//! The in-panel window actions of Switchy's `Window.swift` / `Application.swift`: close,
//! minimize, fullscreen, quit and hide, plus launching a windowless app and the shortcut-ignore
//! check of `ExceptionMatcher.disablesShortcuts`.
//!
//! These run inside data answers, which are off the main thread, so everything that needs AppKit
//! (`hide`, `terminate`) is scheduled on the main queue after the reply.
use super::exceptions::{self, Exception};
use crate::macos::{AXElement, attribute, bool_attribute, perform, set_bool};
use core_foundation::base::TCFType;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use std::{
    collections::HashSet,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const FINDER: &str = "com.apple.finder";

/// Switchy waits for the fullscreen exit animation before closing or minimizing.
const FULLSCREEN_EXIT: Duration = Duration::from_secs(1);

/// An Accessibility element kept alive for a background thread (`CFRetain`/`CFRelease`).
struct Held(AXElement);

// SAFETY: A retained CFType is reference counted atomically and the Accessibility calls made on
// it are thread-safe.
unsafe impl Send for Held {}

impl Held {
    fn new(element: AXElement) -> Self {
        // SAFETY: `element` is a live CFType owned by the caller for this call.
        unsafe { core_foundation::base::CFRetain(element as core_foundation::base::CFTypeRef) };
        Held(element)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: Balances the retain taken in `new`.
        unsafe { core_foundation::base::CFRelease(self.0 as core_foundation::base::CFTypeRef) };
    }
}

/// Runs `then` on the window once it has left fullscreen. Switchy waits for the exit animation
/// before closing or minimizing; here the wait happens on its own thread so the data answer (and
/// every other request queued behind it) returns at once.
fn after_fullscreen_exit(
    element: AXElement,
    then: fn(AXElement) -> Result<(), String>,
) -> Result<(), String> {
    if !bool_attribute(element, "AXFullScreen") {
        return then(element);
    }
    set_bool(element, "AXFullScreen", false);
    let held = Held::new(element);
    std::thread::spawn(move || {
        std::thread::sleep(FULLSCREEN_EXIT);
        let held = held;
        let _ = then(held.0);
    });
    Ok(())
}

fn press_close(element: AXElement) -> Result<(), String> {
    let button = attribute(element, "AXCloseButton").ok_or("This window has no close button.")?;
    perform(button.as_CFTypeRef(), "AXPress")
        .then_some(())
        .ok_or_else(|| "This window couldn't be closed.".into())
}

pub fn close(element: AXElement) -> Result<(), String> {
    after_fullscreen_exit(element, press_close)
}

fn minimize(element: AXElement) -> Result<(), String> {
    set_bool(element, "AXMinimized", true)
        .then_some(())
        .ok_or_else(|| "This window couldn't be minimized.".into())
}

/// Minimizes a window, or restores it when it is already minimized.
pub fn toggle_minimized(element: AXElement) -> Result<(), String> {
    if bool_attribute(element, "AXMinimized") {
        return set_bool(element, "AXMinimized", false)
            .then_some(())
            .ok_or_else(|| "This window couldn't be restored.".into());
    }
    after_fullscreen_exit(element, minimize)
}

pub fn toggle_fullscreen(element: AXElement) -> Result<(), String> {
    set_bool(
        element,
        "AXFullScreen",
        !bool_attribute(element, "AXFullScreen"),
    )
    .then_some(())
    .ok_or_else(|| "This window can't enter fullscreen.".into())
}

/// Pids already asked to quit once; a second press force quits, as in Switchy.
static ASKED: Mutex<Option<HashSet<i32>>> = Mutex::new(None);

pub fn quit(pid: i32, bundle: &str) -> Result<(), String> {
    if bundle == FINDER {
        return Err("Finder can't be quit.".into());
    }
    let force = {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        !asked.get_or_insert_with(HashSet::new).insert(pid)
    };
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            if force {
                app.forceTerminate();
            } else {
                app.terminate();
            }
        }
    });
    Ok(())
}

/// Hides the app (Cmd+H), or shows it again when it is hidden.
pub fn toggle_hidden(pid: i32) -> Result<(), String> {
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            if app.isHidden() {
                app.unhide();
            } else {
                app.hide();
            }
        }
    });
    Ok(())
}

/// Opens a windowless app again so it creates a window, as Switchy's `openApplication` does.
pub fn launch(app: &NSRunningApplication) -> Result<(), String> {
    let path = app
        .bundleURL()
        .and_then(|u| u.path())
        .ok_or("This application has no bundle to open.")?;
    crate::macos::open_app(std::path::Path::new(&path.to_string()))
}

/// The last answer, kept for the moments Dashflow itself is frontmost (the switcher panel is
/// open), when the previous app's exception still applies.
static IGNORED: AtomicBool = AtomicBool::new(false);

/// Whether the frontmost app's exception switches the global shortcut off.
pub fn shortcut_ignored(exceptions: &[Exception]) -> bool {
    let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
        return IGNORED.load(Ordering::Relaxed);
    };
    let pid = app.processIdentifier();
    if pid == std::process::id() as i32 {
        return IGNORED.load(Ordering::Relaxed);
    }
    let bundle = app
        .bundleIdentifier()
        .map(|b| b.to_string())
        .unwrap_or_default();
    let ignored = if exceptions::disables_shortcuts(exceptions, &bundle, false) {
        true
    } else if exceptions::disables_shortcuts(exceptions, &bundle, true) {
        // Only the fullscreen rule is left; read the focused window's state to settle it.
        let element = crate::macos::application_element(pid);
        attribute(element.as_CFTypeRef(), "AXFocusedWindow")
            .is_some_and(|w| bool_attribute(w.as_CFTypeRef(), "AXFullScreen"))
    } else {
        false
    };
    IGNORED.store(ignored, Ordering::Relaxed);
    ignored
}

/// The topic `switcherIgnored` watches: announced whenever the frontmost app changes.
pub const FRONTMOST_TOPIC: &str = "switcher.frontmost";

/// Switchy re-evaluates its shortcut-disabling exceptions from `NSWorkspace`'s application
/// activation notification instead of polling. This does the same: the first call installs one
/// observer that announces `FRONTMOST_TOPIC`, which asks the `shortcutIgnored` resource again.
pub fn watch_frontmost(native: exact_runner::Native) {
    use objc2_app_kit::NSWorkspaceDidActivateApplicationNotification;
    use objc2_foundation::NSNotification;
    use std::{ptr::NonNull, sync::Once};
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let block = block2::RcBlock::new(move |_: NonNull<NSNotification>| {
            native.changed(FRONTMOST_TOPIC);
        });
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: The block is `'static` and the notification name is the AppKit constant.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                None,
                &block,
            )
        };
        // The observation lasts for the whole run.
        std::mem::forget(token);
    });
}
