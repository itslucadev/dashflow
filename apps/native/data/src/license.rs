//! The license module: owns the license state and answers the one question the rest of the app may
//! ask, whether the Pro Features are unlocked. Terms: GLOSSARY.md, "Licensing". Decisions: ADR 0001-0003.
use super::{
    clock,
    polar::{self, Verdict},
};
use exact_runner::{Answer, Native, Outcome, Store, Value};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Whether this build asks for a License Key: the Official Build's compile-time switch,
/// `DASHFLOW_LICENSE_CHECK=1`. Off by default, so building from source gives a Self-Built Version.
const LICENSE_CHECK: bool = match option_env!("DASHFLOW_LICENSE_CHECK") {
    Some(value) => matches!(value.as_bytes(), b"1"),
    None => false,
};

/// The Keychain item: one JSON text, so key, Activation, tier and last check never disagree.
const ITEM: &str = "license";

/// One Polar environment, from docs/POLAR.md. Nothing in it is secret.
pub struct Polar {
    pub api: &'static str,
    pub organization: &'static str,
    /// The benefit behind the License Keys of each plan.
    pub pro_benefit: &'static str,
    pub lifetime_benefit: &'static str,
    pro_checkout: &'static str,
    lifetime_checkout: &'static str,
    portal: &'static str,
}

/// Live. Links and IDs stay empty until Lucas has created the live products; the check below then lets
/// an Official Build compile.
#[cfg(not(test_overrides))]
pub const POLAR: Polar = Polar {
    api: "https://api.polar.sh",
    organization: "",
    pro_benefit: "",
    lifetime_benefit: "",
    pro_checkout: "",
    lifetime_checkout: "",
    portal: "",
};

#[cfg(not(test_overrides))]
const _: () = assert!(
    !LICENSE_CHECK
        || !(POLAR.organization.is_empty()
            || POLAR.pro_benefit.is_empty()
            || POLAR.lifetime_benefit.is_empty()
            || POLAR.pro_checkout.is_empty()
            || POLAR.lifetime_checkout.is_empty()
            || POLAR.portal.is_empty()),
    "DASHFLOW_LICENSE_CHECK=1 needs Polar's live IDs and links: fill them in at `POLAR` in \
     data/src/license.rs, or set DASHFLOW_TEST_OVERRIDES=1 to build against the sandbox"
);

/// The sandbox. Only with test overrides, which a release build refuses (`build.rs`), so a release
/// contains none of it. `DASHFLOW_POLAR_URL` names another server at compile time: the test suite's stand-in.
#[cfg(test_overrides)]
pub const POLAR: Polar = Polar {
    api: match option_env!("DASHFLOW_POLAR_URL") {
        Some(url) => url,
        None => "https://sandbox-api.polar.sh",
    },
    organization: "67705f2f-7996-4d03-bf8f-8dc7b512e50e",
    pro_benefit: "53f77c98-18b9-4f48-82cd-53a428a8bb83",
    lifetime_benefit: "879a8306-fac1-42c5-865f-898dfc3aa615",
    pro_checkout: "https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_qJsAD1JRLhengju0VKGtg9tSvnlMlRL0Al14q1N9WGX/redirect",
    lifetime_checkout: "https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_z8ui5z2d9oZAGT2bmfQUCqXKvoAfHjpxUOgbD2toQJz/redirect",
    portal: "https://sandbox.polar.sh/dashflow-inc/portal",
};

/// The grants the license check needs. A Self-Built Version gets none, so it can neither reach Polar
/// nor touch the Keychain item of an Official Build, which has the same bundle ID.
pub fn grants() -> Vec<String> {
    if LICENSE_CHECK {
        vec![
            format!("net.fetch {}", POLAR.api),
            format!("secret.keep {ITEM}"),
        ]
    } else {
        vec![]
    }
}

/// How long Dashflow Pro stays unlocked after Polar last confirmed it.
const OFFLINE_GRACE: i64 = 30 * DAY;
/// How often the license is checked in the background, and how soon again when Polar gave no verdict:
/// a Mac that wakes before its network does must not wait another day.
const CHECK_EVERY: i64 = DAY;
const RETRY_AFTER: i64 = HOUR;
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Announced on `exact_runner::Native` each time `unlocked()` changes, whatever the reason: an
/// activation, Polar's rejection, or the end of Offline Grace (noticed within a minute). It is the only
/// thing the rest of the app needs: a source whose work belongs to the Pro Features calls
/// `store.observe_topic(license::TOPIC)`, is then asked again, and reads `unlocked()`.
pub const TOPIC: &str = "license.unlocked";

