//! The settings file: every setting as JSON at `~/.config/dashflow/settings.json`, kept in step
//! both ways while "Sync settings file" is on (Tinycast's SettingsFileRepository).
//!
//! - Inbound: the `settingsFile` resource answers the file's valid values with a revision that grows
//!   with every answer. A watcher announces `TOPIC` when the file changes on disk, so an edit in an
//!   editor applies here. Writes this module made itself are not announced.
//! - Outbound: `writeSettingsFile` writes the current values, only when they differ from the file,
//!   atomically and into the target of a symlink (dotfile managers link the file). A file that does
//!   not parse is left alone, so a half-typed edit is never overwritten, unless it is replaced.
use super::settings::Settings;
use exact_runner::{Native, Value};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

/// Announced when the file changed on disk, so the resource answers again.
pub const TOPIC: &str = "settings.file";

/// How often the watcher looks at the file, and how long a change must hold before it applies, so
/// an editor's save in several steps applies once.
const POLL: Duration = Duration::from_millis(150);

struct State {
    /// Whether the watcher runs; it does while the switch is on.
    running: bool,
    /// Grows each time the watcher starts, so an old thread stops.
    generation: u64,
    revision: u64,
    /// The text this module last read or wrote; the watcher announces only other text.
    known: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State {
    running: false,
    generation: 0,
    revision: 0,
    known: None,
});

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn contents(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Starts or stops the watcher. Polling follows a symlink and survives the file being replaced,
/// removed and created again, which editors and dotfile managers all do.
fn watch(native: &Native, on: bool) {
    let generation = {
        let mut state = lock();
        if state.running == on {
            return;
        }
        state.running = on;
        state.generation += 1;
        state.generation
    };
    if !on {
        return;
    }
    let native = native.clone();
    std::thread::spawn(move || {
        let path = location();
        let mut pending: Option<Option<String>> = None;
        loop {
            std::thread::sleep(POLL);
            let now = contents(&path);
            let mut state = lock();
            if !state.running || state.generation != generation {
                return;
            }
            if now == state.known {
                pending = None;
            } else if pending.as_ref() == Some(&now) {
                // Unchanged for one more poll: settled.
                state.known = now;
                pending = None;
                drop(state);
                native.changed(TOPIC);
            } else {
                pending = Some(now);
            }
        }
    });
}

/// The `settingsFile(on)` resource: `revision`, `path` as shown, `exists`, and the file's valid
/// values as `LoadedSettings`. Off, it only says where the file is and whether it exists.
pub fn answer(native: &Native, on: bool) -> Value {
    let path = location();
    watch(native, on);
    let exists = path.exists();
    let (revision, loaded) = if on {
        let mut state = lock();
        state.revision += 1;
        state.known = contents(&path);
        let loaded = match read(&path) {
            Read::Missing => Settings::default().loaded(true, ""),
            Read::Broken(message) => super::settings::failed(&message),
            Read::Found(settings, rejected) if rejected.is_empty() => settings.loaded(true, ""),
            Read::Found(settings, rejected) => settings.loaded(
                true,
                &format!("Ignored unknown or invalid keys: {}.", rejected.join(", ")),
            ),
        };
        (state.revision, loaded)
    } else {
        (0, Settings::default().loaded(true, ""))
    };
    Value::record(vec![
        Value::Number(revision as f64),
        Value::str(&shown(&path)),
        Value::Bool(exists),
        loaded,
    ])
}

/// The `writeSettingsFile(payload, replace)` mutation. The payload starts with `f=<revision the
/// Contract adopted>`; an older one is dropped, so a stale value never overwrites an edit.
/// `replace` overwrites whatever is there, for "Replace". Creating the file announces `TOPIC`, so
/// the resource's `exists` follows.
pub fn write(native: &Native, payload: &str, replace: bool) -> Result<(), String> {
    let adopted = payload
        .lines()
        .find_map(|line| line.strip_prefix("f="))
        .and_then(|r| r.parse::<u64>().ok());
    let mut state = lock();
    if !replace && adopted != Some(state.revision) {
        return Ok(());
    }
    let path = location();
    let existed = path.exists();
    save(&path, &Settings::from_payload(payload), replace)?;
    // Our own write: the watcher stays quiet about it.
    state.known = contents(&path);
    drop(state);
    if !existed {
        native.changed(TOPIC);
    }
    Ok(())
}

/// What reading the file found.
#[derive(Debug, PartialEq)]
pub(crate) enum Read {
    Missing,
    /// It exists but can't be read or isn't a JSON object; the message says why.
    Broken(String),
    /// The valid settings and the keys that were ignored.
    Found(Settings, Vec<String>),
}

pub(crate) fn read(path: &Path) -> Read {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Read::Missing,
        Err(_) => return Read::Broken("The settings file can't be read.".into()),
    };
    parse(&text)
}

fn parse(text: &str) -> Read {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Read::Broken("The settings file isn't valid JSON.".into());
    };
    match Settings::from_json(&json) {
        Ok((settings, rejected)) => Read::Found(settings, rejected),
        Err(message) => Read::Broken(message),
    }
}

/// The file's text: pretty JSON with sorted keys and a trailing newline.
pub(crate) fn render(settings: &Settings) -> String {
    let mut text = serde_json::to_string_pretty(&settings.to_json()).unwrap_or_default();
    text.push('\n');
    text
}

