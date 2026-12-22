//! The `.dashflow` backup: one zip file with the settings, the clipboard history, the notes and
//! the launcher learning, as Tinycast's Backup pane writes them.
//!
//! Layout: `manifest.json` (format, version, counts), `settings.json` (the settings file's JSON),
//! `clipboard/clips.jsonl` (one clip per line with its representations in base64 and its board
//! ids), `clipboard/boards.json`, `notes/*.md` and `learning/characters.json`.
//!
//! Importing merges: a clip already present (same capture time, kind and text) is skipped, a note
//! whose name is taken gets a numbered name, and boards match by id, then by name. The launcher
//! learning is replaced. The settings are handed back for the Contract to apply.
use super::clipboard::{self, Rep};
use super::settings::{Settings, counted, listed};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use rusqlite::{Connection, params};
use serde_json::{Value as Json, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Component, Path, PathBuf},
};

const FORMAT: &str = "dashflow-backup";
const VERSION: u64 = 1;
const DAMAGED: &str = "This file isn't a Dashflow backup, or it's damaged.";
const UNWRITABLE: &str = "Couldn't write the backup file.";

const MANIFEST: &str = "manifest.json";
const SETTINGS: &str = "settings.json";
const CLIPS: &str = "clipboard/clips.jsonl";
const BOARDS: &str = "clipboard/boards.json";
const NOTES: &str = "notes/";
const LEARNING: &str = "learning/characters.json";
/// The most one entry may inflate to; Dashflow never writes more. Clips stream line by line, and
/// one line holds at most one clip (64 MiB, base64 inflated).
const ENTRY_LIMIT: u64 = 64 * 1024 * 1024;
const CLIP_LINE_LIMIT: u64 = 128 * 1024 * 1024;

