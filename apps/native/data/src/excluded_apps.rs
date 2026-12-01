//! Excluded Applications: the rows Settings shows for the excluded bundle identifiers, and the
//! macOS open panel that adds one. The Contract owns the list (`excludedApps`, comma separated);
//! a chosen app arrives through `picked` after the panel announces `TOPIC`.
use block2::RcBlock;
use exact_runner::{Native, Value};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSModalResponseOK, NSOpenPanel, NSWorkspace};
use objc2_foundation::{NSArray, NSBundle, NSString, NSURL, ns_string};
use objc2_uniform_type_identifiers::UTTypeApplicationBundle;
use std::sync::Mutex;

pub const TOPIC: &str = "clipboard.excludedPicked";

/// The last app the panel chose, numbered so the Contract adds each choice once.
static PICKED: Mutex<(u64, String)> = Mutex::new((0, String::new()));

/// The bundle identifiers in the stored list, in order, without blanks or repeats.
pub fn bundles(excluded: &str) -> Vec<&str> {
    let mut seen = Vec::new();
    for bundle in excluded.split([',', '\n']).map(str::trim) {
        if !bundle.is_empty() && !seen.contains(&bundle) {
            seen.push(bundle);
        }
    }
    seen
}

/// One `ExcludedApp` record per bundle identifier: the id, the installed app's name and icon,
/// and whether this Mac has it. An app missing here keeps its row, named by its identifier.
pub fn list(excluded: &str) -> Value {
    let workspace = NSWorkspace::sharedWorkspace();
    Value::list(
        bundles(excluded)
            .into_iter()
            .map(|bundle| {
                let path = workspace
                    .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))
                    .and_then(|url| url.path())
                    .map(|path| std::path::PathBuf::from(path.to_string()));
                let name = path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|stem| stem.to_string_lossy().into_owned());
                Value::record(vec![
                    Value::str(bundle),
                    Value::str(name.as_deref().unwrap_or(bundle)),
                    Value::str(
                        &path
                            .as_deref()
                            .map(super::images::app_icon)
                            .unwrap_or_default(),
                    ),
                    Value::Bool(path.is_some()),
                ])
            })
            .collect(),
    )
}

/// The `PickedApp` record: the choice's number (0 before any) and its bundle identifier.
pub fn picked() -> Value {
    let picked = PICKED.lock().unwrap_or_else(|e| e.into_inner());
    Value::record(vec![Value::Number(picked.0 as f64), Value::str(&picked.1)])
}

/// Opens the open panel in /Applications, as a sheet on the Settings window when it is key.
/// Commands answer off the main thread, so the panel opens on the main queue.
pub fn choose(native: &Native) {
    let native = native.clone();
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(main) = MainThreadMarker::new() {
            present(main, native);
        }
    });
}

fn present(main: MainThreadMarker, native: Native) {
    let panel = NSOpenPanel::openPanel(main);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setTreatsFilePackagesAsDirectories(false);
    // SAFETY: A framework constant, valid for the life of the process.
    let application = unsafe { UTTypeApplicationBundle };
    panel.setAllowedContentTypes(&NSArray::from_slice(&[application]));
    panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(ns_string!("/Applications"))));
    panel.setPrompt(Some(ns_string!("Exclude")));
    panel.setMessage(Some(ns_string!(
        "Choose an app whose copies Dashflow should never record."
    )));
    let chosen = panel.clone();
    let done = RcBlock::new(move |response| {
        if response != NSModalResponseOK {
            return;
        }
        let Some(bundle) = chosen
            .URL()
            .and_then(|url| NSBundle::bundleWithURL(&url))
            .and_then(|bundle| bundle.bundleIdentifier())
        else {
            return;
        };
        {
            let mut picked = PICKED.lock().unwrap_or_else(|e| e.into_inner());
            picked.0 += 1;
            picked.1 = bundle.to_string();
        }
        native.changed(TOPIC);
    });
    match NSApplication::sharedApplication(main).keyWindow() {
        Some(window) => panel.beginSheetModalForWindow_completionHandler(&window, &done),
        None => panel.beginWithCompletionHandler(&done),
    }
}
