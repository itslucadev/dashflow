//! Local text for image and PDF clips: Vision OCR for images, PDFKit text for PDFs.
//!
//! Everything is on device (`VNRecognizeTextRequest` and `PDFDocument` never touch the network).
//! Only clips already stored are processed, so the capture-time exclusion filter has run first;
//! a clip from an app excluded since is skipped too. Work runs on a low-priority background
//! thread, one batch at a time, and never on the data thread that serves the shelf. A generation
//! counter cancels it when the clipboard module is turned off: queued jobs are dropped and a job in
//! flight is discarded when it finishes. Without the Pro Features `Clipboard::history` starts no batch;
//! one that is running when they end leaves out the clips it has not begun, for a batch after unlocking.
//!
//! Neither framework has a Rust binding, so they are reached through the Objective-C runtime.
use exact_runner::Native;
use objc2::{
    msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSString, NSURL};
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

unsafe extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
    fn dlopen(path: *const std::ffi::c_char, mode: i32) -> *mut std::ffi::c_void;
}

const RTLD_LAZY: i32 = 1;

/// Loads Vision and PDFKit by path. Nothing references their symbols (classes are looked up by
/// name), so a `#[link]` would be dropped by the linker and the classes would never register.
fn load_frameworks() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for path in [
            c"/System/Library/Frameworks/Vision.framework/Vision",
            c"/System/Library/Frameworks/PDFKit.framework/PDFKit",
        ] {
            // SAFETY: A system framework path; the handle is intentionally kept open for the process.
            unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
        }
    });
}

/// Announced when a batch finished, so the shelf asks again and stores the text.
pub const TOPIC: &str = "clipboard.text";

/// Clips handed to one background batch; the next batch starts when this one has been stored.
pub const BATCH: i64 = 6;

/// Extracted text kept per clip. A long PDF is searchable by its first pages.
const MAX_CHARS: usize = 200_000;
const MAX_PAYLOAD: u64 = 64 * 1024 * 1024;
const QOS_CLASS_UTILITY: u32 = 0x11;

static ENABLED: AtomicBool = AtomicBool::new(true);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static RESULTS: Mutex<Vec<(i64, String)>> = Mutex::new(Vec::new());

/// Clips queued or being processed in the current generation.
fn queued() -> &'static Mutex<HashSet<i64>> {
    static SET: OnceLock<Mutex<HashSet<i64>>> = OnceLock::new();
    SET.get_or_init(Mutex::default)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Turns the background work on or off with the clipboard module. Off drops everything queued
