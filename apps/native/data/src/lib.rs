//! Rust data and native-service boundary for the Contract interface.

#[cfg(target_os = "macos")]
mod awake;
#[cfg(target_os = "macos")]
mod backup;
mod catalog;
#[cfg(target_os = "macos")]
mod characters;
#[cfg(target_os = "macos")]
mod clipboard;
mod clock;
#[cfg(target_os = "macos")]
mod cloud_sync;
#[cfg(target_os = "macos")]
mod code;
#[cfg(target_os = "macos")]
mod colors;
#[cfg(target_os = "macos")]
mod excluded_apps;
#[cfg(target_os = "macos")]
mod files;
#[cfg(target_os = "macos")]
mod guides;
#[cfg(target_os = "macos")]
mod icloud_settings;
#[cfg(target_os = "macos")]
mod images;
#[cfg(target_os = "macos")]
mod keycast;
mod keychain;
#[cfg(target_os = "macos")]
mod keygate;
mod license;
#[cfg(target_os = "macos")]
mod links;
mod local;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod notes;
#[cfg(target_os = "macos")]
mod ocr;
#[cfg(target_os = "macos")]
mod panel_options;
#[cfg(target_os = "macos")]
mod permissions;
#[cfg(target_os = "macos")]
mod placement;
mod polar;
#[cfg(target_os = "macos")]
mod previews;
mod raycast;
mod settings;
mod settings_file;
#[cfg(target_os = "macos")]
mod surface;
#[cfg(target_os = "macos")]
mod switcher;
#[cfg(target_os = "macos")]
mod system;
#[cfg(target_os = "macos")]
mod tools;
#[cfg(target_os = "macos")]
mod trackpad;
mod updates;
#[cfg(target_os = "macos")]
mod web;

use exact_runner::{Answer, DataError, DataSource, Outcome, Request, Store, Value};

#[derive(Default)]
pub struct Dashflow {
    apps: Option<Vec<catalog::App>>,
    #[cfg(target_os = "macos")]
    tools: tools::Tools,
    revision: f64,
    #[cfg(target_os = "macos")]
    native: macos::Desktop,
    #[cfg(target_os = "macos")]
    clipboard: clipboard::Clipboard,
    /// Where native observers announce topics a resource watches (`switcher.frontmost`).
    announce: exact_runner::Native,
    license_loaded: bool,
}

fn text(args: &[Value], index: usize) -> Result<&str, DataError> {
    args.get(index)
        .and_then(Value::as_str)
        .ok_or_else(|| DataError::BadArguments(format!("argument {index} must be text")))
}

fn reply(result: Result<(), String>) -> Value {
    Value::record(vec![
        Value::Bool(result.is_ok()),
        Value::str(&result.err().unwrap_or_default()),
    ])
}

/// A portable storage operation; its outcome arrives in `parse`.
fn storage(op: &str, args: serde_json::Value) -> Answer {
    let payload = serde_json::json!({ "version": 1, "op": op, "args": args });
    Answer::Later(Request::storage(
        serde_json::to_vec(&payload).unwrap_or_default(),
    ))
}

/// Asks for the native path behind a picked `doc:/` handle.
fn realpath(doc: &str) -> Answer {
    storage("fs.realpath", serde_json::json!({ "path": doc }))
}

/// The value a storage operation answered, or its error.
fn stored(outcome: Outcome) -> Result<serde_json::Value, String> {
    match outcome {
        Outcome::Storage(bytes) => {
            let json: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|_| "The file could not be opened.".to_string())?;
            let error = json.get("error");
            match error.and_then(|e| e.as_str().or_else(|| e.get("message")?.as_str())) {
                Some(message) => Err(message.to_string()),
                None if error.is_some_and(|e| !e.is_null()) => {
                    Err("The file could not be opened.".to_string())
                }
                None => Ok(json),
            }
        }
        Outcome::Failed { message, .. } => Err(message),
        _ => Err("The file could not be opened.".to_string()),
    }
}

/// `ok` and a message shown either way.
fn told(result: Result<String, String>) -> Value {
    let ok = result.is_ok();
    let message = result.unwrap_or_else(|e| e);
    Value::record(vec![Value::Bool(ok), Value::str(&message)])
}

