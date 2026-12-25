//! The Level Overlay: Dashflow's own brief display of what a Trackpad Control changed. Its size and
//! timing follow SlideSense's HUD (MIT). It never takes clicks or the keyboard focus.
use super::engine::Level;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearanceCustomization,
    NSBackingStoreType, NSColor, NSEvent, NSFont, NSFontWeightMedium, NSGlassEffectView, NSImage,
    NSImageScaling, NSImageSymbolConfiguration, NSImageView, NSPanel, NSScreen, NSTextField,
    NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{CAShapeLayer, CATransaction, kCALineCapRound};
use std::{
    cell::RefCell,
    sync::{Mutex, PoisonError},
    time::Duration,
};

const SIZE: NSSize = NSSize::new(210., 60.);
const RADIUS: f64 = 16.;
const INSET: f64 = 14.;
const ICON: f64 = 22.;
const GAP: f64 = 12.;
const BAR: f64 = 8.;
/// The distance from the screen's edges.
const MARGIN: f64 = 16.;
const STAY: f64 = 1.;
const FADE_IN: f64 = 0.15;
const FADE_OUT: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    Level(Level, f64),
    Muted(f64),
    /// Nothing here can be changed: the symbol is struck through.
    Unavailable(Level),
    Next,
    Previous,
    PlayPause,
    Forward,
    Back,
}
impl Scene {
    fn symbol(self) -> &'static str {
        match self {
            Scene::Level(Level::Volume, value) if value <= 0. => "speaker.fill",
            Scene::Level(Level::Volume, value) if value < 0.34 => "speaker.wave.1.fill",
            Scene::Level(Level::Volume, value) if value < 0.67 => "speaker.wave.2.fill",
            Scene::Level(Level::Volume, _) => "speaker.wave.3.fill",
            Scene::Muted(_) => "speaker.slash.fill",
            Scene::Unavailable(Level::Volume) => "speaker.fill",
            Scene::Level(Level::Brightness, _) | Scene::Unavailable(Level::Brightness) => {
                "sun.max.fill"
            }
            Scene::Level(Level::Keyboard, _) | Scene::Unavailable(Level::Keyboard) => "light.max",
            Scene::Next => "forward.fill",
            Scene::Previous => "backward.fill",
            Scene::PlayPause => "playpause.fill",
            Scene::Forward => "chevron.forward.2",
            Scene::Back => "chevron.backward.2",
        }
    }
    /// How full the bar is, or the words in its place.
    fn content(self) -> Result<f64, &'static str> {
        match self {
            Scene::Level(_, value) => Ok(value),
            Scene::Muted(_) => Ok(0.),
            Scene::Unavailable(_) => Err("Not available"),
            Scene::Next => Err("Next Track"),
            Scene::Previous => Err("Previous Track"),
            Scene::PlayPause => Err("Play/Pause"),
            Scene::Forward => Err("Forward"),
            Scene::Back => Err("Back"),
        }
    }
}

struct Overlay {
    panel: Retained<NSPanel>,
    content: Retained<NSView>,
    icon: Retained<NSImageView>,
    slash: Retained<CAShapeLayer>,
    track: Retained<NSView>,
    fill: Retained<NSView>,
    label: Retained<NSTextField>,
    /// Counts what was shown, so a fade that is no longer wanted hides nothing.
    shown: u64,
    visible: bool,
}
thread_local! { static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) }; }
/// What to show next; a slide reports faster than the screen draws, so only the newest counts.
static NEXT: Mutex<Option<Scene>> = Mutex::new(None);

fn next() -> std::sync::MutexGuard<'static, Option<Scene>> {
    NEXT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows `scene` on the display under the pointer. From any thread.
pub fn show(scene: Scene) {
    if next().replace(scene).is_some() {
        return;
    }
    dispatch2::DispatchQueue::main().exec_async(|| {
        let (Some(scene), Some(main)) = (next().take(), MainThreadMarker::new()) else {
            return;
        };
        OVERLAY.with_borrow_mut(|overlay| {
            overlay
                .get_or_insert_with(|| Overlay::new(main))
                .show(scene, main);
        });
    });
}

