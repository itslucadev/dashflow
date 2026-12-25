//! The settings Dashflow can carry between Macs: the iCloud key-value store, a `.dashflow` backup,
//! the `settings.json` mirror and a Raycast import all read and write these keys.
//!
//! The Contract owns the values (`state ... persist`), so every importer answers a `LoadedSettings`
//! record (`loaded`) and the Contract's `applyLoaded` sets the keys listed in `present`.
use exact_runner::Value;
use serde_json::{Map, Value as Json};

/// What a key may hold. Anything else is ignored (or reported, for a settings file).
pub(crate) enum Kind {
    Choice(&'static [&'static str]),
    Set(&'static [f64]),
    Range(f64, f64),
    Flag,
    /// A shortcut chord such as `Shift+Meta+V`; empty means none.
    Text,
    /// A free line such as a folder path or a comma list.
    Long,
}

const TRACKPAD_EDGE: &[&str] = &["media", "keyboard", "scrub", "off"];
const TRACKPAD_CORNER: &[&str] = &["off", "mute", "screenshot"];

/// The iCloud-synced keys, in the order of the `SyncedSettings` shape in `app.contract`: appearance,
/// clipboard privacy and how Trackpad Controls behaves. Shortcuts, module switches, paths, hidden apps and permissions stay on the Mac.
pub(crate) const KEYS: &[(&str, Kind)] = &[
    ("tone", Kind::Set(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0])),
    ("emojiColumns", Kind::Set(&[6.0, 7.0, 8.0, 9.0, 10.0])),
    ("animationsEnabled", Kind::Flag),
    ("compactMode", Kind::Flag),
    ("appearance", Kind::Choice(&["system", "light", "dark"])),
    ("launcherTheme", Kind::Choice(&["glass", "light", "dark"])),
    (
        "interfaceSize",
        Kind::Choice(&["standard", "large", "larger"]),
    ),
    ("clipShape", Kind::Choice(&["sharp", "soft", "round"])),
    ("clipMaterial", Kind::Choice(&["glass", "solid"])),
    (
        "clipLocation",
        Kind::Choice(&["bottom", "top", "left", "right", "center"]),
    ),
    ("clipMargin", Kind::Set(&[0.0, 12.0, 16.0, 24.0])),
    ("clipColumns", Kind::Set(&[1.0, 2.0])),
    (
        "clipMotion",
        Kind::Choice(&["spring", "glide", "zoom", "fade"]),
    ),
    (
        "clipPreset",
        Kind::Choice(&["custom", "focused", "default", "airy", "edge"]),
    ),
    ("cardSize", Kind::Choice(&["small", "medium", "large"])),
    ("clipWidth", Kind::Set(&[0.5, 0.75, 1.0])),
    ("clipPadding", Kind::Set(&[10.0, 14.0, 18.0, 24.0])),
    (
        "clipRetention",
        // Shortest first; `adoptSettings` in app.contract compares them in this order.
        Kind::Choice(&["day", "week", "month", "3months", "year"]),
    ),
    (
        "switcherStyle",
        Kind::Choice(&["titles", "thumbnails", "appIcons"]),
    ),
    (
        "switcherTitles",
        Kind::Choice(&["windowTitle", "appName", "appNameAndWindowTitle"]),
    ),
    (
        "switcherTruncation",
        Kind::Choice(&["end", "middle", "start"]),
    ),
    ("switcherTitleChars", Kind::Range(4.0, 100.0)),
    ("switcherStatusIcons", Kind::Flag),
    ("switcherSpaceLabels", Kind::Flag),
    ("keycastStyle", Kind::Choice(&["keycaps", "native", "pill"])),
    (
        "keycastBackground",
        Kind::Choice(&["white", "black", "glass"]),
    ),
    ("keycastScale", Kind::Range(12.0, 96.0)),
    ("keycastSeconds", Kind::Range(0.2, 10.0)),
    (
        "keycastPosition",
        Kind::Choice(&["left", "center", "right", "custom"]),
    ),
    ("clipShareVisible", Kind::Flag),
    ("linkPreviews", Kind::Flag),
    ("ignoreConfidential", Kind::Flag),
    ("ignoreTransient", Kind::Flag),
    ("excludedApps", Kind::Long),
    ("trackpadSwapped", Kind::Flag),
    (
        "trackpadWidth",
        Kind::Choice(&["narrow", "standard", "wide"]),
    ),
    (
        "trackpadHaptics",
        Kind::Choice(&["off", "light", "medium", "strong"]),
    ),
    ("trackpadFine", Kind::Flag),
    ("trackpadBottomQuarter", Kind::Flag),
    (
        "trackpadHoldKey",
        Kind::Choice(&["none", "fn", "control", "option", "command", "shift"]),
    ),
    ("trackpadTop", Kind::Choice(TRACKPAD_EDGE)),
    ("trackpadBottom", Kind::Choice(TRACKPAD_EDGE)),
    ("trackpadTopLeft", Kind::Choice(TRACKPAD_CORNER)),
    ("trackpadTopRight", Kind::Choice(TRACKPAD_CORNER)),
    ("trackpadBottomLeft", Kind::Choice(TRACKPAD_CORNER)),
    ("trackpadBottomRight", Kind::Choice(TRACKPAD_CORNER)),
    ("trackpadMiddleClick", Kind::Flag),
    ("trackpadExternal", Kind::Flag),
];

