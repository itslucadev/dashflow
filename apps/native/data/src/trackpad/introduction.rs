//! The one-time notice that the trackpad's edges now do something, with a way out. It appears where
//! notifications do and waits for an answer.
use super::overlay::{Place, glass, panel, place, symbol};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::{
    NSButton, NSColor, NSFont, NSFontWeightSemibold, NSImageView, NSPanel, NSTextField,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};
use std::cell::RefCell;

const SIZE: NSSize = NSSize::new(340., 142.);
const INSET: f64 = 16.;
const TEXT: f64 = 56.;

define_class!(
    // SAFETY: NSObject has no subclassing requirements and nothing here implements `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DashflowTrackpadIntroduction"]
    #[ivars = fn(bool)]
    struct Buttons;

    unsafe impl NSObjectProtocol for Buttons {}

    impl Buttons {
        #[unsafe(method(keep:))]
        fn keep(&self, _: Option<&AnyObject>) {
            self.answer(true);
        }
        #[unsafe(method(turnOff:))]
        fn turn_off(&self, _: Option<&AnyObject>) {
            self.answer(false);
        }
    }
);
impl Buttons {
    fn new(main: MainThreadMarker, answer: fn(bool)) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(answer);
        // SAFETY: `NSObject`'s designated initializer.
        unsafe { msg_send![super(this), init] }
    }
    fn answer(&self, keep: bool) {
        self.ivars()(keep);
        // The buttons are still handling this click.
        dispatch2::DispatchQueue::main().exec_async(hide);
    }
}

thread_local! {
    static NOTICE: RefCell<Option<(Retained<NSPanel>, Retained<Buttons>)>> =
        const { RefCell::new(None) };
}

/// Closes the notice without an answer. On the main thread.
pub fn hide() {
    if let Some((panel, _buttons)) = NOTICE.take() {
        panel.orderOut(None);
    }
}

/// Shows the notice, unless it is already there. `answer` hears whether to keep the feature on.
/// On the main thread.
pub fn show(main: MainThreadMarker, answer: fn(bool)) {
    if NOTICE.with_borrow(Option::is_some) {
        return;
    }
    let panel = panel(main, "Trackpad Controls", SIZE);
    let content = glass(main, &panel, SIZE, 16.);
    let width = SIZE.width - TEXT - INSET;

    let icon = NSImageView::initWithFrame(
        NSImageView::alloc(main),
        NSRect::new(
            NSPoint::new(INSET, SIZE.height - 44.),
            NSSize::new(28., 28.),
        ),
    );
    icon.setImage(symbol("rectangle.and.hand.point.up.left", 20.).as_deref());
    icon.setContentTintColor(Some(&NSColor::controlAccentColor()));

    let title = NSTextField::labelWithString(ns_string!("Trackpad Controls"), main);
    // SAFETY: AppKit's constant.
    let weight = unsafe { NSFontWeightSemibold };
    title.setFont(Some(&NSFont::systemFontOfSize_weight(13., weight)));
    title.setFrame(NSRect::new(
        NSPoint::new(TEXT, SIZE.height - 36.),
        NSSize::new(width, 18.),
    ));
    let text = NSTextField::wrappingLabelWithString(
        ns_string!(
            "Slide one finger along the right edge of your trackpad to change the volume, and along the left edge to change the brightness."
        ),
        main,
    );
    text.setFont(Some(&NSFont::systemFontOfSize(12.)));
    text.setTextColor(Some(&NSColor::secondaryLabelColor()));
    text.setFrame(NSRect::new(
        NSPoint::new(TEXT, 52.),
        NSSize::new(width, 50.),
    ));

    let buttons = Buttons::new(main, answer);
    let button = |title: &str, action| {
        // SAFETY: `buttons` implements both actions and lives as long as the panel.
        unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(&buttons),
                Some(action),
                main,
            )
        }
    };
    let keep = button("OK", sel!(keep:));
    let off = button("Turn Off", sel!(turnOff:));
    let mut right = SIZE.width - INSET;
    for button in [&keep, &off] {
        button.sizeToFit();
        let size = NSSize::new(
            button.frame().size.width.max(76.),
            button.frame().size.height,
        );
        right -= size.width;
        button.setFrame(NSRect::new(NSPoint::new(right, 14.), size));
        right -= 8.;
        content.addSubview(button);
    }
    content.addSubview(&icon);
    content.addSubview(&title);
    content.addSubview(&text);
    place(main, &panel, SIZE, Place::TopRight);
    panel.orderFrontRegardless();
    NOTICE.set(Some((panel, buttons)));
}
