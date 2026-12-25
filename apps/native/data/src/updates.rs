//! Updates of the Official Build. Sparkle does the work, in `macos/modules/Updates.swift`; this passes its
//! state to the Contract and the person's choices back. A Self-Built Version never starts it.
use super::license::LICENSE_CHECK;
use exact_runner::{Native, Value};

/// Announced by the Swift module each time its state changes.
pub const TOPIC: &str = "updates";

/// What the pill in the launcher and Settings > About show: the `UpdateState` record. The first question
/// starts Sparkle, whose daily check runs by itself from then on.
pub fn status(native: &Native) -> Value {
    record(ask(native, "start"))
}

/// One of the person's choices: check, install, dismiss, relaunch, automatic or manual.
pub fn act(native: &Native, action: &str) -> Result<(), String> {
    ask(native, action)
        .map(|_| ())
        .ok_or_else(|| "Updates are not available.".to_string())
}

fn ask(native: &Native, action: &str) -> Option<serde_json::Value> {
    if !LICENSE_CHECK {
        return None;
    }
    let request = serde_json::json!({ "update": action }).to_string();
    let answer = native.hosted_call()?(request.as_bytes()).ok()?;
    serde_json::from_slice(&answer).ok()
}

fn record(state: Option<serde_json::Value>) -> Value {
    let state = state.unwrap_or_else(|| serde_json::json!({ "stage": "off" }));
    let text = |name: &str| Value::str(state[name].as_str().unwrap_or_default());
    Value::record(vec![
        text("stage"),
        text("version"),
        text("message"),
        Value::Number(state["percent"].as_f64().unwrap_or(-1.0)),
        text("running"),
        Value::Bool(state["automatic"] == true),
    ])
}
