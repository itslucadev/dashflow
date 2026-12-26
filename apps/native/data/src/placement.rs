//! The launcher's position, drag, snapping and click-outside signal.
//!
//! Tinycast's `PalettePlacement` and `WindowDragHandle`: the launcher keeps one global position,
//! stored relative to the visible frame, anchored at the top edge of the visible bar so the
//! Compact Bar and the Result List share it. Dragging snaps to the horizontal center and to the
//! home, centered and top lines, with haptics. While dragging, `guides` shows two vertical lines
//! that enclose the centered launcher and a horizontal line for the home and top lines; the
//! screen-centered line snaps without one.
use crate::guides;
use exact_runner::Value;
use objc2::{MainThreadMarker, Message, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSApplicationDidResignActiveNotification, NSEvent, NSEventMask,
    NSEventTrackingRunLoopMode, NSEventType, NSHapticFeedbackManager, NSHapticFeedbackPattern,
    NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer, NSWindow,
    NSWindowDidResignKeyNotification,
};
use objc2_foundation::{NSDate, NSNotification, NSNotificationCenter, NSPoint, NSRect};
use std::{
    cell::RefCell,
    ptr::NonNull,
    sync::{Mutex, OnceLock},
};

/// The topic the `launcherStatus` resource watches.
pub const TOPIC: &str = "launcher.status";
/// Default top edge, as a fraction of the visible frame's height from its top (Tinycast).
pub const HOME_Y: f64 = 0.18;
/// The tallest Result List; the bar may not sit lower than where it would still fit.
pub const LIST_HEIGHT: f64 = 475.0;
/// While searching, the Result List's header drags only left of the query: its magnifier.
const SEARCH_GLYPH_WIDTH: f64 = 44.0;
const TOP_MARGIN: f64 = 16.0;
const SNAP: f64 = 12.0;
/// Tinycast `PalettePlacement`: a snap engages only below this pointer speed.
const ENTRY_SPEED: f64 = 600.0;
/// Tinycast `WindowDragHandle`: a press that moves less is a click.
const SLOP: f64 = 3.0;
/// The snap lines of `y_targets` that show a guide: home and top.
const GUIDED: [usize; 2] = [0, 2];

/// What `launcherStatus` reports: shows, the last dragged position, drags and click-outside
/// resignations. The counters only grow, so the Contract reacts to each change.
#[derive(Clone, Copy)]
struct Status {
    shown: u64,
    position: Option<(f64, f64)>,
    moved: u64,
    resigned: u64,
}

static STATUS: Mutex<Status> = Mutex::new(Status {
    shown: 0,
    position: None,
    moved: 0,
    resigned: 0,
});
static ANNOUNCE: OnceLock<exact_runner::Native> = OnceLock::new();

pub fn watch(native: exact_runner::Native) {
    let _ = ANNOUNCE.set(native);
}

fn update(change: impl FnOnce(&mut Status)) {
    change(&mut STATUS.lock().unwrap_or_else(|e| e.into_inner()));
    if let Some(native) = ANNOUNCE.get() {
        native.changed(TOPIC);
    }
}

/// The `LauncherStatus` record; `position` is `[x, y]`, or empty before the first drag.
pub fn status() -> Value {
    let status = *STATUS.lock().unwrap_or_else(|e| e.into_inner());
    let position = status
        .position
        .map_or_else(Vec::new, |(x, y)| vec![Value::Number(x), Value::Number(y)]);
    Value::record(vec![
        Value::Number(status.shown as f64),
        Value::list(position),
        Value::Number(status.moved as f64),
        Value::Number(status.resigned as f64),
    ])
}

/// The launcher is on screen: its entrance runs from now.
pub fn shown() {
    update(|s| s.shown += 1);
}

/// What a press on the launcher may drag, set by every show.
#[derive(Clone, Copy, Default)]
pub struct Grip {
    pub enabled: bool,
    pub compact: bool,
    pub searching: bool,
    /// The Compact Bar's search capsule width, starting at `pad`; the Result List's header height.
    pub capsule_width: f64,
    pub bar_height: f64,
    pub pad: f64,
    pub scale: f64,
}

/// The shared window and what its presses drag while it shows the launcher.
#[derive(Default)]
struct Session {
    window: Option<Retained<NSWindow>>,
    grip: Grip,
    /// Whether the window shows the launcher (not Settings, Clipboard or the switcher).
    launcher: bool,
    installed: bool,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::default());
}

