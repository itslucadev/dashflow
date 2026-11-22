//! Display lookup for the switcher, in Quartz global coordinates (origin top-left of the main
//! display), the same space Accessibility window frames use.
//!
//! It deliberately avoids `NSScreen`: data answers run off the main thread, where AppKit screen
//! objects must not be touched, while CoreGraphics display functions are thread-safe. The panel
//! maps the chosen display id back to its `NSScreen` on the main thread (`surface.rs`).
use super::spaces;
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    string::{CFString, CFStringRef},
};
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use objc2_app_kit::NSWorkspace;
use std::{ffi::c_void, sync::Mutex};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> *const c_void;
    fn CGEventCreate(source: *const c_void) -> CFTypeRef;
    fn CGEventGetLocation(event: CFTypeRef) -> CGPoint;
    fn CGWarpMouseCursorPosition(point: CGPoint) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFUUIDCreateString(allocator: *const c_void, uuid: *const c_void) -> CFStringRef;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXValueGetValue(value: CFTypeRef, kind: i32, out: *mut c_void) -> bool;
}

const AX_VALUE_POINT: i32 = 1;
const AX_VALUE_SIZE: i32 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn contains(&self, point: (f64, f64)) -> bool {
        point.0 >= self.x
            && point.0 < self.x + self.w
            && point.1 >= self.y
            && point.1 < self.y + self.h
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }
}

#[derive(Clone, Debug)]
pub struct Display {
    pub id: u32,
    pub uuid: String,
    pub bounds: Rect,
}

fn uuid_of(display: u32) -> String {
    // SAFETY: Both calls follow the Create rule; each result is wrapped once and released by Drop.
    unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(display);
        if uuid.is_null() {
            return String::new();
        }
        let uuid = CFType::wrap_under_create_rule(uuid as CFTypeRef);
        let text = CFUUIDCreateString(std::ptr::null(), uuid.as_CFTypeRef());
        if text.is_null() {
            return String::new();
        }
        CFString::wrap_under_create_rule(text).to_string()
    }
}

pub fn displays() -> Vec<Display> {
    let mut ids = [0u32; 32];
    let mut count = 0u32;
    // SAFETY: `ids` holds the 32 entries announced and `count` is a valid out parameter.
    if unsafe { CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut count) } != 0 {
        return vec![];
    }
    ids.iter()
        .take(count as usize)
        .map(|&id| {
            // SAFETY: Plain value call on an active display id.
            let b = unsafe { CGDisplayBounds(id) };
            Display {
                id,
                uuid: uuid_of(id),
                bounds: Rect {
                    x: b.origin.x,
                    y: b.origin.y,
                    w: b.size.width,
                    h: b.size.height,
                },
            }
        })
        .collect()
}

/// The display Switchy calls "Main" in Space listings: the one with the menu bar origin.
pub fn main_uuid() -> Option<String> {
    // SAFETY: Plain value call.
    let id = unsafe { CGMainDisplayID() };
    Some(uuid_of(id)).filter(|u| !u.is_empty())
}

fn mouse() -> Option<(f64, f64)> {
    // SAFETY: A null source yields an event at the current state; the Create-rule result is
    // wrapped once.
    unsafe {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let event = CFType::wrap_under_create_rule(event);
        let p = CGEventGetLocation(event.as_CFTypeRef());
        Some((p.x, p.y))
    }
}

/// The frame of an Accessibility window element.
pub fn element_frame(element: *const c_void) -> Option<Rect> {
    let position = crate::macos::attribute(element, "AXPosition")?;
    let size = crate::macos::attribute(element, "AXSize")?;
    let mut point = CGPoint::new(0.0, 0.0);
    let mut extent = CGSize::new(0.0, 0.0);
    // SAFETY: The AXValue types are the ones Accessibility documents for these attributes and
    // the out pointers match their C layouts.
    let ok = unsafe {
        AXValueGetValue(
            position.as_CFTypeRef(),
            AX_VALUE_POINT,
            &mut point as *mut CGPoint as *mut c_void,
        ) && AXValueGetValue(
            size.as_CFTypeRef(),
            AX_VALUE_SIZE,
            &mut extent as *mut CGSize as *mut c_void,
        )
    };
    ok.then_some(Rect {
        x: point.x,
        y: point.y,
        w: extent.width,
        h: extent.height,
    })
}

/// The display last seen holding the focused window, kept for the moments Dashflow itself is
/// frontmost (the panel is open) so a resize does not hop screens.
static LAST_ACTIVE: Mutex<Option<u32>> = Mutex::new(None);

fn focused_display(all: &[Display]) -> Option<u32> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    if app.processIdentifier() == std::process::id() as i32 {
        return *LAST_ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    }
    let element = crate::macos::application_element(app.processIdentifier());
    let window = crate::macos::attribute(element.as_CFTypeRef(), "AXFocusedWindow")?;
    let frame = element_frame(window.as_CFTypeRef())?;
    let id = all.iter().find(|d| d.bounds.contains(frame.center()))?.id;
    *LAST_ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
    Some(id)
}

/// Switchy's `showOnScreen`: `active` is the screen of the focused window, falling back to the
/// active menu bar screen; `mouse` the screen holding the pointer; `menubar` the main screen.
pub fn choose(choice: &str) -> Option<Display> {
    let all = displays();
    let main = unsafe { CGMainDisplayID() };
    let id = match choice {
        "mouse" => {
            let point = mouse();
            point.and_then(|p| all.iter().find(|d| d.bounds.contains(p)).map(|d| d.id))
        }
        "menubar" => Some(main),
        _ => focused_display(&all).or_else(|| {
            let uuid = spaces::active_menu_bar_display()?;
            all.iter().find(|d| d.uuid == uuid).map(|d| d.id)
        }),
    }
    .unwrap_or(main);
    all.into_iter().find(|d| d.id == id)
}

/// The display holding the focused window right now, Switchy's `NSScreen.active()`.
pub fn active_display() -> Option<u32> {
    choose("active").map(|d| d.id)
}

/// Switchy's `cursorFollowFocus` after `window.focus()`: warp the pointer to the window center
/// (`always`), or only when the window sits on another display than `active`, the display of the
/// window that was focused before (`differentScreen`). `never` and anything unknown do nothing.
pub fn follow_focus(mode: &str, element: *const c_void, active: Option<u32>) {
    if mode != "always" && mode != "differentScreen" {
        return;
    }
    let Some(frame) = element_frame(element) else {
        return;
    };
    let center = frame.center();
    if mode == "differentScreen" {
        let target = displays()
            .into_iter()
            .find(|d| d.bounds.contains(center))
            .map(|d| d.id);
        if target == active {
            return;
        }
    }
    // SAFETY: Plain value call; the point is in Quartz global coordinates like the frame.
    unsafe {
        CGWarpMouseCursorPosition(CGPoint::new(center.0, center.1));
    }
}