/// The keys a backup and the settings file carry beyond the synced ones: shortcuts, module
/// switches and this Mac's other preferences. Never an enable switch for iCloud or the file, and no
/// machine state such as the keystroke overlay's position. Same order as the tail of the `LoadedSettings` shape.
pub(crate) const LOCAL_KEYS: &[(&str, Kind)] = &[
    ("launcherKeys", Kind::Text),
    ("switcherKeys", Kind::Text),
    ("switcherKeys2", Kind::Text),
    ("clipboardKeys", Kind::Text),
    ("emojiKeys", Kind::Text),
    ("launcherEnabled", Kind::Flag),
    ("switcherEnabled", Kind::Flag),
    ("clipboardEnabled", Kind::Flag),
    ("filesEnabled", Kind::Flag),
    ("notesEnabled", Kind::Flag),
    ("charactersEnabled", Kind::Flag),
    ("systemSettingsEnabled", Kind::Flag),
    ("systemActionsEnabled", Kind::Flag),
    ("showMenuBar", Kind::Flag),
    ("followCursor", Kind::Flag),
    ("launcherDraggable", Kind::Flag),
    ("emojiAlias", Kind::Text),
    ("notesFolder", Kind::Long),
    ("fileRoots", Kind::Long),
    ("fileExclusions", Kind::Long),
    ("fileEditor", Kind::Long),
    (
        "switcherOrder",
        Kind::Choice(&[
            "recentlyFocused",
            "recentlyCreated",
            "alphabetical",
            "space",
        ]),
    ),
    ("switcherHidden", Kind::Choice(&["show", "hide", "end"])),
    ("switcherMinimized", Kind::Choice(&["show", "hide", "end"])),
    ("switcherFullscreen", Kind::Choice(&["show", "hide"])),
    ("switcherWindowless", Kind::Choice(&["show", "hide", "end"])),
    (
        "switcherApps",
        Kind::Choice(&["all", "active", "nonActive"]),
    ),
    (
        "switcherSpaces",
        Kind::Choice(&["all", "visible", "nonVisible"]),
    ),
    ("switcherScreens", Kind::Choice(&["all", "current"])),
    (
        "switcherOrder2",
        Kind::Choice(&[
            "recentlyFocused",
            "recentlyCreated",
            "alphabetical",
            "space",
        ]),
    ),
    ("switcherHidden2", Kind::Choice(&["show", "hide", "end"])),
    ("switcherMinimized2", Kind::Choice(&["show", "hide", "end"])),
    ("switcherFullscreen2", Kind::Choice(&["show", "hide"])),
    (
        "switcherWindowless2",
        Kind::Choice(&["show", "hide", "end"]),
    ),
    (
        "switcherApps2",
        Kind::Choice(&["all", "active", "nonActive"]),
    ),
    (
        "switcherSpaces2",
        Kind::Choice(&["all", "visible", "nonVisible"]),
    ),
    ("switcherScreens2", Kind::Choice(&["all", "current"])),
    ("switcherOnePerApp", Kind::Flag),
    ("switcherSeparateTabs", Kind::Flag),
    (
        "switcherScreen",
        Kind::Choice(&["active", "mouse", "menubar"]),
    ),
    ("switcherDelay", Kind::Range(0.0, 500.0)),
    ("switcherFadeOut", Kind::Flag),
    (
        "switcherCursorFollow",
        Kind::Choice(&["never", "always", "differentScreen"]),
    ),
    ("switcherVimKeys", Kind::Flag),
    ("switcherMouseHover", Kind::Flag),
    ("switcherPreview", Kind::Flag),
    (
        "keycastMode",
        Kind::Choice(&["shortcuts", "modified", "all"]),
    ),
    ("keycastMouse", Kind::Flag),
    ("keycastModifiers", Kind::Flag),
    ("keycastLetters", Kind::Flag),
    ("keycastNavigation", Kind::Flag),
    ("keycastFunctions", Kind::Flag),
    ("keycastKeys", Kind::Text),
    ("keycastLargerKeys", Kind::Text),
    ("keycastSmallerKeys", Kind::Text),
    ("keycastStyleKeys", Kind::Text),
    ("keycastBackgroundKeys", Kind::Text),
    ("keycastModeKeys", Kind::Text),
    ("keycastPlaceKeys", Kind::Text),
    ("compactShortcuts", Kind::Long),
    ("trackpadEnabled", Kind::Flag),
    ("trackpadPausedApps", Kind::Long),
];

