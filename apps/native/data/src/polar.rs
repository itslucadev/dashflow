//! Polar's public license key endpoints (docs/POLAR.md, ADR 0003): the only module that knows their
//! requests and answers. No request carries an access token or a `Polar-Version`, and no answer is ever
//! logged: it holds customer data.
use super::license::{POLAR, Tier};
use exact_runner::{Outcome, Request};
use serde_json::{Value, json};

/// The plan a benefit ID stands for; an unknown one unlocks nothing.
pub fn tier(benefit: &str) -> Option<Tier> {
    match benefit {
        "" => None,
        id if id == POLAR.pro_benefit => Some(Tier::Pro),
        id if id == POLAR.lifetime_benefit => Some(Tier::Lifetime),
        _ => None,
    }
}

/// Uses one Activation of `key` for the Mac called `label`. Not idempotent: every success uses another one.
pub fn activate(key: &str, label: &str) -> Request {
    call("activate", json!({ "key": key, "label": label }))
}

/// Asks whether Polar still accepts `key` on the Mac with this Activation.
pub fn validate(key: &str, activation: &str) -> Request {
    call(
        "validate",
        json!({ "key": key, "activation_id": activation }),
    )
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
    let url = format!("{}/v1/customer-portal/license-keys/{endpoint}", POLAR.api);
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

/// Whether an Activation is released: also when Polar no longer knows it, such as after a removal in the
/// customer portal. Otherwise why there is no telling.
pub fn released(outcome: Outcome) -> Result<(), Verdict> {
    if matches!(&outcome, Outcome::Response(response) if response.status == 204) {
        return Ok(());
    }
    match verdict(outcome) {
        Verdict::NotFound => Ok(()),
        no_verdict => Err(no_verdict),
    }
}
