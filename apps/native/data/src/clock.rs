//! The wall clock behind the license and the clipboard history's age rules.
use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since the epoch.
pub fn now_ms() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    now + ahead_ms()
}

/// How far the test clock runs ahead: the milliseconds in the file `DASHFLOW_TEST_CLOCK` names, read
/// on every call so a scenario can move time while the app runs. Only with test overrides (`build.rs`).
#[cfg(test_overrides)]
fn ahead_ms() -> i64 {
    std::env::var_os("DASHFLOW_TEST_CLOCK")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

#[cfg(not(test_overrides))]
fn ahead_ms() -> i64 {
    0
}
