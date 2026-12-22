---
status: accepted
date: 2026-12-22
---

# Sell the Official Build, keep the source open

Dashflow contains ports of Tinycast (AGPL-3.0-or-later) and Switchy, a fork of AltTab (GPL-3.0), so the app stays AGPL-3.0-or-later and we cannot close it or stop others from removing a license check. Like AltTab, we sell the convenience of the signed, notarized, self-updating Official Build. The license check is active only there; a Self-Built Version has everything unlocked.

## Considered Options

- **Closed source:** would require replacing all ported code.
- **License check in every build, as in AltTab:** anyone may legally remove it, and leaving it out keeps the source free of anything that looks like an added restriction.

## Consequences

- One build serves Free and Pro, distributed through GitHub Releases and updated with Sparkle. Polar delivers only the License Key.
- The repository becomes public no later than the first public build, as a new repository with fresh history and without `captures/`: old commits hold hundreds of screenshots and recordings, and one was recorded on real clipboard history. The current repository stays as a private archive.
- Every released binary needs its complete corresponding source, including the Exact patches, and the third-party notices.
- iCloud sync in a Self-Built Version needs the builder's own Apple developer account and CloudKit container.
- Open legal question: whether a key check in a binary with third-party AGPL/GPL code counts as a "further restriction" (AGPL section 10). Get a lawyer's review before sales start.
