//! Spaces and displays, as Switchy's `Spaces.swift` reads them.
//!
//! macOS has no public API for Mission Control Spaces, so this calls the same private
//! WindowServer functions Switchy does (`CGSCopyManagedDisplaySpaces`,
//! `CGSCopyWindowsWithOptionsAndTags`, `CGSCopyActiveMenuBarDisplayIdentifier`) plus
//! `_AXUIElementGetWindow`. Each is looked up with `dlsym`, so a macOS release that drops one
//! degrades to "no Space information" (every Space filter then lets windows through) instead of
//! failing to launch. This is the second deliberate exception to `macos.rs`'s public-API-only
//! rule, next to `hotkey.rs`.
use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, TCFType},
    dictionary::CFDictionary,
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
};

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const std::ffi::c_char) -> *mut c_void;
}

const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;

/// Switchy's `CGSCopyWindowsOptions`: invisible1 | screenSaverLevel1000 | invisible2, which
/// also lists the windows of apps shown on every Space.
const WINDOW_OPTIONS: u32 = 1 | 2 | 4;

type MainConnection = unsafe extern "C" fn() -> u32;
type CopyDisplaySpaces = unsafe extern "C" fn(u32) -> CFArrayRef;
type CopyWindows =
    unsafe extern "C" fn(u32, u32, CFArrayRef, u32, *mut u64, *mut u64) -> CFArrayRef;
type MenuBarDisplay = unsafe extern "C" fn(u32) -> CFStringRef;
type AxWindow = unsafe extern "C" fn(*const c_void, *mut u32) -> i32;

fn symbol<T: Copy>(name: &std::ffi::CStr) -> Option<T> {
    debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
    // SAFETY: `dlsym` only reads the symbol table. Every caller names a function whose C
    // signature matches `T` (see Switchy's SkyLight and HIServices wrappers).
    let found = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
    // SAFETY: `T` is a function pointer, the same size as the non-null address checked here.
    (!found.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&found) })
}

/// The window id behind an Accessibility window element, if the private call exists.
pub fn window_id(element: *const c_void) -> Option<u32> {
    let get: AxWindow = symbol(c"_AXUIElementGetWindow")?;
    let mut id = 0u32;
    // SAFETY: `element` is a live AXUIElement owned by the caller; `id` is a valid out pointer.
    let code = unsafe { get(element, &mut id) };
    (code == 0 && id != 0).then_some(id)
}

pub struct Display {
    pub uuid: String,
    pub spaces: Vec<u64>,
    pub current: u64,
}

/// Everything about Spaces for one switcher refresh.
#[derive(Default)]
pub struct Spaces {
    pub displays: Vec<Display>,
    /// Space id to its 1-based index across displays, in Mission Control order.
    index: HashMap<u64, usize>,
    /// Window id to the Spaces it sits on.
    windows: HashMap<u32, Vec<u64>>,
}

fn number(value: &CFType) -> Option<i64> {
    value.downcast::<CFNumber>().and_then(|n| n.to_i64())
}

fn dictionary_get(dict: &CFDictionary<*const c_void, *const c_void>, key: &str) -> Option<CFType> {
    let key = CFString::new(key);
    dict.find(key.as_concrete_TypeRef() as *const c_void)
        // SAFETY: Values inside a CFDictionary are CF objects that live as long as it does.
        .map(|v| unsafe { CFType::wrap_under_get_rule(*v) })
}

fn space_id(space: &CFType) -> Option<u64> {
    let dict = space.downcast::<CFDictionary>()?;
    number(&dictionary_get(&dict, "id64")?).map(|n| n as u64)
}

