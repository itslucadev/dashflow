//! Spaces and displays, as Switchy's `Spaces.swift` reads them.
//!
//! macOS has no public API for Mission Control Spaces, so this calls the same private
//! WindowServer functions Switchy does (`CGSCopyManagedDisplaySpaces`,
//! `CGSCopyWindowsWithOptionsAndTags`, `CGSCopyActiveMenuBarDisplayIdentifier`,
//! `CGSHWCaptureWindowList`, `SLSWindowQueryWindows`) plus `_AXUIElementGetWindow`. Each is looked up with `dlsym`, so a macOS release that drops one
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
type QueryWindows = unsafe extern "C" fn(u32, CFArrayRef, i32) -> *const c_void;
type QueryResult = unsafe extern "C" fn(*const c_void) -> *const c_void;
type IteratorAdvance = unsafe extern "C" fn(*const c_void) -> bool;
type IteratorWindow = unsafe extern "C" fn(*const c_void) -> u32;
type CaptureWindows = unsafe extern "C" fn(u32, *mut u32, u32, u32) -> CFArrayRef;

/// Switchy's `CGSWindowCaptureOptions`: ignoreGlobalClipShape | bestResolution | fullSize.
const CAPTURE_OPTIONS: u32 = (1 << 11) | (1 << 8) | (1 << 19);

fn symbol<T: Copy>(name: &std::ffi::CStr) -> Option<T> {
    debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
    // SAFETY: `dlsym` only reads the symbol table. Every caller names a function whose C
    // signature matches `T` (see Switchy's SkyLight and HIServices wrappers).
    let found = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
    // SAFETY: `T` is a function pointer, the same size as the non-null address checked here.
    (!found.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&found) })
}

/// A full Retina frame of one window from WindowServer, Switchy's
/// `WindowCaptureScreenshotsPrivateApi.oneTimeCapture`. Unlike ScreenCaptureKit it also captures
/// windows on another Space, in an inactive fullscreen Space, or minimized.
pub fn capture(
    wid: u32,
) -> Option<objc2_core_foundation::CFRetained<objc2_core_graphics::CGImage>> {
    let connection: MainConnection = symbol(c"CGSMainConnectionID")?;
    let capture: CaptureWindows = symbol(c"CGSHWCaptureWindowList")?;
    let mut wid = wid;
    // SAFETY: One window id in, a Create-rule CFArray of CGImages (or null) out.
    let raw = unsafe { capture(connection(), &mut wid, 1, CAPTURE_OPTIONS) };
    if raw.is_null() {
        return None;
    }
    let list = unsafe { CFArray::<*const c_void>::wrap_under_create_rule(raw) };
    let first = *list.iter().next()?;
    let image = std::ptr::NonNull::new(first as *mut objc2_core_graphics::CGImage)?;
    // SAFETY: The item is a CGImage owned by `list`; retaining it outlives the array.
    Some(unsafe { objc2_core_foundation::CFRetained::retain(image) })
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

/// Below this size a layer-0 WindowServer surface is a popover, sheet shadow or helper rather
/// than a window worth a tile.
const MIN_WINDOW_SIDE: f64 = 100.0;

/// WindowServer facts about one painted surface, Switchy's `PhysicalSurface`.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub level: i64,
    pub width: f64,
    pub height: f64,
    /// Attached to another window, as a sheet is, or the sharing control macOS adds to a window
    /// while its app is recorded.
    pub attached: bool,
}

/// Every WindowServer surface by wid, and each regular app's normal-layer windows on any Space by
/// owner pid. Unlike `AXWindows`, the latter also names windows on other Spaces and in fullscreen
/// Spaces.
#[derive(Default)]
pub struct Owned {
    pub by_owner: HashMap<i32, Vec<u32>>,
    pub surfaces: HashMap<u32, Surface>,
}

