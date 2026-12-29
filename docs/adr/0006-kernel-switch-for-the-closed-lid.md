---
status: accepted
date: 2026-12-29
---

# Hold a closed MacBook awake with the kernel's lid switch and a guard process

Keep Awake uses public power assertions, but macOS sleeps on a closed lid whatever they say. The kernel's `IOPMrootDomain` has a switch for that, method 12 of its user client (`kPMSetClamshellSleepState` in Apple's published XNU source). It is undocumented, needs neither an administrator nor an entitlement, and answered success on macOS 27.0.1. If a macOS update refuses it, the setting says so and the rest of Keep Awake goes on.

The switch outlives the process that set it. A crashed Dashflow would leave a MacBook that never sleeps when closed. So a second process holds it: Dashflow's own program with `DASHFLOW_LID_GUARD` set, which never reaches `main`. It lives on a pipe from Dashflow and switches back when the pipe closes, however Dashflow ended. It sets the switch again every five seconds, because macOS's power daemon writes to it too.

A closed Mac in a bag can overheat or run empty. Below 20% on battery, or once macOS reports serious heat, Dashflow lets go, and holds again only after the lid was opened.

## Considered Options

- **`pmset disablesleep`:** needs root, so a password or a privileged helper, and survives a restart of the Mac.
- **An assertion with `AppliesOnLidClose`:** macOS's power daemon refuses it without a private Apple entitlement.
- **Setting the switch from Dashflow itself:** nothing resets it after a crash.
