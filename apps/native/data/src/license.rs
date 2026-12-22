//! The license module: owns the license state and answers the one question the rest of the app may
//! ask, whether the Pro Features are unlocked. Terms: GLOSSARY.md, "Licensing". Decisions: ADR 0001-0003.
use super::{
    clock,
    polar::{self, Verdict},
};
use exact_runner::{Answer, Outcome, Store, Value};
use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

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

/// This Mac's Activation of a License Key.
struct License {
    key: String,
    activation: String,
    tier: Tier,
    /// When Polar last confirmed it, in `clock::now_ms` time.
    checked: i64,
}

impl License {
    fn read(text: &str) -> Option<License> {
        let json: serde_json::Value = serde_json::from_str(text).ok()?;
        let tier = json["tier"].as_str()?;
        Some(License {
            key: json["key"].as_str()?.into(),
            activation: json["activation"].as_str()?.into(),
            tier: [Tier::Pro, Tier::Lifetime]
                .into_iter()
                .find(|t| t.name() == tier)?,
            checked: json["checked"].as_i64()?,
        })
    }

    fn text(&self) -> String {
        serde_json::json!({
            "key": self.key,
            "activation": self.activation,
            "tier": self.tier.name(),
            "checked": self.checked,
        })
        .to_string()
    }

    /// Only the end of the key, as Polar shows it, so a screenshot does not leak it.
    fn masked_key(&self) -> String {
        let hidden = self.key.chars().count().saturating_sub(6);
        format!("****-{}", self.key.chars().skip(hidden).collect::<String>())
    }
}

/// The license in memory: services on other threads ask `unlocked` without the store.
static LICENSE: Mutex<Option<License>> = Mutex::new(None);

fn license() -> MutexGuard<'static, Option<License>> {
    LICENSE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reads the stored license. Once per launch, before any source answers, so none sees the wrong state.
pub fn load(store: &Store) {
    if LICENSE_CHECK {
        *license() = store.get(ITEM).and_then(License::read);
    }
}

/// Whether the Pro Features are unlocked.
pub fn unlocked() -> bool {
    !LICENSE_CHECK || license().is_some()
}

/// The view's `LicenseStatus`.
pub fn status() -> Value {
    let (tier, masked_key) = match license().as_ref() {
        _ if !LICENSE_CHECK => ("self-built", String::new()),
        None => ("free", String::new()),
        Some(license) => (license.tier.name(), license.masked_key()),
    };
    Value::record(vec![
        Value::str(tier),
        Value::Bool(unlocked()),
        Value::str(&masked_key),
    ])
}

/// Activates this Mac with a pasted License Key; Polar's answer arrives in `activated`.
pub fn activate(pasted: &str) -> Answer {
    let key = pasted.trim();
    if !LICENSE_CHECK || key.is_empty() {
        return refused("Enter a License Key.");
    }
    Answer::Later(polar::activate(key, &mac_name()))
}

/// Set while the Activation of a benefit Dashflow does not know is being given back, so that the next
/// answer to the same mutation is Polar's to that release.
static RELEASING: AtomicBool = AtomicBool::new(false);

/// Reads Polar's answer to `activate`. Only a success with a benefit Dashflow knows changes anything.
pub fn activated(store: &mut Store, pasted: &str, outcome: Outcome) -> Answer {
    const FOREIGN: &str =
        "This License Key doesn't belong to Dashflow Pro or Dashflow Pro Lifetime.";
    const UNCLEAR: &str =
        "Polar couldn't answer. Your License Key may be fine, so try again in a few minutes.";
    if RELEASING.swap(false, Ordering::Relaxed) {
        return refused(FOREIGN);
    }
    let key = pasted.trim();
    let body = match polar::verdict(outcome) {
        Verdict::Success(body) => body,
        Verdict::NotFound => {
            return refused(
                "Polar doesn't know this License Key. Check that you pasted all of it.",
            );
        }
        Verdict::LimitReached => {
            return reply(
                "This License Key is already active on three Macs. Remove one in the customer portal, then try again.",
                true,
            );
        }
        Verdict::Forbidden => {
            return refused(
                "This License Key can't be activated. It may have expired or been revoked.",
            );
        }
        Verdict::Unreachable => {
            return refused(
                "Dashflow couldn't reach Polar. Activating needs an internet connection.",
            );
        }
        Verdict::Unclear => return refused(UNCLEAR),
    };
    let (Some(activation), Some(benefit)) = (
        body["id"].as_str(),
        body["license_key"]["benefit_id"].as_str(),
    ) else {
        return refused(UNCLEAR);
    };
    let Some(tier) = polar::tier(benefit) else {
        RELEASING.store(true, Ordering::Relaxed);
        return Answer::Later(polar::deactivate(key, activation));
    };
    let new = License {
        key: key.into(),
        activation: activation.into(),
        tier,
        checked: clock::now_ms(),
    };
    if store.set(ITEM, &new.text()).is_err() {
        return refused("The License Key couldn't be saved on this Mac.");
    }
    *license() = Some(new);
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