pub fn windows_by_owner(spaces: &Spaces) -> Owned {
    use core_graphics::window::{copy_window_info, kCGNullWindowID, kCGWindowListOptionAll};
    let mut owned = Owned {
        by_owner: HashMap::new(),
        surfaces: HashMap::new(),
    };
    let Some(list) = copy_window_info(kCGWindowListOptionAll, kCGNullWindowID) else {
        return owned;
    };
    for dict in list.iter() {
        // SAFETY: Items of the window list are CFDictionaries owned by `list`.
        let dict = unsafe {
            CFDictionary::<*const c_void, *const c_void>::wrap_under_get_rule(*dict as _)
        };
        let field = |key: &str| dictionary_get(&dict, key).and_then(|v| number(&v));
        let (Some(pid), Some(wid), Some(level)) = (
            field("kCGWindowOwnerPID"),
            field("kCGWindowNumber"),
            field("kCGWindowLayer"),
        ) else {
            continue;
        };
        let wid = wid as u32;
        let side = |bounds: &CFDictionary<*const c_void, *const c_void>, key: &str| {
            dictionary_get(bounds, key)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0)
        };
        let (width, height) = dictionary_get(&dict, "kCGWindowBounds")
            .and_then(|v| v.downcast::<CFDictionary>())
            .map(|b| (side(&b, "Width"), side(&b, "Height")))
            .unwrap_or((0.0, 0.0));
        owned.surfaces.insert(
            wid,
            Surface {
                level,
                width,
                height,
                attached: false,
            },
        );
        if level != 0 || spaces.of_window(wid).is_empty() {
            continue;
        }
        if width >= MIN_WINDOW_SIDE && height >= MIN_WINDOW_SIDE {
            owned.by_owner.entry(pid as i32).or_default().push(wid);
        }
    }
    let wids: Vec<u32> = owned.surfaces.keys().copied().collect();
    for wid in attached(&wids).unwrap_or_default() {
        if let Some(surface) = owned.surfaces.get_mut(&wid) {
            surface.attached = true;
        }
    }
    owned
}

/// Those of `wids` that WindowServer attaches to a parent window, in one query for all of them
/// (Switchy's `WindowServerQuery`). None if a private call is gone.
fn attached(wids: &[u32]) -> Option<Vec<u32>> {
    let connection: MainConnection = symbol(c"CGSMainConnectionID")?;
    let query: QueryWindows = symbol(c"SLSWindowQueryWindows")?;
    let result: QueryResult = symbol(c"SLSWindowQueryResultCopyWindows")?;
    let advance: IteratorAdvance = symbol(c"SLSWindowIteratorAdvance")?;
    let window: IteratorWindow = symbol(c"SLSWindowIteratorGetWindowID")?;
    let parent: IteratorWindow = symbol(c"SLSWindowIteratorGetParentID")?;
    let list: Vec<CFNumber> = wids
        .iter()
        .map(|wid| CFNumber::from(i64::from(*wid)))
        .collect();
    let list = CFArray::from_CFTypes(&list);
    // SAFETY: Both calls return an owned CF object or null; the iterator getters only read the
    // snapshot, which outlives the loop.
    unsafe {
        let found = query(connection(), list.as_concrete_TypeRef(), wids.len() as i32);
        if found.is_null() {
            return None;
        }
        let found = CFType::wrap_under_create_rule(found);
        let iterator = result(found.as_CFTypeRef());
        if iterator.is_null() {
            return None;
        }
        let iterator = CFType::wrap_under_create_rule(iterator);
        let iterator = iterator.as_CFTypeRef();
        let mut attached = Vec::new();
        while advance(iterator) {
            if parent(iterator) != 0 {
                attached.push(window(iterator));
            }
        }
        Some(attached)
    }
}

/// Accessibility facts about a window element, Switchy's `SemanticSurface`.
pub struct Semantic<'a> {
    pub role: &'a str,
    pub subrole: &'a str,
    pub title: &'a str,
    pub main: bool,
    pub fullscreen: bool,
}