/// The visible bar's top edge and center for a relative position (the default when `None`),
/// clamped to `visible`.
pub fn place(visible: NSRect, rel: Option<(f64, f64)>, width: f64, list: f64) -> (f64, f64) {
    let (rx, ry) = rel.unwrap_or((0.5, HOME_Y));
    let x = visible.origin.x + rx * visible.size.width;
    let top = visible.origin.y + visible.size.height - ry * visible.size.height;
    (clamp_x(visible, x, width), clamp_top(visible, top, list))
}

fn clamp_x(visible: NSRect, x: f64, width: f64) -> f64 {
    let half = (width / 2.0).min(visible.size.width / 2.0);
    x.clamp(
        visible.origin.x + half,
        visible.origin.x + visible.size.width - half,
    )
}

fn clamp_top(visible: NSRect, top: f64, list: f64) -> f64 {
    let max = visible.origin.y + visible.size.height;
    top.clamp((visible.origin.y + list).min(max), max)
}

/// Home, screen-centered and top snap lines for the bar's top edge.
fn y_targets(visible: NSRect, list: f64) -> [f64; 3] {
    let max = visible.origin.y + visible.size.height;
    [
        max - HOME_Y * visible.size.height,
        visible.origin.y + visible.size.height / 2.0 + list / 2.0,
        max - TOP_MARGIN,
    ]
    .map(|t| clamp_top(visible, t, list))
}

/// Shows the launcher in `window` with `grip`, installing the monitor and observers once.
pub fn arm(window: &NSWindow, grip: Grip) {
    let installed = SESSION.with(|s| {
        let mut s = s.borrow_mut();
        s.window = Some(window.retain());
        s.grip = grip;
        s.launcher = true;
        std::mem::replace(&mut s.installed, true)
    });
    if installed {
        return;
    }
    let local = block2::RcBlock::new(|event: NonNull<NSEvent>| {
        // SAFETY: AppKit passes a live event for the duration of the block.
        if drag(unsafe { event.as_ref() }) {
            std::ptr::null_mut()
        } else {
            event.as_ptr()
        }
    });
    // SAFETY: The handler returns the event or null, as the monitor contract requires.
    if let Some(token) = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &local)
    } {
        // The monitor lasts for the whole run.
        std::mem::forget(token);
    }
    let resigned = block2::RcBlock::new(|_: NonNull<NSNotification>| {
        // Decide after AppKit settles the new key window (a sheet or menu keeps the launcher).
        dispatch2::DispatchQueue::main().exec_async(check_resigned);
    });
    let center = NSNotificationCenter::defaultCenter();
    for name in [
        // SAFETY: AppKit notification-name constants.
        unsafe { NSWindowDidResignKeyNotification },
        unsafe { NSApplicationDidResignActiveNotification },
    ] {
        // SAFETY: The block is `'static`; the observation lasts for the whole run.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &resigned)
        };
        std::mem::forget(token);
    }
}

/// Stops dragging and resignation signals while the window shows anything but the launcher.
pub fn disarm() {
    SESSION.with(|s| {
        let mut s = s.borrow_mut();
        s.grip = Grip::default();
        s.launcher = false;
    });
}

/// The window while it shows the launcher, with its grip.
fn launcher() -> Option<(Retained<NSWindow>, Grip)> {
    SESSION.with(|s| {
        let s = s.borrow();
        s.launcher
            .then(|| s.window.clone().map(|w| (w, s.grip)))
            .flatten()
    })
}

fn check_resigned() {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let Some((window, _)) = launcher() else {
        return;
    };
    if !window.isVisible() || window.attachedSheet().is_some() {
        return;
    }
    let app = NSApplication::sharedApplication(main);
    if app.modalWindow().is_some() {
        return;
    }
    let ours =
        |w: &NSWindow| w == &*window || w.parentWindow().is_some_and(|parent| parent == window);
    // The overlay is a nonactivating panel: it is key while Dashflow stays inactive behind the
    // app the person was in, so only the key window says whether the launcher still has them.
    if app.keyWindow().is_none_or(|key| !ours(&key)) {
        update(|s| s.resigned += 1);
    }
}

fn haptic(pattern: NSHapticFeedbackPattern) {
    NSHapticFeedbackManager::defaultPerformer()
        .performFeedbackPattern_performanceTime(pattern, NSHapticFeedbackPerformanceTime::Now);
}

/// One axis' snap state: Tinycast's entry gate and 2x release hysteresis.
#[derive(Default)]
struct Axis {
    snapped: Option<usize>,
}