/// and makes the batch in flight discard its result; on lets the next history read backfill.
pub fn set_enabled(on: bool) {
    if ENABLED.swap(on, Ordering::SeqCst) != on || !on {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        lock(queued()).clear();
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

/// True while a batch is queued or running.
pub fn busy() -> bool {
    !lock(queued()).is_empty()
}

/// Finished extractions not yet stored: clip id and its text (empty when the clip has none).
pub fn take_results() -> Vec<(i64, String)> {
    std::mem::take(&mut *lock(&RESULTS))
}

pub struct Job {
    pub id: i64,
    pub kind: String,
    /// The clip's text column: a file URL for a PDF copied as a file.
    pub text: String,
}

/// Runs the jobs on a background thread, reading each clip's bytes from its own read-only
/// connection to `database`.
pub fn start(database: PathBuf, jobs: Vec<Job>, native: &Native) {
    if jobs.is_empty() || !enabled() {
        return;
    }
    let generation = GENERATION.load(Ordering::SeqCst);
    lock(queued()).extend(jobs.iter().map(|job| job.id));
    let native = native.clone();
    let spawned = std::thread::Builder::new()
        .name("clipboard-text".into())
        .spawn(move || {
            // SAFETY: Lowers the priority of this thread only.
            unsafe { pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0) };
            load_frameworks();
            run(&database, jobs, generation, &native);
        });
    if spawned.is_err() {
        lock(queued()).clear();
    }
}

fn current(generation: u64) -> bool {
    enabled() && GENERATION.load(Ordering::SeqCst) == generation
}

fn run(database: &PathBuf, jobs: Vec<Job>, generation: u64, native: &Native) {
    let db = Connection::open_with_flags(
        database,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok();
    for job in jobs {
        if !current(generation) {
            return;
        }
        // Pro ended meanwhile: the clip stays without text.
        if !super::license::unlocked() {
            lock(queued()).remove(&job.id);
            continue;
        }
        // A clip that cannot be read is recorded as having no text, so it is not retried forever.
        let text = db
            .as_ref()
            .and_then(|db| autoreleasepool(|_| extract(db, &job)))
            .unwrap_or_default();
        if !current(generation) {
            return;
        }
        lock(&RESULTS).push((job.id, text));
        lock(queued()).remove(&job.id);
    }
    // Also when every clip was left out: unlocked again since, the next read starts the next batch.
    if current(generation) {
        native.changed(TOPIC);
    }
}

fn extract(db: &Connection, job: &Job) -> Option<String> {
    let text = match job.kind.as_str() {
        "Image" => {
            let items = super::clipboard::stored_items(db, job.id).ok()?;
            let data = [
                "public.png",
                "public.tiff",
                "public.jpeg",
                "public.heic",
                "com.compuserve.gif",
                "org.webmproject.webp",
            ]
            .iter()
            .find_map(|uti| {
                items
                    .iter()
                    .flatten()
                    .find(|rep| rep.uti == *uti)
                    .map(|rep| rep.data.as_slice())
            })?;
            recognize(data)?
        }
        "PDF" => {
            if let Some(path) = job
                .text
                .starts_with("file:")
                .then(|| super::web::file_path(&job.text))
                .flatten()
            {
                if std::fs::metadata(&path).ok()?.len() > MAX_PAYLOAD {
                    return None;
                }
                pdf_text(PdfSource::File(&path.to_string_lossy()))?
            } else {
                let items = super::clipboard::stored_items(db, job.id).ok()?;
                let data = items
                    .iter()
                    .flatten()
                    .find(|rep| rep.uti == "com.adobe.pdf")
                    .map(|rep| rep.data.as_slice())?;
                pdf_text(PdfSource::Data(data))?
            }
        }
        _ => return None,
    };
    Some(text.chars().take(MAX_CHARS).collect())
}

/// Vision text recognition, accurate level, language correction on, automatic language detection
/// where the system supports it. Lines come back in Vision's reading order.
fn recognize(data: &[u8]) -> Option<String> {
    let handler_class = AnyClass::get(c"VNImageRequestHandler")?;
    let request_class = AnyClass::get(c"VNRecognizeTextRequest")?;
    let data = NSData::with_bytes(data);
    let options = NSDictionary::<NSString, AnyObject>::new();
    // SAFETY: Documented Vision selectors with the documented argument and return types.
    unsafe {
        let allocated: Allocated<AnyObject> = msg_send![handler_class, alloc];
        let handler: Option<Retained<AnyObject>> =
            msg_send![allocated, initWithData: &*data, options: &*options];
        let handler = handler?;
        let request: Retained<AnyObject> = msg_send![request_class, new];
        // VNRequestTextRecognitionLevelAccurate
        let _: () = msg_send![&*request, setRecognitionLevel: 0isize];
        let _: () = msg_send![&*request, setUsesLanguageCorrection: true];
        let detects: bool =
            msg_send![&*request, respondsToSelector: objc2::sel!(setAutomaticallyDetectsLanguage:)];
        if detects {
            let _: () = msg_send![&*request, setAutomaticallyDetectsLanguage: true];
        }
        let requests = NSArray::<AnyObject>::from_slice(&[&*request]);
        let performed: Result<(), Retained<NSError>> =
            msg_send![&*handler, performRequests: &*requests, error: _];
        performed.ok()?;
        let results: Option<Retained<NSArray<AnyObject>>> = msg_send![&*request, results];
        let mut lines: Vec<String> = Vec::new();
        for observation in results?.iter() {
            let candidates: Option<Retained<NSArray<AnyObject>>> =
                msg_send![&*observation, topCandidates: 1usize];
            let Some(candidate) = candidates.and_then(|c| c.firstObject()) else {
                continue;
            };
            let string: Option<Retained<NSString>> = msg_send![&*candidate, string];
            if let Some(line) = string
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
            {
                lines.push(line);
            }
        }
        Some(lines.join("\n"))
    }
}

enum PdfSource<'a> {
    Data(&'a [u8]),
    File(&'a str),
}

/// The text layer of a PDF through PDFKit. A scanned PDF without one yields an empty string.
fn pdf_text(source: PdfSource) -> Option<String> {
    let class = AnyClass::get(c"PDFDocument")?;
    // SAFETY: Documented PDFKit selectors with the documented argument and return types.
    unsafe {
        let allocated: Allocated<AnyObject> = msg_send![class, alloc];
        let document: Option<Retained<AnyObject>> = match source {
            PdfSource::Data(bytes) => {
                let data = NSData::with_bytes(bytes);
                msg_send![allocated, initWithData: &*data]
            }
            PdfSource::File(path) => {
                let url = NSURL::fileURLWithPath(&NSString::from_str(path));
                msg_send![allocated, initWithURL: &*url]
            }
        };
        let document = document?;
        let string: Option<Retained<NSString>> = msg_send![&*document, string];
        Some(string.map(|s| s.to_string()).unwrap_or_default())
    }
}
