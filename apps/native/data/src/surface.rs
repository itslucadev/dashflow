//! The original utilities are floating, translucent overlays, not document windows.
use super::panel_options::PanelOptions;
use objc2::{MainThreadMarker, MainThreadOnly, Message, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSApplication, NSAutoresizingMaskOptions,
    NSColor, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowButton, NSWindowCollectionBehavior,
    NSWindowDidUpdateNotification, NSWindowOrderingMode, NSWindowStyleMask,
    NSWindowTitleVisibility, NSWorkspace,
};
use objc2_app_kit::{NSEvent, NSLayoutAttribute, NSTitlebarAccessoryViewController, NSView};
use objc2_foundation::{
    NSNotificationCenter, NSNumber, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string,
};
use objc2_quartz_core::{
    CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction, CASpringAnimation,
    kCAMediaTimingFunctionEaseInEaseOut, kCAMediaTimingFunctionEaseOut,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

/// Bumped by every show and every dismissal so a stale dismissal completion never touches a
/// shelf that was shown again meanwhile (Clippy's generation token).
static GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub struct Surface {
    effect: Option<Retained<NSVisualEffectView>>,
    window: Option<Retained<NSWindow>>,
    overlay: Rc<Cell<bool>>,
    observer: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    sidebar_spacer: Option<Retained<NSTitlebarAccessoryViewController>>,
}

thread_local! {
    static SURFACE: std::cell::RefCell<Surface> = std::cell::RefCell::new(Surface::default());
}

/// `display` is the CoreGraphics id of the screen the window switcher chose (see
/// `switcher::screen::choose`); it is resolved to an `NSScreen` here, on the main thread.
pub fn show(
    mode: &str,
    options: PanelOptions,
    window_count: usize,
    searching: bool,
    display: Option<u32>,
) -> Result<(), String> {
    let mode = mode.to_owned();
    // The host may synchronously wait for its Rust data reply on the main queue.
    // Schedule the AppKit work after that reply, never synchronously dispatch back.
    dispatch2::DispatchQueue::main().exec_async(move || {
        SURFACE.with(|surface| {
            if let Err(error) =
                surface
                    .borrow_mut()
                    .show(&mode, &options, window_count, searching, display)
            {
                eprintln!("Dashflow surface: {error}");
            }
        });
    });
    Ok(())
}

/// Fades the palette window to transparent over `seconds` (Switchy's `fadeOutAnimation`). The
/// contract hides the window once the fade is done, and the next `show` restores full alpha.
pub fn fade_out(seconds: f64) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(main);
        let Some(window) = app
            .windows()
            .iter()
            .find(|w| w.title().to_string() == "Dashflow")
        else {
            return;
        };
        NSAnimationContext::runAnimationGroup(&block2::RcBlock::new(
            move |context: std::ptr::NonNull<NSAnimationContext>| {
                // SAFETY: AppKit passes a live context for the duration of the block.
                unsafe { context.as_ref() }.setDuration(seconds);
                window.animator().setAlphaValue(0.0);
            },
        ));
    });
}