/// Whether a window element is somewhere to switch to: Switchy's `WindowAdmissionResolver` for
/// discovery. Rules are ordered by authority. A window attached to another one is reached through
/// that one. A floating panel or system dialog never is. Above the
/// normal level only a fullscreen or `AXMain` surface is (menu bar strips, HUDs and a fullscreen
/// Space's black backdrop are not). `AXMain` and `AXStandardWindow` are, a dialog only titled, and a
/// custom window root only titled and substantial.
pub fn admitted(surface: Option<Surface>, semantic: &Semantic) -> bool {
    const MIN_WIDTH: f64 = 100.0;
    const MIN_HEIGHT: f64 = 50.0;
    // Without WindowServer facts (no Spaces snapshot) the semantics decide alone.
    let surface = surface.unwrap_or(Surface {
        level: 0,
        width: MIN_WIDTH,
        height: MIN_HEIGHT,
        attached: false,
    });
    if surface.attached {
        return false;
    }
    if matches!(semantic.subrole, "AXFloatingWindow" | "AXSystemDialog") {
        return false;
    }
    if !(surface.level == 0 || semantic.fullscreen || semantic.main) {
        return false;
    }
    let window = semantic.role == "AXWindow";
    let titled = !semantic.title.is_empty();
    match semantic.subrole {
        _ if window && semantic.main => true,
        "AXStandardWindow" => true,
        "AXDialog" => titled,
        _ => window && titled && surface.width >= MIN_WIDTH && surface.height >= MIN_HEIGHT,
    }
}

type RemoteToken = unsafe extern "C" fn(core_foundation::data::CFDataRef) -> *const c_void;

/// Switchy's `windowsByBruteForce` time budget per app.
const BRUTE_FORCE_BUDGET: std::time::Duration = std::time::Duration::from_millis(250);

/// The Accessibility window elements for `wids` of `pid` that `AXWindows` hides (other Spaces).
/// There is no wid to element API, so this walks the app's element ids through
/// `_AXUIElementCreateWithRemoteToken`, as Switchy does, until every wid is found or the budget
/// runs out. A descendant reports its window's wid too, so only `AXWindow` roots count.
/// Starts at element id `from` and returns where it stopped, so a retry resumes instead of
/// walking the same dead prefix again (a long-lived app keeps its windows at high ids).
pub fn windows_by_brute_force(
    pid: i32,
    wids: &HashSet<u32>,
    from: u64,
) -> (HashMap<u32, CFType>, u64) {
    use core_foundation::data::CFData;
    let mut found = HashMap::new();
    let Some(create) = symbol::<RemoteToken>(c"_AXUIElementCreateWithRemoteToken") else {
        return (found, from);
    };
    if wids.is_empty() {
        return (found, from);
    }
    // 20 bytes: pid, 0, magic "coco", then the 64-bit element id.
    let mut token = [0u8; 20];
    token[0..4].copy_from_slice(&pid.to_ne_bytes());
    token[8..12].copy_from_slice(&0x636f636fi32.to_ne_bytes());
    let started = std::time::Instant::now();
    let mut id = from;
    while found.len() < wids.len() && started.elapsed() < BRUTE_FORCE_BUDGET {
        token[12..20].copy_from_slice(&id.to_ne_bytes());
        id += 1;
        let data = CFData::from_buffer(&token);
        // SAFETY: The token is a valid CFData; the result follows the Create rule.
        let raw = unsafe { create(data.as_concrete_TypeRef()) };
        if raw.is_null() {
            continue;
        }
        let element = unsafe { CFType::wrap_under_create_rule(raw) };
        let Some(wid) = window_id(element.as_CFTypeRef()) else {
            continue;
        };
        if !wids.contains(&wid) || found.contains_key(&wid) {
            continue;
        }
        let role = crate::macos::attribute(element.as_CFTypeRef(), "AXRole")
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string());
        if role.as_deref() == Some("AXWindow") {
            found.insert(wid, element);
        }
    }
    (found, id)
}