impl Axis {
    fn resolve(&mut self, raw: f64, targets: &[f64], speed: f64) -> (f64, bool) {
        if let Some(i) = self.snapped
            && (raw - targets[i]).abs() < SNAP * 2.0
        {
            return (targets[i], false);
        }
        self.snapped = None;
        if speed < ENTRY_SPEED
            && let Some((i, _)) = targets
                .iter()
                .enumerate()
                .map(|(i, t)| (i, (raw - t).abs()))
                .filter(|(_, d)| *d < SNAP)
                .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            self.snapped = Some(i);
            return (targets[i], true);
        }
        (raw, false)
    }
}

/// Whether a press at `at` in a launcher window of `height` lands on its grip.
fn on_grip(grip: &Grip, at: NSPoint, height: f64) -> bool {
    if grip.compact {
        at.x >= grip.pad
            && at.x <= grip.pad + grip.capsule_width
            && at.y >= grip.pad
            && at.y <= height - grip.pad
    } else {
        at.y >= height - grip.bar_height
            && (!grip.searching || at.x < (SEARCH_GLYPH_WIDTH * grip.scale).round())
    }
}

/// Runs a drag for a press on the launcher's grip; false leaves the press to the view.
fn drag(down: &NSEvent) -> bool {
    let Some(main) = MainThreadMarker::new() else {
        return false;
    };
    let Some((window, grip)) = launcher() else {
        return false;
    };
    let frame = window.frame();
    if !grip.enabled
        || down.window(main).is_none_or(|w| w != window)
        || !on_grip(&grip, down.locationInWindow(), frame.size.height)
    {
        return false;
    }
    let Some(visible) = window.screen().map(|s| s.visibleFrame()) else {
        return false;
    };
    let app = NSApplication::sharedApplication(main);
    let start = NSEvent::mouseLocation();
    let pad = if grip.compact { grip.pad } else { 0.0 };
    let list = (LIST_HEIGHT * grip.scale).round();
    let start_x = frame.origin.x + frame.size.width / 2.0;
    let start_top = frame.origin.y + frame.size.height - pad;
    let ys = y_targets(visible, list);
    let xs = [visible.origin.x + visible.size.width / 2.0];
    // The visible window's edges when centered: the vertical guides enclose it.
    let half = (frame.size.width / 2.0 - pad).max(0.0);
    let edges = [xs[0] - half, xs[0] + half];
    let (mut ax, mut ay) = (Axis::default(), Axis::default());
    let mut moving = false;
    let mut last = (start, down.timestamp());
    let mut placed = (start_x, start_top);
    let mask = NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp;
    let future = NSDate::distantFuture();
    loop {
        // SAFETY: The AppKit run-loop mode constant.
        let mode = unsafe { NSEventTrackingRunLoopMode };
        let Some(event) =
            app.nextEventMatchingMask_untilDate_inMode_dequeue(mask, Some(&future), mode, true)
        else {
            break;
        };
        let now = NSEvent::mouseLocation();
        if event.r#type() == NSEventType::LeftMouseUp {
            if !moving {
                // A click: hand the press and its release back to the view.
                app.postEvent_atStart(&event, true);
                return false;
            }
            break;
        }
        let (dx, dy) = (now.x - start.x, now.y - start.y);
        if !moving {
            if dx.hypot(dy) < SLOP {
                continue;
            }
            moving = true;
            haptic(NSHapticFeedbackPattern::Generic);
            guides::show(main, &window, visible, edges, &GUIDED.map(|i| ys[i]));
        }
        let dt = (event.timestamp() - last.1).max(1.0 / 240.0);
        let speed = (now.x - last.0.x).hypot(now.y - last.0.y) / dt;
        last = (now, event.timestamp());
        let raw_x = clamp_x(visible, start_x + dx, frame.size.width);
        let raw_top = clamp_top(visible, start_top + dy, list);
        let (x, snap_x) = ax.resolve(raw_x, &xs, speed);
        let (top, snap_y) = ay.resolve(raw_top, &ys, speed);
        if snap_x || snap_y {
            haptic(NSHapticFeedbackPattern::Alignment);
        }
        placed = (x, top);
        window.setFrameOrigin(NSPoint::new(
            x - frame.size.width / 2.0,
            top + pad - frame.size.height,
        ));
        guides::engage(
            ax.snapped.is_some(),
            ay.snapped.and_then(|s| GUIDED.iter().position(|&i| i == s)),
        );
    }
    guides::hide();
    let rel = (
        (placed.0 - visible.origin.x) / visible.size.width,
        (visible.origin.y + visible.size.height - placed.1) / visible.size.height,
    );
    update(|s| {
        s.position = Some(rel);
        s.moved += 1;
    });
    true
}