/// Launch at login: applied through the login-item service, not stored state.
pub(crate) const LOGIN: &str = "login";
pub(crate) const FAVORITES: &str = "favorites";

/// A parsed value of a key.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Item {
    Text(String),
    Number(f64),
    Flag(bool),
}

impl Kind {
    /// The value if it is one this key accepts.
    pub(crate) fn valid(&self, item: Item) -> Option<Item> {
        let ok = match (self, &item) {
            (Kind::Choice(allowed), Item::Text(text)) => allowed.contains(&text.as_str()),
            (Kind::Text, Item::Text(text)) => text.chars().count() <= 64 && !text.contains('\n'),
            (Kind::Long, Item::Text(text)) => text.chars().count() <= 4096 && !text.contains('\n'),
            (Kind::Set(allowed), Item::Number(n)) => allowed.iter().any(|a| same(*a, *n)),
            (Kind::Range(low, high), Item::Number(n)) => {
                n.is_finite() && (*low..=*high).contains(n)
            }
            (Kind::Flag, Item::Flag(_)) => true,
            _ => false,
        };
        ok.then_some(item)
    }

    /// What the shape carries for a key that is not present.
    pub(crate) fn placeholder(&self) -> Value {
        match self {
            Kind::Choice(_) | Kind::Text | Kind::Long => Value::str(""),
            Kind::Set(_) | Kind::Range(..) => Value::Number(0.0),
            Kind::Flag => Value::Bool(false),
        }
    }

    /// A value as the Contract writes it into a payload line (`key=value`).
    pub(crate) fn parse(&self, text: &str) -> Option<Item> {
        let item = match self {
            Kind::Choice(_) | Kind::Text | Kind::Long => Item::Text(text.to_string()),
            Kind::Set(_) | Kind::Range(..) => Item::Number(text.parse().ok()?),
            Kind::Flag => Item::Flag(match text {
                "true" | "1" => true,
                "false" | "0" => false,
                _ => return None,
            }),
        };
        self.valid(item)
    }

