---
layout: ../layouts/page.astro
title: How to alt-tab on a Mac
description: What replaces Alt+Tab on a Mac, what Command-Tab leaves out, and how to switch between single windows the way Windows does.
lead: On Windows, Alt+Tab walks through your open windows. On a Mac, the closest built-in shortcut walks through your apps. Here is what to press instead, and how to get the Windows behavior.
---

## The shortcuts macOS has

- <kbd>⌘</kbd> <kbd>Tab</kbd> switches to another **app**. Hold Command, tap Tab until the app is selected, then let go.
- <kbd>⌘</kbd> <kbd>`</kbd> switches between the **windows of the app you are in**. It is the key above Tab on a US keyboard, and a different one on many other layouts.
- <kbd>⌃</kbd> <kbd>↑</kbd> opens **Mission Control**, which spreads out the windows of the current Space so you can click one.
- <kbd>⌃</kbd> <kbd>↓</kbd> shows **all windows of the app you are in**.

Checked against [Apple's list of shortcuts](https://support.apple.com/en-us/102650) on 24 December 2026.

To reach one particular window with the keyboard, you combine the first two: Command-Tab to its app, then Command-` until it is in front.

## What is missing

None of them lists every window of every app. If you have three browser windows and two documents open, Command-Tab shows two icons, and you can't see which window you will land on. A window you minimized normally stays in the Dock.

## Get Alt+Tab for windows

A window switcher adds the missing list. In Dashflow it works like this:

1. Hold <kbd>⌥</kbd> and tap <kbd>Tab</kbd>. Your open windows appear in a list, including minimized ones. You can switch to thumbnails or app icons in the settings.
2. Keep tapping Tab to move on, or add Shift to go back.
3. Let go of Option to switch. Press Escape to stay where you are.

![Dashflow's window switcher with a row of window thumbnails](/media/switcher-guide.jpg)

Option is the key where Alt sits on a Windows keyboard, so your fingers already know the way. If you prefer Command-Tab, you can assign that instead, and Dashflow replaces the app switcher built into macOS.

Dashflow needs up to two permissions, which you turn on in System Settings. Accessibility lets Dashflow bring a window forward; newer versions of macOS list it as "System & App Protection Override". Screen Recording is only needed for the thumbnails.

Dashflow isn't released yet. If you need a switcher today, [compare the ones you can download now](/mac-window-switchers). There are also pages on [Mission Control](/vs/mission-control) and [AltTab](/vs/alttab) alone.
