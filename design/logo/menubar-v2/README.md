# Breaker menu bar, revised studies

The previous generic C-shaped wave was rejected because it did not identify Dashflow. These studies follow the selected round-5/01-breaker.png: a crest pulled sharply forward, a short hooked tip, an open concave underside and separated trailing streams. The white crest and water trails supply the shape rather than the icon's rounded tile or blue color.

Lucas selected 01-crest.svg for the menu bar on 2026-11-16. Its paths are copied unchanged into apps/native/assets/branding/dashflow-menubar.svg, registered as icon.breaker in app.tamber. The production viewBox is cropped to 0 3 24 18 to remove vertical padding. Exact's local StatusItemsMac.swift renders custom vector status items at 18 points high with the viewBox's aspect ratio, rather than the default 13-point control font. Preserve that SDK fix when updating the local Exact checkout.

01-crest.svg keeps the crest and lower water return as separate silhouettes. The alternative 02-app-mark.svg retains the app icon's rounded tile outline and breaking wave. Both are original filled vector paths with currentColor, previewed at 18px in light and dark.
