# Native design and workflow verification

Environment: Apple Silicon, macOS 26.6.2, Xcode 27.2, Rust 1.99.1, Bun 1.4.4. Exact revision: `a3970a4184767ab8217a8c07ea185e54e036d879` (updated 2026-11-27), plus the local patches listed in `docs/PORTING.md` (apply with `git apply` in the Exact checkout before building).

## Repeat

From `apps/native`:

```sh
EXACT_FEEDBACK=0 bun run check
EXACT_FEEDBACK=0 bun run test:e2e
EXACT_FEEDBACK=0 bun .exact/artifacts/fixes/review.mjs
```

Expected: Contract compiles, Rust formatting and Clippy pass; four authored native E2E scenarios pass. The additional native review produces `fixes/review.json` with `result: passed`, and screenshots in `.exact/artifacts/`. The review script is a saved operational artifact, alongside its JSON report. It uses Exact's native session API and the real global-shortcuts binding. No browser, simulated app catalog, synthetic history or fake window inventory is used by the shipping Rust services.

The clipboard scenarios replace the system clipboard with test strings; `test:e2e` saves and restores it by itself. During this first run all original pasteboard items and representations were saved to a private temporary file and restored using `.exact/artifacts/preserve-clipboard.swift`. For a repeat, save with `save /tmp/dashflow-clipboard-backup.json`, then restore with `restore /tmp/dashflow-clipboard-backup.json` using that Swift script.

## Observable workflows

- Search actual installed Finder and Calculator; recover from no results; launch Finder with Return; reopen and dismiss, restoring the preceding app.
- Disable window switching, restart, observe the persisted preference, reenable.
- Open Clipboard as a separate bottom shelf, rather than a launcher result mode.
- Copy a unique text through a native text field, capture it in SQLite history, search it, pin it to a board, copy it back, restart and find the same item.
- The operational review copies known text with Finder independently confirmed frontmost, then excludes `com.apple.finder` and checks that the next unique text does not appear. Exclusion runs before reading content or storing bytes.
- Navigate settings backward and forward, and open both Switchy styles.

The independent `/usr/bin/pbpaste` check matched the exact bytes of `DASHFLOW-E2E-CLIPBOARD-74291`, SHA256 `b0d29f5632c4aa616b403889ab9fbcc8bcf4505741fcf4396dab805b9416ac66`.

## Original-app comparison

Original Tinycast and Switchy were opened from `/Applications`. The local original Clippy Xcode project was built without source changes into `/tmp/dashflow-clippy-reference` and launched with its existing debug panel option. Only that reference build and our earlier Dashflow development processes were stopped.

| Reference                     | Captured original                 | Dashflow result                                                                                                                                                                                         |
| ----------------------------- | --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Tinycast expanded launcher    | `reference-tinycast-launcher.png` | `dashflow-launcher.png`: 750 x 475, search header, compact result rows, floating footer actions and translucent rounded palette                                                                         |
| Tinycast settings             | `reference-tinycast-settings.png` | `dashflow-settings.png`, `dashflow-navigation-settings.png`, `dashflow-clipboard-settings.png`: 900 x 700, 215-point sidebar, search, accent selection, native toolbar, grouped form cards and switches |
| Installed Switchy title style | `reference-switchy.png`           | `dashflow-switchy.png`: title list with real app icons and accent selection; optional thumbnail view in `dashflow-switchy-thumbnails.png`                                                               |
| Original Clippy shelf         | `reference-clippy.png`            | `dashflow-clippy-content.png`: bottom shelf, horizontal 264 x 248 cards, 52-point card header, 32-point footer, 22-point card corners, blue 5-point selected border, board tabs                         |

All file names above are under `apps/native/.exact/artifacts/`. Window captures are local evidence and can contain private app/window names; they are ignored by Git. The original source values came from Tinycast's Theme/settings sources, Switchy's Appearance.swift and Clippy's appearance and panel/card views. These references, not a new visual direction, determine the implementation.

## Practical limits

