//! The full-size preview of the selected window, Switchy's `previewFocusedWindow` panel.
//!
//! A non-activating, click-through panel one level below the tiles panel, framed exactly over the
//! selected window with a 5 pt accent border. It shows the full-resolution capture when there is
//! one and the upscaled tile thumbnail until then. Data answers are off the main thread, so every
//! AppKit call here is queued to the main queue.
use super::screen::Rect;
use base64::{Engine, engine::general_purpose::STANDARD};
use objc2::{AllocAnyThread, MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSImage, NSImageScaling, NSImageView, NSPanel,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSData, NSPoint, NSRect, NSSize, NSString};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicU32, Ordering},
};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayPixelsHigh(display: u32) -> usize;
}

/// One level below the tiles panel (level 3), as in Switchy.
const LEVEL: isize = 2;
const BORDER: f64 = 5.0;

/// The window the panel currently previews; 0 while it is hidden.
static CURRENT: AtomicU32 = AtomicU32::new(0);

struct Panel {
    panel: Retained<NSPanel>,
    view: Retained<NSImageView>,
}

thread_local! { static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) }; }

impl Panel {
    fn new(main: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(100., 100.));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(main),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        panel.setTitle(&NSString::from_str("Window preview"));
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(LEVEL);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        let view = NSImageView::initWithFrame(NSImageView::alloc(main), frame);
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setBorderWidth(BORDER);
            layer.setBorderColor(Some(
                &NSColor::controlAccentColor()
                    .colorWithAlphaComponent(0.5)
                    .CGColor(),
            ));
        }
        panel.setContentView(Some(&view));
        Self { panel, view }
    }

    /// Swaps in the window's best capture. Until one exists the panel stays invisible, so it
    /// never shows an empty frame or the previous window's image.
    fn set_image(&self, wid: u32) {
        let url = crate::previews::best(wid);
        let image = url
            .split_once(',')
            .and_then(|(_, data)| STANDARD.decode(data).ok())
            .and_then(|bytes| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes)));
        self.panel
            .setAlphaValue(if image.is_some() { 1.0 } else { 0.0 });
        self.view.setImage(image.as_deref());
    }
}

fn with_panel(then: impl FnOnce(&Panel)) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    PANEL.with(|slot| {
        let mut slot = slot.borrow_mut();
        then(slot.get_or_insert_with(|| Panel::new(main)));
    });
}

/// Shows the panel over a window whose frame is `frame` in Quartz (top left origin) points.
pub fn show(wid: u32, frame: Rect) {
    CURRENT.store(wid, Ordering::Relaxed);
    dispatch2::DispatchQueue::main().exec_async(move || {
        // Switchy flips the frame against the main display's height.
        let height = unsafe { CGDisplayPixelsHigh(CGMainDisplayID()) } as f64;
        let rect = NSRect::new(
            NSPoint::new(frame.x, height - (frame.y + frame.h)),
            NSSize::new(frame.w, frame.h),
        );
        with_panel(|p| {
            p.set_image(wid);
            p.panel.setFrame_display(rect, true);
            p.panel.orderFrontRegardless();
        });
    });
}

pub fn hide() {
    CURRENT.store(0, Ordering::Relaxed);
    dispatch2::DispatchQueue::main().exec_async(|| {
        PANEL.with(|slot| {
            if let Some(p) = slot.borrow().as_ref() {
                p.panel.orderOut(None);
            }
        });
    });
}

/// A capture finished: if it is the previewed window, swap in the sharper image.
pub fn updated(wid: u32) {
    if wid == 0 || CURRENT.load(Ordering::Relaxed) != wid {
        return;
    }
    dispatch2::DispatchQueue::main().exec_async(move || {
        if CURRENT.load(Ordering::Relaxed) == wid {
            with_panel(|p| p.set_image(wid));
        }
    });
}
