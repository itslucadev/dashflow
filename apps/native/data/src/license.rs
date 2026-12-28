//! The license module: owns the license state and answers the one question the rest of the app may
//! ask, whether the Pro Features are unlocked. Terms: GLOSSARY.md, "Licensing". Decisions: ADR 0001-0003.
use super::{
    clock, keychain,
    polar::{self, Verdict},
};
use exact_runner::{Answer, Native, Outcome, Store, Value};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Whether this build asks for a License Key: the Official Build's compile-time switch,
/// `DASHFLOW_LICENSE_CHECK=1`. Off by default, so building from source gives a Self-Built Version.
pub const LICENSE_CHECK: bool = match option_env!("DASHFLOW_LICENSE_CHECK") {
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

/// Live. An Official Build does not compile while one of them is empty.
#[cfg(not(test_overrides))]
pub const POLAR: Polar = Polar {
    api: "https://api.polar.sh",
    organization: "2f858e2b-20df-4ba8-aea2-b48eb40f8cbd",
    pro_benefit: "26c5f1f6-7ad0-48b7-b914-fdb058163a66",
    lifetime_benefit: "30c874d2-f764-4dbe-9a3f-32b9912e0948",
    pro_checkout: "https://buy.polar.sh/polar_cl_fv8NW2Jb6s1aiQLnt3WyasiZt7LmTYAVW7anw073uaB",
    lifetime_checkout: "https://buy.polar.sh/polar_cl_2k02tHPOzVjcSUqs4BLVchNddUjD0aAZJdBxQ34XgqH",
    portal: "https://polar.sh/dashflow/portal",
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
#[derive(Clone, Copy, PartialEq)]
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

impl Activation {
    fn read(json: &serde_json::Value) -> Option<Activation> {
        Some(Activation {
            key: json["key"].as_str()?.into(),
            id: json["activation"].as_str()?.into(),
        })
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({ "key": self.key, "activation": self.id })
    }

    fn release(&self) -> exact_runner::Request {
        polar::deactivate(&self.key, &self.id)
    }
}

/// The stored license.
#[derive(Clone)]
struct License {
    activation: Activation,
    tier: Tier,
    /// When Polar last confirmed it, in `clock::now_ms` time.
    checked: i64,
    /// Polar answered that it no longer accepts the key: Dashflow Free, with the key kept.
    rejected: bool,
    /// The notice that Pro has ended was on screen. The next successful check arms it again.
    announced: bool,
    /// Activations this Mac no longer needs since its key was replaced, until Polar has released them.
    /// Stored with the license that replaced them, so quitting in between loses none.
    leftovers: Vec<Activation>,
    /// Dashflow Pro was replaced by Lifetime, and the customer has not closed the reminder that the
    /// subscription must be cancelled separately.
    cancel_pro: bool,
}

impl License {
    fn new(activation: Activation, tier: Tier) -> License {
        License {
            activation,
            tier,
            checked: clock::now_ms(),
            rejected: false,
            announced: false,
            leftovers: vec![],
            cancel_pro: false,
        }
    }

    /// The license that takes the place of `old`: whatever other Activation this Mac had is left over.
    fn replacing(mut self, old: Option<&License>) -> License {
        if let Some(old) = old {
            let others = old.leftovers.iter().chain([&old.activation]);
            self.leftovers = others.filter(|a| **a != self.activation).cloned().collect();
            self.cancel_pro =
                self.tier == Tier::Lifetime && (old.tier == Tier::Pro || old.cancel_pro);
        }
        self
    }

    fn read(text: &str) -> Option<License> {
        let json: serde_json::Value = serde_json::from_str(text).ok()?;
        let tier = json["tier"].as_str()?;
        let leftovers = json["leftovers"].as_array();
        Some(License {
            activation: Activation::read(&json)?,
            tier: [Tier::Pro, Tier::Lifetime]
                .into_iter()
                .find(|t| t.name() == tier)?,
            checked: json["checked"].as_i64()?,
            rejected: json["rejected"] == true,
            announced: json["announced"] == true,
            leftovers: leftovers
                .into_iter()
                .flatten()
                .filter_map(Activation::read)
                .collect(),
            cancel_pro: json["cancel_pro"] == true,
        })
    }

    fn text(&self) -> String {
        serde_json::json!({
            "key": self.activation.key,
            "activation": self.activation.id,
            "tier": self.tier.name(),
            "checked": self.checked,
            "rejected": self.rejected,
            "announced": self.announced,
            "leftovers": self.leftovers.iter().map(Activation::json).collect::<Vec<_>>(),
            "cancel_pro": self.cancel_pro,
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

    /// Whether to show the notice that Pro has ended: once until the next successful check, so a rejection
    /// after the end of Offline Grace gives no second one.
    fn notice_due(&self) -> bool {
        !self.unlocks() && !self.announced
    }
}

/// What the next answer to the `activateLicense` mutation is about.
enum Step {
    /// This Mac has an Activation of the key: whether Polar accepts it, before using another one.
    Confirm(Activation),
    Activate(String),
    /// The new Activation is of no use, so it is being given back: what to tell once Polar has released
    /// it, and what if Polar has not.
    GiveBack(&'static str, &'static str),
}

/// When Polar was last asked for something in this launch, and whether that gave no verdict.
struct Tries {
    last: Option<i64>,
    failed: bool,
}

impl Tries {
    const NONE: Tries = Tries {
        last: None,
        failed: false,
    };

    /// Whether to ask by itself: at once, then `wait` after an answer, sooner after a try without one. A
    /// clock that was set back counts as passed.
    fn due(&self, wait: i64) -> bool {
        let wait = if self.failed { RETRY_AFTER } else { wait };
        self.last
            .is_none_or(|last| !(0..wait).contains(&(clock::now_ms() - last)))
    }
}

/// Everything about the license in memory: services on other threads ask `unlocked` without the store.
struct State {
    license: Option<License>,
    checks: Tries,
    /// What the check in flight is about.
    checking: Option<Activation>,
    step: Option<Step>,
    /// The Activation `removeLicense` waits for Polar to release.
    removing: Option<Activation>,
    /// The leftover Activation Polar is asked to release.
    releasing: Option<Activation>,
    releases: Tries,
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
            checks: Tries::NONE,
            checking: None,
            step: None,
            removing: None,
            releasing: None,
            releases: Tries::NONE,
            told,
        }
    }

    /// Whether a background check is due: at launch, then by the time since the last one.
    fn due(&self) -> bool {
        self.license.is_some() && !self.busy() && self.checks.due(CHECK_EVERY)
    }

    /// Whether the license is being activated, replaced or removed. Nothing else starts meanwhile.
    fn busy(&self) -> bool {
        self.step.is_some() || self.removing.is_some()
    }

    /// Whether a leftover Activation is to be released: at once, at the next launch if Dashflow quit in
    /// between, and an hour after each try without a verdict.
    fn release_due(&self) -> bool {
        !self.busy()
            && self.releasing.is_none()
            && self
                .license
                .as_ref()
                .is_some_and(|l| !l.leftovers.is_empty())
            && self.releases.due(RETRY_AFTER)
    }

    /// Takes over a license Polar has just confirmed.
    fn confirmed(&mut self, license: License) {
        self.checks = Tries {
            last: Some(license.checked),
            failed: false,
        };
        self.releases = Tries::NONE;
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
        && state.checks.failed
        && license.unlocks()
        && let Some(left) = license.grace_left()
    {
        offline_until = date(license.checked + OFFLINE_GRACE);
        days_left = (left + DAY - 1) / DAY;
    }
    // In the order of the view's shape.
    let fields = [
        ("tier", Value::str(tier)),
        ("unlocked", Value::Bool(unlocked)),
        (
            "maskedKey",
            Value::str(&license.map(License::masked_key).unwrap_or_default()),
        ),
        ("rejected", Value::Bool(license.is_some_and(|l| l.rejected))),
        (
            "lastCheck",
            Value::str(&license.map(|l| ago(l.checked)).unwrap_or_default()),
        ),
        ("offlineUntil", Value::str(&offline_until)),
        ("offlineDays", Value::Number(days_left as f64)),
        (
            "notice",
            Value::Bool(license.is_some_and(License::notice_due)),
        ),
        ("due", Value::Bool(state.due())),
        (
            "rejectedPro",
            Value::Bool(license.is_some_and(|l| l.rejected && l.tier == Tier::Pro)),
        ),
        (
            "cancelPro",
            Value::Bool(license.is_some_and(|l| l.cancel_pro)),
        ),
        (
            "leftover",
            Value::Bool(state.releases.failed && license.is_some_and(|l| !l.leftovers.is_empty())),
        ),
        ("releaseDue", Value::Bool(state.release_due())),
    ];
    Value::record(fields.map(|(_, value)| value).into())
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
    state.checks.last = Some(clock::now_ms());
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
                license.tier = tier;
                license.checked = clock::now_ms();
                license.rejected = false;
                license.announced = false;
                ("Polar confirmed your License Key.", true)
            }
            Some(None) => (FOREIGN, false),
            None => (NO_ANSWER, false),
        },
        Verdict::NotFound => {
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
        let _ = keychain::save(store, ITEM, Some(&license.text()));
    }
    state.checks.failed = !answered;
    drop(state);
    announce(native);
    reply(message, false)
}

/// The notice that Pro has ended is on screen, so no later launch shows it again.
pub fn notice_shown(store: &mut Store) {
    if let Some(license) = state().license.as_mut().filter(|l| l.notice_due()) {
        license.announced = true;
        let _ = keychain::save(store, ITEM, Some(&license.text()));
    }
}

/// The customer closed the reminder to cancel the Dashflow Pro subscription.
pub fn reminder_closed(store: &mut Store) {
    if let Some(license) = state().license.as_mut().filter(|l| l.cancel_pro) {
        license.cancel_pro = false;
        let _ = keychain::save(store, ITEM, Some(&license.text()));
    }
}

const BUSY: &str = "Dashflow is still waiting for Polar. Try again in a moment.";

/// Activates this Mac with a pasted License Key, or with the stored one when `pasted` is empty; Polar's
/// answer arrives in `activated`. Another key replaces the stored one only once it is activated and saved.
pub fn activate(pasted: &str) -> Answer {
    let mut state = state();
    let license = state.license.as_ref();
    let key = match (pasted.trim(), license) {
        ("", Some(license)) => license.activation.key.clone(),
        (key, _) => key.into(),
    };
    if !LICENSE_CHECK || key.is_empty() {
        return refused("Enter a License Key.");
    }
    if state.removing.is_some() {
        return refused(BUSY);
    }
    // The stored key, or one replaced earlier whose Activation Polar has not released yet.
    let known = license
        .into_iter()
        .flat_map(|l| [&l.activation].into_iter().chain(&l.leftovers))
        .find(|a| a.key == key && Some(*a) != state.releasing.as_ref())
        .cloned();
    match known {
        Some(known) => {
            let request = polar::validate(&known.key, &known.id);
            state.step = Some(Step::Confirm(known));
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
    if let Some(Step::GiveBack(released, kept)) = step {
        let kept_by_polar = polar::released(outcome).is_err();
        return reply(if kept_by_polar { kept } else { released }, kept_by_polar);
    }
    // Whether this Mac used the Activation before, so that it is not given back.
    let mut known = false;
    let (activation, tier) = match (step, polar::verdict(outcome)) {
        // This Mac's Activation is gone, so the key needs a new one.
        (Some(Step::Confirm(stored)), Verdict::NotFound) => return start(&mut state, stored.key),
        (Some(Step::Confirm(stored)), Verdict::Success(body)) => {
            known = true;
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
            let activation = Activation { key, id: id.into() };
            let Some(tier) = polar::tier(benefit) else {
                return give_back(&mut state, &activation, FOREIGN, FOREIGN);
            };
            (activation, tier)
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
    let old = state.license.as_ref();
    // Entered again although it works: most likely the wrong key was pasted.
    let same = old.is_some_and(|l| l.activation == activation && l.unlocks());
    let new = License::new(activation, tier).replacing(old);
    if keychain::save(store, ITEM, Some(&new.text())).is_err() {
        // What was saved before is still right; a refused save may have cost it its place.
        if let Some(old) = old {
            let _ = keychain::save(store, ITEM, Some(&old.text()));
        }
        if known {
            return refused(UNSAVED);
        }
        return give_back(&mut state, &new.activation, UNSAVED, UNSAVED_BUT_ACTIVE);
    }
    state.confirmed(new);
    drop(state);
    announce(native);
    reply(
        if same {
            "This Mac already uses this License Key."
        } else {
            ""
        },
        false,
    )
}

const UNSAVED: &str = "The License Key couldn't be saved on this Mac, so nothing has changed.";
const UNSAVED_BUT_ACTIVE: &str = "The License Key couldn't be saved on this Mac, but Polar counts this Mac as active. Remove it in the customer portal.";

/// Releases an Activation that was just made and cannot be used, then tells `released`, or `kept` if
/// Polar did not release it.
fn give_back(
    state: &mut State,
    activation: &Activation,
    released: &'static str,
    kept: &'static str,
) -> Answer {
    state.step = Some(Step::GiveBack(released, kept));
    Answer::Later(activation.release())
}

/// Asks Polar to release this Mac's Activation, whatever state the license is in, and the leftover ones
/// first, one at a time; the answers arrive in `removed`. A leftover that `release` is waiting for is asked
/// for again: Polar then no longer knows it, which counts as released.
pub fn remove() -> Answer {
    let mut state = state();
    if state.busy() {
        return refused(BUSY);
    }
    let Some(license) = &state.license else {
        return reply("", false);
    };
    let next = license.leftovers.first().unwrap_or(&license.activation);
    let next = next.clone();
    let request = next.release();
    state.removing = Some(next);
    Answer::Later(request)
}

/// Reads Polar's answer to `remove`. Once nothing of this Mac is left at Polar, the License Key is
/// forgotten; without a verdict the license stays.
pub fn removed(store: &mut Store, native: &Native, outcome: Outcome) -> Answer {
    let mut state = state();
    let about = state.removing.take();
    let (Some(license), Some(about)) = (&mut state.license, about) else {
        return reply("", false);
    };
    match polar::released(outcome) {
        Ok(()) => {}
        Err(Verdict::Unreachable) => {
            return refused(
                "Dashflow couldn't reach Polar. Removing this Mac needs an internet connection.",
            );
        }
        Err(_) => {
            return refused(
                "Polar couldn't answer. This Mac wasn't removed, so try again in a few minutes.",
            );
        }
    }
    if about != license.activation {
        license.leftovers.retain(|a| *a != about);
        let _ = keychain::save(store, ITEM, Some(&license.text()));
        drop(state);
        return remove();
    }
    let forgotten = keychain::save(store, ITEM, None);
    state.license = None;
    drop(state);
    announce(native);
    reply(
        match forgotten {
            Ok(()) => "",
            Err(_) => {
                "This Mac was removed, but the License Key couldn't be deleted from the Keychain."
            }
        },
        false,
    )
}

/// Asks Polar to release what a replaced License Key left over: when that is due, or `by_hand` whenever
/// there is something left. The answer arrives in `released`.
pub fn release(by_hand: bool) -> Answer {
    let mut state = state();
    if state.busy() || state.releasing.is_some() || !(by_hand || state.release_due()) {
        return reply("", false);
    }
    release_next(&mut state)
}

fn release_next(state: &mut State) -> Answer {
    let next = state.license.as_ref().and_then(|l| l.leftovers.first());
    let Some(next) = next.cloned() else {
        return reply("", false);
    };
    let request = next.release();
    state.releases.last = Some(clock::now_ms());
    state.releasing = Some(next);
    Answer::Later(request)
}

/// Reads Polar's answer to `release`. The new license is not affected by it.
pub fn released(store: &mut Store, outcome: Outcome) -> Answer {
    let mut state = state();
    let about = state.releasing.take();
    state.releases.failed = polar::released(outcome).is_err();
    if state.releases.failed {
        return reply("", false);
    }
    if let Some(license) = &mut state.license {
        license.leftovers.retain(|a| Some(a) != about.as_ref());
        // If the Keychain refuses, the next launch asks again and Polar no longer knows the Activation.
        let _ = keychain::save(store, ITEM, Some(&license.text()));
    }
    if state.busy() {
        return reply("", false);
    }
    release_next(&mut state)
}

fn refused(message: &str) -> Answer {
    reply(message, false)
}

/// The view's `LicenseReply`: what to tell ("" when it simply worked), and whether the portal helps.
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
