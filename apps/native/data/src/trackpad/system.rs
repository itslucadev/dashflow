//! Looks up framework functions at runtime (ADR 0005): a private one that a macOS update removed
//! turns off its controls instead of keeping Dashflow from starting. Public ones of frameworks the
//! host does not link come the same way.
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
pub const CORE_BRIGHTNESS: &CStr =
    c"/System/Library/PrivateFrameworks/CoreBrightness.framework/CoreBrightness";
pub const CORE_DISPLAY: &CStr = c"/System/Library/Frameworks/CoreDisplay.framework/CoreDisplay";
pub const CORE_AUDIO: &CStr = c"/System/Library/Frameworks/CoreAudio.framework/CoreAudio";
pub const IO_KIT: &CStr = c"/System/Library/Frameworks/IOKit.framework/IOKit";

/// Loads a framework for good; whether it is there.
pub fn load(framework: &CStr) -> bool {
    // SAFETY: A system framework path; the handle stays open for the life of the process.
    !unsafe { dlopen(framework.as_ptr(), RTLD_LAZY) }.is_null()
}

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
