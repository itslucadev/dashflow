//! Local clipboard history, ported from an earlier clipboard app's `ClipboardMonitor`
//! and `PasteService`. "The source app" in the comments is that app; see docs/PORTING.md.
//!
//! A clip keeps every supported representation of every pasteboard item, so pasting it back
//! restores the original pasteboard. Capture filters run before any bytes reach SQLite.
use super::{code, colors, images, links, ocr, web};
use exact_runner::{Native, Value};
use objc2::{AllocAnyThread, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSAttributedStringAppKitDocumentFormats as _, NSImage, NSPasteboard,
    NSPasteboardAccessBehavior, NSPasteboardItem, NSPasteboardWriting, NSWorkspace,
};
use objc2_foundation::{NSArray, NSAttributedString, NSData, NSString};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

/// The general pasteboard's change count. The view polls it, cheaply, and reads the history (which
/// captures the copy and rebuilds every card) only when it moved.
pub fn change_count() -> isize {
    NSPasteboard::generalPasteboard().changeCount()
}

#[derive(Default)]
pub struct Clipboard {
    db: Option<Connection>,
    change: Option<isize>,
}

/// The representations the source app captures, in its order.
const SUPPORTED: [&str; 14] = [
    "public.utf8-plain-text",
    "public.url",
    "public.file-url",
    "public.html",
    "public.rtf",
    "com.apple.flat-rtfd",
    "public.png",
    "public.tiff",
    // Original image formats, so a card can name the format and a paste returns the original.
    "public.jpeg",
    "public.heic",
    "com.compuserve.gif",
    "org.webmproject.webp",
    "com.adobe.pdf",
    "com.apple.cocoa.pasteboard.color",
];

/// The source app keeps everything it can read; this only stops a runaway pasteboard from filling the disk.
const MAX_PAYLOAD: usize = 64 * 1024 * 1024;

pub(super) struct Rep {
    pub(super) uti: String,
    pub(super) data: Vec<u8>,
}

pub(super) type Item = Vec<Rep>;

pub(super) fn now() -> i64 {
    now_ms() / 1000
}

/// Milliseconds since the epoch. `modified` stamps use it so two edits in one second still order.
pub(super) fn now_ms() -> i64 {
    super::clock::now_ms()
}

/// True once iCloud sync has been switched on in this database. From then on every local change
/// is also written to `sync_pending`, in the same transaction, so a change made while the engine
/// is stopped is still sent later.
static TRACKING: AtomicBool = AtomicBool::new(false);

pub(super) fn track_changes(on: bool) {
    TRACKING.store(on, Ordering::SeqCst);
}

fn tracking() -> bool {
    TRACKING.load(Ordering::SeqCst)
}

/// A random UUID in SQL, so a clip gets its CloudKit record name in the INSERT that creates it.
const UUID_SQL: &str = "(lower(hex(randomblob(4)))||'-'||lower(hex(randomblob(2)))||'-4'||substr(lower(hex(randomblob(2))),2)||'-'||substr('89ab',abs(random())%4+1,1)||substr(lower(hex(randomblob(2))),2)||'-'||lower(hex(randomblob(6))))";

