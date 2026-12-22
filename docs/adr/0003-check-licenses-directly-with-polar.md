---
status: accepted
date: 2026-12-22
---

# Check licenses directly with Polar, without our own server

Dashflow has no server or accounts, and Polar's public customer portal endpoints activate, validate and deactivate a License Key without a secret. The Official Build calls them directly instead of going through our own license server, as AltTab does. This ties shipped versions to Polar's API: changing the provider later means an app update or a compatible server.

## Consequences

- A License Key allows three Activations. Customers remove a Mac in the app or in the Polar customer portal.
- The app validates in the background at every start and every 24 hours, because it runs all day. It never delays the start.
- A network error never locks anything by itself. Dashflow Pro has 30 days of Offline Grace; Lifetime works offline without limit. A clear "invalid" from Polar switches to Dashflow Free.
- Pro and Lifetime need separate Polar benefits, so the app can tell them apart by `benefit_id` and apply the right offline rule.
- No Polar access token may ever ship in the app or its source.
