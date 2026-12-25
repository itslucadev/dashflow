//! Reads and sets the levels Edge Slides move: the output volume (CoreAudio), the brightness of
//! Apple's displays (private DisplayServices) and of other monitors (`ddc`), and the keyboard light
//! (private CoreBrightness).
use super::{
    ddc,
    engine::{Level, Reading},
    system::{CORE_AUDIO, CORE_BRIGHTNESS, DISPLAY_SERVICES, function, load},
};
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{
    CGDisplayBounds, CGDisplayIsBuiltin, CGGetActiveDisplayList, CGRectContainsPoint,
};
use objc2_foundation::{NSArray, NSNumber};
use std::{
    ffi::c_void,
    sync::{Mutex, OnceLock},
};

/// What the brightness slide that is under way changes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Display {
    /// Apple's own way: built-in displays and Apple's monitors.
    System(u32),
    Ddc(u32),
}
static DISPLAY: Mutex<Option<Display>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The level now. For the brightness this also chooses the display that `set` will change.
/// With `external` that is the one at `pointer`, else the built-in one.
pub fn read(level: Level, external: bool, pointer: CGPoint) -> Reading {
    let at = |value: Option<f64>| value.map_or(Reading::Missing, Reading::At);
    match level {
        Level::Volume => at(output().and_then(volume)),
        Level::Keyboard => at(keyboard().and_then(Keyboard::read)),
        Level::Brightness => {
            let display = display(external.then_some(pointer));
            *lock(&DISPLAY) = display;
            match display {
                Some(Display::System(id)) => at(system_brightness(id)),
                Some(Display::Ddc(id)) => ddc::read(id),
                None => Reading::Missing,
            }
        }
    }
}

/// Whether the display of the brightness slide under way can still be changed.
pub fn answers(level: Level) -> bool {
    let display = *lock(&DISPLAY);
    match display {
        Some(Display::Ddc(id)) if level == Level::Brightness => ddc::answers(id),
        _ => true,
    }
}

/// What this macOS no longer offers, in words for Settings; empty when everything is there.
pub fn missing() -> String {
    [
        (displays().is_some(), "built-in brightness"),
        (ddc::available(), "external displays"),
        (keyboard_client().is_some(), "keyboard light"),
    ]
    .into_iter()
    .filter(|(there, _)| !there)
    .map(|(_, name)| name)
    .collect::<Vec<_>>()
    .join(", ")
}

/// Sets a level that `read` has answered for. Runs on the levels' own queue.
pub fn set(level: Level, value: f64) {
    match level {
        Level::Volume => {
            if let Some(device) = output() {
                if value > 0. && muted(device) == Some(true) {
                    set_muted(device, false);
                }
                set_volume(device, value);
            }
        }
        Level::Keyboard => {
            if let Some(keyboard) = keyboard() {
                keyboard.set(value);
            }
        }
        Level::Brightness => {
            // Not in the `match`, which would hold the lock during the call.
            let display = *lock(&DISPLAY);
            match display {
                Some(Display::System(id)) => set_system_brightness(id, value),
                Some(Display::Ddc(id)) => ddc::set(id, value),
                None => {}
            }
        }
    }
}

/// Mutes or unmutes; the volume and whether it is muted now, or nothing without a mute control.
pub fn toggle_mute() -> Option<(f64, bool)> {
    let device = output()?;
    let muted = !muted(device)?;
    set_muted(device, muted);
    Some((volume(device).unwrap_or(0.), muted))
}

// Volume
// ----------------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}
const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}
const SYSTEM: u32 = 1;
const OUTPUT: u32 = code(b"outp");