/// Records a local change for CloudKit. A later change to the same record replaces an earlier one.
fn queue_change(db: &Connection, name: &str, record_type: &str, op: &str) -> Result<(), String> {
    if !tracking() {
        return Ok(());
    }
    db.execute(
        "INSERT OR REPLACE INTO sync_pending(record_name,record_type,op) VALUES(?1,?2,?3)",
        params![name, record_type, op],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Stamps the clips matching `condition` as modified now and queues them for upload. An edit makes
/// a Universal Clipboard copy a normal clip.
fn touch_clips(
    db: &Connection,
    condition: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<(), String> {
    db.execute(
        &format!(
            "UPDATE clips SET modified=(?{n}),remote=0 WHERE {condition}",
            n = args.len() + 1
        ),
        rusqlite::params_from_iter(
            args.iter()
                .copied()
                .chain(std::iter::once(&now_ms() as &dyn rusqlite::ToSql)),
        ),
    )
    .map_err(|e| e.to_string())?;
    if tracking() {
        db.execute(
            &format!("INSERT OR REPLACE INTO sync_pending(record_name,record_type,op) SELECT uuid,'Clip','save' FROM clips WHERE {condition}"),
            rusqlite::params_from_iter(args.iter().copied()),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Queues the deletion of the clips matching `condition`; call before the rows are removed. A
/// local-only Universal Clipboard copy (`remote=1`) was never uploaded, so it queues nothing.
fn queue_clip_deletes(
    db: &Connection,
    condition: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<(), String> {
    if !tracking() {
        return Ok(());
    }
    db.execute(
        &format!("INSERT OR REPLACE INTO sync_pending(record_name,record_type,op) SELECT uuid,'Clip','delete' FROM clips WHERE uuid<>'' AND remote<>1 AND {condition}"),
        rusqlite::params_from_iter(args.iter().copied()),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn directory() -> PathBuf {
    // An explicit directory, for an isolated end-to-end run of the real app.
    if let Some(dir) = std::env::var_os("DASHFLOW_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    // Named native test stores never read or write the user's real clipboard database.
    if std::env::var_os("EXACT_AGENT").is_some() {
        let name =
            std::env::var("EXACT_AGENT_STORAGE").unwrap_or_else(|_| std::process::id().to_string());
        let name: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        return std::env::temp_dir()
            .join("dashflow-clipboard-tests")
            .join(name);
    }
    super::local::support_directory()
}

/// Columns added after the first release. Existing rows keep their data and read the defaults.
const ADDED_COLUMNS: [(&str, &str); 10] = [
    ("title", "TEXT NOT NULL DEFAULT ''"),
    ("language", "TEXT NOT NULL DEFAULT ''"),
    ("pages", "INTEGER NOT NULL DEFAULT 0"),
    ("width", "INTEGER NOT NULL DEFAULT 0"),
    ("height", "INTEGER NOT NULL DEFAULT 0"),
    ("color", "TEXT NOT NULL DEFAULT ''"),
    // The frontmost app's bundle identifier, so an explicit purge can match an excluded app.
    ("bundle", "TEXT NOT NULL DEFAULT ''"),
    // The CloudKit record name, and when the clip last changed (milliseconds) for last-writer-wins.
    ("uuid", "TEXT NOT NULL DEFAULT ''"),
    ("modified", "INTEGER NOT NULL DEFAULT 0"),
    // How the clip relates to Universal Clipboard (see `COPY_WINDOW`). 0: a normal clip.
    // 1: a copy that came in over Universal Clipboard, local only and never uploaded, since the
    // Mac it was copied on syncs its own clip. 2: such a copy no synced clip replaced within
    // `PROMOTE_GRACE` (the device that copied it has no Dashflow sync), uploaded like a normal
    // clip but still replaced by the copying Mac's own clip if that arrives later. Any edit (a
    // pin, a rename) makes a copy a normal clip.
    ("remote", "INTEGER NOT NULL DEFAULT 0"),
];

/// Board columns added after the first release. An empty color reads as the board's default.
const ADDED_BOARD_COLUMNS: [(&str, &str); 2] = [
    ("color", "TEXT NOT NULL DEFAULT ''"),
    ("modified", "INTEGER NOT NULL DEFAULT 0"),
];

fn add_missing(db: &Connection, table: &str, columns: &[(&str, &str)]) -> Result<(), String> {
    let mut statement = db
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let present: HashSet<String> = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    for (name, definition) in columns {
        if !present.contains(*name) {
            db.execute(
                &format!("ALTER TABLE {table} ADD COLUMN {name} {definition}"),
                [],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn migrate(db: &Connection) -> Result<(), String> {
    add_missing(db, "clips", &ADDED_COLUMNS)?;
    add_missing(db, "boards", &ADDED_BOARD_COLUMNS)?;
    // 1 once the row has been handed to the sync engine; a rewritten row starts at 0 again.
    add_missing(
        db,
        "sync_pending",
        &[("queued", "INTEGER NOT NULL DEFAULT 0")],
    )?;
    db.execute_batch(&format!(
        "UPDATE clips SET uuid={UUID_SQL} WHERE uuid='';
         UPDATE clips SET modified=captured*1000 WHERE modified=0;
         CREATE UNIQUE INDEX IF NOT EXISTS clips_uuid ON clips(uuid);
         CREATE INDEX IF NOT EXISTS clips_search ON clips(captured DESC,id DESC,kind,title,text,language,color,source);
         CREATE TABLE IF NOT EXISTS clip_tombstones(id INTEGER PRIMARY KEY,
           captured INTEGER NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL, fingerprint BLOB);"
    ))
    .map_err(|e| e.to_string())?;
    // A Default Pinboard the user deleted must stay deleted, so the four extras are only seeded into
    // an empty table; the Clipboard board always exists.
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM boards", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let seeds = if count == 0 {
        &DEFAULT_BOARDS[..]
    } else {
        &DEFAULT_BOARDS[..1]
    };
    for (id, name, color) in seeds {
        db.execute(
            "INSERT OR IGNORE INTO boards(id,name,color) VALUES(?1,?2,?3)",
            [id, name, color],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The Default Pinboards: id, first name, first color. The id is what makes a pinboard a default one, also
/// after a rename or recolor; every other id is a Custom Pinboard. `clipboard` is the history itself:
/// always there, and nothing is pinned to it.
const DEFAULT_BOARDS: [(&str, &str, &str); 5] = [
    ("clipboard", "Clipboard", "blue"),
    ("links", "Links", "cyan"),
    ("notes", "Notes", "yellow"),
    ("emails", "Replies", "mint"),
    ("code", "Code", "purple"),
];

/// A Default Pinboard's place among them, `None` for a Custom Pinboard.
fn default_board(id: &str) -> Option<usize> {
    DEFAULT_BOARDS.iter().position(|(known, ..)| *known == id)
}

/// Custom Pinboards are read-only in Dashflow Free: their clips can be seen, searched, copied, pasted and
/// deleted. Everything a person changes about a pinboard or its pins asks here first. Imports do not, so
/// that they lose nothing.
fn board_locked(id: &str) -> bool {
    default_board(id).is_none() && !super::license::unlocked()
}

fn require_editable(board: &str) -> Result<(), String> {
    if board_locked(board) {
        return Err(LOCKED_BOARD.into());
    }
    Ok(())
}

const LOCKED_BOARD: &str = "Custom Pinboards need Dashflow Pro.";

/// The source app's pinboard palette, plus the extra hues of the Default Pinboards.
const BOARD_COLORS: [(&str, &str); 11] = [
    ("red", "#ff3b30"),
    ("orange", "#ff9500"),
    ("yellow", "#d5a000"),
    ("green", "#30b455"),
    ("blue", "#0a84ff"),
    ("purple", "#a000be"),
    ("pink", "#ff2d55"),
    ("gray", "#8e8e93"),
    ("cyan", "#00a4c4"),
    ("mint", "#00a68b"),
    ("indigo", "#5856d6"),
];

/// The colors new pinboards cycle through, by how many boards exist (the source app's `count % 5`).
const NEW_BOARD_COLORS: [&str; 5] = ["pink", "green", "orange", "indigo", "red"];

fn board_hex(color: &str) -> &'static str {
    BOARD_COLORS
        .iter()
        .find(|(name, _)| *name == color)
        .map_or("#8e8e93", |(_, hex)| hex)
}

/// What a board without a stored color shows: its built-in hue, else the cycle by position.
fn default_color(id: &str, position: usize) -> &'static str {
    match default_board(id) {
        Some(index) => DEFAULT_BOARDS[index].2,
        None => NEW_BOARD_COLORS[position % NEW_BOARD_COLORS.len()],
    }
}

/// The source app's `HistoryRetention`, as days. Calendar months and years are approximated.
pub(super) fn retention_days(key: &str) -> i64 {
    match key {
        "day" => 1,
        "week" => 7,
        "3months" => 90,
        "year" => 365,
        _ => 30,
    }
}

/// How far apart (seconds, either way) the capture times of a Universal Clipboard copy and the
/// copying Mac's own clip may be for the two to count as one copy. Universal Clipboard delivers
/// within seconds and the clocks are NTP synced; how late the synced clip arrives does not matter,
/// since both sides keep their own capture time.
const COPY_WINDOW: i64 = 5 * 60;

/// How long (seconds) a Universal Clipboard copy waits for the copying Mac's own clip before it is
/// uploaded itself. The copying Mac uploads seconds after its capture.
const PROMOTE_GRACE: i64 = 2 * 60;

/// A runaway guard for unpinned clips; the source app itself has no count limit.
const UNPINNED_LIMIT: i64 = 2000;

/// The newest clips a read of the history returns.
const SHOWN: usize = 60;

/// Whether clip `c` matches the search text `?2`. `?1` is the pinboard and `?3` whether the search also
/// looks inside images and PDFs, which needs the Pro Features: without them their stored text is kept,
/// but not read.
const MATCHES: &str = "(?2='' OR instr(lower(c.title||' '||c.text||' '||c.kind||' '||c.language||' '||c.color||' '||c.source),lower(?2))>0
     OR (?3 AND instr(lower(COALESCE((SELECT text FROM clip_text WHERE clip=c.id),'')),lower(?2))>0))";

/// Whether clip `c` is on the pinboard `?1`; every clip is in the history.
const ON_BOARD: &str =
    "(?1='clipboard' OR EXISTS(SELECT 1 FROM pins WHERE clip=c.id AND board=?1))";

/// The clipboard history holds the clips captured after this moment: the last 24 hours in Dashflow
/// Free, every clip with the Pro Features. Older clips stay stored, and a pinned one stays on its
/// pinboard. Only what a person sees is limited; capture, retention, sync and backups read every clip.
fn history_start() -> i64 {
    if super::license::unlocked() {
        i64::MIN
    } else {
        now() - 24 * 60 * 60
    }
}

/// The clip a view names by `id`. Refuses one that `history_start` hides everywhere, which a view may still
/// name from an earlier read.
fn visible_clip(db: &Connection, id: &str) -> Result<i64, String> {
    let id: i64 = id
        .parse()
        .map_err(|_| "This clipboard entry was removed.".to_string())?;
    let hidden: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE id=?1 AND captured<=?2
             AND id NOT IN (SELECT clip FROM pins))",
            [id, history_start()],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if hidden {
        return Err("Clips older than 24 hours need Dashflow Pro.".into());
    }
    Ok(id)
}

/// Removes unpinned clips past the retention cutoff, with their representations, and the link
/// metadata no remaining Link clip needs. Pinned clips never expire.
pub(super) fn prune(db: &Connection, retention: &str) -> Result<(), String> {
    let cutoff = now() - retention_days(retention) * 86400;
    db.execute(
        "DELETE FROM clips WHERE id NOT IN (SELECT clip FROM pins) AND (captured < ?1
         OR id NOT IN (SELECT id FROM clips ORDER BY captured DESC,id DESC LIMIT ?2))",
        params![cutoff, UNPINNED_LIMIT],
    )
    .map_err(|e| e.to_string())?;
    // A synced clip older than the retention is never stored, so its tombstone is no longer needed.
    db.execute("DELETE FROM clip_tombstones WHERE captured < ?1", [cutoff])
        .map_err(|e| e.to_string())?;
    remove_orphans(db)
}

/// Removes one clip with its representations, extracted text and pins. Queues nothing.
pub(super) fn remove_clip(db: &Connection, id: i64) -> Result<(), String> {
    for sql in [
        "DELETE FROM pins WHERE clip=?1",
        "DELETE FROM clip_reps WHERE clip=?1",
        "DELETE FROM clip_text WHERE clip=?1",
        "DELETE FROM clips WHERE id=?1",
    ] {
        db.execute(sql, [id]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Drops representations, pins, extracted text and link metadata whose clip no longer exists.
fn remove_orphans(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "DELETE FROM clip_reps WHERE clip NOT IN (SELECT id FROM clips);
         DELETE FROM clip_text WHERE clip NOT IN (SELECT id FROM clips);
         DELETE FROM pins WHERE clip NOT IN (SELECT id FROM clips);
         DELETE FROM link_meta WHERE url NOT IN (SELECT text FROM clips WHERE kind='Link');
         DELETE FROM sync_pending WHERE op='save' AND record_type='Clip'
           AND record_name NOT IN (SELECT uuid FROM clips);
         DELETE FROM sync_records WHERE record_type='Clip' AND record_name NOT IN (SELECT uuid FROM clips)
           AND record_name NOT IN (SELECT record_name FROM sync_pending WHERE op='delete');",
    )
    .map_err(|e| e.to_string())
}

/// The installed app's name for a bundle identifier, which names the clips recorded before the
/// bundle identifier was stored.
fn installed_name(bundle: &str) -> Option<String> {
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))
        .and_then(|url| url.path())
        .and_then(|path| {
            std::path::Path::new(&path.to_string())
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
}

type Looks = std::sync::Mutex<std::collections::HashMap<String, (String, String)>>;

/// Rasterizing icons and finding their color is too slow for every 500 ms read, so each app's
/// and each file's look is worked out once per run.
fn looks() -> &'static Looks {
    static LOOKS: std::sync::OnceLock<Looks> = std::sync::OnceLock::new();
    LOOKS.get_or_init(Default::default)
}

fn cached(key: String, make: impl FnOnce() -> (String, String)) -> (String, String) {
    if let Some(look) = looks().lock().ok().and_then(|l| l.get(&key).cloned()) {
        return look;
    }
    let look = make();
    if let Ok(mut l) = looks().lock() {
        l.insert(key, look.clone());
    }
    look
}

/// The card header's app icon, sharp at its large size, and its accent color: from the
/// installed app when the bundle is known, else from the icon stored with the clip.
fn app_look(bundle: &str, stored: &str) -> (String, String) {
    let key = if bundle.is_empty() {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        stored.hash(&mut hasher);
        format!("icon:{:x}", hasher.finish())
    } else {
        format!("app:{bundle}")
    };
    cached(key, || {
        let installed = (!bundle.is_empty())
            .then(|| {
                NSWorkspace::sharedWorkspace()
                    .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))
            })
            .flatten()
            .and_then(|url| url.path())
            .map(|path| NSWorkspace::sharedWorkspace().iconForFile(&path));
        let image = installed.or_else(|| images::from_data_url(stored));
        match image {
            Some(image) => (
                images::raster(&image, 160, 160),
                images::accent(&image).unwrap_or_else(|| NEUTRAL.into()),
            ),
            None => (stored.to_string(), NEUTRAL.into()),
        }
    })
}

/// The header of a clip from an unknown app.
const NEUTRAL: &str = "#8e8e93";

/// A File clip's location (the first file's path, home as `~`, or how many files) and the first
/// file's Finder icon.
fn file_look(text: &str) -> (String, String) {
    let urls: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    let Some(path) = urls.first().and_then(|u| web::file_path(u)) else {
        return (text.lines().next().unwrap_or("").to_string(), String::new());
    };
    let mut shown = path.to_string_lossy().into_owned();
    if let Some(home) = std::env::var_os("HOME").map(|h| h.to_string_lossy().into_owned())
        && let Some(rest) = shown.strip_prefix(&home)
    {
        shown = format!("~{rest}");
    }
    if urls.len() > 1 {
        shown = format!("{shown} and {} more", urls.len() - 1);
    }
    let icon = cached(format!("file:{}", path.display()), || {
        (images::app_icon_sized(&path, 160), String::new())
    })
    .0;
    (shown, icon)
}

/// The image's original format, from its richest stored representation.
fn image_format(uti: &str, text: &str) -> &'static str {
    let uti = if uti.is_empty() {
        text.split(' ').next().unwrap_or("")
    } else {
        uti
    };
    match uti {
        "public.jpeg" => "JPEG",
        "public.heic" => "HEIC",
        "com.compuserve.gif" => "GIF",
        "org.webmproject.webp" => "WebP",
        "public.png" => "PNG",
        "public.tiff" => "TIFF",
        _ => "",
    }
}

const DUPLICATE_BOARD: &str = "A pinboard with this name already exists.";

/// The source app's "abbreviated date, standard time", in the system locale.
pub(super) fn observed_at(captured: i64) -> String {
    use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle};
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::MediumStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    formatter
        .stringFromDate(&NSDate::dateWithTimeIntervalSince1970(captured as f64))
        .to_string()
}

fn utf8(data: &[u8]) -> String {
    String::from_utf8_lossy(data).into_owned()
}

/// The source app's `title(from:)`: the first non-empty line, at most 48 characters.
fn title_of(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("Text");
    if line.chars().count() > 48 {
        let head: String = line.chars().take(47).collect();
        format!("{head}\u{2026}")
    } else {
        line.to_string()
    }
}

/// `ByteCountFormatter` with the file style.
fn byte_count(bytes: i64) -> String {
    let value = bytes.max(0) as f64;
    if bytes == 0 {
        return "Zero KB".into();
    }
    if bytes < 1000 {
        return format!("{bytes} {}", if bytes == 1 { "byte" } else { "bytes" });
    }
    let (scaled, unit) = if value < 1e6 {
        (value / 1e3, "KB")
    } else if value < 1e9 {
        (value / 1e6, "MB")
    } else {
        (value / 1e9, "GB")
    };
    if unit == "KB" || scaled >= 100.0 {
        format!("{} {unit}", scaled.round() as i64)
    } else {
        let text = format!("{scaled:.1}");
        format!("{} {unit}", text.strip_suffix(".0").unwrap_or(&text))
    }
}

/// Every kind `describe` gives a clip.
pub(super) const KINDS: [&str; 8] = [
    "Text",
    "Rich Text",
    "Code",
    "Link",
    "Image",
    "Color",
    "File",
    "PDF",
];

pub(super) struct Entry {
    pub(super) kind: &'static str,
    pub(super) title: String,
    pub(super) text: String,
    pub(super) preview: String,
    pub(super) language: String,
    pub(super) pages: i64,
    pub(super) width: i64,
    pub(super) height: i64,
    pub(super) color: String,
}

impl Entry {
    fn new(kind: &'static str, title: String, text: String) -> Self {
        Entry {
            kind,
            title,
            text,
            preview: String::new(),
            language: String::new(),
            pages: 0,
            width: 0,
            height: 0,
            color: String::new(),
        }
    }
}

fn reps<'a>(items: &'a [Item], uti: &'a str) -> impl Iterator<Item = &'a [u8]> {
    items
        .iter()
        .flatten()
        .filter(move |rep| rep.uti == uti)
        .map(|rep| rep.data.as_slice())
}

fn first<'a>(items: &'a [Item], uti: &'a str) -> Option<&'a [u8]> {
    reps(items, uti).next()
}

/// The plain text of an RTF or RTFD representation, through the system importer.
fn attributed_text(uti: &str, data: &[u8]) -> Option<String> {
    let data = NSData::with_bytes(data);
    // SAFETY: Both initializers take the data and no document-attribute out pointer.
    let attributed = unsafe {
        if uti == "com.apple.flat-rtfd" {
            NSAttributedString::initWithRTFD_documentAttributes(
                NSAttributedString::alloc(),
                &data,
                None,
            )
        } else {
            NSAttributedString::initWithRTF_documentAttributes(
                NSAttributedString::alloc(),
                &data,
                None,
            )
        }
    }?;
    Some(attributed.string().to_string())
}

fn parsable(url: &str) -> bool {
    !url.is_empty()
        && !url.chars().any(char::is_whitespace)
        && objc2_foundation::NSURL::URLWithString(&NSString::from_str(url)).is_some()
}

fn link(url: &str) -> Entry {
    let title = web::host(url).unwrap_or_else(|| url.to_string());
    Entry::new("Link", title, url.to_string())
}

/// The text of a "Rich Text" clip that has none to show.
const WORDLESS: &str = "Rich text";

/// The source app's `makeEntry`: what a pasteboard payload is, in its order of precedence.
pub(super) fn describe(items: &[Item]) -> Entry {
    let plain = first(items, "public.utf8-plain-text")
        .map(utf8)
        .unwrap_or_default();
    let files: Vec<String> = reps(items, "public.file-url")
        .map(|data| utf8(data).trim_matches('\0').trim().to_string())
        .filter(|url| !url.is_empty())
        .collect();

    if let [url] = files.as_slice()
        && url
            .to_lowercase()
            .split(['?', '#'])
            .next()
            .is_some_and(|u| u.ends_with(".pdf"))
        && let Some(path) = web::file_path(url)
        && std::fs::metadata(&path).is_ok_and(|m| m.len() as usize <= MAX_PAYLOAD)
        && let Ok(bytes) = std::fs::read(&path)
        && let Some((thumbnail, pages)) = images::pdf_thumbnail(&bytes)
    {
        let mut entry = Entry::new("PDF", web::last_component(url), url.clone());
        entry.preview = images::png_url(&thumbnail);
        entry.pages = pages as i64;
        return entry;
    }
    if !files.is_empty() {
        let title = if let [url] = files.as_slice() {
            web::last_component(url)
        } else {
            format!("{} files", files.len())
        };
        return Entry::new("File", title, files.join("\n"));
    }
    if let Some(data) = first(items, "com.adobe.pdf")
        && let Some((thumbnail, pages)) = images::pdf_thumbnail(data)
    {
        let mut entry = Entry::new("PDF", "PDF Document".into(), "PDF document".into());
        entry.preview = images::png_url(&thumbnail);
        entry.pages = pages as i64;
        return entry;
    }
    for uti in [
        "public.png",
        "public.tiff",
        "public.jpeg",
        "public.heic",
        "com.compuserve.gif",
        "org.webmproject.webp",
    ] {
        let Some(data) = first(items, uti) else {
            continue;
        };
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(data)) else {
            continue;
        };
        let (width, height) = images::pixel_size(&image).unwrap_or((0, 0));
        let title = if width > 0 {
            format!("Image {width} \u{d7} {height}")
        } else {
            "Image".into()
        };
        let mut entry = Entry::new("Image", title, format!("{uti} image"));
        entry.preview = images::thumbnail(&image)
            .map(|png| images::png_url(&png))
            .unwrap_or_default();
        entry.width = width;
        entry.height = height;
        return entry;
    }
    if let Some(url) = first(items, "public.url")
        .map(|data| utf8(data).trim_matches('\0').trim().to_string())
        .filter(|url| parsable(url))
    {
        return link(&url);
    }
    let trimmed = plain.trim();
    if (trimmed.starts_with("http://") || trimmed.starts_with("https://")) && parsable(trimmed) {
        return link(trimmed);
    }
    let color = first(items, "com.apple.cocoa.pasteboard.color")
        .and_then(colors::decode)
        .or_else(|| colors::parse(&plain));
    if let Some(color) = color {
        let mut entry = Entry::new("Color", color.display.clone(), color.display.clone());
        entry.color = color.css();
        return entry;
    }
    if !plain.is_empty()
        && let Some(language) = code::detect(&plain)
    {
        let mut entry = Entry::new("Code", title_of(&plain), plain);
        entry.language = language.key().into();
        return entry;
    }
    for uti in ["com.apple.flat-rtfd", "public.rtf", "public.html"] {
        let Some(data) = first(items, uti) else {
            continue;
        };
        let text = if uti == "public.html" {
            let html = utf8(data);
            Some(web::html_text(&html))
                .filter(|t| !t.is_empty())
                .or(Some(html))
        } else {
            attributed_text(uti, data)
        };
        let text = text
            .filter(|t| !t.is_empty())
            .or_else(|| Some(plain.clone()).filter(|t| !t.is_empty()))
            .unwrap_or_else(|| WORDLESS.into());
        return Entry::new("Rich Text", title_of(&text), text);
    }
    if !plain.is_empty() {
        return Entry::new("Text", title_of(&plain), plain);
    }
    let bytes: usize = items.iter().flatten().map(|rep| rep.data.len()).sum();
    Entry::new(
        "Unsupported",
        "Unsupported clipboard data".into(),
        format!("{bytes} bytes"),
    )
}

/// Every supported representation of every item; items with none are dropped.
fn read_items(pb: &NSPasteboard) -> Vec<Item> {
    let Some(items) = pb.pasteboardItems() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let types: Vec<String> = item.types().iter().map(|t| t.to_string()).collect();
            let reps: Item = SUPPORTED
                .iter()
                .filter(|uti| types.iter().any(|t| t == **uti))
                .filter_map(|uti| {
                    item.dataForType(&NSString::from_str(uti))
                        .filter(|data| !data.is_empty())
                        .map(|data| Rep {
                            uti: (*uti).to_string(),
                            data: data.to_vec(),
                        })
                })
                .collect();
            (!reps.is_empty()).then_some(reps)
        })
        .collect()
}

// ----------------------------------------------------------------------------------------------
// Universal Clipboard copies
// ----------------------------------------------------------------------------------------------

/// Whether a clip's text alone identifies its content, for when one side has no stored payload.
/// Images ("public.png image"), PDF data ("PDF document"), rich text (whose text drops the
/// formatting) and unsupported data are defined by their payload, so they never match on text.
fn text_identifies(kind: &str, text: &str) -> bool {
    match kind {
        "Text" | "Code" | "Link" | "Color" | "File" => true,
        // A PDF file's text is its file URL.
        "PDF" => text.starts_with("file:"),
        _ => false,
    }
}

/// A SHA-256 of a payload (every item, type and bytes, each length-prefixed). It is stored in
/// tombstones, so it must stay the same across launches and app updates. `None` for no payload.
fn fingerprint(items: &[Item]) -> Option<Vec<u8>> {
    use sha2::Digest as _;
    if items.is_empty() {
        return None;
    }
    let mut hash = sha2::Sha256::new();
    hash.update((items.len() as u64).to_le_bytes());
    for item in items {
        hash.update((item.len() as u64).to_le_bytes());
        for rep in item {
            hash.update((rep.uti.len() as u64).to_le_bytes());
            hash.update(rep.uti.as_bytes());
            hash.update((rep.data.len() as u64).to_le_bytes());
            hash.update(&rep.data);
        }
    }
    Some(hash.finalize().to_vec())
}

/// What decides whether two clips are one copy: one made on another device, here once over
/// Universal Clipboard and once synced from the Mac it was copied on.
struct CopyKey {
    captured: i64,
    kind: String,
    text: String,
    fingerprint: Option<Vec<u8>>,
}

impl CopyKey {
    fn of(db: &Connection, id: i64) -> Result<Option<CopyKey>, String> {
        let Some((captured, kind, text)) = db
            .query_row(
                "SELECT captured,kind,text FROM clips WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        Ok(Some(CopyKey {
            captured,
            kind,
            text,
            fingerprint: fingerprint(&stored_items(db, id)?),
        }))
    }

    /// The one rule for both directions (a copy arriving after the synced clip, and a synced clip
    /// arriving after the copy) and for tombstones: the same kind and text, captured within
    /// `COPY_WINDOW` of each other, and the same payload when both store one. Without a payload on
    /// one side only a kind whose text identifies the content matches. When in doubt the two stay
    /// apart: a duplicate is recoverable, a lost clip is not.
    fn matches(&self, other: &CopyKey) -> bool {
        self.kind == other.kind
            && self.text == other.text
            && (self.captured - other.captured).abs() <= COPY_WINDOW
            && match (&self.fingerprint, &other.fingerprint) {
                (Some(a), Some(b)) => a == b,
                _ => text_identifies(&self.kind, &self.text),
            }
    }

    /// The (id, remote, uuid) of the clips other than `except`, with a `remote` state passing
    /// `states`, that are the same copy.
    fn copies(
        &self,
        db: &Connection,
        states: &str,
        except: i64,
    ) -> Result<Vec<(i64, i64, String)>, String> {
        let mut statement = db
            .prepare(&format!(
                "SELECT id,remote,uuid FROM clips WHERE kind=?1 AND text=?2
                 AND captured BETWEEN ?3 AND ?4 AND id<>?5 AND ({states})"
            ))
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map(
                params![
                    self.kind,
                    self.text,
                    self.captured - COPY_WINDOW,
                    self.captured + COPY_WINDOW,
                    except
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<(i64, i64, String)>, _>>()
            .map_err(|e| e.to_string())?;
        let mut copies = Vec::new();
        for row in rows {
            if CopyKey::of(db, row.0)?.is_some_and(|other| self.matches(&other)) {
                copies.push(row);
            }
        }
        Ok(copies)
    }

    /// Whether the user deleted this copy here (see `bury_copies`).
    fn buried(&self, db: &Connection) -> Result<bool, String> {
        let mut statement = db
            .prepare(
                "SELECT captured,kind,text,fingerprint FROM clip_tombstones
                 WHERE kind=?1 AND text=?2 AND captured BETWEEN ?3 AND ?4",
            )
            .map_err(|e| e.to_string())?;
        let tombstones = statement
            .query_map(
                params![
                    self.kind,
                    self.text,
                    self.captured - COPY_WINDOW,
                    self.captured + COPY_WINDOW
                ],
                |r| {
                    Ok(CopyKey {
                        captured: r.get(0)?,
                        kind: r.get(1)?,
                        text: r.get(2)?,
                        fingerprint: r.get(3)?,
                    })
                },
            )
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(tombstones.iter().any(|tombstone| self.matches(tombstone)))
    }
}

/// Records a tombstone for each Universal Clipboard copy matching `condition`; call before the
/// rows are removed. The copying Mac's own clip may arrive later, and the deletion must stick.
/// Tombstones stay until they pass the retention (`prune`): a copy can arrive from more than one
/// Mac.
fn bury_copies(
    db: &Connection,
    condition: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<(), String> {
    let mut statement = db
        .prepare(&format!(
            "SELECT id FROM clips WHERE remote<>0 AND {condition}"
        ))
        .map_err(|e| e.to_string())?;
    let ids = statement
        .query_map(rusqlite::params_from_iter(args.iter().copied()), |r| {
            r.get::<_, i64>(0)
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    for id in ids {
        if let Some(key) = CopyKey::of(db, id)? {
            db.execute(
                "INSERT INTO clip_tombstones(captured,kind,text,fingerprint) VALUES(?1,?2,?3,?4)",
                params![key.captured, key.kind, key.text, key.fingerprint],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// What `settle_synced` did.
pub(super) struct Settled {
    /// The synced clip stays.
    pub(super) kept: bool,
    /// A CloudKit delete was queued.
    pub(super) queued: bool,
}

/// A clip synced from another Mac was just stored as `id` under record `name`; `copy` when that
/// Mac uploaded it as a promoted Universal Clipboard copy, `pinned` when it carries pins.
///
/// Applying a record normally queues nothing, so nothing echoes back. This deliberately queues
/// CloudKit deletes, so every Mac ends up with one copy: for a synced clip that matches a
/// tombstone (the user deleted that copy here; a pinned clip was acted on elsewhere and stays),
/// for this Mac's promoted copies that give way to it, and for the loser between two promoted
/// copies of one copy (the larger record name loses, on every Mac alike). The caller must wake
/// the worker (`local_changed`) when anything was queued.
pub(super) fn settle_synced(
    db: &Connection,
    id: i64,
    name: &str,
    copy: bool,
    pinned: bool,
) -> Result<Settled, String> {
    let Some(key) = CopyKey::of(db, id)? else {
        return Ok(Settled {
            kept: false,
            queued: false,
        });
    };
    let copies = key.copies(db, "remote<>0", id)?;
    let beaten = (!pinned && key.buried(db)?)
        || (copy
            && copies
                .iter()
                .any(|(_, remote, uuid)| *remote == 2 && uuid.as_str() < name));
    if beaten {
        remove_clip(db, id)?;
        queue_change(db, name, "Clip", "delete")?;
        return Ok(Settled {
            kept: false,
            queued: true,
        });
    }
    let mut queued = false;
    for (copy_id, remote, uuid) in copies {
        if remote == 2 {
            queue_change(db, &uuid, "Clip", "delete")?;
            queued = true;
        }
        remove_clip(db, copy_id)?;
    }
    if copy {
        db.execute("UPDATE clips SET remote=2 WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
    }
    Ok(Settled { kept: true, queued })
}

/// Uploads the Universal Clipboard copies captured before `before - PROMOTE_GRACE` that no synced
/// clip replaced: they came from a device without Dashflow sync (an iPhone, or a Mac with sync
/// off). They stay marked as copies (`remote=2`), so the copying Mac's own clip still replaces
/// them if it arrives later. `before` is when a pull that succeeded started. Returns how many.
pub(super) fn promote_remote_copies(db: &Connection, before: i64) -> Result<usize, String> {
    let cutoff = before - PROMOTE_GRACE;
    let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
    if tracking() {
        transaction
            .execute(
                "INSERT OR REPLACE INTO sync_pending(record_name,record_type,op)
                 SELECT uuid,'Clip','save' FROM clips WHERE uuid<>'' AND remote=1 AND captured<?1",
                [cutoff],
            )
            .map_err(|e| e.to_string())?;
    }
    let promoted = transaction
        .execute(
            "UPDATE clips SET remote=2 WHERE remote=1 AND captured<?1",
            [cutoff],
        )
        .map_err(|e| e.to_string())?;
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(promoted)
}

fn same_payload(a: &[Item], b: &[Item]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.len() == y.len()
                && x.iter()
                    .zip(y)
                    .all(|(x, y)| x.uti == y.uti && x.data == y.data)
        })
}

/// The (id, captured) of the stored clips a new copy repeats, newest first. The same text is the same
/// clip, whatever app it came from and however it is formatted; a clip its text does not identify (an
/// image, PDF data, rich text with attachments) needs the same payload.
fn repeated(db: &Connection, entry: &Entry, items: &[Item]) -> Result<Vec<(i64, i64)>, String> {
    let written = match entry.kind {
        "Text" | "Rich Text" => entry.text != WORDLESS && !entry.text.contains('\u{fffc}'),
        _ => false,
    };
    let by_text = written || text_identifies(entry.kind, &entry.text);
    let size: usize = items.iter().flatten().map(|rep| rep.data.len()).sum();
    // The size is compared first, so a copied image does not read every stored one.
    let mut statement = db
        .prepare(
            "SELECT id,captured FROM clips c
             WHERE (kind=?1 OR (?3 AND kind IN ('Text','Rich Text'))) AND text=?2
             AND (?4 OR COALESCE((SELECT SUM(length(data)) FROM clip_reps WHERE clip=c.id),length(data))=?5)
             ORDER BY captured DESC,id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map(
            params![entry.kind, entry.text, written, by_text, size as i64],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<(i64, i64)>, _>>()
        .map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    for row in rows {
        if by_text || same_payload(&stored_items(db, row.0)?, items) {
            found.push(row);
        }
    }
    Ok(found)
}

/// Puts the clip `id`, just inserted, in the place of the `earlier` ones it repeats: it takes over their
/// pinboards, and they go, on every Mac. No tombstone: the content was not deleted, and one could remove
/// a later copy of it.
fn replace_clips(db: &Connection, id: i64, earlier: &[(i64, i64)]) -> Result<(), String> {
    for (old, _) in earlier {
        db.execute(
            "INSERT OR IGNORE INTO pins(clip,board) SELECT ?1,board FROM pins WHERE clip=?2",
            [id, *old],
        )
        .map_err(|e| e.to_string())?;
        queue_clip_deletes(db, "id=?1", &[old])?;
        remove_clip(db, *old)?;
    }
    Ok(())
}

/// The stored payload of a clip. Clips from before representations were kept hold one
/// `uti`/`data` pair on the clip row.
pub(super) fn stored_items(db: &Connection, id: i64) -> Result<Vec<Item>, String> {
    let mut statement = db
        .prepare("SELECT item,uti,data FROM clip_reps WHERE clip=?1 ORDER BY item,ord")
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                Rep {
                    uti: row.get(1)?,
                    data: row.get(2)?,
                },
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut items: Vec<(i64, Item)> = Vec::new();
    for row in rows {
        let (index, rep) = row.map_err(|e| e.to_string())?;
        match items.last_mut() {
            Some((last, item)) if *last == index => item.push(rep),
            _ => items.push((index, vec![rep])),
        }
    }
    if !items.is_empty() {
        return Ok(items.into_iter().map(|(_, item)| item).collect());
    }
    let legacy = db.query_row("SELECT uti,data FROM clips WHERE id=?1", [id], |row| {
        Ok(Rep {
            uti: row.get(0)?,
            data: row.get(1)?,
        })
    });
    Ok(match legacy {
        Ok(rep) if !rep.uti.is_empty() && !rep.data.is_empty() => vec![vec![rep]],
        _ => Vec::new(),
    })
}

/// A clip row as `capture` and the imports store it.
pub(super) struct Row {
    pub(super) captured: i64,
    pub(super) entry: Entry,
    pub(super) source: String,
    pub(super) icon: String,
    pub(super) bundle: String,
    /// A copy that came in over Universal Clipboard: stored with `remote=1` and not queued.
    pub(super) remote: bool,
}

/// Inserts a clip with its representations and queues it for iCloud (unless it is a Universal
/// Clipboard copy), inside the caller's transaction. Returns the new clip id.
pub(super) fn insert(db: &Connection, row: &Row, items: &[Item]) -> Result<i64, String> {
    let entry = &row.entry;
    db.execute(
        &format!("INSERT INTO clips(captured,kind,text,uti,data,preview,source,icon,title,language,pages,width,height,color,bundle,uuid,modified,remote) VALUES(?1,?2,?3,'',x'',?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,{UUID_SQL},?14,?15)"),
        params![row.captured, entry.kind, entry.text, entry.preview, row.source, row.icon, entry.title, entry.language, entry.pages, entry.width, entry.height, entry.color, row.bundle, now_ms(), row.remote],
    ).map_err(|e| e.to_string())?;
    let id = db.last_insert_rowid();
    for (index, item) in items.iter().enumerate() {
        for (order, rep) in item.iter().enumerate() {
            db.execute(
                "INSERT INTO clip_reps(clip,item,ord,uti,data) VALUES(?1,?2,?3,?4,?5)",
                params![id, index as i64, order as i64, rep.uti, rep.data],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    db.execute(
        "INSERT OR REPLACE INTO sync_pending(record_name,record_type,op) SELECT uuid,'Clip','save' FROM clips WHERE id=?1 AND ?2",
        params![id, tracking() && !row.remote],
    )
    .map_err(|e| e.to_string())?;
    Ok(id)
}

/// The id of the board named `name` (case-insensitive), created with `color` when missing.
pub(super) fn board_named(db: &Connection, name: &str, color: &str) -> Result<String, String> {
    let found: Option<String> = db
        .query_row(
            "SELECT id FROM boards WHERE lower(name)=lower(?1)",
            [name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = found {
        return Ok(id);
    }
    let id = new_board_id();
    insert_board(db, &id, name, color)?;
    Ok(id)
}

fn new_board_id() -> String {
    format!(
        "board-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

/// Creates a pinboard and queues it for iCloud, inside the caller's transaction.
fn insert_board(db: &Connection, id: &str, name: &str, color: &str) -> Result<(), String> {
    db.execute(
        "INSERT INTO boards(id,name,color,modified) VALUES(?1,?2,?3,?4)",
        params![id, free_board_name(db, name, id)?, color, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    queue_change(db, id, "Board", "save")
}

/// `wanted`, with a number behind it if another pinboard than `id` has that name, ignoring case.
pub(super) fn free_board_name(db: &Connection, wanted: &str, id: &str) -> Result<String, String> {
    let mut name = wanted.to_string();
    let mut n = 2;
    while name_taken(db, &name, id)? {
        name = format!("{wanted} {n}");
        n += 1;
    }
    Ok(name)
}

fn name_taken(db: &Connection, name: &str, except: &str) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM boards WHERE lower(name)=lower(?1) AND id<>?2)",
        params![name, except],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

fn board_exists(db: &Connection, id: &str) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM boards WHERE id=?1)",
        [id],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

/// The local id of a pinboard from a backup: the one with its id, else for a Custom Pinboard the one with
/// its name, else a new one. That keeps its id, so a deleted Default Pinboard comes back as one. Also
/// whether it is new.
pub(super) fn import_board(
    db: &Connection,
    id: &str,
    name: &str,
    color: &str,
) -> Result<(String, bool), String> {
    if board_exists(db, id)? {
        return Ok((id.into(), false));
    }
    // The id becomes an iCloud record name, so from a file only the known forms are taken.
    let own = id
        .strip_prefix("board-")
        .is_some_and(|n| (1..=32).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()));
    if default_board(id).is_none() {
        let known = name_taken(db, name, "")?;
        if known || !own {
            return Ok((board_named(db, name, color)?, !known));
        }
    }
    insert_board(db, id, name, color)?;
    Ok((id.into(), true))
}

/// Pins `clip` to `board`.
pub(super) fn pin(db: &Connection, clip: i64, board: &str) -> Result<(), String> {
    db.execute(
        "INSERT OR IGNORE INTO pins(clip,board) VALUES(?1,?2)",
        params![clip, board],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Pins a clip that was here before an import, so iCloud sends it again.
pub(super) fn pin_stored(db: &Connection, clip: i64, board: &str) -> Result<(), String> {
    pin(db, clip, board)?;
    touch_clips(db, "id=?1", &[&clip])
}

/// Opens (and creates or migrates) the clipboard database in `dir`.
pub(super) fn open(dir: &std::path::Path) -> Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }
    let db = Connection::open(dir.join("clipboard.sqlite3")).map_err(|e| e.to_string())?;
    // The iCloud sync worker holds a second connection, so a writer may have to wait for the other.
    db.busy_timeout(std::time::Duration::from_secs(10))
        .map_err(|e| e.to_string())?;
    // The shelf reads its cards again on every search and every poll: keep the pages it reads in
    // memory, and sort in memory rather than in a temporary file.
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA cache_size=-16384; PRAGMA temp_store=MEMORY;
        CREATE TABLE IF NOT EXISTS clips(id INTEGER PRIMARY KEY, captured INTEGER NOT NULL,
        kind TEXT NOT NULL, text TEXT NOT NULL, uti TEXT NOT NULL, data BLOB NOT NULL,
        preview TEXT NOT NULL, source TEXT NOT NULL, icon TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS clip_reps(clip INTEGER NOT NULL, item INTEGER NOT NULL,
        ord INTEGER NOT NULL, uti TEXT NOT NULL, data BLOB NOT NULL,
        PRIMARY KEY(clip,item,ord));
        CREATE TABLE IF NOT EXISTS link_meta(url TEXT PRIMARY KEY, title TEXT NOT NULL,
        icon TEXT NOT NULL, image TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS clip_text(clip INTEGER PRIMARY KEY, text TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS boards(id TEXT PRIMARY KEY,name TEXT NOT NULL UNIQUE);
        CREATE TABLE IF NOT EXISTS pins(clip INTEGER NOT NULL,board TEXT NOT NULL,PRIMARY KEY(clip,board));
        CREATE TABLE IF NOT EXISTS sync_records(record_name TEXT PRIMARY KEY, record_type TEXT NOT NULL,
        system_fields BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_state(id INTEGER PRIMARY KEY, data BLOB NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_pending(record_name TEXT NOT NULL, record_type TEXT NOT NULL,
        op TEXT NOT NULL, PRIMARY KEY(record_name,record_type));")
        .map_err(|e| e.to_string())?;
    migrate(&db)?;
    // Sync was switched on before: keep recording local changes even while it is off.
    if db
        .query_row("SELECT EXISTS(SELECT 1 FROM sync_state)", [], |r| {
            r.get::<_, bool>(0)
        })
        .unwrap_or(false)
    {
        track_changes(true);
    }
    Ok(db)
}

/// The privacy settings that decide what a copy may store and what a card may fetch.
#[derive(Clone, Copy)]
pub struct Privacy {
    /// Skip Confidential Content: copies marked concealed, such as passwords.
    pub confidential: bool,
    /// Skip Transient Content: copies marked transient or auto-generated.
    pub transient: bool,
    /// Download Link Previews; off shows link cards from the URL alone.
    pub previews: bool,
}

impl Clipboard {
    fn db(&mut self) -> Result<&Connection, String> {
        if self.db.is_none() {
            self.db = Some(open(&directory())?);
        }
        Ok(self.db.as_ref().unwrap())
    }

    fn capture(&mut self, excluded: &str, retention: &str, privacy: Privacy) -> Result<(), String> {
        let pb = NSPasteboard::generalPasteboard();
        if pb.accessBehavior() == NSPasteboardAccessBehavior::AlwaysDeny {
            return Err("Clipboard access is disabled in macOS Settings.".into());
        }
        let change = pb.changeCount();
        let Some(old) = self.change.replace(change) else {
            return Ok(());
        };
        if old == change {
            return Ok(());
        }
        // Exclusions come first: nothing below runs for an excluded or concealed copy.
        let source = NSWorkspace::sharedWorkspace().frontmostApplication();
        let bundle = source
            .as_ref()
            .and_then(|a| a.bundleIdentifier())
            .map(|s| s.to_string())
            .unwrap_or_default();
        if excluded
            .split([',', '\n'])
            .map(str::trim)
            .any(|s| !s.is_empty() && s == bundle)
        {
            return Ok(());
        }
        if let Some(types) = pb.types()
            && types.iter().any(|s| match s.to_string().as_str() {
                "org.nspasteboard.ConcealedType" => privacy.confidential,
                "org.nspasteboard.TransientType" | "org.nspasteboard.AutoGeneratedType" => {
                    privacy.transient
                }
                _ => false,
            })
        {
            return Ok(());
        }
        // Universal Clipboard marks what it brings from another device.
        let remote = pb.types().is_some_and(|types| {
            types
                .iter()
                .any(|s| s.to_string() == "com.apple.is-remote-clipboard")
        });
        let items = read_items(&pb);
        let size: usize = items.iter().flatten().map(|rep| rep.data.len()).sum();
        if items.is_empty() || size == 0 || size > MAX_PAYLOAD {
            return Ok(());
        }
        let entry = describe(&items);
        let source_name = source
            .as_ref()
            .and_then(|a| a.localizedName())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Unknown app".into());
        let icon = source
            .as_ref()
            .and_then(|a| a.bundleURL())
            .and_then(|u| u.path())
            .map(|p| images::app_icon(std::path::Path::new(&p.to_string())))
            .unwrap_or_default();
        let db = self.db()?;
        let captured = now();
        // Copying the newest clip again right away changes nothing.
        let newest: Option<(i64, i64)> = db
            .query_row(
                "SELECT id,captured FROM clips ORDER BY captured DESC,id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some((newest, at)) = newest
            && captured - at <= COPY_WINDOW
            && same_payload(&stored_items(db, newest)?, &items)
        {
            return Ok(());
        }
        // Any other clip with this content moves to the front, also one the history hides by its age.
        let earlier = repeated(db, &entry, &items)?;
        // With iCloud on, the copying Mac's own clip may already have synced here.
        if remote
            && tracking()
            && earlier
                .iter()
                .any(|(_, at)| (captured - at).abs() <= COPY_WINDOW)
        {
            return Ok(());
        }
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        let row = Row {
            captured,
            entry,
            source: source_name,
            icon,
            bundle,
            remote,
        };
        let id = insert(&transaction, &row, &items)?;
        replace_clips(&transaction, id, &earlier)?;
        transaction.commit().map_err(|e| e.to_string())?;
        prune(db, retention)?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    /// Stores the link metadata fetches that finished since the last call.
    fn store_links(&mut self) -> Result<(), String> {
        let results = links::take_results();
        if results.is_empty() {
            return Ok(());
        }
        let db = self.db()?;
        for (url, meta) in results {
            db.execute(
                "INSERT OR REPLACE INTO link_meta(url,title,icon,image) VALUES(?1,?2,?3,?4)",
                params![url, meta.title, meta.icon, meta.image],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Stores the text a background batch extracted from image and PDF clips. A clip removed
    /// meanwhile gets no row, so nothing outlives its clip.
    fn store_text(&mut self) -> Result<(), String> {
        let results = ocr::take_results();
        if results.is_empty() {
            return Ok(());
        }
        let transaction = self
            .db()?
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        for (id, text) in results {
            transaction
                .execute(
                    "INSERT OR REPLACE INTO clip_text(clip,text) SELECT id,?2 FROM clips WHERE id=?1",
                    params![id, text],
                )
                .map_err(|e| e.to_string())?;
        }
        transaction.commit().map_err(|e| e.to_string())
    }

    /// Hands the newest image and PDF clips without extracted text to a background batch, which
    /// also backfills history from before text extraction existed. Clips from apps that are
    /// excluded now are left alone, and so is everything while the clipboard module is off or the
    /// Pro Features are locked.
    fn schedule_text(&mut self, excluded: &str, native: &Native) -> Result<(), String> {
        let bundles: Vec<&str> = excluded
            .split([',', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let mut names: Option<Vec<String>> = None;
        let db = self.db()?;
        let mut statement = db
            .prepare(
                "SELECT id,kind,text,bundle,source FROM clips
                 WHERE kind IN ('Image','PDF') AND id NOT IN (SELECT clip FROM clip_text)
                 ORDER BY captured DESC,id DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([], |r| {
                Ok((
                    ocr::Job {
                        id: r.get(0)?,
                        kind: r.get(1)?,
                        text: r.get(2)?,
                    },
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut jobs = Vec::new();
        for row in rows {
            let (job, bundle, source) = row.map_err(|e| e.to_string())?;
            let skipped = if bundle.is_empty() {
                // Clips from before the bundle identifier was recorded match by installed name.
                let names = names.get_or_insert_with(|| {
                    bundles.iter().filter_map(|b| installed_name(b)).collect()
                });
                names.iter().any(|name| name.eq_ignore_ascii_case(&source))
            } else {
                bundles.contains(&bundle.as_str())
            };
            if !skipped {
                jobs.push(job);
                if jobs.len() as i64 == ocr::BATCH {
                    break;
                }
            }
        }
        drop(statement);
        ocr::start(directory().join("clipboard.sqlite3"), jobs, native);
        Ok(())
    }

    /// The view's `ClipboardSnapshot`: the newest matches, no notice, and what Dashflow Free left out of
    /// them: older matches, and the text inside images and PDFs.
    pub fn history(
        &mut self,
        query: &str,
        board: &str,
        excluded: &str,
        retention: &str,
        privacy: Privacy,
        native: &Native,
    ) -> Result<Value, String> {
        self.capture(excluded, retention, privacy)?;
        self.store_links()?;
        // Checked before storing: an idle worker has already pushed every result.
        let idle = !ocr::busy();
        self.store_text()?;
        // Asked on every read; a running batch asks before each clip.
        let inside = super::license::unlocked();
        if idle && inside && ocr::enabled() {
            self.schedule_text(excluded, native)?;
        }
        let db = self.db()?;
        // A shorter retention takes effect on the next read, not only on the next copy.
        prune(db, retention)?;
        // The 60 newest matches first, from `clips_search` alone: a row keeps its icon and preview
        // before the searched columns, so reading those from the table walks every row's overflow
        // pages. The card columns and their lookups are then read for those 60 rows only.
        let query = query.trim();
        // A pinboard shows its clips at any age.
        let start = if board == "clipboard" {
            history_start()
        } else {
            i64::MIN
        };
        let mut stmt = db.prepare(&format!("WITH hits AS MATERIALIZED (SELECT c.id FROM clips c
                WHERE c.captured>?4 AND {ON_BOARD} AND {MATCHES}
                ORDER BY c.captured DESC,c.id DESC LIMIT {SHOWN})
                SELECT c.id,c.captured,c.kind,c.text,c.preview,c.source,c.icon,c.title,c.language,c.pages,c.width,c.height,c.color,
                COALESCE((SELECT SUM(length(data)) FROM clip_reps WHERE clip=c.id),length(c.data)),
                EXISTS(SELECT 1 FROM pins WHERE clip=c.id),
                m.url,COALESCE(m.title,''),COALESCE(m.icon,''),COALESCE(m.image,''),
                COALESCE((SELECT group_concat(board,char(10)) FROM pins WHERE clip=c.id),''),
                c.bundle,
                CASE WHEN c.kind='Image' THEN COALESCE((SELECT uti FROM clip_reps WHERE clip=c.id AND uti IN
                    ('public.jpeg','public.heic','com.compuserve.gif','org.webmproject.webp','public.png','public.tiff')
                    ORDER BY CASE uti WHEN 'public.png' THEN 1 WHEN 'public.tiff' THEN 2 ELSE 0 END LIMIT 1),'') ELSE '' END
                FROM hits h JOIN clips c ON c.id=h.id LEFT JOIN link_meta m ON c.kind='Link' AND m.url=c.text
                ORDER BY c.captured DESC,c.id DESC")).map_err(|e|e.to_string())?;
        let mut unfetched: Vec<String> = Vec::new();
        let rows = stmt
            .query_map(params![board, query, inside, start], |r| {
                let id: i64 = r.get(0)?;
                let captured: i64 = r.get(1)?;
                let kind: String = r.get(2)?;
                let text: String = r.get(3)?;
                let preview: String = r.get(4)?;
                let source: String = r.get(5)?;
                let icon: String = r.get(6)?;
                let stored_title: String = r.get(7)?;
                let language: String = r.get(8)?;
                let pages: i64 = r.get(9)?;
                let width: i64 = r.get(10)?;
                let height: i64 = r.get(11)?;
                let color: String = r.get(12)?;
                let size: i64 = r.get(13)?;
                let pinned: bool = r.get(14)?;
                let fetched: Option<String> = r.get(15)?;
                // With Link Previews off, stored previews stay but cards show the URL alone.
                let preview_field = |i| -> rusqlite::Result<String> {
                    Ok(if privacy.previews {
                        r.get(i)?
                    } else {
                        String::new()
                    })
                };
                let link_title = preview_field(16)?;
                let link_icon = preview_field(17)?;
                let link_image = preview_field(18)?;
                let boards: String = r.get(19)?;
                let bundle: String = r.get(20)?;
                let format: String = r.get(21)?;
                let (icon, accent) = app_look(&bundle, &icon);
                let age = (now() - captured).max(0);
                let relative = if age < 60 {
                    "Just now".into()
                } else if age < 3600 {
                    format!("{} min ago", age / 60)
                } else if age < 86400 {
                    format!("{} hr ago", age / 3600)
                } else if age < 2 * 86400 {
                    "1 day ago".into()
                } else {
                    format!("{} days ago", age / 86400)
                };
                let is_link = kind == "Link";
                if is_link && fetched.is_none() && privacy.previews {
                    unfetched.push(text.clone());
                }
                let title = if stored_title.is_empty() {
                    title_of(&text)
                } else {
                    stored_title
                };
                let swatch = colors::parse(&color);
                let language = if kind == "Code" {
                    code::Language::from_key(&language)
                        .or_else(|| code::detect(&text))
                        .or(Some(code::Language::Generic))
                } else {
                    None
                };
                // The card shows the bare domain: google.com, not www.google.com.
                let host = if is_link {
                    web::host(&text)
                        .map(|h| h.strip_prefix("www.").map(str::to_string).unwrap_or(h))
                } else {
                    None
                };
                // The footer under the card's content, centred: characters for text, the language
                // for code. Images and PDFs show theirs as a pill over the preview; links and files
                // show a title and a location instead.
                let counted = matches!(kind.as_str(), "Text" | "Rich Text");
                let metadata = if let Some(language) = language {
                    language.name().to_string()
                } else if pages > 0 {
                    if pages == 1 {
                        "1 page".into()
                    } else {
                        format!("{pages} pages")
                    }
                } else if width > 0 && height > 0 {
                    let format = image_format(&format, &text);
                    if format.is_empty() {
                        format!("{width} \u{d7} {height}")
                    } else {
                        format!("{width} \u{d7} {height} \u{b7} {format}")
                    }
                } else if counted {
                    let count = text.chars().count();
                    if count == 1 {
                        "1 character".into()
                    } else {
                        format!("{count} characters")
                    }
                } else if kind == "Color" || is_link || kind == "File" {
                    String::new()
                } else {
                    byte_count(size)
                };
                let (path, file_icon) = if kind == "File" {
                    file_look(&text)
                } else {
                    (String::new(), String::new())
                };
                let runs = match language {
                    Some(language) => code::runs(language, &text)
                        .into_iter()
                        .enumerate()
                        .map(|(index, (run, color))| {
                            Value::record(vec![
                                Value::str(&index.to_string()),
                                Value::str(&run),
                                Value::str(color),
                            ])
                        })
                        .collect(),
                    None => Vec::new(),
                };
                let body: String = if language.is_some() {
                    String::new()
                } else {
                    text.chars().take(1200).collect()
                };
                Ok(Value::record(vec![
                    Value::str(&id.to_string()),
                    Value::str(&kind),
                    Value::str(&body),
                    Value::str(&preview),
                    Value::str(&source),
                    Value::str(&icon),
                    Value::str(&metadata),
                    Value::str(&relative),
                    Value::Bool(pinned),
                    Value::str(&title),
                    Value::str(&color),
                    Value::str(swatch.as_ref().map_or("", |s| s.contrast())),
                    Value::str(host.as_deref().unwrap_or("")),
                    Value::str(&link_title),
                    Value::str(&link_icon),
                    Value::str(&link_image),
                    Value::list(runs),
                    Value::list(
                        boards
                            .lines()
                            .filter(|id| !id.is_empty())
                            .map(Value::str)
                            .collect(),
                    ),
                    Value::str(&accent),
                    Value::str(&path),
                    Value::str(&file_icon),
                ]))
            })
            .map_err(|e| e.to_string())?;
        let entries = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        for url in unfetched {
            links::fetch(&url, native);
        }
        // Only where the 24 hours cut the list off, not where it is full anyway.
        let hidden = start > i64::MIN
            && entries.len() < SHOWN
            && db
                .query_row(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM clips c WHERE c.captured<=?4 AND {ON_BOARD} AND {MATCHES})"
                    ),
                    params![board, query, inside, start],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
        // An image or PDF of any age that the search did not find, whether or not its text would match.
        let unsearched = !inside
            && !query.is_empty()
            && entries.len() < SHOWN
            && db
                .query_row(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM clips c WHERE c.kind IN ('Image','PDF') AND {ON_BOARD} AND NOT {MATCHES})"
                    ),
                    params![board, query, inside],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
        Ok(Value::record(vec![
            Value::list(entries),
            Value::str(""),
            Value::Bool(hidden),
            Value::Bool(unsearched),
        ]))
    }

    /// The view's `Pinboards`: all of them, and whether a Default Pinboard is missing.
    pub fn boards(&mut self) -> Result<Value, String> {
        let mut s = self
            .db()?
            .prepare("SELECT id,name,color FROM boards ORDER BY rowid")
            .map_err(|e| e.to_string())?;
        let rows = s
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut rows = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        // A restored Default Pinboard returns to its place; Custom Pinboards follow by age.
        rows.sort_by_key(|(id, ..)| default_board(id).unwrap_or(DEFAULT_BOARDS.len()));
        let missing = DEFAULT_BOARDS
            .iter()
            .any(|(known, ..)| !rows.iter().any(|(id, ..)| id == known));
        let mut list = Vec::new();
        for (position, (id, name, color)) in rows.into_iter().enumerate() {
            let color = if BOARD_COLORS.iter().any(|(known, _)| *known == color) {
                color
            } else {
                default_color(&id, position).to_string()
            };
            list.push(Value::record(vec![
                Value::str(&id),
                Value::str(&name),
                Value::str(&color),
                Value::str(board_hex(&color)),
                Value::Bool(board_locked(&id)),
            ]));
        }
        Ok(Value::record(vec![Value::list(list), Value::Bool(missing)]))
    }

    /// The source app's `canAddPinboard`: the trimmed name is non-empty and no other pinboard has it, ignoring
    /// case. The unique index only catches exact matches.
    pub fn add_board(&mut self, name: &str) -> Result<(), String> {
        let id = new_board_id();
        require_editable(&id)?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err("Choose a name between 1 and 60 characters.".into());
        }
        let db = self.db()?;
        if name_taken(db, name, "")? {
            return Err(DUPLICATE_BOARD.into());
        }
        let count: i64 = db
            .query_row("SELECT COUNT(*) FROM boards", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let color = NEW_BOARD_COLORS[count as usize % NEW_BOARD_COLORS.len()];
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        insert_board(&transaction, &id, name, color)?;
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    /// Brings back every Default Pinboard the user deleted, empty and with its first name and color.
    pub fn restore_boards(&mut self) -> Result<(), String> {
        let db = self.db()?;
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        for (id, name, color) in DEFAULT_BOARDS {
            if !board_exists(&transaction, id)? {
                insert_board(&transaction, id, name, color)?;
            }
        }
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    /// The source app's `renamePinboard`: an empty name is ignored, any pinboard (Clipboard too) can be
    /// renamed. The source app's in-memory store never meets a duplicate; here it is an error to show.
    pub fn rename_board(&mut self, id: &str, name: &str) -> Result<(), String> {
        require_editable(id)?;
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        if name.chars().count() > 60 {
            return Err("Choose a name between 1 and 60 characters.".into());
        }
        let db = self.db()?;
        if name_taken(db, name, id)? {
            return Err(DUPLICATE_BOARD.into());
        }
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        transaction
            .execute(
                "UPDATE boards SET name=?2,modified=?3 WHERE id=?1",
                params![id, name, now_ms()],
            )
            .map_err(|_| DUPLICATE_BOARD.to_string())?;
        queue_change(&transaction, id, "Board", "save")?;
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    /// The source app's `deletePinboard`: the Clipboard board stays. The clips on the deleted board
    /// remain in history; only their pins to it go.
    pub fn delete_board(&mut self, id: &str) -> Result<(), String> {
        if id == "clipboard" {
            return Err("The Clipboard pinboard can't be deleted.".into());
        }
        require_editable(id)?;
        let db = self.db()?;
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        // The clips that lose this pin are saved again, so their `boards` list follows.
        touch_clips(
            &transaction,
            "id IN (SELECT clip FROM pins WHERE board=?1)",
            &[&id],
        )?;
        transaction
            .execute("DELETE FROM pins WHERE board=?1", [id])
            .map_err(|e| e.to_string())?;
        transaction
            .execute("DELETE FROM boards WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        queue_change(&transaction, id, "Board", "delete")?;
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    pub fn board_color(&mut self, id: &str, color: &str) -> Result<(), String> {
        require_editable(id)?;
        if !BOARD_COLORS.iter().any(|(name, _)| *name == color) {
            return Err("Choose one of the listed colors.".into());
        }
        let db = self.db()?;
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        transaction
            .execute(
                "UPDATE boards SET color=?2,modified=?3 WHERE id=?1",
                params![id, color, now_ms()],
            )
            .map_err(|e| e.to_string())?;
        queue_change(&transaction, id, "Board", "save")?;
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    /// The source app's `togglePin`: pins the clip to the pinboard, or unpins it when it already is.
    pub fn toggle_pin(&mut self, id: &str, board: &str) -> Result<(), String> {
        if board == "clipboard" {
            return Err("Choose a pinboard.".into());
        }
        require_editable(board)?;
        let db = self.db()?;
        let id = visible_clip(db, id)?;
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        let removed = transaction
            .execute(
                "DELETE FROM pins WHERE clip=?1 AND board=?2",
                params![id, board],
            )
            .map_err(|e| e.to_string())?;
        if removed == 0 {
            transaction.execute(
                "INSERT OR IGNORE INTO pins SELECT c.id,b.id FROM clips c JOIN boards b ON b.id=?2 WHERE c.id=?1",
                params![id, board],
            )
            .map_err(|e| e.to_string())?;
        }
        touch_clips(&transaction, "id=?1", &[&id])?;
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    /// The source app's "Inspect Clipboard Data": what Dashflow knows about a clip and every stored
    /// representation, grouped by type.
    pub fn inspect(&mut self, id: &str) -> Result<Value, String> {
        let db = self.db()?;
        let clip = visible_clip(db, id)?;
        let row = db
            .query_row(
                "SELECT captured,kind,text,source,language,color,pages,width,height FROM clips WHERE id=?1",
                [clip],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, i64>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, i64>(8)?,
                    ))
                },
            )
            .map_err(|_| "This clipboard entry was removed.".to_string())?;
        let (captured, kind, text, source, language, color, pages, width, height) = row;
        let items = stored_items(db, clip)?;
        let mut totals: Vec<(String, i64)> = Vec::new();
        for rep in items.iter().flatten() {
            match totals.iter_mut().find(|(uti, _)| *uti == rep.uti) {
                Some((_, bytes)) => *bytes += rep.data.len() as i64,
                None => totals.push((rep.uti.clone(), rep.data.len() as i64)),
            }
        }
        let size: i64 = totals.iter().map(|(_, bytes)| bytes).sum();
        let mut rows: Vec<(&str, String)> = vec![
            ("Inferred kind", kind.clone()),
            ("Observed at", observed_at(captured)),
            (
                "Observed source app",
                if source.is_empty() {
                    "Unavailable".into()
                } else {
                    source
                },
            ),
        ];
        if kind == "Link"
            && let Some(host) = web::host(&text)
        {
            rows.push(("Link host", host));
        }
        if kind == "Code" {
            let name = code::Language::from_key(&language)
                .or_else(|| code::detect(&text))
                .unwrap_or(code::Language::Generic)
                .name();
            rows.push(("Inferred code language", name.to_string()));
        }
        if let Some(swatch) = colors::parse(&color) {
            rows.push((
                "Parsed color",
                format!("{} ({})", swatch.display, swatch.hex()),
            ));
        }
        if width > 0 && height > 0 {
            rows.push((
                "Image dimensions",
                format!("{width} \u{d7} {height} pixels"),
            ));
        }
        if pages > 0 {
            rows.push(("PDF pages", pages.to_string()));
        }
        let extracted: i64 = db
            .query_row(
                "SELECT length(text) FROM clip_text WHERE clip=?1",
                [clip],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if extracted > 0 {
            rows.push(("Extracted text", format!("{extracted} characters")));
        }
        rows.push(("Captured size", byte_count(size)));
        Ok(Value::record(vec![
            Value::list(
                rows.into_iter()
                    .map(|(label, value)| {
                        Value::record(vec![Value::str(label), Value::str(&value)])
                    })
                    .collect(),
            ),
            Value::list(
                totals
                    .into_iter()
                    .map(|(uti, bytes)| {
                        Value::record(vec![
                            Value::str(&uti),
                            Value::str(&if bytes == 0 {
                                "Not captured".to_string()
                            } else {
                                byte_count(bytes)
                            }),
                        ])
                    })
                    .collect(),
            ),
        ]))
    }

    /// The explicit purge for newly excluded apps: removes every recorded clip from the listed
    /// bundle identifiers, with its representations, pins and link metadata. Excluding an app
    /// never calls this; only the Settings action does. Clips from before the bundle identifier
    /// was recorded are matched by the app's installed name instead.
    pub fn purge_apps(&mut self, excluded: &str) -> Result<i64, String> {
        let bundles: Vec<&str> = excluded
            .split([',', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if bundles.is_empty() {
            return Ok(0);
        }
        let db = self.db()?;
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut removed = 0usize;
        for bundle in bundles {
            bury_copies(&transaction, "bundle=?1", &[&bundle])?;
            queue_clip_deletes(&transaction, "bundle=?1", &[&bundle])?;
            removed += transaction
                .execute("DELETE FROM clips WHERE bundle=?1", [bundle])
                .map_err(|e| e.to_string())?;
            if let Some(name) = installed_name(bundle) {
                bury_copies(
                    &transaction,
                    "bundle='' AND lower(source)=lower(?1)",
                    &[&name],
                )?;
                queue_clip_deletes(
                    &transaction,
                    "bundle='' AND lower(source)=lower(?1)",
                    &[&name],
                )?;
                removed += transaction
                    .execute(
                        "DELETE FROM clips WHERE bundle='' AND lower(source)=lower(?1)",
                        [name],
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        remove_orphans(&transaction)?;
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(removed as i64)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        // Not a stored clip id: nothing to delete, as before.
        let Ok(id) = id.parse::<i64>() else {
            return Ok(());
        };
        let db = self.db()?;
        let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
        bury_copies(&transaction, "id=?1", &[&id])?;
        queue_clip_deletes(&transaction, "id=?1", &[&id])?;
        remove_clip(&transaction, id)?;
        remove_orphans(&transaction)?;
        transaction.commit().map_err(|e| e.to_string())?;
        super::cloud_sync::local_changed();
        Ok(())
    }

    /// The source app's `PasteService`: one pasteboard item per stored item, each with all of its
    /// representations, then the change count is adopted so the copy is not captured again.
    pub fn copy(&mut self, id: &str) -> Result<(), String> {
        let db = self.db()?;
        let id = visible_clip(db, id)?;
        let items = stored_items(db, id)?;
        if items.is_empty() {
            return Err("This clipboard entry was removed.".into());
        }
        let mut written: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = Vec::new();
        for item in &items {
            let pasteboard_item = NSPasteboardItem::new();
            for rep in item {
                if !pasteboard_item.setData_forType(
                    &NSData::with_bytes(&rep.data),
                    &NSString::from_str(&rep.uti),
                ) {
                    return Err("Couldn't write this item to the clipboard.".into());
                }
            }
            written.push(ProtocolObject::from_retained(pasteboard_item));
        }
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        if !pb.writeObjects(&NSArray::from_retained_slice(&written)) {
            return Err("Couldn't write this item to the clipboard.".into());
        }
        self.change = Some(pb.changeCount());
        Ok(())
    }
}

/// The clip with this capture time, kind and text, which an import skips, so importing twice adds nothing.
pub(super) fn stored(
    db: &Connection,
    captured: i64,
    kind: &str,
    text: &str,
) -> Result<Option<i64>, String> {
    db.query_row(
        "SELECT id FROM clips WHERE captured=?1 AND kind=?2 AND text=?3 LIMIT 1",
        params![captured, kind, text],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Ends an import: commits it, prunes the history to `retention`, tells iCloud, and returns how
/// many of the `added` clips the prune kept.
pub(super) fn finish_import(
    db: &Connection,
    transaction: rusqlite::Transaction<'_>,
    added: &[i64],
    retention: &str,
) -> Result<usize, String> {
    transaction.commit().map_err(|e| e.to_string())?;
    prune(db, retention)?;
    super::cloud_sync::local_changed();
    surviving(db, added)
}

/// How many of `ids` are still stored, after a prune may have dropped some.
fn surviving(db: &Connection, ids: &[i64]) -> Result<usize, String> {
    let mut kept = 0;
    for id in ids {
        let exists: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM clips WHERE id=?1)",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        kept += usize::from(exists);
    }
    Ok(kept)
}

fn image_uti(path: &std::path::Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("public.png"),
        "tif" | "tiff" => Some("public.tiff"),
        "jpg" | "jpeg" => Some("public.jpeg"),
        _ => None,
    }
}

/// Stores Raycast clipboard entries. Text keeps its plain text; an image keeps its file's bytes.
/// Pinned entries go to a "Pinned" board. Returns how many were added; an entry already present
/// (same capture second, kind and text) is skipped, so importing twice adds nothing.
pub(super) fn import_raycast(
    dir: &std::path::Path,
    clips: &[super::raycast::Clip],
    retention: &str,
) -> Result<usize, String> {
    let db = open(dir)?;
    let transaction = db.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut added = Vec::new();
    let mut pinned = None;
    for clip in clips {
        let rep = match (&clip.text, &clip.image) {
            (Some(text), _) => Rep {
                uti: "public.utf8-plain-text".into(),
                data: text.as_bytes().to_vec(),
            },
            (None, Some(image)) => {
                let path = std::path::Path::new(image);
                let (Some(uti), Ok(data)) = (image_uti(path), std::fs::read(path)) else {
                    continue;
                };
                Rep {
                    uti: uti.into(),
                    data,
                }
            }
            (None, None) => continue,
        };
        let items = vec![vec![rep]];
        let entry = describe(&items);
        let captured = clip.created / 1000;
        if stored(&transaction, captured, entry.kind, &entry.text)?.is_some() {
            continue;
        }
        let row = Row {
            captured,
            entry,
            source: "Raycast".into(),
            icon: String::new(),
            bundle: "com.raycast.macos".into(),
            remote: false,
        };
        let id = insert(&transaction, &row, &items)?;
        if clip.pinned {
            let board = match &pinned {
                Some(board) => board,
                None => pinned.insert(board_named(&transaction, "Pinned", "orange")?),
            };
            pin(&transaction, id, board)?;
        }
        added.push(id);
    }
    finish_import(&db, transaction, &added, retention)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raycast::Clip;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dashflow-clipboard-{name}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn raycast_entries_become_clips_and_pins() {
        let root = scratch("raycast");
        let image = root.join("shot.png");
        // A 1x1 PNG.
        let png = BASE64_PNG;
        std::fs::write(&image, base64_decode(png)).unwrap();
        // One clock reading, so the assertion below cannot straddle a second boundary.
        let start = now();
        let clips = [
            Clip {
                text: Some("pinned note".into()),
                image: None,
                created: (start - 60) * 1000,
                pinned: true,
            },
            Clip {
                text: None,
                image: Some(image.to_string_lossy().into_owned()),
                created: (start - 30) * 1000,
                pinned: false,
            },
        ];
        let dir = root.join("store");
        assert_eq!(import_raycast(&dir, &clips, "forever"), Ok(2));
        assert_eq!(import_raycast(&dir, &clips, "forever"), Ok(0));

        let db = open(&dir).unwrap();
        let rows: Vec<(i64, String, i64)> = db
            .prepare("SELECT id,kind,captured FROM clips ORDER BY captured")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            rows.iter()
                .map(|(_, kind, _)| kind.as_str())
                .collect::<Vec<_>>(),
            ["Text", "Image"]
        );
        assert_eq!(rows[0].2, start - 60);
        let text = stored_items(&db, rows[0].0).unwrap();
        assert_eq!(text[0][0].uti, "public.utf8-plain-text");
        assert_eq!(text[0][0].data, b"pinned note");
        let picture = stored_items(&db, rows[1].0).unwrap();
        assert_eq!(picture[0][0].uti, "public.png");
        assert_eq!(picture[0][0].data, base64_decode(BASE64_PNG));
        let pinned: Vec<(i64, String)> = db
            .prepare("SELECT p.clip,b.name FROM pins p JOIN boards b ON b.id=p.board")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(pinned, [(rows[0].0, "Pinned".to_string())]);
    }

    #[test]
    fn a_repeated_copy_replaces_every_earlier_one() {
        let root = scratch("repeated");
        let db = open(&root).unwrap();
        let payload = |reps: &[(&str, &[u8])]| -> Vec<Item> {
            vec![
                reps.iter()
                    .map(|(uti, data)| Rep {
                        uti: (*uti).into(),
                        data: data.to_vec(),
                    })
                    .collect(),
            ]
        };
        let copy = |captured: i64, items: &[Item]| {
            let entry = describe(items);
            let earlier = repeated(&db, &entry, items).unwrap();
            let row = Row {
                captured,
                entry,
                source: String::new(),
                icon: String::new(),
                bundle: String::new(),
                remote: false,
            };
            let id = insert(&db, &row, items).unwrap();
            (id, earlier)
        };
        let plain = payload(&[("public.utf8-plain-text", b"Hello there")]);
        let bold = payload(&[
            ("public.utf8-plain-text", b"Hello there"),
            ("public.html", b"<b>Hello there</b>"),
        ]);
        let other = payload(&[("public.utf8-plain-text", b"hello there")]);
        let png = base64_decode(BASE64_PNG);
        let image = payload(&[("public.png", &png)]);
        // Bytes after the end of a PNG are ignored: the same size and type, but another file.
        let longer = |last: u8| payload(&[("public.png", &[png.as_slice(), &[last]].concat())]);

        // Two copies of one text, as a history from before this rule holds them, on two pinboards.
        let (first, _) = copy(10, &plain);
        let (second, _) = copy(20, &bold);
        pin(&db, first, "links").unwrap();
        pin(&db, second, "code").unwrap();
        assert_eq!(copy(30, &other).1, []);
        let (third, earlier) = copy(40, &plain);
        assert_eq!(earlier, [(second, 20), (first, 10)]);
        replace_clips(&db, third, &earlier).unwrap();
        let left: Vec<(i64, Option<String>)> = db
            .prepare(
                "SELECT captured,(SELECT group_concat(board) FROM (SELECT board FROM pins WHERE clip=c.id ORDER BY board))
                 FROM clips c ORDER BY captured",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(left, [(30, None), (40, Some("code,links".into()))]);

        // Images are told apart by their bytes: every PNG has the same text.
        let (shot, _) = copy(50, &image);
        let (one, earlier) = copy(60, &longer(1));
        assert_eq!(earlier, []);
        assert_eq!(copy(70, &longer(2)).1, []);
        assert_eq!(copy(80, &longer(1)).1, [(one, 60)]);
        assert_eq!(copy(90, &image).1, [(shot, 50)]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    const BASE64_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

    fn base64_decode(text: &str) -> Vec<u8> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .unwrap()
    }
}
