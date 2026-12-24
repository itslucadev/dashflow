//! Native settings discovery and explicitly enumerated system commands. No shell interpolation.
use super::local;
use exact_runner::Value;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString, NSWorkspace};
use objc2_foundation::{NSArray, NSBundle, NSFileManager, NSLocale, NSString, NSURL};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
#[derive(Default)]
pub struct Settings {
    panes: Option<Vec<Pane>>,
}
struct Pane {
    id: String,
    title: String,
    /// What a search looks through: the names in every language this Mac reads, and the id.
    terms: String,
    path: PathBuf,
}
fn bundle_name(info: &plist::Dictionary) -> Option<&str> {
    info.get("CFBundleDisplayName")
        .or_else(|| info.get("CFBundleName"))
        .and_then(plist::Value::as_string)
}
/// A pane's names, as Tinycast reads them: the preferred language first, English last. Many panes
/// keep an internal name in Info.plist and the shown one only in this table. `base` is the name in
/// Info.plist, which is the English one where the table has none.
fn localized_names(pane: &Path, base: &str) -> Vec<String> {
    let table = plist::Value::from_file(pane.join("Contents/Resources/InfoPlist.loctable")).ok();
    let Some(table) = table.as_ref().and_then(plist::Value::as_dictionary) else {
        return vec![base.into()];
    };
    // English leads, because macOS answers with the first one when it knows no better.
    let available = NSArray::from_retained_slice(
        &std::iter::once("en")
            .chain(table.keys().map(String::as_str).filter(|k| *k != "en"))
            .map(NSString::from_str)
            .collect::<Vec<_>>(),
    );
    let mut names = Vec::new();
    for language in NSLocale::preferredLanguages()
        .iter()
        .chain([NSString::from_str("en")])
    {
        let name = NSBundle::preferredLocalizationsFromArray_forPreferences(
            &available,
            Some(&NSArray::from_retained_slice(&[language])),
        )
        .firstObject()
        .and_then(|l| table.get(&l.to_string()))
        .and_then(plist::Value::as_dictionary)
        .and_then(bundle_name)
        .unwrap_or(base);
        if !names.iter().any(|n| n == name) {
            names.push(name.into());
        }
    }
    names
}
impl Settings {
    pub fn search(&mut self, query: &str) -> Vec<Value> {
        if self.panes.is_none() {
            let mut panes = Vec::new();
            if let Ok(items) = std::fs::read_dir("/System/Library/ExtensionKit/Extensions") {
                for item in items.flatten() {
                    let path = item.path();
                    if path.extension().is_none_or(|e| e != "appex") {
                        continue;
                    }
                    let Ok(info) = plist::Value::from_file(path.join("Contents/Info.plist")) else {
                        continue;
                    };
                    let Some(d) = info.as_dictionary() else {
                        continue;
                    };
                    let valid = [
                        ("EXAppExtensionAttributes", "EXExtensionPointIdentifier"),
                        ("NSExtension", "NSExtensionPointIdentifier"),
                    ]
                    .iter()
                    .any(|(a, k)| {
                        d.get(a)
                            .and_then(plist::Value::as_dictionary)
                            .and_then(|v| v.get(k))
                            .and_then(plist::Value::as_string)
                            == Some("com.apple.Settings.extension.ui")
                    });
                    if !valid {
                        continue;
                    }
                    let Some(id) = d
                        .get("CFBundleIdentifier")
                        .and_then(plist::Value::as_string)
                    else {
                        continue;
                    };
                    let mut names = match id {
                        "com.apple.Battery-Settings.extension" => vec!["Battery".into()],
                        "com.apple.HeadphoneSettings" => vec!["Headphones".into()],
                        _ => localized_names(&path, bundle_name(d).unwrap_or(id)),
                    };
                    panes.push(Pane {
                        id: id.into(),
                        // "Wi\u{2011}Fi" is written with a hyphen nobody types.
                        terms: format!("{} {id}", names.join(" ")).replace('\u{2011}', "-"),
                        title: names.swap_remove(0),
                        path,
                    });
                }
            }
            panes.sort_by_key(|p| p.title.to_lowercase());
            self.panes = Some(panes);
        }
        self.panes
            .as_ref()
            .unwrap()
            .iter()
            .filter(|p| local::matches(&p.terms, query))
            .map(|p| {
                local::entry(
                    &format!("setting:{}", p.id),
                    &p.title,
                    "System Settings",
                    &super::images::app_icon(&p.path),
                    "",
                )
            })
            .collect()
    }
    pub fn open(&mut self, id: &str) -> Result<(), String> {
        if !self
            .panes
            .as_ref()
            .is_some_and(|v| v.iter().any(|p| p.id == id))
        {
            return Err("This settings pane is unavailable. Refresh the list.".into());
        }
        super::macos::open_url(&format!("x-apple.systempreferences:{id}"))
    }
}
pub fn copy(text: &str) -> Result<(), String> {
    let pb = NSPasteboard::generalPasteboard();
    pb.clearContents();
    pb.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString })
        .then_some(())
        .ok_or("Couldn't copy text.".into())
}
pub fn open(path: &Path, editor: &str) -> Result<(), String> {
    if !path.exists() {
        return Err("This file was moved or removed.".into());
    }
    if !editor.trim().is_empty() {
        let result = Command::new("/usr/bin/open")
            .args(["-a", editor])
            .arg(path)
            .status()
            .map_err(|e| e.to_string())?;
        return result
            .success()
            .then_some(())
            .ok_or_else(|| "The selected editor could not open this file.".into());
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace()
        .openURL(&url)
        .then_some(())
        .ok_or("macOS couldn't open this file.".into())
}
pub fn reveal(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("This file was moved or removed.".into());
    }
    let status = Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    status
        .success()
        .then_some(())
        .ok_or("Couldn't reveal this file.".into())
}
pub fn trash(path: &Path) -> Result<(), String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.to_string())
}
struct Action {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    confirm: bool,
}
const ACTIONS: &[Action] = &[
    Action {
        id: "lock-screen",
        title: "Lock Screen",
        icon: "lock",
        confirm: true,
    },
    Action {
        id: "sleep",
        title: "Sleep",
        icon: "moon.zzz",
        confirm: true,
    },
    Action {
        id: "sleep-displays",
        title: "Sleep Displays",
        icon: "display",
        confirm: true,
    },
    Action {
        id: "restart",
        title: "Restart",
        icon: "restart",
        confirm: true,
    },
    Action {
        id: "shut-down",
        title: "Shut Down",
        icon: "power",
        confirm: true,
    },
    Action {
        id: "log-out",
        title: "Log Out",
        icon: "rectangle.portrait.and.arrow.right",
        confirm: true,
    },
    Action {
        id: "show-screen-saver",
        title: "Start Screen Saver",
        icon: "sparkles.tv",
        confirm: false,
    },
    Action {
        id: "toggle-mute",
        title: "Toggle Mute",
        icon: "speaker.slash",
        confirm: false,
    },
    Action {
        id: "volume-up",
        title: "Volume Up",
        icon: "speaker.plus",
        confirm: false,
    },
    Action {
        id: "volume-down",
        title: "Volume Down",
        icon: "speaker.minus",
        confirm: false,
    },
    Action {
        id: "volume-0",
        title: "Set Volume to 0%",
        icon: "speaker.wave.2",
        confirm: false,
    },
    Action {
        id: "volume-25",
        title: "Set Volume to 25%",
        icon: "speaker.wave.2",
        confirm: false,
    },
    Action {
        id: "volume-50",
        title: "Set Volume to 50%",
        icon: "speaker.wave.2",
        confirm: false,
    },
    Action {
        id: "volume-75",
        title: "Set Volume to 75%",
        icon: "speaker.wave.2",
        confirm: false,
    },
    Action {
        id: "volume-100",
        title: "Set Volume to 100%",
        icon: "speaker.wave.2",
        confirm: false,
    },
    Action {
        id: "toggle-system-appearance",
        title: "Toggle System Appearance",
        icon: "circle.lefthalf.filled",
        confirm: false,
    },
    Action {
        id: "open-trash",
        title: "Open Trash",
        icon: "trash",
        confirm: false,
    },
    Action {
        id: "empty-trash",
        title: "Empty Trash",
        icon: "trash.fill",
        confirm: true,
    },
    Action {
        id: "eject-all-disks",
        title: "Eject All Disks",
        icon: "eject",
        confirm: true,
    },
    Action {
        id: "toggle-hidden-files",
        title: "Toggle Hidden Files",
        icon: "eye.slash",
        confirm: false,
    },
    Action {
        id: "unhide-all-hidden-apps",
        title: "Unhide All Hidden Apps",
        icon: "eye",
        confirm: false,
    },
    Action {
        id: "quit-all-apps",
        title: "Quit All Applications",
        icon: "xmark.app",
        confirm: true,
    },
];
pub fn actions(query: &str) -> Vec<Value> {
    ACTIONS
        .iter()
        .filter(|a| local::matches(a.title, query))
        .map(|a| {
            local::entry(
                &format!("action:{}", a.id),
                a.title,
                if a.confirm {
                    "Requires confirmation"
                } else {
                    "System Action"
                },
                &format!("symbol:sf/{}", a.icon),
                if a.confirm { "confirm" } else { "" },
            )
        })
        .collect()
}
fn script(source: &str) -> Result<(), String> {
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", source])
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}
pub fn run(id: &str, confirmed: bool) -> Result<(), String> {
    let a = ACTIONS
        .iter()
        .find(|a| a.id == id)
        .ok_or("Unknown system action.")?;
    if a.confirm && !confirmed {
        return Err("Confirm this action before running it.".into());
    }
    match id {
        "open-trash" => open(&local::home().join(".Trash"), ""),
        "show-screen-saver" => open(
            Path::new("/System/Library/CoreServices/ScreenSaverEngine.app"),
            "",
        ),
        "sleep" | "sleep-displays" => {
            let status = Command::new("/usr/bin/pmset")
                .arg(if id == "sleep" {
                    "sleepnow"
                } else {
                    "displaysleepnow"
                })
                .status()
                .map_err(|e| e.to_string())?;
            status
                .success()
                .then_some(())
                .ok_or("macOS refused this power action.".into())
        }
        "lock-screen" => script(
            "tell application \"System Events\" to key code 12 using {control down, command down}",
        ),
        "restart" => script("tell application \"System Events\" to restart"),
        "shut-down" => script("tell application \"System Events\" to shut down"),
        "log-out" => script("tell application \"System Events\" to log out"),
        "toggle-mute" => script(
            "set m to output muted of (get volume settings)\nset volume output muted (not m)",
        ),
        "volume-up" => script(
            "set v to output volume of (get volume settings)\nset volume output volume (v + 6)",
        ),
        "volume-down" => script(
            "set v to output volume of (get volume settings)\nset volume output volume (v - 6)",
        ),
        "volume-0" => script("set volume output volume 0"),
        "volume-25" => script("set volume output volume 25"),
        "volume-50" => script("set volume output volume 50"),
        "volume-75" => script("set volume output volume 75"),
        "volume-100" => script("set volume output volume 100"),
        "toggle-system-appearance" => script(
            "tell application \"System Events\" to tell appearance preferences to set dark mode to not dark mode",
        ),
        "empty-trash" => script("tell application \"Finder\" to empty trash"),
        "eject-all-disks" => {
            script("tell application \"Finder\" to eject (every disk whose ejectable is true)")
        }
        "toggle-hidden-files" => {
            let output = Command::new("/usr/bin/defaults")
                .args(["read", "com.apple.finder", "AppleShowAllFiles"])
                .output()
                .map_err(|e| e.to_string())?;
            let on = String::from_utf8_lossy(&output.stdout).trim() == "1";
            let status = Command::new("/usr/bin/defaults")
                .args([
                    "write",
                    "com.apple.finder",
                    "AppleShowAllFiles",
                    "-bool",
                    if on { "false" } else { "true" },
                ])
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("Couldn't change Finder preferences.".into());
            }
            script("tell application \"Finder\" to quit\ntell application \"Finder\" to activate")
        }
        "unhide-all-hidden-apps" => {
            for app in NSWorkspace::sharedWorkspace().runningApplications().iter() {
                app.unhide();
            }
            Ok(())
        }
        "quit-all-apps" => {
            let own = std::process::id() as i32;
            for app in NSWorkspace::sharedWorkspace().runningApplications().iter() {
                if app.processIdentifier() != own
                    && app.activationPolicy()
                        == objc2_app_kit::NSApplicationActivationPolicy::Regular
                    && app
                        .bundleIdentifier()
                        .is_none_or(|s| s.to_string() != "com.apple.finder")
                {
                    app.terminate();
                }
            }
            Ok(())
        }
        _ => Err("This action isn't supported on this Mac.".into()),
    }
}