/// Clippy's shelf exit (`dismissAnimated`): the mirror of the entrance for the chosen motion.
/// Fade fades out, glide slides the panel back off its edge, zoom and spring shrink and fade.
/// The contract hides the window once the animation is done (`endClose`); a show that happens
/// meanwhile bumps the generation so this dismissal's completion leaves the new shelf alone.
pub fn dismiss_clipboard(options: PanelOptions) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        if !options.animate
            || NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
        {
            return;
        }
        let app = NSApplication::sharedApplication(main);
        let Some(window) = app
            .windows()
            .iter()
            .find(|w| w.title().to_string() == "Dashflow")
        else {
            return;
        };
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        let motion = options.motion.as_str();
        let duration: f64 = match motion {
            "fade" => 0.22,
            "spring" => 0.30,
            _ => 0.28,
        };
        let current = window.frame();
        let visible = window
            .screen()
            .or_else(|| NSScreen::mainScreen(main))
            .map(|s| s.visibleFrame())
            .unwrap_or(current);
        let glide = motion == "glide";
        let mut gone = current;
        if glide {
            match options.location.as_str() {
                "top" => gone.origin.y = visible.origin.y + visible.size.height,
                "left" => gone.origin.x = visible.origin.x - current.size.width,
                "right" => gone.origin.x = visible.origin.x + visible.size.width,
                "center" => gone.origin.y -= (current.size.height * 0.12).max(24.0),
                _ => gone.origin.y = visible.origin.y - current.size.height,
            }
        }
        let layer = window.contentView().and_then(|view| view.layer());
        if let Some(layer) = &layer
            && (motion == "zoom" || motion == "spring")
        {
            let from = 1.0;
            let to = if motion == "zoom" { 0.90 } else { 0.94 };
            let key = NSString::from_str("transform.scale");
            let curve = CAMediaTimingFunction::functionWithName(unsafe {
                kCAMediaTimingFunctionEaseInEaseOut
            });
            let key_name = NSString::from_str("dashflow.exit");
            if motion == "spring" {
                let spring = CASpringAnimation::animationWithKeyPath(Some(&key));
                unsafe {
                    spring.setFromValue(Some(&NSNumber::new_f64(from)));
                    spring.setToValue(Some(&NSNumber::new_f64(to)));
                }
                spring.setMass(1.0);
                spring.setStiffness(520.0);
                spring.setDamping(42.0);
                spring.setDuration(duration.min(spring.settlingDuration()));
                spring.setTimingFunction(Some(&curve));
                layer.addAnimation_forKey(&spring, Some(&key_name));
            } else {
                let scale = CABasicAnimation::animationWithKeyPath(Some(&key));
                unsafe {
                    scale.setFromValue(Some(&NSNumber::new_f64(from)));
                    scale.setToValue(Some(&NSNumber::new_f64(to)));
                }
                scale.setDuration(duration);
                scale.setTimingFunction(Some(&curve));
                layer.addAnimation_forKey(&scale, Some(&key_name));
            }
        }
        let moving = window.clone();
        let changes =
            block2::RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
                // SAFETY: AppKit passes a live context for the duration of the block.
                let context = unsafe { context.as_ref() };
                context.setDuration(duration);
                let curve = if glide {
                    CAMediaTimingFunction::functionWithControlPoints(0.23, 1.0, 0.32, 1.0)
                } else {
                    CAMediaTimingFunction::functionWithName(unsafe {
                        kCAMediaTimingFunctionEaseInEaseOut
                    })
                };
                context.setTimingFunction(Some(&curve));
                if glide {
                    moving.animator().setFrame_display(gone, true);
                } else {
                    moving.animator().setAlphaValue(0.0);
                }
            });
        let finished = window.retain();
        let completion = block2::RcBlock::new(move || {
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            if let Some(layer) = finished.contentView().and_then(|view| view.layer()) {
                layer.removeAnimationForKey(&NSString::from_str("dashflow.exit"));
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    });
}

