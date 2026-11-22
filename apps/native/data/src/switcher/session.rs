//! The hold/cycle/release session of Switchy's `ATShortcut.swift` and `KeyRepeatTimer.swift`.
//!
//! The Carbon hotkey behind `@exact/global-shortcuts` reports a press and nothing else, so it
//! opens the switcher and this module takes over: while the hold modifier stays down, each new
//! press of the trigger key is a step (Shift reverses), a held trigger key repeats at the system
//! key-repeat rate, Escape cancels, and letting go of the modifier ends the session.
//!
//! One background thread per session polls the system's hardware key state (public
//! `CGEventSourceKeyState` / `CGEventSourceFlagsState`, which need no event tap and no
//! Input Monitoring permission) every few milliseconds, so a key press shorter than the contract's
//! own poll is not lost. It publishes monotonic counters that the contract's polled resource
//! `switcherSession` reads; the contract applies the difference since it last looked.
use exact_runner::{DataError, Value};
use std::{
    ffi::c_void,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

const CMD: u64 = 0x10_0000;
const ALT: u64 = 0x8_0000;
const CTRL: u64 = 0x4_0000;
const SHIFT: u64 = 0x2_0000;
const ESCAPE: u16 = 53;
/// `kCGEventSourceStateHIDSystemState`: the hardware, below any event tap or synthetic remapping.
const HID: i32 = 1;
const TICK: Duration = Duration::from_millis(4);
/// A session whose contract stopped asking (the panel closed some other way) ends itself.
const ABANDONED: Duration = Duration::from_secs(3);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceFlagsState(state: i32) -> u64;
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFPreferencesCopyAppValue(key: *const c_void, application: *const c_void) -> *const c_void;
    static kCFPreferencesAnyApplication: *const c_void;
}

/// A parsed `aria-keyshortcuts` chord, e.g. `Alt+Tab`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// Modifiers that must stay down for the session to live.
    hold: u64,
    /// The chord names Shift itself, so Shift does not mean "backwards".
    shift_in_chord: bool,
    key: u16,
}

fn key_code(name: &str) -> Option<u16> {
    let named = match name {
        "Tab" => 48,
        "Space" => 49,
        "`" => 50,
        "Backspace" => 51,
        "Escape" => 53,
        "Enter" => 36,
        "ArrowLeft" => 123,
        "ArrowRight" => 124,
        "ArrowDown" => 125,
        "ArrowUp" => 126,
        _ => 0,
    };
    if named != 0 {
        return Some(named);
    }
    let mut chars = name.chars();
    let (c, None) = (chars.next()?, chars.next()) else {
        return None;
    };
    // US ANSI virtual key codes, matching the table in `@exact/global-shortcuts`.
    Some(match c.to_ascii_uppercase() {
        'A' => 0,
        'S' => 1,
        'D' => 2,
        'F' => 3,
        'H' => 4,
        'G' => 5,
        'Z' => 6,
        'X' => 7,
        'C' => 8,
        'V' => 9,
        'B' => 11,
        'Q' => 12,
        'W' => 13,
        'E' => 14,
        'R' => 15,
        'Y' => 16,
        'T' => 17,
        '1' => 18,
        '2' => 19,
        '3' => 20,
        '4' => 21,
        '6' => 22,
        '5' => 23,
        '=' => 24,
        '9' => 25,
        '7' => 26,
        '-' => 27,
        '8' => 28,
        '0' => 29,
        ']' => 30,
        'O' => 31,
        'U' => 32,
        '[' => 33,
        'I' => 34,
        'P' => 35,
        'L' => 37,
        'J' => 38,
        '\'' => 39,
        'K' => 40,
        ';' => 41,
        '\\' => 42,
        ',' => 43,
        '/' => 44,
        'N' => 45,
        'M' => 46,
        '.' => 47,
        _ => return None,
    })
}

impl Chord {
    pub fn parse(keys: &str) -> Option<Self> {
        let parts: Vec<&str> = keys.split('+').collect();
        let (key, mods) = parts.split_last()?;
        let mut mask = 0;
        for m in mods {
            mask |= match *m {
                "Meta" => CMD,
                "Control" => CTRL,
                "Alt" => ALT,
                "Shift" => SHIFT,
                _ => return None,
            };
        }
        let hold = match mask & (CMD | ALT | CTRL) {
            0 => mask & SHIFT,
            m => m,
        };
        Some(Self {
            hold,
            shift_in_chord: mask & SHIFT != 0,
            key: key_code(key)?,
        })
    }
}

