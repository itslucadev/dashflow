---
status: accepted
date: 2026-12-22
---

# Pro as a yearly subscription, Lifetime as a one-time purchase

The original product contract was a one-time purchase per major version, as in AltTab. Lucas wants a Trial that turns into a paid plan by itself, which needs a subscription. Dashflow Pro is therefore $14.99 per year with a 14-day Trial, and Dashflow Pro Lifetime is $34.99 once, for every future version. Dashflow Free and Lifetime keep the subscription optional.

## Considered Options

- **One-time purchase per major version:** no automatic conversion after a Trial.
- **Local 14-day trial without checkout, as in AltTab:** more people would try Pro, but nobody converts automatically. Accepted trade-off.
- **Monthly plan:** Polar's fixed 50 cents per payment takes too much of a small price.

## Consequences

- The Trial starts in the Polar checkout with a payment method, once per customer (Polar's "Prevent trial abuse"). Lifetime has no Trial.
- The Pro Features are those in `GLOSSARY.md`; all others are Free. They lie mostly in our own code, not in what Tinycast offers for free.
- Free includes the five Default Pinboards; adding more needs Pro. The 24-hour limit applies to the history, not to pinned clips, which stay visible on their pinboard.
- When Pro ends, the change itself deletes nothing. Clips older than 24 hours are hidden and still expire by the user's retention setting. Default Pinboards keep working as in Free, existing Custom Pinboards stay usable but cannot be changed. Sync stops and each Mac keeps its data. Pro brings everything back.
- Refunds: 30 days from the first payment, for Pro and Lifetime, no reason needed; renewals only as goodwill. Polar keeps its fees and may itself refund up to 60 days after a purchase. A Lifetime refund must set `revoke_benefits`; a Pro refund must also end the subscription, since refunding alone does not.
- No team plan at launch.
