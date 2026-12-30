# Dashflow

A macOS launcher and utility suite ported from Tinycast, with Switchy and Clippy features where Tinycast has none.

## Launcher

**Launcher**: The summoned floating panel with the search field, used to find apps and run commands. _Avoid_: Palette, popup, Spotlight window

**Compact Bar**: The launcher's resting form: a search capsule with the Compact Shortcuts beside it and no result list. _Avoid_: Mini bar, collapsed launcher

**Compact Shortcuts**: The user-chosen round buttons next to the search capsule in the Compact Bar, each opening one command. _Avoid_: Quick buttons, quick actions, bar buttons

**Window Mode**: The setting that decides the launcher's resting form: _Compact_ (the Compact Bar) or _Expanded_ (the Result List). _Avoid_: Launcher style, layout mode

**Result List**: The launcher's full form with the search field above a list of results, shown at rest in Expanded Window Mode and as soon as the user types in Compact Window Mode. _Avoid_: Expanded view, full palette

## Clipboard

**Clipboard Panel**: The summoned panel that shows clipboard history as cards. _Avoid_: Clipboard window, history popup

**Excluded Applications**: The apps whose copies Dashflow never records. _Avoid_: Ignored apps, ignore applications, blocked apps

**Confidential Content**: A copy the source app marks as sensitive, such as a password. _Avoid_: Concealed content, secrets

**Transient Content**: A copy the source app marks as temporary or generated automatically. _Avoid_: Temporary content, auto-generated content

**Link Preview**: The title, icon and image Dashflow downloads for a copied link. _Avoid_: Link metadata, rich link, unfurl

## Trackpad Controls

**Trackpad Controls**: The feature that turns the left and right edge of the trackpad and the Trackpad Buttons into controls for the Mac. _Avoid_: Slidr, trackpad gestures, Trackpad Pro

**Edge Slide**: One finger moving along the left or right edge of the trackpad to change what that edge controls. _Avoid_: Swipe, edge gesture

**Basic Slides**: The two Edge Slides included in Dashflow Free, volume on the right edge and built-in display brightness on the left, with fixed settings. _Avoid_: Free gestures, default slides

**Trackpad Button**: One of four equal fields along the top of the trackpad; a double-tap with one finger runs the action chosen for it. _Avoid_: Corner, hot corner, quick action, section

**Level Overlay**: Dashflow's own brief display of the level or action a Trackpad Control just changed. _Avoid_: HUD, OSD, macOS overlay

## Keep Awake

**Keep Awake**: The switch in the menu bar panel that keeps the Mac and its display from sleeping for a chosen time or until it is switched off. _Avoid_: Caffeinate, no-sleep mode, power mode

**Stay Awake with Lid Closed**: The setting that lets Keep Awake go on while a MacBook is closed, unless its battery is low or it is too warm. _Avoid_: Clamshell mode, closed-display mode

## Licensing

**Dashflow Free**: Dashflow without a valid License Key: every feature except the Pro Features, with no time limit. _Avoid_: Basic, Lite, community edition

**Pro Features**: Clipboard history older than 24 hours, Custom Pinboards, search inside images and PDFs, iCloud sync, Keystrokes, and everything in Trackpad Controls beyond the Basic Slides. _Avoid_: Premium features, paid modules

**Default Pinboards**: The pinboards Dashflow creates itself, included in Dashflow Free. _Avoid_: Built-in boards, system pinboards

**Custom Pinboards**: The pinboards a user adds beyond the Default Pinboards. _Avoid_: Own boards, extra pinboards

**Dashflow Pro**: The yearly subscription that unlocks the Pro Features while it runs. _Avoid_: Premium, Plus

**Dashflow Pro Lifetime**: The one-time purchase that unlocks the Pro Features in every version, forever. _Avoid_: Perpetual license, one-time Pro

**Dashflow Team**: The yearly subscription in which one customer pays for the Seats of at least three people, each with everything in Dashflow Pro. Proposed in ADR 0004, not on sale. _Avoid_: Business plan, volume license, family plan

**Seat**: One person's place in a Dashflow Team subscription, which gives that person a License Key of their own. It can be taken back and given to someone else. _Avoid_: Activation, user, license

**Team Owner**: The customer who bought Dashflow Team, pays for it and assigns its Seats. _Avoid_: Admin, administrator, team manager

**Trial**: The first 14 days of a customer's first Dashflow Pro subscription, free of charge, which becomes paid unless cancelled. _Avoid_: Demo, evaluation period

**Offline Grace**: The 30 days Dashflow Pro stays unlocked without a successful license check. Dashflow Pro Lifetime needs none. _Avoid_: Offline mode, timeout

**Official Build**: The signed and notarized Dashflow app that Lucas distributes. Only this build asks for a License Key. _Avoid_: Release version, paid version

**Self-Built Version**: Dashflow compiled by someone else from the public source, with all Pro Features unlocked. _Avoid_: Community build, unofficial version, cracked version

**License Key**: The code a customer receives after checkout, which unlocks paid features in Dashflow. _Avoid_: Serial number, product key, activation code

**Activation**: One Mac currently using a License Key. A License Key allows three at a time. _Avoid_: Seat, device slot, installation
