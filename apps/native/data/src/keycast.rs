//! Ephemeral input visualization. No event is written to storage or forwarded.
use super::license;
use exact_runner::{DataError, Value};
use objc2::{
    AnyThread, MainThreadMarker, MainThreadOnly,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSFont,
    NSFontAttributeName, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold,
    NSForegroundColorAttributeName, NSGlassEffectView, NSImage, NSImageSymbolConfiguration,
    NSImageView, NSPanel, NSScreen, NSTextField, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGColor, CGMutablePath};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSMutableAttributedString, NSPoint, NSRect, NSSize,
    NSString,
};
use objc2_quartz_core::{CAGradientLayer, CAShapeLayer, kCACornerCurveContinuous};
use std::{
    cell::RefCell,
    ptr::NonNull,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> bool;
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
static PLACING: AtomicBool = AtomicBool::new(false);
static PLACED_X: AtomicU64 = AtomicU64::new(0);
static PLACED_Y: AtomicU64 = AtomicU64::new(0);
static CONFIRMED: AtomicU64 = AtomicU64::new(0);
static CANCELLED: AtomicU64 = AtomicU64::new(0);
thread_local! { static VISUALIZER: RefCell<Visualizer> = RefCell::new(Visualizer::default()); }

/// Bubbles in "all keystrokes" mode: at most this many lines, older ones fade.
const BUBBLES: usize = 4;
const BUBBLE_FADE: [f64; BUBBLES] = [1., 0.72, 0.5, 0.32];
/// A pause this long, or a line this long at a word break, starts a new bubble.
const BUBBLE_PAUSE: f64 = 2.;
const BUBBLE_WRAP: usize = 40;
const BUBBLE_LIMIT: usize = 64;
/// While placing, the anchor snaps to the horizontal center within this distance.
const SNAP: f64 = 12.;
/// The Escape key code.
const ESCAPE: u16 = 53;

#[derive(Clone, PartialEq)]
struct Config {
    enabled: bool,
    mode: String,
    position: String,
    size: f64,
    duration: f64,
    mouse: bool,
    style: String,
    background: String,
    x: f64,
    y: f64,
    placing: bool,
    modifiers: bool,
    letters: bool,
    navigation: bool,
    functions: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "shortcuts".into(),
            position: "center".into(),
            size: 28.,
            duration: 1.5,
            mouse: false,
            style: "keycaps".into(),
            background: "white".into(),
            x: 0.5,
            y: 0.08,
            placing: false,
            modifiers: false,
            letters: true,
            navigation: true,
            functions: true,
        }
    }
}
impl Config {
    fn read(args: &[Value]) -> Result<Self, DataError> {
        let flag = |i| match args.get(i) {
            Some(Value::Bool(b)) => Ok(*b),
            _ => Err(DataError::BadArguments("Invalid visualizer flag".into())),
        };
        let number = |i, low: f64, high: f64| match args.get(i) {
            Some(Value::Number(n)) if n.is_finite() => Ok(n.clamp(low, high)),
            _ => Err(DataError::BadArguments(
                "Invalid visualizer size, duration or position".into(),
            )),
        };
        let choice = |i, allowed: &[&str]| {
            let value = super::text(args, i)?;
            if allowed.contains(&value) {
                Ok(value.to_string())
            } else {
                Err(DataError::BadArguments(format!(
                    "Invalid visualizer option: {value}"
                )))
            }
        };
        Ok(Self {
            enabled: flag(0)?,
            mode: choice(1, &["shortcuts", "modified", "all"])?,
            position: choice(2, &["left", "center", "right", "custom"])?,
            size: number(3, 12., 96.)?,
            duration: number(4, 0.2, 10.)?,
            mouse: flag(5)?,
            style: choice(6, &["keycaps", "native", "pill"])?,
            background: choice(7, &["white", "black", "glass"])?,
            x: number(8, 0., 1.)?,
            y: number(9, 0., 1.)?,
            placing: flag(10)?,
            modifiers: flag(11)?,
            letters: flag(12)?,
            navigation: flag(13)?,
            functions: flag(14)?,
        })
    }
    /// Everything that changes how the overlay looks, so the placer redraws its sample.
    fn look(&self) -> (&str, &str, &str, u64) {
        (
            &self.mode,
            &self.style,
            &self.background,
            self.size.to_bits(),
        )
    }
}
/// The `keyboardVisualizer` resource: takes over the settings and answers how the overlay is doing. Without
/// the Pro Features it is off whatever the switch says, so the overlay, its event monitors and the position
/// customizer stop.
pub fn status(args: &[Value]) -> Result<Value, DataError> {
    let mut config = Config::read(args)?;
    config.enabled &= license::unlocked();
    config.placing &= config.enabled;
    let available = unsafe { AXIsProcessTrusted() };
    let enabled = config.enabled;
    // Off, the customizer closes with the queued `configure` below; nothing asks again to see that.
    let placing = enabled && PLACING.load(Ordering::Relaxed);
    dispatch2::DispatchQueue::main()
        .exec_async(move || VISUALIZER.with(|v| v.borrow_mut().configure(config, available)));
    Ok(Value::record(vec![
        Value::Bool(available),
        Value::Bool(enabled && ACTIVE.load(Ordering::Relaxed)),
        Value::Bool(unsafe { IsSecureEventInputEnabled() }),
        Value::str(if FAILED.load(Ordering::Relaxed) {
            "macOS could not start input visualization. Check Accessibility permission and restart Dashflow."
        } else {
            ""
        }),
        Value::Bool(placing),
        // Where the placer last put the overlay; read once Done raises the confirmation count.
        Value::Number(f64::from_bits(PLACED_X.load(Ordering::Relaxed))),
        Value::Number(f64::from_bits(PLACED_Y.load(Ordering::Relaxed))),
        Value::Number(CONFIRMED.load(Ordering::Relaxed) as f64),
        Value::Number(CANCELLED.load(Ordering::Relaxed) as f64),
    ]))
}
pub fn preview() {
    dispatch2::DispatchQueue::main().exec_async(|| {
        VISUALIZER.with(|v| {
            let mut v = v.borrow_mut();
            if v.config.enabled
                && ACTIVE.load(Ordering::Relaxed)
                && !unsafe { IsSecureEventInputEnabled() }
            {
                if v.config.mode == "all" {
                    v.append("Keystrokes ", Tone::Text);
                    v.append("⇧ ⌘ K", Tone::Accent);
                } else {
                    v.chord(vec!["⇧".into(), "⌘".into(), "K".into()]);
                }
            }
        })
    });
}

