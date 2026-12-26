//! Read-only permission checks. Opening a pane never requests a grant automatically.
use exact_runner::Value;
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: core_foundation::dictionary::CFDictionaryRef)
    -> bool;
    static kAXTrustedCheckOptionPrompt: core_foundation::string::CFStringRef;
}
/// Whether this app may drive other apps (paste needs it).
pub fn accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}
/// The source app's `requestAccessibilityAccess`: asks macOS to prompt, and when the app is still
/// untrusted half a second later (the prompt was dismissed or never shown) opens the pane.
pub fn request_accessibility() -> Result<(), String> {
    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;
    let key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) };
    let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
    let trusted = unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) };
    if !trusted {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if !accessibility_trusted() {
                let _ = open("accessibility");
            }
        });
    }
    Ok(())
}
pub fn status() -> Value {
    let accessibility = unsafe { AXIsProcessTrusted() };
    let screen = objc2_core_graphics::CGPreflightScreenCaptureAccess();
    let disk = [
        super::local::home().join("Library/Application Support/com.apple.TCC/TCC.db"),
        std::path::PathBuf::from("/Library/Application Support/com.apple.TCC/TCC.db"),
    ]
    .iter()
    .any(|p| std::fs::File::open(p).is_ok());
    Value::record(vec![
        Value::Bool(accessibility),
        Value::Bool(screen),
        Value::Bool(disk),
    ])
}
pub fn open(kind: &str) -> Result<(), String> {
    let pane = match kind {
        "accessibility" => "Privacy_Accessibility",
        "screen" => "Privacy_ScreenCapture",
        "disk" => "Privacy_AllFiles",
        _ => return Err("Unknown permission.".into()),
    };
    super::macos::open_url(&format!(
        "x-apple.systempreferences:com.apple.preference.security?{pane}"
    ))
}
