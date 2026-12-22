//! The license module: owns the license state and answers the one question the rest of the app may
//! ask, whether the Pro Features are unlocked. Terms: GLOSSARY.md, "Licensing". Decisions: ADR 0001-0003.
use exact_runner::Value;

/// Whether this build asks for a License Key: the Official Build's compile-time switch,
/// `DASHFLOW_LICENSE_CHECK=1`. Off by default, so building from source gives a Self-Built Version.
const LICENSE_CHECK: bool = match option_env!("DASHFLOW_LICENSE_CHECK") {
    Some(value) => matches!(value.as_bytes(), b"1"),
    None => false,
};

/// One Polar environment, from docs/POLAR.md. Nothing in it is secret.
struct Polar {
    api: &'static str,
    pro_checkout: &'static str,
    lifetime_checkout: &'static str,
    portal: &'static str,
}

/// Live. The links stay empty until Lucas has created the live products; the check below then lets
/// an Official Build compile.
#[cfg(not(test_overrides))]
const POLAR: Polar = Polar {
    api: "https://api.polar.sh",
    pro_checkout: "",
    lifetime_checkout: "",
    portal: "",
};

#[cfg(not(test_overrides))]
const _: () = assert!(
    !LICENSE_CHECK
        || !(POLAR.pro_checkout.is_empty()
            || POLAR.lifetime_checkout.is_empty()
            || POLAR.portal.is_empty()),
    "DASHFLOW_LICENSE_CHECK=1 needs Polar's live checkout and portal links: fill them in at `POLAR` in \
     data/src/license.rs, or set DASHFLOW_TEST_OVERRIDES=1 to build against the sandbox"
);

/// The sandbox. Only with test overrides, which a release build refuses (`build.rs`), so a release
/// contains none of it. `DASHFLOW_POLAR_URL` names another server at compile time: the test suite's stand-in.
#[cfg(test_overrides)]
const POLAR: Polar = Polar {
    api: match option_env!("DASHFLOW_POLAR_URL") {
        Some(url) => url,
        None => "https://sandbox-api.polar.sh",
    },
    pro_checkout: "https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_qJsAD1JRLhengju0VKGtg9tSvnlMlRL0Al14q1N9WGX/redirect",
    lifetime_checkout: "https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_z8ui5z2d9oZAGT2bmfQUCqXKvoAfHjpxUOgbD2toQJz/redirect",
    portal: "https://sandbox.polar.sh/dashflow-inc/portal",
};

/// The grants the license check needs. A Self-Built Version gets none, so it cannot reach Polar.
pub fn grants() -> Vec<String> {
    if LICENSE_CHECK {
        vec![format!("net.fetch {}", POLAR.api)]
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

/// Opens one of Polar's pages in the default browser: "pro" or "lifetime" for that plan's checkout,
/// "portal" for the customer portal.
pub fn open(page: &str) -> Result<(), String> {
    let link = match page {
        "pro" => POLAR.pro_checkout,
        "lifetime" => POLAR.lifetime_checkout,
        "portal" => POLAR.portal,
        _ => return Err(format!("Polar has no page \"{page}\".")),
    };
    browse(link).map_err(|_| "macOS couldn't open the page in your browser.".into())
}

/// With test overrides, `DASHFLOW_TEST_BROWSER` names a file that gets the link instead of the browser:
/// Exact opens web links for real even in a test drive.
fn browse(link: &str) -> Result<(), String> {
    #[cfg(test_overrides)]
    if let Some(path) = std::env::var_os("DASHFLOW_TEST_BROWSER") {
        use std::io::Write;
        return std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| writeln!(file, "{link}"))
            .map_err(|error| error.to_string());
    }
    #[cfg(target_os = "macos")]
    return super::macos::open_url(link);
    #[cfg(not(target_os = "macos"))]
    Err(format!("Requires macOS: {link}"))
}
