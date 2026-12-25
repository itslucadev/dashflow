// The feature pages. Facts: apps/native (app.contract, data/src) and GLOSSARY.md; check them there before changing a claim.
import type { ComponentProps } from "astro/types";

import type Clip from "../components/clip.astro";

type Recording = ComponentProps<typeof Clip>;

export type Tone =
  | "sky"
  | "peach"
  | "mint"
  | "aqua"
  | "lilac"
  | "yellow"
  | "deep"
  | "pink";

/** The panel each feature is shown on. */
export const tones: Record<Tone, string> = {
  aqua: "#9fe3e8",
  deep: "#08146e",
  lilac: "#d3c8ff",
  mint: "#b5edcf",
  peach: "#ffcfa3",
  pink: "#ffb3d1",
  sky: "#bcd3ff",
  yellow: "#ffd766",
};

export interface Thing {
  title: string;
  text: string;
  /** A shortcut that belongs to it, one entry per key. */
  keys?: string[];
  pro?: true;
}

/** The one section that only this page has. */
export type Extra =
  | {
      kind: "recording";
      title: string;
      text: string;
      clip: Recording;
      pro?: true;
    }
  | { kind: "keys"; title: string; text: string; keys: [string, string][] }
  | { kind: "words"; title: string; text: string; words: [string, string][] }
  | {
      kind: "lists";
      title: string;
      text?: string;
      lists: { name: string; items: string[] }[];
    }
  | { kind: "file"; title: string; text: string; name: string; body: string };

export interface Feature {
  slug: string;
  name: string;
  /** One line for menus, tiles and links. */
  line: string;
  tone: Tone;
  title: string;
  lead: string;
  description: string;
  /** How the first screen is built. */
  hero: "rise" | "display" | "split" | "pair" | "styles";
  clip: Recording;
  /** The part of the recording a small tile shows. */
  tile: { zoom: number; focus: string; still?: Recording["name"] };
  thingsTitle: string;
  layout: "columns" | "rows" | "tiles";
  things: Thing[];
  extra: Extra;
  shortcuts: [string[], string][];
  settings: [string, string][];
  free: string;
  pro?: string;
  questions?: [string, string][];
  more: [string, string][];
}