/// `None` when WindowServer's Space functions are unavailable on this macOS.
pub fn snapshot() -> Option<Spaces> {
    let connection: MainConnection = symbol(c"CGSMainConnectionID")?;
    let copy_displays: CopyDisplaySpaces = symbol(c"CGSCopyManagedDisplaySpaces")?;
    let copy_windows: CopyWindows = symbol(c"CGSCopyWindowsWithOptionsAndTags")?;
    // SAFETY: These take and return the C types declared above; the array is a Create-rule
    // return, so it is wrapped once and released by Drop.
    let (cid, raw) = unsafe {
        let cid = connection();
        (cid, copy_displays(cid))
    };
    if raw.is_null() {
        return None;
    }
    let list = unsafe { CFArray::<*const c_void>::wrap_under_create_rule(raw) };
    let main = super::screen::main_uuid();
    let mut spaces = Spaces::default();
    for entry in list.iter() {
        // SAFETY: Array items are CF objects owned by `list`.
        let entry = unsafe { CFType::wrap_under_get_rule(*entry) };
        let Some(dict) = entry.downcast::<CFDictionary>() else {
            continue;
        };
        let mut uuid = dictionary_get(&dict, "Display Identifier")
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string())
            .unwrap_or_default();
        if uuid == "Main" {
            uuid = main.clone().unwrap_or(uuid);
        }
        let ids: Vec<u64> = dictionary_get(&dict, "Spaces")
            .and_then(|v| v.downcast::<CFArray>())
            .map(|a| {
                a.iter()
                    .filter_map(|s| {
                        // SAFETY: As above.
                        space_id(&unsafe { CFType::wrap_under_get_rule(*s) })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let current = dictionary_get(&dict, "Current Space")
            .and_then(|v| space_id(&v))
            .unwrap_or_default();
        spaces.displays.push(Display {
            uuid,
            spaces: ids,
            current,
        });
    }
    let mut next = 1;
    for display in &spaces.displays {
        for id in &display.spaces {
            spaces.index.insert(*id, next);
            next += 1;
        }
    }
    // One query per Space, inverted into window id to Spaces (Switchy's `allSpaceIds` walk).
    let all: Vec<u64> = spaces
        .displays
        .iter()
        .flat_map(|d| d.spaces.iter().copied())
        .collect();
    for id in all {
        let ids = CFArray::from_CFTypes(&[CFNumber::from(id as i64)]);
        let (mut set, mut clear) = (0u64, 0u64);
        // SAFETY: `ids` outlives the call; the tag pointers are valid out parameters.
        let found = unsafe {
            copy_windows(
                cid,
                0,
                ids.as_concrete_TypeRef(),
                WINDOW_OPTIONS,
                &mut set,
                &mut clear,
            )
        };
        if found.is_null() {
            continue;
        }
        let found = unsafe { CFArray::<*const c_void>::wrap_under_create_rule(found) };
        for wid in found.iter() {
            // SAFETY: As above.
            if let Some(wid) = number(&unsafe { CFType::wrap_under_get_rule(*wid) }) {
                spaces.windows.entry(wid as u32).or_default().push(id);
            }
        }
    }
    Some(spaces)
}

impl Spaces {
    pub fn visible(&self) -> HashSet<u64> {
        self.displays.iter().map(|d| d.current).collect()
    }

    pub fn of_window(&self, wid: u32) -> &[u64] {
        self.windows.get(&wid).map_or(&[], Vec::as_slice)
    }

    pub fn index_of(&self, space: u64) -> Option<usize> {
        self.index.get(&space).copied()
    }

    /// The Spaces of the display with this uuid.
    pub fn spaces_of_display(&self, uuid: &str) -> Vec<u64> {
        self.displays
            .iter()
            .find(|d| d.uuid == uuid)
            .map(|d| d.spaces.clone())
            .unwrap_or_default()
    }
}

/// The uuid of the display whose menu bar is active, if the private call exists.
pub fn active_menu_bar_display() -> Option<String> {
    let connection: MainConnection = symbol(c"CGSMainConnectionID")?;
    let active: MenuBarDisplay = symbol(c"CGSCopyActiveMenuBarDisplayIdentifier")?;
    // SAFETY: Create-rule CFString return; null means none.
    let raw = unsafe { active(connection()) };
    (!raw.is_null()).then(|| unsafe { CFString::wrap_under_create_rule(raw) }.to_string())
}