This is a port in progress, not a claim of complete parity or pixel identity. The toolbar reserves the 215-point sidebar and places navigation beside its title. Compact launcher mode, staggered shortcut entrance, native footer glass, window shadow, appearance, reduced motion, application visibility and Clipboard appearance options are implemented. The Switchy/Clippy port of 2026-11-17 (see `docs/PORTING.md`, "Switchy and Clippy port status") is compiled, linted and built but not yet exercised at runtime; its parity is unverified until the affected-areas test pass. Current controls cover implemented behavior; missing behavior is not represented by working-looking placeholder switches. Switchy/Clippy contribute settings contents only; the shared settings presentation follows Tinycast.

Window thumbnails use public ScreenCaptureKit and require Screen Recording permission. Missing permission falls back to actual app icons and an explanatory notice. Thumbnail capture has not been asserted pixel-for-pixel in E2E.

Clipboard capture stores every pasteboard representation, up to 64 MB per clip, and pastes them back unchanged. Copying something the history already holds moves it to the front instead of adding it twice: the same text counts whatever its app and formatting (the newest copy's stay), images and other data need the same bytes, and pinboards are kept. OCR and PDF text run in the background into a searchable `clip_text` table; whether PDFKit is safe off the main thread is unverified. iCloud sync is verified on one Mac and between two Macs (`apps/native/.exact/artifacts/icloud/`, `two-mac.mjs`): clips, pins, boards, deletions and appearance settings arrive both ways on app start. Live sync between two physical Macs with both apps running (MacBook Pro with the installed app on real history, Mac mini under an Exact session) is verified in `captures/parity/2026-11-27-cloudkit-two-macs/` (`record.mjs`, `review.json`, video): add and delete arrive both ways. Without CloudKit pushes, delivery happens on the next fetch trigger (shelf open, Sync now, activation, wake, 15 minute timer), not within 45 s passively. Universal Clipboard copies are kept local and give way to the synced clip; an incoming image survives a just-captured image, a deleted copy stays deleted on both Macs, and a copy no Mac uploads (a device without Dashflow) syncs after the 2 minute grace. In the final run the copies were simulated with the pasteboard type Dashflow detects (`com.apple.is-remote-clipboard`), because Handoff did not deliver between the two Macs; a real iPhone copy is untested. History is local SQLite with configurable retention (1 day to 1 year, default 1 month); pins survive retention. Source-app attribution uses the app frontmost at the polling snapshot, so a rapid copy/app-switch can affect attribution. Real microphone dictation, snippets, project file search and utilities remain separate porting stages.

The authored Rust check uses `-D warnings`. Contract has one documented `lower-screen-by-state` advisory: this macOS-only utility switches native overlay surfaces by mode. It has no browser navigation or mobile navigation stack. Preexisting SDK warnings concern unused cross-platform Cargo patches and Swift concurrency/deprecation diagnostics. They are distinct from authored-code checks.

## Follow-up: reference screenshots and keyboard focus

The three supplied Tinycast crops determine the compact search capsule, separate shortcut circles and floating footer. The footer menu is a 36-point native glass circle with two strokes; action labels have separate keycaps. Entrance timing uses Tinycast's 0.18-second panel fade/scale and staggered spring shortcut reveal. Clipboard uses the source's glide/fade/zoom/spring timings and placement geometry.

`apps/native/.exact/artifacts/fixes/review.mjs` exercises real System Events key input after both the launcher shortcut and the Search Applications menu item. It also checks all three global shortcuts, shortcut recording/cancellation and native rebinding, animated geometry, reduced motion, footer material/dimensions, Clipboard preset/side dimensions and application visibility. Expected result is `passed` in `fixes/review.json`; screenshots and the native event journal are saved beside it. These are local operational artifacts, excluded from Git.

The menu focus failure was reproduced with a focused AXTextField but no received hardware text. Explicit AppKit accessory-application activation fixes that path; field focus alone did not. Target capture now precedes the host window reveal, and native presentation follows it, so opening Settings directly from a cold menu also has a registered window. `fixes/menu-focus-before.json` records the red run. A real window capture and `fixes/shadow-alpha.json` independently confirm the native shadow outside the palette. Agent screenshots crop to the window and do not capture that shadow.

Settings keep Tinycast's shared sidebar/grouped-form presentation. The Clipboard options cover presets, shape, material, width, card size, density, margins, position, side columns and motion. These additions do not imply complete source feature parity. The unimplemented features listed above remain separate work.

Final follow-up run: four authored native E2E scenarios passed; the additional review passed twelve observable checks. `bun run check` also passed. The final logs are `apps/native/.exact/artifacts/e2e.log` and `fixes/check.log`.

## Compact frame and settings form polish

The compact launcher had a full-width AppKit frame stroke behind its separate glass surfaces. The application-owned surface adapter now masks that decoration inside the existing transparent inset. The normal key-window behavior remains; the mask is removed for expanded surfaces and settings. No SDK fork is needed.

Settings now use Exact's `inset-grouped` form layout: native 36 x 16 switches, consistent row metrics, platform picker styling, section spacing and separators. The sidebar search has an explicit symbol/input layout with no overlapping text. The existing setting state/actions and native shortcut recorder are retained.

From `apps/native`, repeat the focused workflow with:

```sh
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun .exact/artifacts/polish/review.mjs
swift .exact/artifacts/polish/check-frame.swift "$PWD/.exact/artifacts/polish"
```

The native before/after captures, focused report, control measurements and strict check log are saved under `.exact/artifacts/polish/`. The frame check reproduces the original stroke (1462 painted pixels across a 1516-pixel window) and verifies that the first painted row now belongs to the rounded surfaces (1010 pixels). This is a check against captured window pixels, not against implementation flags.

## File Search, Notes, characters and system modules

From `apps/native`:

```sh
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun run check
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun exact.mjs mac
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/review-modules.mjs
```

The native run creates its own `$TMPDIR/dashflow-tools/e2e-*` project and notes folder, configures these through real settings controls, and uses isolated app storage. It verifies search/exclusions, Finder reveal, Markdown autosave and native restart persistence, Unicode search/pinning/copy, installed settings pane discovery, system action confirmation/cancellation and actual permission status. Hardware typing checks File Search's initial focus. No power/session/destructive system command is executed and no OS permission grant is changed.

Screenshots, the journal and the repeatable report are in `apps/native/.exact/artifacts/tools/`. The clipboard is backed up with all its representations and restored only if it still contains the run's own marker or Unicode character. A newer user copy is preserved. Tests do not claim live Markdown formatting, OCR, iCloud sync between two real Macs, all Tinycast system actions, or successful execution of untested Automation/power commands.

## Optional Tinycast comparison videos

`AGENTS.md` requires a Dashflow video of every change; a side-by-side Tinycast comparison is optional. To record one anyway, as for the emoji parity workflow, run from `apps/native`, sequentially:

```sh
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun run check
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun exact.mjs mac
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/review-emoji.mjs
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/review-modules.mjs
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/record-parity.mjs emoji
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/record-parity.mjs settings
CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun tools/record-parity.mjs settings-all
python3 tools/export-parity.py
```

Never overlap native UI runs. `review-emoji.mjs` builds the empty native ParityPad fixture in the OS temporary directory. It verifies actual external text insertion, including exactly one insertion for Option+Enter and double-click, not just a successful backend reply. Clipboard representations are restored after the run. The recording uses the same existing frequent emoji in isolated Dashflow storage; Tinycast's personal history is not rewritten to match a fresh database.

Artifacts for this change are in `captures/parity/2026-11-14-emoji/`: the source recordings, timed input logs, screenshots, E2E report and side-by-side exports. Emoji settings recordings temporarily select six columns and Medium skin tone, then restore Tinycast's original eight columns and Default tone through its UI. The broader settings video is an audit of the current module settings; it is not a claim that Notes or every other module has full Tinycast functional parity.

## Sync & Backup

From `apps/native`:

```sh
EXACT_FEEDBACK=0 bun run check
EXACT_FEEDBACK=0 bun run test:e2e
cargo test --profile host-dev -p dashflow-data --lib
```

Expected: the E2E test "Sync & Backup: ..." passes. It exports a backup without clipboard, notes and learning; rejects `fixtures/not-raycast.rayconfig`; rejects a wrong passphrase, then imports `fixtures/sample.rayconfig` (passphrase `12345678`: skin tone 3, compact mode off, Calculator favorite, one pinned clip that this test leaves out); restores the backup (tone 0, compact mode on); enables the settings file, sees it created, re-enables and imports it through the Import/Replace dialog. Log: `.exact/artifacts/e2e.log`.

`fixtures/sample.rayconfig` is synthetic. Regenerate it with:

```sh
RAYCAST_FIXTURE=$PWD/fixtures/sample.rayconfig cargo test --profile host-dev -p dashflow-data --lib -- --ignored write_e2e_fixture
```

Never commit a real Raycast export.

## Clipboard privacy

From `apps/native`: `bun exact.mjs mac && bun ../../captures/parity/2026-11-30-privacy/review.mjs`. It drives the Privacy switches and Excluded Applications (including the macOS open panel) with real copies, and checks screen-sharing exclusion against `screencapture` and the window server's sharing state. Results, video and what stays unverified: `captures/parity/2026-11-30-privacy/RESULTS.md`.

## Updates

A Self-Built Version offers none; the suite checks that. The real thing (offer, download, cancel, relaunch, later, failed and forged downloads) needs an Official Build and `apps/native/tools/update-stand-in.mjs`, which serves two versions of it from this Mac. The build command is at the top of that file. Results, video and what stays unverified: `captures/parity/2026-12-25-updates/RESULTS.md`. Releasing: `docs/RELEASE.md`.

## Licensing

From `apps/native`:

```sh
EXACT_FEEDBACK=0 bun run check
EXACT_FEEDBACK=0 bun run test:e2e          # both builds
sh scripts/e2e.sh self-built               # one of them
sh scripts/e2e.sh official
```

`scripts/e2e.sh` runs the app twice: as a Self-Built Version (every scenario but the license ones, log `.exact/artifacts/e2e.log`) and as an Official Build (`license.test.contract`, `license-check.test.contract`, `license-manage.test.contract`, `history-limit.test.contract`, `text-search.test.contract`, `pinboards.test.contract` and `pro-services.test.contract`, log `.exact/artifacts/e2e-official.log`), each in its own target directory. It saves the pasteboard first and restores it afterwards, together with whatever you copy meanwhile, except passwords. It tells its own copies by the text prefix `DASHFLOW-E2E` or, for images and files, the pasteboard type `app.lucabecker.dashflow.e2e`; a scenario whose copy has neither overwrites yours. Name a new test file in the script, or it does not run. Plain `bun exact.mjs test macos` runs every file on one build and fails the other build's scenarios.

| Setting                                                                                                              | Read                                                             | Release build                           |
| -------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | --------------------------------------- |
| `DASHFLOW_LICENSE_CHECK=1`: the license check, off by default                                                        | at compile time                                                  | needs the live IDs and links, see below |
| `DASHFLOW_TEST_OVERRIDES=1`: compiles the Polar sandbox and the five overrides below instead of live, off by default | at compile time                                                  | refuses to build                        |
| `DASHFLOW_POLAR_URL`: another Polar server than the sandbox, such as the stand-in                                    | at compile time, because Exact fixes network grants in the build | does not exist                          |
| `DASHFLOW_TEST_CLOCK`: a file with the milliseconds the clock runs ahead                                             | on every read of `clock::now_ms`                                 | does not exist                          |
| `DASHFLOW_TEST_BROWSER`: a file that gets each opened Polar link, one per line, instead of the browser               | on every click                                                   | does not exist                          |
| `DASHFLOW_TEST_ICLOUD`: a JSON file in place of iCloud's key-value store, which holds the synced settings            | on every read and write of a synced setting                      | does not exist                          |
| `DASHFLOW_TEST_LID`: a JSON file in place of this Mac's lid, battery and heat, while it exists                       | each time Keep Awake looks, every 5 seconds                      | does not exist                          |

The live and sandbox configurations are the two `POLAR` constants in `data/src/license.rs`. With the license check on and without test overrides, the build fails until the live organization ID, benefit IDs, checkout and portal links are filled in there.

Set `DASHFLOW_TEST_BROWSER` for every scripted run: at our revision, Exact's macOS host opens web links for real even in a test drive, although its docs say it only journals them.

A release build is one with `EXACT_UPDATE_TRUST=production`, which Exact's `--distribution` sets. `debug_assertions` cannot tell the two apart: Exact replaces the app's `host-dev` profile with its own, which inherits `release`.

Exact does not count these compile-time settings as build inputs. Changing one in the same target directory can drive the previous build, so give each combination its own `CARGO_TARGET_DIR`, as the script does.

`tools/polar-stand-in.mjs` replays the recorded sandbox answers at `http://127.0.0.1:47321`. A scenario controls it with `request` steps; the header of that file lists them:

```
request POST "http://127.0.0.1:47321/control/reset"
request POST "http://127.0.0.1:47321/control/answer" {"to": "validate", "with": "server-error", "times": 1}
request POST "http://127.0.0.1:47321/control/clock" {"days": 31}
request POST "http://127.0.0.1:47321/control/expect-calls" {"to": "validate", "count": 1}
request POST "http://127.0.0.1:47321/control/expect-opened" {"urls": []}
```

The stand-in counts Activations as Polar does, refuses a request that lacks a required field, names another organization or carries an access token or `Polar-Version`, and can check that this Mac's name is the Activation label (`expect-mac-name`). After the official scenarios the script looks for their License Keys in the exported backup, the settings file and the app's data (`License Key leaks:` in the log).

The one notice that Pro has ended comes after a rejection or at the end of Offline Grace, whichever is first, and again only after a successful check (`notice_due` in `data/src/license.rs`).

How the license changes over time is in `license-check.test.contract`. Move the date with `/control/clock`, then let the app's minute timer notice with `clock +61000`; that is also what a wake after a long sleep looks like. A check is due at launch, 24 hours after the last one, and an hour after one without a verdict. Until a scenario scripts `validate`, it confirms the plan the key was activated with.

Managing the license (remove this Mac, replace the key, the customer portal) is in `license-manage.test.contract`. `/control/answer` with `hold` keeps answers back and `/control/release` sends them, all or the oldest `count`; meanwhile a `clock +N` that reaches a timer waits for the held answer until the request times out, so wait with `clock until state` instead. `/control/expect-activations` asks the stand-in how many Activations of a key are in use, and `/control/keychain` makes the test drive's secret store refuse to save. An Activation that is no longer needed is stored with the license as a leftover until Polar has released it, so it survives quitting; it is tried again at launch, after an hour and on "Check Now". Save the license only through `data/src/keychain.rs`: Exact's `store.set` answers before the Keychain has written and reports no failure.

Services learn of a change through one topic, `license::TOPIC`: a source calls `store.observe_topic(license::TOPIC)`, is asked again whenever `license::unlocked()` changes, and reads it. In the view, use `license.unlocked`.

A test drive keeps secrets in files of its scratch store, never in the Keychain. The real Keychain path is checked by hand, with a throwaway key and bundle ID: `sh tools/keychain-check.sh` (exit 0; it builds, takes the native UI lock and removes everything it made).

In Dashflow Free the clipboard history holds the last 24 hours. The rule is `history_start` in `data/src/clipboard.rs`; reads that show, search, inspect, pin, copy or paste a clip follow it, while capture, retention, sync and backups see every clip. A scenario about older clips therefore activates a License Key first or expects them hidden. `ProMarker` (`pro-marker.contract`) marks whatever Free hides or locks and leads to the License tab.

Custom Pinboards are read-only in Dashflow Free. The rule is `require_editable` in `data/src/clipboard.rs`: every new way for a person to change a pinboard or its pins calls it, imports do not. A pinboard is a Default Pinboard by its id alone (`DEFAULT_BOARDS`). `pinboards.test.contract` imports `fixtures/pinboards.dashflow` (written by `tools/make-pinboards-fixture.py`) to get a Custom Pinboard in Free. The view disables what is locked, so to test a gate in the service, move `/control/clock` past the 30 days of Offline Grace: Rust locks at once, the view within a minute.

Search inside images and PDFs needs Pro too. Without it `Clipboard::history` starts no text extraction and does not read `clip_text`, and a running batch leaves out the clips it has not begun; stored text stays. The end of Offline Grace shows that: `/control/clock` locks Rust at once, in the middle of a batch. `text-search.test.contract` copies images and PDFs through the stand-in's `/control/copy` (`tools/copy-text-fixture.swift` draws them) and waits for macOS's real recognition with `clock until state`. The shelf shows one Pro marker for everything Free leaves out (`clipsLeftOut` in `app.contract`); for images and PDFs it only says that they were not searched inside, never that they match.

iCloud sync and Keystrokes stop without the Pro Features and resume with them (`pro-services.test.contract`). The gates are `cloud_sync::allowed` and `cloud_sync::configure` for clips and settings, and `keycast::status` for the overlay, its event monitors and the position customizer; the view releases the shortcuts. The switches (`icloudSync`, `keycastEnabled`) keep the person's choice, and no backup, settings file or Raycast import carries them. `fixtures/pro-services.dashflow` is a backup edited to try it, written by `tools/make-pro-services-fixture.py`.

A test drive never reaches iCloud (`EXACT_AGENT`), so the suite sees the clip sync's decision (`icloudWork.ok`), not its traffic. The synced settings run their real code against the file `DASHFLOW_TEST_ICLOUD` names: `/control/icloud` changes it as another Mac would (Sync Now makes the app read it), and `/control/expect-icloud` checks it. That covers which value wins and what is sent, not iCloud's own delivery, conflicts or change notifications.

When sync resumes after a time without Pro, iCloud's settings win, with one exception: a longer clip retention set in Dashflow Free wins and is sent, because the shorter one would delete clips on the next read of the history. A retention nobody changed in Free follows iCloud, so another Mac's choice is not undone. `retentionSetInFree` in `app.contract` remembers the change, also over a restart, until the key-value store has taken it. After that, and whenever sync is switched on by hand, a shorter retention syncs like any other setting.

Still to verify with two Macs, a signed Official Build and a test iCloud account, never real data (see Release check, step 4):

- Pro ends by a rejection and by the end of Offline Grace while sync runs, also in the middle of a pull: nothing more is fetched or sent, by the shelf, app activation, wake, the 15 minute timer or Sync Now, and neither clips, pinboards nor the zone are removed.
- Offline Grace ends while the Mac sleeps: the fetch on wake does nothing.
- Clips, pins, pinboards and deletions made in Free on either Mac arrive on both after Pro returns, without a restart and without opening Settings.
- Appearance settings do not travel in Free. When Pro returns, the values in iCloud win over local changes to the same settings made in Free, as when sync is switched on, except for the clip retention.
- "Keep history for" is 1 Month in iCloud and is set to 1 Year in Free, with an unpinned clip older than a month. When Pro returns, the clip stays, and both Macs show 1 Year, also when iCloud delivers its values late or another Mac changed the retention meanwhile. A later change to a shorter time on either Mac reaches the other.
- One Mac in Free and one with Pro on the same iCloud account: the Pro Mac keeps syncing, the Free one catches up later.
- An app started in Free with the switch on starts no sync, and resumes after activation.
- A Default Pinboard is deleted, synced and restored: it reaches iCloud and the other Mac again.

The stand-in outlives a scenario, so start each one with `reset`. The test clock moves the dates Dashflow reads, not Exact's timers; those follow `clock +N`. The requests of the last run are in `.exact/artifacts/polar-stand-in.jsonl`.

## Release check: licensing

Before each release that sells licenses, from `apps/native`. Step 3 needs the sandbox organization token; keep it in a private file and use it only inside a command. The control run of step 2 needs a key bought in step 3. `captures/parity/2026-12-22-licensing/` (local) holds the scripts and the results of the first run.

**1. The suite.** `EXACT_FEEDBACK=0 bun run check` and `EXACT_FEEDBACK=0 bun run test:e2e`. Expected: no findings, every scenario of both builds passes, `License Key leaks:` finds none.

**2. Self-Built Version.** Build without `DASHFLOW_*` variables, start it isolated, open the License tab and restart it, with `nettop` watching. Expected: "Self-Built Version", everything unlocked, no connection of the app. Run the same watch on the sandbox build with a stored key first; it must show connections to Polar, or the watch proves nothing. Dashflow talks QUIC over IPv6, which `lsof -i` and `nettop -p` missed; watch the whole system and filter by process.

**3. The real sandbox.** By hand, or with the scripts:

```sh
DASHFLOW_LICENSE_CHECK=1 DASHFLOW_TEST_OVERRIDES=1 CARGO_TARGET_DIR="$PWD/target/sandbox" EXACT_FEEDBACK=0 bun exact.mjs mac
```

Start it with `EXACT_AGENT=live`, an `EXACT_AGENT_STORAGE` name, `DASHFLOW_DATA_DIR` and `DASHFLOW_TEST_BROWSER`. The data directory alone does not isolate a build: Exact keeps the switches (iCloud Sync too) and the License Key by bundle ID, which the installed app shares. Delete the target directory afterwards. For purchases and the portal, see `docs/POLAR.md`.

| Do                                                                                                                                            | Expected in the License tab                                                                                                                |
| --------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Click both Buy buttons                                                                                                                        | the two checkout links of `docs/POLAR.md`                                                                                                  |
| Buy Dashflow Pro with a Trial, activate                                                                                                       | Dashflow Pro; the portal lists this Mac by name                                                                                            |
| Remove the Mac in the portal, Check Now                                                                                                       | Dashflow Free, "Polar no longer accepts this License Key..."; Activate Again returns Pro                                                   |
| Cancel at the period's end, Check Now                                                                                                         | still Dashflow Pro                                                                                                                         |
| Revoke the subscription, restart                                                                                                              | Dashflow Free, one notice in the shelf                                                                                                     |
| Refund a Pro order without revoking its subscription, Check Now                                                                               | still Dashflow Pro: to end Pro, the subscription must be revoked too                                                                       |
| Buy and activate Lifetime over Pro                                                                                                            | Dashflow Pro Lifetime, the reminder to cancel the subscription; Pro's Activation is released                                               |
| Refund Lifetime with `revoke_benefits`, Check Now                                                                                             | Dashflow Free                                                                                                                              |
| Activate a fourth Mac                                                                                                                         | the message about three Activations; nothing changes                                                                                       |
| Remove This Mac                                                                                                                               | Dashflow Free; Polar counts one Activation less                                                                                            |
| Pro, then Free, then Pro with a new key, on a store with old clips, a Custom Pinboard, an image and a PDF, with iCloud Sync and Keystrokes on | the stored rows never change; Free hides and locks them and stops both services, Pro shows all of them again and both run as they were set |

End every test subscription and refund the orders. Compare new answers with the stand-in, and record any that differ in `fixtures/polar/sandbox-answers.json`, without keys, addresses and Mac names.

**4. iCloud, by a person.** Needs two Macs, a test iCloud account and a signed build; not done yet. A development profile with iCloud goes in through `EXACT_MAC_PROFILE`:

```sh
EXACT_MAC_PROFILE=<file> DASHFLOW_LICENSE_CHECK=1 DASHFLOW_TEST_OVERRIDES=1 CARGO_TARGET_DIR="$PWD/target/signed" EXACT_FEEDBACK=0 bun exact.mjs mac
codesign -d --entitlements - --xml <Dashflow.app> | plutil -p -
```

Expected: the CloudKit container and key-value store entitlements, and `Contents/embedded.provisionprofile`. Sign both Macs in to the test account before iCloud Sync is switched on, then work through "Still to verify" above. A scripted start needs `DASHFLOW_ICLOUD_E2E=1`, or it never reaches iCloud; `DASHFLOW_TEST_ICLOUD` must be unset. Development and production are separate CloudKit environments: deploy the schema to production before the release.

**5. Also by a person.** The real Keychain: `sh tools/keychain-check.sh`. A real sleep of more than 24 hours with a key active: Dashflow checks the key after the wake. VoiceOver and light and dark on the License tab.

**6. Live Polar, by Lucas.** The build with `DASHFLOW_LICENSE_CHECK=1` and without test overrides uses the live organization (`docs/POLAR.md`). Once Polar has approved it, buy each plan once for real, activate, and refund.

## Trackpad Controls

From `apps/native`, without touching any hardware: `cargo test --profile host-dev -p dashflow-data --lib trackpad`. Expected: all pass. The scenario "Pro services: Dashflow Free runs the Basic Slides only" covers what Dashflow Free locks on the Settings page; "Trackpad Controls: every edge and button is changed where it lies on the trackpad" in `app.test.contract` covers the choices on the drawn trackpad.

Pending, by a person on a MacBook (then again with a Magic Trackpad). Nothing below is verified:

| Do                                                                              | Expected                                                                                                                                                     |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Start with the switch never touched                                             | one notice, top right; "Turn Off" switches the feature off, "OK" keeps it, neither shows it again                                                            |
| Slide along the right and left edge                                             | volume and built-in brightness follow the finger without steps; the overlay shows them low in the middle of the display under the pointer; the pointer stays |
| Move the pointer from the middle to an edge; rest a palm; type; click and drag  | nothing changes                                                                                                                                              |
| Slide while muted, with an output without volume                                | sound returns; the overlay strikes the symbol through                                                                                                        |
| In Dashflow Free, after changing every setting in Pro                           | only the Basic Slides, with default settings; with Pro the settings apply again                                                                              |
| Narrow, Standard, Wide; Fine control; lower quarter; hold key; haptics          | each as named; check that Standard fits the hand                                                                                                             |
| Double-tap each button along the top, for every action                          | one action per double-tap; Undo also on a German keyboard, where Z and Y trade places                                                                        |
| Tap to click on: select text, double-tap Copy, then Paste elsewhere             | the selection stays and is copied; nothing is clicked                                                                                                        |
| Tap to click on: one tap, and press the trackpad down, on a button              | the tap clicks a moment later; the press clicks and drags at once                                                                                            |
| Three-finger tap with Look up on three fingers and off                          | middle click; Settings warns only while both are on                                                                                                          |
| External displays on, pointer on a DDC display, then on one without DDC         | that display changes; struck-through symbol, and no other display changes                                                                                    |
| Sleep and wake, unplug and reconnect a Magic Trackpad                           | works again without a restart                                                                                                                                |
| Switch the feature off and on quickly, ten times, with a finger on the trackpad | no crash; slides work afterwards                                                                                                                             |
| Paused app active, then another                                                 | off, then on                                                                                                                                                 |
| Quit Dashflow during a slide                                                    | the pointer moves normally                                                                                                                                   |

## Keep Awake

`awake.test.contract` (both suites' script, self-built) covers the switch, the duration slider (drag and arrow keys), the end of the time, the hidden menu bar item, and the lid setting against a pretended lid, battery and heat (`/control/lid`). It opens and closes the menu bar panel, too. What macOS holds is checked from `apps/native`:

```sh
DASHFLOW_TEST_OVERRIDES=1 EXACT_FEEDBACK=0 bun exact.mjs mac
bun tools/review-awake.mjs            # about a minute; --record first films the real pointer in the panel, on an unlocked screen
```

Expected: every line says `ok`. It reads each duration back from `pmset -g assertions`, and finds neither an assertion nor a guard after switching off, the end of the time, quitting and `SIGKILL`. Results: `captures/parity/2026-12-29-keep-awake/`.

Pending, by a person on a MacBook. A Mac without a lid cannot show any of it:

| Do                                                                                                   | Expected                                             |
| ---------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| Open the panel                                                                                       | "Stay Awake with Lid Closed" is there                |
| Both on, on battery, no display connected: run `while true; do date; sleep 5; done`, close for 2 min | the times go on without a gap                        |
| Open the lid                                                                                         | note whether macOS asks for the password             |
| Keep Awake on, the lid setting off: the same                                                         | a gap: the Mac slept                                 |
| Both on for 15 minutes, close for 20                                                                 | the times stop after 15 minutes                      |
| Both on, `kill -9` Dashflow, close                                                                   | a gap: the Mac slept                                 |
| Both on, connect and disconnect a display, close                                                     | the times go on                                      |
| Both on, battery at 21%, closed until below 20%                                                      | the Mac sleeps, and stays asleep until the lid opens |
