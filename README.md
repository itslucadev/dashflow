# Dashflow

A modular macOS launcher being ported to **Expo Exact / Contract + Rust**. The native app is in `apps/native`. It does not run Next.js, Electrobun, a webview, an API server, or an account service. See [the agreed scope and parity gates](docs/PORTING.md).

## Development

Requirements: Apple Silicon Mac, macOS 26+, Xcode 27.1+, Bun 1.4.2+, Rust via rustup. Exact is pre-1.0: use the pinned source revision, not a floating main branch.

The Exact checkout sits **beside** this repository:

```sh
# From the parent of dashflow (gh-axi clones to the repo's name).
gh-axi repo clone expo/exact
cd exact
git checkout fe5e28f5e94948bb830dd2b9adfd7dd65edd78be
bun install --frozen-lockfile
rustup toolchain install 1.97.0 --profile minimal --component rustfmt --component clippy
cd ../dashflow
bun install --ignore-scripts
bun run dev
```

Exact's build tools are JavaScript; the app's authored interface is Contract and its application services are Rust. Exact itself uses AppKit/Swift for native presentation. No JavaScript engine is needed by the app's Rust data source.

The app starts as a menu-bar utility. Click its command-symbol menu item, or use:

- `Control+Option+Space`: application search.
- `Control+Option+Tab`: window switching.
- Up/Down and Return: select and open; Escape: dismiss and return to the previous app.
- Settings: enable modules separately and change shortcuts. Conflicts are shown there.

Window access requires granting **Dashflow** Accessibility permission in System Settings. The app provides a link and a refresh action. It does not grant itself permission or silently substitute fake windows. Development builds are ad-hoc signed, not notarized releases.

```sh
bun run build       # native macOS build
bun run check       # Contract diagnostics, Rust formatting and Clippy
bun run test:e2e    # real macOS host, authored Contract workflows
```

For an interactive native inspection or screenshot:

```sh
cd apps/native
EXACT_FEEDBACK=0 bun exact.mjs agent macos --chrome platform \
  'tap tray' 'tap tray-open' 'clock data' 'type search Finder' 'clock data' \
  'screenshot .exact/artifacts/launcher.png window'
```

Do not send Exact authoring feedback without explicit permission. `EXACT_FEEDBACK=0` disables sending. Generated files (`exact.mjs`, the generated AGENTS block, types, toolchain, locks) are updated with Exact/Cargo/Bun, not hand edited. After dependency changes run `bun exact.mjs lock`; after moving the SDK run `bun exact.mjs update`.

## Current port

The native app supplies an installed-app launcher, real window inventory/activation, menu-bar access, global shortcuts and persisted module preferences. The three surfaces follow Tinycast's compact/expanded launcher, Switchy's title/thumbnail views and Clippy's configurable shelf. Launcher entry focuses search for hardware typing; entrance motion, native glass and shadow follow the reference sources. All settings use the Tinycast layout; Switchy and Clippy supply their options, not separate settings designs.

Clippy now captures real text, links, code, images, PDFs, file URLs and rich text into local SQLite history, with search, boards, pins, deletion, copy/paste and exclusions before capture. Window thumbnails use ScreenCaptureKit when permission is available. See [VERIFICATION.md](docs/VERIFICATION.md) for tested workflows and remaining gaps. Full Switchy filtering/order and modifier-release behavior, complete reference settings, iCloud, OCR, Handy, file search, snippets and utilities remain porting work.

The earlier web/server scaffold remains in `apps/web`, `apps/server`, `apps/desktop` and `packages`. It is not used by the native app. Its original instructions are retained in [LEGACY_SCAFFOLD.md](docs/LEGACY_SCAFFOLD.md).

## Landing page

Static Astro site in `apps/landing`: `bun run --cwd apps/landing dev` (port 4330) or `build`. Download link, prices and the Polar customer portal are set in `apps/landing/src/site.ts`; until there is a download link, its buttons lead to the "Get it" section. The changelog is `apps/landing/src/data/changelog.ts`.

## License

AGPL-3.0-or-later. See [LICENSE](LICENSE), [third-party notices](THIRD_PARTY_NOTICES.md) and the reference revisions in [PORTING.md](docs/PORTING.md).
