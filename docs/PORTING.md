# Dashflow port

## Product contract

Native macOS utility. Contract UI on Expo Exact, Rust application logic and system services. Open source, no AI credits or mandatory subscription: Dashflow Free has no time limit, Dashflow Pro is a yearly subscription, Dashflow Pro Lifetime a one-time purchase covering every version (`docs/adr/0001` to `0003`, terms in `GLOSSARY.md`). Local processing, with optional iCloud sync. No silent cloud inference fallback.

The source applications define behavior unless this document says otherwise. Port working user journeys one module at a time; do not equate a port with feature parity before testing it. Each module is independently enabled. Disabled modules perform no background work.

All settings use Tinycast’s settings design: sidebar, navigation toolbar and grouped forms. Switchy and Clippy contribute setting contents and behavior only. Their own settings layouts must not be carried into Dashflow. The launcher, window switcher and clipboard shelf retain their respective reference designs.

| Module            | Reference and accepted changes                                                                                                                                                                                                                                                                                                        |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Launcher          | Tinycast app launching and launcher behavior. Remove AI, Quick Actions, extensions, window management, Quick Links and Apple Shortcuts.                                                                                                                                                                                               |
| Window switching  | Switchy behavior, including keyboard-driven switching. Keep this separate from window resizing/tiling, which is excluded.                                                                                                                                                                                                             |
| Clipboard         | Clippy's bottom-opening visual shelf and appearance settings. Add persistent history, excluded applications, local image OCR/PDF text extraction, and iCloud. Semantic search optional later.                                                                                                                                         |
| Dictation         | Handy functionality, model management, dictionary, history and advanced settings, within the app's common settings. Preserve the agreed scratchpad, styles, optional transformations and flowbar requirements; verify reference support individually rather than assuming parity.                                                     |
| Snippets          | Keep snippets and pinned content.                                                                                                                                                                                                                                                                                                     |
| File search       | Find project folders and files, open in a chosen editor, exclude dependencies/build products by default. Cross-project source-content search is not in the first port.                                                                                                                                                                |
| Utilities         | Selected Vorssaint functions: keep awake, system/network monitoring, energy and cleaning mode.                                                                                                                                                                                                                                        |
| Trackpad Controls | SlideSense's edge slides, extended after Slidr's public description: middle click, external displays. The four buttons along the top follow a picture Lucas chose. No app switching. Slidr itself was not installed or compared. Volume and brightness are in Dashflow Free, the rest needs Pro. Private frameworks: `docs/adr/0005`. |

## Data behavior

- Sync appearance, dictionary, snippets and clipboard history via the user's iCloud.
- Keep microphone selection, screen assignment, project paths and downloaded models local per Mac.
- Excluded apps are filtered before clipboard capture, persistence, indexing and sync.
- Default history retention: 30 days, configurable. Pins and snippets do not expire.
- Manual deletion propagates across Macs, including ones returning from offline use.
- Later exclusion of an app does not silently delete existing records; provide a separate action.

## Reference revisions

| Source                                                                                  | Revision                                 | License                                                                                |
| --------------------------------------------------------------------------------------- | ---------------------------------------- | -------------------------------------------------------------------------------------- |
| https://github.com/expo/exact                                                           | a3970a4184767ab8217a8c07ea185e54e036d879 | MIT                                                                                    |
| https://github.com/abue-ammar/tinycast                                                  | 6fa8ba1225be0777ef769f1816bffc7da213f91d | AGPL-3.0-or-later                                                                      |
| https://github.com/itslucadev/switchy (fork of https://github.com/lwouis/alt-tab-macos) | 31df4277644d4f76d64d57e104e4a0679d8b97b8 | GPL-3.0                                                                                |
| https://github.com/cjpais/Handy                                                         | Not yet pinned for port                  | MIT                                                                                    |
| https://github.com/vorssaint/vorssaint-utils                                            | Not yet pinned for port                  | GPL-3.0-or-later                                                                       |
| Clippy                                                                                  | Local source, no verified remote         | Written by Lucas, modelled on Paste (his statement, 2026-12-22); no license file found |
| https://github.com/shashvat1965/slidesense                                              | d12461f907f4c3966f585b0dcf04ba751b8aa27b | MIT                                                                                    |
| https://github.com/waydabber/m1ddc                                                      | 13d3c78010cf0d6e04cbfd5875cf55c2eaa2d5c7 | MIT                                                                                    |

