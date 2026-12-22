//! Raycast `.rayconfig` import, ported from Tinycast's Raycast decoder (docs/PORTING.md).

use super::settings::{Item, SHORTCUT_KEYS, Settings, counted};
use aes_gcm::{
    AesGcm, KeyInit,
    aead::{Aead, consts::U16},
    aes::Aes256,
};
use serde_json::Value as Json;
use std::io::Read;

const MAGIC: &[u8] = b"RAYCFG3\n";
const FIXED_HEADER: usize = 12;
const MAX_HEADER: usize = 1024 * 1024;
/// AES already authenticated the payload, so this cap is only a memory bound: a clipboard-heavy
/// export inflates past 64 MB.
const MAX_PAYLOAD: u64 = 512 * 1024 * 1024;
const TAG: usize = 16;
const SCHEMA: u64 = 3;

/// Raycast encrypts with a 16-byte nonce.
type Cipher = AesGcm<Aes256, U16>;

#[derive(Debug, PartialEq)]
pub enum Error {
    NotExport,
    IncorrectPassphrase,
    Corrupt,
    TooLarge,
}

impl Error {
    pub fn message(&self) -> &'static str {
        match self {
            Error::NotExport => "This doesn't look like a Raycast export (.rayconfig).",
            Error::IncorrectPassphrase => "Incorrect passphrase, or the file is corrupted.",
            Error::Corrupt => "The Raycast export could not be read.",
            Error::TooLarge => {
                "This export is too large to import. Clear some Raycast clipboard history and export again."
            }
        }
    }
}

