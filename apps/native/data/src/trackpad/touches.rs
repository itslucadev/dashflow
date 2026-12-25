//! Finger positions from every trackpad through Apple's private MultitouchSupport. The memory layout
//! and the call order follow SlideSense's `TrackpadMonitor` (MIT).
//!
//! Nothing polls: frames arrive while a finger touches a trackpad, IOKit reports trackpads that come
//! and go, and NSWorkspace reports the end of sleep.
use super::{
    engine::Contact,
    system::{IO_KIT, MULTITOUCH, function},
};
use objc2::rc::Retained;
use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification};
use objc2_core_foundation::{CFArray, CFRetained};
use objc2_foundation::NSNotification;
use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    ptr::NonNull,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// One finger as the driver reports it, 96 bytes.
#[repr(C)]
struct Record {
    frame: i32,
    timestamp: f64,
    identifier: i32,
    state: i32,
    finger: i32,
    hand: i32,
    x: f32,
    y: f32,
    velocity: [f32; 2],
    size: f32,
    unknown: i32,
    angle: f32,
    major_axis: f32,
    minor_axis: f32,
    absolute: [f32; 4],
    unknown2: [i32; 2],
    density: f32,
}
const _: () = assert!(size_of::<Record>() == 96);
/// The two states in which a finger is on the glass: it just landed, or it stays.
const TOUCHING: [i32; 2] = [3, 4];

type Device = *mut c_void;
type Callback = extern "C" fn(Device, *const Record, i32, f64, i32) -> i32;

#[derive(Clone, Copy)]
struct Library {
    list: unsafe extern "C" fn() -> *mut CFArray,
    register: unsafe extern "C" fn(Device, Callback),
    unregister: unsafe extern "C" fn(Device, Callback),
    start: unsafe extern "C" fn(Device, i32),
    stop: unsafe extern "C" fn(Device),
    surface: unsafe extern "C" fn(Device, *mut i32, *mut i32) -> i32,
}

fn library() -> Option<Library> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    // SAFETY: The signatures are the ones the open-source users of the framework agree on.
    *LIBRARY.get_or_init(|| unsafe {
        Some(Library {
            list: function(MULTITOUCH, c"MTDeviceCreateList")?,
            register: function(MULTITOUCH, c"MTRegisterContactFrameCallback")?,
            unregister: function(MULTITOUCH, c"MTUnregisterContactFrameCallback")?,
            start: function(MULTITOUCH, c"MTDeviceStart")?,
            stop: function(MULTITOUCH, c"MTDeviceStop")?,
            surface: function(MULTITOUCH, c"MTDeviceGetSensorSurfaceDimensions")?,
        })
    })
}

/// Whether this macOS can report finger positions at all.
pub fn available() -> bool {
    library().is_some()
}

struct Running {
    /// Keeps the devices alive.
    _list: CFRetained<CFArray>,
    devices: Vec<Device>,
}
thread_local! { static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) }; }

extern "C" fn frame(device: Device, records: *const Record, count: i32, at: f64, _: i32) -> i32 {
    let records = match usize::try_from(count) {
        Ok(count) if count > 0 && !records.is_null() => {
            // SAFETY: The driver passes `count` records that live for this call.
            unsafe { std::slice::from_raw_parts(records, count) }
        }
        _ => &[],
    };
    let contacts: Vec<Contact> = records
        .iter()
        .filter(|r| TOUCHING.contains(&r.state))
        .map(|r| Contact {
            id: r.identifier,
            x: f64::from(r.x),
            y: f64::from(r.y),
            size: f64::from(r.major_axis),
        })
        .collect();
    // The driver's thread has no pool of its own.
    objc2::rc::autoreleasepool(|_| super::touched(device as usize, at, &contacts));
    0
}

/// Listens to every trackpad now connected and returns how many there are. On the main thread.
pub fn start() -> usize {
    stop();
    let Some(library) = library() else {
        return 0;
    };
    // SAFETY: The list is created for us, and its devices live as long as it does.
    unsafe {
        let Some(list) = NonNull::new((library.list)()) else {
            return 0;
        };
        let list = CFRetained::from_raw(list);
        let devices: Vec<Device> = (0..list.count())
            .map(|i| list.value_at_index(i).cast_mut())
            .filter(|device| !device.is_null() && is_trackpad(&library, *device))
            .collect();
        for device in &devices {
            (library.register)(*device, frame);
            (library.start)(*device, 0);
        }
        let count = devices.len();
        RUNNING.set(Some(Running {
            _list: list,
            devices,
        }));
        count
    }
}

