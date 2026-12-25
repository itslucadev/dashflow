---
layout: ../layouts/page.astro
title: Cmd-Tab doesn't switch windows
description: Command-Tab on a Mac switches apps, not windows. Why it does that, how to reach the other windows, and how to change it.
lead: Nothing is broken. Command-Tab shows one icon per app, however many windows that app has open. These are the ways to reach the window you actually want.
---

## Switch windows inside one app

Press <kbd>⌘</kbd> <kbd>`</kbd>. It moves through the windows of the app you are using. The second key sits above Tab on a US keyboard.

If nothing happens, your keyboard layout probably uses another key. Open System Settings, then Keyboard, Keyboard Shortcuts, Keyboard, and look for "Move focus to next window". You can see the current shortcut there and change it.

To see all windows of the app at once, press <kbd>⌃</kbd> <kbd>↓</kbd>. We checked these shortcuts against [Apple's list](https://support.apple.com/en-us/102650) on 24 December 2026.

## Get back a minimized window

Command-Tab brings the app forward, but a window you minimized normally stays in the Dock. Click it there, or choose it from the app's Window menu.

If this happens to you often, hide the app with <kbd>⌘</kbd> <kbd>H</kbd> instead of minimizing the window. A hidden app comes back with Command-Tab, and its windows come with it.

## Make Command-Tab show windows

macOS has no setting for this. You need a window switcher that takes over the shortcut.

In Dashflow, open the settings for Navigation and record Command-Tab as the switcher shortcut. From then on it lists your windows one by one, as titles, app icons or thumbnails. Two separate shortcuts are possible, so you can keep one for all windows and use the other for a narrower set.

![Dashflow's window switcher with a row of window thumbnails](/media/switcher-guide.jpg)

Dashflow isn't released yet. [Mac window switchers](/mac-window-switchers) compares it with the ones you can download today. What macOS does by itself is on the page about [Mission Control](/vs/mission-control).
