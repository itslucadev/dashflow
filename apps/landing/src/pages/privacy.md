---
layout: ../layouts/page.astro
title: Privacy policy
description: What Dashflow stores on your Mac, when it uses the network, and what this website and the checkout process about you.
lead: Dashflow works on your Mac. We run no server for the app, there are no Dashflow accounts, and the app has no analytics.
---

Last updated: 27 December 2026. Dashflow isn't released yet. This policy describes the first public release and this website.

## Who is responsible

[SELLER NAME]<br> [POSTAL ADDRESS]<br> [CONTACT EMAIL]

"We" and "us" mean this person. The [legal notice](/imprint) has the full details.

We never receive your clips, notes, searches or keystrokes. If you activate a License Key, we can see your Mac's name and its Activation in Polar.

## What stays on your Mac

- **Clipboard history.** What you copy in its original formats, the app it came from, the time, your pinboards, and downloaded link previews. This includes copies that reach your Mac from your other Apple devices. With Pro, also the text found in images and PDFs. Text recognition runs on your Mac.
- **Notes.** Markdown files, in Dashflow's own folder or one you choose.
- **Settings and habits.** Your preferences, which emoji you pin, how often you use them and when you last did.
- **File search.** An index of file names in your Developer, Documents and Downloads folders, or the folders you choose instead. It is kept in memory only.
- **Window thumbnails.** Kept in memory only.
- **Keystrokes.** The keys you press are shown on screen and never saved. Anyone who sees your screen or recording can read them. Dashflow pauses while macOS protects a password field, but some apps don't use this protection. Keystrokes is off until you turn it on.
- **Trackpad Controls.** Dashflow reads where your fingers touch the trackpad to recognize a slide or a double-tap. Nothing of it is saved. This is on by default, and you can turn it off in the settings.
- **License.** Your License Key and Activation are in the macOS Keychain on this Mac.

The history is kept for one month unless you choose another period, from one day to one year. Pinned clips don't expire. Of the others, Dashflow keeps the newest 2,000 at most. In Dashflow Free, clips older than 24 hours are hidden, but stay on your Mac until they expire. Old clips are only removed while the Clipboard module is on.

You can delete clips at any time. If a deleted clip came from another Apple device, Dashflow keeps its text in its database until the period ends, so that the clip doesn't come back.

Dashflow doesn't add its own encryption to these files, and a backup you export isn't encrypted either. FileVault protects them while your Mac is off or locked at startup.

## What the clipboard history leaves out

By default, Dashflow skips copies that an app marks as confidential or temporary, and everything copied in Apple's Passwords and Keychain Access. You can exclude more apps in the settings. An app that doesn't mark a password as confidential can still end up in your history, so exclude it if you copy secrets there. Excluding an app only affects new copies.

## When Dashflow uses the network

**Link previews.** When a web link is in your clipboard history, your Mac loads the title, icon and image from that website. This also happens for links that arrive through iCloud, from another Apple device or from an import, and it can happen again after a restart if a preview couldn't be loaded. The website sees your IP address and that the link was opened, which can use up a one-time link. It may store cookies on your Mac. This is on by default. You can turn it off under "Generate link previews". Previews that are already loaded stay until their clip is gone.