/// Whether the bytes start like a Raycast export (Tinycast's `isExport`: the signature only).
pub fn is_export(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// Inflates gzip up to `max` bytes; `None` for anything that is not gzip, `Err` past the cap.
fn gunzip(bytes: &[u8], max: u64) -> Result<Option<Vec<u8>>, Error> {
    let mut out = Vec::new();
    let mut reader = flate2::read::GzDecoder::new(bytes).take(max + 1);
    if reader.read_to_end(&mut out).is_err() {
        return Ok(None);
    }
    if out.len() as u64 > max {
        return Err(Error::TooLarge);
    }
    Ok(Some(out))
}

fn hex16(text: &str) -> Option<[u8; 16]> {
    if text.len() != 32 || !text.is_ascii() {
        return None;
    }
    let mut out = [0; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Unwraps `"RAYCFG3\n" ‖ u32le(len) ‖ gzip(header) ‖ AES-256-GCM(gzip(payload)) ‖ tag` to the
/// payload JSON bytes. Everything that fails the framing is rejected before scrypt runs.
pub fn decrypt(raw: &[u8], passphrase: &str) -> Result<Vec<u8>, Error> {
    if !is_export(raw) {
        return Err(Error::NotExport);
    }
    if raw.len() < FIXED_HEADER {
        return Err(Error::Corrupt);
    }
    let length = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
    if length == 0 || length > MAX_HEADER || FIXED_HEADER + length > raw.len() {
        return Err(Error::Corrupt);
    }
    let start = FIXED_HEADER + length;
    if raw.len() < start + TAG + 1 {
        return Err(Error::Corrupt);
    }
    let header = gunzip(&raw[FIXED_HEADER..start], MAX_HEADER as u64)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .ok_or(Error::Corrupt)?;
    if header["schemaVersion"].as_u64() != Some(SCHEMA) {
        return Err(Error::Corrupt);
    }
    let encryption = &header["encryption"];
    let (Some(iv), Some(salt)) = (
        encryption["iv"].as_str().and_then(hex16),
        encryption["salt"].as_str().and_then(hex16),
    ) else {
        return Err(Error::Corrupt);
    };
    let key = derive(passphrase, &salt);
    let cipher = Cipher::new_from_slice(&key).map_err(|_| Error::Corrupt)?;
    let sealed = cipher
        .decrypt((&iv).into(), &raw[start..])
        .map_err(|_| Error::IncorrectPassphrase)?;
    gunzip(&sealed, MAX_PAYLOAD)?.ok_or(Error::Corrupt)
}

fn derive(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0; 32];
    // N = 2^14, r = 8, p = 1 are valid parameters, and a 32-byte output is in range.
    let params = scrypt::Params::new(14, 8, 1).expect("valid scrypt parameters");
    scrypt::scrypt(passphrase.as_bytes(), salt, &params, &mut key).expect("valid output length");
    key
}

/// A clipboard entry from the export: text, or the path of an image Raycast kept on disk.
#[derive(Debug, PartialEq)]
pub struct Clip {
    pub text: Option<String>,
    pub image: Option<String>,
    /// Milliseconds since 1970.
    pub created: i64,
    pub pinned: bool,
}

/// What an export maps to in Dashflow.
#[derive(Debug, Default)]
pub struct Import {
    pub settings: Settings,
    pub shortcuts: usize,
    pub favorites: usize,
    pub clips: Vec<Clip>,
    /// Image entries whose file is gone.
    pub missing: usize,
}

/// The categories ticked in the Raycast import sheet, as Tinycast offers them (without the ones
/// Dashflow has no counterpart for).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Selection {
    pub shortcuts: bool,
    pub favorites: bool,
    pub tone: bool,
    pub login: bool,
    pub menu_bar: bool,
    pub clipboard: bool,
    pub compact: bool,
}

impl Selection {
    /// `shortcuts,favorites,tone,login,menuBar,clipboard,compact`, any subset.
    pub fn from_list(list: &str) -> Self {
        let has = |name: &str| list.split(',').any(|item| item.trim() == name);
        Selection {
            shortcuts: has("shortcuts"),
            favorites: has("favorites"),
            tone: has("tone"),
            login: has("login"),
            menu_bar: has("menuBar"),
            clipboard: has("clipboard"),
            compact: has("compact"),
        }
    }
}

impl Import {
    /// Drops what was not ticked.
    pub fn select(mut self, selection: &Selection) -> Self {
        let keep = |key: &str| match key {
            "tone" => selection.tone,
            "showMenuBar" => selection.menu_bar,
            "compactMode" => selection.compact,
            key if SHORTCUT_KEYS.contains(&key) => selection.shortcuts,
            _ => false,
        };
        self.settings.values.retain(|(key, _)| keep(key));
        if !selection.shortcuts {
            self.shortcuts = 0;
        }
        if !selection.favorites {
            self.settings.favorites = None;
            self.favorites = 0;
        }
        if !selection.login {
            self.settings.login = None;
        }
        if !selection.clipboard {
            self.clips.clear();
            self.missing = 0;
        }
        self
    }

    /// Tinycast's result sentence; `imported` is how many clips the history took.
    pub fn message(&self, imported: usize) -> String {
        let mut parts: Vec<String> = self.settings.applied().into_iter().collect();
        if imported > 0 {
            parts.push(format!(
                "Imported {}.",
                counted(imported, "clipboard entry", "clipboard entries")
            ));
        }
        let mut message = if parts.is_empty() {
            "Nothing to import from this file.".to_string()
        } else {
            parts.join(" ")
        };
        if self.missing > 0 {
            message.push(' ');
            message.push_str(&if self.missing == 1 {
                "1 image was unavailable and skipped.".to_string()
            } else {
                format!("{} images were unavailable and skipped.", self.missing)
            });
        }
        message
    }
}

const TONES: &[&str] = &[
    "default",
    "light",
    "mediumLight",
    "medium",
    "mediumDark",
    "dark",
];

/// Opens the Raycast export at `file` with `passphrase` and maps it, as `map` does with images
/// that exist on this Mac. The error is the sentence to show.
pub fn open(file: &std::path::Path, passphrase: &str) -> Result<Import, String> {
    let raw = std::fs::read(file).map_err(|e| e.to_string())?;
    let plain = decrypt(&raw, passphrase).map_err(|e| e.message().to_string())?;
    let json = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt.message().to_string())?;
    map(&json, |p| std::path::Path::new(p).exists()).map_err(|e| e.message().to_string())
}