fn catalog_value(entries: Vec<Value>, notice: &str) -> Value {
    Value::record(vec![Value::list(entries), Value::str(notice)])
}

/// The launcher and window catalog: entries, a notice and the index the window switcher selects
/// first (`-1` leaves the default of the second tile).
/// Launcher entries leave the window tile geometry at zero.
fn catalog_pick(entries: Vec<Value>, notice: &str, pick: i64) -> Value {
    let entries = entries
        .into_iter()
        .map(|entry| match entry {
            Value::Record(fields) => {
                let mut fields = fields.to_vec();
                fields.resize(11, Value::Number(0.0));
                Value::record(fields)
            }
            other => other,
        })
        .collect();
    Value::record(vec![
        Value::list(entries),
        Value::str(notice),
        Value::Number(pick as f64),
        Value::Number(0.0),
        Value::Number(0.0),
        Value::Number(0.0),
        Value::Number(0.0),
        Value::Number(0.0),
    ])
}

/// The window catalog with AltTab's grid geometry: tile height, icon and label size, and the
/// tile area inside the panel padding.
#[cfg(target_os = "macos")]
fn catalog_grid(
    entries: Vec<Value>,
    notice: &str,
    pick: i64,
    grid: &switcher::grid::Layout,
) -> Value {
    Value::record(vec![
        Value::list(entries),
        Value::str(notice),
        Value::Number(pick as f64),
        Value::Number(grid.tile_height),
        Value::Number(grid.icon),
        Value::Number(grid.font),
        Value::Number(grid.grid_width),
        Value::Number(grid.grid_height),
    ])
}

