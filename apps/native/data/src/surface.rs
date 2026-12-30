//! The original utilities are floating, translucent overlays, not document windows.
use super::panel_options::PanelOptions;
use super::placement;
use objc2::{
    MainThreadMarker, MainThreadOnly, Message,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSApplication, NSAutoresizingMaskOptions,
    NSColor, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowButton, NSWindowCollectionBehavior,
    NSWindowDidUpdateNotification, NSWindowOrderingMode, NSWindowSharingType, NSWindowStyleMask,
    NSWindowTitleVisibility, NSWorkspace,
};
use objc2_app_kit::{
    NSAppearanceCustomization, NSButton, NSCompositingOperation, NSEvent, NSImage,
    NSLayoutAttribute, NSRectFillUsingOperation, NSText, NSTextField,
    NSTitlebarAccessoryViewController, NSView,
};
use objc2_foundation::{
    NSNotificationCenter, NSNumber, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string,
};
use objc2_quartz_core::{
    CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction, CASpringAnimation,
    kCAMediaTimingFunctionEaseOut,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

/// Bumped by every show and every dismissal so a stale dismissal completion never touches a
/// shelf that was shown again meanwhile (the source app's generation token).
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The current show/dismissal generation (`keygate` checks whether a show followed its hold).
pub fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

/// What the shared window shows; the Contract's `mode` string.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Settings,
    /// The launcher's Result List.
    Launcher,
    /// The launcher's Compact Bar.
    Compact,
    Clipboard,
    Switcher(Switcher),
    /// The panel under the menu bar item.
    Menu,
}

/// The window switcher's AltTab layouts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Switcher {
    Titles,
    Icons,
    Thumbnails,
}

impl Mode {
    pub fn parse(mode: &str) -> Result<Self, String> {
        Ok(match mode {
            "settings" => Self::Settings,
            "apps" => Self::Launcher,
            "apps-compact" => Self::Compact,
            "clipboard" => Self::Clipboard,
            "menu" => Self::Menu,
            "windows-titles" => Self::Switcher(Switcher::Titles),
            "windows-icons" => Self::Switcher(Switcher::Icons),
            "windows" => Self::Switcher(Switcher::Thumbnails),
            _ => return Err(format!("Unknown surface mode {mode}")),
        })
    }
    pub fn is_launcher(self) -> bool {
        matches!(self, Self::Launcher | Self::Compact)
    }
    pub fn is_switcher(self) -> bool {
        matches!(self, Self::Switcher(_))
    }
}

#[derive(Default)]
pub struct Surface {
    effect: Option<Retained<NSVisualEffectView>>,
    window: Option<Retained<NSWindow>>,
    overlay: Rc<Cell<bool>>,
    observer: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    sidebar_spacer: Option<Retained<NSTitlebarAccessoryViewController>>,
    /// The mode last shown, so a launcher resize keeps the bar's top edge where it is.
    mode: Mode,
    /// The appearance an overlay last opened in.
    appearance: Option<Retained<NSString>>,
}

thread_local! {
    static SURFACE: std::cell::RefCell<Surface> = std::cell::RefCell::new(Surface::default());
}

/// `display` is the CoreGraphics id of the screen the window switcher chose (see
/// `switcher::screen::choose`); it is resolved to an `NSScreen` here, on the main thread.
pub fn show(
    mode: Mode,
    options: PanelOptions,
    window_count: usize,
    grid: (f64, f64),
    searching: bool,
    display: Option<u32>,
) -> Result<(), String> {
    // The host may synchronously wait for its Rust data reply on the main queue.
    // Schedule the AppKit work after that reply, never synchronously dispatch back.
    dispatch2::DispatchQueue::main().exec_async(move || {
        SURFACE.with(|surface| {
            if let Err(error) =
                surface
                    .borrow_mut()
                    .show(mode, &options, window_count, grid, searching, display)
            {
                eprintln!("Dashflow surface: {error}");
            }
        });
    });
    Ok(())
}

