//! Trackpad Controls (GLOSSARY.md, ADR 0005): the trackpad's edges and corners as controls for the
//! Mac. The Contract owns the settings and hands them over through `status`; `engine` decides what a
//! touch means, `levels` and `keys` carry it out and `overlay` shows it.
//!
//! In Dashflow Free the Basic Slides run with fixed settings, whatever is stored. Off, no trackpad is
//! listened to.
mod ddc;
mod engine;
mod introduction;
mod keys;
mod levels;
mod overlay;
mod system;
mod touches;

use super::{license, permissions};
use engine::{Action, Contact, CornerRole, EdgeRole, Engine, Host, Level, Plan, Reading};
use exact_runner::{DataError, Native, Value};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
    NSHapticFeedbackPerformer, NSWorkspace, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_core_foundation::{CFNumber, CFPreferencesCopyAppValue, CFString, CGPoint};
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGEvent, CGEventFlags, CGEventSource,
    CGEventSourceStateID, CGEventType, CGMouseButton, CGWarpMouseCursorPosition,
};
use objc2_foundation::NSNotification;
use overlay::Scene;
use std::{
    collections::HashMap,
    ptr::NonNull,
    sync::{
        Mutex, MutexGuard, Once, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

/// Announced when a trackpad came or went and when the introduction was answered.
pub const TOPIC: &str = "trackpad";

/// A touch this soon after a key press belongs to the typing hand.
const TYPING: f64 = 0.5;

#[derive(Clone, Debug, PartialEq)]
struct Config {
    enabled: bool,
    introduced: bool,
    plan: Plan,
    /// The modifier every control asks for; empty asks for none.
    hold: CGEventFlags,
    haptic: Option<NSHapticFeedbackPattern>,
    external: bool,
    paused: Vec<String>,
}
impl Config {
    fn read(args: &[Value]) -> Result<Self, DataError> {
        let invalid = || DataError::BadArguments("Invalid trackpad option".into());
        let flag = |i| match args.get(i) {
            Some(Value::Bool(on)) => Ok(*on),
            _ => Err(invalid()),
        };
        let edge = |i| {
            Ok(match super::text(args, i)? {
                "media" => EdgeRole::Media,
                "keyboard" if levels::has_keyboard_light() => EdgeRole::Level(Level::Keyboard),
                "scrub" => EdgeRole::Scrub,
                "keyboard" | "off" => EdgeRole::Off,
                _ => return Err(invalid()),
            })
        };
        let corner = |i| {
            Ok(match super::text(args, i)? {
                "off" => CornerRole::Off,
                "mute" => CornerRole::Mute,
                "screenshot" => CornerRole::Screenshot,
                _ => return Err(invalid()),
            })
        };
        let basic = Self {
            enabled: flag(0)?,
            introduced: flag(1)?,
            plan: Plan::default(),
            hold: CGEventFlags::empty(),
            haptic: Some(NSHapticFeedbackPattern::Generic),
            external: false,
            paused: vec![],
        };
        if !license::unlocked() {
            return Ok(basic);
        }
        let mut plan = basic.plan.clone();
        if flag(2)? {
            std::mem::swap(&mut plan.left, &mut plan.right);
        }
        plan.width = match super::text(args, 3)? {
            "narrow" => 0.06,
            "standard" => plan.width,
            "wide" => 0.13,
            _ => return Err(invalid()),
        };
        plan.fine = flag(5)?;
        plan.bottom_quarter = flag(6)?;
        plan.top = edge(8)?;
        plan.bottom = edge(9)?;
        plan.corners = [corner(10)?, corner(11)?, corner(12)?, corner(13)?];
        plan.middle_click = flag(14)?;
        Ok(Self {
            plan,
            haptic: match super::text(args, 4)? {
                "off" => None,
                "light" => Some(NSHapticFeedbackPattern::Alignment),
                "medium" => Some(NSHapticFeedbackPattern::Generic),
                "strong" => Some(NSHapticFeedbackPattern::LevelChange),
                _ => return Err(invalid()),
            },
            hold: match super::text(args, 7)? {
                "none" => CGEventFlags::empty(),
                "fn" => CGEventFlags::MaskSecondaryFn,
                "control" => CGEventFlags::MaskControl,
                "option" => CGEventFlags::MaskAlternate,
                "command" => CGEventFlags::MaskCommand,
                "shift" => CGEventFlags::MaskShift,
                _ => return Err(invalid()),
            },
            external: flag(15)?,
            paused: super::excluded_apps::bundles(super::text(args, 16)?)
                .into_iter()
                .map(str::to_string)
                .collect(),
            ..basic
        })
    }
}

/// What the frame callback works with. Never held while trackpads start or stop.
struct State {
    config: Config,
    /// One engine per trackpad: two of them have their own fingers.
    engines: HashMap<usize, Engine>,
    /// Where the pointer was when the last finger landed that slides or may, and which one it was:
    /// its trackpad and time.
    pointer: CGPoint,
    landed: Option<(usize, f64)>,
    holding: bool,
}
static STATE: Mutex<Option<State>> = Mutex::new(None);
/// The active app is one of the paused ones.
static PAUSED: AtomicBool = AtomicBool::new(false);
static TRACKPADS: AtomicUsize = AtomicUsize::new(0);
static NATIVE: OnceLock<Native> = OnceLock::new();
/// How often the introduction was answered in this run, and the last answer.
static ANSWER: Mutex<(u32, bool)> = Mutex::new((0, true));

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The `trackpadControls` resource: takes over the settings and answers the `TrackpadStatus` record.
pub fn status(native: &Native, args: &[Value]) -> Result<Value, DataError> {
    let _ = NATIVE.set(native.clone());
    let config = Config::read(args)?;
    dispatch2::DispatchQueue::main().exec_async(move || configure(config));
    let answer = *ANSWER.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(Value::record(vec![
        Value::Bool(touches::available()),
        Value::Number(TRACKPADS.load(Ordering::Relaxed) as f64),
        Value::str(&levels::missing()),
        Value::Bool(levels::has_keyboard_light()),
        Value::Bool(permissions::accessibility_trusted()),
        Value::Bool(look_up_taps()),
        Value::Number(f64::from(answer.0)),
        Value::Bool(answer.1),
    ]))
}

/// Takes over new settings. On the main thread.
fn configure(config: Config) {
    let before = state().as_ref().map(|state| state.config.clone());
    if before.as_ref() == Some(&config) {
        return;
    }
    let running = before.is_some_and(|config| config.enabled);
    let enabled = config.enabled;
    {
        let mut state = state();
        if let Some(state) = state.as_mut() {
            state.release();
        }
        *state = Some(State {
            config,
            engines: HashMap::new(),
            pointer: CGPoint::ZERO,
            landed: None,
            holding: false,
        });
    }
    update_paused();
    if enabled && !running {
        touches::watch();
        watch_apps();
        reconnect();
    } else if !enabled && running {
        touches::stop();
        TRACKPADS.store(0, Ordering::Relaxed);
        announce();
    }
    introduce();
}

/// Listens to the trackpads there are now. On the main thread.
fn reconnect() {
    let enabled = state().as_ref().is_some_and(|state| state.config.enabled);
    if !enabled {
        return;
    }
    // Before the lock: starting stops first, and that waits for a frame that wants the lock.
    let count = touches::start();
    if let Some(state) = state().as_mut() {
        state.release();
        state.engines.clear();
    }
    if TRACKPADS.swap(count, Ordering::Relaxed) != count {
        announce();
    }
    introduce();
}

fn announce() {
    if let Some(native) = NATIVE.get() {
        native.changed(TOPIC);
    }
}

/// Explains the feature once, as soon as there is a trackpad to use it on. On the main thread.
fn introduce() {
    let due = TRACKPADS.load(Ordering::Relaxed) > 0
        && state()
            .as_ref()
            .is_some_and(|state| state.config.enabled && !state.config.introduced);
    match MainThreadMarker::new() {
        Some(main) if due => introduction::show(main, |keep| {
            {
                let mut answer = ANSWER.lock().unwrap_or_else(PoisonError::into_inner);
                *answer = (answer.0 + 1, keep);
            }
            announce();
        }),
        _ => introduction::hide(),
    }
}

fn watch_apps() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let block = block2::RcBlock::new(|_: NonNull<NSNotification>| update_paused());
        // SAFETY: The notification name is AppKit's constant and the block is `'static`.
        let token = unsafe {
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(NSWorkspaceDidActivateApplicationNotification),
                    None,
                    None,
                    &block,
                )
        };
        // The observation lasts for the whole run.
        std::mem::forget(token);
    });
}