/// A Magic Mouse is higher than wide and a Touch Bar is a strip. On the main thread.
unsafe fn is_trackpad(library: &Library, device: Device) -> bool {
    let (mut width, mut height) = (0, 0);
    // SAFETY: A live device and two integers to write to.
    unsafe { (library.surface)(device, &raw mut width, &raw mut height) };
    height > 0 && width > height && width < height * 3
}

/// Stops listening. On the main thread, and without the lock `touched` takes: stopping waits for a
/// frame that is being delivered.
pub fn stop() {
    let Some(running) = RUNNING.take() else {
        return;
    };
    if let Some(library) = library() {
        for device in &running.devices {
            // SAFETY: The devices were started above and their list is still held.
            unsafe {
                (library.unregister)(*device, frame);
                (library.stop)(*device);
            }
        }
    }
}

/// The last request to look for trackpads again; earlier ones that are still waiting give way.
static REQUEST: AtomicU64 = AtomicU64::new(0);
/// The driver needs a moment after a trackpad connects or the Mac wakes.
const SETTLE: Duration = Duration::from_millis(1500);

fn changed() {
    let request = REQUEST.fetch_add(1, Ordering::Relaxed) + 1;
    if let Ok(when) = dispatch2::DispatchTime::try_from(SETTLE) {
        let _ = dispatch2::DispatchQueue::main().after(when, move || {
            if REQUEST.load(Ordering::Relaxed) == request {
                super::reconnect();
            }
        });
    }
}

/// Asks for `reconnect` whenever a trackpad comes or goes and after sleep. On the main thread.
pub fn watch() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let woke = block2::RcBlock::new(|_: NonNull<NSNotification>| changed());
        // SAFETY: The notification name is AppKit's constant and the block is `'static`.
        let token: Retained<_> = unsafe {
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(NSWorkspaceDidWakeNotification),
                    None,
                    None,
                    &woke,
                )
        };
        // The observation lasts for the whole run.
        std::mem::forget(token);
        let _ = watch_devices();
    });
}

type Port = *mut c_void;
type Matched = extern "C" fn(*mut c_void, u32);

fn watch_devices() -> Option<()> {
    // SAFETY: Public IOKit functions with their documented signatures. The port and its iterators
    // are kept for the whole run; `add` consumes the matching dictionary.
    unsafe {
        let create: unsafe extern "C" fn(u32) -> Port =
            function(IO_KIT, c"IONotificationPortCreate")?;
        let queue: unsafe extern "C" fn(Port, *const c_void) =
            function(IO_KIT, c"IONotificationPortSetDispatchQueue")?;
        let matching: unsafe extern "C" fn(*const c_char) -> *mut c_void =
            function(IO_KIT, c"IOServiceMatching")?;
        let add: unsafe extern "C" fn(
            Port,
            *const c_char,
            *mut c_void,
            Matched,
            *mut c_void,
            *mut u32,
        ) -> i32 = function(IO_KIT, c"IOServiceAddMatchingNotification")?;
        let port = create(0);
        if port.is_null() {
            return None;
        }
        queue(
            port,
            std::ptr::from_ref(dispatch2::DispatchQueue::main()).cast(),
        );
        let kinds: [&CStr; 2] = [c"IOServiceFirstMatch", c"IOServiceTerminate"];
        for kind in kinds {
            let mut iterator = 0;
            let service = matching(c"AppleMultitouchDevice".as_ptr());
            if add(
                port,
                kind.as_ptr(),
                service,
                matched,
                std::ptr::null_mut(),
                &raw mut iterator,
            ) == 0
            {
                // A notification is armed once its iterator has been emptied.
                drain(iterator);
            }
        }
    }
    Some(())
}

/// Empties an iterator and returns whether it held anything.
fn drain(iterator: u32) -> bool {
    // SAFETY: Public IOKit functions with their documented signatures.
    let functions = unsafe {
        let next: Option<unsafe extern "C" fn(u32) -> u32> = function(IO_KIT, c"IOIteratorNext");
        let release: Option<unsafe extern "C" fn(u32) -> i32> =
            function(IO_KIT, c"IOObjectRelease");
        next.zip(release)
    };
    let Some((next, release)) = functions else {
        return false;
    };
    let mut any = false;
    loop {
        // SAFETY: `iterator` is live, and each object it yields is released once.
        let object = unsafe { next(iterator) };
        if object == 0 {
            return any;
        }
        any = true;
        // SAFETY: As above.
        unsafe { release(object) };
    }
}

extern "C" fn matched(_: *mut c_void, iterator: u32) {
    if drain(iterator) {
        changed();
    }
}
