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
    // An Official Build that cannot update itself would strand everyone who installs it.
    println!("cargo:rerun-if-env-changed=DASHFLOW_LICENSE_CHECK");
    println!("cargo:rerun-if-changed=../app.json");
    if std::env::var("DASHFLOW_LICENSE_CHECK").as_deref() == Ok("1")
        && std::env::var("EXACT_UPDATE_TRUST").as_deref() == Ok("production")
    {
        let manifest = std::fs::read_to_string("../app.json").expect("read app.json");
        assert!(
            manifest.contains("\"SUFeedURL\"") && manifest.contains("\"SUPublicEDKey\""),
            "The Official Build needs its update feed: see docs/RELEASE.md"
        );
    }
}
