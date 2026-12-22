//! `cfg(test_overrides)`: another Polar server, a test clock, and files in place of the browser and iCloud's
//! settings, for the E2E suite and the Polar sandbox.
//! Opt-in, because Exact builds development apps without debug assertions, and refused in a release.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(test_overrides)");
    println!("cargo:rerun-if-env-changed=DASHFLOW_TEST_OVERRIDES");
    println!("cargo:rerun-if-env-changed=EXACT_UPDATE_TRUST");
    if std::env::var("DASHFLOW_TEST_OVERRIDES").as_deref() == Ok("1") {
        assert!(
            std::env::var("EXACT_UPDATE_TRUST").as_deref() != Ok("production"),
            "DASHFLOW_TEST_OVERRIDES=1 is for tests: a release build cannot have test overrides"
        );
        println!("cargo:rustc-cfg=test_overrides");
    }
}
