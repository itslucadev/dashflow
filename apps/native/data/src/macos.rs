//! Public AppKit and Accessibility APIs; no AppleScript. The private WindowServer calls the
//! switcher needs for Spaces live in `switcher/spaces.rs` and `switcher/hotkey.rs`.
use super::switcher::{self, Config, Row, actions, filter, screen, spaces, tracking};
use core_foundation::{
    array::CFArray,
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    string::{CFString, CFStringRef},
};
use exact_runner::Value;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{NSString, NSURL};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    path::Path,
};

pub(crate) type AXElement = *const c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> AXElement;
    fn AXUIElementCopyAttributeValue(
        element: AXElement,
        name: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementSetAttributeValue(element: AXElement, name: CFStringRef, value: CFTypeRef)
    -> i32;
    fn AXUIElementPerformAction(element: AXElement, name: CFStringRef) -> i32;
    fn AXUIElementSetMessagingTimeout(element: AXElement, seconds: f32) -> i32;
}

struct Window {
    /// The window element, or the application element for a windowless app.
    element: CFType,
    app: Retained<NSRunningApplication>,
    bundle: String,
    windowless: bool,
    /// A background tab of a native tab group.
    tabbed: bool,
    /// The CGWindowID that keys thumbnails; 0 when unknown.
    wid: u32,
}

#[derive(Default)]
pub struct Desktop {
    windows: HashMap<String, Window>,
    previous: Option<Retained<NSRunningApplication>>,
    /// The window that was focused when the switcher opened, so a cancel restores that exact
    /// window and not only its app (Switchy never leaves the focused window before release).
    previous_window: Option<CFType>,
    sequence: u64,
    icons: HashMap<i32, String>,
    previews: super::previews::Previews,
    /// How many entries the last refresh listed, which sizes the panel.
    listed: usize,
    /// The thumbnails or app-icons panel size from the last refresh.
    grid_size: (f64, f64),
    /// The CGWindowIDs of the listed entries in tile order, so the preview can warm the windows
    /// next to the selected one.
    order: Vec<u32>,
    /// Window elements found for windows `AXWindows` hides, by app.
    hidden: HashMap<i32, Hidden>,
}

/// Other-Space windows of one app. Finding one costs a brute-force walk, so found elements are
/// kept, and a wid the walk missed is retried only after `RETRY`, resuming at `cursor`.
#[derive(Default)]
struct Hidden {
    found: HashMap<u32, CFType>,
    missed: HashMap<u32, std::time::Instant>,
    cursor: u64,
}

const RETRY: std::time::Duration = std::time::Duration::from_secs(30);

impl Hidden {
    /// The elements for `missing`, the app's WindowServer windows `AXWindows` left out.
    fn acquire(&mut self, pid: i32, owner: AXElement, missing: &HashSet<u32>) -> Vec<CFType> {
        self.found.retain(|wid, _| missing.contains(wid));
        self.missed.retain(|wid, _| missing.contains(wid));
        let mut wanted: HashSet<u32> = missing
            .iter()
            .copied()
            .filter(|wid| !self.found.contains_key(wid))
            .filter(|wid| self.missed.get(wid).is_none_or(|at| at.elapsed() >= RETRY))
            .collect();
        if !wanted.is_empty() {
            // AppKit keeps the focused and main window out of the Space filter, so they cost
            // no walk (Switchy's `windowsIncludingKeyAndMain`).
            for name in ["AXFocusedWindow", "AXMainWindow"] {
                if let Some(element) = attribute(owner, name)
                    && let Some(wid) = spaces::window_id(element.as_CFTypeRef())
                    && wanted.remove(&wid)
                {
                    self.found.insert(wid, element);
                }
            }
        }
        if !wanted.is_empty() {
            // New windows start a fresh walk; retries resume where the last one stopped.
            let from = if wanted.iter().any(|wid| !self.missed.contains_key(wid)) {
                0
            } else {
                self.cursor
            };
            let (found, next) = spaces::windows_by_brute_force(pid, &wanted, from);
            self.cursor = next;
            for wid in wanted {
                match found.get(&wid) {
                    Some(element) => {
                        self.missed.remove(&wid);
                        self.found.insert(wid, element.clone());
                    }
                    None => {
                        self.missed.insert(wid, std::time::Instant::now());
                    }
                }
            }
        }
        let mut wids: Vec<&u32> = self.found.keys().collect();
        wids.sort();
        wids.into_iter()
            .map(|wid| self.found[wid].clone())
            .collect()
    }
}