Local Exact patches (apply in the Exact checkout with `git apply`; reapply after every Exact update until upstream has them):

- `docs/exact-patches/status-item-18pt.patch`: draws a custom vector status item 18 points high at its viewBox aspect instead of the 13-point menu font. Without it the menu bar glyph shrinks to 31 x 24 points; verified size is 42 x 24 (`captures/parity/2026-11-27-icon-size/`).
- `docs/exact-patches/grouped-form-popup.patch`: draws a grouped-form `select` as System Settings' grouped Form picker (label-colour choice, 20pt circle with up-down chevron, no pill). Without it settings pop-ups fall back to AppKit's grey inline pill (`captures/parity/2026-11-27-settings-popups-restore/`).
- `docs/exact-patches/menu-destructive-red.patch`: a `destructive=true` row in a menu-shaped popover (context menus) shows its title in system red (white while highlighted), as Exact's chooser menus already do. Without it the clip card's and pinboard's Delete items render in plain label colour (`captures/parity/2026-11-30-card-edge-delete/`).

- `docs/exact-patches/panel-window.patch`: `host.macos.window.panel` makes the app window an `NSPanel` that behaves as an ordinary window until `.nonactivatingPanel` is set; `surface.rs` sets it for overlays (launcher, shelf, switcher) and clears it for Settings. Without it, macOS refuses Dashflow's activation while another app holds Secure Event Input (a focused password field, e.g. in T3 Code): overlays show without keyboard focus and a click outside does not close them (`captures/parity/2026-12-15-focus/`).

- `docs/exact-patches/field-typed-echo.patch`: while a text field is being edited, only a `value` the app changed is written into it, and an echo of an older typed value is skipped until the app has caught up with the newest. Without it, fast typing into the clipboard search landed out of order ("dashflow" as "daflowsh") (`captures/parity/2026-12-15-focus/`).
- `docs/exact-patches/global-shortcut-press.patch`: the global-shortcuts package posts `ExactGlobalShortcutPressed` (userInfo `id`) from the Carbon hot key callback on the main thread, before its hop to the app. `keygate.rs` uses it to make the overlay key at once and hold keys until the search field has the focus. Without it, keys typed right after Cmd+Space or Shift+Cmd+V reached the app behind or were wiped by the open's reset (`captures/parity/2026-12-16-launcher-typing/`).

Any local Exact change must land here as a patch file before updating Exact; uncommitted checkout edits are lost on update.

See `THIRD_PARTY_NOTICES.md`. The app's license is AGPL-3.0-or-later. Record exact provenance for any copied code, assets and redistributed model weights.

## Delivery sequence and parity gates

1. Launcher + window switching: discover real installed apps, search, launch, summon/hide, preserve the previous app on cancellation, enumerate and activate actual windows, handle permissions and stale targets. Full Switchy thumbnails, Spaces/filter/order options and modifier-release behavior are separate parity gates, not assumed from a basic list.
2. Clippy: persistent storage before sync; capture filters before OCR/indexing; then the shelf and appearance port, pins, retention and deletion; then two-Mac offline/resync scenarios.
3. Handy: model lifecycle, real microphone transcription and insertion, dictionary/history, settings, scratchpad, flowbar and explicitly verified transformation/style behavior.
4. Project file search, snippets and selected utilities.

Every implemented journey needs an E2E artifact and repeat instructions. A compiler pass alone is not an E2E result. No simulated catalog or fake window list in the shipping path.

## Switchy and Clippy port status

Implemented on 2026-11-17 in seven waves; plan and per-wave reports in `captures/parity/2026-11-17-switchy-clippy-port/`. Every item below passed `bun run check` and `bun exact.mjs mac` only. None is runtime-verified yet, and no comparison video exists; the reference apps must not be deleted before that pass.

