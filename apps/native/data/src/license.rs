//! The license module: owns the license state and answers the one question the rest of the app may
//! ask, whether the Pro Features are unlocked. Terms: GLOSSARY.md, "Licensing". Decisions: ADR 0001-0003.
use exact_runner::Value;

/// Whether this build asks for a License Key: the Official Build's compile-time switch,
/// `DASHFLOW_LICENSE_CHECK=1`. Off by default, so building from source gives a Self-Built Version.
const LICENSE_CHECK: bool = match option_env!("DASHFLOW_LICENSE_CHECK") {
    Some(value) => matches!(value.as_bytes(), b"1"),
    None => false,
};

/// The Polar server. A build with test overrides (`build.rs`) may name another one at compile time,
/// the sandbox or the test suite's stand-in: `DASHFLOW_POLAR_URL`.
#[cfg(test_overrides)]
const POLAR: &str = match option_env!("DASHFLOW_POLAR_URL") {
    Some(url) => url,
    None => "https://api.polar.sh",
};
#[cfg(not(test_overrides))]
const POLAR: &str = "https://api.polar.sh";

/// The grants the license check needs. A Self-Built Version gets none, so it cannot reach Polar.
pub fn grants() -> Vec<String> {
    if LICENSE_CHECK {
        vec![format!("net.fetch {POLAR}")]
    } else {
        vec![]
    }
}

#[derive(Clone, Copy)]
enum Tier {
    SelfBuilt,
    Free,
}

fn tier() -> Tier {
    if LICENSE_CHECK {
        Tier::Free
    } else {
        Tier::SelfBuilt
    }
}

/// Whether the Pro Features are unlocked.
pub fn unlocked() -> bool {
    match tier() {
        Tier::SelfBuilt => true,
        Tier::Free => false,
    }
}

/// The view's `LicenseStatus`.
pub fn status() -> Value {
    let tier = match tier() {
        Tier::SelfBuilt => "self-built",
        Tier::Free => "free",
    };
    Value::record(vec![Value::str(tier), Value::Bool(unlocked())])
}