/// What a License Key unlocks.
#[derive(Clone, Copy)]
pub enum Tier {
    Pro,
    Lifetime,
}

impl Tier {
    fn name(self) -> &'static str {
        match self {
            Tier::Pro => "pro",
            Tier::Lifetime => "lifetime",
        }
    }
}

/// A License Key together with this Mac's Activation of it: what a request to Polar was about, so that
/// its answer can be told from one about a key that has since been replaced or removed.
#[derive(Clone, PartialEq)]
struct Activation {
    key: String,
    id: String,
}

/// The stored license.
struct License {
    activation: Activation,
    tier: Tier,
    /// When Polar last confirmed it, in `clock::now_ms` time.
    checked: i64,
    /// Polar answered that it no longer accepts the key: Dashflow Free, with the key kept.
    rejected: bool,
    /// The notice about that rejection has not been on screen yet.
    unannounced: bool,
}

impl License {
    fn new(activation: Activation, tier: Tier) -> License {
        License {
            activation,
            tier,
            checked: clock::now_ms(),
            rejected: false,
            unannounced: false,
        }
    }

    fn read(text: &str) -> Option<License> {
        let json: serde_json::Value = serde_json::from_str(text).ok()?;
        let tier = json["tier"].as_str()?;
        Some(License {
            activation: Activation {
                key: json["key"].as_str()?.into(),
                id: json["activation"].as_str()?.into(),
            },
            tier: [Tier::Pro, Tier::Lifetime]
                .into_iter()
                .find(|t| t.name() == tier)?,
            checked: json["checked"].as_i64()?,
            rejected: json["rejected"] == true,
            unannounced: json["unannounced"] == true,
        })
    }

    fn text(&self) -> String {
        serde_json::json!({
            "key": self.activation.key,
            "activation": self.activation.id,
            "tier": self.tier.name(),
            "checked": self.checked,
            "rejected": self.rejected,
            "unannounced": self.unannounced,
        })
        .to_string()
    }

    /// Only the end of the key, as Polar shows it, so a screenshot does not leak it.
    fn masked_key(&self) -> String {
        let key = &self.activation.key;
        let hidden = key.chars().count().saturating_sub(6);
        format!("****-{}", key.chars().skip(hidden).collect::<String>())
    }

    /// Milliseconds of Offline Grace left; `None` for a license that needs none.
    fn grace_left(&self) -> Option<i64> {
        match self.tier {
            Tier::Pro => Some(self.checked + OFFLINE_GRACE - clock::now_ms()),
            Tier::Lifetime => None,
        }
    }

    fn unlocks(&self) -> bool {
        !self.rejected && self.grace_left().is_none_or(|left| left >= 0)
    }
}

/// What the next answer to the `activateLicense` mutation is about.
enum Step {
    /// The stored key was entered again: whether Polar accepts its Activation, before using another one.
    Confirm(Activation),
    Activate(String),
    /// The Activation of a benefit Dashflow does not know is being given back.
    Release,
}

/// Everything about the license in memory: services on other threads ask `unlocked` without the store.
struct State {
    license: Option<License>,
    /// When Polar was last asked in this launch, and whether that gave no verdict.
    asked: Option<i64>,
    unanswered: bool,
    /// What the check in flight is about.
    checking: Option<Activation>,
    step: Option<Step>,
    /// The last `unlocked()` the rest of the app was told.
    told: bool,
}

static STATE: Mutex<State> = Mutex::new(State::new(None, false));

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    const fn new(license: Option<License>, told: bool) -> State {
        State {
            license,
            asked: None,
            unanswered: false,
            checking: None,
            step: None,
            told,
        }
    }

    /// Whether a background check is due: at launch, then by the time since the last one. A clock that
    /// was set back counts as due.
    fn due(&self) -> bool {
        let wait = if self.unanswered {
            RETRY_AFTER
        } else {
            CHECK_EVERY
        };
        self.license.is_some()
            && self
                .asked
                .is_none_or(|asked| !(0..wait).contains(&(clock::now_ms() - asked)))
    }

    /// Takes over a license Polar has just confirmed.
    fn confirmed(&mut self, license: License) {
        self.asked = Some(license.checked);
        self.unanswered = false;
        self.license = Some(license);
    }
}

/// Reads the stored license. Once per launch, before any source answers, so none sees the wrong state.
pub fn load(store: &Store) {
    if LICENSE_CHECK {
        let license = store.get(ITEM).and_then(License::read);
        let told = license.as_ref().is_some_and(License::unlocks);
        *state() = State::new(license, told);
    }
}

