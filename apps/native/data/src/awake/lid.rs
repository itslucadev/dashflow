//! Staying awake with the lid closed (ADR 0006). Power assertions do not cover it: macOS sleeps on a
//! closed lid whatever they say. The kernel's power management has a switch for it that needs no
//! administrator, but it stays on when the process that set it is gone. So a second process, the
//! guard, holds it: Dashflow's own program, started again with `GUARD` set. It lives on a pipe from
//! Dashflow and switches back when that closes, which it does however Dashflow ends.
use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use std::{
    ffi::{c_char, c_int, c_void},
    io::Read,
    process::{Child, Command, Stdio},
};

/// Below this charge, in percent, a Mac on battery sleeps when its lid is closed.
const LOW: i64 = 20;

const GUARD: &str = "DASHFLOW_LID_GUARD";
/// `kPMSetClamshellSleepState` of `IOPMrootDomain`, from the kernel's published source.
const SET_CLAMSHELL_SLEEP: u32 = 12;
/// How often the guard sets the switch again: macOS's own power daemon uses it too.
const AGAIN_MS: c_int = 5000;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, task: u32, kind: u32, connection: *mut u32) -> i32;
    fn IOConnectCallScalarMethod(
        connection: u32,
        selector: u32,
        input: *const u64,
        inputs: u32,
        output: *mut u64,
        outputs: *mut u32,
    ) -> i32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: CFStringRef,
        allocator: *const c_void,
        options: u32,
    ) -> CFTypeRef;
    fn IOObjectRelease(object: u32) -> i32;
    fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    fn IOPSCopyPowerSourcesList(info: CFTypeRef) -> CFArrayRef;
    fn IOPSGetPowerSourceDescription(info: CFTypeRef, source: CFTypeRef) -> CFDictionaryRef;
}
unsafe extern "C" {
    static mach_task_self_: u32;
    fn signal(signal: c_int, handler: usize) -> usize;
    fn poll(files: *mut Poll, count: u32, timeout: c_int) -> c_int;
    fn write(file: c_int, bytes: *const c_void, count: usize) -> isize;
    fn getppid() -> c_int;
    fn _exit(status: c_int) -> !;
}
#[repr(C)]
struct Poll {
    file: c_int,
    events: i16,
    happened: i16,
}

fn power_management() -> u32 {
    // SAFETY: The lookup consumes the matching dictionary; 0 is the default port and "not found".
    unsafe { IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr())) }
}

/// What decides whether this Mac may stay awake with its lid closed.
pub struct Mac {
    pub lid: bool,
    pub closed: bool,
    /// The charge in percent while the Mac runs on its battery.
    battery: Option<i64>,
    hot: bool,
}
impl Mac {
    pub fn now() -> Self {
        #[cfg(test_overrides)]
        if let Some(mac) = Self::pretended() {
            return mac;
        }
        let closed = lid_closed();
        Self {
            lid: closed.is_some(),
            closed: closed == Some(true),
            battery: battery(),
            // Serious: macOS already slows the Mac down.
            hot: objc2_foundation::NSProcessInfo::processInfo()
                .thermalState()
                .0
                >= 2,
        }
    }

    /// Why the Mac had better sleep behind a closed lid.
    pub fn danger(&self) -> Option<&'static str> {
        if self.hot {
            Some("Paused: this Mac is too warm")
        } else if self.battery.is_some_and(|charge| charge < LOW) {
            Some("Paused: battery below 20%")
        } else {
            None
        }
    }

    /// With test overrides, the JSON file `DASHFLOW_TEST_LID` names takes the place of the hardware
    /// while it exists: the Mac that runs the suite has no lid.
    #[cfg(test_overrides)]
    fn pretended() -> Option<Self> {
        let path = std::env::var_os("DASHFLOW_TEST_LID")?;
        let mac: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        Some(Self {
            lid: mac["lid"] != false,
            closed: mac["closed"] == true,
            battery: mac["battery"].as_i64(),
            hot: mac["hot"] == true,
        })
    }
}

/// Whether the lid is closed; `None` on a Mac without one.
fn lid_closed() -> Option<bool> {
    let service = power_management();
    let key = CFString::from_static_string("AppleClamshellState");
    // SAFETY: The key outlives the call, and the result, when there is one, is the caller's.
    let closed = unsafe {
        let value = IORegistryEntryCreateCFProperty(
            service,
            key.as_concrete_TypeRef(),
            std::ptr::null(),
            0,
        );
        IOObjectRelease(service);
        (!value.is_null()).then(|| CFType::wrap_under_create_rule(value))
    };
    closed?.downcast::<CFBoolean>().map(Into::into)
}

