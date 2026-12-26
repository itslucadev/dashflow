//! Looks up framework functions at runtime (ADR 0005): a private one that a macOS update removed
//! turns off its controls instead of keeping Dashflow from starting. Public ones of frameworks the
//! host does not link come the same way.
use objc2_core_foundation::CFString;
use std::ffi::{CStr, c_char, c_void};

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
const RTLD_LAZY: i32 = 1;

pub const MULTITOUCH: &CStr =
    c"/System/Library/PrivateFrameworks/MultitouchSupport.framework/MultitouchSupport";
pub const DISPLAY_SERVICES: &CStr =
    c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
pub const CORE_DISPLAY: &CStr = c"/System/Library/Frameworks/CoreDisplay.framework/CoreDisplay";
pub const CORE_AUDIO: &CStr = c"/System/Library/Frameworks/CoreAudio.framework/CoreAudio";
pub const APPLICATION_SERVICES: &CStr =
    c"/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices";
pub const CARBON: &CStr = c"/System/Library/Frameworks/Carbon.framework/Carbon";
pub const IO_KIT: &CStr = c"/System/Library/Frameworks/IOKit.framework/IOKit";

/// A function of a framework, or `None` when this macOS does not have it.
///
/// # Safety
/// `F` must be the `extern "C"` function pointer type of the symbol.
pub unsafe fn function<F: Copy>(framework: &CStr, name: &CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    // SAFETY: Both strings are NUL terminated; a null handle or symbol is checked before the cast.
    unsafe {
        let handle = dlopen(framework.as_ptr(), RTLD_LAZY);
        if handle.is_null() {
            return None;
        }
        let symbol = dlsym(handle, name.as_ptr());
        (!symbol.is_null()).then(|| std::mem::transmute_copy(&symbol))
    }
}

/// Asks the Dock for one of its views; asking again leaves it. Its private function is the only way
/// to show the desktop without the person's shortcut for it.
pub fn dock(name: &'static str) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        // SAFETY: The signature the open-source users of the function agree on.
        let send: Option<unsafe extern "C" fn(*const CFString, i32) -> i32> =
            unsafe { function(APPLICATION_SERVICES, c"CoreDockSendNotification") };
        if let Some(send) = send {
            // SAFETY: A live string.
            unsafe { send(&raw const *CFString::from_static_str(name), 0) };
        }
    });
}