/// Draws the menu bar item in the accent colour, or as the menu bar draws it. Exact hands macOS a
/// template image, which takes the menu bar's own colour; the lit one is a coloured copy.
pub fn light_menu_bar_item(on: bool) {
    thread_local! {
        static PLAIN: std::cell::RefCell<Option<Retained<NSImage>>> = const { std::cell::RefCell::new(None) };
    }
    dispatch2::DispatchQueue::main().exec_async(move || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(main);
        let buttons = menu_bar_items(&app)
            .into_iter()
            .filter_map(|w| w.contentView())
            .filter_map(|v| status_button(&v));
        for button in buttons {
            let Some(shown) = button.image() else {
                continue;
            };
            if !on {
                if let Some(plain) = PLAIN.take() {
                    button.setImage(Some(&plain));
                }
            } else if shown.isTemplate() {
                let size = shown.size();
                let glyph = shown.clone();
                let lit = NSImage::imageWithSize_flipped_drawingHandler(
                    size,
                    false,
                    &block2::RcBlock::new(move |rect: NSRect| {
                        glyph.drawInRect(rect);
                        NSColor::controlAccentColor().set();
                        NSRectFillUsingOperation(rect, NSCompositingOperation::SourceAtop);
                        true.into()
                    }),
                );
                button.setImage(Some(&lit));
                PLAIN.set(Some(shown));
            }
        }
    });
}

/// The windows macOS keeps for Dashflow's menu bar item.
fn menu_bar_items(app: &NSApplication) -> Vec<Retained<NSWindow>> {
    app.windows()
        .iter()
        .filter(|w| w.isVisible() && w.class().name().to_bytes().starts_with(b"NSStatusBar"))
        .collect()
}

fn status_button(view: &NSView) -> Option<Retained<NSButton>> {
    view.retain().downcast::<NSButton>().ok().or_else(|| {
        view.subviews()
            .iter()
            .find_map(|child| status_button(&child))
    })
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

/// The source app's shelf exit (`dismissAnimated`): the mirror of the entrance for the chosen motion.
/// Fade fades out, glide slides the panel back off its edge, zoom and spring shrink and fade.
/// The contract hides the window once the animation is done (`endClose`); a show that happens
/// meanwhile bumps the generation so this dismissal's completion leaves the new shelf alone.
/// Every exit fades: AppKit keeps a titled window's bar on screen, so a glide is clamped 32 pt
/// short of the edge, and a shelf that only slid would sit there until `endClose` hides it.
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
        // Shorter than the entrance: a close is the system's response, an open the user's wait.
        let duration: f64 = match motion {
            "fade" => 0.14,
            "spring" => 0.18,
            "glide" => 0.18,
            _ => 0.16,
        };
        let current = window.frame();
        let visible = window
            .screen()
            .or_else(|| NSScreen::mainScreen(main))
            .map(|s| s.visibleFrame())
            .unwrap_or(current);
        let glide = motion == "glide";
        let gone = Surface::edge(current, visible, &options.location);
        // AppKit's ease-out, not the entrance's steeper curve: 160 ms of the latter is 80 % gone in
        // its first frame, a cut with a hint of motion. Tinycast's panel exit eases out too.
        let curve =
            CAMediaTimingFunction::functionWithName(unsafe { kCAMediaTimingFunctionEaseOut });
        let layer = window.contentView().and_then(|view| view.layer());
        if let Some(layer) = &layer
            && (motion == "zoom" || motion == "spring")
        {
            let to = if motion == "zoom" { 0.90 } else { 0.94 };
            let key = NSString::from_str("transform.scale");
            let key_name = NSString::from_str("dashflow.exit");
            // No fromValue: a close during the entrance starts from the scale on screen.
            if motion == "spring" {
                let spring = CASpringAnimation::animationWithKeyPath(Some(&key));
                unsafe { spring.setToValue(Some(&NSNumber::new_f64(to))) };
                spring.setMass(1.0);
                spring.setStiffness(520.0);
                spring.setDamping(42.0);
                spring.setDuration(duration.min(spring.settlingDuration()));
                layer.addAnimation_forKey(&spring, Some(&key_name));
            } else {
                let scale = CABasicAnimation::animationWithKeyPath(Some(&key));
                unsafe { scale.setToValue(Some(&NSNumber::new_f64(to))) };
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
                context.setTimingFunction(Some(&curve));
                if glide {
                    moving.animator().setFrame_display(gone, false);
                }
                moving.animator().setAlphaValue(0.0);
            });
        let finished = window.retain();
        let completion = block2::RcBlock::new(move || {
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            if let Some(layer) = finished.contentView().and_then(|view| view.layer()) {
                layer.removeAnimationForKey(&NSString::from_str("dashflow.exit"));
            }
            // Invisible until the contract hides it: an alpha-0 window still takes presses that
            // belong to the app behind it. The next show takes presses again.
            finished.setIgnoresMouseEvents(true);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    });
}