fn battery() -> Option<i64> {
    // SAFETY: Both copies are the caller's; a description belongs to the info, which outlives it here.
    unsafe {
        let info = IOPSCopyPowerSourcesInfo();
        if info.is_null() {
            return None;
        }
        let info = CFType::wrap_under_create_rule(info);
        let sources = IOPSCopyPowerSourcesList(info.as_CFTypeRef());
        if sources.is_null() {
            return None;
        }
        let sources: CFArray<CFType> = CFArray::wrap_under_create_rule(sources);
        sources.iter().find_map(|source| {
            let about = IOPSGetPowerSourceDescription(info.as_CFTypeRef(), source.as_CFTypeRef());
            if about.is_null() {
                return None;
            }
            let about: CFDictionary<CFString, CFType> = CFDictionary::wrap_under_get_rule(about);
            let text = |key| {
                Some(
                    about
                        .find(CFString::new(key))?
                        .downcast::<CFString>()?
                        .to_string(),
                )
            };
            let number = |key| {
                about
                    .find(CFString::new(key))?
                    .downcast::<CFNumber>()?
                    .to_i64()
            };
            let drains = text("Type")? == "InternalBattery"
                && text("Power Source State")? == "Battery Power";
            let full = number("Max Capacity").filter(|full| *full > 0)?;
            drains.then_some(number("Current Capacity")? * 100 / full)
        })
    }
}

/// Holds back the sleep of a closed lid until it is dropped or Dashflow ends.
pub struct Guard(Child);
impl Guard {
    /// `None` when macOS refused.
    pub fn start() -> Option<Self> {
        let mut child = Command::new(std::env::current_exe().ok()?)
            .env(GUARD, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        // It writes one byte once the switch is set, and ends without one if it cannot be.
        let set = child
            .stdout
            .take()
            .is_some_and(|mut out| out.read_exact(&mut [0]).is_ok());
        let guard = Self(child);
        set.then_some(guard)
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        // Killed before it could: its work is done from here.
        if !self.0.wait().is_ok_and(|status| status.success())
            && let Some(switch) = Switch::open()
        {
            switch.set(false);
        }
    }
}

struct Switch(u32);
impl Switch {
    fn open() -> Option<Self> {
        let service = power_management();
        let mut connection = 0;
        // SAFETY: The connection lasts until this process ends.
        let result = unsafe {
            let result = IOServiceOpen(service, mach_task_self_, 0, &mut connection);
            IOObjectRelease(service);
            result
        };
        (result == 0).then_some(Self(connection))
    }

    fn set(&self, stay_awake: bool) -> bool {
        let input = u64::from(stay_awake);
        // SAFETY: The method takes one number and answers none.
        let result = unsafe {
            IOConnectCallScalarMethod(
                self.0,
                SET_CLAMSHELL_SLEEP,
                &input,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        result == 0
    }
}

/// Runs before the program's `main`, so the guard never becomes a second Dashflow.
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static ENTRY: extern "C" fn() = {
    extern "C" fn entry() {
        if std::env::var_os(GUARD).is_some() {
            guard();
        }
    }
    entry
};

/// The guard's whole life. The program is still loading, so it starts no threads.
fn guard() -> ! {
    const IGNORE: usize = 1;
    const STDIN: c_int = 0;
    const STDOUT: c_int = 1;
    const POLLIN: i16 = 1;
    // SAFETY: Plain system calls with this frame's own memory.
    unsafe {
        let dashflow = getppid();
        // Hangup, interrupt, broken pipe and terminate: it ends when Dashflow does, not before.
        for number in [1, 2, 13, 15] {
            signal(number, IGNORE);
        }
        let Some(switch) = Switch::open().filter(|switch| switch.set(true)) else {
            _exit(1);
        };
        write(STDOUT, c"1".as_ptr().cast(), 1);
        loop {
            let mut pipe = Poll {
                file: STDIN,
                events: POLLIN,
                happened: 0,
            };
            // Nothing is ever written to the pipe, so anything that happens is its end.
            if poll(&mut pipe, 1, AGAIN_MS) > 0 || getppid() != dashflow {
                break;
            }
            switch.set(true);
        }
        _exit(c_int::from(!switch.set(false)));
    }
}