/// A panel that floats over every Space and never becomes key.
pub fn panel(main: MainThreadMarker, title: &str, size: NSSize) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        NSRect::new(NSPoint::ZERO, size),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setTitle(&NSString::from_str(title));
    // SAFETY: The panel is owned here, not by AppKit's close.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(true);
    panel.setHidesOnDeactivate(false);
    panel.setBecomesKeyOnlyIfNeeded(true);
    // `NSStatusWindowLevel`.
    panel.setLevel(25);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel
}

/// A rounded glass surface that fills the panel, and the view for its content.
pub fn glass(main: MainThreadMarker, panel: &NSPanel, size: NSSize) -> Retained<NSView> {
    let bounds = NSRect::new(NSPoint::ZERO, size);
    let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(main), bounds);
    glass.setCornerRadius(RADIUS);
    let content = NSView::initWithFrame(NSView::alloc(main), bounds);
    glass.setContentView(Some(&content));
    panel.setContentView(Some(&glass));
    content
}

/// The top right corner of the display under the pointer.
pub fn place(main: MainThreadMarker, panel: &NSPanel, size: NSSize) {
    let pointer = NSEvent::mouseLocation();
    let screen = NSScreen::screens(main)
        .iter()
        .find(|screen| {
            let frame = screen.frame();
            (frame.origin.x..=frame.origin.x + frame.size.width).contains(&pointer.x)
                && (frame.origin.y..=frame.origin.y + frame.size.height).contains(&pointer.y)
        })
        .or_else(|| NSScreen::mainScreen(main));
    if let Some(visible) = screen.map(|screen| screen.visibleFrame()) {
        let origin = NSPoint::new(
            visible.origin.x + visible.size.width - size.width - MARGIN,
            visible.origin.y + visible.size.height - size.height - MARGIN,
        );
        panel.setFrame_display(NSRect::new(origin, size), true);
    }
}

pub fn symbol(name: &str, size: f64) -> Option<Retained<NSImage>> {
    // SAFETY: AppKit's constant.
    let weight = unsafe { NSFontWeightMedium };
    let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, weight);
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)?
        .imageWithSymbolConfiguration(&configuration)
}

fn rounded(main: MainThreadMarker, frame: NSRect) -> Retained<NSView> {
    let view = NSView::initWithFrame(NSView::alloc(main), frame);
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        layer.setCornerRadius(BAR / 2.);
    }
    view
}

impl Overlay {
    fn new(main: MainThreadMarker) -> Self {
        let panel = panel(main, "Dashflow Level Overlay", SIZE);
        panel.setIgnoresMouseEvents(true);
        panel.setAlphaValue(0.);
        let content = glass(main, &panel, SIZE);
        let middle = SIZE.height / 2.;
        let icon = NSImageView::initWithFrame(
            NSImageView::alloc(main),
            NSRect::new(
                NSPoint::new(INSET, middle - ICON / 2.),
                NSSize::new(ICON + 4., ICON),
            ),
        );
        icon.setImageScaling(NSImageScaling::ScaleProportionallyDown);
        icon.setContentTintColor(Some(&NSColor::labelColor()));
        icon.setWantsLayer(true);
        let left = INSET + ICON + 4. + GAP;
        let track = rounded(
            main,
            NSRect::new(
                NSPoint::new(left, middle - BAR / 2.),
                NSSize::new(SIZE.width - left - INSET, BAR),
            ),
        );
        let fill = rounded(main, NSRect::new(NSPoint::ZERO, NSSize::new(0., BAR)));
        track.addSubview(&fill);
        let label = NSTextField::labelWithString(&NSString::from_str(""), main);
        // SAFETY: AppKit's constant.
        let weight = unsafe { NSFontWeightMedium };
        label.setFont(Some(&NSFont::systemFontOfSize_weight(13., weight)));
        label.setFrame(NSRect::new(
            NSPoint::new(left, middle - 8.),
            NSSize::new(SIZE.width - left - INSET, 16.),
        ));
        let slash = CAShapeLayer::new();
        let path = CGMutablePath::new();
        // SAFETY: A live path and no transform.
        unsafe {
            CGMutablePath::move_to_point(Some(&path), std::ptr::null(), INSET + 3., middle + 10.);
            CGMutablePath::add_line_to_point(
                Some(&path),
                std::ptr::null(),
                INSET + ICON + 1.,
                middle - 10.,
            );
        }
        slash.setPath(Some(&path));
        slash.setLineWidth(2.);
        // SAFETY: QuartzCore's constant.
        slash.setLineCap(unsafe { kCALineCapRound });
        content.setWantsLayer(true);
        content.addSubview(&icon);
        content.addSubview(&track);
        content.addSubview(&label);
        if let Some(layer) = content.layer() {
            layer.addSublayer(&slash);
        }
        Self {
            panel,
            content,
            icon,
            slash,
            track,
            fill,
            label,
            shown: 0,
            visible: false,
        }
    }

