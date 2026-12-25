//! The brightness of external monitors through DDC/CI on Apple Silicon: finding a display's service
//! and the I2C packets follow m1ddc (MIT, see THIRD_PARTY_NOTICES.md).
//!
//! A monitor answers slowly and some never do, so everything here runs on its own queue. `read` never
//! waits: it says `Pending` until the answer is there.
use super::{
    engine::{Level, Reading},
    overlay::{self, Scene},
    system::{CORE_DISPLAY, IO_KIT, function},
};
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};
use dispatch2::{DispatchQueue, DispatchRetained};
use std::{
    collections::HashMap,
    ffi::{CStr, c_char, c_void},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

/// The VCP code of the brightness.
const LUMINANCE: u8 = 0x10;
const HOST: u8 = 0x51;
const MONITOR: u8 = 0x6e;
const CHIP: u32 = 0x37;
/// Behind an MCDP29xx bridge, as in some HDMI adapters.
const CHIP_MCDP29XX: u32 = 0xb7;
/// DDC/CI asks for 40 ms before a reply is read and some monitors need more.
const ANSWER: Duration = Duration::from_millis(50);
const WRITE: Duration = Duration::from_millis(10);
const ATTEMPTS: usize = 4;
/// The person may have used the monitor's own buttons, or plugged it in differently.
const FRESH: Duration = Duration::from_secs(30);

enum Monitor {
    Asked,
    Answers {
        service: Service,
        now: u16,
        max: u16,
        at: Instant,
    },
    Silent(Instant),
}
static MONITORS: Mutex<Option<HashMap<u32, Monitor>>> = Mutex::new(None);
/// The value each monitor should have next; a newer one replaces one that still waits.
static WANTED: Mutex<Option<HashMap<u32, f64>>> = Mutex::new(None);

fn with<T, R>(map: &Mutex<Option<T>>, body: impl FnOnce(&mut T) -> R) -> R
where
    T: Default,
{
    body(
        map.lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_default(),
    )
}

fn queue() -> &'static DispatchQueue {
    static QUEUE: OnceLock<DispatchRetained<DispatchQueue>> = OnceLock::new();
    QUEUE.get_or_init(|| DispatchQueue::new("app.lucabecker.dashflow.ddc", None))
}

pub fn read(id: u32) -> Reading {
    with(&MONITORS, |monitors| match monitors.get(&id) {
        Some(Monitor::Asked) => Reading::Pending,
        Some(Monitor::Answers { now, max, at, .. }) if at.elapsed() < FRESH => {
            Reading::At(f64::from(*now) / f64::from(*max))
        }
        Some(Monitor::Silent(at)) if at.elapsed() < FRESH => Reading::Missing,
        _ => {
            monitors.insert(id, Monitor::Asked);
            queue().exec_async(move || {
                let monitor = ask(id).unwrap_or_else(|| {
                    // The finger that asked may be gone by now, and no frame would tell.
                    overlay::show(Scene::Unavailable(Level::Brightness));
                    Monitor::Silent(Instant::now())
                });
                with(&MONITORS, |monitors| monitors.insert(id, monitor));
            });
            Reading::Pending
        }
    })
}

/// Whether the monitor still answers, once `read` had a level from it.
pub fn answers(id: u32) -> bool {
    with(&MONITORS, |monitors| {
        matches!(monitors.get(&id), Some(Monitor::Answers { .. }))
    })
}
/// Whether this macOS has what DDC needs.
pub fn available() -> bool {
    registry().is_some()
}

pub fn set(id: u32, value: f64) {
    let waiting = with(&WANTED, |wanted| wanted.insert(id, value).is_some());
    if waiting {
        return;
    }
    queue().exec_async(move || {
        let Some(value) = with(&WANTED, |wanted| wanted.remove(&id)) else {
            return;
        };
        let target = with(&MONITORS, |monitors| match monitors.get_mut(&id) {
            Some(Monitor::Answers {
                service,
                now,
                max,
                at,
            }) => {
                *now = (value * f64::from(*max)).round() as u16;
                *at = Instant::now();
                Some((service.clone(), *now))
            }
            _ => None,
        });
        if let Some((service, value)) = target
            && !service.write(&write_packet(LUMINANCE, value))
        {
            // Its connection is gone; the next slide looks for it again.
            with(&MONITORS, |monitors| monitors.remove(&id));
        }
    });
}

fn ask(id: u32) -> Option<Monitor> {
    let service = Service::find(id)?;
    let (now, max) = service.read(LUMINANCE)?;
    Some(Monitor::Answers {
        service,
        now: now.min(max),
        max,
        at: Instant::now(),
    })
}

// Packets
// ----------------------------------------------------------------------------------------------