/// Maps the decrypted payload. Raycast's own snippets, quicklinks, aliases and pop-to-root have no
/// Dashflow counterpart and are skipped.
pub fn map(json: &Json, file_exists: impl Fn(&str) -> bool) -> Result<Import, Error> {
    if !json.is_object() {
        return Err(Error::Corrupt);
    }
    let mut import = Import::default();
    let general = &json["settings"]["general"];
    let settings = &mut import.settings;
    if let Some(login) = general["openAtLogin"].as_bool() {
        settings.login = Some(login);
    }
    if let Some(show) = general["showInMenuBar"].as_bool() {
        settings.set("showMenuBar", Item::Flag(show));
    }
    if let Some(mode) = general["windowMode"].as_str() {
        settings.set("compactMode", Item::Flag(mode == "compact"));
    }
    if let Some(keys) = chord(&general["globalHotkey"]) {
        settings.set("launcherKeys", Item::Text(keys));
        import.shortcuts += 1;
    }
    let commands = json["settings"]["commands"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut favorites = Vec::new();
    for command in &commands {
        let extension = command["extensionId"].as_str().unwrap_or_default();
        let key = match extension {
            "e:r:clipboard-history" => Some("clipboardKeys"),
            "e:r:emoji-picker" => Some("emojiKeys"),
            _ => None,
        };
        if let Some(key) = key
            && let Some(keys) = chord(&command["macosHotkey"])
        {
            settings.set(key, Item::Text(keys));
            import.shortcuts += 1;
        }
        if extension == "e:r:applications"
            && let Some(order) = command["favoriteOrder"].as_i64()
            && let Some((_, path)) = command["id"].as_str().and_then(|id| id.split_once("::=::"))
            && !path.is_empty()
        {
            favorites.push((order, format!("app:{path}")));
        }
    }
    if !favorites.is_empty() {
        favorites.sort_by_key(|(order, _)| *order);
        import.favorites = favorites.len();
        settings.favorites = Some(favorites.into_iter().map(|(_, id)| id).collect());
    }
    if let Some(tone) = first(json, "skinTone")
        .and_then(Json::as_str)
        .and_then(|raw| TONES.iter().position(|tone| *tone == raw))
    {
        settings.set("tone", Item::Number(tone as f64));
    }
    let (clips, missing) = clipboard(&json["clipboardHistory"], file_exists);
    import.clips = clips;
    import.missing = missing;
    Ok(import)
}

/// Recursive search, as Tinycast does, so the skin tone survives Raycast moving it.
fn first<'a>(json: &'a Json, key: &str) -> Option<&'a Json> {
    match json {
        Json::Object(map) => map
            .get(key)
            .or_else(|| map.values().find_map(|value| first(value, key))),
        Json::Array(items) => items.iter().find_map(|value| first(value, key)),
        _ => None,
    }
}

/// A Raycast hotkey as a Dashflow chord (`Shift+Meta+V`). Raycast has no double-tap binding, so
/// only a `LayoutIndependent` key code with named modifiers maps.
fn chord(hotkey: &Json) -> Option<String> {
    let shortcut = &hotkey["kind"]["shortcut"];
    let key = &shortcut["key"];
    if key["type"].as_str() != Some("LayoutIndependent") {
        return None;
    }
    let name = key_name(u16::try_from(key["code"].as_u64()?).ok()?)?;
    let held: Vec<&str> = shortcut["modifiers"]
        .as_array()
        .map(|list| list.iter().filter_map(|m| m["modifier"].as_str()).collect())
        .unwrap_or_default();
    let mut parts: Vec<&str> = [
        ("Ctrl", "Control"),
        ("Alt", "Alt"),
        ("Shift", "Shift"),
        ("Meta", "Meta"),
    ]
    .iter()
    .filter(|(raycast, _)| held.contains(raycast))
    .map(|(_, ours)| *ours)
    .collect();
    parts.push(name);
    Some(parts.join("+"))
}