**iCloud sync.** Part of Pro, and off until you turn it on. It then stores your clipboard history, pins, pinboards, appearance settings and clipboard privacy settings, including your list of excluded apps, in your own iCloud account. We can't see this data. Apple encrypts it, but the text of your clips isn't end-to-end encrypted, so Apple could technically access it. Apple provides iCloud under [its terms](https://www.apple.com/legal/internet-services/icloud/) and explains [how it protects the data](https://support.apple.com/en-us/102651).

- Deleting a clip while sync is on also deletes it from iCloud.
- A clip that only expires on your Mac stays in iCloud.
- Turning sync off keeps what is already in iCloud. To remove it, turn sync off on every Mac first, then delete Dashflow's data from your iCloud storage.
- If you switch to another iCloud account while sync is on, your history is uploaded there too.

**License checks.** Only the Official Build makes them, and only if you enter a License Key. Your Mac contacts Polar directly when you activate, replace or remove a license, at every start, every 24 hours and when you click Check Now. If Polar can't be reached, it tries again every hour. Each request contains your License Key and, after activation, the ID of your Activation. When you activate, Dashflow also sends **your Mac's name** as set in System Settings, which may contain your own name. It lets you tell your Macs apart in the customer portal. Polar also sees your IP address. Clips and notes are not sent. Polar's answer contains your customer data. Dashflow reads only what it needs to know about the license and doesn't save the rest.

<!-- PROPOSAL: the legal basis for the daily question. The lawyer has to check it. -->

**Updates.** Once a day, the Official Build asks the place we publish Dashflow at whether there is a new version. This is on by default. You can turn it off under Settings > About, and also ask by hand there. A new version is only downloaded when you click Update. Each request shows your IP address, the version of Dashflow you have and the usual technical details of a request. No License Key, clips, notes or details about your Mac are added. The legal basis is our legitimate interest in keeping Dashflow secure and working (Article 6(1)(f) GDPR). A version you build from the source code yourself never asks. If you download Dashflow from GitHub, GitHub sees the same details.

## Permissions

- **Accessibility** lets Dashflow switch windows, paste for you, show keystrokes and use the trackpad buttons. Newer versions of macOS list this permission as "System & App Protection Override".
- **Screen Recording** is optional and only used for window thumbnails.
- **Full Disk Access** is optional and lets file search read protected folders.
- **Automation** lets Dashflow control Finder and System Events for actions such as restart, log out or emptying the Trash. macOS asks you first.

You grant these in macOS and can withdraw them there at any time.

## Removing Dashflow

Moving the app to the Trash doesn't delete its data. If you have a License Key, first choose Remove This Mac in the settings to end the Activation. Then delete the folder <code>&#126;/Library/<wbr>Application Support/<wbr>Dashflow</code> and the file <code>&#126;/Library/<wbr>Preferences/<wbr>app.lucabecker.<wbr>dashflow.plist</code>. Notes in a folder you chose, a settings file you turned on, backups you exported and data in iCloud must be deleted separately. macOS may keep small caches.

## When you buy

Polar Software, Inc. in the USA sells Dashflow Pro and Dashflow Pro Lifetime as our reseller. Its checkout and customer portal process your name, email address, billing address, payment details and purchases under the [Polar privacy policy](https://polar.sh/legal/privacy-policy). Polar uses Stripe for payments. Polar also uses data for its own purposes, which that policy describes.

We receive this data from Polar: your name, email address, billing details, purchases, License Key, and Activations with the names of your Macs and the time of the last check. We don't see your full card number. We use it to provide your license, answer you and handle refunds. The legal basis for this and for the license checks is our contract with you (Article 6(1)(b) GDPR). Where the law requires us to keep records, it is Article 6(1)(c).

<!-- PROPOSAL: three years for customer data. Luca, the lawyer and the tax adviser still have to confirm it. -->

We delete this data three years after the end of the year in which your license ended. Tax law can require us to keep some records for longer, up to ten years.

Treat your License Key like a password. Whoever has it can retrieve your billing details from Polar.

Polar and most of its [service providers](https://polar.sh/legal/sub-processors) process data in the USA. Polar's [data processing addendum](https://polar.sh/legal/data-processing-addendum) contains the EU's standard contractual clauses for this, and you can read them there.

## Teams

Dashflow Team isn't on sale yet. When someone buys it, they give Polar the email addresses of their team, and Polar sends each person an invitation. The buyer and their billing managers can see these addresses, each person's role and whether a seat is in use. They can't see clips, notes or settings.

We can see the same data as for other customers. We use it to provide each person's license, based on our legitimate interest in fulfilling the contract with the buyer (Article 6(1)(f) GDPR).

## Student and educator discount

If you ask for the discount, we use your email address and message only to check that you study or teach and to send you a code. The legal basis is Article 6(1)(b) GDPR. Writing from your school or university address is enough. Please don't send ID cards.

<!-- PROPOSAL: delete proof at once, keep only the date and the code. Luca has to confirm it. -->

We delete any proof as soon as we have decided, and keep only the date and the code we sent.

## This website

This website sets no cookies and uses no analytics. Fonts, images and videos come from the website itself.

Vercel Inc., USA, delivers the pages for us. To do that, it processes your IP address, the time, the page you asked for and your browser's details. The legal basis is our legitimate interest in a working and secure website (Article 6(1)(f) GDPR). We can see technical logs in Vercel for up to one day. How long Vercel itself keeps data is up to its [privacy notice](https://vercel.com/legal/privacy-notice), which names no fixed period.

Links to GitHub, Polar and other websites take you to services with their own privacy policies.

## When you write to us

We use your email address and message to answer you, based on Article 6(1)(b) GDPR if it is about your purchase or license, and otherwise on our legitimate interest in answering (Article 6(1)(f)). Our email provider is [EMAIL PROVIDER].

<!-- PROPOSAL: twelve months for messages. Luca has to confirm it. -->

We delete messages twelve months after the last reply, unless they belong to a purchase or the law requires us to keep them. Issues you open on GitHub are public.

If you cancel or withdraw by email, your message goes to Polar as your contract partner and, if you copy us in, to us.

## Your rights

You can ask us for access to your data, its correction, deletion or restriction, and a copy you can take elsewhere (Articles 15 to 18 and 20 GDPR). Write to [CONTACT EMAIL].

**You can object at any time, for reasons arising from your situation, to processing based on our legitimate interests (Article 21 GDPR).**

You can also complain to a data protection authority, for example where you live or work (Article 77 GDPR).

You don't have to give us any data to use Dashflow Free. Without the checkout details, Polar can't sell you a License Key. We make no automated decisions about you.

## Changes

We update this page when Dashflow, this website or the law changes. The date at the top shows the current version.