/// `ticks / 60` seconds, from the global defaults, like `KeyRepeatTimer.ticksToSeconds`.
fn repeat_ticks(name: &str, fallback: f64) -> f64 {
    use core_foundation::{
        base::{CFType, TCFType},
        number::CFNumber,
        string::CFString,
    };
    let key = CFString::new(name);
    // SAFETY: Create-rule result, wrapped once; null means the key is unset.
    let value = unsafe {
        let raw =
            CFPreferencesCopyAppValue(key.as_concrete_TypeRef() as _, kCFPreferencesAnyApplication);
        if raw.is_null() {
            return fallback / 60.0;
        }
        CFType::wrap_under_create_rule(raw as _)
    };
    value
        .downcast::<CFNumber>()
        .and_then(|n| n.to_f64())
        .filter(|n| *n > 0.0)
        .unwrap_or(fallback)
        / 60.0
}

#[derive(Default)]
struct Shared {
    epoch: u64,
    steps: i64,
    released: u64,
    cancelled: u64,
    polled: Option<Instant>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(|| Mutex::new(Shared::default()));

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The polled resource: `switcherSession(epoch, keys)` returns `[epoch, steps, released,
/// cancelled]`. A new epoch starts a session (and its thread); epoch 0 means none.
pub fn status(args: &[Value]) -> Result<Value, DataError> {
    let epoch = match args.first() {
        Some(Value::Number(n)) if n.is_finite() && *n >= 0.0 => *n as u64,
        _ => return Err(DataError::BadArguments("Expected a session epoch.".into())),
    };
    let keys = match args.get(1).and_then(Value::as_str) {
        Some(keys) => keys,
        None => return Err(DataError::BadArguments("Expected a shortcut.".into())),
    };
    let mut shared = lock();
    if shared.epoch != epoch {
        *shared = Shared {
            epoch,
            ..Shared::default()
        };
        if epoch != 0
            && let Some(chord) = Chord::parse(keys)
        {
            std::thread::spawn(move || run(epoch, chord));
        }
    }
    shared.polled = Some(Instant::now());
    Ok(Value::record(vec![
        Value::Number(shared.epoch as f64),
        Value::Number(shared.steps as f64),
        Value::Number(shared.released as f64),
        Value::Number(shared.cancelled as f64),
    ]))
}

fn run(epoch: u64, chord: Chord) {
    let started = Instant::now();
    // SAFETY: Plain reads of the system's key state.
    let down = |key: u16| unsafe { CGEventSourceKeyState(HID, key) };
    let flags = || unsafe { CGEventSourceFlagsState(HID) };
    // The trigger key is usually still down from the press that opened the switcher: that press
    // is not a step, and its autorepeat clock starts now.
    let mut key_was_down = down(chord.key);
    let mut escape_was_down = down(ESCAPE);
    let initial = Duration::from_secs_f64(repeat_ticks("InitialKeyRepeat", 25.0));
    let rate = Duration::from_secs_f64(repeat_ticks("KeyRepeat", 6.0));
    let mut next_repeat = started + initial;
    loop {
        std::thread::sleep(TICK);
        let now = Instant::now();
        let mut shared = lock();
        if shared.epoch != epoch || shared.polled.is_some_and(|p| now - p > ABANDONED) {
            return;
        }
        let held = flags();
        if held & chord.hold != chord.hold {
            shared.released += 1;
            return;
        }
        let escape = down(ESCAPE);
        if escape && !escape_was_down {
            shared.cancelled += 1;
            return;
        }
        escape_was_down = escape;
        let direction = if held & SHIFT != 0 && !chord.shift_in_chord {
            -1
        } else {
            1
        };
        let key = down(chord.key);
        if key && !key_was_down {
            shared.steps += direction;
            next_repeat = now + initial;
        } else if key && now >= next_repeat {
            shared.steps += direction;
            next_repeat = (next_repeat + rate).max(now);
        }
        key_was_down = key;
    }
}
