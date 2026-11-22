//! Rust data and native-service boundary for the Contract interface.

mod catalog;
#[cfg(target_os = "macos")]
mod characters;
#[cfg(target_os = "macos")]
mod clipboard;
#[cfg(target_os = "macos")]
mod cloud_sync;
#[cfg(target_os = "macos")]
mod code;
#[cfg(target_os = "macos")]
mod colors;
#[cfg(target_os = "macos")]
mod files;
#[cfg(target_os = "macos")]
mod icloud_settings;
#[cfg(target_os = "macos")]
mod images;
#[cfg(target_os = "macos")]
mod keycast;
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
mod previews;
#[cfg(target_os = "macos")]
mod surface;
#[cfg(target_os = "macos")]
mod switcher;
#[cfg(target_os = "macos")]
mod system;
#[cfg(target_os = "macos")]
mod tools;
#[cfg(target_os = "macos")]
mod web;

use exact_runner::{Answer, DataError, DataSource, Store, Value};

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

fn catalog_value(entries: Vec<Value>, notice: &str) -> Value {
    Value::record(vec![Value::list(entries), Value::str(notice)])
}

/// The launcher and window catalog: entries, a notice and the index the window switcher selects
/// first (`-1` leaves the default of the second tile).
fn catalog_pick(entries: Vec<Value>, notice: &str, pick: i64) -> Value {
    Value::record(vec![
        Value::list(entries),
        Value::str(notice),
        Value::Number(pick as f64),
    ])
}

impl DataSource for Dashflow {
    fn grants(&self) -> &str {
        "device.global-shortcuts\ndevice.icloud"
    }

    fn native(&self) -> Option<exact_runner::Native> {
        Some(self.announce.clone())
    }

    // Baking must never enumerate the developer's machine or activate another app.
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
        #[cfg(target_os = "macos")]
        if source == "keyboardVisualizer" {
            return keycast::status(args).map(Answer::Now);
        }
        #[cfg(target_os = "macos")]
        if source == "previewKeyboardVisualizer" {
            keycast::preview();
            return Ok(Answer::Now(reply(Ok(()))));
        }
        #[cfg(target_os = "macos")]
        match source {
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
            "fadeOutPalette" => {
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
            "presentPalette" | "resizePalette" => {
                #[cfg(target_os = "macos")]
                {
                    let mode = text(args, 0)?;
                    let mut options =
                        panel_options::PanelOptions::read(args.get(1).ok_or_else(|| {
                            DataError::BadArguments("Missing SurfaceOptions".into())
                        })?)
                        .map_err(DataError::BadArguments)?;
                    if source == "resizePalette" {
                        options.animate = false;
                        options.resize = true;
                    }
                    let (count, display) = if mode.starts_with("windows") {
                        let config =
                            switcher::Config::read(args.get(2)).map_err(DataError::BadArguments)?;
                        let query = args.get(3).and_then(Value::as_str).unwrap_or_default();
                        let count = if mode == "windows" {
                            0
                        } else {
                            self.native.windows(query, &config);
                            self.native.window_count()
                        };
                        // Chosen here, off the main thread, from CoreGraphics; surface.rs maps it
                        // to an NSScreen on the main thread.
                        let display = switcher::screen::choose(&config.screen_choice).map(|d| d.id);
                        (count, display)
                    } else {
                        (0, None)
                    };
                    reply(surface::show(mode, options, count, display))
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
                match self.clipboard.history(
                    text(args, 0)?,
                    text(args, 1)?,
                    text(args, 2)?,
                    text(args, 3)?,
                    &self.announce,
                ) {
                    Ok(entries) => Value::record(vec![entries, Value::str("")]),
                    Err(error) => Value::record(vec![Value::list(vec![]), Value::str(&error)]),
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
                // The sync switch: on starts the CKSyncEngine, off stops it and keeps its state.
                let on = matches!(args.first(), Some(Value::Bool(true)));
                cloud_sync::configure(on, text(args, 1)?, &self.announce);
                reply(Ok(()))
            }
            #[cfg(target_os = "macos")]
            "icloudSettings" => {
                // Remote changes of the key-value store announce this topic.
                store.observe_topic(icloud_settings::TOPIC);
                icloud_settings::answer(&self.announce)
            }
            #[cfg(target_os = "macos")]
            "pushSettings" => reply(icloud_settings::push(text(args, 0)?)),
            #[cfg(target_os = "macos")]
            "syncICloud" => {
                icloud_settings::sync_now(&self.announce);
                reply(Ok(()))
            }
            #[cfg(target_os = "macos")]
            "icloudStatus" => {
                store.observe_topic(cloud_sync::STATUS_TOPIC);
                cloud_sync::status()
            }
            #[cfg(target_os = "macos")]
            "clipboardBoards" => {
                store.observe_topic(cloud_sync::TOPIC);
                self.clipboard
                    .boards()
                    .unwrap_or_else(|_| Value::list(vec![]))
            }
            #[cfg(target_os = "macos")]
            "addBoard" => reply(self.clipboard.add_board(text(args, 0)?)),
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
            "purgeApps" => match self.clipboard.purge_apps(text(args, 0)?) {
                Ok(removed) => Value::record(vec![Value::Number(removed as f64), Value::str("")]),
                Err(error) => Value::record(vec![Value::Number(0.0), Value::str(&error)]),
            },
            #[cfg(target_os = "macos")]
            "accessibilityDenied" => Value::Bool(!permissions::accessibility_trusted()),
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
            _ => return Err(DataError::UnknownSource(source.into())),
        };
        Ok(Answer::Now(value))
    }
}
