# Releasing the Official Build

What a release needs beyond the license check ("Release check: licensing" in `docs/VERIFICATION.md`). Decisions: ADR 0001.

## Once

1. A "Developer ID Application" certificate and `xcrun notarytool store-credentials exact-notary`. Without them macOS refuses the app on other Macs. Both are on the Mac mini since 2026-12-28 (team K3386R8W3F, certificate valid until 27 January 2028).
2. The update key: Sparkle's `generate_keys` (in `apps/native/target/*/swift-packages/*/build/*/artifacts/sparkle/Sparkle/bin/` after a build). It keeps the private key in the login Keychain and prints the public one. Back the private key up (`generate_keys -x <file>`, into the password manager, never into the repository): without it no installed copy can be updated.
3. In `apps/native/app.json`, under `host.macos`, with the address the feed will have for good:

   ```json
   "infoPlist": { "SUFeedURL": "https://getdashflow.app/appcast.xml", "SUPublicEDKey": "<public key>", "SUEnableAutomaticChecks": true }
   ```

   Until both are there, updates stay off and a production build with `DASHFLOW_LICENSE_CHECK=1` refuses to compile.

## Each release

1. Raise `EXACT_VERSION` (what people read) and `EXACT_BUILD_NUMBER` (what Sparkle compares; always higher than before).
2. `DASHFLOW_LICENSE_CHECK=1 bun <exact>/scripts/exact.mjs release apps/native`: signs, notarizes and staples `target/dist/Dashflow/Dashflow.zip` and `.dmg`.
3. Put the zip in a folder of its own, run Sparkle's `generate_appcast --account dashflow --embed-release-notes <folder>` (release notes beside the zip as `<same name>.md`; the first use of a new build of the tool needs a click on the Mac's Keychain dialog), upload the zip where the feed says, then the feed itself.

## The website

`apps/landing` runs on Vercel at https://getdashflow.app (DNS at Hostinger; https://getdashflow.vercel.app still works), project `dashflow` (Root Directory `apps/landing`, settings in its `vercel.json`): every merge into `main` goes live, every pull request gets a preview. Before the release, set `url`, `downloadUrl` and the live checkout links in `src/site.ts`; the build refuses `url` without the seller's address. That address is only in the Vercel project's environment (`SELLER_STREET`, `SELLER_CITY`), never in this public repository. Then have a lawyer check the notes marked PROPOSAL.

## Trying an update

`apps/native/tools/update-stand-in.mjs` turns one build into version 0.1.0 and 0.2.0 with a throwaway key and serves the feed. It can also be slow, broken, forged or empty. It uses its own bundle identifier, so the installed Dashflow stays out of it.