/// Where each store lives; the app passes its real directories, tests temporary ones.
pub(crate) struct Stores {
    pub clipboard: PathBuf,
    pub notes: PathBuf,
    pub learning: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Parts {
    pub settings: bool,
    pub clipboard: bool,
    pub notes: bool,
    pub learning: bool,
}

impl Parts {
    /// The Contract's selection: `settings,clipboard,notes,learning` names, comma separated.
    pub(crate) fn from_list(list: &str) -> Self {
        let has = |name: &str| list.split(',').any(|part| part.trim() == name);
        Parts {
            settings: has("settings"),
            clipboard: has("clipboard"),
            notes: has("notes"),
            learning: has("learning"),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Imported {
    pub settings: Option<Settings>,
    pub clips: usize,
    pub notes: usize,
    pub learning: usize,
    /// A part that failed, one sentence each. Reported rather than returned as an error, so a
    /// failure never aborts the parts after it.
    pub problems: Vec<String>,
}

impl Imported {
    /// Tinycast's result: one sentence per part that moved, then the problems.
    pub(crate) fn message(&self) -> String {
        let mut sentences: Vec<String> = self
            .settings
            .as_ref()
            .and_then(Settings::applied)
            .into_iter()
            .collect();
        let mut imported = Vec::new();
        if self.clips > 0 {
            imported.push(counted(self.clips, "clip", "clips"));
        }
        if self.notes > 0 {
            imported.push(counted(self.notes, "note", "notes"));
        }
        if self.learning > 0 {
            imported.push(counted(
                self.learning,
                "learning record",
                "learning records",
            ));
        }
        if !imported.is_empty() {
            sentences.push(format!("Imported {}.", listed(&imported)));
        }
        sentences.extend(self.problems.iter().cloned());
        if sentences.is_empty() {
            "Nothing to import from this file.".into()
        } else {
            sentences.join(" ")
        }
    }
}

type Writer = zip::ZipWriter<fs::File>;

fn start(writer: &mut Writer, name: &str) -> Result<(), String> {
    writer
        .start_file(name, zip::write::SimpleFileOptions::default())
        .map_err(|_| UNWRITABLE.to_string())
}

fn put(writer: &mut Writer, name: &str, data: &[u8]) -> Result<(), String> {
    start(writer, name)?;
    writer.write_all(data).map_err(|_| UNWRITABLE.to_string())
}

fn pretty(json: &Json) -> Vec<u8> {
    let mut text = serde_json::to_vec_pretty(json).unwrap_or_default();
    text.push(b'\n');
    text
}

/// Streams every clip as one JSON line; returns how many were written.
fn export_clips(dir: &Path, writer: &mut Writer) -> Result<usize, String> {
    let db = clipboard::open(dir)?;
    let mut boards = db
        .prepare("SELECT id,name,color FROM boards ORDER BY rowid")
        .map_err(|e| e.to_string())?;
    let boards: Vec<Json> = boards
        .query_map([], |r| {
            Ok(json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "color": r.get::<_, String>(2)?}))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    put(writer, BOARDS, &pretty(&Json::from(boards)))?;
    start(writer, CLIPS)?;
    let mut statement = db
        .prepare(
            "SELECT id,captured,kind,text,preview,source,icon,title,language,pages,width,height,
             color,bundle,modified FROM clips ORDER BY captured,id",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = statement.query([]).map_err(|e| e.to_string())?;
    let mut pins = db
        .prepare("SELECT board FROM pins WHERE clip=?1 ORDER BY board")
        .map_err(|e| e.to_string())?;
    let mut count = 0;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let id: i64 = row.get(0).map_err(|e| e.to_string())?;
        let get_text = |i| row.get::<_, String>(i).map_err(|e| e.to_string());
        let get_int = |i| row.get::<_, i64>(i).map_err(|e| e.to_string());
        let items: Vec<Json> = clipboard::stored_items(&db, id)?
            .iter()
            .map(|item| {
                Json::from(
                    item.iter()
                        .map(|rep| json!({"uti": rep.uti, "data": BASE64.encode(&rep.data)}))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let boards: Vec<String> = pins
            .query_map([id], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        let line = json!({
            "captured": get_int(1)?, "kind": get_text(2)?, "text": get_text(3)?,
            "preview": get_text(4)?, "source": get_text(5)?, "icon": get_text(6)?,
            "title": get_text(7)?, "language": get_text(8)?, "pages": get_int(9)?,
            "width": get_int(10)?, "height": get_int(11)?, "color": get_text(12)?,
            "bundle": get_text(13)?, "modified": get_int(14)?,
            "items": items, "boards": boards,
        });
        let mut bytes = serde_json::to_vec(&line).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        writer
            .write_all(&bytes)
            .map_err(|_| UNWRITABLE.to_string())?;
        count += 1;
    }
    Ok(count)
}

/// The top-level Markdown notes, the ones the Notes module lists.
fn note_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|e| e == "md")
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !n.starts_with('.'))
        })
        .collect();
    files.sort();
    files
}

fn export_learning(dir: &Path) -> Result<Vec<Json>, String> {
    if !dir.join("characters.sqlite").exists() {
        return Ok(Vec::new());
    }
    let db = super::characters::open(dir)?;
    let mut statement = db
        .prepare("SELECT glyph,pinned,uses,pin_order,last_used FROM characters ORDER BY glyph")
        .map_err(|e| e.to_string())?;
    statement
        .query_map([], |r| {
            Ok(json!({
                "glyph": r.get::<_, String>(0)?, "pinned": r.get::<_, i64>(1)? != 0,
                "uses": r.get::<_, i64>(2)?, "pinOrder": r.get::<_, i64>(3)?,
                "lastUsed": r.get::<_, i64>(4)?,
            }))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}

/// Writes the selected parts to `file`; returns the "Saved …" message.
pub(crate) fn export(
    stores: &Stores,
    parts: &Parts,
    settings: &Settings,
    file: &Path,
) -> Result<String, String> {
    if *parts == Parts::default() {
        return Err("Nothing was selected.".into());
    }
    // Written next to the destination and renamed, so a failed export never leaves half a file.
    let partial = file.with_extension("dashflow.partial");
    let result = (|| {
        let mut writer =
            zip::ZipWriter::new(fs::File::create(&partial).map_err(|_| UNWRITABLE.to_string())?);
        let mut counts = serde_json::Map::new();
        if parts.settings {
            put(&mut writer, SETTINGS, &pretty(&settings.to_json()))?;
            counts.insert("settings".into(), Json::from(settings.count()));
        }
        if parts.clipboard {
            let clips = export_clips(&stores.clipboard, &mut writer)?;
            counts.insert("clips".into(), Json::from(clips));
        }
        if parts.notes {
            let notes = note_files(&stores.notes);
            for note in &notes {
                let name = note
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                let data = fs::read(note).map_err(|e| e.to_string())?;
                put(&mut writer, &format!("{NOTES}{name}"), &data)?;
            }
            counts.insert("notes".into(), Json::from(notes.len()));
        }
        if parts.learning {
            let learning = export_learning(&stores.learning)?;
            counts.insert("learning".into(), Json::from(learning.len()));
            put(&mut writer, LEARNING, &pretty(&Json::from(learning)))?;
        }
        let manifest = json!({
            "format": FORMAT,
            "version": VERSION,
            "app": format!("Dashflow {}", env!("CARGO_PKG_VERSION")),
            "createdAt": clipboard::now(),
            "counts": counts,
        });
        put(&mut writer, MANIFEST, &pretty(&manifest))?;
        writer.finish().map_err(|_| UNWRITABLE.to_string())?;
        fs::rename(&partial, file).map_err(|_| UNWRITABLE.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result?;
    let mut saved = Vec::new();
    for (selected, name) in [
        (parts.settings, "settings & shortcuts"),
        (parts.clipboard, "clipboard history"),
        (parts.notes, "notes"),
        (parts.learning, "launcher learning"),
    ] {
        if selected {
            saved.push(name.to_string());
        }
    }
    Ok(format!("Saved {}.", listed(&saved)))
}

type Archive = zip::ZipArchive<fs::File>;

/// A name that stays inside the archive's folders: relative, no `..`, no backslashes.
fn contained(name: &str) -> bool {
    !name.contains('\\')
        && Path::new(name)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn open_archive(file: &Path) -> Result<(Archive, Json), String> {
    let mut archive = zip::ZipArchive::new(fs::File::open(file).map_err(|_| DAMAGED.to_string())?)
        .map_err(|_| DAMAGED.to_string())?;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|_| DAMAGED.to_string())?;
        let name = entry.name().map_err(|_| DAMAGED.to_string())?;
        let limit = if name == CLIPS { u64::MAX } else { ENTRY_LIMIT };
        if !contained(&name) || entry.is_symlink() || entry.size() > limit {
            return Err(DAMAGED.into());
        }
    }
    let manifest: Json = serde_json::from_slice(&read(&mut archive, MANIFEST)?.ok_or(DAMAGED)?)
        .map_err(|_| DAMAGED.to_string())?;
    if manifest["format"] != FORMAT {
        return Err(DAMAGED.into());
    }
    match manifest["version"].as_u64() {
        Some(VERSION) => Ok((archive, manifest)),
        Some(version) => Err(format!(
            "This backup was made by a different version of Dashflow (format {version}, expected {VERSION}). Export again from the Mac that has your setup."
        )),
        None => Err(DAMAGED.into()),
    }
}

/// An entry's bytes, or `None` when the backup does not carry it.
fn read(archive: &mut Archive, name: &str) -> Result<Option<Vec<u8>>, String> {
    let mut entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(DAMAGED.into()),
    };
    // The declared size was checked on opening; this holds a header that lies about it.
    let mut data = Vec::new();
    (&mut entry)
        .take(ENTRY_LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| DAMAGED.to_string())?;
    if data.len() as u64 > ENTRY_LIMIT {
        return Err(DAMAGED.into());
    }
    Ok(Some(data))
}

/// Where a pinboard of the backup is here, and whether this import created it.
struct Board {
    id: String,
    local: String,
    created: bool,
}

/// Stores the backup's pinboards that are missing here.
fn import_boards(db: &Connection, data: &[u8]) -> Result<Vec<Board>, String> {
    let boards: Vec<Json> = serde_json::from_slice(data).map_err(|_| DAMAGED.to_string())?;
    let mut map = Vec::new();
    for board in boards {
        let (Some(id), Some(name)) = (board["id"].as_str(), board["name"].as_str()) else {
            continue;
        };
        let color = board["color"].as_str().unwrap_or("");
        let (local, created) = clipboard::import_board(db, id, name, color)?;
        map.push(Board {
            id: id.into(),
            local,
            created,
        });
    }
    Ok(map)
}

fn import_clips(
    dir: &Path,
    archive: &mut Archive,
    retention: &str,
) -> Result<Option<usize>, String> {
    let boards = read(archive, BOARDS)?;
    let db = clipboard::open(dir)?;
    let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
    let boards = match boards {
        Some(data) => import_boards(&transaction, &data)?,
        None => Vec::new(),
    };
    let entry = match archive.by_name(CLIPS) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(DAMAGED.into()),
    };
    let mut added = Vec::new();
    let mut reader = BufReader::new(entry);
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut reader)
            .take(CLIP_LINE_LIMIT + 1)
            .read_until(b'\n', &mut line)
            .map_err(|_| DAMAGED.to_string())?;
        if read == 0 {
            break;
        }
        if read as u64 > CLIP_LINE_LIMIT {
            return Err(DAMAGED.into());
        }
        let line = std::str::from_utf8(&line).map_err(|_| DAMAGED.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let clip: Json = serde_json::from_str(line).map_err(|_| DAMAGED.to_string())?;
        let text = |key: &str| clip[key].as_str().unwrap_or_default().to_string();
        let int = |key: &str| clip[key].as_i64().unwrap_or_default();
        let (Some(captured), Some(kind)) = (clip["captured"].as_i64(), clip["kind"].as_str())
        else {
            return Err(DAMAGED.into());
        };
        let boards = || {
            let pinned = clip["boards"].as_array().into_iter().flatten();
            pinned.filter_map(|id| boards.iter().find(|b| Some(b.id.as_str()) == id.as_str()))
        };
        // A clip already here only returns to the pinboards that were missing.
        if let Some(id) = clipboard::stored(&transaction, captured, kind, &text("text"))? {
            for board in boards().filter(|board| board.created) {
                clipboard::pin_stored(&transaction, id, &board.local)?;
            }
            continue;
        }
        let mut items = Vec::new();
        for item in clip["items"].as_array().into_iter().flatten() {
            let mut reps = Vec::new();
            for rep in item.as_array().into_iter().flatten() {
                let data = BASE64
                    .decode(rep["data"].as_str().unwrap_or_default())
                    .map_err(|_| DAMAGED.to_string())?;
                reps.push(Rep {
                    uti: rep["uti"].as_str().unwrap_or_default().to_string(),
                    data,
                });
            }
            items.push(reps);
        }
        // The described kind stands in only for a name this version does not know.
        let mut entry = clipboard::describe(&items);
        entry.kind = clipboard::KINDS
            .iter()
            .find(|known| **known == kind)
            .copied()
            .unwrap_or(entry.kind);
        entry.text = text("text");
        entry.preview = text("preview");
        entry.title = text("title");
        entry.language = text("language");
        entry.pages = int("pages");
        entry.width = int("width");
        entry.height = int("height");
        entry.color = text("color");
        let row = clipboard::Row {
            captured,
            entry,
            source: text("source"),
            icon: text("icon"),
            bundle: text("bundle"),
            remote: false,
        };
        let id = clipboard::insert(&transaction, &row, &items)?;
        for board in boards() {
            clipboard::pin(&transaction, id, &board.local)?;
        }
        added.push(id);
    }
    clipboard::finish_import(&db, transaction, &added, retention).map(Some)
}

/// `Ideas.md`, then `Ideas 2.md`, `Ideas 3.md` … until the name is free.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let stem = name.strip_suffix(".md").unwrap_or(name);
    let mut path = dir.join(name);
    let mut n = 2;
    while fs::symlink_metadata(&path).is_ok() {
        path = dir.join(format!("{stem} {n}.md"));
        n += 1;
    }
    path
}

fn import_notes(dir: &Path, archive: &mut Archive) -> Result<Option<usize>, String> {
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|name| Some(name.ok()?.strip_prefix(NOTES)?.to_string()))
        .filter(|name| name.ends_with(".md") && !name.contains('/') && !name.starts_with('.'))
        .collect();
    if names.is_empty() {
        return Ok(None);
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for name in &names {
        let data = read(archive, &format!("{NOTES}{name}"))?.ok_or(DAMAGED)?;
        let path = free_name(dir, name);
        fs::write(&path, data).map_err(|e| e.to_string())?;
    }
    Ok(Some(names.len()))
}

fn import_learning(dir: &Path, archive: &mut Archive) -> Result<Option<usize>, String> {
    let Some(data) = read(archive, LEARNING)? else {
        return Ok(None);
    };
    let rows: Vec<Json> = serde_json::from_slice(&data).map_err(|_| DAMAGED.to_string())?;
    let mut db = super::characters::open(dir)?;
    let transaction = db.transaction().map_err(|e| e.to_string())?;
    transaction
        .execute("DELETE FROM characters", [])
        .map_err(|e| e.to_string())?;
    let mut count = 0;
    for row in rows {
        let Some(glyph) = row["glyph"].as_str().filter(|g| !g.is_empty()) else {
            continue;
        };
        count += transaction
            .execute(
                "INSERT OR REPLACE INTO characters(glyph,pinned,uses,pin_order,last_used) VALUES(?1,?2,?3,?4,?5)",
                params![
                    glyph,
                    row["pinned"].as_bool().unwrap_or(false),
                    row["uses"].as_i64().unwrap_or(0),
                    row["pinOrder"].as_i64().unwrap_or(0),
                    row["lastUsed"].as_i64().unwrap_or(0)
                ],
            )
            .map_err(|e| e.to_string())?;
    }
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(Some(count))
}

/// What a backup carries, read from its manifest.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Contents {
    pub parts: Parts,
    pub clips: usize,
    pub notes: usize,
    pub learning: usize,
}

pub(crate) fn contents(file: &Path) -> Result<Contents, String> {
    let (_, manifest) = open_archive(file)?;
    let counts = &manifest["counts"];
    let count = |key: &str| counts[key].as_u64().map(|n| n as usize);
    Ok(Contents {
        parts: Parts {
            settings: count("settings").is_some(),
            clipboard: count("clips").is_some(),
            notes: count("notes").is_some(),
            learning: count("learning").is_some(),
        },
        clips: count("clips").unwrap_or(0),
        notes: count("notes").unwrap_or(0),
        learning: count("learning").unwrap_or(0),
    })
}

/// Merges the ticked parts of the backup at `file` into the stores, settings first, as Tinycast's
/// BackupApplier does. Imported settings bring their own clip retention, so the history is pruned
/// to the setting the import is about to apply; `retention` is the current one otherwise. Only a
/// file that isn't a readable backup is an error; a part that fails is listed in `problems`.
pub(crate) fn import(
    stores: &Stores,
    file: &Path,
    parts: &Parts,
    retention: &str,
) -> Result<Imported, String> {
    let (mut archive, _) = open_archive(file)?;
    let mut imported = Imported::default();
    let problem = |label: &str, message: String| {
        format!("Couldn't import {label}: {}", message.trim_end_matches('.')) + "."
    };
    if parts.settings {
        match read(&mut archive, SETTINGS).and_then(|data| match data {
            Some(data) => serde_json::from_slice::<Json>(&data)
                .ok()
                .and_then(|json| Settings::from_json(&json).ok())
                .map(|(settings, _)| Some(settings))
                .ok_or_else(|| DAMAGED.to_string()),
            None => Ok(None),
        }) {
            Ok(settings) => imported.settings = settings,
            Err(message) => imported
                .problems
                .push(problem("settings & shortcuts", message)),
        }
    }
    let retention = imported
        .settings
        .as_ref()
        .and_then(|settings| match settings.get("clipRetention") {
            Some(super::settings::Item::Text(value)) => Some(value.clone()),
            _ => None,
        })
        .unwrap_or_else(|| retention.to_string());
    if parts.clipboard {
        match import_clips(&stores.clipboard, &mut archive, &retention) {
            Ok(clips) => imported.clips = clips.unwrap_or(0),
            Err(message) => imported
                .problems
                .push(problem("clipboard history", message)),
        }
    }
    if parts.notes {
        match import_notes(&stores.notes, &mut archive) {
            Ok(notes) => imported.notes = notes.unwrap_or(0),
            Err(message) => imported.problems.push(problem("notes", message)),
        }
    }
    if parts.learning {
        match import_learning(&stores.learning, &mut archive) {
            Ok(learning) => imported.learning = learning.unwrap_or(0),
            Err(message) => imported
                .problems
                .push(problem("launcher learning", message)),
        }
    }
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard;
    use crate::clipboard::Rep;
    use crate::settings::Item;
    use rusqlite::params;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dashflow-backup-{name}-{}-{}",
            std::process::id(),
            clipboard::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn stores(root: &Path) -> Stores {
        Stores {
            clipboard: root.join("clipboard"),
            notes: root.join("notes"),
            learning: root.join("learning"),
        }
    }

    const ALL: Parts = Parts {
        settings: true,
        clipboard: true,
        notes: true,
        learning: true,
    };

    /// A text clip pinned to a "Work" board, a note and a learned character.
    fn seed(stores: &Stores) {
        let db = clipboard::open(&stores.clipboard).unwrap();
        let items = vec![vec![
            Rep {
                uti: "public.utf8-plain-text".into(),
                data: b"hello backup".to_vec(),
            },
            Rep {
                uti: "public.html".into(),
                data: b"<b>hello backup</b>".to_vec(),
            },
        ]];
        let row = clipboard::Row {
            captured: clipboard::now(),
            entry: clipboard::describe(&items),
            source: "Notes".into(),
            icon: String::new(),
            bundle: "com.apple.Notes".into(),
            remote: false,
        };
        let id = clipboard::insert(&db, &row, &items).unwrap();
        let board = clipboard::board_named(&db, "Work", "red").unwrap();
        clipboard::pin(&db, id, &board).unwrap();
        std::fs::create_dir_all(&stores.notes).unwrap();
        std::fs::write(stores.notes.join("Ideas.md"), "# Ideas\n").unwrap();
        let chars = crate::characters::open(&stores.learning).unwrap();
        chars
            .execute(
                "INSERT INTO characters(glyph,pinned,uses,pin_order,last_used) VALUES('é',1,7,1,99)",
                [],
            )
            .unwrap();
    }

    fn settings() -> Settings {
        let mut settings = Settings::default();
        settings.set("launcherTheme", Item::Text("dark".into()));
        settings.favorites = Some(vec!["app:Safari".into()]);
        settings
    }

    fn clips(stores: &Stores) -> Vec<(String, Vec<String>, Vec<String>)> {
        let db = clipboard::open(&stores.clipboard).unwrap();
        let mut statement = db.prepare("SELECT id,text FROM clips ORDER BY id").unwrap();
        let rows: Vec<(i64, String)> = statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        rows.into_iter()
            .map(|(id, text)| {
                let utis = clipboard::stored_items(&db, id)
                    .unwrap()
                    .into_iter()
                    .flatten()
                    .map(|rep| format!("{}={}", rep.uti, String::from_utf8_lossy(&rep.data)))
                    .collect();
                let boards = db
                    .prepare(
                        "SELECT b.name FROM pins p JOIN boards b ON b.id=p.board WHERE p.clip=?1",
                    )
                    .unwrap()
                    .query_map(params![id], |r| r.get(0))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                (text, utis, boards)
            })
            .collect()
    }

    #[test]
    fn round_trip_restores_every_part() {
        let root = scratch("round");
        let source = stores(&root.join("a"));
        seed(&source);
        let file = root.join("Dashflow Backup.dashflow");
        let message = export(&source, &ALL, &settings(), &file).unwrap();
        assert_eq!(
            message,
            "Saved settings & shortcuts, clipboard history, notes and launcher learning."
        );

        let target = stores(&root.join("b"));
        let imported = import(&target, &file, &ALL, "forever").unwrap();
        assert_eq!(imported.settings, Some(settings()));
        assert_eq!(
            (imported.clips, imported.notes, imported.learning),
            (1, 1, 1)
        );
        assert_eq!(
            imported.message(),
            "Applied 1 setting and 1 favorite. Imported 1 clip, 1 note and 1 learning record."
        );
        assert_eq!(
            clips(&target),
            vec![(
                "hello backup".to_string(),
                vec![
                    "public.utf8-plain-text=hello backup".to_string(),
                    "public.html=<b>hello backup</b>".to_string()
                ],
                vec!["Work".to_string()]
            )]
        );
        assert_eq!(
            std::fs::read_to_string(target.notes.join("Ideas.md")).unwrap(),
            "# Ideas\n"
        );
        let chars = crate::characters::open(&target.learning).unwrap();
        let row: (String, i64, i64) = chars
            .query_row("SELECT glyph,pinned,uses FROM characters", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(row, ("é".to_string(), 1, 7));
    }

    #[test]
    fn opening_a_backup_lists_its_parts_and_only_the_ticked_ones_import() {
        let root = scratch("ticked");
        let source = stores(&root.join("a"));
        seed(&source);
        let file = root.join("Dashflow Backup.dashflow");
        export(&source, &ALL, &settings(), &file).unwrap();
        assert_eq!(
            contents(&file).unwrap(),
            Contents {
                parts: ALL,
                clips: 1,
                notes: 1,
                learning: 1
            }
        );

        let target = stores(&root.join("b"));
        let only_clips = Parts {
            clipboard: true,
            ..Parts::default()
        };
        let imported = import(&target, &file, &only_clips, "forever").unwrap();
        assert_eq!(imported.settings, None);
        assert_eq!(imported.message(), "Imported 1 clip.");
        assert_eq!(clips(&target).len(), 1);
        assert!(!target.notes.join("Ideas.md").exists());
    }

    #[test]
    fn importing_twice_adds_nothing_new_but_keeps_both_notes() {
        let root = scratch("twice");
        let source = stores(&root.join("a"));
        seed(&source);
        let file = root.join("b.dashflow");
        export(&source, &ALL, &settings(), &file).unwrap();
        let target = stores(&root.join("b"));
        import(&target, &file, &ALL, "forever").unwrap();
        let again = import(&target, &file, &ALL, "forever").unwrap();
        assert_eq!(again.clips, 0);
        assert_eq!(clips(&target).len(), 1);
        // A taken note name gets a numbered copy rather than overwriting the user's note.
        assert!(target.notes.join("Ideas 2.md").exists());
    }

    #[test]
    fn only_the_selected_parts_are_saved() {
        let root = scratch("parts");
        let source = stores(&root.join("a"));
        seed(&source);
        let file = root.join("c.dashflow");
        let parts = Parts {
            notes: true,
            ..Parts::default()
        };
        assert_eq!(
            export(&source, &parts, &settings(), &file).unwrap(),
            "Saved notes."
        );
        let target = stores(&root.join("b"));
        let imported = import(&target, &file, &ALL, "forever").unwrap();
        assert_eq!(imported.settings, None);
        assert_eq!(
            (imported.clips, imported.notes, imported.learning),
            (0, 1, 0)
        );
        assert_eq!(
            export(&source, &Parts::default(), &settings(), &file),
            Err("Nothing was selected.".to_string())
        );
    }

    fn zip(path: &Path, entries: &[(&str, &[u8])]) {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn foreign_damaged_and_newer_files_are_refused() {
        let root = scratch("bad");
        let target = stores(&root.join("b"));
        let damaged = "This file isn't a Dashflow backup, or it's damaged.".to_string();

        let text = root.join("text.dashflow");
        std::fs::write(&text, "not a zip").unwrap();
        assert_eq!(
            import(&target, &text, &ALL, "forever").unwrap_err(),
            damaged
        );

        let other = root.join("other.dashflow");
        zip(
            &other,
            &[(
                "manifest.json",
                br#"{"format":"tinycast-backup","version":1}"#,
            )],
        );
        assert_eq!(
            import(&target, &other, &ALL, "forever").unwrap_err(),
            damaged
        );

        let newer = root.join("newer.dashflow");
        zip(
            &newer,
            &[(
                "manifest.json",
                br#"{"format":"dashflow-backup","version":2}"#,
            )],
        );
        assert_eq!(
            import(&target, &newer, &ALL, "forever").unwrap_err(),
            "This backup was made by a different version of Dashflow (format 2, expected 1). Export again from the Mac that has your setup."
        );
    }

    #[test]
    fn entries_outside_the_backup_are_refused() {
        let root = scratch("escape");
        let target = stores(&root.join("b"));
        let file = root.join("escape.dashflow");
        zip(
            &file,
            &[
                (
                    "manifest.json",
                    br#"{"format":"dashflow-backup","version":1}"#,
                ),
                ("notes/../../escaped.md", b"x"),
            ],
        );
        assert_eq!(
            import(&target, &file, &ALL, "forever").unwrap_err(),
            "This file isn't a Dashflow backup, or it's damaged."
        );
        assert!(!root.join("escaped.md").exists());
        assert!(!target.notes.join("escaped.md").exists());
    }

    #[test]
    fn an_entry_that_inflates_past_its_cap_is_refused() {
        let root = scratch("bomb");
        let target = stores(&root.join("b"));
        let file = root.join("bomb.dashflow");
        let huge = vec![b'a'; 65 * 1024 * 1024];
        zip(
            &file,
            &[
                (
                    "manifest.json",
                    br#"{"format":"dashflow-backup","version":1}"#,
                ),
                ("notes/Huge.md", &huge),
            ],
        );
        assert!(std::fs::metadata(&file).unwrap().len() < 1024 * 1024);
        assert_eq!(
            import(&target, &file, &ALL, "forever").unwrap_err(),
            "This file isn't a Dashflow backup, or it's damaged."
        );
        assert!(!target.notes.join("Huge.md").exists());
    }
}
