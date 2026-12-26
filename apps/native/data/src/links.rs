//! Link cards: the source app shows an `LPLinkView` backed by an `LPMetadataProvider`
//! (`shouldFetchSubresources = true`, 12 second timeout). This does the same fetch for the same
//! clips (links with a parsable URL) and hands the title, icon and image to the card.
//!
//! LinkPresentation has no Rust binding, so it is reached through the Objective-C runtime. The
//! provider is started on the main queue, finished results wait in `RESULTS` for the clipboard
//! to store them, and the `clipboard.links` topic tells the resource to ask again.
use block2::RcBlock;
use dispatch2::DispatchQueue;
use exact_runner::Native;
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::NSImage;
use objc2_foundation::{NSData, NSString, NSURL};
use std::{
    cell::Cell,
    collections::HashSet,
    sync::{Mutex, OnceLock},
};

unsafe extern "C" {
    fn dlopen(path: *const std::ffi::c_char, mode: i32) -> *mut std::ffi::c_void;
}

const RTLD_LAZY: i32 = 1;

/// Loads LinkPresentation by path. Nothing references its symbols (classes are looked up by
/// name), so a `#[link]` is dropped by the linker and `LPMetadataProvider` would never register.
fn load_framework() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: A system framework path; the handle is intentionally kept open for the process.
        unsafe {
            dlopen(
                c"/System/Library/Frameworks/LinkPresentation.framework/LinkPresentation".as_ptr(),
                RTLD_LAZY,
            )
        };
    });
}

pub const TOPIC: &str = "clipboard.links";
const TIMEOUT_SECONDS: f64 = 12.0;

#[derive(Clone, Default)]
pub struct Meta {
    pub title: String,
    /// `data:image/png` URLs; empty when the page has none.
    pub icon: String,
    pub image: String,
}

static RESULTS: Mutex<Vec<(String, Meta)>> = Mutex::new(Vec::new());

fn requested() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(Mutex::default)
}

/// Finished fetches not yet stored.
pub fn take_results() -> Vec<(String, Meta)> {
    std::mem::take(&mut *RESULTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The URLs the source app would build a link view for are the ones `NSURL` can parse; the provider only
/// speaks http and https, so other schemes (`slack://`) show the plain card.
pub fn fetchable(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://"))
        && NSURL::URLWithString(&NSString::from_str(url)).is_some()
}

/// Starts one fetch per URL per process; failures are retried the next time the app starts.
pub fn fetch(url: &str, native: &Native) {
    if !fetchable(url) {
        return;
    }
    {
        let mut seen = requested().lock().unwrap_or_else(|e| e.into_inner());
        if !seen.insert(url.to_string()) {
            return;
        }
    }
    load_framework();
    let url = url.to_string();
    let native = native.clone();
    DispatchQueue::main().exec_async(move || {
        // SAFETY: Runs on the main queue; every message below is to a LinkPresentation or
        // Foundation object with the documented argument types.
        unsafe { start(url, native) }
    });
}

fn finish(url: String, meta: Meta, native: &Native) {
    RESULTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((url, meta));
    native.changed(TOPIC);
}

unsafe fn start(url: String, native: Native) {
    let Some(class) = AnyClass::get(c"LPMetadataProvider") else {
        return;
    };
    let Some(target) = NSURL::URLWithString(&NSString::from_str(&url)) else {
        return;
    };
    let provider: Retained<AnyObject> = unsafe { msg_send![class, new] };
    let _: () = unsafe { msg_send![&*provider, setShouldFetchSubresources: true] };
    let _: () = unsafe { msg_send![&*provider, setTimeout: TIMEOUT_SECONDS] };
    // The provider must outlive the request; the block holds it until the handler has run.
    let keep = provider.clone();
    let block = RcBlock::new(move |metadata: *mut AnyObject, _error: *mut AnyObject| {
        let _provider = &keep;
        // SAFETY: `metadata` is an LPLinkMetadata or nil.
        let Some(metadata) = (unsafe { metadata.as_ref() }) else {
            return;
        };
        let title: Option<Retained<NSString>> = unsafe { msg_send![metadata, title] };
        let icon: Option<Retained<AnyObject>> = unsafe { msg_send![metadata, iconProvider] };
        let image: Option<Retained<AnyObject>> = unsafe { msg_send![metadata, imageProvider] };
        let mut meta = Meta {
            title: title.map(|t| t.to_string()).unwrap_or_default(),
            ..Meta::default()
        };
        let url = url.clone();
        let native = native.clone();
        // Icon first, then the page image; each callback arrives on a system queue.
        load_image(icon, move |icon| {
            meta.icon = icon
                .and_then(|bytes| {
                    let url = super::images::preview(&bytes, 64, 64);
                    (!url.is_empty()).then_some(url)
                })
                .unwrap_or_default();
            load_image(image, move |image| {
                meta.image = image
                    .and_then(|bytes| thumbnail_url(&bytes))
                    .unwrap_or_default();
                finish(url, meta, &native);
            });
        });
    });
    let _: () = unsafe {
        msg_send![&*provider, startFetchingMetadataForURL: &*target, completionHandler: &*block]
    };
}

fn thumbnail_url(bytes: &[u8]) -> Option<String> {
    use objc2::AllocAnyThread;
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes))?;
    super::images::thumbnail(&image).map(|png| super::images::png_url(&png))
}

/// Loads an `NSItemProvider`'s image bytes, or `None` when it has no provider or the load fails.
fn load_image(provider: Option<Retained<AnyObject>>, done: impl FnOnce(Option<Vec<u8>>) + 'static) {
    let Some(provider) = provider else {
        done(None);
        return;
    };
    let done = Cell::new(Some(done));
    let block = RcBlock::new(move |data: *mut AnyObject, _error: *mut AnyObject| {
        let Some(done) = done.take() else { return };
        // SAFETY: `data` is an NSData or nil.
        let bytes = unsafe { data.cast::<NSData>().as_ref() }.map(|d| d.to_vec());
        done(bytes);
    });
    let identifier = NSString::from_str("public.image");
    // SAFETY: NSItemProvider's documented selector, called with an NSString and a block.
    let _: () = unsafe {
        msg_send![&*provider, loadDataRepresentationForTypeIdentifier: &*identifier, completionHandler: &*block]
    };
}