- Window switching: Alt+Tab default, hold/cycle/release, Shift reverse, Escape, fuzzy search, display delay, fade-out, ordering and at-end buckets, App Icons style, Space/display filters, exceptions (12 defaults), windows attached to another one left out (sheets, the sharing control macOS adds while an app is recorded), W/M/F/Q/H actions, S search (letting go of the modifier then keeps the panel open; Escape leaves the search first), windowless app launch, panel screen choice, title modes, thumbnails, a second shortcut slot, cursor follow, vim keys, hover select, middle click, Launch at login. The Cmd+Tab disable uses the private `CGSSetSymbolicHotKeyEnabled`.
- Clipboard: lossless multi-representation capture and paste, card types (PDF, file, image, link with LinkPresentation metadata, color, code, rich text), pins, board rename/delete/color, Inspect Clipboard Data, single-click paste, exit animation, Escape cascade, empty states, accessibility banner, retention, purge for excluded apps, OCR and PDF text search.
- Not ported: modifier-only chords, shortcut slots 3 to 9, search match highlighting, menubar right click, Switchy's initial selection rule for non-recent orders. Old at-end settings are not migrated.
- iCloud sync is implemented and verified on one Mac and live between two physical Macs. Signing is in place since 2026-11-19: the app grants `device.cloudkit` and `device.icloud-kv` (upstream Exact since 2026-11-26; it replaced the local `device.icloud`, and silent CloudKit pushes are no longer requested), and the development profile "Dashflow macOS Development" signs CloudKit for `iCloud.app.lucabecker.dashflow`. The switch lives in Settings > Sync & Backup (account, last sync, pending, errors, "Sync now"). The clipboard history, pinboards and pins sync through CKSyncEngine (`data/src/cloud_sync.rs`, zone "Clipboard"); the 29 appearance settings sync through NSUbiquitousKeyValueStore (`data/src/icloud_settings.rs`, keys `settings.*`, schema key `settings.schema`; remote wins on first enable, local values upload only into an empty store). Shortcuts, module switches, paths and app lists stay local. Without pushes CKSyncEngine never fetches a zone it was not told changed, so a running app never saw another Mac's changes. `pull` in `cloud_sync.rs` runs its own `CKFetchRecordZoneChangesOperation` on the zone (own change token, `sync_state` id 2) on every fetch trigger, next to the engine's fetch; a generation counter discards a pull that outlived its worker or account, and a record older than the stored one is skipped. Its QoS must be UserInitiated: Utility is discretionary for a background (accessory) app and was deferred for hours on a MacBook on battery. Fetch triggers: start, opening the clipboard shelf (`fetchICloud`), Sync now, activation, wake, 15 minute timer. Universal Clipboard copies (`com.apple.is-remote-clipboard`) are stored with `remote=1` and not uploaded; the copying Mac's synced clip replaces them (`CopyKey` in `clipboard.rs`: same kind and text, captured within 5 minutes of each other, same payload when both store one; images and PDF data never match on text alone). A copy that a pull started 2 minutes later did not replace came from a device without Dashflow sync (an iPhone): it is uploaded as `remote=2` (record field `copy`) and still gives way if the copying Mac's clip arrives later. Deleting a copy writes a tombstone (`clip_tombstones`, until retention), so the synced clip arriving later is deleted on every Mac. A pin or other edit turns a copy into a normal clip. Verified between two physical Macs: `captures/parity/2026-11-27-cloudkit-two-macs/`. Open: CloudKit push (needs `aps-environment` in the profile and Exact's `device.push`), so delivery waits for the next trigger; external KVS notifications are untested with two devices.

## Launcher placement and Compact Bar

Terms follow `GLOSSARY.md`: the Launcher (Tinycast's palette) is the Compact Bar or the Result List; its circles are Shortcuts.

- Position: Tinycast's `PalettePlacement` and `WindowDragHandle` (`data/src/placement.rs`). The default is horizontally centered with the bar's top edge at 18% of the visible frame, on `NSScreen.main` (the pointer's screen with "Follow the cursor across displays"). One global position (`launcherPosition`, `[x, y]` relative to the visible frame, empty until the first drag) is shared by both modes. "Drag to move the launcher" (`launcherDraggable`) turns dragging off.
- Drag: the search capsule, or the magnifier while a query is typed, drags after 3pt of travel. Snaps to the horizontal center and to the home, screen-centered and top lines below 600pt/s, with 2x release hysteresis and haptics.
- Guides (`data/src/guides.rs`): 1pt accent lines below the launcher while dragging, faint when idle, opaque when engaged. Two vertical lines enclose the centered launcher; horizontal lines mark the home and top lines. Approved deviation: the screen-centered line snaps without a guide.
- Updates (2026-12-25): Tinycast's `UpdatePill` in its words and sizes (`update-pill.contract`), driven by Sparkle instead of Tinycast's own installer (ADR 0001; `macos/modules/Updates.swift`, `data/src/updates.rs`). Approved deviation: the pill stays at the end of the search field in both launcher states; Tinycast moves it to the footer when expanded. Only in the Official Build.
- Compact Bar <-> Result List: approved deviation (2026-12-02), an accordion instead of Tinycast's snap. The window changes size only while nothing shows it; the panel height animates inside (`panelOpen`, `shrinking`), and the shortcuts bead out again after a collapse. Reduce Motion and Animations off snap (`captures/parity/2026-12-02-compact-glide/`).
- Compact Shortcuts: Settings > General lists up to five, each replaceable from its menu, movable and removable; "Add Shortcut" offers the unused ones. A Shortcut whose feature is off stays listed but leaves the bar. Glyphs fade in unblurring from 4px with Tinycast's stagger.
- Renamed 2026-11-26 (Palette to Launcher, Quick to Shortcut): stored `paletteX`/`paletteY`/`paletteDraggable` migrate once on launch, and the settings file still reads `paletteDraggable` as an alias.

## Local launcher modules

`apps/native/data/src/tools.rs` routes the independently enabled modules. Their configuration lives in the same native grouped settings form as the existing launcher, Switchy and Clippy preferences. Disabling File Search cancels its background indexing generation.

- File Search indexes names and paths under explicitly configured roots in memory. It skips hidden files, symlinks, bundle contents, common dependency and build folders, and user exclusions. Indexing is asynchronous, bounded to 200,000 entries and 32 levels. Rebuild after adding or moving files. Opening and revealing results use real paths validated against the current index.
- Notes are ordinary Markdown files, saved atomically on input. Search includes contents; the first nonempty line is the display title. Deletion goes to the macOS Trash after confirmation. This is a plain Markdown editor, without Tinycast's formatted-as-you-type NSTextView behavior.
- Emojis & Symbols uses Tinycast's full 2,136-record base catalog. Pins, frequency and skin tone are local. The grid supports keyboard navigation, paging, copying and pasting into the previously active application. Pasting needs Accessibility.
- System Settings discovers installed `com.apple.Settings.extension.ui` extensions, following Tinycast's SettingsPaneScanner. System Actions exposes the explicitly supported commands in `system.rs`; it does not claim all 31 Tinycast action IDs. Disruptive commands require both a native confirmation and backend authorization. Automation-dependent commands surface macOS errors instead of reporting success.
- Notes, settings panes and system actions also appear in main launcher search. File Search remains its own command, not a second generic Search module.
- Permissions follows Tinycast's grouped rows and live status. Accessibility and Screen Recording use the platform preflight APIs. Full Disk Access uses a read-only open probe of the user/system TCC database, without reading its data. Opening a permission pane never grants access automatically. Calendar and microphone permissions are not requested by these modules.

The exact Unicode extraction command is in `THIRD_PARTY_NOTICES.md`; the script reads the pinned Tinycast source without modifying that generated file.

## Emoji reference parity

The emoji picker now follows Tinycast's `EmojiGridView.swift`, `EmojiScreen.swift`, `EmojiGridGeometry.swift` and `EmojiSettingsView.swift` at the pinned revision. `SearchRelevance.swift` and `EmojiIndex.swift` supply ranked names/keywords and colon aliases. Keyword packs are selected using macOS language preferences. Ordered pins and recent usage remain independent; the overview shows pins, two rows of frequent glyphs and all catalog sections. There is no paging UI. The native list virtualizes visual rows and retains partial-row geometry across category boundaries. Selection uses the same glyph-derived blurred wash and layered border; the header, floating footer and searchable menus use the reference metrics. Grid density and skin tone live in the shared settings form.

Copy closes the picker. Option+Enter posts Command+V to the remembered application without activating it; Return and double-click use normal paste and close. The emoji search/menu fields deliberately have no second submit handler: the shared key handler owns Return so a single key cannot invoke both paths. A real native text target verifies single delivery end to end. Alias and shortcut controls are connected to the command catalog and the existing native shortcut recorder.

## Sync & Backup

Settings > Sync & Backup replaces the iCloud tab. It holds the iCloud sections unchanged, then Tinycast's Backup pane (`Tinycast/Settings/Backup*`, `SettingsFileRepository` at Tinycast `e139ed4ff9961eec8919671d2850c3d2a65f7bee`, newer than the pinned launcher revision): Export, Import, Import from Raycast and Settings File. Code: `data/src/backup.rs`, `raycast.rs`, `settings.rs`, `settings_file.rs`.

- `.dashflow` backup: a zip with a manifest and one entry per part (settings, clipboard, notes, learning). Export and import tick parts individually; import offers only the parts the file holds.
- Raycast: decodes `.rayconfig` (RAYCFG3 framing, scrypt + AES-256-GCM, gzip) with the export passphrase. Imports general settings, shortcuts, favorites, login, menu bar, emoji skin tone and clipboard history. Snippets, quicklinks, aliases and pop-to-root are skipped. Never reads Raycast's keychain.
- Settings file: every setting as JSON at `~/.config/dashflow/settings.json`, both ways while on. Enabling with an existing file asks Import or Replace. Symlinks are written through; an invalid file is never overwritten except by Replace; unknown keys are reported.

Deviations from Tinycast: no "Raycast is running" notice or "Quit Raycast" button; the file is watched by polling (150 ms, one settle poll) instead of FSEvents; " - " instead of an em dash in status text. Isolated and agent runs (`DASHFLOW_DATA_DIR`, `EXACT_AGENT`) keep the settings file under the data directory, never in the home folder.

## Trackpad Controls port status

Built 2026-12-25; the buttons along the top replaced the top and bottom edges and the corners on 2026-12-26. `engine.rs` (what a touch means) is covered by tests with simulated touches. On a Mac mini, with simulated touches and real clicks, the overlay, Mission Control, Show Desktop, opening the launcher and holding back the clicks of Tap to click (`clicks.rs`) were tried; everything that needs a trackpad waits for the checklist in `docs/VERIFICATION.md`.

Differences from SlideSense: every connected trackpad is read, not only the built-in one; a frame without fingers ends a slide; volume keeps the left and right balance; the pointer is warped back to where the finger landed instead of being detached from the trackpad, so a crash cannot leave it stuck.

## Keep Awake and the menu bar panel

Neither Tinycast nor Switchy nor Clippy keeps the Mac awake; `data/src/awake.rs` is Dashflow's own (ADR 0006). Lucas asked for a menu bar menu with Keep Awake, Keystrokes and Settings only (2026-12-29), a deviation from Tinycast's, and then for a Liquid Glass panel instead of macOS's menu, after a picture of Vorssaint's; no code of it is used. He chose its layout from prototypes (2026-12-30): stacked cards, a Control Center slider for the duration, and an accent gradient that runs down the Keep Awake card while it is on. The panel is the launcher's window in another mode, placed under the menu bar item (`surface.rs`), so opening it puts away whatever Dashflow showed. The item is drawn in the accent colour while Keep Awake is on. The features have their shortcuts and the launcher; updates and permissions are in Settings. The chosen duration and the lid setting stay on this Mac: no backup, settings file or iCloud sync carries them, and Keep Awake itself is off after every start.