fn update_paused() {
    let active = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .and_then(|app| app.bundleIdentifier())
        .map(|id| id.to_string());
    let paused = active.is_some_and(|active| {
        state()
            .as_ref()
            .is_some_and(|state| state.config.paused.contains(&active))
    });
    PAUSED.store(paused, Ordering::Relaxed);
}

/// Whether macOS looks up words on a three-finger tap, which the middle click also is.
fn look_up_taps() -> bool {
    [
        "com.apple.AppleMultitouchTrackpad",
        "com.apple.driver.AppleBluetoothMultitouch.trackpad",
    ]
    .into_iter()
    .any(|domain| {
        CFPreferencesCopyAppValue(
            &CFString::from_static_str("TrackpadThreeFingerTapGesture"),
            &CFString::from_static_str(domain),
        )
        .and_then(|value| value.downcast::<CFNumber>().ok())
        .and_then(|value| value.as_i64())
        .is_some_and(|value| value != 0)
    })
}

/// Opens System Settings where the three-finger tap is set.
pub fn open_settings() -> Result<(), String> {
    super::macos::open_url("x-apple.systempreferences:com.apple.Trackpad-Settings.extension")
}

struct Mac<'a> {
    config: &'a Config,
    pointer: CGPoint,
}
const HARDWARE: CGEventSourceStateID = CGEventSourceStateID::HIDSystemState;
impl Host for Mac<'_> {
    fn may_start(&self) -> bool {
        !PAUSED.load(Ordering::Relaxed)
            && CGEventSource::seconds_since_last_event_type(HARDWARE, CGEventType::KeyDown)
                >= TYPING
            && !CGEventSource::button_state(HARDWARE, CGMouseButton::Left)
    }
    fn held(&self) -> bool {
        CGEventSource::flags_state(HARDWARE).contains(self.config.hold)
    }
    fn level(&self, level: Level) -> Reading {
        levels::read(level, self.config.external, self.pointer)
    }
    fn answers(&self, level: Level) -> bool {
        levels::answers(level)
    }
}

