//! What Trackpad Controls press for the person: media keys, arrow keys and the middle mouse button.
//! macOS drops all of them without Accessibility permission.
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton};
use objc2_foundation::NSPoint;

#[derive(Clone, Copy, PartialEq)]
pub enum Media {
    PlayPause = 16,
    Next = 17,
    Previous = 18,
}

/// `NX_KEYDOWN` and `NX_KEYUP`: media keys carry them in place of a key event's type.
const KEY_STATES: [usize; 2] = [0xa, 0xb];
/// `NX_SUBTYPE_AUX_CONTROL_BUTTONS`.
const AUX_CONTROL: i16 = 8;
/// `kVK_RightArrow` and `kVK_LeftArrow`.
const RIGHT_ARROW: u16 = 124;
const LEFT_ARROW: u16 = 123;

/// Presses a media key. On the main thread.
pub fn media(key: Media) {
    for state in KEY_STATES {
        // `data1` holds the key and its state.
        let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::SystemDefined,
            NSPoint::ZERO,
            NSEventModifierFlags(state << 8),
            0.,
            0,
            None,
            AUX_CONTROL,
            ((key as isize) << 16) | ((state as isize) << 8),
            -1,
        );
        if let Some(event) = event.and_then(|event| event.CGEvent()) {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
    }
}

/// Presses the right or left arrow key in the active app, without the hold key that may be down.
/// It enters after the hardware, so it does not count as typing.
pub fn arrow(forward: bool) {
    for down in [true, false] {
        if let Some(event) =
            CGEvent::new_keyboard_event(None, if forward { RIGHT_ARROW } else { LEFT_ARROW }, down)
        {
            CGEvent::set_flags(
                Some(&event),
                CGEventFlags::MaskSecondaryFn | CGEventFlags::MaskNumericPad,
            );
            CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
        }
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