impl DataSource for Dashflow {
    fn grants(&self) -> &str {
        static GRANTS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            // `doc:/` covers the files picked for a backup or a Raycast export.
            let mut grants = "device.global-shortcuts\ndevice.cloudkit\ndevice.icloud-kv\nfs.read doc:/\nfs.write doc:/".to_string();
            for grant in license::grants() {
                grants.push('\n');
                grants.push_str(&grant);
            }
            grants
        });
        &GRANTS
    }

    fn native(&self) -> Option<exact_runner::Native> {
        Some(self.announce.clone())
    }

    fn configure_secrets(
        &mut self,
        secrets: std::sync::Arc<dyn exact_runner::SharedSecrets>,
    ) -> Result<(), DataError> {
        keychain::configure(secrets);
        Ok(())
    }

    // Everything is answered in `answer`, by the running app. The build never asks this type: it
    // would call `answer` too and compile this Mac's data into the app (see `apple/build.rs`).
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::Unavailable(format!(
            "{source} needs the running desktop"
        )))
    }

    fn answer(
        &mut self,
        store: &mut Store,
        source: &str,
        args: &[Value],
    ) -> Result<Answer, DataError> {
        if !std::mem::replace(&mut self.license_loaded, true) {
            license::load(store);
        }
        #[cfg(target_os = "macos")]
        {
            static KEYGATE: std::sync::Once = std::sync::Once::new();
            KEYGATE.call_once(keygate::install);
        }
        #[cfg(target_os = "macos")]
        if source == "keyboardVisualizer" {
            store.observe_topic(license::TOPIC);
            return keycast::status(args).map(Answer::Now);
        }
        #[cfg(target_os = "macos")]
        if source == "previewKeyboardVisualizer" {
            keycast::preview();
            return Ok(Answer::Now(reply(Ok(()))));
        }
        #[cfg(target_os = "macos")]
        if source == "trackpadControls" {
            store.observe_topic(license::TOPIC);
            store.observe_topic(trackpad::TOPIC);
            return trackpad::status(&self.announce, args).map(Answer::Now);
        }
        #[cfg(target_os = "macos")]
        match source {
            "keepAwakeStatus" => {
                store.observe_topic(awake::TOPIC);
                let lid = matches!(args.first(), Some(Value::Bool(true)));
                return Ok(Answer::Now(awake::status(&self.announce, lid)));
            }
            "startKeepAwake" => {
                let Some(Value::Number(minutes)) = args.first() else {
                    return Err(DataError::BadArguments("Expected minutes.".into()));
                };
                return Ok(Answer::Now(reply(awake::start(*minutes))));
            }
            "stopKeepAwake" => {
                awake::stop();
                return Ok(Answer::Now(reply(Ok(()))));
            }
            "lightMenuBarItem" => {
                surface::light_menu_bar_item(matches!(args.first(), Some(Value::Bool(true))));
                return Ok(Answer::Now(reply(Ok(()))));
            }
            "quitDashflow" => {
                // After the reply: ending the app inside it would leave the caller waiting.
                dispatch2::DispatchQueue::main().exec_async(|| {
                    if let Some(main) = objc2::MainThreadMarker::new() {
                        objc2_app_kit::NSApplication::sharedApplication(main).terminate(None);
                    }
                });
                return Ok(Answer::Now(reply(Ok(()))));
            }
            "switcherSession" => return switcher::session::status(args).map(Answer::Now),
            "switcherSetup" => {
                switcher::tracking::start();
                switcher::hotkey::apply(text(args, 0)?);
                return Ok(Answer::Now(reply(Ok(()))));
            }
            "switcherWindowAction" => {
                // Runs on the data thread; AppKit parts are queued to the main queue after the reply.
                return Ok(Answer::Now(reply(
                    self.native.window_action(text(args, 0)?, text(args, 1)?),
                )));
            }
            "switcherPreview" => {
                // The selected window shown full size over itself; hidden for an empty id.
                let on = matches!(args.get(1), Some(Value::Bool(true)));
                return Ok(Answer::Now(reply(self.native.preview(text(args, 0)?, on))));
            }
            "switcherIgnored" => {
                let items: Vec<String> = match args.first() {
                    Some(Value::List(items)) => items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect(),
                    _ => return Err(DataError::BadArguments("Expected exceptions.".into())),
                };
                let exceptions = switcher::exceptions::parse(&items);
                // Asked again when the frontmost app changes, not on a timer.
                store.observe_topic(switcher::actions::FRONTMOST_TOPIC);
                switcher::actions::watch_frontmost(self.announce.clone());
                return Ok(Answer::Now(Value::Bool(
                    switcher::actions::shortcut_ignored(&exceptions),
                )));
            }
            "launcherStatus" => {
                // Shows, drags and click-outside resignations announce this topic.
                store.observe_topic(placement::TOPIC);
                placement::watch(self.announce.clone());
                return Ok(Answer::Now(placement::status()));
            }
            "releaseKeys" => {
                keygate::release_soon();
                return Ok(Answer::Now(reply(Ok(()))));
            }
            "fadeOutSurface" => {
                let seconds = match args.first() {
                    Some(Value::Number(n)) if n.is_finite() => *n,
                    _ => return Err(DataError::BadArguments("Expected a duration.".into())),
                };
                surface::fade_out(seconds);
                return Ok(Answer::Now(reply(Ok(()))));
            }
            "dismissClipboard" => {
                let options =
                    panel_options::PanelOptions::read(args.first().ok_or_else(|| {
                        DataError::BadArguments("Expected SurfaceOptions.".into())
                    })?)
                    .map_err(DataError::BadArguments)?;
                surface::dismiss_clipboard(options);
                return Ok(Answer::Now(reply(Ok(()))));
            }
            _ => {}
        }
        #[cfg(target_os = "macos")]
        if let Some(value) = self.tools.answer(source, args, &mut self.native)? {
            return Ok(Answer::Now(value));
        }
        let value = match source {
            "catalog" | "launcherCatalog" => {
                let mode = text(args, 0)?;
                let query = text(args, 1)?;
                if mode == "apps" {
                    let revision = args
                        .get(2)
                        .and_then(|v| {
                            if let Value::Number(n) = v {
                                Some(*n)
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();
                    if self.apps.is_none() || revision != self.revision {
                        self.apps = Some(catalog::discover());
                        self.revision = revision;
                    }
                    let mut entries =
                        catalog::search(self.apps.as_deref().unwrap_or_default(), query);
                    #[cfg(target_os = "macos")]
                    if source == "launcherCatalog" {
                        entries.extend(self.tools.commands(
                            query,
                            args.get(3).ok_or_else(|| {
                                DataError::BadArguments("Missing tool configuration.".into())
                            })?,
                        )?);
                    }
                    catalog_pick(entries, "", -1)
                } else {
                    #[cfg(target_os = "macos")]
                    {
                        let config =
                            switcher::Config::read(args.get(4)).map_err(DataError::BadArguments)?;
                        self.native.windows(query, &config)
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        catalog_pick(vec![], "Window switching requires macOS.", -1)
                    }
                }
            }
            "activateEntry" => {
                let id = text(args, 0)?;
                // Switchy's cursorFollowFocus: never, always or differentScreen.
                #[cfg(target_os = "macos")]
                let follow = text(args, 1)?;
                #[cfg(target_os = "macos")]
                {
                    let result = if let Some(app) = self
                        .apps
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .find(|a| a.id == id)
                    {
                        macos::open_app(&app.path)
                    } else {
                        self.native.activate_window(id, follow)
                    };
                    reply(result)
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = id;
                    reply(Err("Requires macOS.".into()))
                }
            }
            "rememberTarget" => {
                #[cfg(target_os = "macos")]
                self.native.remember();
                #[cfg(target_os = "macos")]
                let name = self.native.target_name();
                #[cfg(not(target_os = "macos"))]
                let name = String::new();
                Value::record(vec![Value::Bool(true), Value::str(""), Value::str(&name)])
            }
            "presentSurface" | "resizeSurface" => {
                #[cfg(target_os = "macos")]
                {
                    let mode =
                        surface::Mode::parse(text(args, 0)?).map_err(DataError::BadArguments)?;
                    let mut options =
                        panel_options::PanelOptions::read(args.get(1).ok_or_else(|| {
                            DataError::BadArguments("Missing SurfaceOptions".into())
                        })?)
                        .map_err(DataError::BadArguments)?;
                    if source == "resizeSurface" {
                        options.animate = false;
                        options.resize = true;
                    }
                    let (count, grid, searching, display) = if mode.is_switcher() {
                        let config =
                            switcher::Config::read(args.get(2)).map_err(DataError::BadArguments)?;
                        let query = args.get(3).and_then(Value::as_str).unwrap_or_default();
                        self.native.windows(query, &config);
                        // Chosen here, off the main thread, from CoreGraphics; surface.rs maps it
                        // to an NSScreen on the main thread.
                        let display = switcher::screen::choose(&config.screen_choice).map(|d| d.id);
                        (
                            self.native.window_count(),
                            self.native.grid_size(),
                            config.searching || !query.is_empty(),
                            display,
                        )
                    } else {
                        let query = args.get(3).and_then(Value::as_str).unwrap_or_default();
                        (0, (0.0, 0.0), !query.is_empty(), None)
                    };
                    reply(surface::show(
                        mode, options, count, grid, searching, display,
                    ))
                }
                #[cfg(not(target_os = "macos"))]
                {
                    reply(Ok(()))
                }
            }
            #[cfg(target_os = "macos")]
            "clipboardHistory" => {
                // Link cards fill in after their metadata fetch announces this topic.
                store.observe_topic(links::TOPIC);
                // Image and PDF text arrives from a background batch that announces this topic.
                store.observe_topic(ocr::TOPIC);
                // Clips fetched from iCloud arrive from the sync worker, which announces this topic.
                store.observe_topic(cloud_sync::TOPIC);
                // Unlocking shows older clips, searches stored text and starts the text extraction of
                // the images and PDFs that waited; locking ends all three.
                store.observe_topic(license::TOPIC);
                match self.clipboard.history(
                    text(args, 0)?,
                    text(args, 1)?,
                    text(args, 2)?,
                    text(args, 3)?,
                    clipboard::Privacy {
                        confidential: !matches!(args.get(4), Some(Value::Bool(false))),
                        transient: !matches!(args.get(5), Some(Value::Bool(false))),
                        previews: !matches!(args.get(6), Some(Value::Bool(false))),
                    },
                    &self.announce,
                ) {
                    Ok(snapshot) => snapshot,
                    Err(error) => Value::record(vec![
                        Value::list(vec![]),
                        Value::str(&error),
                        Value::Bool(false),
                        Value::Bool(false),
                    ]),
                }
            }
            #[cfg(target_os = "macos")]
            "clipboardWork" => {
                // The clipboard module's switch: off stops the background text extraction, on resumes it.
                ocr::set_enabled(matches!(args.first(), Some(Value::Bool(true))));
                reply(Ok(()))
            }
            #[cfg(target_os = "macos")]
            "icloudWork" => {
                // The sync switch: on starts the CKSyncEngine, off stops it and keeps its state. So does
                // the end of the Pro Features; `ok` says whether sync is on after both.
                store.observe_topic(license::TOPIC);
                let on = matches!(args.first(), Some(Value::Bool(true)));
                let on = cloud_sync::configure(on, text(args, 1)?, &self.announce);
                Value::record(vec![Value::Bool(on), Value::str("")])
            }
            #[cfg(target_os = "macos")]
            "icloudSettings" => {
                // Remote changes of the key-value store announce this topic.
                store.observe_topic(icloud_settings::TOPIC);
                store.observe_topic(license::TOPIC);
                icloud_settings::answer(&self.announce)
            }
            #[cfg(target_os = "macos")]
            "pushSettings" => reply(icloud_settings::push(text(args, 0)?)),
            #[cfg(target_os = "macos")]
            "fetchICloud" => {
                cloud_sync::fetch_now();
                reply(Ok(()))
            }
            #[cfg(target_os = "macos")]
            "syncICloud" => {
                icloud_settings::sync_now(&self.announce);
                reply(Ok(()))
            }
            "settingsFile" => {
                // The watcher announces edits made on disk.
                store.observe_topic(settings_file::TOPIC);
                settings_file::answer(
                    &self.announce,
                    matches!(args.first(), Some(Value::Bool(true))),
                )
            }
            "writeSettingsFile" => reply(settings_file::write(
                &self.announce,
                text(args, 0)?,
                matches!(args.get(1), Some(Value::Bool(true))),
            )),
            #[cfg(target_os = "macos")]
            "revealSettingsFile" => reply(system::reveal(&settings_file::location())),
            #[cfg(target_os = "macos")]
            "icloudStatus" => {
                store.observe_topic(cloud_sync::STATUS_TOPIC);
                cloud_sync::status()
            }
            // Each starts a storage chain that `parse` finishes. Saving creates the picked file
            // first, so its native path resolves.
            #[cfg(target_os = "macos")]
            "exportBackup" => {
                return Ok(storage(
                    "fs.writeFile",
                    serde_json::json!({ "path": text(args, 0)?, "text": "" }),
                ));
            }
            #[cfg(target_os = "macos")]
            "inspectBackup" | "importBackup" | "inspectRaycast" | "importRaycast" => {
                return Ok(realpath(text(args, 0)?));
            }
            #[cfg(target_os = "macos")]
            "clipboardBoards" => {
                store.observe_topic(cloud_sync::TOPIC);
                self.clipboard.boards().unwrap_or_else(|_| {
                    Value::record(vec![Value::list(vec![]), Value::Bool(false)])
                })
            }
            #[cfg(target_os = "macos")]
            "addBoard" => reply(self.clipboard.add_board(text(args, 0)?)),
            #[cfg(target_os = "macos")]
            "restoreBoards" => reply(self.clipboard.restore_boards()),
            #[cfg(target_os = "macos")]
            "togglePin" => reply(self.clipboard.toggle_pin(text(args, 0)?, text(args, 1)?)),
            #[cfg(target_os = "macos")]
            "renameBoard" => reply(self.clipboard.rename_board(text(args, 0)?, text(args, 1)?)),
            #[cfg(target_os = "macos")]
            "deleteBoard" => reply(self.clipboard.delete_board(text(args, 0)?)),
            #[cfg(target_os = "macos")]
            "boardColor" => reply(self.clipboard.board_color(text(args, 0)?, text(args, 1)?)),
            #[cfg(target_os = "macos")]
            "inspectClip" => self
                .clipboard
                .inspect(text(args, 0)?)
                .unwrap_or_else(|_| Value::record(vec![Value::list(vec![]), Value::list(vec![])])),
            #[cfg(target_os = "macos")]
            "excludedApplications" => excluded_apps::list(text(args, 0)?),
            #[cfg(target_os = "macos")]
            "pickedApplication" => {
                // The open panel announces this topic when the person chooses an app.
                store.observe_topic(excluded_apps::TOPIC);
                excluded_apps::picked()
            }
            #[cfg(target_os = "macos")]
            "chooseApplication" => {
                let purpose = excluded_apps::Purpose::parse(text(args, 0)?)
                    .ok_or_else(|| DataError::BadArguments("Unknown purpose".into()))?;
                excluded_apps::choose(&self.announce, purpose);
                reply(Ok(()))
            }
            #[cfg(target_os = "macos")]
            "purgeApps" => match self.clipboard.purge_apps(text(args, 0)?) {
                Ok(removed) => Value::record(vec![Value::Number(removed as f64), Value::str("")]),
                Err(error) => Value::record(vec![Value::Number(0.0), Value::str(&error)]),
            },
            #[cfg(target_os = "macos")]
            "accessibilityDenied" => Value::Bool(!permissions::accessibility_trusted()),
            #[cfg(target_os = "macos")]
            "pasteboardChange" => Value::Number(clipboard::change_count() as f64),
            #[cfg(target_os = "macos")]
            "requestAccessibility" => reply(permissions::request_accessibility()),
            #[cfg(target_os = "macos")]
            "deleteClip" => reply(self.clipboard.delete(text(args, 0)?)),
            #[cfg(target_os = "macos")]
            "copyClip" => reply(self.clipboard.copy(text(args, 0)?)),
            #[cfg(target_os = "macos")]
            "pasteClip" => reply(
                self.clipboard
                    .copy(text(args, 0)?)
                    .and_then(|_| self.native.paste_previous()),
            ),
            "licenseStatus" => license::status(&self.announce),
            "activateLicense" => return Ok(license::activate(text(args, 0)?)),
            "checkLicense" => {
                return Ok(license::check(matches!(
                    args.first(),
                    Some(Value::Bool(true))
                )));
            }
            "licenseNoticeShown" => {
                license::notice_shown(store);
                reply(Ok(()))
            }
            "removeLicense" => return Ok(license::remove()),
            "releaseLicense" => {
                return Ok(license::release(matches!(
                    args.first(),
                    Some(Value::Bool(true))
                )));
            }
            "licenseReminderClosed" => {
                license::reminder_closed(store);
                reply(Ok(()))
            }
            "updateState" => {
                store.observe_topic(updates::TOPIC);
                updates::status(&self.announce)
            }
            "updateAction" => reply(updates::act(&self.announce, text(args, 0)?)),
            "openPolar" => reply(license::open(text(args, 0)?)),
            "restoreTarget" => {
                #[cfg(target_os = "macos")]
                let result = self.native.restore();
                #[cfg(not(target_os = "macos"))]
                let result = Ok(());
                reply(result)
            }
            "accessibilitySettings" => {
                #[cfg(target_os = "macos")]
                let result = macos::open_url(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                );
                #[cfg(not(target_os = "macos"))]
                let result = Err("Requires macOS.".into());
                reply(result)
            }
            #[cfg(target_os = "macos")]
            "screenRecordingSettings" => reply(macos::open_url(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
            )),
            #[cfg(target_os = "macos")]
            "trackpadSettings" => reply(trackpad::open_settings()),
            _ => return Err(DataError::UnknownSource(source.into())),
        };
        Ok(Answer::Now(value))
    }
    fn parse(
        &mut self,
        store: &mut Store,
        source: &str,
        args: &[Value],
        outcome: Outcome,
    ) -> Result<Answer, DataError> {
        // Polar's answers; every other outcome is a storage operation's.
        match source {
            "activateLicense" => return Ok(license::activated(store, &self.announce, outcome)),
            "checkLicense" => return Ok(license::checked(store, &self.announce, outcome)),
            "removeLicense" => return Ok(license::removed(store, &self.announce, outcome)),
            "releaseLicense" => return Ok(license::released(store, outcome)),
            _ => {}
        }
        #[cfg(target_os = "macos")]
        {
            let value = match stored(outcome) {
                // The picked file exists now; resolve it.
                Ok(serde_json::Value::String(path)) => self.finish(source, args, &path)?,
                Ok(_) if source == "exportBackup" => return Ok(realpath(text(args, 0)?)),
                Ok(_) => refused(source, "The file could not be opened."),
                Err(message) => refused(source, &message),
            };
            Ok(Answer::Now(value))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (args, outcome);
            Err(DataError::UnknownSource(source.into()))
        }
    }
}

/// What a file source answers when it could not run.
#[cfg(target_os = "macos")]
fn refused(source: &str, message: &str) -> Value {
    match source {
        "importBackup" | "importRaycast" => settings::failed(message),
        "inspectBackup" => inspected(Err(message.to_string())),
        _ => told(Err(message.to_string())),
    }
}

/// The `BackupContents` record: ok, message, the four parts present, then their counts.
#[cfg(target_os = "macos")]
fn inspected(result: Result<backup::Contents, String>) -> Value {
    let (ok, message, contents) = match result {
        Ok(contents) => (true, String::new(), contents),
        Err(message) => (false, message, backup::Contents::default()),
    };
    let parts = &contents.parts;
    Value::record(vec![
        Value::Bool(ok),
        Value::str(&message),
        Value::Bool(parts.settings),
        Value::Bool(parts.clipboard),
        Value::Bool(parts.notes),
        Value::Bool(parts.learning),
        Value::Number(contents.clips as f64),
        Value::Number(contents.notes as f64),
        Value::Number(contents.learning as f64),
    ])
}

#[cfg(target_os = "macos")]
impl Dashflow {
    /// The native half of a file source, once its `doc:/` handle resolved to `path`.
    fn finish(&mut self, source: &str, args: &[Value], path: &str) -> Result<Value, DataError> {
        let file = std::path::Path::new(path);
        let stores = |notes: &str| backup::Stores {
            clipboard: clipboard::directory(),
            notes: notes::folder(notes),
            learning: local::directory(),
        };
        Ok(match source {
            // exportBackup(doc, parts, settings payload, notes folder)
            "exportBackup" => told(backup::export(
                &stores(text(args, 3)?),
                &backup::Parts::from_list(text(args, 1)?),
                &settings::Settings::from_payload(text(args, 2)?),
                file,
            )),
            "inspectBackup" => inspected(backup::contents(file)),
            // importBackup(doc, parts, notes folder, clip retention)
            "importBackup" => match backup::import(
                &stores(text(args, 2)?),
                file,
                &backup::Parts::from_list(text(args, 1)?),
                text(args, 3)?,
            ) {
                Ok(imported) => {
                    self.announce.changed(cloud_sync::TOPIC);
                    let message = imported.message();
                    imported.settings.unwrap_or_default().loaded(true, &message)
                }
                Err(message) => settings::failed(&message),
            },
            "inspectRaycast" => told(match std::fs::read(file) {
                Ok(bytes) if raycast::is_export(&bytes) => Ok(String::new()),
                Ok(_) => Err(raycast::Error::NotExport.message().to_string()),
                Err(e) => Err(e.to_string()),
            }),
            // importRaycast(doc, passphrase, selection, clip retention)
            "importRaycast" => {
                let (selection, retention) = (text(args, 2)?, text(args, 3)?);
                let imported =
                    raycast::open(file, text(args, 1).unwrap_or_default()).and_then(|import| {
                        let import = import.select(&raycast::Selection::from_list(selection));
                        let added = clipboard::import_raycast(
                            &clipboard::directory(),
                            &import.clips,
                            retention,
                        )?;
                        Ok((import, added))
                    });
                match imported {
                    Ok((import, added)) => {
                        if added > 0 {
                            self.announce.changed(cloud_sync::TOPIC);
                        }
                        import.settings.loaded(true, &import.message(added))
                    }
                    Err(message) => settings::failed(&message),
                }
            }
            _ => return Err(DataError::UnknownSource(source.into())),
        })
    }
}