pub(crate) fn attribute(element: AXElement, name: &str) -> Option<CFType> {
    let mut value = std::ptr::null();
    // AX Copy follows CoreFoundation's Create rule; wrap once and balance via Drop.
    let code = unsafe {
        AXUIElementCopyAttributeValue(
            element,
            CFString::new(name).as_concrete_TypeRef(),
            &mut value,
        )
    };
    if code != 0 || value.is_null() {
        return None;
    }
    Some(unsafe { CFType::wrap_under_create_rule(value) })
}

pub(crate) fn application_element(pid: i32) -> CFType {
    // Create rule; Accessibility returns an element for any pid.
    unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)) }
}

pub(crate) fn bool_attribute(element: AXElement, name: &str) -> bool {
    attribute(element, name)
        .and_then(|v| v.downcast::<CFBoolean>())
        .is_some_and(bool::from)
}

pub(crate) fn set_bool(element: AXElement, name: &str, value: bool) -> bool {
    let value = if value {
        CFBoolean::true_value()
    } else {
        CFBoolean::false_value()
    };
    // SAFETY: Both CF objects outlive the call.
    unsafe {
        AXUIElementSetAttributeValue(
            element,
            CFString::new(name).as_concrete_TypeRef(),
            value.as_CFTypeRef(),
        ) == 0
    }
}

pub(crate) fn perform(element: AXElement, action: &str) -> bool {
    // SAFETY: Both CF objects outlive the call.
    unsafe { AXUIElementPerformAction(element, CFString::new(action).as_concrete_TypeRef()) == 0 }
}

fn string_attribute(element: AXElement, name: &str) -> String {
    attribute(element, name)
        .and_then(|v| v.downcast::<CFString>())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

pub fn open_app(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err("This application has moved or was removed. Refresh the results.".into());
    }
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        NSWorkspace::sharedWorkspace()
            .openURL(&url)
            .then_some(())
            .ok_or_else(|| "macOS couldn't open this application.".into())
    })
}

/// This Mac's name in System Settings, if it has one. `NSHost` is deprecated for its network lookups;
/// its replacement, the Network framework, has no computer name.
#[expect(deprecated)]
pub fn computer_name() -> Option<String> {
    let name = objc2_foundation::NSHost::currentHost()
        .localizedName()?
        .to_string();
    (!name.trim().is_empty()).then_some(name)
}

pub fn open_url(value: &str) -> Result<(), String> {
    let url = NSURL::URLWithString(&NSString::from_str(value)).ok_or("Invalid settings URL.")?;
    NSWorkspace::sharedWorkspace()
        .openURL(&url)
        .then_some(())
        .ok_or_else(|| "Couldn't open System Settings.".into())
}