/// Writes `settings` when the file differs. Returns whether it wrote. A broken file is kept unless
/// `replace` is set.
pub(crate) fn save(path: &Path, settings: &Settings, replace: bool) -> Result<bool, String> {
    // A symlink is written through, so the link itself survives, even one whose target is gone.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| match std::fs::read_link(path) {
        Ok(link) => path
            .parent()
            .map_or(link.clone(), |folder| folder.join(link)),
        Err(_) => path.to_path_buf(),
    });
    let text = render(settings);
    match std::fs::read_to_string(&target) {
        Ok(current) if current == text => return Ok(false),
        Ok(current) if !replace && matches!(parse(&current), Read::Broken(_)) => {
            return Err("The settings file isn't valid JSON, so it wasn't overwritten.".into());
        }
        _ => {}
    }
    let folder = target.parent().ok_or("The settings file has no folder.")?;
    std::fs::create_dir_all(folder).map_err(|_| "The settings folder can't be created.")?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("settings.json");
    let staging = folder.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&staging, &text)
        .and_then(|()| std::fs::rename(&staging, &target))
        .map_err(|_| {
            let _ = std::fs::remove_file(&staging);
            "The settings file can't be written.".to_string()
        })?;
    Ok(true)
}

/// The file under the isolated data directory in tests, else `~/.config/dashflow/settings.json`.
pub(crate) fn location() -> PathBuf {
    // An isolated or agent run keeps the file beside its other stores, never in the user's home.
    if std::env::var_os("DASHFLOW_DATA_DIR").is_some_and(|d| !d.is_empty())
        || std::env::var_os("EXACT_AGENT").is_some()
    {
        return super::local::directory().join("config/settings.json");
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".config/dashflow/settings.json")
}

/// `location()` with the home folder written as `~`.
pub(crate) fn shown(path: &Path) -> String {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Item;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dashflow-settings-file-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Settings compare by value, not by the order they were read in.
    fn found(read: Read) -> Option<(String, Vec<String>)> {
        match read {
            Read::Found(settings, rejected) => Some((render(&settings), rejected)),
            _ => None,
        }
    }

    const TONE_2: &str = "{\n  \"compactMode\": true,\n  \"tone\": 2\n}\n";

    fn valid(text: &str, rejected: &[&str]) -> Option<(String, Vec<String>)> {
        Some((
            text.to_string(),
            rejected.iter().map(|k| k.to_string()).collect(),
        ))
    }

    fn tone(value: f64) -> Settings {
        let mut settings = Settings::default();
        settings.set("tone", Item::Number(value));
        settings.set("compactMode", Item::Flag(true));
        settings
    }

    #[test]
    fn creates_missing_folders_and_reads_back() {
        let path = temp("create").join("nested/dashflow/settings.json");
        assert_eq!(save(&path, &tone(2.0), false), Ok(true));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), TONE_2);
        assert_eq!(found(read(&path)), valid(TONE_2, &[]));
    }

    #[test]
    fn unchanged_values_are_not_rewritten() {
        let path = temp("same").join("settings.json");
        assert_eq!(save(&path, &tone(2.0), false), Ok(true));
        assert_eq!(save(&path, &tone(2.0), false), Ok(false));
        assert_eq!(save(&path, &tone(3.0), false), Ok(true));
    }

    #[test]
    fn writes_into_the_target_of_a_symlink() {
        let dir = temp("link");
        let target = dir.join("dotfiles/settings.json");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "{}\n").unwrap();
        let link = dir.join("settings.json");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(save(&link, &tone(1.0), false), Ok(true));
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            found(read(&target)),
            valid("{\n  \"compactMode\": true,\n  \"tone\": 1\n}\n", &[])
        );
    }

    #[test]
    fn a_link_to_a_file_not_yet_there_is_kept() {
        let dir = temp("dangling");
        std::fs::create_dir_all(dir.join("dotfiles")).unwrap();
        let link = dir.join("settings.json");
        std::os::unix::fs::symlink("dotfiles/settings.json", &link).unwrap();
        assert_eq!(save(&link, &tone(2.0), false), Ok(true));
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("dotfiles/settings.json")).unwrap(),
            TONE_2
        );
    }

    #[test]
    fn a_broken_file_is_kept_unless_replaced() {
        let path = temp("broken").join("settings.json");
        std::fs::write(&path, "{\"tone\": ").unwrap();
        assert!(matches!(read(&path), Read::Broken(_)));
        assert!(save(&path, &tone(2.0), false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"tone\": ");
        assert_eq!(save(&path, &tone(2.0), true), Ok(true));
        assert_eq!(found(read(&path)), valid(TONE_2, &[]));
    }

    #[test]
    fn unknown_and_invalid_keys_are_reported() {
        let path = temp("keys").join("settings.json");
        std::fs::write(
            &path,
            "{\"tone\": 2, \"compactMode\": true, \"tone2\": 1, \"appearance\": \"neon\"}",
        )
        .unwrap();
        assert_eq!(found(read(&path)), valid(TONE_2, &["appearance", "tone2"]));
    }

    #[test]
    fn a_missing_file_is_missing() {
        assert_eq!(read(&temp("missing").join("settings.json")), Read::Missing);
    }
}