    fn show(&mut self, scene: Scene, main: MainThreadMarker) {
        self.shown += 1;
        // Layers animate every change by themselves; the bar has to stay under the finger.
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.icon
            .setImage(symbol(scene.symbol(), ICON - 4.).as_deref());
        self.slash
            .setHidden(!matches!(scene, Scene::Unavailable(_)));
        let content = scene.content();
        self.track.setHidden(content.is_err());
        self.label.setHidden(content.is_ok());
        match content {
            Ok(value) => {
                let width = self.track.frame().size.width * value;
                self.fill.setHidden(width <= 0.);
                // Narrower than high, the ends would no longer be round.
                self.fill.setFrameSize(NSSize::new(width.max(BAR), BAR));
            }
            Err(words) => self.label.setStringValue(&NSString::from_str(words)),
        }
        // Layer colors do not follow the glass from light to dark on their own.
        let (track, fill, slash) = (self.track.layer(), self.fill.layer(), self.slash.clone());
        self.content
            .effectiveAppearance()
            .performAsCurrentDrawingAppearance(&block2::RcBlock::new(move || {
                if let (Some(track), Some(fill)) = (&track, &fill) {
                    track.setBackgroundColor(Some(&NSColor::quaternaryLabelColor().CGColor()));
                    fill.setBackgroundColor(Some(&NSColor::labelColor().CGColor()));
                }
                slash.setStrokeColor(Some(&NSColor::labelColor().CGColor()));
            }));
        CATransaction::commit();
        place(main, &self.panel, SIZE);
        if !self.visible {
            self.visible = true;
            self.panel.orderFrontRegardless();
            self.fade(1., FADE_IN);
        }
        let shown = self.shown;
        after(STAY, move |overlay| {
            if overlay.shown == shown {
                overlay.visible = false;
                overlay.fade(0., FADE_OUT);
                after(FADE_OUT, move |overlay| {
                    if overlay.shown == shown {
                        overlay.panel.orderOut(None);
                    }
                });
            }
        });
    }

    fn fade(&self, alpha: f64, seconds: f64) {
        NSAnimationContext::beginGrouping();
        NSAnimationContext::currentContext().setDuration(seconds);
        self.panel.animator().setAlphaValue(alpha);
        NSAnimationContext::endGrouping();
    }
}

fn after(seconds: f64, then: impl FnOnce(&mut Overlay) + Send + 'static) {
    if let Ok(when) = dispatch2::DispatchTime::try_from(Duration::from_secs_f64(seconds)) {
        let _ = dispatch2::DispatchQueue::main().after(when, move || {
            OVERLAY.with_borrow_mut(|overlay| {
                if let Some(overlay) = overlay {
                    then(overlay);
                }
            });
        });
    }
}