fn checksum(start: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(start, |sum, byte| sum ^ byte)
}
fn read_packet(code: u8) -> [u8; 4] {
    let mut packet = [0x82, 0x01, code, 0];
    packet[3] = checksum(MONITOR ^ HOST, &packet[..3]);
    packet
}
fn write_packet(code: u8, value: u16) -> [u8; 6] {
    let [high, low] = value.to_be_bytes();
    let mut packet = [0x84, 0x03, code, high, low, 0];
    packet[5] = checksum(MONITOR ^ HOST, &packet[..5]);
    packet
}
/// The value now and the highest one in a monitor's reply, if it is a valid one for `code`. Some
/// monitors put the sub-address where the length belongs, with the checksum over the real length.
fn parse(reply: &[u8; 12], code: u8) -> Option<(u16, u16)> {
    let valid = reply[0] == MONITOR
        && (reply[1] == 0x88 || reply[1] == HOST)
        && reply[2] == 0x02
        && reply[3] == 0
        && reply[4] == code
        && checksum(0x50 ^ MONITOR ^ 0x88, &reply[2..10]) == reply[10];
    let max = u16::from_be_bytes([reply[6], reply[7]]);
    (valid && max > 0).then(|| (u16::from_be_bytes([reply[8], reply[9]]), max))
}

// The service of a display
// ----------------------------------------------------------------------------------------------

/// An `IOAVService`, the I2C line to one monitor.
#[derive(Clone)]
struct Service {
    service: CFType,
    chip: u32,
}
// SAFETY: A CFType may be retained and released on any thread; the I2C line behind it is only used on
// the DDC queue.
unsafe impl Send for Service {}

type Transfer = unsafe extern "C" fn(CFTypeRef, u32, u32, *mut c_void, u32) -> i32;

struct Registry {
    root: unsafe extern "C" fn(u32) -> u32,
    iterate: unsafe extern "C" fn(u32, *const c_char, u32, *mut u32) -> i32,
    next: unsafe extern "C" fn(u32) -> u32,
    release: unsafe extern "C" fn(u32) -> i32,
    conforms: unsafe extern "C" fn(u32, *const c_char) -> u32,
    id: unsafe extern "C" fn(u32, *mut u64) -> i32,
    name: unsafe extern "C" fn(u32, *mut c_char) -> i32,
    parent: unsafe extern "C" fn(u32, *const c_char, *mut u32) -> i32,
    property: unsafe extern "C" fn(u32, CFStringRef, *const c_void, u32) -> CFTypeRef,
    from_path: unsafe extern "C" fn(u32, CFStringRef) -> u32,
    service: unsafe extern "C" fn(*const c_void, u32) -> CFTypeRef,
    info: unsafe extern "C" fn(u32) -> CFDictionaryRef,
    read: Transfer,
    write: Transfer,
}
fn registry() -> Option<&'static Registry> {
    static REGISTRY: OnceLock<Option<Registry>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            // SAFETY: IOKit's documented signatures; the IOAVService and CoreDisplay ones are m1ddc's.
            unsafe {
                Some(Registry {
                    root: function(IO_KIT, c"IORegistryGetRootEntry")?,
                    iterate: function(IO_KIT, c"IORegistryEntryCreateIterator")?,
                    next: function(IO_KIT, c"IOIteratorNext")?,
                    release: function(IO_KIT, c"IOObjectRelease")?,
                    conforms: function(IO_KIT, c"IOObjectConformsTo")?,
                    id: function(IO_KIT, c"IORegistryEntryGetRegistryEntryID")?,
                    name: function(IO_KIT, c"IORegistryEntryGetName")?,
                    parent: function(IO_KIT, c"IORegistryEntryGetParentEntry")?,
                    property: function(IO_KIT, c"IORegistryEntryCreateCFProperty")?,
                    from_path: function(IO_KIT, c"IORegistryEntryCopyFromPath")?,
                    service: function(IO_KIT, c"IOAVServiceCreateWithService")?,
                    info: function(CORE_DISPLAY, c"CoreDisplay_DisplayCreateInfoDictionary")?,
                    read: function(IO_KIT, c"IOAVServiceReadI2C")?,
                    write: function(IO_KIT, c"IOAVServiceWriteI2C")?,
                })
            }
        })
        .as_ref()
}