fn srgb(r: f64, g: f64, b: f64, a: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a)
}
/// Dashflow's accent (AccentColor, #ff8000), for key glyphs and shortcuts.
fn accent() -> Retained<NSColor> {
    srgb(1., 0.5, 0., 1.)
}

/// Text in one font with a color per piece.
fn attributed(pieces: &[(&str, &NSColor)], font: &NSFont) -> Retained<NSMutableAttributedString> {
    let text = NSMutableAttributedString::new();
    for (piece, color) in pieces {
        let font: &AnyObject = font.as_ref();
        let color: &AnyObject = (*color).as_ref();
        let attributes = NSDictionary::from_slices(
            &[unsafe { NSFontAttributeName }, unsafe {
                NSForegroundColorAttributeName
            }],
            &[font, color],
        );
        let piece = unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(piece),
                Some(&attributes),
            )
        };
        text.appendAttributedString(&piece);
    }
    text
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Text,
    Accent,
    Secondary,
}
/// The colors of one background, fixed whatever the system appearance. Liquid Glass adapts its
/// own brightness to the content behind it, so no fixed text color reads over both light and
/// dark content: glass text uses the dynamic label colors inside the glass, which follow it.
struct Theme {
    background: String,
    text: Retained<NSColor>,
    secondary: Retained<NSColor>,
}
impl Theme {
    fn new(background: &str) -> Self {
        let (text, secondary) = match background {
            "white" => (srgb(0.11, 0.11, 0.12, 1.), srgb(0.11, 0.11, 0.12, 0.5)),
            "black" => (srgb(1., 1., 1., 1.), srgb(1., 1., 1., 0.55)),
            _ => (NSColor::labelColor(), NSColor::secondaryLabelColor()),
        };
        Self {
            background: background.into(),
            text,
            secondary,
        }
    }
    fn color(&self, tone: Tone) -> Retained<NSColor> {
        match tone {
            Tone::Text => self.text.clone(),
            Tone::Accent => accent(),
            Tone::Secondary => self.secondary.clone(),
        }
    }
    fn appearance(&self) -> Option<Retained<NSAppearance>> {
        match self.background.as_str() {
            "white" => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }),
            "black" => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }),
            _ => None,
        }
    }
    /// One rounded surface with `inner` to put content in. Corners are continuous (squircle).
    fn plate(
        &self,
        main: MainThreadMarker,
        frame: NSRect,
        radius: f64,
    ) -> (Retained<NSView>, Retained<NSView>) {
        let bounds = NSRect::new(NSPoint::ZERO, frame.size);
        if self.background == "glass" {
            if AnyClass::get(c"NSGlassEffectView").is_some() {
                // Content inside the glass follows its adaptive light or dark look.
                let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(main), frame);
                glass.setCornerRadius(radius);
                let inner = NSView::initWithFrame(NSView::alloc(main), bounds);
                glass.setContentView(Some(&inner));
                return (Retained::into_super(glass), inner);
            }
            // Before macOS 26: the closest system material.
            let effect = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(main), frame);
            effect.setMaterial(NSVisualEffectMaterial::Popover);
            effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            effect.setState(NSVisualEffectState::Active);
            effect.setWantsLayer(true);
            if let Some(layer) = effect.layer() {
                layer.setCornerRadius(radius);
                layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
                layer.setMasksToBounds(true);
            }
            let view: Retained<NSView> = Retained::into_super(effect);
            return (view.clone(), view);
        }
        let view = NSView::initWithFrame(NSView::alloc(main), frame);
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            let (fill, shadow) = if self.background == "white" {
                (srgb(1., 1., 1., 0.98), 0.2)
            } else {
                (srgb(0.1, 0.1, 0.11, 0.94), 0.4)
            };
            layer.setBackgroundColor(Some(&fill.CGColor()));
            layer.setCornerRadius(radius);
            layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
            layer.setShadowColor(Some(&NSColor::blackColor().CGColor()));
            layer.setShadowOpacity(shadow);
            layer.setShadowRadius((radius * 0.45).clamp(3., 14.));
            layer.setShadowOffset(NSSize::new(0., -2.));
        }
        (view.clone(), view)
    }
    /// One keycap: a puffy superellipse whose sides bulge slightly, lit from above with a soft
    /// vertical gradient, a hairline edge and a drop shadow that follows the shape. Glass only
    /// supports a corner radius, so it gets a large continuous one.
    fn keycap(
        &self,
        main: MainThreadMarker,
        frame: NSRect,
    ) -> (Retained<NSView>, Retained<NSView>) {
        let (w, h) = (frame.size.width, frame.size.height);
        if self.background == "glass" {
            return self.plate(main, frame, (h * 0.42).round());
        }
        let bounds = NSRect::new(NSPoint::ZERO, frame.size);
        let path = keycap_path(w, h);
        let white = self.background == "white";
        let outer = NSView::initWithFrame(NSView::alloc(main), frame);
        outer.setWantsLayer(true);
        if let Some(layer) = outer.layer() {
            layer.setShadowPath(Some(&path));
            layer.setShadowColor(Some(&NSColor::blackColor().CGColor()));
            layer.setShadowOpacity(if white { 0.34 } else { 0.55 });
            layer.setShadowRadius((h * 0.12).clamp(2., 10.));
            layer.setShadowOffset(NSSize::new(0., -(h * 0.07).clamp(1., 5.)));
        }
        let face = NSView::initWithFrame(NSView::alloc(main), bounds);
        face.setWantsLayer(true);
        if let Some(layer) = face.layer() {
            let (top, bottom, edge) = if white {
                (
                    srgb(1., 1., 1., 1.),
                    srgb(0.9, 0.9, 0.92, 1.),
                    srgb(0., 0., 0., 0.1),
                )
            } else {
                (
                    srgb(0.25, 0.25, 0.27, 1.),
                    srgb(0.11, 0.11, 0.12, 1.),
                    srgb(1., 1., 1., 0.14),
                )
            };
            let gradient = CAGradientLayer::new();
            gradient.setFrame(bounds);
            let (top, bottom) = (top.CGColor(), bottom.CGColor());
            let colors: [&AnyObject; 2] = [cg_object(&top), cg_object(&bottom)];
            unsafe { gradient.setColors(Some(&NSArray::from_slice(&colors))) };
            // Layers backing AppKit views are not flipped: y = 1 is the top.
            gradient.setStartPoint(NSPoint::new(0.5, 1.));
            gradient.setEndPoint(NSPoint::new(0.5, 0.));
            let mask = CAShapeLayer::new();
            mask.setPath(Some(&path));
            unsafe { gradient.setMask(Some(&mask)) };
            let rim = CAShapeLayer::new();
            rim.setPath(Some(&path));
            rim.setFillColor(None);
            rim.setStrokeColor(Some(&edge.CGColor()));
            // Half of the stroke falls outside the mask: a one-point hairline inside the edge.
            rim.setLineWidth(2.);
            gradient.addSublayer(&rim);
            layer.addSublayer(&gradient);
        }
        outer.addSubview(&face);
        let inner = NSView::initWithFrame(NSView::alloc(main), bounds);
        outer.addSubview(&inner);
        (outer, inner)
    }
    fn label(
        &self,
        main: MainThreadMarker,
        parts: &[(String, Tone)],
        font: &NSFont,
    ) -> Retained<NSTextField> {
        let colors: Vec<_> = parts.iter().map(|(_, tone)| self.color(*tone)).collect();
        let pieces: Vec<(&str, &NSColor)> = parts
            .iter()
            .zip(&colors)
            .map(|((part, _), color)| (part.as_str(), &**color))
            .collect();
        let text = attributed(&pieces, font);
        NSTextField::labelWithAttributedString(&text, main)
    }
}

