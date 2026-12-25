---
status: accepted
date: 2026-12-25
---

# Private Apple frameworks and our own Level Overlay for Trackpad Controls

macOS has no public API that reports finger positions on the trackpad to an app in the background, or that sets display brightness. Trackpad Controls therefore uses Apple's private frameworks, as SlideSense (MIT, the reference for this feature) and m1ddc (MIT, external displays) do. A macOS update can break them, so each one is looked up at runtime: if one is missing, only the controls that need it turn off, and Settings says so.

The feature is on by default, unlike its Pro neighbour Keystrokes, because the Basic Slides are in Dashflow Free and are meant to be found.

## Considered Options

- **Public APIs only:** no Edge Slides at all.
- **The macOS volume and brightness overlay:** according to a SlideSense pull request, current macOS shows it only for real or simulated key presses, which limits a slide to the keyboard's 16 steps. It also has no display for media. We draw the Level Overlay ourselves.
- **Slidr as the reference app:** closed source, and Lucas does not want it installed. What SlideSense lacks follows Slidr's public description and cannot be claimed as compared.