/// Carbon (US ANSI) key codes to the key names Dashflow's chords use.
fn key_name(code: u16) -> Option<&'static str> {
    const KEYS: &[(u16, &str)] = &[
        (0, "A"),
        (1, "S"),
        (2, "D"),
        (3, "F"),
        (4, "H"),
        (5, "G"),
        (6, "Z"),
        (7, "X"),
        (8, "C"),
        (9, "V"),
        (11, "B"),
        (12, "Q"),
        (13, "W"),
        (14, "E"),
        (15, "R"),
        (16, "Y"),
        (17, "T"),
        (18, "1"),
        (19, "2"),
        (20, "3"),
        (21, "4"),
        (22, "6"),
        (23, "5"),
        (24, "="),
        (25, "9"),
        (26, "7"),
        (27, "-"),
        (28, "8"),
        (29, "0"),
        (30, "]"),
        (31, "O"),
        (32, "U"),
        (33, "["),
        (34, "I"),
        (35, "P"),
        (36, "Enter"),
        (37, "L"),
        (38, "J"),
        (39, "'"),
        (40, "K"),
        (41, ";"),
        (42, "\\"),
        (43, ","),
        (44, "/"),
        (45, "N"),
        (46, "M"),
        (47, "."),
        (48, "Tab"),
        (49, "Space"),
        (50, "`"),
        (51, "Backspace"),
        (53, "Escape"),
        (123, "ArrowLeft"),
        (124, "ArrowRight"),
        (125, "ArrowDown"),
        (126, "ArrowUp"),
    ];
    KEYS.iter().find(|(c, _)| *c == code).map(|(_, name)| *name)
}

fn clipboard(history: &Json, file_exists: impl Fn(&str) -> bool) -> (Vec<Clip>, usize) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default();
    let mut clips = Vec::new();
    let mut missing = 0;
    for entry in history["clipboardEntries"].as_array().into_iter().flatten() {
        let created = entry["createdAt"]
            .as_str()
            .and_then(timestamp)
            .unwrap_or(now);
        // Only a JSON Boolean is a pin.
        let pinned = entry["pinned"].as_bool().unwrap_or(false);
        let reps: Vec<&Json> = entry["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["representations"].as_array())
            .flatten()
            .collect();
        let mime = |rep: &&Json, prefix: &str| {
            rep["mimeType"]
                .as_str()
                .is_some_and(|m| m.starts_with(prefix))
        };
        if let Some(text) = reps
            .iter()
            .find(|rep| mime(rep, "text/plain"))
            .and_then(|rep| rep["content"].as_str())
            .filter(|text| !text.is_empty())
        {
            clips.push(Clip {
                text: Some(text.into()),
                image: None,
                created,
                pinned,
            });
            continue;
        }
        if let Some(path) = reps
            .iter()
            .find(|rep| mime(rep, "image/") && rep["contentType"].as_str() == Some("url"))
            .and_then(|rep| rep["content"].as_str())
        {
            if file_exists(path) {
                clips.push(Clip {
                    text: None,
                    image: Some(path.into()),
                    created,
                    pinned,
                });
            } else {
                missing += 1;
            }
        }
    }
    (clips, missing)
}

