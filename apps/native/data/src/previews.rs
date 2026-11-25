//! ScreenCaptureKit window thumbnails, with WindowServer's private capture for windows SCK cannot
//! reach (other Spaces, inactive fullscreen Spaces, minimized). No prompt, capture or polling without permission.
//!
//! This follows Switchy's thumbnail cache (`ThumbnailsStore`, `Window.refreshThumbnail`):
//!
//! - images are keyed by CGWindowID, so two windows with the same title each get their own;
//! - the cache is a least recently used store with a budget (20 images and 32 MiB) that never
//!   evicts the image just stored or a window currently listed;
//! - a separate full-size cache keeps only the selected window and its two neighbors on each side
//!   (at most 10 images and 64 MiB) for the preview panel;
//! - captures are throttled per window and stored one by one as they finish, so tiles fill in
//!   incrementally while the switcher is open;
//! - a capture that came back clearly smaller than asked for (a window that was still animating)
//!   is retried up to three times, 0.25 s apart;
//! - after the switcher closes and stays idle, the full-size cache is dropped and the rest trimmed.
use block2::RcBlock;
use objc2::AllocAnyThread;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSDictionary, NSError, NSSize};
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex, MutexGuard},
    time::{Duration, Instant},
};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
}

/// Switchy keeps at most this many tile thumbnails and bytes.
const THUMB_COUNT: usize = 20;
const THUMB_BYTES: usize = 32 * 1024 * 1024;
/// The preview panel's full-size frames: the selected window and two neighbors on each side.
const FULL_COUNT: usize = 10;
const FULL_BYTES: usize = 64 * 1024 * 1024;
/// A window is captured again no sooner than this (tiles), or this (the previewed window).
const THUMB_THROTTLE: Duration = Duration::from_millis(1000);
const FULL_THROTTLE: Duration = Duration::from_millis(500);
/// Partial frames are retried this often, this far apart.
const RETRIES: u8 = 3;
const RETRY_DELAY: Duration = Duration::from_millis(250);
/// A capture under this share of the requested size counts as a partial frame.
const PARTIAL: f64 = 0.9;
/// After this long without a request the caches are trimmed.
const IDLE: Duration = Duration::from_secs(30);
/// Tile thumbnails fit this box; previews are captured at the window's retina size, capped here.
const THUMB_BOX: (f64, f64) = (640.0, 400.0);
const FULL_EDGE: f64 = 2560.0;

struct Stored {
    url: String,
    used: u64,
}

/// A byte and count budgeted least recently used store of data URLs.
struct Cache {
    map: HashMap<u32, Stored>,
    bytes: usize,
    max_count: usize,
    max_bytes: usize,
}

impl Cache {
    fn new(max_count: usize, max_bytes: usize) -> Self {
        Self {
            map: HashMap::new(),
            bytes: 0,
            max_count,
            max_bytes,
        }
    }

    fn get(&mut self, wid: u32, tick: u64) -> Option<String> {
        let stored = self.map.get_mut(&wid)?;
        stored.used = tick;
        Some(stored.url.clone())
    }

    fn insert(&mut self, wid: u32, url: String, tick: u64, protected: &HashSet<u32>) {
        self.bytes += url.len();
        if let Some(old) = self.map.insert(wid, Stored { url, used: tick }) {
            self.bytes -= old.url.len();
        }
        while self.map.len() > self.max_count || self.bytes > self.max_bytes {
            // Never the image just stored, and never a window that is still on screen.
            let Some(victim) = self
                .map
                .iter()
                .filter(|(id, _)| **id != wid && !protected.contains(id))
                .min_by_key(|(_, stored)| stored.used)
                .map(|(id, _)| *id)
            else {
                break;
            };
            if let Some(old) = self.map.remove(&victim) {
                self.bytes -= old.url.len();
            }
        }
    }

    fn trim_to(&mut self, keep: usize) {
        while self.map.len() > keep {
            let Some(victim) = self
                .map
                .iter()
                .min_by_key(|(_, stored)| stored.used)
                .map(|(id, _)| *id)
            else {
                break;
            };
            if let Some(old) = self.map.remove(&victim) {
                self.bytes -= old.url.len();
            }
        }
    }

    fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }
}