struct Audio {
    has: unsafe extern "C" fn(u32, *const Address) -> u8,
    settable: unsafe extern "C" fn(u32, *const Address, *mut u8) -> i32,
    get:
        unsafe extern "C" fn(u32, *const Address, u32, *const c_void, *mut u32, *mut c_void) -> i32,
    set: unsafe extern "C" fn(u32, *const Address, u32, *const c_void, u32, *const c_void) -> i32,
}
fn audio() -> Option<&'static Audio> {
    static AUDIO: OnceLock<Option<Audio>> = OnceLock::new();
    AUDIO
        .get_or_init(|| {
            // SAFETY: CoreAudio's documented signatures.
            unsafe {
                Some(Audio {
                    has: function(CORE_AUDIO, c"AudioObjectHasProperty")?,
                    settable: function(CORE_AUDIO, c"AudioObjectIsPropertySettable")?,
                    get: function(CORE_AUDIO, c"AudioObjectGetPropertyData")?,
                    set: function(CORE_AUDIO, c"AudioObjectSetPropertyData")?,
                })
            }
        })
        .as_ref()
}
impl Audio {
    /// A property of four bytes: every one used here is a `u32` or an `f32`.
    fn read(&self, object: u32, address: Address) -> Option<[u8; 4]> {
        let mut value = [0; 4];
        let mut size = 4;
        // SAFETY: The buffer has the size passed along.
        let status = unsafe {
            (self.get)(
                object,
                &raw const address,
                0,
                std::ptr::null(),
                &raw mut size,
                value.as_mut_ptr().cast(),
            )
        };
        (status == 0 && size == 4).then_some(value)
    }
    fn write(&self, object: u32, address: Address, value: [u8; 4]) {
        // SAFETY: As above.
        unsafe {
            (self.set)(
                object,
                &raw const address,
                0,
                std::ptr::null(),
                4,
                value.as_ptr().cast(),
            )
        };
    }
    fn can_set(&self, object: u32, address: Address) -> bool {
        let mut settable = 0;
        // SAFETY: Live address and flag for the duration of both calls.
        unsafe {
            (self.has)(object, &raw const address) != 0
                && (self.settable)(object, &raw const address, &raw mut settable) == 0
                && settable != 0
        }
    }
}

/// The default output device.
fn output() -> Option<u32> {
    let address = Address {
        selector: code(b"dOut"),
        scope: code(b"glob"),
        element: 0,
    };
    let device = u32::from_ne_bytes(audio()?.read(SYSTEM, address)?);
    (device != 0).then_some(device)
}

/// Where a device keeps a value: for the whole device, or else once per stereo channel.
fn addresses(device: u32, selectors: &[u32]) -> Vec<Address> {
    let Some(audio) = audio() else {
        return vec![];
    };
    let at = |selector, element| Address {
        selector,
        scope: OUTPUT,
        element,
    };
    if let Some(whole) = selectors
        .iter()
        .map(|selector| at(*selector, 0))
        .find(|address| audio.can_set(device, *address))
    {
        return vec![whole];
    }
    selectors
        .iter()
        .flat_map(|selector| [at(*selector, 1), at(*selector, 2)])
        .filter(|address| audio.can_set(device, *address))
        .collect()
}
/// The virtual main volume keeps the balance; the plain volume is for devices without one.
const VOLUME: [u32; 2] = [code(b"vmvc"), code(b"volm")];
const MUTE: [u32; 1] = [code(b"mute")];

fn volume(device: u32) -> Option<f64> {
    let address = *addresses(device, &VOLUME).first()?;
    Some(f64::from(f32::from_ne_bytes(audio()?.read(device, address)?)).clamp(0., 1.))
}
fn set_volume(device: u32, value: f64) {
    if let Some(audio) = audio() {
        for address in addresses(device, &VOLUME) {
            audio.write(device, address, (value as f32).to_ne_bytes());
        }
    }
}
fn muted(device: u32) -> Option<bool> {
    let address = *addresses(device, &MUTE).first()?;
    Some(u32::from_ne_bytes(audio()?.read(device, address)?) != 0)
}
fn set_muted(device: u32, muted: bool) {
    if let Some(audio) = audio() {
        for address in addresses(device, &MUTE) {
            audio.write(device, address, u32::from(muted).to_ne_bytes());
        }
    }
}

// Brightness
// ----------------------------------------------------------------------------------------------

struct Displays {
    can: unsafe extern "C" fn(u32) -> bool,
    get: unsafe extern "C" fn(u32, *mut f32) -> i32,
    set: unsafe extern "C" fn(u32, f32) -> i32,
}
fn displays() -> Option<&'static Displays> {
    static DISPLAYS: OnceLock<Option<Displays>> = OnceLock::new();
    DISPLAYS
        .get_or_init(|| {
            // SAFETY: The signatures SlideSense and MonitorControl use.
            unsafe {
                Some(Displays {
                    can: function(DISPLAY_SERVICES, c"DisplayServicesCanChangeBrightness")?,
                    get: function(DISPLAY_SERVICES, c"DisplayServicesGetBrightness")?,
                    set: function(DISPLAY_SERVICES, c"DisplayServicesSetBrightness")?,
                })
            }
        })
        .as_ref()
}

