//! The native Command-Tab collision, handled like Switchy's `NativeHotkeyResolver`.
//!
//! macOS consumes its own symbolic hotkeys (Command-Tab, Command-Shift-Tab, Command-`) in the
//! Dock before any app-level Carbon hotkey, so binding one of them to the switcher needs the
//! system's own to be switched off. There is no public API for that: this calls the private
//! `CGSSetSymbolicHotKeyEnabled`, as Switchy does, which is one of two deliberate exceptions to
//! `macos.rs`'s public-API-only rule (the other is `spaces.rs`). The system keeps the setting after the app quits, so every
//! disabled hotkey is restored when the chord changes and when the app terminates.
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{Mutex, Once},
};

const COMMAND_TAB: i32 = 1;
const COMMAND_SHIFT_TAB: i32 = 2;
const COMMAND_KEY_ABOVE_TAB: i32 = 6;
const ALL: [i32; 3] = [COMMAND_TAB, COMMAND_SHIFT_TAB, COMMAND_KEY_ABOVE_TAB];

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const std::ffi::c_char) -> *mut c_void;
}

type SetEnabled = unsafe extern "C" fn(i32, bool) -> i32;

fn set_enabled() -> Option<SetEnabled> {
    const DEFAULT: *mut c_void = -2isize as *mut c_void; // RTLD_DEFAULT
    let symbol = c"CGSSetSymbolicHotKeyEnabled";
    // SAFETY: The symbol, when present, has this C signature (see Switchy's SkyLight wrapper).
    let found = unsafe { dlsym(DEFAULT, symbol.as_ptr()) };
    (!found.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, SetEnabled>(found) })
}

/// Which native hotkeys a chord such as `Meta+Tab` shadows.
fn shadowed(keys: &str) -> Vec<i32> {
    let parts: Vec<&str> = keys.split('+').collect();
    let Some((key, mods)) = parts.split_last() else {
        return vec![];
    };
    let has = |m: &str| mods.contains(&m);
    let others = mods.iter().any(|m| matches!(*m, "Alt" | "Control"));
    if !has("Meta") || others {
        return vec![];
    }
    match (*key, has("Shift")) {
        // Disabling Command-Tab also silences its reverse, so Dashflow owns both.
        ("Tab", false) => vec![COMMAND_TAB, COMMAND_SHIFT_TAB],
        ("Tab", true) => vec![COMMAND_SHIFT_TAB],
        ("`", false) => vec![COMMAND_KEY_ABOVE_TAB],
        _ => vec![],
    }
}

static DISABLED: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// Disables the native hotkeys `keys` shadows and enables every other one. An empty `keys`
/// (switcher off) restores all of them.
pub fn apply(keys: &str) {
    install_restore_at_quit();
    let Some(set) = set_enabled() else {
        return;
    };
    // One chord per shortcut slot, joined with a comma.
    let mut disable: Vec<i32> = keys.split(',').flat_map(shadowed).collect();
    disable.sort_unstable();
    disable.dedup();
    for id in ALL {
        // SAFETY: See `set_enabled`.
        unsafe { set(id, !disable.contains(&id)) };
    }
    *DISABLED.lock().unwrap_or_else(|e| e.into_inner()) = disable;
}

fn restore() {
    if let Some(set) = set_enabled() {
        for id in ALL {
            // SAFETY: See `set_enabled`.
            unsafe { set(id, true) };
        }
    }
}

fn install_restore_at_quit() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        dispatch2::DispatchQueue::main().exec_async(|| {
            use objc2_app_kit::NSApplicationWillTerminateNotification;
            use objc2_foundation::{NSNotification, NSNotificationCenter};
            let block = block2::RcBlock::new(|_: NonNull<NSNotification>| {
                if !DISABLED
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_empty()
                {
                    restore();
                }
            });
            let center = NSNotificationCenter::defaultCenter();
            let token = unsafe {
                center.addObserverForName_object_queue_usingBlock(
                    Some(NSApplicationWillTerminateNotification),
                    None,
                    None,
                    &block,
                )
            };
            std::mem::forget(token);
        });
    });
}