/// Whether the Pro Features are unlocked. Judged by the clock on every call, so it turns false the
/// moment Offline Grace ends.
pub fn unlocked() -> bool {
    !LICENSE_CHECK || state().license.as_ref().is_some_and(License::unlocks)
}

/// Announces `TOPIC` if `unlocked()` has changed since the last time.
fn announce(native: &Native) {
    let unlocked = unlocked();
    let changed = std::mem::replace(&mut state().told, unlocked) != unlocked;
    if LICENSE_CHECK && changed {
        native.changed(TOPIC);
    }
}

/// The view's `LicenseStatus`. The view asks once a minute, which is when the end of Offline Grace is
/// announced.
pub fn status(native: &Native) -> Value {
    announce(native);
    let unlocked = unlocked();
    let state = state();
    let license = state.license.as_ref();
    let tier = match license {
        _ if !LICENSE_CHECK => "self-built",
        Some(license) if !license.rejected => license.tier.name(),
        _ => "free",
    };
    let (mut offline_until, mut days_left) = (String::new(), 0);
    if let Some(license) = license
        && state.unanswered
        && license.unlocks()
        && let Some(left) = license.grace_left()
    {
        offline_until = date(license.checked + OFFLINE_GRACE);
        days_left = (left + DAY - 1) / DAY;
    }
    Value::record(vec![
        Value::str(tier),
        Value::Bool(unlocked),
        Value::str(&license.map(License::masked_key).unwrap_or_default()),
        Value::Bool(license.is_some_and(|l| l.rejected)),
        Value::str(&license.map(|l| ago(l.checked)).unwrap_or_default()),
        Value::str(&offline_until),
        Value::Number(days_left as f64),
        Value::Bool(license.is_some_and(|l| l.unannounced)),
        Value::Bool(state.due()),
    ])
}