/// A registry entry that is released when it goes.
struct Entry(u32, &'static Registry);
impl Drop for Entry {
    fn drop(&mut self) {
        // SAFETY: Owned by this value and released once.
        unsafe { (self.1.release)(self.0) };
    }
}
const PLANE: &CStr = c"IOService";
impl Entry {
    fn new(entry: u32, registry: &'static Registry) -> Option<Self> {
        (entry != 0).then_some(Self(entry, registry))
    }
    fn id(&self) -> Option<u64> {
        let mut id = 0;
        // SAFETY: A live entry and an integer to write to; the same for the calls below.
        (unsafe { (self.1.id)(self.0, &raw mut id) } == 0).then_some(id)
    }
    fn is_framebuffer(&self) -> bool {
        unsafe { (self.1.conforms)(self.0, c"IOMobileFramebuffer".as_ptr()) != 0 }
    }
    fn is_named(&self, wanted: &CStr) -> bool {
        // `io_name_t` has 128 bytes.
        let mut name = [0 as c_char; 128];
        unsafe {
            (self.1.name)(self.0, name.as_mut_ptr()) == 0 && CStr::from_ptr(name.as_ptr()) == wanted
        }
    }
    fn text(&self, key: &'static str) -> Option<String> {
        let key = CFString::from_static_string(key);
        let value =
            unsafe { (self.1.property)(self.0, key.as_concrete_TypeRef(), std::ptr::null(), 0) };
        if value.is_null() {
            return None;
        }
        // SAFETY: "Create" hands over one reference.
        let value = unsafe { CFType::wrap_under_create_rule(value) };
        value.downcast::<CFString>().map(|text| text.to_string())
    }
    fn parent(&self) -> Option<Entry> {
        let mut parent = 0;
        unsafe { (self.1.parent)(self.0, PLANE.as_ptr(), &raw mut parent) };
        Entry::new(parent, self.1)
    }
}

impl Service {
    /// The line to a display: the external service that follows the display's framebuffer in the
    /// registry.
    fn find(display: u32) -> Option<Self> {
        let registry = registry()?;
        let framebuffer = framebuffer(display, registry)?;
        let mut iterator = 0;
        // SAFETY: Documented calls; 1 is `kIORegistryIterateRecursively`.
        unsafe {
            let root = Entry::new((registry.root)(0), registry)?;
            if (registry.iterate)(root.0, PLANE.as_ptr(), 1, &raw mut iterator) != 0 {
                return None;
            }
        }
        let iterator = Entry::new(iterator, registry)?;
        let mut ours = false;
        // SAFETY: The iterator is live; `Entry` releases what it yields.
        while let Some(entry) = Entry::new(unsafe { (registry.next)(iterator.0) }, registry) {
            if entry.is_framebuffer() {
                ours = entry.id() == Some(framebuffer);
            } else if ours
                && entry.is_named(c"DCPAVServiceProxy")
                && entry.text("Location").as_deref() == Some("External")
            {
                // SAFETY: A live entry; "Create" hands over one reference.
                let service = unsafe { (registry.service)(std::ptr::null(), entry.0) };
                if service.is_null() {
                    continue;
                }
                let bridged = entry
                    .parent()
                    .and_then(|parent| parent.text("EPICProviderClass"))
                    .is_some_and(|class| class == "AppleDCPMCDP29XX");
                return Some(Self {
                    // SAFETY: As above.
                    service: unsafe { CFType::wrap_under_create_rule(service) },
                    chip: if bridged { CHIP_MCDP29XX } else { CHIP },
                });
            }
        }
        None
    }

    fn transfer(&self, with: Transfer, bytes: &mut [u8]) -> bool {
        // SAFETY: The buffer has the length passed along and lives for the call.
        unsafe {
            with(
                self.service.as_CFTypeRef(),
                self.chip,
                u32::from(HOST),
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
            ) == 0
        }
    }
    /// Sends a packet twice, as m1ddc does: some monitors miss the first one.
    fn write(&self, packet: &[u8]) -> bool {
        let Some(registry) = registry() else {
            return false;
        };
        let mut packet = packet.to_vec();
        (0..2).all(|_| {
            std::thread::sleep(WRITE);
            self.transfer(registry.write, &mut packet)
        })
    }
    fn read(&self, code: u8) -> Option<(u16, u16)> {
        let registry = registry()?;
        (0..ATTEMPTS).find_map(|_| {
            if !self.write(&read_packet(code)) {
                return None;
            }
            std::thread::sleep(ANSWER);
            let mut reply = [0; 12];
            self.transfer(registry.read, &mut reply)
                .then(|| parse(&reply, code))?
        })
    }
}

/// The registry id of a display's framebuffer; virtual displays have none.
fn framebuffer(display: u32, registry: &'static Registry) -> Option<u64> {
    // SAFETY: "Create" hands over one reference, or null for a display without information.
    let info = unsafe { (registry.info)(display) };
    if info.is_null() {
        return None;
    }
    // SAFETY: As above.
    let info: CFDictionary<CFString, CFType> =
        unsafe { CFDictionary::wrap_under_create_rule(info) };
    let path = info
        .find(CFString::from_static_string("IODisplayLocation"))?
        .downcast::<CFString>()?;
    // SAFETY: A live string.
    let entry = unsafe { (registry.from_path)(0, path.as_concrete_TypeRef()) };
    Entry::new(entry, registry)?.id()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The packets are the ones DDC/CI's own examples and ddcutil's documentation show.
    #[test]
    fn asks_and_sets_the_brightness_as_ddc_ci_writes_it() {
        assert_eq!(read_packet(0x10), [0x82, 0x01, 0x10, 0xac]);
        assert_eq!(write_packet(0x10, 50), [0x84, 0x03, 0x10, 0x00, 0x32, 0x9a]);
    }

    #[test]
    fn reads_a_reply_and_refuses_a_broken_or_foreign_one() {
        let reply = [
            0x6e, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x32, 0xf2, 0x00,
        ];
        assert_eq!(parse(&reply, 0x10), Some((50, 100)));
        assert_eq!(parse(&reply, 0x12), None);
        let mut broken = reply;
        broken[9] = 0x33;
        assert_eq!(parse(&broken, 0x10), None);
        assert_eq!(parse(&[0; 12], 0x10), None);
    }
}