/// Superellipse exponent of a keycap: 2 is an ellipse, higher is boxier. Around 3 the sides
/// bulge visibly while the corners stay very round.
const KEYCAP_ROUNDNESS: f64 = 2.6;
/// A keycap outline in a `w` x `h` box: a superellipse over the key's height, with straight
/// top and bottom edges added for keys wider than tall so long labels do not turn into lenses.
/// A key narrower than tall (a short repeat count) is squeezed to its width.
fn keycap_path(w: f64, h: f64) -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    let (rx, ry) = (w.min(h) / 2., h / 2.);
    let stretch = (w - h).max(0.);
    let e = 2. / KEYCAP_ROUNDNESS;
    let steps = 128;
    for i in 0..=steps {
        let t = std::f64::consts::TAU * i as f64 / steps as f64;
        let (s, c) = t.sin_cos();
        let x = rx * c.signum() * c.abs().powf(e);
        let y = ry * s.signum() * s.abs().powf(e);
        // Right half moves right by the extra width; x = 0 is shared, so the edge stays flat.
        let x = rx + x + if c > 0. { stretch } else { 0. };
        let y = ry + y;
        unsafe {
            if i == 0 {
                CGMutablePath::move_to_point(Some(&path), std::ptr::null(), x, y);
            } else {
                CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), x, y);
            }
        }
    }
    CGMutablePath::close_subpath(Some(&path));
    path
}
/// A CGColor as an Objective-C object, for the `colors` array of a gradient layer.
fn cg_object(color: &CGColor) -> &AnyObject {
    unsafe { &*(color as *const CGColor).cast::<AnyObject>() }
}

/// The position customizer's backdrop: the screen dimmed, with a glass banner at the top that
/// says how to place the sample, save and cancel.
fn dim_view(main: MainThreadMarker, screen: &NSScreen) -> Retained<NSView> {
    let full = screen.frame();
    let visible = screen.visibleFrame();
    let root = NSView::initWithFrame(NSView::alloc(main), NSRect::new(NSPoint::ZERO, full.size));
    root.setWantsLayer(true);
    if let Some(layer) = root.layer() {
        layer.setBackgroundColor(Some(&srgb(0., 0., 0., 0.38).CGColor()));
    }
    let theme = Theme::new("glass");
    let title_font = NSFont::systemFontOfSize_weight(15., unsafe { NSFontWeightSemibold });
    let body_font = NSFont::systemFontOfSize_weight(12., unsafe { NSFontWeightRegular });
    let title = theme.label(
        main,
        &[("Drag to Position".into(), Tone::Text)],
        &title_font,
    );
    let body = theme.label(
        main,
        &[(
            "Drag the key display to your desired location. Click anywhere to save or press \
             Escape to ignore changes."
                .into(),
            Tone::Secondary,
        )],
        &body_font,
    );
    let (title_fit, body_fit) = (title.fittingSize(), body.fittingSize());
    let icon_side = 26.;
    let (pad_x, pad_y, gap) = (18., 12., 14.);
    let text_width = title_fit.width.max(body_fit.width);
    let size = NSSize::new(
        (pad_x * 2. + icon_side + gap + text_width).ceil(),
        (pad_y * 2. + title_fit.height + body_fit.height).ceil(),
    );
    let frame = NSRect::new(
        NSPoint::new(
            ((full.size.width - size.width) / 2.).round(),
            (visible.origin.y + visible.size.height - full.origin.y - 16. - size.height).round(),
        ),
        size,
    );
    let (outer, inner) = theme.plate(main, frame, 18.);
    if let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str("hand.draw"),
        None,
    ) {
        let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(20., unsafe {
            NSFontWeightRegular
        });
        let image = image.imageWithSymbolConfiguration(&config).unwrap_or(image);
        let view = NSImageView::imageViewWithImage(&image, main);
        view.setContentTintColor(Some(&NSColor::labelColor()));
        view.setFrame(NSRect::new(
            NSPoint::new(pad_x, ((size.height - icon_side) / 2.).round()),
            NSSize::new(icon_side, icon_side),
        ));
        inner.addSubview(&view);
    }
    let text_x = pad_x + icon_side + gap;
    body.setFrame(NSRect::new(NSPoint::new(text_x, pad_y), body_fit));
    title.setFrame(NSRect::new(
        NSPoint::new(text_x, pad_y + body_fit.height),
        title_fit,
    ));
    inner.addSubview(&title);
    inner.addSubview(&body);
    root.addSubview(&outer);
    root
}

