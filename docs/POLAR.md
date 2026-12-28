# Polar

## Live

Set up on 2026-12-28 at Luca's request. None of these values are secrets. Payments stay off until Polar has approved the organization (Finance > Account: ID, payout account, review), which only Luca can do.

|                 | Value                                  |
| --------------- | -------------------------------------- |
| API             | `https://api.polar.sh`                 |
| Organization ID | `2f858e2b-20df-4ba8-aea2-b48eb40f8cbd` |
| Customer portal | `https://polar.sh/dashflow/portal`     |

|               | Dashflow Pro                                                                | Dashflow Pro Lifetime                                                       |
| ------------- | --------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| Price         | $14.99 per year, 14-day Trial                                               | $34.99 once                                                                 |
| Product ID    | `88794458-acef-42bc-8dd4-b6d466247eaf`                                      | `78a8e6e9-1f69-4a26-968b-a30472f41caa`                                      |
| Benefit ID    | `26c5f1f6-7ad0-48b7-b914-fdb058163a66`                                      | `30c874d2-f764-4dbe-9a3f-32b9912e0948`                                      |
| Checkout link | `https://buy.polar.sh/polar_cl_fv8NW2Jb6s1aiQLnt3WyasiZt7LmTYAVW7anw073uaB` | `https://buy.polar.sh/polar_cl_2k02tHPOzVjcSUqs4BLVchNddUjD0aAZJdBxQ34XgqH` |

The app has them in `POLAR` (`apps/native/data/src/license.rs`). The website keeps the sandbox links until there is a download, so that nobody pays for an app they cannot get yet.

## Sandbox

Set up on 2026-12-22 for DASH-2. None of these values are secrets. Access tokens never go into the repository or a ticket.

|                 | Value                                                           |
| --------------- | --------------------------------------------------------------- |
| API             | `https://sandbox-api.polar.sh` (live: `https://api.polar.sh`)   |
| API version     | not pinned, see ADR 0003; the recorded answers are from 2026-10 |
| Organization ID | `67705f2f-7996-4d03-bf8f-8dc7b512e50e`                          |
| Customer portal | `https://sandbox.polar.sh/dashflow-inc/portal`                  |

|               | Dashflow Pro                                                                                                   | Dashflow Pro Lifetime                                                                                          |
| ------------- | -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| Price         | $14.99 per year, 14-day Trial                                                                                  | $34.99 once                                                                                                    |
| Product ID    | `5f12ebc1-d693-461e-820d-6592f791d78a`                                                                         | `498ad97f-3d0d-48c2-98f1-0ec4e60d5525`                                                                         |
| Benefit ID    | `53f77c98-18b9-4f48-82cd-53a428a8bb83`                                                                         | `879a8306-fac1-42c5-865f-898dfc3aa615`                                                                         |
| Checkout link | `https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_qJsAD1JRLhengju0VKGtg9tSvnlMlRL0Al14q1N9WGX/redirect` | `https://sandbox-api.polar.sh/v1/checkout-links/polar_cl_z8ui5z2d9oZAGT2bmfQUCqXKvoAfHjpxUOgbD2toQJz/redirect` |

Each License Key allows three Activations, and customers may remove them in the portal. "Prevent trial abuse" is on, and the revocation grace period is 0 days. The organization's default currency was changed from EUR to USD to match the prices.

## Answers of the license endpoints

Paths: `POST /v1/customer-portal/license-keys/{activate,validate,deactivate}`. Recorded from the sandbox, with keys redacted, in `apps/native/fixtures/polar/sandbox-answers.json`.

| Case                                     | Status | `error`                  | `detail`                                                                        |
| ---------------------------------------- | ------ | ------------------------ | ------------------------------------------------------------------------------- |
| activate or validate, success            | 200    |                          | `benefit_id` is at the top level for validate, under `license_key` for activate |
| deactivate, success                      | 204    |                          | empty body                                                                      |
| unknown key, wrong or removed Activation | 404    | `ResourceNotFound`       | `Not found`                                                                     |
| validate, revoked or disabled key        | 404    | `ResourceNotFound`       | `License key is no longer active.`                                              |
| activate, limit reached                  | 403    | `NotPermitted`           | `License key activation limit already reached`                                  |
| activate, revoked or disabled key        | 403    | `NotPermitted`           | `License key is no longer active. This license key can not be activated.`       |
| validate, expired key                    | 404    | `ResourceNotFound`       | `License key has expired.`                                                      |
| activate, expired key                    | 403    | `NotPermitted`           | `License key has expired.`                                                      |
| Activation ID is not a UUID              | 422    | `RequestValidationError` | list of field errors                                                            |

Expiry was set through the API: Dashflow's keys have no expiry date of their own. Deactivating still works on an expired or revoked key (204), so an Activation can always be released.

[Documented rate limit](https://polar.sh/docs/api-reference/introduction): 3 requests per second for these endpoints, in both environments; beyond that Polar answers 429. Six parallel `validate` calls did not trigger it, so its answer here is unrecorded. The organization API did answer 429: no body, `retry-after: 60`. The stand-in answers that way.

## What a customer's actions do to the License Key

Seen in the sandbox on 2026-12-22 (DASH-12). Dashflow notices at its next check.

| Action                                              | License Key                                                                                                                                                                                |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Trial or subscription cancelled at the period's end | granted until then, revoked about a second after the end                                                                                                                                   |
| Subscription revoked at once                        | revoked after about 3 seconds, once 26                                                                                                                                                     |
| Subscription order refunded                         | stays granted, and the subscription goes on: revoke the subscription too. `revoke_benefits` is refused for such an order (400)                                                             |
| Lifetime order refunded with `revoke_benefits`      | revoked after about 4 seconds; without it, the key stays granted                                                                                                                           |
| Mac removed in the portal                           | granted; `validate` with that Activation answers 404 `Not found`                                                                                                                           |
| Key rotated in the portal                           | the old key answers 404 `Not found`; its Activations move to the new key. A Mac that enters the new key takes another Activation, and the old one counts until it is removed in the portal |
| Lifetime bought beside Dashflow Pro                 | a second key; the subscription goes on until the customer cancels it                                                                                                                       |

## Test purchases

Card `4242 4242 4242 4242`, any future date, any CVC. Polar rejects addresses without a mail server such as `example.com`; use `delivered+<label>@resend.dev`, a test sink.

One Trial per customer: Polar ignores the `+<label>` of the address and also recognizes the card. A second purchase with the same mailbox or card is charged at once. For another Trial, use a mailbox and a [Stripe test card](https://docs.stripe.com/testing#cards) without one, such as `suppressed+<label>@resend.dev` with `5555 5555 5555 4444` (both used on 2026-12-22).

The portal sends its login code by email. To open it for a test customer, create a customer session (`POST /v1/customer-sessions/`) and open its `customer_portal_url`; the link signs in, so keep it out of logs.
