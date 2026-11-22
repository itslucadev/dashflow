# Selected identity: Breaker

Lucas selected round-5/01-breaker.png on 2026-11-16.

The app uses apps/native/assets/branding/dashflow-breaker.png. The original presentation concept is retained in round-5. The production raster was prepared with the built-in image tool using the selected concept as its reference: remove the gray presentation background, preserve the blue tile and breaking wave, provide transparent outer margins on a square canvas. This is a raster icon, not an editable Icon Composer project.

The app manifest is authoritative for icon packaging. Exact generates the macOS ICNS during the native build.

Validation: `CARGO_INCREMENTAL=0 EXACT_FEEDBACK=0 bun run build` from apps/native passed. Build log: apps/native/.exact/artifacts/breaker-build.log. `codesign --verify --deep --strict` passed on the resulting Dashflow.app. Its Info.plist names AppIcon and Resources/AppIcon.icns contains all ten macOS resolutions (16 through 1024 pixels), extracted with `iconutil -c iconset` to .exact/artifacts/breaker.iconset. The 64px export was visually inspected. No Tinycast comparison recording or Dock screenshot was captured for this branding change; native Dock appearance remains unverified.
