//! Polar's public license key endpoints and Dashflow's identifiers there (docs/POLAR.md, ADR 0003).
//! The only module that knows Polar's requests and answers. None of the identifiers is a secret, no request
//! carries an access token or a `Polar-Version`, and no answer is ever logged: it holds customer data.
use super::license::Tier;
use exact_runner::{Outcome, Request};
use serde_json::{Value, json};

/// One Polar environment. Sandbox and live have separate identifiers, so a sandbox key never unlocks a release.
struct Environment {
    server: &'static str,
    organization: &'static str,
    /// The benefit behind the License Keys of each plan.
    pro: &'static str,
    lifetime: &'static str,
    portal: &'static str,
}

/// The live setup does not exist yet, so an Official Build without test overrides does not compile.
#[cfg(not(test_overrides))]
const POLAR: Environment = Environment {
    server: "https://api.polar.sh",
    organization: "",
    pro: "",
    lifetime: "",
    portal: "",
};
#[cfg(not(test_overrides))]
const _: () = assert!(
    !super::license::LICENSE_CHECK || !POLAR.organization.is_empty(),
    "an Official Build needs the live Polar setup (docs/POLAR.md)"
);

/// A build with test overrides (`build.rs`) uses the sandbox, or at compile time another server that
/// answers for it, such as the test suite's stand-in: `DASHFLOW_POLAR_URL`.
#[cfg(test_overrides)]
const POLAR: Environment = Environment {
    server: match option_env!("DASHFLOW_POLAR_URL") {
        Some(url) => url,
        None => "https://sandbox-api.polar.sh",
    },
    organization: "67705f2f-7996-4d03-bf8f-8dc7b512e50e",
    pro: "53f77c98-18b9-4f48-82cd-53a428a8bb83",
    lifetime: "879a8306-fac1-42c5-865f-898dfc3aa615",
    portal: "https://sandbox.polar.sh/dashflow-inc/portal",
};

/// Where customers see their License Keys and remove Activations.
pub const PORTAL: &str = POLAR.portal;

/// The grant the requests need.
pub fn grant() -> String {
    format!("net.fetch {}", POLAR.server)
}

/// The plan a benefit ID stands for; an unknown one unlocks nothing.
pub fn tier(benefit: &str) -> Option<Tier> {
    match benefit {
        "" => None,
        id if id == POLAR.pro => Some(Tier::Pro),
        id if id == POLAR.lifetime => Some(Tier::Lifetime),
        _ => None,
    }
}

/// Uses one Activation of `key` for the Mac called `label`. Not idempotent: every success uses another one.
pub fn activate(key: &str, label: &str) -> Request {
    call("activate", json!({ "key": key, "label": label }))
}

/// Releases an Activation.
pub fn deactivate(key: &str, activation: &str) -> Request {
    call(
        "deactivate",
        json!({ "key": key, "activation_id": activation }),
    )
}

/// Off the lane shared with storage, so a slow answer never holds up an export.
fn call(endpoint: &str, mut body: Value) -> Request {
    body["organization_id"] = POLAR.organization.into();
    let url = format!(
        "{}/v1/customer-portal/license-keys/{endpoint}",
        POLAR.server
    );
    Request::post_json(&url, &body.to_string())
        .timeout(15_000)
        .independent_http(256 * 1024)
}

/// What an answer says about a License Key.
pub enum Verdict {
    /// Granted, with Polar's body (null when it sent none).
    Success(Value),
    /// Polar does not know the key or the Activation, or no longer accepts it.
    NotFound,
    /// Every Activation of the key is in use.
    LimitReached,
    /// The key cannot be activated, for another reason.
    Forbidden,
    /// No answer arrived: no verdict.
    Unreachable,
    /// A server error, rate limit or an answer that is not Polar's: no verdict.
    Unclear,
}

pub fn verdict(outcome: Outcome) -> Verdict {
    let response = match outcome {
        Outcome::Response(response) => response,
        _ => return Verdict::Unreachable,
    };
    let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    let detail = body["detail"].as_str().unwrap_or_default();
    match (response.status, body["error"].as_str()) {
        (200..=299, _) => Verdict::Success(body),
        (404, Some("ResourceNotFound")) => Verdict::NotFound,
        // Only the wording tells the reasons apart.
        (403, Some("NotPermitted")) if detail.contains("activation limit") => Verdict::LimitReached,
        (403, Some("NotPermitted")) => Verdict::Forbidden,
        _ => Verdict::Unclear,
    }
}
