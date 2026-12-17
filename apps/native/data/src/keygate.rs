//! Keys typed right after an overlay's global shortcut. Opening the launcher, the Clipboard
//! shelf or the character picker takes the Contract several thread hops (shortcut action,
//! remembered target, `presentSurface`, `afterPresent`'s focus), about 150 ms. Keys typed in that
//! time went to the app behind or into no field. Here the press itself, on the main thread, makes
//! the panel key and holds every key down; the Contract releases them (`releaseKeys`) once its
//! search field reports focus, and they are replayed in order.
use super::surface;
use objc2::{
    MainThreadMarker, Message,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{NSApplication, NSEvent, NSEventMask, NSEventType, NSWindow, NSWorkspace};
use objc2_core_graphics::{CGEvent, CGEventType};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSString};
use std::{cell::RefCell, ptr::NonNull, time::Duration};

/// Posted by the Exact global-shortcuts package on each press (`global-shortcut-press.patch`).
const PRESSED: &str = "ExactGlobalShortcutPressed";
/// The shortcuts whose overlay opens on a search field.
const SEARCHING: [&str; 3] = ["launcher", "clipboard", "emoji"];
/// A release that never comes (the Contract opened nothing) must not hold the keyboard.
const LIMIT: Duration = Duration::from_millis(1000);

#[derive(Default)]
struct Gate {
    observer: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    monitor: Option<Retained<AnyObject>>,
    held: Vec<Retained<NSEvent>>,
    /// Bumped by each hold, so a stale timeout leaves a later hold alone.
    epoch: u64,
    /// The surface generation when this hold ordered the window in itself, if it did.
    ordered: Option<u64>,
    /// The app in front when the hold began: the only app held keys may go back to.
    front: Option<i32>,
}

thread_local! {
    static GATE: RefCell<Gate> = RefCell::new(Gate::default());
}

/// Starts listening for shortcut presses. Called once, from any thread.
pub fn install() {
    dispatch2::DispatchQueue::main().exec_async(|| {
        GATE.with(|gate| {
            let mut gate = gate.borrow_mut();
            if gate.observer.is_some() {
                return;
            }
            let block = block2::RcBlock::new(|note: NonNull<NSNotification>| {
                let note = unsafe { note.as_ref() };
                let id = note
                    .userInfo()
                    .and_then(|info| info.objectForKey(&NSString::from_str("id")))
                    .and_then(|id| id.downcast::<NSString>().ok())
                    .map(|id| id.to_string())
                    .unwrap_or_default();
                if SEARCHING.contains(&id.as_str()) {
                    hold();
                }
            });
            gate.observer = Some(unsafe {
                NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                    Some(&NSString::from_str(PRESSED)),
                    None,
                    None,
                    &block,
                )
            });
        });
    });
}

fn window(main: MainThreadMarker) -> Option<Retained<NSWindow>> {
    NSApplication::sharedApplication(main)
        .windows()
        .iter()
        .find(|w| w.title().to_string() == "Dashflow")
}

fn hold() {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let Some(window) = window(main) else { return };
    let epoch = GATE.with(|gate| {
        let mut gate = gate.borrow_mut();
        gate.epoch += 1;
        gate.front = frontmost();
        if gate.monitor.is_none() {
            let local = block2::RcBlock::new(|event: NonNull<NSEvent>| {
                let event = unsafe { event.as_ref() };
                if event.r#type() != NSEventType::KeyDown {
                    return event as *const NSEvent as *mut NSEvent;
                }
                GATE.with(|gate| gate.borrow_mut().held.push(event.retain()));
                std::ptr::null_mut()
            });
            gate.monitor = unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &local)
            };
        }
        gate.epoch
    });
    if !window.isKeyWindow() {
        // Hidden: order it in transparent where it last was; `surface::show` places and fades it
        // in moments later.
        if !window.isVisible() {
            window.setAlphaValue(0.0);
            GATE.with(|gate| gate.borrow_mut().ordered = Some(surface::generation()));
        }
        // The overlay is a nonactivating panel: it takes the keyboard without activating
        // Dashflow, also while another app holds Secure Event Input.
        window.makeKeyAndOrderFront(None);
    }
    let timeout = dispatch2::DispatchTime::try_from(LIMIT).unwrap_or(dispatch2::DispatchTime::NOW);
    let _ = dispatch2::DispatchQueue::main().after(timeout, move || {
        if GATE.with(|gate| gate.borrow().epoch) == epoch {
            release(true);
        }
    });
}

/// Replays the held keys into the window, in order, and lets later keys through. Main thread.
/// `abandon`: the hold timed out without the Contract's release.
fn release(abandon: bool) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let (held, ordered, front) = GATE.with(|gate| {
        let mut gate = gate.borrow_mut();
        gate.epoch += 1;
        if let Some(monitor) = gate.monitor.take() {
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        (
            std::mem::take(&mut gate.held),
            gate.ordered.take(),
            gate.front.take(),
        )
    });
    let window = window(main);
    // Nothing was shown since this hold ordered the window in: put the invisible panel away
    // again instead of leaving it holding the keyboard.
    if abandon
        && let (Some(generation), Some(window)) = (ordered, &window)
        && generation == surface::generation()
    {
        window.orderOut(None);
        // The keys were meant for the app the person is in, which has the keyboard again. Only
        // that app gets them, and none while a password field holds Secure Event Input: keys
        // typed for one app must never land in another.
        if let Some(pid) = front
            && frontmost() == Some(pid)
            && !unsafe { IsSecureEventInputEnabled() }
        {
            for event in held {
                repost(&event, pid);
            }
        }
        return;
    }
    let app = NSApplication::sharedApplication(main);
    for event in held {
        app.sendEvent(&event);
    }
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}

/// The frontmost app's pid, unless it is Dashflow.
fn frontmost() -> Option<i32> {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
        .filter(|pid| *pid != std::process::id() as i32)
}

/// Posts a held key down, and its key up (which went to the panel), to the app `pid` only.
fn repost(event: &NSEvent, pid: i32) {
    let Some(down) = event.CGEvent() else { return };
    let up = CGEvent::new_copy(Some(&down));
    CGEvent::post_to_pid(pid, Some(&down));
    if let Some(up) = up {
        CGEvent::set_type(Some(&up), CGEventType::KeyUp);
        CGEvent::post_to_pid(pid, Some(&up));
    }
}

/// `releaseKeys`: the Contract's search field has the focus. Any thread.
pub fn release_soon() {
    dispatch2::DispatchQueue::main().exec_async(|| release(false));
}