export const features: Feature[] = [
  {
    clip: {
      at: 0.6,
      focus: "50% 0%",
      label: "The launcher finds Calculator, then opens emoji search.",
      name: "launcher",
      phone: { focus: "17% 10%", zoom: 2.3 },
      zoom: 1.25,
    },
    description:
      "Dashflow’s launcher finds apps, notes, commands and system settings from one search field on your Mac.",
    extra: {
      clip: {
        at: 0.9,
        focus: "50% 12%",
        label:
          "The launcher switches the Mac to dark mode, then sets the volume to 50%.",
        name: "system",
        phone: { focus: "29% 26%", zoom: 1.4 },
        until: 5.4,
        zoom: 1.4,
      },
      kind: "recording",
      text: "Dark mode, volume, lock, sleep, empty the Trash. Whatever locks, restarts or deletes asks you first.",
      title: "It runs your Mac, too",
    },
    free: "The launcher, with everything on this page.",
    hero: "rise",
    layout: "columns",
    lead: "Apps, notes, commands and system settings in one search. A slim bar that grows only when there is something to show.",
    line: "One search for apps and settings",
    more: [
      ["Dashflow vs Raycast", "/vs/raycast"],
      ["Dashflow vs Alfred", "/vs/alfred"],
      ["Dashflow vs Spotlight", "/vs/spotlight"],
      ["What is free and what is Pro", "/pricing"],
    ],
    name: "Launcher",
    settings: [
      ["Window mode", "Start as a slim bar, or with the full list open"],
      ["Compact Shortcuts", "Up to five round buttons beside the search field"],
      ["Theme", "Liquid Glass, Light or Dark"],
      ["Interface size", "Default, Large or Larger"],
      ["Follow the cursor", "Open on the display your pointer is on"],
      ["Shortcut", "Any combination you like"],
    ],
    shortcuts: [
      [["⌘", "space"], "Open or close the launcher"],
      [["↓"], "Show the full list without typing"],
      [["↵"], "Open what is selected"],
      [["⌘", "K"], "Show the actions for it"],
      [["esc"], "Clear the search, then close"],
      [["⌘", ","], "Open Dashflow’s settings"],
    ],
    slug: "launcher",
    things: [
      {
        text: "Your apps, your notes, macOS settings pages and Dashflow’s own commands come from the same field. Hide the apps you never want to see there.",
        title: "One search for all of it",
      },
      {
        keys: ["←", "→"],
        text: "Clipboard, emoji, files, notes: put up to five of them beside the search field and reach them with the arrow keys.",
        title: "Your own buttons",
      },
      {
        text: "Drag it anywhere. Guides show you the middle and its usual spot, and it opens there next time.",
        title: "Sits where you put it",
      },
      {
        text: "Mark an app as a favorite, and it comes first, before you type anything.",
        title: "Favorites",
      },
    ],
    thingsTitle: "Small bar, short way",
    tile: { focus: "50% 14%", still: "system", zoom: 1.5 },
    title: "Type a few letters. It’s open.",
    tone: "sky",
  },
  {
    clip: {
      at: 0.8,
      focus: "50% 50%",
      label: "The window switcher steps through four windows.",
      name: "switcher",
      phone: { focus: "6% 48%", zoom: 1.9 },
      until: 4.1,
      zoom: 1.1,
    },
    description:
      "Option-Tab through every open window on your Mac, with thumbnails, app icons or titles, and close or minimize windows on the way.",
    extra: {
      keys: [
        ["W", "Close the window"],
        ["M", "Minimize it"],
        ["F", "Full screen, or back"],
        ["H", "Hide the app"],
        ["Q", "Quit the app"],
      ],
      kind: "keys",
      text: "Keep the switcher open and press one more key. It works on the highlighted window, so you can clear five of them without visiting any.",
      title: "Tidy up while you’re in there",
    },
    free: "The window switcher, with everything on this page.",
    hero: "display",
    layout: "rows",
    lead: "Command-Tab shows apps. This shows the windows themselves, even when five belong to the same app.",
    line: "Every open window, not just every app",
    more: [
      ["How to alt-tab on a Mac", "/how-to-alt-tab-on-mac"],
      ["Why Cmd-Tab doesn’t switch windows", "/cmd-tab-doesnt-switch-windows"],
      ["Dashflow vs AltTab", "/vs/alttab"],
      ["Dashflow vs Contexts", "/vs/contexts"],
      ["Dashflow vs Mission Control", "/vs/mission-control"],
    ],
    name: "Window switcher",
    questions: [
      [
        "Why does it want Screen Recording?",
        "Only for the thumbnails: macOS files pictures of other windows under that permission. They are kept in memory and never saved. App icons and titles work without it. Accessibility is what lets Dashflow bring a window to the front.",
      ],
      [
        "Can it take over Command-Tab?",
        "Yes. Record Command-Tab as the switcher’s shortcut in Settings, under Navigation.",
      ],
    ],
    settings: [
      ["Style", "Thumbnails, app icons or a list of titles"],
      ["Order", "Recently focused, recently created, by name or by Space"],
      ["Windows from", "All apps, the active app or all the others"],
      ["Spaces and displays", "Everything, or only what is in front of you"],
      ["Minimized and hidden", "Show them, leave them out or put them last"],
      ["Vim keys", "Move with H, J, K and L"],
      ["Exceptions", "Leave out apps, or windows by title"],
    ],
    shortcuts: [
      [["⌥", "tab"], "Next window. Hold ⌥, let go to switch"],
      [["⌥", "⇧", "tab"], "Previous window"],
      [["⌥", "`"], "Only the windows of the app you are in"],
      [["esc"], "Stay where you are"],
    ],
    slug: "window-switcher",
    things: [
      {
        text: "Look at small pictures of your windows, at large app icons, or at a plain list of titles. Start with one, change it whenever you like.",
        title: "Three ways to look at it",
      },
      {
        keys: ["⌥", "`"],
        text: "One shortcut for all windows, another for the app you are in. Each has its own filters, so the second can also be “this Space only” or “just this display”.",
        title: "Two shortcuts, two views",
      },
      {
        text: "Windows on other Spaces and displays are in the list too. So are minimized and hidden ones.",
        title: "Nothing left out",
      },
      {
        text: "Turn on the preview to see the selected window at its real size before you let go.",
        title: "Look before you leap",
      },
    ],
    thingsTitle: "See it, then switch to it",
    tile: { focus: "50% 50%", zoom: 1.1 },
    title: "Switch windows, not just apps.",
    tone: "peach",
  },
  {
    clip: {
      at: 0.7,
      focus: "0% 100%",
      label:
        "A message is pinned to the Email Templates board, then the other boards are shown.",
      name: "pinboards",
      phone: { focus: "0% 100%", zoom: 1 },
    },
    description:
      "A clipboard history for Mac with cards, boards for what you reuse, and search that reads the text in your images.",
    extra: {
      clip: {
        at: 1.2,
        focus: "0% 100%",
        label:
          "Searching for lemonade finds a photo of a receipt, and jazz finds a poster.",
        name: "image-search",
        phone: { focus: "0% 100%", zoom: 1.25 },
        until: 8,
        zoom: 1.35,
      },
      kind: "recording",
      pro: true,
      text: "Type “lemonade” and the photo of the receipt turns up. Dashflow reads the text in images and PDFs on your Mac, so nothing is uploaded for it.",
      title: "Search reads your pictures",
    },
    free: "The last 24 hours of your history, search, and four starter boards. Clips you pin stay.",
    hero: "split",
    layout: "tiles",
    lead: "Text, links, code, images and files, kept as you copied them and one shortcut away.",
    line: "Everything you copied, as cards",
    more: [
      ["Clipboard history on a Mac", "/clipboard-history-on-mac"],
      ["Dashflow vs Paste", "/vs/paste"],
      ["Dashflow vs Maccy", "/vs/maccy"],
    ],
    name: "Clipboard",
    pro: "Up to a year of history, boards of your own, search inside images and PDFs, and iCloud sync.",
    questions: [
      [
        "Will it keep my passwords?",
        "Copies that an app marks as confidential are skipped, and so is everything from Apple’s Passwords and Keychain Access. An app that doesn’t mark its passwords can still end up in the history, so add it to Excluded Applications.",
      ],
      [
        "How much does it keep?",
        "You choose from one day to one year; it starts at one month. In Dashflow Free you see the last 24 hours. Beyond your pins, it keeps the newest 2,000 clips.",
      ],
    ],
    settings: [
      ["Keep history for", "1 day, 1 week, 1 month, 3 months or 1 year"],
      ["Location", "Bottom, top, left, right or center"],
      ["Look", "Liquid Glass or solid, three shapes, three card sizes"],
      ["Excluded Applications", "Apps whose copies are never saved"],
      ["Link previews", "Load titles and images for links, or don’t"],
      ["Screen sharing", "Keep the shelf out of calls and recordings"],
    ],
    shortcuts: [
      [["⇧", "⌘", "V"], "Open or close the shelf"],
      [["←", "→"], "Move between cards"],
      [["↵"], "Paste into the app you came from"],
      [["tab"], "Next board, with ⇧ the previous one"],
      [["esc"], "Clear the search, then close"],
    ],
    slug: "clipboard",
    things: [
      {
        text: "Each clip wears the color and icon of the app it came from. Code keeps its highlighting, links show their page, images look like images.",
        title: "Cards you recognize",
      },
      {
        text: "Right-click a card and pin it to a board: links, notes, email templates, code. Pinned clips never expire.",
        title: "Boards for what you reuse",
      },
      {
        text: "Just type. It looks through text, titles, kinds of clips and the app they came from.",
        title: "Search without a click",
      },
      {
        text: "Passwords marked as such are never saved, and you can shut out whole apps.",
        title: "Knows when to look away",
      },
    ],
    thingsTitle: "Copy as usual. It remembers.",
    tile: { focus: "0% 100%", zoom: 1.25 },
    title: "Copy it now. Need it later.",
    tone: "mint",
  },
  {
    clip: {
      at: 2.6,
      focus: "18% 12%",
      label:
        "Searching for harbor lists folders and files, down to the final poster.",
      name: "files",
      phone: { focus: "17% 12%", zoom: 2.2 },
      until: 7.9,
      zoom: 1.5,
    },
    description:
      "Find files and folders by name from Dashflow’s launcher, only in the folders you choose.",
    extra: {
      kind: "lists",
      lists: [
        {
          items: [
            "Developer, Documents and Downloads, until you change them",
            "Any other folder you add",
            "Names and folder paths, so “harbor poster” finds a poster inside Harbor",
          ],
          name: "Looks at",
        },
        {
          items: [
            "Hidden files",
            "The insides of apps and photo libraries",
            "node_modules, .git, build and other folders full of noise",
            "Folder names you add yourself",
          ],
          name: "Skips",
        },
      ],
      text: "Fewer places to look means fewer wrong results.",
      title: "It knows where not to look",
    },
    free: "File search, with everything on this page.",
    hero: "split",
    layout: "rows",
    lead: "Type part of a name. Open the file, or show it in Finder.",
    line: "Files by name, in the folders you choose",
    more: [
      ["Dashflow vs Raycast", "/vs/raycast"],
      ["Dashflow vs Spotlight", "/vs/spotlight"],
      ["What stays on your Mac", "/privacy"],
    ],
    name: "File search",
    questions: [
      [
        "Does it search inside files?",
        "No, only names and folder paths. For text inside images and PDFs, there is the clipboard history: it searches what you copied.",
      ],
      [
        "Why is a new file missing?",
        "The list is built once and kept in memory. After adding or moving files, choose Rebuild Index in Settings, under File Search.",
      ],
    ],
    settings: [
      ["Search folders", "Which folders it looks in"],
      ["Excluded folder names", "What else to skip"],
      ["Open with application", "Your editor instead of the default app"],
      ["Rebuild Index", "Read the folders again"],
    ],
    shortcuts: [
      [["⌘", "space"], "Open the launcher, then type “files”"],
      [["↑", "↓"], "Move through the results"],
      [["↵"], "Open the selected file"],
    ],
    slug: "file-search",
    things: [
      {
        text: "Your Mac holds hundreds of thousands of files you never open yourself. Dashflow looks only in the folders you name, so the first results are yours.",
        title: "Only your folders",
      },
      {
        text: "If your work belongs in one editor, set it once. Every file you find opens there.",
        title: "Opens where you work",
      },
      {
        text: "The list of names lives in memory and is gone when you quit. It never goes to disk, and never leaves your Mac.",
        title: "Nothing written down",
      },
    ],
    thingsTitle: "A search that stays on topic",
    tile: { focus: "18% 14%", zoom: 1.7 },
    title: "The right file, by half its name.",
    tone: "lilac",
  },
  {
    clip: {
      at: 0.6,
      focus: "50% 8%",
      label:
        "Lisbon finds a packing list, and a line about tram 28 is added to it.",
      name: "notes",
      phone: { focus: "17% 12%", zoom: 2.2 },
      until: 8.4,
      zoom: 1.3,
    },
    description:
      "Quick notes in Dashflow’s launcher, saved as plain Markdown files in a folder you choose.",
    extra: {
      body: "# Packing list for Lisbon\n\nPassport, charger, sunscreen\nGood shoes for the hills\nTram 28 to the top",
      kind: "file",
      name: "A note, as it lies in your folder",
      text: "No database and no export. Each note is a Markdown file that any editor can open, and any backup can keep.",
      title: "Just files, in your folder",
    },
    free: "Notes, with everything on this page.",
    hero: "rise",
    layout: "columns",
    lead: "Open the launcher, write a line, close it. It’s already saved.",
    line: "Plain Markdown, one search away",
    more: [
      ["Meet the launcher", "/features/launcher"],
      ["What stays on your Mac", "/privacy"],
    ],
    name: "Notes",
    questions: [
      [
        "Do notes sync between Macs?",
        "Not through Dashflow’s own iCloud sync, which covers the clipboard and some settings. But you choose the folder, and it can be one that you already sync.",
      ],
    ],
    settings: [
      ["Notes folder", "Dashflow’s own folder, or one of yours"],
      ["Compact Shortcuts", "Put Notes beside the search field"],
    ],
    shortcuts: [
      [["⌘", "space"], "Open the launcher, then type a word from the title"],
      [["↵"], "Open the note"],
    ],
    slug: "notes",
    things: [
      {
        text: "Type a word from its title in the launcher and the note is in the results, next to your apps.",
        title: "Found like an app",
      },
      {
        text: "Every change is saved as you type. The first line becomes the title.",
        title: "Nothing to save, nothing to name",
      },
      {
        text: "In the list of all notes, search goes through the whole text.",
        title: "Search the text, too",
      },
      {
        text: "A note you delete goes to the Trash, like any other file.",
        title: "Delete without fear",
      },
    ],
    thingsTitle: "For the thought you’d lose otherwise",
    tile: { focus: "18% 12%", zoom: 1.7 },
    title: "Write it down before it’s gone.",
    tone: "pink",
  },
  {
    clip: {
      at: 0.4,
      focus: "50% 8%",
      label:
        "The emoji picker shows Food & Drink, then finds a wave with “ocean” and with “welle”.",
      name: "emoji",
      phone: { focus: "17% 13%", zoom: 2 },
      zoom: 1.3,
    },
    description:
      "Search emoji and symbols by meaning on your Mac, in English and your own language, and paste them with Return.",
    extra: {
      kind: "words",
      text: "English always works. German, Spanish, French, Portuguese, Russian, Japanese, Korean and Simplified Chinese join in when the language is on your Mac’s list.",
      title: "Search in your own words",
      words: [
        ["ocean", "🌊"],
        ["Welle", "🌊"],
        ["fiesta", "🎉"],
        ["merci", "🙏"],
        ["café", "☕️"],
        ["心", "❤️"],
      ],
    },
    free: "Emoji and symbols, with everything on this page.",
    hero: "display",
    layout: "tiles",
    lead: "Say what you mean, press Return, and it lands in the app you came from.",
    line: "Found by meaning, pasted with Return",
    more: [
      ["Meet the launcher", "/features/launcher"],
      ["What is free and what is Pro", "/pricing"],
    ],
    name: "Emoji & symbols",
    settings: [
      ["Shortcut and alias", "A shortcut of its own, or a word to type"],
      ["Emoji Skin Tone", "Set it once, for every emoji that has one"],
      ["Column Count", "Six to ten in a row"],
    ],
    shortcuts: [
      [["↵"], "Paste it"],
      [["⌥", "↵"], "Paste it and stay for the next one"],
      [["⌘", "↵"], "Copy it instead"],
      [["⌘", "."], "Pin it to the top"],
      [["⌘", "P"], "Pick a category"],
    ],
    slug: "emoji",
    things: [
      {
        text: "Arrows, currencies, math, punctuation, ⌘ and ⌥: more than 200 characters that no keyboard shows you.",
        title: "Not only emoji",
      },
      {
        keys: ["⌘", "."],
        text: "The ones you use most move to the front on their own. The ones you love, you pin.",
        title: "Yours come first",
      },
      {
        keys: ["⌥", "↵"],
        text: "Paste one, keep the window open, paste the next.",
        title: "Three in a row",
      },
    ],
    thingsTitle: "Faster than scrolling for it",
    tile: { focus: "50% 14%", zoom: 1.5 },
    title: "Find an emoji by what it means.",
    tone: "yellow",
  },
  {
    clip: {
      at: 0.2,
      label:
        "The keys someone presses appear on screen: Command C, Option Tab, Shift Command V and more.",
      name: "keycaster-keycaps-white",
      phone: { zoom: 1.35 },
      zoom: 1.15,
    },
    description:
      "Show the keys you press on screen while you record, teach or present. Three styles, three backgrounds, any spot on the screen.",
    extra: {
      clip: {
        at: 0.2,
        label: "Typed letters appear on screen: Hello there.",
        name: "keycaster-typing-white",
        zoom: 1.2,
      },
      kind: "recording",
      text: "By default only ⌘ shortcuts and function keys appear. Switch to all keystrokes when you teach typing or an editor, and back again before you write something private.",
      title: "Shortcuts only, or every letter",
    },
    free: "Not included.",
    hero: "styles",
    layout: "columns",
    lead: "For recordings, lessons and live demos. Your shortcuts show up on screen, so nobody has to ask what you just did.",
    line: "Your shortcuts, visible while you present",
    more: [
      ["What Pro includes", "/pricing"],
      ["What stays on your Mac", "/privacy"],
    ],
    name: "Keystrokes",
    pro: "Keystrokes, with everything on this page.",
    questions: [
      [
        "Can it show my password by accident?",
        "In its default mode it shows ⌘ shortcuts, not typing. If you switch to all keystrokes, it pauses whenever macOS turns on Secure Input, which password fields do. Ordinary text fields stay visible, so turn it off before you type something private.",
      ],
      [
        "Does it save what I type?",
        "No. Keys are drawn on screen and forgotten.",
      ],
    ],
    settings: [
      ["Show", "⌘ shortcuts, every shortcut or all keystrokes"],
      ["Size", "12 to 96 points"],
      ["Show for", "0.2 to 10 seconds"],
      ["Position", "Bottom left, center or right, or any spot you drag it to"],
      ["Clicks and scrolling", "Show the mouse as well"],
      ["Shortcuts", "Change style, size and mode without opening Settings"],
    ],
    shortcuts: [],
    slug: "keystrokes",
    things: [
      {
        text: "It follows you to the display your pointer is on, and never takes the focus from the app you are showing.",
        title: "Stays out of the way",
      },
      {
        text: "Drag the overlay to any spot, away from subtitles or your camera picture.",
        title: "Put it where there is room",
      },
      {
        text: "Record a shortcut of your own to turn it on just before you start, and off right after.",
        title: "On when you need it",
      },
    ],
    thingsTitle: "For everyone who shows how it’s done",
    tile: { focus: "50% 50%", zoom: 1.4 },
    title: "Show the keys you press.",
    tone: "deep",
  },
  {
    clip: {
      at: 0.7,
      focus: "0% 100%",
      label: "The clipboard shelf with its boards, shown on two Macs.",
      name: "pinboards",
    },
    description:
      "Sync your clipboard history, pins and boards between your Macs through your own private iCloud. Off until you turn it on.",
    extra: {
      kind: "lists",
      lists: [
        {
          items: [
            "Clipboard history, pins and boards",
            "How Dashflow and Keystrokes look",
            "How long clips are kept",
            "Clipboard privacy and excluded apps",
          ],
          name: "Travels with you",
        },
        {
          items: [
            "Shortcuts",
            "Which features are on",
            "Folders, paths and hidden apps",
            "Notes",
          ],
          name: "Stays on each Mac",
        },
      ],
      title: "What syncs, and what doesn’t",
    },
    free: "Not included. Each Mac keeps its own history.",
    hero: "pair",
    layout: "rows",
    lead: "Your clips, pins and boards on all your Macs, through your own iCloud.",
    line: "The same history on all your Macs",
    more: [
      ["Meet the clipboard", "/features/clipboard"],
      ["Dashflow vs Paste", "/vs/paste"],
      ["How we treat your data", "/privacy"],
    ],
    name: "iCloud sync",
    pro: "iCloud sync, on up to three Macs with one License Key.",
    questions: [
      [
        "Can you see my clips?",
        "No. They go from your Mac to your own iCloud account. We run no server for the app.",
      ],
      [
        "What happens when I turn it off?",
        "Every Mac keeps what it has, and so does iCloud. The privacy policy explains how to remove the copy in iCloud.",
      ],
      [
        "Does it work with an iPhone?",
        "Dashflow is an app for the Mac only. What you copy on your iPhone can still arrive through Apple’s Universal Clipboard, and then it is in your history.",
      ],
    ],
    settings: [
      ["iCloud Sync", "Off until you turn it on"],
      ["Status", "Last sync, and what is still waiting to upload"],
      ["Sync Now", "Fetch and send changes at once"],
    ],
    shortcuts: [],
    slug: "icloud-sync",
    things: [
      {
        text: "It uses the private part of your own iCloud account. There is no Dashflow account to create, and no server of ours in between.",
        title: "Your iCloud, not our cloud",
      },
      {
        text: "Delete a clip on one Mac, and it is gone from the others and from iCloud.",
        title: "Deleted means deleted",
      },
      {
        text: "How long clips are kept syncs with the other settings. A clip that expires on your Mac stays in iCloud.",
        title: "One setting for all Macs",
      },
    ],
    thingsTitle: "One history, in your hands",
    tile: { focus: "0% 100%", zoom: 1.6 },
    title: "Copy here. Paste over there.",
    tone: "aqua",
  },
];

/** A feature by its slug, for the pages that show one in particular. */
export const feature = (slug: string) => {
  const found = features.find((f) => f.slug === slug);

  if (!found) {
    throw new Error(`No feature page: ${slug}`);
  }

  return found;
};