    pub(crate) fn read_json(&self, value: &Json) -> Option<Item> {
        let item = match value {
            Json::String(text) => Item::Text(text.clone()),
            Json::Number(n) => Item::Number(n.as_f64()?),
            Json::Bool(flag) => Item::Flag(*flag),
            _ => return None,
        };
        self.valid(item)
    }
}

/// The keys that hold a shortcut; a result sentence counts them apart from the other settings.
pub(crate) const SHORTCUT_KEYS: &[&str] = &[
    "launcherKeys",
    "switcherKeys",
    "switcherKeys2",
    "clipboardKeys",
    "emojiKeys",
    "keycastKeys",
    "keycastLargerKeys",
    "keycastSmallerKeys",
    "keycastStyleKeys",
    "keycastBackgroundKeys",
    "keycastModeKeys",
    "keycastPlaceKeys",
];

/// "1 clip", "2 clips".
pub(crate) fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "a", "a and b", "a, b and c".
pub(crate) fn listed(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub(crate) fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Keys renamed since earlier backups and settings files: (old, new).
const RENAMED: &[(&str, &str)] = &[("paletteDraggable", "launcherDraggable")];

/// The current name of `key`, which may be one an earlier version wrote.
fn current(key: &str) -> &str {
    RENAMED
        .iter()
        .find(|(old, _)| *old == key)
        .map_or(key, |(_, new)| new)
}

fn kind(key: &str) -> Option<&'static Kind> {
    KEYS.iter()
        .chain(LOCAL_KEYS)
        .find(|(name, _)| *name == key)
        .map(|(_, kind)| kind)
}

/// A complete set of settings, as a backup, the settings file or an importer holds them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Settings {
    pub values: Vec<(&'static str, Item)>,
    pub favorites: Option<Vec<String>>,
    pub login: Option<bool>,
}