struct State {
    thumbs: Cache,
    full: Cache,
    /// When each window was last asked for, per kind, for the per-window throttle.
    asked: HashMap<(u32, bool), Instant>,
    retries: HashMap<(u32, bool), u8>,
    tick: u64,
    /// The windows the switcher lists right now; their thumbnails are never evicted.
    listed: HashSet<u32>,
    /// The previewed window and its neighbors; their full-size frames are never evicted.
    neighbors: HashSet<u32>,
    /// Bumped on every request so an idle timer can tell nothing has happened since it started.
    activity: u64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        thumbs: Cache::new(THUMB_COUNT, THUMB_BYTES),
        full: Cache::new(FULL_COUNT, FULL_BYTES),
        asked: HashMap::new(),
        retries: HashMap::new(),
        tick: 0,
        listed: HashSet::new(),
        neighbors: HashSet::new(),
        activity: 0,
    })
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy)]
struct Job {
    wid: u32,
    full: bool,
}

impl Job {
    /// The pixel size to ask ScreenCaptureKit for a window of `frame` points.
    fn size(self, frame: (f64, f64)) -> (usize, usize) {
        let (w, h) = (frame.0.max(1.0), frame.1.max(1.0));
        let scale = if self.full {
            2.0_f64.min(FULL_EDGE / w.max(h))
        } else {
            (THUMB_BOX.0 / w).min(THUMB_BOX.1 / h).min(2.0)
        };
        (
            (w * scale).round().max(1.0) as usize,
            (h * scale).round().max(1.0) as usize,
        )
    }
}

#[derive(Default)]
pub struct Previews;

impl Previews {
    pub fn allowed() -> bool {
        unsafe { CGPreflightScreenCaptureAccess() }
    }

    /// The tile thumbnail of a window, or nothing while it has none yet.
    pub fn image(&self, wid: u32) -> String {
        let mut state = state();
        state.tick += 1;
        let tick = state.tick;
        state.thumbs.get(wid, tick).unwrap_or_default()
    }

    /// Captures the windows the switcher lists, each at most once per second. Results are stored
    /// one by one as they arrive, so the next catalog refresh shows whatever has finished.
    pub fn request(&mut self, wanted: Vec<u32>) {
        if !Self::allowed() {
            return;
        }
        let jobs: Vec<Job> = {
            let mut state = state();
            state.activity += 1;
            state.listed = wanted.iter().copied().filter(|w| *w != 0).collect();
            let now = Instant::now();
            wanted
                .into_iter()
                .filter(|wid| *wid != 0)
                .filter(|wid| {
                    let key = (*wid, false);
                    let due = state
                        .asked
                        .get(&key)
                        .is_none_or(|t| now.duration_since(*t) >= THUMB_THROTTLE);
                    if due {
                        state.asked.insert(key, now);
                    }
                    due
                })
                .map(|wid| Job { wid, full: false })
                .collect()
        };
        fetch(jobs);
    }
}

/// Captures the previewed window at full size, then the windows beside it (two on each side) so
/// stepping the selection finds a frame ready.
pub fn request_full(selected: u32, neighbors: &[u32]) {
    if !Previews::allowed() {
        return;
    }
    let jobs: Vec<Job> = {
        let mut state = state();
        state.activity += 1;
        state.neighbors = neighbors.iter().copied().filter(|w| *w != 0).collect();
        state.neighbors.insert(selected);
        let now = Instant::now();
        std::iter::once(selected)
            .chain(neighbors.iter().copied())
            .filter(|wid| *wid != 0)
            .filter(|wid| {
                let key = (*wid, true);
                let due = state
                    .asked
                    .get(&key)
                    .is_none_or(|t| now.duration_since(*t) >= FULL_THROTTLE);
                if due {
                    state.asked.insert(key, now);
                }
                due
            })
            .map(|wid| Job { wid, full: true })
            .collect()
    };
    fetch(jobs);
}

/// The image the preview panel shows: the full-size frame, else the tile thumbnail upscaled.
pub fn best(wid: u32) -> String {
    let mut state = state();
    state.tick += 1;
    let tick = state.tick;
    state
        .full
        .get(wid, tick)
        .or_else(|| state.thumbs.get(wid, tick))
        .unwrap_or_default()
}

