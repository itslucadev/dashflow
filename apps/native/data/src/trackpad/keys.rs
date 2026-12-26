//! What Trackpad Controls press for the person: shortcuts and the middle mouse button. macOS drops
//! all of them without Accessibility permission.
use super::system::{CARBON, function};
use objc2_core_foundation::{CFData, CFRetained, CFString};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton};
use std::{ffi::c_void, ptr::NonNull};

/// Presses Command and the key that types `letter`, in the active app. On the main thread.
/// It enters after the hardware, so it does not count as typing.
pub fn command(letter: char) {
    let Some(key) = key(letter) else { return };
    for down in [true, false] {
        if let Some(event) = CGEvent::new_keyboard_event(None, key, down) {
            CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
            CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
        }
    }
}

/// The key that types `letter` with Command down: Z is not in the same place on every keyboard.
fn key(letter: char) -> Option<u16> {
    type Source = *mut c_void;
    /// `kUCKeyActionDown`, Command in `modifierKeyState` and `kUCKeyTranslateNoDeadKeysMask`.
    const DOWN: u16 = 0;
    const COMMAND: u32 = 1;
    const NO_DEAD_KEYS: u32 = 1;
    /// The letters of every keyboard are below this.
    const LETTERS: u16 = 50;
    // SAFETY: Public Carbon functions with their documented signatures, on the main thread as Text
    // Input Sources asks. The layout is copied out of its source before the source is released.
    unsafe {
        let current: unsafe extern "C" fn() -> Source = function(
            CARBON,
            c"TISCopyCurrentASCIICapableKeyboardLayoutInputSource",
        )?;
        let property: unsafe extern "C" fn(Source, *const CFString) -> *const CFData =
            function(CARBON, c"TISGetInputSourceProperty")?;
        let keyboard: unsafe extern "C" fn() -> u8 = function(CARBON, c"LMGetKbdType")?;
        #[allow(clippy::type_complexity)]
        let translate: unsafe extern "C" fn(
            *const c_void,
            u16,
            u16,
            u32,
            u32,
            u32,
            *mut u32,
            usize,
            *mut usize,
            *mut u16,
        ) -> i32 = function(CARBON, c"UCKeyTranslate")?;
        let source: CFRetained<objc2_core_foundation::CFType> =
            CFRetained::from_raw(NonNull::new(current())?.cast());
        let name = CFString::from_static_str("TISPropertyUnicodeKeyLayoutData");
        let layout = property(
            CFRetained::as_ptr(&source).as_ptr().cast(),
            &raw const *name,
        )
        .as_ref()?
        .to_vec();
        (0..LETTERS).find(|key| {
            let (mut dead, mut length, mut text) = (0, 0, [0; 4]);
            translate(
                layout.as_ptr().cast(),
                *key,
                DOWN,
                COMMAND,
                u32::from(keyboard()),
                NO_DEAD_KEYS,
                &raw mut dead,
                text.len(),
                &raw mut length,
                text.as_mut_ptr(),
            ) == 0
                && String::from_utf16_lossy(&text[..length.min(text.len())]) == letter.to_string()
        })
    }
}

/// Clicks the middle mouse button where the pointer is.
pub fn middle_click() {
    let at = CGEvent::location(CGEvent::new(None).as_deref());
    for kind in [CGEventType::OtherMouseDown, CGEventType::OtherMouseUp] {
        if let Some(event) = CGEvent::new_mouse_event(None, kind, at, CGMouseButton::Center) {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
    }
}
