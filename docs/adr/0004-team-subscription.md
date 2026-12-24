---
status: proposed
date: 2026-12-24
---

# Sell Dashflow Team as a yearly subscription with one License Key per person

ADR 0002 says "No team plan at launch". Lucas now wants one; accepting this ADR reverses that line. Proposal: **Dashflow Team costs $12.99 per Seat and year, from three Seats, without a Trial and with the 30-day refund.** Each Seat gives one person their own License Key with everything in Dashflow Pro and three Activations. It adds what follows from the license and nothing else: one payment, one invoice, and Seats the Team Owner can hand on. No shared pinboards, central settings or SSO, because Dashflow has none.

It is not on sale. Nothing was created or changed in Polar for this ADR.

## Why this shape

- **One key per Seat, not one key for the team.** Polar's [seat-based pricing](https://polar.sh/docs/features/seat-based-pricing) grants benefits to each member who claims a Seat, and a [License Keys benefit](https://polar.sh/docs/features/benefits/license-keys) gives each recipient their own key. When someone leaves, the Team Owner takes back one Seat and only that key stops. With one shared key, everyone would have to get a new one, and its Activations could not be told apart by person.
- **The same benefit as Dashflow Pro.** The app maps a key to a plan by `benefit_id` and unlocks nothing for an ID it does not know (`apps/native/data/src/polar.rs`, `license.rs`). If the Team product grants the existing Pro benefit, its keys work in every shipped version. The app then shows "Dashflow Pro", which is what the person has.
- **Slightly below Pro.** Team adds no features, so it should not cost more. Polar's fixed 50 cents are paid once per order, not once per person. On Polar's Starter plan (5% + 50 cents, US card, before tax) three Seats leave about $12.17 each, and one Dashflow Pro leaves $13.74.
- **From three Seats.** Below that, the difference to buying Pro twice is $4 a year. One flat price needs no tier table; volume tiers can follow if larger teams ask.
- **No Trial.** One person can start a normal Pro Trial, and the 30-day refund covers the rest. Polar counts one trial per customer across all products, so a Team Owner who already tried Pro would not get another anyway.

## What others charge

Seen on the vendors' own pages on 2026-12-24, in US dollars.

| App                                                           | One person             | Team                                                                           | Key and smallest size                                |
| ------------------------------------------------------------- | ---------------------- | ------------------------------------------------------------------------------ | ---------------------------------------------------- |
| [Paste](https://pasteapp.io/teams)                            | $29.99 a year          | $26.99 per user and year at 5 users; the price drops at 5 and again at 10      | one key for the team, each device counts as one user |
| [AltTab](https://alt-tab.app/pricing)                         | $24.99 once for 3 Macs | $24.99 per Mac, once                                                           | one key for the team, from 2 Macs                    |
| [Raycast](https://www.raycast.com/pricing)                    | Pro $96 a year         | Pro $144 per user and year, with shared commands, snippets and a private store | accounts, no minimum                                 |
| [CleanShot X](https://cleanshot.com/pricing)                  | $35 once               | Pro at $10 per user and month, billed yearly, with SSO and team management     | seats in a license manager, no minimum seen          |
| [Alfred](https://www.alfredapp.com/help/corporate-licensing/) | one-time Powerpack     | 10% to 40% off by volume                                                       | one key, from 5 activations, tied to the Mac         |

Apps that charge teams more sell features for teams. Those that only sell the license charge the same or less.

## What Polar offers

From its documentation on 2026-12-24, not tried in the sandbox.

| Question                | Answer                                                                                                                                                                                                                                                                                                       |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Seats by the buyer      | Owner and billing managers assign and revoke Seats and change their number in the [customer portal](https://polar.sh/docs/features/customer-portal/settings); on by default. Invitations go out by email, one at a time, and a claim link expires after 24 hours                                             |
| The buyer's own Seat    | Claimed at once on Polar's own confirmation page. With a custom `success_url` it is not                                                                                                                                                                                                                      |
| Smallest team           | `min_seats` of the first price tier                                                                                                                                                                                                                                                                          |
| Adding, removing Seats  | Follows the organization's [proration setting](https://polar.sh/docs/features/subscriptions/proration). Revoking a Seat frees it but does not lower the bill, and the number cannot go below the assigned Seats                                                                                              |
| End of the subscription | Every Seat and its benefits are revoked                                                                                                                                                                                                                                                                      |
| Trial                   | [Possible per product](https://polar.sh/docs/features/subscriptions/trials), not used here                                                                                                                                                                                                                   |
| Invoices, VAT           | Polar is the seller and handles the tax. By [default](https://polar.sh/docs/features/tax-inclusive-pricing) prices include it, except in the US, Canada and India. The owner downloads [invoices](https://polar.sh/docs/features/orders#invoices) in the portal and can add company name, address and tax ID |

## Considered Options

- **One key with many Activations** (Paste, AltTab, Alfred): simplest to hand out, but it needs a benefit per team size or manual limits per key, and one leaver means a new key for all.
- **A separate Team benefit:** the app could show "Dashflow Team", but versions without its ID would reject the key. Worth it only if Team ever unlocks something else.
- **Discount codes on Dashflow Pro:** no new product, but every person buys and expenses alone.
- **Team as a one-time purchase:** Polar supports it; left out until someone asks.

## What has to change in Polar

First in the sandbox, then live, each by Lucas or with his approval:

1. Create the product "Dashflow Team": yearly, price type Seats, one fixed tier with `min_seats` 3 and $12.99 per Seat, no trial, with the **existing** Dashflow Pro License Keys benefit attached.
2. Set Settings → Subscriptions → Proration to "Prorate upgrades, schedule downgrades": added Seats are charged at once for the rest of the year, and fewer Seats count from the renewal. `/teams` describes exactly this. The setting applies to the whole organization.
3. Keep "Enable subscription seat management" on. Decide on "Enable subscription plan changes": with a second subscription product, customers could switch between Pro and Team in the portal.
4. Create a checkout link without a locked number of Seats and without a success URL, so that the buyer's own Seat is claimed at once.
5. Test in the sandbox: does every member get a different key from the shared benefit; do the app's `activate` and `validate` calls work with a member's key (Polar's member model may ask for more than a key); how fast does a revoked Seat's key stop; can a Team Owner resend an expired invitation; what do a refund and an early revocation do to all Seats; what happens when a member already has Dashflow Pro.
6. Record products, IDs and results in `docs/POLAR.md`.

## What has to change in the native app

Nothing is needed for a member's key to work, if step 5 confirms the documentation. These texts assume that the person using the key also pays for it, and should change before Team is sold (`apps/native/app.contract`):

- The reminder after switching from Pro to Lifetime ("Cancel it separately in the customer portal, or it renews"): a team member cannot cancel. Add "or tell whoever manages your team's licenses".
- The message for a rejected key ("The plan may have ended or been refunded, or this Mac was removed"): add that the Seat may have been taken back.
- Optional: a line about Dashflow Team beside the two plan offers, with a link to `/teams`.

## What has to change elsewhere

- `apps/landing/src/site.ts`: set `checkout.team`, confirm `price.team` and `teamMinimum`.
- Terms: Team as a third way to get a License Key, its refund, Seats, and "the key is for you" for team members.
- Privacy policy: Team Owners give Polar the email addresses of their team, and we can see them.
- ADR 0002: mark "No team plan at launch" as replaced by this ADR.
