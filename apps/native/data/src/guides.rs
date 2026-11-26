//! The launcher's drag guides: 1pt alignment lines over the visible frame in the accent color,
//! idle ones translucent and engaged ones opaque. Two vertical lines enclose the centered
//! launcher; each horizontal line marks one snap line.
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSBackingStoreType, NSColor, NSView,
    NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CATransaction};
use std::{cell::RefCell, ptr::NonNull};

const ACCENT: (f64, f64, f64) = (1.0, 0.5, 0.0);
/// A guide that is not engaged: visible on light and dark content, quieter than the engaged one.
const IDLE_ALPHA: f64 = 0.45;
const LINE: f64 = 1.0;
const FADE: f64 = 0.15;

struct Guides {
    window: Retained<NSWindow>,
    vertical: [Retained<CALayer>; 2],
    horizontal: Vec<Retained<CALayer>>,
}

thread_local! {
    static GUIDES: RefCell<Option<Guides>> = const { RefCell::new(None) };
}

fn color(engaged: bool) -> Retained<CGColor> {
    let alpha = if engaged { 1.0 } else { IDLE_ALPHA };
    NSColor::colorWithSRGBRed_green_blue_alpha(ACCENT.0, ACCENT.1, ACCENT.2, alpha).CGColor()
}

fn overlay(main: MainThreadMarker, frame: NSRect) -> (Retained<NSWindow>, Retained<CALayer>) {
    // SAFETY: A borderless, buffered window with a fresh frame.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main),
            frame,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: The window is owned here, not by AppKit's close.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setIgnoresMouseEvents(true);
    window.setHasShadow(false);
    window.setLevel(3);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Transient,
    );
    let view = NSView::initWithFrame(NSView::alloc(main), NSRect::ZERO);
    view.setWantsLayer(true);
    window.setContentView(Some(&view));
    let root = view.layer().expect("layer-backed view");
    (window, root)
}

fn line(root: &CALayer) -> Retained<CALayer> {
    let line = CALayer::layer();
    root.addSublayer(&line);
    line
}

/// Shows idle guides below `launcher`: vertical lines just outside `edges`, horizontal ones
/// centered on `ys`. The count of `ys` must not change between shows.
pub fn show(
    main: MainThreadMarker,
    launcher: &NSWindow,
    visible: NSRect,
    edges: [f64; 2],
    ys: &[f64],
) {
    GUIDES.with(|guides| {
        let mut guides = guides.borrow_mut();
        let guides = guides.get_or_insert_with(|| {
            let (window, root) = overlay(main, visible);
            Guides {
                window,
                vertical: [line(&root), line(&root)],
                horizontal: ys.iter().map(|_| line(&root)).collect(),
            }
        });
        guides.window.setFrame_display(visible, false);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for (guide, x) in guides.vertical.iter().zip([edges[0] - LINE, edges[1]]) {
            guide.setFrame(NSRect::new(
                NSPoint::new(x - visible.origin.x, 0.0),
                NSSize::new(LINE, visible.size.height),
            ));
            guide.setBackgroundColor(Some(&color(false)));
        }
        for (guide, y) in guides.horizontal.iter().zip(ys) {
            guide.setFrame(NSRect::new(
                NSPoint::new(0.0, y - visible.origin.y - LINE / 2.0),
                NSSize::new(visible.size.width, LINE),
            ));
            guide.setBackgroundColor(Some(&color(false)));
        }
        CATransaction::commit();
        guides.window.setAlphaValue(1.0);
        guides
            .window
            .orderWindow_relativeTo(NSWindowOrderingMode::Below, launcher.windowNumber());
        guides.window.displayIfNeeded();
        CATransaction::flush();
    });
}

/// Engages the vertical guides when `x` and the horizontal guide at index `y`.
pub fn engage(x: bool, y: Option<usize>) {
    GUIDES.with(|guides| {
        let Some(guides) = &*guides.borrow() else {
            return;
        };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for line in &guides.vertical {
            line.setBackgroundColor(Some(&color(x)));
        }
        for (i, line) in guides.horizontal.iter().enumerate() {
            line.setBackgroundColor(Some(&color(y == Some(i))));
        }
        CATransaction::commit();
    });
}

/// Fades the guides out, then orders them out unless a new drag showed them again.
pub fn hide() {
    GUIDES.with(|guides| {
        let Some(guides) = &*guides.borrow() else {
            return;
        };
        let window = guides.window.clone();
        let fading = window.clone();
        let changes = block2::RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a live context for the duration of the block.
            unsafe { context.as_ref() }.setDuration(FADE);
            fading.animator().setAlphaValue(0.0);
        });
        let done = block2::RcBlock::new(move || {
            if window.alphaValue() == 0.0 {
                window.orderOut(None);
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&done));
    });
}