/// The switcher closed: after a quiet spell drop the full-size frames and trim the thumbnails,
/// as Switchy's idle eviction does.
pub fn idle() {
    let seen = {
        let mut state = state();
        state.activity += 1;
        state.neighbors.clear();
        state.activity
    };
    std::thread::spawn(move || {
        std::thread::sleep(IDLE);
        let mut state = state();
        if state.activity == seen {
            state.full.clear();
            state.thumbs.trim_to(THUMB_COUNT / 2);
            state.asked.clear();
            state.retries.clear();
        }
    });
}

fn fetch(jobs: Vec<Job>) {
    if jobs.is_empty() {
        return;
    }
    let completion = RcBlock::new(
        move |content: *mut SCShareableContent, _error: *mut NSError| {
            let windows = unsafe { content.as_ref() }.map(|content| unsafe { content.windows() });
            for job in &jobs {
                match windows.as_ref().and_then(|windows| {
                    windows
                        .iter()
                        .find(|window| unsafe { window.windowID() } == job.wid)
                }) {
                    Some(window) => capture(&window, *job),
                    None => fallback(*job),
                }
            }
        },
    );
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true, false, &completion);
    }
}

fn capture(window: &SCWindow, job: Job) {
    let frame = unsafe { window.frame() };
    let (width, height) = job.size((frame.size.width, frame.size.height));
    let filter = unsafe {
        SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), window)
    };
    let config = unsafe { SCStreamConfiguration::new() };
    unsafe {
        config.setWidth(width);
        config.setHeight(height);
        config.setPreservesAspectRatio(true);
        config.setShowsCursor(false);
        config.setIgnoreShadowsSingleWindow(true);
    }
    let got = RcBlock::new(move |image: *mut CGImage, _error: *mut NSError| {
        // ScreenCaptureKit cannot capture a window on another Space or in an inactive
        // fullscreen Space (SCStreamError -3811); WindowServer's private capture can.
        let Some(image) = (unsafe { image.as_ref() }) else {
            fallback(job);
            return;
        };
        let (got_w, got_h) = (
            CGImage::width(Some(image)) as f64,
            CGImage::height(Some(image)) as f64,
        );
        let partial = got_w < width as f64 * PARTIAL || got_h < height as f64 * PARTIAL;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), image);
        let Some(bytes) = (unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }) else {
            return;
        };
        deliver(job, super::images::png_url(&bytes.to_vec()), partial);
    });
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&got),
        );
    }
}

/// Captures through `CGSHWCaptureWindowList`, which always returns a full Retina raster, then
/// fits it to the job's size as Switchy's pre-macOS-26 path does.
fn fallback(job: Job) {
    // The capture is synchronous and blocks forever when run on ScreenCaptureKit's callback
    // queue, so it gets its own thread (Switchy runs it on its screenshots queue).
    std::thread::spawn(move || fallback_now(job));
}

fn fallback_now(job: Job) {
    let Some(image) = super::switcher::spaces::capture(job.wid) else {
        return;
    };
    let (pw, ph) = (
        CGImage::width(Some(&image)) as f64,
        CGImage::height(Some(&image)) as f64,
    );
    if pw < 1.0 || ph < 1.0 {
        return;
    }
    let (width, height) = job.size((pw / 2.0, ph / 2.0));
    let ns = NSImage::initWithCGImage_size(NSImage::alloc(), &image, NSSize::new(pw, ph));
    let url = super::images::raster(&ns, width, height);
    if !url.is_empty() {
        deliver(job, url, false);
    }
}

/// Stores a finished capture, or schedules a retry for a partial frame.
fn deliver(job: Job, url: String, partial: bool) {
    let retry = {
        let mut state = state();
        let key = (job.wid, job.full);
        let attempts = state.retries.get(&key).copied().unwrap_or(0);
        if partial && attempts < RETRIES {
            // A partial frame is not stored; the next try replaces it.
            state.retries.insert(key, attempts + 1);
            true
        } else {
            state.retries.remove(&key);
            state.tick += 1;
            let tick = state.tick;
            if job.full {
                let protected = state.neighbors.clone();
                state.full.insert(job.wid, url, tick, &protected);
            } else {
                let protected = state.listed.clone();
                state.thumbs.insert(job.wid, url, tick, &protected);
            }
            false
        }
    };
    if retry {
        std::thread::spawn(move || {
            std::thread::sleep(RETRY_DELAY);
            fetch(vec![job]);
        });
    } else {
        super::switcher::preview::updated(job.wid);
    }
}