/// Hands activation to `app` and runs `then` on a background thread once it is frontmost.
/// macOS 14 activation is cooperative: the active app yields first, or the system refuses
/// (`NSApplication.yieldActivation(to:)`, `NSRunningApplication.activate(from:options:)`).
/// Both run on the main queue, which the host may be blocking on this data reply, so the
/// work is scheduled after the reply rather than performed in it.
fn activate(
    app: &NSRunningApplication,
    then: Option<Box<dyn FnOnce() + Send>>,
) -> Result<(), String> {
    if app.isTerminated() {
        return Err("This application has closed. Refresh the results.".into());
    }
    let pid = app.processIdentifier();
    dispatch2::DispatchQueue::main().exec_async(move || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
            return;
        };
        app.unhide();
        let current = NSRunningApplication::currentApplication();
        NSApplication::sharedApplication(main).yieldActivationToApplication(&app);
        // Empty options activate the target without raising every other window of the app.
        if !app.activateFromApplication_options(&current, NSApplicationActivationOptions::empty()) {
            #[allow(deprecated)]
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
        if let Some(then) = then {
            std::thread::spawn(move || {
                for _ in 0..40 {
                    if NSWorkspace::sharedWorkspace()
                        .frontmostApplication()
                        .is_some_and(|a| a.processIdentifier() == pid)
                    {
                        then();
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            });
        }
    });
    Ok(())
}

impl Desktop {
    pub fn remember(&mut self) {
        if let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication()
            && app.processIdentifier() != std::process::id() as i32
        {
            self.previous_window = if unsafe { AXIsProcessTrusted() } {
                let owner = application_element(app.processIdentifier());
                // A busy app (a full-screen or Electron app) can take the default ~6 s to
                // answer, and the launcher is presented only after this reply.
                unsafe { AXUIElementSetMessagingTimeout(owner.as_CFTypeRef(), 0.1) };
                attribute(owner.as_CFTypeRef(), "AXFocusedWindow")
            } else {
                None
            };
            self.previous = Some(app);
        }
    }

    pub fn window_count(&self) -> usize {
        self.listed
    }

    pub fn grid_size(&self) -> (f64, f64) {
        self.grid_size
    }

    /// AltTab's tile geometry for the listed rows on the chosen display.
    fn grid(&mut self, rows: &[Row], query: &str, config: &Config) -> switcher::grid::Layout {
        let style = if config.style == "appIcons" {
            switcher::grid::Style::AppIcons
        } else {
            switcher::grid::Style::Thumbnails
        };
        let screen = screen::choose(&config.screen_choice)
            .map(|d| (d.bounds.w, d.bounds.h))
            .unwrap_or((1440.0, 900.0));
        let items: Vec<switcher::grid::Item> = rows
            .iter()
            .map(|row| switcher::grid::Item {
                size: row.frame.map(|f| (f.w, f.h)),
                windowless: row.windowless,
            })
            .collect();
        let layout = switcher::grid::layout(
            style,
            &items,
            screen,
            config.searching || !query.is_empty(),
            config.scale,
        );
        self.grid_size = (layout.width, layout.height);
        layout
    }

    pub fn restore(&self) -> Result<(), String> {
        let Some(app) = self.previous.as_ref() else {
            return Ok(());
        };
        if let Some(window) = &self.previous_window
            && !app.isTerminated()
        {
            // The window may have been raised by a hover or preview; put the original back.
            perform(window.as_CFTypeRef(), "AXRaise");
        }
        activate(app, None)
    }

    pub fn target_name(&self) -> String {
        self.previous
            .as_ref()
            .and_then(|a| a.localizedName())
            .map(|n| n.to_string())
            .unwrap_or_default()
    }

    pub fn paste_in_place(&self) -> Result<(), String> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err("Copied. Enable Accessibility access to paste automatically.".into());
        }
        let target = self
            .previous
            .as_ref()
            .filter(|a| !a.isTerminated())
            .ok_or("The previous application is unavailable.")?;
        let pid = target.processIdentifier();
        use core_graphics::{
            event::{CGEvent, CGEventFlags},
            event_source::{CGEventSource, CGEventSourceStateID},
        };
        let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
            .map_err(|_| "Couldn't create a paste event.")?;
        let down = CGEvent::new_keyboard_event(source.clone(), 9, true)
            .map_err(|_| "Couldn't create a paste event.")?;
        let up = CGEvent::new_keyboard_event(source, 9, false)
            .map_err(|_| "Couldn't create a paste event.")?;
        down.set_flags(CGEventFlags::CGEventFlagCommand);
        up.set_flags(CGEventFlags::CGEventFlagCommand);
        std::thread::sleep(std::time::Duration::from_millis(50));
        down.post_to_pid(pid);
        up.post_to_pid(pid);
        Ok(())
    }

    pub fn paste_previous(&self) -> Result<(), String> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err("Copied. Enable Accessibility access to paste automatically.".into());
        }
        let target = self
            .previous
            .as_ref()
            .ok_or("Copied. The previous application is unavailable.")?;
        let pid = target.processIdentifier();
        activate(
            target,
            Some(Box::new(move || {
                use core_graphics::{
                    event::{CGEvent, CGEventFlags},
                    event_source::{CGEventSource, CGEventSourceStateID},
                };
                // The target must also have made its window key before the keystroke lands.
                std::thread::sleep(std::time::Duration::from_millis(60));
                let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState) else {
                    return;
                };
                if let (Ok(down), Ok(up)) = (
                    CGEvent::new_keyboard_event(source.clone(), 9, true),
                    CGEvent::new_keyboard_event(source, 9, false),
                ) {
                    down.set_flags(CGEventFlags::CGEventFlagCommand);
                    up.set_flags(CGEventFlags::CGEventFlagCommand);
                    // To the target itself, not to whichever window is key: the second click of a
                    // double click lands on the fading shelf, and that nonactivating panel takes
                    // the keyboard again, so a ⌘V through the HID stream pasted into the shelf.
                    down.post_to_pid(pid);
                    up.post_to_pid(pid);
                }
            })),
        )
    }

    pub fn windows(&mut self, query: &str, config: &Config) -> Value {
        if !unsafe { AXIsProcessTrusted() } {
            self.windows.clear();
            self.listed = 0;
            self.order.clear();
            let grid = self.grid(&[], query, config);
            return super::catalog_grid(
                vec![],
                "Allow Dashflow in Accessibility Settings to list and switch windows. Then refresh.",
                -1,
                &grid,
            );
        }
        autoreleasepool(|_| {
            let spaces = spaces::snapshot();
            let owned = spaces
                .as_ref()
                .map(spaces::windows_by_owner)
                .unwrap_or_default();
            let mut running = HashSet::new();
            let apps = NSWorkspace::sharedWorkspace().runningApplications();
            let old = std::mem::take(&mut self.windows);
            let mut rows: Vec<(Row, f64)> = Vec::new();
            for app in apps.iter() {
                let pid = app.processIdentifier();
                if pid == std::process::id() as i32
                    || app.activationPolicy() != NSApplicationActivationPolicy::Regular
                {
                    continue;
                }
                running.insert(pid);
                let owner = application_element(pid);
                // An unresponsive app must not stall the whole switcher indefinitely.
                unsafe {
                    AXUIElementSetMessagingTimeout(owner.as_CFTypeRef(), 0.05);
                }
                let Some(windows) = attribute(owner.as_CFTypeRef(), "AXWindows")
                    .and_then(|v| v.downcast::<CFArray>())
                else {
                    continue;
                };
                let app_name = app
                    .localizedName()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let bundle = app
                    .bundleIdentifier()
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                self.icons.entry(pid).or_insert_with(|| {
                    app.bundleURL()
                        .and_then(|u| u.path())
                        .map(|p| {
                            super::images::app_icon_sized(std::path::Path::new(&p.to_string()), 384)
                        })
                        .unwrap_or_default()
                });
                let mut elements: Vec<CFType> = windows
                    .iter()
                    .map(|element| unsafe { CFType::wrap_under_get_rule(*element) })
                    .filter(|element| {
                        string_attribute(element.as_CFTypeRef(), "AXRole") == "AXWindow"
                    })
                    .collect();
                // AXWindows lists only the current Space; WindowServer names the rest.
                if let Some(all) = owned.by_owner.get(&pid) {
                    let listed: HashSet<u32> = elements
                        .iter()
                        .filter_map(|element| spaces::window_id(element.as_CFTypeRef()))
                        .collect();
                    let missing: HashSet<u32> = all
                        .iter()
                        .copied()
                        .filter(|wid| !listed.contains(wid))
                        .collect();
                    elements.extend(self.hidden.entry(pid).or_default().acquire(
                        pid,
                        owner.as_CFTypeRef(),
                        &missing,
                    ));
                }
                // Menu bar strips, HUDs and a fullscreen Space's black backdrop are AXWindows
                // too; keep only switch destinations.
                elements.retain(|element| {
                    let raw = element.as_CFTypeRef();
                    let (role, subrole, title) = (
                        string_attribute(raw, "AXRole"),
                        string_attribute(raw, "AXSubrole"),
                        string_attribute(raw, "AXTitle"),
                    );
                    let surface =
                        spaces::window_id(raw).and_then(|wid| owned.surfaces.get(&wid).copied());
                    spaces::admitted(
                        surface,
                        &spaces::Semantic {
                            role: &role,
                            subrole: &subrole,
                            title: &title,
                            main: bool_attribute(raw, "AXMain"),
                            fullscreen: bool_attribute(raw, "AXFullScreen"),
                        },
                    )
                });
                if elements.is_empty() {
                    // Switchy lists an app without windows as one tile that launches it.
                    let id = format!("app:{pid}");
                    rows.push((
                        Row {
                            id: id.clone(),
                            title: app_name.clone(),
                            app: app_name.clone(),
                            pid,
                            bundle: bundle.clone(),
                            minimized: false,
                            hidden: app.isHidden(),
                            fullscreen: false,
                            windowless: true,
                            tabbed: false,
                            focus_rank: 0,
                            creation: 0,
                            space_ids: vec![],
                            space_index: 0,
                            all_spaces: false,
                            frame: None,
                            wid: 0,
                        },
                        0.0,
                    ));
                    self.windows.insert(
                        id,
                        Window {
                            element: owner,
                            app: app.clone(),
                            bundle,
                            wid: 0,
                            windowless: true,
                            tabbed: false,
                        },
                    );
                    continue;
                }
                let hashes: Vec<usize> = elements
                    .iter()
                    .map(|element| tracking::hash(element.as_CFTypeRef()))
                    .collect();
                let rankings = tracking::rank(pid, &hashes);
                let first = rows.len();
                for (element, ranking) in elements.into_iter().zip(rankings) {
                    // AXWindows is an array of AXUIElements; the snapshot owns each handle
                    // until the next refresh.
                    let raw = element.as_CFTypeRef();
                    let title = string_attribute(raw, "AXTitle");
                    let id = old
                        .iter()
                        .find(|(_, w)| w.app.processIdentifier() == pid && w.element == element)
                        .map(|(id, _)| id.clone())
                        .unwrap_or_else(|| {
                            self.sequence += 1;
                            format!("window:{pid}:{}", self.sequence)
                        });
                    let title = if title.is_empty() {
                        app_name.clone()
                    } else {
                        title
                    };
                    let wid = spaces::window_id(raw);
                    let space_ids: Vec<u64> = match (&spaces, wid) {
                        (Some(spaces), Some(wid)) => spaces.of_window(wid).to_vec(),
                        _ => vec![],
                    };
                    let space_index = space_ids
                        .iter()
                        .filter_map(|id| spaces.as_ref().and_then(|s| s.index_of(*id)))
                        .min()
                        .unwrap_or(0);
                    rows.push((
                        Row {
                            id: id.clone(),
                            title: title.clone(),
                            app: app_name.clone(),
                            pid,
                            bundle: bundle.clone(),
                            minimized: bool_attribute(raw, "AXMinimized"),
                            hidden: app.isHidden(),
                            fullscreen: bool_attribute(raw, "AXFullScreen"),
                            windowless: false,
                            tabbed: false,
                            focus_rank: 0,
                            creation: ranking.creation,
                            all_spaces: space_ids.len() > 1,
                            space_ids,
                            space_index,
                            frame: screen::element_frame(raw),
                            wid: wid.unwrap_or(0),
                        },
                        ranking.focus,
                    ));
                    self.windows.insert(
                        id,
                        Window {
                            element,
                            app: app.clone(),
                            bundle: bundle.clone(),
                            wid: wid.unwrap_or(0),
                            windowless: false,
                            tabbed: false,
                        },
                    );
                }
                // Accessibility lists every tab of a native tab group as its own window. The
                // background tabs are the visible-looking windows that sit on no Space while a
                // sibling with the identical frame does; this stands in for Switchy's
                // `TabGroupResolver`.
                if spaces.is_some() {
                    let same = |a: &screen::Rect, b: &screen::Rect| {
                        (a.x - b.x).abs() < 1.0
                            && (a.y - b.y).abs() < 1.0
                            && (a.w - b.w).abs() < 1.0
                            && (a.h - b.h).abs() < 1.0
                    };
                    let placed: Vec<screen::Rect> = rows[first..]
                        .iter()
                        .filter(|(r, _)| !r.space_ids.is_empty())
                        .filter_map(|(r, _)| r.frame)
                        .collect();
                    for (row, _) in &mut rows[first..] {
                        if !row.minimized
                            && !row.hidden
                            && row.space_ids.is_empty()
                            && row
                                .frame
                                .is_some_and(|f| placed.iter().any(|p| same(&f, p)))
                        {
                            row.tabbed = true;
                            if let Some(window) = self.windows.get_mut(&row.id) {
                                window.tabbed = true;
                            }
                        }
                    }
                }
            }
            self.hidden.retain(|pid, _| running.contains(pid));
            // Rank across every app, most recently focused first.
            rows.sort_by(|a, b| b.1.total_cmp(&a.1));
            let screen = config
                .screens_current
                .then(|| screen::choose(&config.screen_choice))
                .flatten()
                .map(|display| filter::Screen {
                    spaces: spaces
                        .as_ref()
                        // With one display entry the displays share their Spaces, so membership
                        // cannot tell them apart and the frame decides.
                        .filter(|s| s.displays.len() > 1)
                        .map(|s| s.spaces_of_display(&display.uuid))
                        .filter(|ids| !ids.is_empty()),
                    bounds: display.bounds,
                });
            let cx = filter::Context {
                frontmost: tracking::frontmost(),
                visible: spaces.as_ref().map(spaces::Spaces::visible),
                screen,
            };
            let rows: Vec<Row> = rows
                .into_iter()
                .enumerate()
                .map(|(rank, (mut row, _))| {
                    row.focus_rank = rank;
                    row
                })
                .filter(|row| filter::shows(row, config, &cx))
                .collect();
            let entries = switcher::arrange(rows, query, config);
            let pick = switcher::initial_pick(&entries, config, cx.frontmost != 0);
            self.listed = entries.len();
            self.order = entries.iter().map(|row| row.wid).collect();
            self.previews
                .request(entries.iter().map(|row| row.wid).collect());
            let grid = self.grid(&entries, query, config);
            super::catalog_grid(
                entries
                    .into_iter()
                    .zip(grid.tiles.iter())
                    .map(|(row, tile)| {
                        Value::record(vec![
                            Value::str(&row.id),
                            Value::str(&row.title),
                            Value::str(&row.app),
                            Value::str(
                                self.icons
                                    .get(&row.pid)
                                    .map(String::as_str)
                                    .unwrap_or("symbol:sf/macwindow"),
                            ),
                            Value::str(&if row.windowless {
                                String::new()
                            } else {
                                self.previews.image(row.wid)
                            }),
                            Value::str(&row.label(config)),
                            Value::str(&if config.status_icons {
                                row.status()
                            } else {
                                String::new()
                            }),
                            Value::str(&if config.space_labels {
                                row.space_label()
                            } else {
                                String::new()
                            }),
                            Value::Number(tile.width),
                            Value::Number(tile.thumb_width),
                            Value::Number(tile.thumb_height),
                        ])
                    })
                    .collect(),
                if super::previews::Previews::allowed() {
                    ""
                } else {
                    "Allow Screen Recording in System Settings for window previews."
                },
                pick,
                &grid,
            )
        })
    }

    pub fn activate_window(&self, id: &str, follow: &str) -> Result<(), String> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err("Enable Accessibility access, then refresh.".into());
        }
        let window = self
            .windows
            .get(id)
            .ok_or("This window is no longer available. Refresh the results.")?;
        if window.app.isTerminated() {
            return Err("This window has closed. Refresh the results.".into());
        }
        if window.windowless {
            actions::launch(&window.app)?;
            return activate(&window.app, None);
        }
        let element = window.element.as_CFTypeRef();
        // The display of the window focused before this one, read before anything changes focus.
        let active = if follow == "differentScreen" {
            screen::active_display()
        } else {
            None
        };
        if bool_attribute(element, "AXMinimized") && !set_bool(element, "AXMinimized", false) {
            return Err("Couldn't restore this minimized window.".into());
        }
        if !perform(element, "AXRaise") {
            return Err(
                "This window couldn't be raised. It may have closed; refresh and try again.".into(),
            );
        }
        tracking::note_focused(window.app.processIdentifier(), element);
        let result = activate(&window.app, None);
        if result.is_ok() {
            screen::follow_focus(follow, element, active);
        }
        result
    }

    /// Switchy's `previewFocusedWindow`: shows the selected window full size over itself, and
    /// captures it plus two neighbors on each side so stepping the selection finds a frame ready.
    /// An empty id or `on == false` hides the panel and starts the idle eviction.
    pub fn preview(&self, id: &str, on: bool) -> Result<(), String> {
        let shown = on
            .then(|| self.windows.get(id))
            .flatten()
            .filter(|window| window.wid != 0 && !window.windowless && !window.app.isTerminated());
        let Some(window) = shown else {
            hide_preview();
            return Ok(());
        };
        let Some(frame) = screen::element_frame(window.element.as_CFTypeRef()) else {
            hide_preview();
            return Ok(());
        };
        let at = self.order.iter().position(|wid| *wid == window.wid);
        let neighbors: Vec<u32> = at
            .map(|at| {
                let from = at.saturating_sub(2);
                let to = (at + 3).min(self.order.len());
                self.order[from..to]
                    .iter()
                    .copied()
                    .filter(|wid| *wid != window.wid)
                    .collect()
            })
            .unwrap_or_default();
        super::previews::request_full(window.wid, &neighbors);
        switcher::preview::show(window.wid, frame);
        Ok(())
    }

    /// Switchy's in-panel actions on the highlighted window: `close`, `minimize`, `fullscreen`,
    /// `quit` and `hide`.
    pub fn window_action(&self, action: &str, id: &str) -> Result<(), String> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err("Enable Accessibility access, then refresh.".into());
        }
        let window = self
            .windows
            .get(id)
            .ok_or("This window is no longer available. Refresh the results.")?;
        if window.app.isTerminated() {
            return Err("This window has closed. Refresh the results.".into());
        }
        let pid = window.app.processIdentifier();
        let element = window.element.as_CFTypeRef();
        match action {
            "quit" => actions::quit(pid, &window.bundle),
            "hide" => actions::toggle_hidden(pid),
            "closeOrQuit" if window.windowless => actions::quit(pid, &window.bundle),
            "closeOrQuit" => actions::close(element),
            _ if window.windowless => Err("This app has no window to change.".into()),
            "close" => actions::close(element),
            "minimize" if window.tabbed => Err("A tab can't be minimized on its own.".into()),
            "minimize" => actions::toggle_minimized(element),
            "fullscreen" => actions::toggle_fullscreen(element),
            _ => Err("Unknown window action.".into()),
        }
    }
}

/// Hides the preview panel and lets the full-size frames expire once the switcher stays closed.
fn hide_preview() {
    switcher::preview::hide();
    super::previews::idle();
}
