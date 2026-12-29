//! Keep Awake (GLOSSARY.md): the Mac ignores its sleep settings until a time runs out or the person
//! switches it off. Its display stays on too, except behind a closed lid.
//!
//! Nothing may keep the Mac awake longer than that, so nothing here is stored: a Dashflow that starts
//! again starts with Keep Awake off. macOS drops the power assertions of a process that ends and ends
//! them itself when their time is up; the lid needs a guard of its own (`lid`).
mod lid;

use super::clock;
use core_foundation::{
    base::TCFType,
    string::{CFString, CFStringRef},
};
use exact_runner::{Native, Value};
use std::{
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// Announced when Keep Awake went on or off, or the lid's part of it paused.
pub const TOPIC: &str = "awake";

/// How often a running Keep Awake looks at the clock, the lid, the battery and the heat.
const TICK: Duration = Duration::from_secs(5);
/// The longest time the menu offers, in minutes.
const LONGEST: f64 = 720.0;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithDescription(
        kind: CFStringRef,
        name: CFStringRef,
        details: CFStringRef,
        reason: CFStringRef,
        bundle: CFStringRef,
        timeout: f64,
        timeout_action: CFStringRef,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// A power assertion, held until it is dropped, its time is up or the process ends.
struct Assertion(u32);
impl Assertion {
    fn new(kind: &'static str, left: Option<Duration>) -> Option<Self> {
        let kind = CFString::from_static_string(kind);
        let name = CFString::from_static_string("Dashflow: Keep Awake");
        let release = CFString::from_static_string("TimeoutActionRelease");
        let none = std::ptr::null();
        let mut id = 0;
        // SAFETY: The strings outlive the call; the rest may be null, and a timeout of 0 is none.
        let result = unsafe {
            IOPMAssertionCreateWithDescription(
                kind.as_concrete_TypeRef(),
                name.as_concrete_TypeRef(),
                none,
                none,
                none,
                left.map_or(0.0, |left| left.as_secs_f64().max(1.0)),
                release.as_concrete_TypeRef(),
                &mut id,
            )
        };
        (result == 0).then_some(Self(id))
    }
}
impl Drop for Assertion {
    fn drop(&mut self) {
        // SAFETY: The assertion is this process's own. One macOS already ended is only not found.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

/// When Keep Awake ends. The wall clock also counts the time the Mac slept in between, the steady one
/// holds when someone sets the date back.
struct End {
    wall: i64,
    steady: Instant,
}
impl End {
    fn left(&self) -> Duration {
        let wall = u64::try_from(self.wall - clock::now_ms()).unwrap_or(0);
        Duration::from_millis(wall).min(self.steady.saturating_duration_since(Instant::now()))
    }
}

/// A Keep Awake that is on, with all it holds. Dropping it lets the Mac sleep again.
struct Session {
    end: Option<End>,
    _system: Assertion,
    display: Option<Assertion>,
    lid: Option<lid::Guard>,
    /// The Mac got too low or too hot behind its closed lid. Only opening the lid ends this, or a Mac
    /// that cooled down in a bag would wake up in there.
    tripped: bool,
}

struct State {
    session: Option<Session>,
    /// The person's setting: stay awake with the lid closed as well.
    lid: bool,
    /// Why the lid's part is off although it is set; empty while it works.
    paused: &'static str,
    native: Option<Native>,
    watching: bool,
}
static STATE: Mutex<State> = Mutex::new(State {
    session: None,
    lid: false,
    paused: "",
    native: None,
    watching: false,
});
/// Wakes the watcher when a session starts.
static STARTED: Condvar = Condvar::new();

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    /// Brings what is held in line with the time, the setting and the Mac.
    fn update(&mut self) {
        let before = (self.session.is_some(), self.paused);
        self.paused = "";
        let left = self
            .session
            .as_ref()
            .and_then(|session| session.end.as_ref())
            .map(End::left);
        if left.is_some_and(|left| left.is_zero()) {
            self.session = None;
        }
        if let Some(session) = &mut self.session {
            let mac = lid::Mac::now();
            if mac.closed {
                session.display = None;
            } else if session.display.is_none() {
                session.display = Assertion::new("PreventUserIdleDisplaySleep", left);
            }
            self.paused = session.hold_lid(&mac, self.lid);
        }
        if before != (self.session.is_some(), self.paused)
            && let Some(native) = &self.native
        {
            native.changed(TOPIC);
        }
    }
}

impl Session {
    /// Holds the lid's sleep back or lets it go, and says why it is let go against the setting.
    fn hold_lid(&mut self, mac: &lid::Mac, wanted: bool) -> &'static str {
        let danger = mac.danger();
        self.tripped = mac.closed && (self.tripped || danger.is_some());
        if !wanted || !mac.lid || self.tripped || danger.is_some() {
            self.lid = None;
            return danger.filter(|_| wanted && mac.lid).unwrap_or_default();
        }
        if !self.lid.as_mut().is_some_and(lid::Guard::alive) {
            self.lid = lid::Guard::start();
        }
        match self.lid {
            Some(_) => "",
            None => "Not possible on this Mac",
        }
    }
}

/// Runs for the rest of the app's life, but only looks around while a session is on.
fn watch() {
    let mut state = state();
    loop {
        state = match &state.session {
            None => STARTED.wait(state).unwrap_or_else(PoisonError::into_inner),
            Some(session) => {
                let left = session.end.as_ref().map_or(TICK, End::left);
                STARTED
                    .wait_timeout(state, left.min(TICK))
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
        };
        state.update();
    }
}

/// The `keepAwakeStatus` resource: takes over the lid setting and answers the `KeepAwakeStatus` record.
pub fn status(native: &Native, lid: bool) -> Value {
    let mut state = state();
    state.native.get_or_insert_with(|| native.clone());
    if state.lid != lid {
        state.lid = lid;
        state.update();
    }
    let end = state
        .session
        .as_ref()
        .and_then(|session| session.end.as_ref());
    Value::record(vec![
        Value::Bool(state.session.is_some()),
        Value::str(&end.map(|end| time(end.wall)).unwrap_or_default()),
        Value::Bool(lid::Mac::now().lid),
        Value::str(state.paused),
    ])
}

/// Starts Keep Awake for `minutes` from now, or without an end for 0. One that is on starts over.
pub fn start(minutes: f64) -> Result<(), String> {
    if !(0.0..=LONGEST).contains(&minutes) {
        return Err("Unknown duration.".into());
    }
    let left = (minutes > 0.0).then(|| Duration::from_secs_f64(minutes * 60.0));
    let system = Assertion::new("PreventUserIdleSystemSleep", left)
        .ok_or("macOS did not allow Dashflow to keep this Mac awake.")?;
    let mut state = state();
    // The lid's guard goes on without a gap: ended behind a closed lid, it would let the Mac sleep.
    let before = state.session.take();
    let (lid, tripped) = before.map_or((None, false), |mut s| (s.lid.take(), s.tripped));
    state.session = Some(Session {
        end: left.map(|left| End {
            wall: clock::now_ms() + left.as_millis() as i64,
            steady: Instant::now() + left,
        }),
        _system: system,
        display: None,
        lid,
        tripped,
    });
    state.update();
    if !std::mem::replace(&mut state.watching, true) {
        std::thread::spawn(watch);
    }
    STARTED.notify_all();
    Ok(())
}

pub fn stop() {
    let mut state = state();
    state.session = None;
    state.update();
}

/// The time of day as this Mac writes it. No session is longer than half a day, so it needs no date.
fn time(ms: i64) -> String {
    use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle};
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::NoStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    let date = NSDate::dateWithTimeIntervalSince1970(ms as f64 / 1000.0);
    formatter.stringFromDate(&date).to_string()
}