impl Surface {
    pub fn show(
        &mut self,
        mode: &str,
        options: &PanelOptions,
        window_count: usize,
        searching: bool,
        display: Option<u32>,
    ) -> Result<(), String> {
        let main = MainThreadMarker::new().ok_or("The palette must open on the main thread.")?;
        let app = NSApplication::sharedApplication(main);
        if self.window.is_none() {
            self.window = app
                .windows()
                .iter()
                .find(|w| w.title().to_string() == "Dashflow")
                .or_else(|| app.keyWindow());
        }
        let window = self
            .window
            .as_ref()
            .ok_or("The palette window is not ready.")?;
        self.overlay.set(mode != "settings");
        // Any show cancels a dismissal still in flight.
        GENERATION.fetch_add(1, Ordering::SeqCst);
        if self.observer.is_none() {
            let overlay = self.overlay.clone();
            let observed = window.clone();
            let block = block2::RcBlock::new(move |_| {
                // Exact also updates native chrome when its Contract toolbar changes.
                // Reapply overlay button visibility after those public window updates.
                if overlay.get() {
                    if observed.isOpaque() {
                        observed.setOpaque(false);
                    }
                    if observed.backgroundColor().alphaComponent() > 0.0 {
                        observed.setBackgroundColor(Some(&NSColor::clearColor()));
                    }
                    for kind in [
                        NSWindowButton::CloseButton,
                        NSWindowButton::MiniaturizeButton,
                        NSWindowButton::ZoomButton,
                    ] {
                        if let Some(button) = observed.standardWindowButton(kind)
                            && !button.isHidden()
                        {
                            button.setHidden(true);
                        }
                    }
                }
            });
            self.observer = Some(unsafe {
                NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                    Some(NSWindowDidUpdateNotification),
                    Some(window),
                    None,
                    &block,
                )
            });
        }
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        if mode == "settings" {
            if let Some(effect) = &self.effect {
                effect.setHidden(true);
            }
            window.setStyleMask(
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::FullSizeContentView
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable
                    | NSWindowStyleMask::Resizable,
            );
            window.setTitleVisibility(NSWindowTitleVisibility::Visible);
            window.setTitlebarAppearsTransparent(false);
            window.setLevel(0);
            window.setOpaque(true);
            window.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
            window.setMinSize(NSSize::new(700.0, 500.0));
            window.setContentSize(NSSize::new(900.0, 700.0));
            for kind in [
                NSWindowButton::CloseButton,
                NSWindowButton::MiniaturizeButton,
                NSWindowButton::ZoomButton,
            ] {
                if let Some(button) = window.standardWindowButton(kind) {
                    button.setHidden(false);
                }
            }
            if let Some(content) = window.contentView()
                && let Some(frame) = unsafe { content.superview() }
                && let Some(layer) = frame.layer()
            {
                unsafe { layer.setMask(None) };
            }
            if let Some(content) = window.contentView()
                && let Some(layer) = content.layer()
            {
                layer.setCornerRadius(0.0);
            }
            if self.sidebar_spacer.is_none() {
                // Reserve the authored 223pt sidebar in the unified native titlebar.
                // Public titlebar accessories keep the buttons out of the sidebar's title space.
                let spacer = NSTitlebarAccessoryViewController::new(main);
                spacer.setLayoutAttribute(NSLayoutAttribute::Left);
                let view = NSView::initWithFrame(
                    NSView::alloc(main),
                    NSRect::new(NSPoint::ZERO, NSSize::new(133.0, 38.0)),
                );
                spacer.setView(&view);
                self.sidebar_spacer = Some(spacer);
            }
            let spacer = self.sidebar_spacer.as_ref().unwrap();
            if !window
                .titlebarAccessoryViewControllers()
                .iter()
                .any(|c| c == *spacer)
            {
                window.addTitlebarAccessoryViewController(spacer);
            }
            window.center();
            if app.isHidden() {
                app.unhide(None);
            }
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
            window.makeKeyAndOrderFront(None);
            return Ok(());
        }
        if let Some(spacer) = &self.sidebar_spacer
            && let Some(index) = window
                .titlebarAccessoryViewControllers()
                .iter()
                .position(|c| c == *spacer)
        {
            window.removeTitlebarAccessoryViewControllerAtIndex(index as isize);
        }
        window.setMovableByWindowBackground(options.draggable && mode.starts_with("apps"));
        // Keep Titled so NSWindow can become key; full-size content, hidden title and
        // hidden traffic lights remove document chrome without runtime class-swizzling.
        window.setStyleMask(NSWindowStyleMask::Titled | NSWindowStyleMask::FullSizeContentView);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        for kind in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = window.standardWindowButton(kind) {
                button.setHidden(true);
            }
        }
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(true);
        window.setLevel(3); // NSFloatingWindowLevel, matching utility-panel semantics.
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        let content = window
            .contentView()
            .ok_or("The palette has no content view.")?;
        if self.effect.is_none() {
            let effect = NSVisualEffectView::new(main);
            effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            effect.setState(NSVisualEffectState::Active);
            effect.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            content.addSubview_positioned_relativeTo(&effect, NSWindowOrderingMode::Below, None);
            self.effect = Some(effect);
        }
        let effect = self.effect.as_ref().unwrap();
        // The launcher, Clippy and the window switcher draw their own glass in the view.
        effect.setHidden(
            mode == "apps"
                || mode == "apps-compact"
                || mode == "clipboard"
                || mode.starts_with("windows"),
        );
        effect.setMaterial(if mode == "clipboard" {
            NSVisualEffectMaterial::Popover
        } else {
            NSVisualEffectMaterial::HUDWindow
        });
        let chosen = display.and_then(|id| {
            NSScreen::screens(main).iter().find(|s| {
                s.deviceDescription()
                    .objectForKey(ns_string!("NSScreenNumber"))
                    .and_then(|n| n.downcast::<NSNumber>().ok())
                    .is_some_and(|n| n.unsignedIntValue() == id)
            })
        });
        let screen = if let Some(screen) = chosen {
            Some(screen)
        } else if options.resize && mode == "clipboard" && window.screen().is_some() {
            // A banner resize keeps the shelf on the screen it already opened on.
            window.screen()
        } else if mode == "clipboard" || (options.follow_cursor && mode.starts_with("apps")) {
            // Clippy opens the shelf on the screen under the pointer (`screenUnderPointer`).
            // Falls back to the main screen when no screen contains the pointer.
            let pointer = NSEvent::mouseLocation();
            NSScreen::screens(main)
                .iter()
                .find(|s| {
                    let f = s.frame();
                    pointer.x >= f.origin.x
                        && pointer.x < f.origin.x + f.size.width
                        && pointer.y >= f.origin.y
                        && pointer.y < f.origin.y + f.size.height
                })
                .or_else(|| NSScreen::mainScreen(main))
        } else {
            NSScreen::mainScreen(main)
        }
        .ok_or("No display is available.")?;
        let frame = screen.visibleFrame();
        // Tinycast InterfaceSize: palette and panels scale in whole points; Settings never does.
        let r = |v: f64| (v * options.scale).round();
        let (w, h, radius, y) = match mode {
            "clipboard" => {
                let inset_w = (frame.size.width - 2.0 * options.margin).max(1.0);
                let inset_h = (frame.size.height - 2.0 * options.margin).max(1.0);
                let min_width = options.padding * 2.0
                    + options.card_width * options.columns
                    + options.gap * (options.columns - 1.0)
                    + r(4.0);
                let w = if options.side() {
                    min_width.min(inset_w)
                } else {
                    (inset_w * options.width).max(min_width).min(inset_w)
                };
                let h = if options.side() {
                    inset_h
                } else {
                    (options.card_height
                        + r(38.0)
                        + options.gap * 2.0
                        + options.padding * 2.0
                        + options.chrome
                        + r(4.0))
                    .min(inset_h)
                };
                let y = match options.location.as_str() {
                    "top" => frame.origin.y + frame.size.height - options.margin - h,
                    "center" => frame.origin.y + (frame.size.height - h) / 2.0,
                    _ => frame.origin.y + options.margin,
                };
                (w, h, options.radius, y)
            }
            "windows-titles" => {
                // AltTab: 18pt padding, 38pt rows 1pt apart; the search field (28pt + 10pt) appears only
                // once something is typed.
                let rows = (window_count as f64).clamp(1.0, 8.0);
                let search = if searching { r(38.0) } else { 0.0 };
                let h = r(36.0) + search + rows * r(39.0) - 1.0;
                (
                    (frame.size.width * 0.6).min(r(900.0)),
                    h,
                    r(23.0),
                    frame.origin.y + (frame.size.height - h) / 2.0,
                )
            }
            "windows-icons" => {
                let w = (frame.size.width * 0.6).min(r(1000.0));
                let h = r(196.0);
                (
                    w,
                    h,
                    r(30.0),
                    frame.origin.y + (frame.size.height - h) / 2.0,
                )
            }
            "windows" => {
                let w = (frame.size.width * 0.75).min(r(1120.0));
                let h = r(310.0);
                (
                    w,
                    h,
                    r(43.0),
                    frame.origin.y + (frame.size.height - h) / 2.0,
                )
            }
            "apps-compact" => {
                let h = r(56.0) + 2.0 * r(4.0);
                (
                    (r(750.0) + 2.0 * r(4.0)).min(frame.size.width - 32.0),
                    h,
                    0.0,
                    frame.origin.y + frame.size.height * 0.82 - h,
                )
            }
            _ => {
                let h = r(475.0);
                (
                    r(750.0).min(frame.size.width - 32.0),
                    h,
                    r(26.0),
                    frame.origin.y + frame.size.height * 0.82 - h,
                )
            }
        };
        window.setMinSize(NSSize::new(1.0, 1.0));
        window.setFrame_display(
            NSRect::new(
                NSPoint::new(
                    if mode == "clipboard" && options.location == "left" {
                        frame.origin.x + options.margin
                    } else if mode == "clipboard" && options.location == "right" {
                        frame.origin.x + frame.size.width - options.margin - w
                    } else {
                        frame.origin.x + (frame.size.width - w) / 2.0
                    },
                    y,
                ),
                NSSize::new(w, h),
            ),
            true,
        );
        // A frame/style transition can recreate AppKit's standard buttons.
        for kind in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = window.standardWindowButton(kind) {
                button.setHidden(true);
            }
        }
        effect.setFrame(content.bounds());
        content.setWantsLayer(true);
        if let Some(layer) = content.layer() {
            layer.setCornerRadius(radius);
            layer.setMasksToBounds(false);
        }
        // A status-menu invocation needs explicit accessory-app activation as well
        // as first-responder focus; cooperative activate() can leave typing in Finder.
        if app.isHidden() {
            app.unhide(None);
        }
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        window.makeKeyAndOrderFront(None);
        content.layoutSubtreeIfNeeded();
        if let Some(frame_view) = unsafe { content.superview() } {
            frame_view.setWantsLayer(true);
            if let Some(layer) = frame_view.layer() {
                if mode == "apps-compact" {
                    // Keep AppKit's key-window semantics, but clip its rectangular
                    // frame stroke outside the compact launcher's 4pt clear inset.
                    // The individual glass surfaces keep their own rounded edges.
                    let mask = CALayer::layer();
                    let bounds = frame_view.bounds();
                    mask.setFrame(NSRect::new(
                        NSPoint::new(bounds.origin.x + 3.0, bounds.origin.y + 3.0),
                        NSSize::new(bounds.size.width - 6.0, bounds.size.height - 6.0),
                    ));
                    mask.setBackgroundColor(Some(&NSColor::blackColor().CGColor()));
                    unsafe { layer.setMask(Some(&mask)) };
                } else {
                    unsafe { layer.setMask(None) };
                }
            }
        }
        window.invalidateShadow();
        if let Some(layer) = content.layer() {
            layer.removeAnimationForKey(&NSString::from_str("dashflow.exit"));
        }
        if options.animate
            && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
        {
            Self::enter(window, &content, mode, options, frame);
        } else {
            let cancel = block2::RcBlock::new(|context: std::ptr::NonNull<NSAnimationContext>| {
                unsafe { context.as_ref() }.setDuration(0.0);
                window.animator().setAlphaValue(1.0);
            });
            NSAnimationContext::runAnimationGroup(&cancel);
            if let Some(layer) = content.layer() {
                layer.removeAnimationForKey(&NSString::from_str("dashflow.entrance"));
            }
        }
        Ok(())
    }

    fn enter(
        window: &NSWindow,
        content: &objc2_app_kit::NSView,
        mode: &str,
        options: &PanelOptions,
        screen: NSRect,
    ) {
        // Tinycast PanelTransition: 0.18s ease-out, scale 0.94 -> 1.
        let clip = mode == "clipboard";
        let target = window.frame();
        let glide = clip && options.motion == "glide";
        let duration = if !clip {
            0.18
        } else if options.motion == "fade" {
            0.22
        } else if options.motion == "spring" {
            0.30
        } else {
            0.28
        };
        if glide {
            let mut start = target;
            match options.location.as_str() {
                "top" => start.origin.y = screen.origin.y + screen.size.height,
                "left" => start.origin.x = screen.origin.x - target.size.width,
                "right" => start.origin.x = screen.origin.x + screen.size.width,
                "center" => start.origin.y -= (target.size.height * 0.12).max(24.0),
                _ => start.origin.y = screen.origin.y - target.size.height,
            }
            window.setFrame_display(start, true);
        }
        window.setAlphaValue(if glide { 1.0 } else { 0.0 });
        let changes = block2::RcBlock::new(|context: std::ptr::NonNull<NSAnimationContext>| {
            let context = unsafe { context.as_ref() };
            context.setDuration(duration);
            let curve = if glide {
                CAMediaTimingFunction::functionWithControlPoints(0.23, 1.0, 0.32, 1.0)
            } else {
                CAMediaTimingFunction::functionWithName(unsafe {
                    if clip {
                        kCAMediaTimingFunctionEaseInEaseOut
                    } else {
                        kCAMediaTimingFunctionEaseOut
                    }
                })
            };
            context.setTimingFunction(Some(&curve));
            window.animator().setAlphaValue(1.0);
            if glide {
                window.animator().setFrame_display(target, true);
            }
        });
        let settled = window.retain();
        let completion = block2::RcBlock::new(move || settled.invalidateShadow());
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
        if let Some(layer) = content.layer()
            && (!clip || options.motion == "zoom" || options.motion == "spring")
        {
            if clip && options.motion == "spring" {
                let spring = CASpringAnimation::animationWithKeyPath(Some(&NSString::from_str(
                    "transform.scale",
                )));
                unsafe {
                    spring.setFromValue(Some(&NSNumber::new_f64(0.94)));
                    spring.setToValue(Some(&NSNumber::new_f64(1.0)));
                }
                spring.setMass(1.0);
                spring.setStiffness(520.0);
                spring.setDamping(42.0);
                spring.setDuration(duration.min(spring.settlingDuration()));
                spring.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
                    kCAMediaTimingFunctionEaseOut
                })));
                layer.addAnimation_forKey(&spring, Some(&NSString::from_str("dashflow.entrance")));
                return;
            }
            let scale = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(
                "transform.scale",
            )));
            unsafe {
                scale.setFromValue(Some(&NSNumber::new_f64(
                    if clip && options.motion == "zoom" {
                        0.90
                    } else {
                        0.94
                    },
                )));
                scale.setToValue(Some(&NSNumber::new_f64(1.0)));
            }
            scale.setDuration(duration);
            scale.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
                kCAMediaTimingFunctionEaseOut
            })));
            layer.addAnimation_forKey(&scale, Some(&NSString::from_str("dashflow.entrance")));
        }
    }
}