/// A transparent, click-through panel the overlay content is drawn into.
struct Overlay {
    panel: Retained<NSPanel>,
}
impl Overlay {
    fn new(title: &str, interactive: bool) -> Self {
        let main = MainThreadMarker::new().expect("input overlays run on the main queue");
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(main),
            NSRect::new(NSPoint::ZERO, NSSize::new(240., 64.)),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        panel.setTitle(&NSString::from_str(title));
        unsafe {
            panel.setReleasedWhenClosed(false);
        }
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        // The plates draw their own shadows; a window shadow would outline the whole panel.
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(!interactive);
        panel.setHidesOnDeactivate(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setLevel(25);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        Self { panel }
    }
    fn present(&self, view: &NSView, theme: &Theme, rect: NSRect) {
        self.panel.setAppearance(theme.appearance().as_deref());
        self.panel.setContentView(Some(view));
        self.panel.setFrame_display(rect, true);
        self.panel.orderFrontRegardless();
    }
    fn hide(&self) {
        self.panel.orderOut(None);
        self.panel.setContentView(None);
    }
}

/// Content drawn into a panel: its root view and the size of the visible part. The root is
/// larger by `MARGIN` on every side so plate shadows are not clipped.
struct Drawing {
    root: Retained<NSView>,
    size: NSSize,
    margin: f64,
}
fn drawing(main: MainThreadMarker, size: NSSize, margin: f64) -> Drawing {
    Drawing {
        root: NSView::initWithFrame(
            NSView::alloc(main),
            NSRect::new(
                NSPoint::ZERO,
                NSSize::new(size.width + margin * 2., size.height + margin * 2.),
            ),
        ),
        size,
        margin,
    }
}
fn center(label: &NSTextField, frame: NSRect) {
    let fit = label.fittingSize();
    label.setFrame(NSRect::new(
        NSPoint::new(
            frame.origin.x + (frame.size.width - fit.width) / 2.,
            frame.origin.y + (frame.size.height - fit.height) / 2.,
        ),
        fit,
    ));
}

/// One key combination: modifier glyphs and the key, as separate parts.
fn draw_chord(
    main: MainThreadMarker,
    config: &Config,
    theme: &Theme,
    parts: &[String],
    repeats: usize,
) -> Drawing {
    let s = config.size;
    let count = (repeats > 1).then(|| format!("×{repeats}"));
    match config.style.as_str() {
        "keycaps" => {
            let font = NSFont::systemFontOfSize_weight(s, unsafe { NSFontWeightMedium });
            let small = NSFont::systemFontOfSize_weight(s * 0.62, unsafe { NSFontWeightSemibold });
            let height = (s * 1.85).round();
            let gap = (s * 0.3).round();
            let mut keys: Vec<(Retained<NSTextField>, f64)> = parts
                .iter()
                .map(|part| {
                    let label = theme.label(main, &[(part.clone(), Tone::Accent)], &font);
                    let width = (label.fittingSize().width + s * 0.9).max(height).round();
                    (label, width)
                })
                .collect();
            if let Some(count) = &count {
                let label = theme.label(main, &[(count.clone(), Tone::Secondary)], &small);
                let width = (label.fittingSize().width + s * 0.7)
                    .max(height * 0.8)
                    .round();
                keys.push((label, width));
            }
            let width = keys.iter().map(|(_, w)| w).sum::<f64>() + gap * (keys.len() - 1) as f64;
            let d = drawing(main, NSSize::new(width, height), (s * 0.6).round());
            let mut x = d.margin;
            for (label, w) in keys {
                let frame = NSRect::new(NSPoint::new(x, d.margin), NSSize::new(w, height));
                let (outer, inner) = theme.keycap(main, frame);
                center(&label, NSRect::new(NSPoint::ZERO, frame.size));
                inner.addSubview(&label);
                d.root.addSubview(&outer);
                x += w + gap;
            }
            d
        }
        style => {
            let native = style == "native";
            let font = if native {
                NSFont::systemFontOfSize_weight(s, unsafe { NSFontWeightMedium })
            } else {
                NSFont::boldSystemFontOfSize(s)
            };
            let last = parts.len().saturating_sub(1);
            let mut text: Vec<(String, Tone)> = parts
                .iter()
                .enumerate()
                .map(|(i, part)| {
                    let tone = if native && i < last {
                        Tone::Accent
                    } else {
                        Tone::Text
                    };
                    let gap = if i < last {
                        if native { "\u{2009}" } else { " " }
                    } else {
                        ""
                    };
                    (format!("{part}{gap}"), tone)
                })
                .collect();
            if let Some(count) = count {
                text.push((format!("  {count}"), Tone::Secondary));
            }
            let label = theme.label(main, &text, &font);
            let fit = label.fittingSize();
            let (height, padding, radius) = if native {
                ((s * 2.).round(), s * 0.8, (s * 0.56).round())
            } else {
                ((s * 1.3 + 28.).round(), 24., ((s * 1.3 + 28.) / 2.).round())
            };
            let width = (fit.width + padding * 2.).max(height * 1.6).round();
            let d = drawing(main, NSSize::new(width, height), (s * 0.6).round());
            let frame = NSRect::new(NSPoint::new(d.margin, d.margin), NSSize::new(width, height));
            let (outer, inner) = theme.plate(main, frame, radius);
            center(&label, NSRect::new(NSPoint::ZERO, frame.size));
            inner.addSubview(&label);
            d.root.addSubview(&outer);
            d
        }
    }
}

struct Bubble {
    parts: Vec<(String, Tone)>,
    at: Instant,
    open: bool,
}
impl Bubble {
    fn len(&self) -> usize {
        self.parts.iter().map(|(t, _)| t.chars().count()).sum()
    }
}
/// "All keystrokes": typed text as stacked bubbles, newest at the bottom, older ones fading.
fn draw_bubbles(
    main: MainThreadMarker,
    config: &Config,
    theme: &Theme,
    bubbles: &[Bubble],
) -> Drawing {
    let s = config.size;
    let font = NSFont::systemFontOfSize_weight(s, unsafe { NSFontWeightRegular });
    let height = (s * 1.9).round();
    let gap = (s * 0.32).round();
    let radius = if config.style == "native" {
        (s * 0.56).round()
    } else {
        (height * 0.5).round()
    };
    let rows: Vec<(Retained<NSTextField>, f64)> = bubbles
        .iter()
        .map(|b| {
            let label = theme.label(main, &b.parts, &font);
            let width = (label.fittingSize().width + s * 1.3).max(height).round();
            (label, width)
        })
        .collect();
    let width = rows.iter().map(|(_, w)| *w).fold(0., f64::max);
    let total = height * rows.len() as f64 + gap * rows.len().saturating_sub(1) as f64;
    let d = drawing(main, NSSize::new(width, total), (s * 0.6).round());
    let count = rows.len();
    for (i, (label, w)) in rows.into_iter().enumerate() {
        let age = count - 1 - i;
        let x = match config.position.as_str() {
            "left" => 0.,
            "right" => width - w,
            _ => (width - w) / 2.,
        };
        let y = (height + gap) * age as f64;
        let frame = NSRect::new(
            NSPoint::new(d.margin + x.round(), d.margin + y),
            NSSize::new(w, height),
        );
        let (outer, inner) = theme.plate(main, frame, radius);
        outer.setAlphaValue(BUBBLE_FADE[age.min(BUBBLES - 1)]);
        center(&label, NSRect::new(NSPoint::ZERO, frame.size));
        inner.addSubview(&label);
        d.root.addSubview(&outer);
    }
    d
}

/// Where the visible part of a drawing goes on `frame` (a screen's visible frame).
fn place(config: &Config, frame: NSRect, size: NSSize) -> NSPoint {
    let inset = 32.;
    let x = match config.position.as_str() {
        "left" => frame.origin.x + inset,
        "right" => frame.origin.x + frame.size.width - size.width - inset,
        "custom" => frame.origin.x + config.x * frame.size.width - size.width / 2.,
        _ => frame.origin.x + (frame.size.width - size.width) / 2.,
    };
    let y = if config.position == "custom" {
        frame.origin.y + config.y * frame.size.height
    } else {
        frame.origin.y + 48.
    };
    NSPoint::new(
        x.clamp(
            frame.origin.x + 8.,
            (frame.origin.x + frame.size.width - size.width - 8.).max(frame.origin.x + 8.),
        )
        .round(),
        y.clamp(
            frame.origin.y + 8.,
            (frame.origin.y + frame.size.height - size.height - 8.).max(frame.origin.y + 8.),
        )
        .round(),
    )
}
fn panel_rect(d: &Drawing, at: NSPoint) -> NSRect {
    NSRect::new(
        NSPoint::new(at.x - d.margin, at.y - d.margin),
        d.root.frame().size,
    )
}

/// The position customizer: a sample overlay in an outline that follows the pointer while
/// dragged, with a Done button below it.
struct Placer {
    overlay: Overlay,
    frame: NSRect,
    /// The sample's bottom-left corner relative to the panel origin, and the sample size.
    sample: NSRect,
    drag: Option<NSPoint>,
    /// Dims the screen under the sample and holds the instructions banner.
    dim: Overlay,
    /// The stored placement when the customizer opened; Escape puts it back.
    before: (u64, u64),
}

#[derive(Default)]
struct Visualizer {
    config: Config,
    global: Option<Retained<AnyObject>>,
    local: Option<Retained<AnyObject>>,
    overlay: Option<Overlay>,
    pointer: Option<Overlay>,
    placer: Option<Placer>,
    shown: Option<Instant>,
    clicked: Option<Instant>,
    last: Vec<String>,
    repeats: usize,
    bubbles: Vec<Bubble>,
    /// Modifiers held with no key yet, shown on release as a modifier tap.
    tap: Option<NSEventModifierFlags>,
}
const MODIFIERS: [(NSEventModifierFlags, &str); 4] = [
    (NSEventModifierFlags::Control, "⌃"),
    (NSEventModifierFlags::Option, "⌥"),
    (NSEventModifierFlags::Shift, "⇧"),
    (NSEventModifierFlags::Command, "⌘"),
];
#[derive(PartialEq)]
enum Kind {
    Text,
    Navigation,
    Function,
}
impl Visualizer {
    fn stop(&mut self) {
        if let Some(monitor) = self.global.take() {
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        if let Some(monitor) = self.local.take() {
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        self.clear();
        self.close_placer();
        self.overlay = None;
        self.pointer = None;
        ACTIVE.store(false, Ordering::Relaxed);
    }
    fn clear(&mut self) {
        if let Some(o) = &self.overlay {
            o.hide();
        }
        if let Some(o) = &self.pointer {
            o.hide();
        }
        self.last.clear();
        self.repeats = 0;
        self.bubbles.clear();
        self.tap = None;
        self.shown = None;
        self.clicked = None;
    }
    fn configure(&mut self, config: Config, available: bool) {
        let opening = config.placing && !self.config.placing;
        let restyled = config.look() != self.config.look();
        if config != self.config {
            self.clear();
        }
        self.config = config;
        if !self.config.enabled || !available {
            self.stop();
            return;
        }
        if self.global.is_none() {
            let mask = NSEventMask::KeyDown
                | NSEventMask::FlagsChanged
                | NSEventMask::LeftMouseDown
                | NSEventMask::LeftMouseDragged
                | NSEventMask::LeftMouseUp
                | NSEventMask::RightMouseDown
                | NSEventMask::ScrollWheel;
            let global = block2::RcBlock::new(|event: NonNull<NSEvent>| {
                VISUALIZER.with(|v| v.borrow_mut().event(unsafe { event.as_ref() }, false));
            });
            let local = block2::RcBlock::new(|event: NonNull<NSEvent>| {
                let consumed =
                    VISUALIZER.with(|v| v.borrow_mut().event(unsafe { event.as_ref() }, true));
                if consumed {
                    std::ptr::null_mut()
                } else {
                    event.as_ptr()
                }
            });
            self.global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global);
            self.local =
                unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local) };
            let active = self.global.is_some() && self.local.is_some();
            FAILED.store(!active, Ordering::Relaxed);
            if !active {
                self.stop();
                return;
            }
            ACTIVE.store(true, Ordering::Relaxed);
        }
        if !self.config.placing {
            self.close_placer();
        } else if opening || (restyled && self.placer.is_some()) {
            self.open_placer();
        }
        self.expire();
    }
    /// Hides what has been on screen for its duration, and everything while Secure Input is on.
    /// Runs from the timers `render` and `click` schedule, so it does not wait for a data refresh.
    fn expire(&mut self) {
        if unsafe { IsSecureEventInputEnabled() } {
            self.clear();
            return;
        }
        let duration = self.config.duration;
        if self
            .shown
            .is_some_and(|at| at.elapsed().as_secs_f64() >= duration)
        {
            self.shown = None;
            self.last.clear();
            self.repeats = 0;
            if let Some(o) = &self.overlay {
                o.hide();
            }
        }
        let before = self.bubbles.len();
        self.bubbles
            .retain(|b| b.at.elapsed().as_secs_f64() < duration);
        if self.bubbles.len() != before {
            self.render();
        }
        if self
            .clicked
            .is_some_and(|at| at.elapsed().as_millis() >= 350)
        {
            if let Some(o) = &self.pointer {
                o.hide();
            }
            self.clicked = None;
        }
    }
    fn expire_after(seconds: f64) {
        if let Ok(when) = dispatch2::DispatchTime::try_from(Duration::from_secs_f64(seconds + 0.02))
        {
            let _ = dispatch2::DispatchQueue::main()
                .after(when, || VISUALIZER.with(|v| v.borrow_mut().expire()));
        }
    }
    /// Returns whether a local event was the placer's and should not reach the window.
    fn event(&mut self, event: &NSEvent, local: bool) -> bool {
        let kind = event.r#type();
        if matches!(
            kind,
            NSEventType::LeftMouseDown
                | NSEventType::LeftMouseDragged
                | NSEventType::LeftMouseUp
                | NSEventType::KeyDown
        ) && self.placer_event(event, local)
        {
            return local;
        }
        if !self.config.enabled || unsafe { IsSecureEventInputEnabled() } {
            self.clear();
            return false;
        }
        match kind {
            NSEventType::KeyDown => self.key(event),
            NSEventType::FlagsChanged => self.flags(event),
            NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::ScrollWheel
                if self.config.mouse =>
            {
                self.click(event)
            }
            _ => {}
        }
        false
    }
    fn modifiers(flags: NSEventModifierFlags) -> Vec<String> {
        MODIFIERS
            .iter()
            .filter(|(flag, _)| flags.contains(*flag))
            .map(|(_, glyph)| glyph.to_string())
            .collect()
    }
    /// A modifier pressed and released on its own, for example a Shift or Command tap.
    fn flags(&mut self, event: &NSEvent) {
        let all = MODIFIERS
            .iter()
            .fold(NSEventModifierFlags::empty(), |a, (f, _)| a | *f);
        let held = event.modifierFlags() & all;
        if !held.is_empty() {
            self.tap = Some(self.tap.unwrap_or(held) | held);
            return;
        }
        let Some(tapped) = self.tap.take() else {
            return;
        };
        if !self.config.modifiers {
            return;
        }
        let glyphs = Self::modifiers(tapped);
        if self.config.mode == "all" {
            self.append(&glyphs.join(" "), Tone::Accent);
        } else {
            self.chord(glyphs);
        }
    }
    fn glyph(event: &NSEvent) -> Option<(String, Kind)> {
        let named = |s: &str| Some((s.to_string(), Kind::Navigation));
        let function = |n: u8| Some((format!("F{n}"), Kind::Function));
        match event.keyCode() {
            36 | 76 => named("↩"),
            48 => named("⇥"),
            49 => Some(("Space".into(), Kind::Text)),
            51 => named("⌫"),
            53 => named("⎋"),
            115 => named("↖"),
            119 => named("↘"),
            116 => named("⇞"),
            121 => named("⇟"),
            117 => named("⌦"),
            123 => named("←"),
            124 => named("→"),
            125 => named("↓"),
            126 => named("↑"),
            122 => function(1),
            120 => function(2),
            99 => function(3),
            118 => function(4),
            96 => function(5),
            97 => function(6),
            98 => function(7),
            100 => function(8),
            101 => function(9),
            109 => function(10),
            103 => function(11),
            111 => function(12),
            105 => function(13),
            107 => function(14),
            113 => function(15),
            106 => function(16),
            64 => function(17),
            79 => function(18),
            80 => function(19),
            90 => function(20),
            _ => {
                let key = event
                    .charactersIgnoringModifiers()
                    .map(|s| {
                        s.to_string()
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(4)
                            .collect::<String>()
                            .to_uppercase()
                    })
                    .unwrap_or_default();
                (!key.is_empty()).then_some((key, Kind::Text))
            }
        }
    }
    fn key(&mut self, event: &NSEvent) {
        self.tap = None;
        let Some((key, kind)) = Self::glyph(event) else {
            return;
        };
        let flags = event.modifierFlags();
        let command = flags.contains(NSEventModifierFlags::Command);
        let shortcut = command
            || flags.contains(NSEventModifierFlags::Option)
            || flags.contains(NSEventModifierFlags::Control);
        if kind == Kind::Function && !self.config.functions {
            return;
        }
        let mut parts = Self::modifiers(flags);
        parts.push(key.clone());
        if self.config.mode == "all" {
            if shortcut || kind == Kind::Function {
                self.append(&parts.join(" "), Tone::Accent);
                return;
            }
            match (kind, event.keyCode()) {
                (_, 36 | 76) => {
                    if self.config.navigation {
                        self.append("↩", Tone::Accent);
                    }
                    if let Some(b) = self.bubbles.last_mut() {
                        b.open = false;
                    }
                }
                (_, 51) if self.config.letters && self.erase() => {}
                (Kind::Navigation, _) => {
                    if self.config.navigation {
                        self.append(&key, Tone::Accent);
                    }
                }
                _ => {
                    if self.config.letters {
                        let typed: String = event
                            .characters()
                            .map(|s| s.to_string().chars().filter(|c| !c.is_control()).collect())
                            .unwrap_or_default();
                        if !typed.is_empty() {
                            self.append(&typed, Tone::Text);
                        }
                    }
                }
            }
            return;
        }
        let wanted = match self.config.mode.as_str() {
            "shortcuts" => command,
            _ => shortcut,
        };
        if wanted || kind == Kind::Function {
            self.chord(parts);
        }
    }
    /// Backspace in "all keystrokes" mode removes the last typed character of the open bubble.
    fn erase(&mut self) -> bool {
        let Some(bubble) = self.bubbles.last_mut().filter(|b| b.open) else {
            return false;
        };
        let Some((text, Tone::Text)) = bubble.parts.last_mut() else {
            return false;
        };
        text.pop();
        if text.is_empty() {
            bubble.parts.pop();
        }
        bubble.at = Instant::now();
        if bubble.parts.is_empty() {
            self.bubbles.pop();
        }
        self.render();
        Self::expire_after(self.config.duration);
        true
    }
    fn chord(&mut self, parts: Vec<String>) {
        if self.last == parts {
            self.repeats = (self.repeats + 1).min(999);
        } else {
            self.last = parts;
            self.repeats = 1;
        }
        self.shown = Some(Instant::now());
        self.render();
        Self::expire_after(self.config.duration);
    }
    fn append(&mut self, text: &str, tone: Tone) {
        let now = Instant::now();
        let fresh = self.bubbles.last().is_none_or(|b| {
            !b.open
                || b.at.elapsed().as_secs_f64() >= BUBBLE_PAUSE
                || b.len() >= BUBBLE_LIMIT
                || (b.len() >= BUBBLE_WRAP && text == " ")
        });
        if fresh {
            if text == " " {
                return;
            }
            self.bubbles.push(Bubble {
                parts: vec![],
                at: now,
                open: true,
            });
            if self.bubbles.len() > BUBBLES {
                self.bubbles.remove(0);
            }
        }
        let bubble = self.bubbles.last_mut().expect("a bubble was just ensured");
        // Glyphs stand apart from the words around them.
        let spaced = bubble.parts.last().is_some_and(|(t, last)| {
            !t.ends_with(' ') && (tone != Tone::Text || *last != Tone::Text)
        });
        if spaced && !text.starts_with(' ') {
            bubble.parts.push((" ".into(), Tone::Text));
        }
        match bubble.parts.last_mut() {
            Some((last, t)) if *t == tone => last.push_str(text),
            _ => bubble.parts.push((text.into(), tone)),
        }
        bubble.at = now;
        self.render();
        Self::expire_after(self.config.duration);
    }
    fn screen() -> Option<Retained<NSScreen>> {
        let main = MainThreadMarker::new()?;
        let point = NSEvent::mouseLocation();
        NSScreen::screens(main)
            .iter()
            .find(|s| {
                let r = s.frame();
                point.x >= r.origin.x
                    && point.x <= r.origin.x + r.size.width
                    && point.y >= r.origin.y
                    && point.y <= r.origin.y + r.size.height
            })
            .or_else(|| NSScreen::mainScreen(main))
    }
    fn render(&mut self) {
        let (Some(main), Some(screen)) = (MainThreadMarker::new(), Self::screen()) else {
            return;
        };
        let theme = Theme::new(&self.config.background);
        let d = if self.config.mode == "all" {
            if self.bubbles.is_empty() {
                if let Some(o) = &self.overlay {
                    o.hide();
                }
                return;
            }
            draw_bubbles(main, &self.config, &theme, &self.bubbles)
        } else {
            if self.last.is_empty() {
                return;
            }
            draw_chord(main, &self.config, &theme, &self.last, self.repeats)
        };
        let at = place(&self.config, screen.visibleFrame(), d.size);
        self.overlay
            .get_or_insert_with(|| Overlay::new("Dashflow Keystrokes", false))
            .present(&d.root, &theme, panel_rect(&d, at));
    }
    fn click(&mut self, event: &NSEvent) {
        if self.config.mode == "all" {
            if matches!(
                event.r#type(),
                NSEventType::LeftMouseDown | NSEventType::RightMouseDown
            ) {
                self.append("🖱", Tone::Text);
            }
            return;
        }
        let label = match event.r#type() {
            NSEventType::LeftMouseDown => "●",
            NSEventType::RightMouseDown => "R",
            NSEventType::ScrollWheel => {
                if event.scrollingDeltaY() >= 0. {
                    "↑"
                } else {
                    "↓"
                }
            }
            _ => return,
        };
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let theme = Theme::new(&self.config.background);
        let side = 44.;
        let d = drawing(main, NSSize::new(side, side), 10.);
        let frame = NSRect::new(NSPoint::new(d.margin, d.margin), d.size);
        let (outer, inner) = theme.plate(main, frame, side / 2.);
        let font = NSFont::systemFontOfSize_weight(18., unsafe { NSFontWeightSemibold });
        let text = theme.label(main, &[(label.into(), Tone::Accent)], &font);
        center(&text, NSRect::new(NSPoint::ZERO, frame.size));
        inner.addSubview(&text);
        d.root.addSubview(&outer);
        let point = NSEvent::mouseLocation();
        self.pointer
            .get_or_insert_with(|| Overlay::new("Dashflow Pointer", false))
            .present(
                &d.root,
                &theme,
                panel_rect(&d, NSPoint::new(point.x - side / 2., point.y - side / 2.)),
            );
        self.clicked = Some(Instant::now());
        Self::expire_after(0.35);
    }

    fn open_placer(&mut self) {
        let (Some(main), Some(screen)) = (MainThreadMarker::new(), Self::screen()) else {
            return;
        };
        let visible = screen.visibleFrame();
        let theme = Theme::new(&self.config.background);
        let sample = if self.config.mode == "all" {
            let bubble = |text: &str, tone, age: u64| Bubble {
                parts: vec![("Typed text ".into(), Tone::Text), (text.into(), tone)],
                at: Instant::now() - Duration::from_millis(age),
                open: false,
            };
            draw_bubbles(
                main,
                &self.config,
                &theme,
                &[
                    bubble("⌘ C", Tone::Accent, 1),
                    bubble("⇧ ⌘ K", Tone::Accent, 0),
                ],
            )
        } else {
            draw_chord(
                main,
                &self.config,
                &theme,
                &["⇧".into(), "⌘".into(), "K".into()],
                1,
            )
        };
        // Keep the current spot while restyling; otherwise start where the overlay shows.
        let anchor = match &self.placer {
            Some(p) => NSPoint::new(
                p.frame.origin.x + p.sample.origin.x + p.sample.size.width / 2.,
                p.frame.origin.y + p.sample.origin.y,
            ),
            None => {
                let at = place(&self.config, visible, sample.size);
                NSPoint::new(at.x + sample.size.width / 2., at.y)
            }
        };
        let pad = 12.;
        let outline = NSSize::new(sample.size.width + pad * 2., sample.size.height + pad * 2.);
        let margin = 14.;
        let root = NSView::initWithFrame(
            NSView::alloc(main),
            NSRect::new(
                NSPoint::ZERO,
                NSSize::new(outline.width + margin * 2., outline.height + margin * 2.),
            ),
        );
        // The outline around the sample, in the accent color.
        let outline_frame = NSRect::new(NSPoint::new(margin, margin), outline);
        let border = NSView::initWithFrame(NSView::alloc(main), outline_frame);
        border.setWantsLayer(true);
        if let Some(layer) = border.layer() {
            layer.setBorderColor(Some(&accent().CGColor()));
            layer.setBorderWidth(2.);
            layer.setCornerRadius(16.);
            layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
            layer.setBackgroundColor(Some(&srgb(1., 0.5, 0., 0.1).CGColor()));
        }
        root.addSubview(&border);
        let sample_origin = NSPoint::new(margin + pad, margin + pad);
        let sample_view = sample.root.clone();
        sample_view.setFrameOrigin(NSPoint::new(
            sample_origin.x - sample.margin,
            sample_origin.y - sample.margin,
        ));
        root.addSubview(&sample_view);
        let sample_rect = NSRect::new(sample_origin, sample.size);
        let frame = NSRect::new(
            NSPoint::new(
                anchor.x - sample_rect.origin.x - sample.size.width / 2.,
                anchor.y - sample_rect.origin.y,
            ),
            root.frame().size,
        );
        let (overlay, dim, before) = match self.placer.take() {
            Some(p) => (p.overlay, p.dim, p.before),
            None => {
                let overlay = Overlay::new("Dashflow Keystrokes Position", true);
                // Above the dimmed screen.
                overlay.panel.setLevel(26);
                let dim = Overlay::new("Dashflow Keystrokes Position Backdrop", true);
                dim.present(
                    &dim_view(main, &screen),
                    &Theme::new("glass"),
                    screen.frame(),
                );
                let before = (
                    PLACED_X.load(Ordering::Relaxed),
                    PLACED_Y.load(Ordering::Relaxed),
                );
                (overlay, dim, before)
            }
        };
        overlay.present(&root, &theme, frame);
        self.placer = Some(Placer {
            overlay,
            frame,
            sample: sample_rect,
            drag: None,
            dim,
            before,
        });
        PLACING.store(true, Ordering::Relaxed);
        self.record_placement();
    }
    fn close_placer(&mut self) {
        if let Some(p) = self.placer.take() {
            p.overlay.hide();
            p.dim.hide();
        }
        PLACING.store(false, Ordering::Relaxed);
    }
    /// Stores the sample's anchor (bottom center) as a fraction of the visible frame.
    fn record_placement(&self) {
        let (Some(p), Some(screen)) = (&self.placer, Self::screen()) else {
            return;
        };
        let visible = screen.visibleFrame();
        let x = (p.frame.origin.x + p.sample.origin.x + p.sample.size.width / 2.
            - visible.origin.x)
            / visible.size.width;
        let y = (p.frame.origin.y + p.sample.origin.y - visible.origin.y) / visible.size.height;
        PLACED_X.store(x.clamp(0., 1.).to_bits(), Ordering::Relaxed);
        PLACED_Y.store(y.clamp(0., 1.).to_bits(), Ordering::Relaxed);
    }
    /// Dragging the sample; a click anywhere else saves and Escape restores the old spot.
    /// Returns whether the event was the placer's.
    fn placer_event(&mut self, event: &NSEvent, local: bool) -> bool {
        let Some(main) = MainThreadMarker::new() else {
            return false;
        };
        let Some(p) = &mut self.placer else {
            return false;
        };
        let mouse = NSEvent::mouseLocation();
        match event.r#type() {
            NSEventType::KeyDown => {
                if event.keyCode() != ESCAPE {
                    return false;
                }
                PLACED_X.store(p.before.0, Ordering::Relaxed);
                PLACED_Y.store(p.before.1, Ordering::Relaxed);
                CANCELLED.fetch_add(1, Ordering::Relaxed);
                self.close_placer();
                true
            }
            NSEventType::LeftMouseDown => {
                let on_sample = local
                    && event.window(main).is_some_and(|w| {
                        std::ptr::eq(
                            Retained::as_ptr(&w),
                            Retained::as_ptr(&p.overlay.panel).cast(),
                        )
                    });
                if !on_sample {
                    self.record_placement();
                    CONFIRMED.fetch_add(1, Ordering::Relaxed);
                    self.close_placer();
                    return true;
                }
                let at = NSPoint::new(mouse.x - p.frame.origin.x, mouse.y - p.frame.origin.y);
                p.drag = Some(at);
                true
            }
            NSEventType::LeftMouseDragged => {
                let Some(grab) = p.drag else {
                    return false;
                };
                let mut origin = NSPoint::new(mouse.x - grab.x, mouse.y - grab.y);
                if let Some(screen) = Self::screen() {
                    let visible = screen.visibleFrame();
                    let middle = visible.origin.x + visible.size.width / 2.;
                    let anchor = origin.x + p.sample.origin.x + p.sample.size.width / 2.;
                    if (anchor - middle).abs() < SNAP {
                        origin.x += middle - anchor;
                    }
                }
                p.frame.origin = NSPoint::new(origin.x.round(), origin.y.round());
                p.overlay.panel.setFrameOrigin(p.frame.origin);
                self.record_placement();
                true
            }
            NSEventType::LeftMouseUp => {
                if p.drag.take().is_none() {
                    return false;
                }
                self.record_placement();
                true
            }
            _ => false,
        }
    }
}