impl State {
    /// Lets the pointer go. It is only ever moved back, never detached from the trackpad, so
    /// nothing here can leave it stuck.
    fn release(&mut self) {
        if std::mem::take(&mut self.holding) {
            // Ends the pause macOS puts between a moved pointer and the next real movement.
            CGAssociateMouseAndMouseCursorPosition(true);
        }
    }
    fn hold(&mut self) {
        if self.engines.values().any(Engine::sliding) {
            self.holding = true;
            CGWarpMouseCursorPosition(self.pointer);
        } else {
            self.release();
        }
    }
}

/// One frame of one trackpad, on the driver's thread.
fn touched(device: usize, at: f64, contacts: &[Contact]) {
    let mut guard = state();
    let Some(state) = guard.as_mut().filter(|state| state.config.enabled) else {
        return;
    };
    let engine = state.engines.entry(device).or_default();
    let mac = Mac {
        config: &state.config,
        pointer: state.pointer,
    };
    let actions = engine.frame(at, contacts, &state.config.plan, &mac);
    let landed = engine.landed().map(|at| (device, at));
    if landed.is_some() && landed != state.landed {
        state.landed = landed;
        state.pointer = CGEvent::location(CGEvent::new(None).as_deref());
    }
    state.hold();
    let haptic = state.config.haptic;
    drop(guard);
    for action in actions {
        run(action, haptic);
    }
}

fn run(action: Action, haptic: Option<NSHapticFeedbackPattern>) {
    match action {
        Action::Set(level, value) => {
            overlay::show(Scene::Level(level, value));
            set(level, value);
        }
        Action::Tick => tick(haptic),
        Action::Unavailable(level) => overlay::show(Scene::Unavailable(level)),
        Action::Next => media(keys::Media::Next, Scene::Next),
        Action::Previous => media(keys::Media::Previous, Scene::Previous),
        Action::PlayPause => {
            media(keys::Media::PlayPause, Scene::PlayPause);
            tick(haptic);
        }
        Action::Forward | Action::Back => {
            let forward = action == Action::Forward;
            keys::arrow(forward);
            overlay::show(if forward { Scene::Forward } else { Scene::Back });
        }
        Action::Mute => {
            overlay::show(match levels::toggle_mute() {
                Some((volume, true)) => Scene::Muted(volume),
                Some((volume, false)) => Scene::Level(Level::Volume, volume),
                None => Scene::Unavailable(Level::Volume),
            });
            tick(haptic);
        }
        Action::Screenshot => {
            // Opening the Screenshot app shows macOS's toolbar, whatever its shortcut is.
            let _ = super::macos::open_app(std::path::Path::new(
                "/System/Applications/Utilities/Screenshot.app",
            ));
            tick(haptic);
        }
        Action::MiddleClick => keys::middle_click(),
    }
}

fn media(key: keys::Media, scene: Scene) {
    dispatch2::DispatchQueue::main().exec_async(move || keys::media(key));
    overlay::show(scene);
}

fn tick(pattern: Option<NSHapticFeedbackPattern>) {
    if let Some(pattern) = pattern {
        dispatch2::DispatchQueue::main().exec_async(move || {
            NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
                pattern,
                NSHapticFeedbackPerformanceTime::Now,
            );
        });
    }
}

/// Sets a level off the driver's thread. A device that answers slowly gets only the newest value.
fn set(level: Level, value: f64) {
    static WAITING: Mutex<[Option<f64>; 3]> = Mutex::new([None; 3]);
    static QUEUE: OnceLock<dispatch2::DispatchRetained<dispatch2::DispatchQueue>> = OnceLock::new();
    let slot = level as usize;
    let waiting = || WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    if waiting()[slot].replace(value).is_some() {
        return;
    }
    QUEUE
        .get_or_init(|| dispatch2::DispatchQueue::new("app.lucabecker.dashflow.levels", None))
        .exec_async(move || {
            let value = waiting()[slot].take();
            if let Some(value) = value {
                levels::set(level, value);
            }
        });
}