/// How long ago `then` was, in words.
fn ago(then: i64) -> String {
    let passed = clock::now_ms() - then;
    let (count, unit) = match passed {
        ..MINUTE => return "Just now".into(),
        MINUTE..HOUR => (passed / MINUTE, "minute"),
        HOUR..DAY => (passed / HOUR, "hour"),
        DAY.. => (passed / DAY, "day"),
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

/// A date and time in the system's format.
fn date(ms: i64) -> String {
    #[cfg(target_os = "macos")]
    return super::clipboard::observed_at(ms / 1000);
    #[cfg(not(target_os = "macos"))]
    ms.to_string()
}

const UNCLEAR: &str =
    "Polar couldn't answer. Your License Key may be fine, so try again in a few minutes.";
const NO_ANSWER: &str =
    "Polar couldn't answer. Your license hasn't changed, so try again in a few minutes.";
const FOREIGN: &str = "This License Key doesn't belong to Dashflow Pro or Dashflow Pro Lifetime.";

/// Asks Polar about the stored license, a rejected one included, so a renewal brings it back. By itself
/// only when a check is due; "Check Now" always asks. The view sends one check at a time. Polar's answer
/// arrives in `checked`.
pub fn check(by_hand: bool) -> Answer {
    let mut state = state();
    if !by_hand && !state.due() {
        return reply("", false);
    }
    let Some(about) = state.license.as_ref().map(|l| l.activation.clone()) else {
        return reply("", false);
    };
    state.asked = Some(clock::now_ms());
    let request = polar::validate(&about.key, &about.id);
    state.checking = Some(about);
    Answer::Later(request)
}

/// Reads Polar's answer to `check`. Only its own "not found" ends the license; everything but that and a
/// success with a benefit Dashflow knows changes nothing.
pub fn checked(store: &mut Store, native: &Native, outcome: Outcome) -> Answer {
    let mut state = state();
    let about = state.checking.take();
    // The key was replaced or removed meanwhile: the answer is about another license.
    let Some(license) = state
        .license
        .as_mut()
        .filter(|l| about.as_ref() == Some(&l.activation))
    else {
        return reply("", false);
    };
    let (message, answered) = match polar::verdict(outcome) {
        Verdict::Success(body) => match body["benefit_id"].as_str().map(polar::tier) {
            Some(Some(tier)) => {
                *license = License::new(license.activation.clone(), tier);
                ("Polar confirmed your License Key.", true)
            }
            Some(None) => (FOREIGN, false),
            None => (NO_ANSWER, false),
        },
        Verdict::NotFound => {
            // One notice for each time the license ends, not for each check that says so.
            license.unannounced |= !license.rejected;
            license.rejected = true;
            ("Polar doesn't accept this License Key.", true)
        }
        Verdict::Unreachable => (
            "Dashflow couldn't reach Polar. Your license hasn't changed.",
            false,
        ),
        Verdict::LimitReached | Verdict::Forbidden | Verdict::Unclear => (NO_ANSWER, false),
    };
    if answered {
        // Memory stays right if the Keychain refuses; the next check writes again.
        let _ = store.set(ITEM, &license.text());
    }
    state.unanswered = !answered;
    drop(state);
    announce(native);
    reply(message, false)
}

/// The notice about a rejection is on screen, so no later launch shows it again.
pub fn notice_shown(store: &mut Store) {
    if let Some(license) = state().license.as_mut().filter(|l| l.unannounced) {
        license.unannounced = false;
        let _ = store.set(ITEM, &license.text());
    }
}

/// Activates this Mac with a pasted License Key, or with the stored one when `pasted` is empty; Polar's
/// answer arrives in `activated`.
pub fn activate(pasted: &str) -> Answer {
    let mut state = state();
    let stored = state.license.as_ref().map(|l| l.activation.clone());
    let key = match (pasted.trim(), &stored) {
        ("", Some(stored)) => stored.key.clone(),
        (key, _) => key.into(),
    };
    if !LICENSE_CHECK || key.is_empty() {
        return refused("Enter a License Key.");
    }
    match stored.filter(|stored| stored.key == key) {
        Some(stored) => {
            let request = polar::validate(&stored.key, &stored.id);
            state.step = Some(Step::Confirm(stored));
            Answer::Later(request)
        }
        None => start(&mut state, key),
    }
}

/// Uses an Activation of `key` for this Mac.
fn start(state: &mut State, key: String) -> Answer {
    let request = polar::activate(&key, &mac_name());
    state.step = Some(Step::Activate(key));
    Answer::Later(request)
}

/// Reads Polar's answer to `activate`. Only a success with a benefit Dashflow knows changes anything.
pub fn activated(store: &mut Store, native: &Native, outcome: Outcome) -> Answer {
    let mut state = state();
    let step = state.step.take();
    let verdict = polar::verdict(outcome);
    let (activation, tier) = match (step, verdict) {
        (Some(Step::Release), _) => return refused(FOREIGN),
        // This Mac's Activation is gone, so the key needs a new one.
        (Some(Step::Confirm(stored)), Verdict::NotFound) => return start(&mut state, stored.key),
        (Some(Step::Confirm(stored)), Verdict::Success(body)) => {
            match body["benefit_id"].as_str().map(polar::tier) {
                Some(Some(tier)) => (stored, tier),
                Some(None) => return refused(FOREIGN),
                None => return refused(UNCLEAR),
            }
        }
        (Some(Step::Activate(key)), Verdict::Success(body)) => {
            let (Some(id), Some(benefit)) = (
                body["id"].as_str(),
                body["license_key"]["benefit_id"].as_str(),
            ) else {
                return refused(UNCLEAR);
            };
            let Some(tier) = polar::tier(benefit) else {
                state.step = Some(Step::Release);
                return Answer::Later(polar::deactivate(&key, id));
            };
            (Activation { key, id: id.into() }, tier)
        }
        (_, Verdict::NotFound) => {
            return refused(
                "Polar doesn't know this License Key. Check that you pasted all of it.",
            );
        }
        (_, Verdict::LimitReached) => {
            return reply(
                "This License Key is already active on three Macs. Remove one in the customer portal, then try again.",
                true,
            );
        }
        (_, Verdict::Forbidden) => {
            return refused(
                "This License Key can't be activated. It may have expired or been revoked.",
            );
        }
        (_, Verdict::Unreachable) => {
            return refused(
                "Dashflow couldn't reach Polar. Activating needs an internet connection.",
            );
        }
        (_, Verdict::Success(_) | Verdict::Unclear) => return refused(UNCLEAR),
    };
    let new = License::new(activation, tier);
    if store.set(ITEM, &new.text()).is_err() {
        return refused("The License Key couldn't be saved on this Mac.");
    }
    state.confirmed(new);
    drop(state);
    announce(native);
    reply("", false)
}

fn refused(message: &str) -> Answer {
    reply(message, false)
}

/// The view's `LicenseReply`: why nothing changed ("" when it worked), and whether the portal helps.
fn reply(message: &str, portal: bool) -> Answer {
    Answer::Now(Value::record(vec![
        Value::str(message),
        Value::Bool(portal),
    ]))
}

/// The Activation's label, by which a customer recognizes this Mac in the portal.
fn mac_name() -> String {
    #[cfg(target_os = "macos")]
    let name = super::macos::computer_name();
    #[cfg(not(target_os = "macos"))]
    let name = None;
    name.unwrap_or_else(|| "Mac".into())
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