/// The display to change: the one at `pointer` and never another, or without it the built-in one.
fn display(pointer: Option<CGPoint>) -> Option<Display> {
    let mut ids = [0_u32; 16];
    let mut count = 0;
    // SAFETY: The array has the length passed along.
    unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &raw mut count) };
    let mut ids = ids.into_iter().take(count as usize);
    let Some(pointer) = pointer else {
        return ids.find(|id| CGDisplayIsBuiltin(*id)).map(Display::System);
    };
    let id = ids.find(|id| CGRectContainsPoint(CGDisplayBounds(*id), pointer))?;
    // SAFETY: Any display id may be asked.
    let system = CGDisplayIsBuiltin(id) || displays().is_some_and(|d| unsafe { (d.can)(id) });
    Some(if system {
        Display::System(id)
    } else {
        Display::Ddc(id)
    })
}

fn system_brightness(id: u32) -> Option<f64> {
    let mut value = 0_f32;
    // SAFETY: A live display id and a float to write to.
    let status = unsafe { (displays()?.get)(id, &raw mut value) };
    (status == 0).then(|| f64::from(value).clamp(0., 1.))
}
fn set_system_brightness(id: u32, value: f64) {
    if let Some(displays) = displays() {
        // SAFETY: As above.
        unsafe { (displays.set)(id, value as f32) };
    }
}

// Keyboard light
// ----------------------------------------------------------------------------------------------

struct Keyboard {
    client: Mutex<Client>,
    id: u64,
}
struct Client(Retained<AnyObject>);
// SAFETY: The client is only messaged under the mutex.
unsafe impl Send for Client {}

/// CoreBrightness's class for keyboard lights, if it still has every method used here.
fn keyboard_client() -> Option<&'static AnyClass> {
    if !load(CORE_BRIGHTNESS) {
        return None;
    }
    let class = AnyClass::get(c"KeyboardBrightnessClient")?;
    [
        objc2::sel!(copyKeyboardBacklightIDs),
        objc2::sel!(isKeyboardBuiltIn:),
        objc2::sel!(brightnessForKeyboard:),
        objc2::sel!(setBrightness:forKeyboard:),
    ]
    .into_iter()
    .all(|method| class.instance_method(method).is_some())
    .then_some(class)
}

/// The built-in keyboard's light, or nothing on a Mac without one.
fn keyboard() -> Option<&'static Keyboard> {
    static KEYBOARD: OnceLock<Option<Keyboard>> = OnceLock::new();
    KEYBOARD
        .get_or_init(|| {
            let class = keyboard_client()?;
            // SAFETY: The methods exist, with the types their encodings give.
            unsafe {
                let client: Option<Retained<AnyObject>> = msg_send![class, new];
                let client = client?;
                let ids: Option<Retained<NSArray<NSNumber>>> =
                    msg_send![&*client, copyKeyboardBacklightIDs];
                let id = ids?.iter().map(|id| id.as_u64()).find(|id| {
                    let built_in: Bool = msg_send![&*client, isKeyboardBuiltIn: *id];
                    built_in.as_bool()
                })?;
                Some(Keyboard {
                    client: Mutex::new(Client(client)),
                    id,
                })
            }
        })
        .as_ref()
}
pub fn has_keyboard_light() -> bool {
    keyboard().is_some()
}
impl Keyboard {
    fn read(&self) -> Option<f64> {
        let client = lock(&self.client);
        // SAFETY: Checked in `keyboard`.
        let value: f32 = unsafe { msg_send![&*client.0, brightnessForKeyboard: self.id] };
        value.is_finite().then(|| f64::from(value).clamp(0., 1.))
    }
    fn set(&self, value: f64) {
        let client = lock(&self.client);
        // SAFETY: As above.
        let _: Bool =
            unsafe { msg_send![&*client.0, setBrightness: value as f32, forKeyboard: self.id] };
    }
}
