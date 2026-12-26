//! With "Tap to click" on, macOS clicks on every tap, so a double-tap on Copy would first click the
//! selection away. A click that comes from a tap on a Trackpad Button waits here: it is dropped when
//! a second tap presses the button, and happens a moment later when none follows. Pressing the
//! trackpad down is never held back: that click comes while the finger is still on the glass.
use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// Marks the clicks that happen later, so they are not held a second time.
const OURS: i64 = 0x6461_7368;
/// macOS clicks this soon after the finger that tapped has left.
pub const CLICK: Duration = Duration::from_millis(250);
/// How often a waiting click looks whether a second tap may still come.
const LOOK: Duration = Duration::from_millis(40);

/// What a click that arrives now belongs to.
#[derive(Clone, Copy, PartialEq)]
pub enum Origin {
    /// The first tap on a button.
    First,
    /// The second one, which pressed the button.
    Second,
    Elsewhere,
}

struct Tap(CFRetained<CFMachPort>);
// SAFETY: A Mach port may be used from any thread; it is only ever switched on and off.
unsafe impl Send for Tap {}
struct Event(CFRetained<CGEvent>);
// SAFETY: A copy nobody else holds.
unsafe impl Send for Event {}

struct Clicks {
    tap: Option<Tap>,
    on: bool,
    waiting: Vec<Event>,
    /// The button of a held or dropped click has not come up yet; `true` when it was dropped.
    down: Option<bool>,
    pressed: Option<Instant>,
}
static CLICKS: Mutex<Clicks> = Mutex::new(Clicks {
    tap: None,
    on: false,
    waiting: Vec::new(),
    down: None,
    pressed: None,
});
fn clicks() -> MutexGuard<'static, Clicks> {
    CLICKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a button was pressed so recently that its tap's click is still to come.
pub fn pressed_just_now() -> bool {
    clicks().pressed.is_some_and(|at| at.elapsed() < CLICK)
}

/// A second tap pressed a button: the first one's click is dropped and the second one's will be.
pub fn pressed() {
    let mut clicks = clicks();
    clicks.waiting.clear();
    if clicks.down == Some(false) {
        clicks.down = Some(true);
    }
    clicks.pressed = Some(Instant::now());
}

/// Starts or stops looking at clicks. Without Accessibility permission macOS allows none of it, and
/// the next call tries again.
pub fn watch(on: bool) {
    let mut clicks = clicks();
    if on && clicks.tap.is_none() {
        clicks.tap = listen();
    }
    if let Some(tap) = &clicks.tap
        && clicks.on != on
    {
        CGEvent::tap_enable(&tap.0, on);
        clicks.on = on;
    }
}

fn listen() -> Option<Tap> {
    let mask = |kind: CGEventType| 1 << kind.0;
    let events: CGEventMask = mask(CGEventType::LeftMouseDown) | mask(CGEventType::LeftMouseUp);
    // SAFETY: The callback is a static function and takes no user data.
    let tap = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            events,
            Some(arrived),
            std::ptr::null_mut(),
        )
    }?;
    CGEvent::tap_enable(&tap, false);
    struct Source(CFRetained<CFRunLoopSource>);
    // SAFETY: Handed to the one thread that uses it.
    unsafe impl Send for Source {}
    let source = Source(CFMachPort::new_run_loop_source(None, Some(&tap), 0)?);
    // Every click on the Mac waits for the answer, so it may not wait for the main thread.
    std::thread::Builder::new()
        .name("trackpad clicks".into())
        .spawn(move || {
            let source = source;
            if let Some(run_loop) = CFRunLoop::current() {
                // SAFETY: CoreFoundation's constant.
                run_loop.add_source(Some(&source.0), unsafe { kCFRunLoopCommonModes });
                CFRunLoop::run();
            }
        })
        .ok()?;
    Some(Tap(tap))
}

unsafe extern "C-unwind" fn arrived(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    _: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: The event lives for this call.
    let pass = objc2::rc::autoreleasepool(|_| handle(kind, unsafe { event.as_ref() }));
    if pass {
        event.as_ptr()
    } else {
        std::ptr::null_mut()
    }
}

/// Whether the event goes on to its app.
fn handle(kind: CGEventType, event: &CGEvent) -> bool {
    match kind {
        CGEventType::LeftMouseDown => {
            if CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData) == OURS
            {
                return true;
            }
            // Asked before the lock: `pressed` is called with the trackpad's state unlocked.
            let origin = super::click_origin();
            let mut clicks = clicks();
            match origin {
                Origin::Elsewhere => {
                    clicks.down = None;
                    return true;
                }
                Origin::First => {
                    clicks
                        .waiting
                        .extend(CGEvent::new_copy(Some(event)).map(Event));
                    clicks.down = Some(false);
                    drop(clicks);
                    look_later();
                }
                Origin::Second => clicks.down = Some(true),
            }
            false
        }
        CGEventType::LeftMouseUp => {
            if CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData) == OURS
            {
                return true;
            }
            let mut clicks = clicks();
            match clicks.down.take() {
                None => true,
                // The click it ends has already happened.
                Some(false) if clicks.waiting.is_empty() => true,
                Some(false) => {
                    clicks
                        .waiting
                        .extend(CGEvent::new_copy(Some(event)).map(Event));
                    false
                }
                Some(true) => false,
            }
        }
        CGEventType::TapDisabledByTimeout => {
            let clicks = clicks();
            if let Some(tap) = clicks.tap.as_ref().filter(|_| clicks.on) {
                CGEvent::tap_enable(&tap.0, true);
            }
            true
        }
        _ => true,
    }
}

fn look_later() {
    if let Ok(when) = dispatch2::DispatchTime::try_from(LOOK) {
        let _ = dispatch2::DispatchQueue::main().after(when, || {
            if super::second_tap_may_follow() {
                look_later();
                return;
            }
            let waiting = std::mem::take(&mut clicks().waiting);
            for Event(event) in waiting {
                CGEvent::set_integer_value_field(
                    Some(&event),
                    CGEventField::EventSourceUserData,
                    OURS,
                );
                CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
            }
        });
    }
}