impl Surface {
    pub fn show(
        &mut self,
        mode: Mode,
        options: &PanelOptions,
        window_count: usize,
        grid: (f64, f64),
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
        self.overlay.set(mode != Mode::Settings);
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
        let launcher = mode.is_launcher();
        if !launcher {
            placement::disarm();
        }
        // The one window serves every mode: only the Clipboard Panel can leave screen captures.
        window.setSharingType(if mode == Mode::Clipboard && !options.share_visible {
            NSWindowSharingType::None
        } else {
            NSWindowSharingType::ReadOnly
        });
        let previous = std::mem::replace(&mut self.mode, mode);
        if mode == Mode::Settings {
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
            // An opaque titlebar would cut the full-height sidebar off below the toolbar.
            window.setTitlebarAppearsTransparent(true);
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
            // An overlay's exit leaves the window faded out and passing presses through
            // (`dismiss_clipboard`, `fade_out`); Settings shows it whole again.
            if let Some(layer) = window.contentView().and_then(|view| view.layer()) {
                layer.removeAnimationForKey(&NSString::from_str("dashflow.exit"));
            }
            // A zero-length animation also stops an exit fade still in flight.
            let whole = block2::RcBlock::new(|context: std::ptr::NonNull<NSAnimationContext>| {
                unsafe { context.as_ref() }.setDuration(0.0);
                window.animator().setAlphaValue(1.0);
            });
            NSAnimationContext::runAnimationGroup(&whole);
            window.setIgnoresMouseEvents(false);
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
        // Keep Titled so the window can become key; full-size content, hidden title and
        // hidden traffic lights remove document chrome without runtime class-swizzling.
        // Nonactivating (the window is an NSPanel, `host.macos.window.panel`): it takes the
        // keyboard without activating Dashflow, as Tinycast's palette does. macOS refuses an
        // accessory app's activation while another app holds Secure Event Input (a focused
        // password field), and an ordinary window then shows without ever becoming key.
        window.setStyleMask(
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::FullSizeContentView
                | NSWindowStyleMask::NonactivatingPanel,
        );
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
        // A closed overlay's search field is still being edited, and AppKit copies the placeholder
        // into the field editor only when editing begins: after a switch to dark it would keep the
        // dark one. Begin it again, at once: the keys `keygate` holds go to the focused field.
        if let Some(editor) = window
            .firstResponder()
            .and_then(|r| r.downcast::<NSText>().ok())
            .filter(|t| t.isFieldEditor())
        {
            let appearance = editor.effectiveAppearance().name();
            if self
                .appearance
                .replace(appearance.clone())
                .is_some_and(|last| last != appearance)
                // SAFETY: a field editor's delegate is the live field it edits; main thread.
                && let Some(field) = unsafe { editor.delegate() }.and_then(|d| {
                    AsRef::<AnyObject>::as_ref(&*d)
                        .downcast_ref::<NSTextField>()
                        .map(Message::retain)
                })
            {
                window.makeFirstResponder(None);
                window.makeFirstResponder(Some(&field));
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
        // The launcher, Clipboard and the window switcher draw their own glass in the view.
        effect.setHidden(mode != Mode::Settings);
        effect.setMaterial(if mode == Mode::Clipboard {
            NSVisualEffectMaterial::Popover
        } else {
            NSVisualEffectMaterial::HUDWindow
        });
        // Tinycast and the clipboard source app fall back to the key window's screen (`NSScreen.main`).
        let fallback = || NSScreen::mainScreen(main);
        let item = (mode == Mode::Menu)
            .then(|| Self::menu_bar_item(&app))
            .flatten();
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
        } else if let Some(screen) = item.as_ref().and_then(|w| w.screen()) {
            Some(screen)
        } else if options.resize && mode == Mode::Clipboard && window.screen().is_some() {
            // A banner resize keeps the shelf on the screen it already opened on.
            window.screen()
        } else if mode == Mode::Clipboard || (options.follow_cursor && launcher) {
            // Clipboard opens the shelf on the screen under the pointer (`screenUnderPointer`).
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
                .or_else(fallback)
        } else {
            fallback()
        }
        .ok_or("No display is available.")?;
        let frame = screen.visibleFrame();
        // Tinycast InterfaceSize: palette and panels scale in whole points; Settings never does.
        let r = |v: f64| (v * options.scale).round();
        let pad = r(4.0);
        let list = r(placement::LIST_HEIGHT);
        // Tinycast PalettePlacement: one position for the Compact Bar and the Result List,
        // anchored at the visible bar's top edge. A resize keeps the bar where it is.
        let anchor = |w: f64| {
            let current = window.frame();
            if options.resize && previous.is_launcher() && window.isVisible() {
                let inset = if previous == Mode::Compact { pad } else { 0.0 };
                (
                    current.origin.x + current.size.width / 2.0,
                    current.origin.y + current.size.height - inset,
                )
            } else {
                placement::place(
                    frame,
                    options.position.filter(|_| options.draggable),
                    w,
                    list,
                )
            }
        };
        let mut center: Option<f64> = None;
        let menu_gap = 6.0;
        let (w, h, radius, y) = match mode {
            Mode::Clipboard => {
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
            Mode::Switcher(Switcher::Titles) => {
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
            Mode::Switcher(layout) => {
                // AltTab app-icons and thumbnails: switcher::grid sized the panel from the
                // tiles; only the screen bounds it here.
                let w = grid.0.min(frame.size.width).max(1.0);
                let h = grid.1.min(frame.size.height).max(1.0);
                (
                    w,
                    h,
                    if layout == Switcher::Thumbnails {
                        r(43.0)
                    } else {
                        r(75.0)
                    },
                    frame.origin.y + (frame.size.height - h) / 2.0,
                )
            }
            Mode::Menu => {
                // Under its item, whole on the item's screen; without one, in the menu bar's corner.
                let (w, h) = (options.bar_width, options.bar_height);
                let left = frame.origin.x + menu_gap + w / 2.0;
                let right = frame.origin.x + frame.size.width - menu_gap - w / 2.0;
                let x = item.as_ref().map_or(right, |item| {
                    let item = item.frame();
                    item.origin.x + item.size.width / 2.0
                });
                center = Some(x.min(right).max(left));
                let top = frame.origin.y + frame.size.height - menu_gap;
                (w, h, r(26.0), top - h)
            }
            Mode::Compact => {
                let h = options.bar_height + 2.0 * pad;
                let w = (options.bar_width + 2.0 * pad).min(frame.size.width - 32.0);
                let (x, top) = anchor(w);
                center = Some(x);
                (w, h, 0.0, top + pad - h)
            }
            Mode::Launcher | Mode::Settings => {
                let h = list;
                let w = options.bar_width.min(frame.size.width - 32.0);
                let (x, top) = anchor(w);
                center = Some(x);
                (w, h, r(26.0), top - h)
            }
        };
        window.setMinSize(NSSize::new(1.0, 1.0));
        let target = NSRect::new(
            NSPoint::new(
                if mode == Mode::Clipboard && options.location == "left" {
                    frame.origin.x + options.margin
                } else if mode == Mode::Clipboard && options.location == "right" {
                    frame.origin.x + frame.size.width - options.margin - w
                } else if let Some(x) = center {
                    x - w / 2.0
                } else {
                    frame.origin.x + (frame.size.width - w) / 2.0
                },
                y,
            ),
            NSSize::new(w, h),
        );
        window.setFrame_display(target, true);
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
        let animate = options.animate
            && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        if animate {
            Self::stage(window, mode, options, target, frame);
        }
        window.setIgnoresMouseEvents(false);
        if app.isHidden() {
            app.unhide(None);
        }
        // No activation: the nonactivating panel becomes key on its own, and the app the person
        // was in stays active underneath, as with Tinycast's palette.
        // Glass is drawn by the window server, so its pixels are transparent in the backing
        // store and AppKit would pass presses on them through to the app behind. Setting it
        // explicitly makes the whole launcher frame take presses.
        window.makeKeyAndOrderFront(None);
        if launcher {
            window.setIgnoresMouseEvents(false);
            placement::arm(
                window,
                placement::Grip {
                    enabled: options.draggable,
                    compact: mode == Mode::Compact,
                    searching,
                    capsule_width: options.capsule_width,
                    bar_height: options.bar_height,
                    pad,
                    scale: options.scale,
                },
            );
            if !options.resize {
                placement::shown();
            }
        }
        content.layoutSubtreeIfNeeded();
        if let Some(frame_view) = unsafe { content.superview() } {
            frame_view.setWantsLayer(true);
            if let Some(layer) = frame_view.layer() {
                if mode == Mode::Compact {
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
        if animate {
            Self::enter(window, &content, mode, options, target);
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

    /// The window macOS keeps for Dashflow's menu bar item: the one under the pointer where every
    /// display has its own menu bar.
    fn menu_bar_item(app: &NSApplication) -> Option<Retained<NSWindow>> {
        let pointer = NSEvent::mouseLocation();
        let items = menu_bar_items(app);
        items
            .iter()
            .find(|w| {
                let f = w.frame();
                (f.origin.x..=f.origin.x + f.size.width).contains(&pointer.x)
                    && (f.origin.y..=f.origin.y + f.size.height).contains(&pointer.y)
            })
            .or(items.first())
            .cloned()
    }

    /// The frame just past the screen edge a glide uses. A bottom shelf starts below the visible
    /// frame and is dismissed to the same frame; AppKit clamps a titled window short of it.
    fn edge(target: NSRect, screen: NSRect, location: &str) -> NSRect {
        let mut gone = target;
        match location {
            "top" => gone.origin.y = screen.origin.y + screen.size.height,
            "left" => gone.origin.x = screen.origin.x - target.size.width,
            "right" => gone.origin.x = screen.origin.x + screen.size.width,
            "center" => gone.origin.y -= (target.size.height * 0.12).max(24.0),
            _ => gone.origin.y = screen.origin.y - target.size.height,
        }
        gone
    }

    /// Places and fades the window before it is ordered front. Ordered front at its final frame,
    /// the shelf was on screen there, opaque, for the frames before the first animation tick.
    fn stage(
        window: &NSWindow,
        mode: Mode,
        options: &PanelOptions,
        target: NSRect,
        screen: NSRect,
    ) {
        if mode == Mode::Clipboard && options.motion == "glide" {
            window.setFrame_display(Self::edge(target, screen, &options.location), false);
        }
        window.setAlphaValue(0.0);
    }

    fn enter(
        window: &NSWindow,
        content: &objc2_app_kit::NSView,
        mode: Mode,
        options: &PanelOptions,
        target: NSRect,
    ) {
        let clip = mode == Mode::Clipboard;
        let glide = clip && options.motion == "glide";
        let duration = if !clip {
            0.2
        } else if glide {
            0.22
        } else if options.motion == "fade" {
            0.18
        } else if options.motion == "spring" {
            0.24
        } else {
            0.2
        };
        let changes = block2::RcBlock::new(|context: std::ptr::NonNull<NSAnimationContext>| {
            let context = unsafe { context.as_ref() };
            context.setDuration(duration);
            // One ease-out curve for the frame and the fade of a glide; Tinycast's panel fade
            // and scale both ease out as well.
            let curve = if glide {
                CAMediaTimingFunction::functionWithControlPoints(0.23, 1.0, 0.32, 1.0)
            } else {
                CAMediaTimingFunction::functionWithName(unsafe { kCAMediaTimingFunctionEaseOut })
            };
            context.setTimingFunction(Some(&curve));
            window.animator().setAlphaValue(1.0);
            if glide {
                window.animator().setFrame_display(target, false);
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