/// An RFC 3339 date (`2001-01-01T00:00:00.123Z`, or with an offset) in milliseconds since 1970.
fn timestamp(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let number = |from: usize, len: usize| -> Option<i64> {
        let part = text.get(from..from + len)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 2)?, number(8, 2)?);
    let (hour, minute, second) = (number(11, 2)?, number(14, 2)?, number(17, 2)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut rest = &text[19..];
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let padded = format!("{:0<3}", &fraction[..digits.min(3)]);
        millis = padded.parse::<i64>().ok()?;
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        _ if rest.len() == 6 && matches!(&rest[..1], "+" | "-") && &rest[3..4] == ":" => {
            let sign = if rest.starts_with('-') { -1 } else { 1 };
            sign * (rest[1..3].parse::<i64>().ok()? * 60 + rest[4..6].parse::<i64>().ok()?)
        }
        _ => return None,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset * 60;
    Some(seconds * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_rayconfig_signature_is_an_export() {
        assert!(is_export(b"RAYCFG3\n\0\0\0\0"));
        assert!(!is_export(b"PK\x03\x04 a zip"));
        assert!(!is_export(b"RAY"));
    }

    const PASSPHRASE: &str = "12345678";

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    /// A container built here, so no real export is committed; `schema` lets a test vary it.
    fn container(payload: &[u8], schema: u64) -> Vec<u8> {
        let (salt, iv) = ([0x22; 16], [0x33; 16]);
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let header = gzip(
            serde_json::json!({
                "appVersion": "2.0.5.0",
                "schemaVersion": schema,
                "encryption": {"iv": hex(&iv), "salt": hex(&salt)},
            })
            .to_string()
            .as_bytes(),
        );
        let cipher = Cipher::new_from_slice(&derive(PASSPHRASE, &salt)).unwrap();
        let sealed = cipher
            .encrypt((&iv).into(), gzip(payload).as_slice())
            .unwrap();
        let mut file = framed(header.len() as u32, &header);
        file.extend(sealed);
        file
    }

    /// Writes the synthetic export the native E2E picks (`fixtures/sample.rayconfig`, passphrase
    /// `12345678`): `RAYCAST_FIXTURE=<path> cargo test ... -- --ignored write_e2e_fixture`.
    #[test]
    #[ignore = "writes the E2E fixture on request"]
    fn write_e2e_fixture() {
        let path = std::env::var("RAYCAST_FIXTURE").expect("RAYCAST_FIXTURE names the output");
        let payload = serde_json::json!({
            "raycast_version": "1.104.24",
            "settings": {
                "general": {"windowMode": "default"},
                "commands": [
                    {"extensionId": "e:r:applications", "id": "x::=::/System/Applications/Calculator.app", "favoriteOrder": 1},
                ],
                "emoji": {"skinTone": "medium"},
            },
            "clipboardHistory": {"clipboardEntries": [
                entry(serde_json::json!([{"mimeType": "text/plain", "content": "DASHFLOW-E2E-RAYCAST-PIN"}]), "2025-06-15T12:00:00Z", true.into()),
            ]},
        });
        std::fs::write(path, container(payload.to_string().as_bytes(), 3)).unwrap();
    }

    #[test]
    fn a_container_decrypts_only_with_its_passphrase() {
        let payload = br#"{"raycast_version":"1.104.24"}"#;
        let file = container(payload, 3);
        assert_eq!(decrypt(&file, PASSPHRASE).as_deref(), Ok(&payload[..]));
        assert_eq!(
            decrypt(&file, "wrong-passphrase"),
            Err(Error::IncorrectPassphrase)
        );
        assert_eq!(
            decrypt(&container(payload, 4), PASSPHRASE),
            Err(Error::Corrupt)
        );
        let mut tampered = file.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(
            decrypt(&tampered, PASSPHRASE),
            Err(Error::IncorrectPassphrase)
        );
    }

    fn hotkey(code: u16, modifiers: &[&str]) -> serde_json::Value {
        let modifiers: Vec<_> = modifiers
            .iter()
            .map(|m| serde_json::json!({ "modifier": m }))
            .collect();
        serde_json::json!({"kind": {"shortcut": {
            "key": {"type": "LayoutIndependent", "code": code},
            "modifiers": modifiers,
        }}})
    }

    #[test]
    fn settings_shortcuts_and_favorites_map_to_dashflow_keys() {
        let json = serde_json::json!({"settings": {
            "general": {
                "openAtLogin": true,
                "showInMenuBar": false,
                "windowMode": "default",
                "globalHotkey": hotkey(49, &["Alt"]),
            },
            "commands": [
                {"extensionId": "e:r:clipboard-history", "macosHotkey": hotkey(9, &["Meta", "Shift"])},
                {"extensionId": "e:r:emoji-picker", "macosHotkey": hotkey(14, &["Ctrl", "Meta"])},
                {"extensionId": "e:r:applications", "id": "x::=::/Applications/Safari.app", "favoriteOrder": 2},
                {"extensionId": "e:r:applications", "id": "x::=::/Applications/Mail.app", "favoriteOrder": 1},
                {"extensionId": "e:r:applications", "id": "x::=::/Applications/Notes.app"},
                {"extensionId": "e:r:emoji-picker", "macosHotkey": {"kind": {"doubleTap": {}}}},
            ],
            "emoji": {"skinTone": "medium"},
        }});
        let import = map(&json, |_| false).unwrap();
        let settings = import.settings;
        assert_eq!(settings.login, Some(true));
        assert_eq!(settings.get("showMenuBar"), Some(&Item::Flag(false)));
        assert_eq!(settings.get("compactMode"), Some(&Item::Flag(false)));
        assert_eq!(
            settings.get("launcherKeys"),
            Some(&Item::Text("Alt+Space".into()))
        );
        assert_eq!(
            settings.get("clipboardKeys"),
            Some(&Item::Text("Shift+Meta+V".into()))
        );
        assert_eq!(
            settings.get("emojiKeys"),
            Some(&Item::Text("Control+Meta+E".into()))
        );
        assert_eq!(settings.get("tone"), Some(&Item::Number(3.0)));
        assert_eq!(
            settings.favorites,
            Some(vec![
                "app:/Applications/Mail.app".to_string(),
                "app:/Applications/Safari.app".to_string()
            ])
        );
        assert_eq!(import.shortcuts, 3);
        assert_eq!(import.favorites, 2);
    }

    #[test]
    fn a_payload_without_anything_known_maps_to_nothing() {
        let import = map(&serde_json::json!({"snippets": {}}), |_| false).unwrap();
        assert_eq!(import.settings.count(), 0);
        assert!(import.clips.is_empty());
        assert_eq!(
            map(&serde_json::json!([1]), |_| false).err(),
            Some(Error::Corrupt)
        );
        let tone = |raw: &str| {
            map(&serde_json::json!({"x": [{"skinTone": raw}]}), |_| false)
                .unwrap()
                .settings
                .get("tone")
                .cloned()
        };
        assert_eq!(tone("default"), Some(Item::Number(0.0)));
        assert_eq!(tone("dark"), Some(Item::Number(5.0)));
        assert_eq!(tone("purple"), None);
    }

    fn entry(
        reps: serde_json::Value,
        created: &str,
        pinned: serde_json::Value,
    ) -> serde_json::Value {
        serde_json::json!({"createdAt": created, "pinned": pinned, "items": [{"representations": reps}]})
    }

    #[test]
    fn clipboard_entries_keep_text_existing_images_dates_and_pins() {
        let image = |path: &str| serde_json::json!({"mimeType": "image/png", "contentType": "url", "content": path});
        let entries = serde_json::json!({"clipboardHistory": {"clipboardEntries": [
            entry(serde_json::json!([
                {"mimeType": "text/html", "content": "<b>rich</b>"},
                {"mimeType": "text/plain;charset=utf-8", "content": "plain text"},
                image("/synthetic/text.png"),
            ]), "2001-01-01T00:00:00.123Z", true.into()),
            entry(serde_json::json!([{"mimeType": "text/plain", "content": "ordinary"}]), "2001-01-02T01:00:00+01:00", "true".into()),
            entry(serde_json::json!([{"mimeType": "text/plain", "content": ""}, image("/synthetic/pin.png")]), "2001-01-02T00:00:00Z", true.into()),
            entry(serde_json::json!([image("/synthetic/missing.png")]), "2001-01-02T00:00:00Z", false.into()),
            entry(serde_json::json!([{"mimeType": "text/plain", "content": "bad date"}]), "invalid", 1.into()),
        ]}});
        let import = map(&entries, |path| path == "/synthetic/pin.png").unwrap();
        assert_eq!(import.missing, 1);
        let clips = import.clips;
        assert_eq!(clips.len(), 4);
        assert_eq!(
            clips[0],
            Clip {
                text: Some("plain text".into()),
                image: None,
                created: 978_307_200_123,
                pinned: true
            }
        );
        // An offset is honored; a string pin is not a pin.
        assert_eq!(
            clips[1],
            Clip {
                text: Some("ordinary".into()),
                image: None,
                created: 978_393_600_000,
                pinned: false
            }
        );
        assert_eq!(
            clips[2],
            Clip {
                text: None,
                image: Some("/synthetic/pin.png".into()),
                created: 978_393_600_000,
                pinned: true
            }
        );
        // A bad date falls back to the import time.
        assert!(clips[3].created > 1_700_000_000_000);
        assert!(!clips[3].pinned);
    }

    fn framed(length: u32, body: &[u8]) -> Vec<u8> {
        let mut file = MAGIC.to_vec();
        file.extend(length.to_le_bytes());
        file.extend(body);
        file
    }

    #[test]
    fn broken_framing_is_rejected_before_the_key_is_derived() {
        assert_eq!(decrypt(b"PK\x03\x04", "p"), Err(Error::NotExport));
        assert_eq!(decrypt(&MAGIC[..7], "p"), Err(Error::NotExport));
        for cut in 8..12 {
            assert_eq!(
                decrypt(&framed(4, &[])[..cut], "p"),
                Err(Error::Corrupt),
                "cut {cut}"
            );
        }
        for length in [0, 0x0010_0001, 0xffff_ffff, 64] {
            assert_eq!(
                decrypt(&framed(length, &[0; 40]), "p"),
                Err(Error::Corrupt),
                "{length}"
            );
        }
        // A header that is not gzip.
        assert_eq!(decrypt(&framed(8, &[0; 40]), "p"), Err(Error::Corrupt));
    }

    #[test]
    fn only_the_ticked_categories_import_and_the_message_counts_them() {
        let json = serde_json::json!({"settings": {
            "general": {
                "openAtLogin": true,
                "showInMenuBar": false,
                "windowMode": "default",
                "globalHotkey": hotkey(49, &["Alt"]),
            },
            "commands": [
                {"extensionId": "e:r:clipboard-history", "macosHotkey": hotkey(9, &["Meta", "Shift"])},
                {"extensionId": "e:r:applications", "id": "x::=::/Applications/Mail.app", "favoriteOrder": 1},
            ],
            "emoji": {"skinTone": "dark"},
        }, "clipboardHistory": {"clipboardEntries": [
            entry(serde_json::json!([{"mimeType": "text/plain", "content": "one"}]), "2001-01-01T00:00:00Z", false.into()),
            entry(serde_json::json!([{"mimeType": "image/png", "contentType": "url", "content": "/synthetic/gone.png"}]), "2001-01-01T00:00:00Z", false.into()),
        ]}});
        let all = map(&json, |_| false).unwrap();

        let some = map(&json, |_| false)
            .unwrap()
            .select(&Selection::from_list("shortcuts,tone"));
        assert_eq!(
            some.settings.get("launcherKeys"),
            Some(&Item::Text("Alt+Space".into()))
        );
        assert_eq!(some.settings.get("tone"), Some(&Item::Number(5.0)));
        assert_eq!(some.settings.get("showMenuBar"), None);
        assert_eq!(some.settings.get("compactMode"), None);
        assert_eq!(some.settings.login, None);
        assert_eq!(some.settings.favorites, None);
        assert!(some.clips.is_empty());
        assert_eq!(some.missing, 0);
        assert_eq!(some.message(0), "Applied 1 setting and 2 shortcuts.");

        let everything = all.select(&Selection::from_list(
            "shortcuts,favorites,tone,login,menuBar,clipboard,compact",
        ));
        assert_eq!(everything.clips.len(), 1);
        assert_eq!(
            everything.message(1),
            "Applied 4 settings, 2 shortcuts and 1 favorite. Imported 1 clipboard entry. 1 image was unavailable and skipped."
        );

        let nothing = map(&json, |_| false)
            .unwrap()
            .select(&Selection::from_list(""));
        assert_eq!(nothing.message(0), "Nothing to import from this file.");
        let clips_only = map(&json, |_| false)
            .unwrap()
            .select(&Selection::from_list("clipboard"));
        assert_eq!(
            clips_only.message(2),
            "Imported 2 clipboard entries. 1 image was unavailable and skipped."
        );
    }
}