impl Settings {
    pub(crate) fn set(&mut self, key: &str, item: Item) {
        let Some((name, kind)) = KEYS.iter().chain(LOCAL_KEYS).find(|(name, _)| *name == key)
        else {
            return;
        };
        let Some(item) = kind.valid(item) else {
            return;
        };
        self.values.retain(|(existing, _)| existing != name);
        self.values.push((name, item));
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Item> {
        self.values
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, item)| item)
    }

    /// Tinycast's "Applied 4 settings, 2 shortcuts and 1 favorite.", or nothing when empty.
    pub(crate) fn applied(&self) -> Option<String> {
        let shortcuts = self
            .values
            .iter()
            .filter(|(key, _)| SHORTCUT_KEYS.contains(key))
            .count();
        let settings = self.values.len() - shortcuts + usize::from(self.login.is_some());
        let favorites = self.favorites.as_ref().map_or(0, Vec::len);
        let mut parts = Vec::new();
        if settings > 0 {
            parts.push(counted(settings, "setting", "settings"));
        }
        if shortcuts > 0 {
            parts.push(counted(shortcuts, "shortcut", "shortcuts"));
        }
        if favorites > 0 {
            parts.push(counted(favorites, "favorite", "favorites"));
        }
        (!parts.is_empty()).then(|| format!("Applied {}.", listed(&parts)))
    }

    /// How many values this carries, favorites and login included.
    pub(crate) fn count(&self) -> usize {
        self.values.len()
            + usize::from(self.favorites.is_some())
            + usize::from(self.login.is_some())
    }

    /// The Contract's payload: `key=value` lines for every known key, plus `favorites=` with tab
    /// separated ids and `login=`. Unknown and invalid lines are skipped.
    pub(crate) fn from_payload(payload: &str) -> Self {
        let mut settings = Settings::default();
        for line in payload.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = current(key);
            if key == FAVORITES {
                settings.favorites = Some(
                    value
                        .split('\t')
                        .filter(|id| !id.is_empty())
                        .map(str::to_string)
                        .collect(),
                );
            } else if key == LOGIN {
                settings.login = match value {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                };
            } else if let Some(item) = kind(key).and_then(|kind| kind.parse(value)) {
                settings.set(key, item);
            }
        }
        settings
    }

    /// The JSON object of a backup's `settings.json` and of the settings file, keys sorted.
    pub(crate) fn to_json(&self) -> Json {
        let mut map = Map::new();
        for (key, item) in &self.values {
            map.insert(
                (*key).to_string(),
                match item {
                    Item::Text(text) => Json::String(text.clone()),
                    Item::Number(n) => serde_json::Number::from_f64(*n)
                        .map(|n| {
                            // Whole numbers stay integers, as a person would write them.
                            if n.as_f64()
                                .is_some_and(|f| f.fract() == 0.0 && f.abs() < 1e15)
                            {
                                Json::from(n.as_f64().unwrap_or_default() as i64)
                            } else {
                                Json::Number(n)
                            }
                        })
                        .unwrap_or(Json::Null),
                    Item::Flag(flag) => Json::Bool(*flag),
                },
            );
        }
        if let Some(favorites) = &self.favorites {
            map.insert(FAVORITES.into(), Json::from(favorites.clone()));
        }
        if let Some(login) = self.login {
            map.insert(LOGIN.into(), Json::Bool(login));
        }
        let mut sorted: Vec<_> = map.into_iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        Json::Object(sorted.into_iter().collect())
    }

    /// Reads a JSON object; returns the valid settings and the keys that were rejected.
    pub(crate) fn from_json(json: &Json) -> Result<(Self, Vec<String>), String> {
        let Json::Object(map) = json else {
            return Err("The settings file must hold a JSON object.".into());
        };
        let mut settings = Settings::default();
        let mut rejected = Vec::new();
        for (key, value) in map {
            if key == FAVORITES {
                match value.as_array().and_then(|items| {
                    items
                        .iter()
                        .map(|item| item.as_str().map(str::to_string))
                        .collect::<Option<Vec<_>>>()
                }) {
                    Some(list) => settings.favorites = Some(list),
                    None => rejected.push(key.clone()),
                }
            } else if key == LOGIN {
                match value.as_bool() {
                    Some(flag) => settings.login = Some(flag),
                    None => rejected.push(key.clone()),
                }
            } else if current(key) != key && map.contains_key(current(key)) {
                // An old name next to its new one: the new one wins.
                continue;
            } else {
                let key = current(key);
                match kind(key).and_then(|kind| kind.read_json(value)) {
                    Some(item) => settings.set(key, item),
                    None => rejected.push(key.to_string()),
                }
            }
        }
        rejected.sort();
        Ok((settings, rejected))
    }

    /// The `LoadedSettings` record: `ok`, `message`, `present`, one field per key of `KEYS` and
    /// `LOCAL_KEYS`, then `favorites` and `login`.
    pub(crate) fn loaded(&self, ok: bool, message: &str) -> Value {
        let mut present = Vec::new();
        let mut fields = Vec::new();
        for (key, kind) in KEYS.iter().chain(LOCAL_KEYS) {
            match self.get(key) {
                Some(item) => {
                    present.push(Value::str(key));
                    fields.push(match item {
                        Item::Text(text) => Value::str(text),
                        Item::Number(n) => Value::Number(*n),
                        Item::Flag(flag) => Value::Bool(*flag),
                    });
                }
                None => fields.push(kind.placeholder()),
            }
        }
        if self.favorites.is_some() {
            present.push(Value::str(FAVORITES));
        }
        if self.login.is_some() {
            present.push(Value::str(LOGIN));
        }
        let mut record = vec![Value::Bool(ok), Value::str(message), Value::list(present)];
        record.extend(fields);
        record.push(Value::list(
            self.favorites
                .iter()
                .flatten()
                .map(|id| Value::str(id))
                .collect(),
        ));
        record.push(Value::Bool(self.login.unwrap_or(false)));
        Value::record(record)
    }
}

/// A `LoadedSettings` record that applies nothing and reports `message`.
pub(crate) fn failed(message: &str) -> Value {
    Settings::default().loaded(false, message)
}
