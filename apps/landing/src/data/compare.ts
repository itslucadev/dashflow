/** true = yes, false = no, text = yes with a limit, or a plain fact. */
export type Cell = boolean | string;

export interface App {
  slug: string;
  name: string;
  kind: "switcher" | "clipboard";
  cells: Record<string, Cell>;
  /** The page's headline. */
  line: string;
  intro: string;
  /** Page colour. Dark text sits on it. */
  tint: string;
  /** How this app shows things, drawn by Way.astro. */
  view: "list" | "tabs" | "rows" | "grid" | "spread" | "shelf" | "menu";
  pickThem: string[];
  pickUs: string[];
  sources: [string, string][];
}

export const checked = "24 December 2026";

export const rows = {
  clipboard: [
    ["price", "Price"],
    ["open", "Open source"],
    ["keep", "Keeps history for"],
    ["search", "Search by typing"],
    ["boards", "Boards for clips you reuse"],
    ["sync", "Sync between Macs"],
    ["phone", "iPhone and iPad app"],
    ["launcher", "App launcher"],
    ["switcher", "Window switcher"],
  ],
  switcher: [
    ["price", "Price"],
    ["open", "Open source"],
    ["thumbs", "Window thumbnails"],
    ["icons", "App icon view"],
    ["titles", "List of titles"],
    ["search", "Search windows by typing"],
    ["tabs", "Search browser tabs"],
    ["minimized", "Minimized and hidden windows"],
    ["spaces", "Windows from every Space"],
    ["shortcuts", "Switcher shortcuts"],
    ["launcher", "App launcher"],
    ["clipboard", "Clipboard history"],
  ],
} as const;

export const dashflow: Record<App["kind"], Record<string, Cell>> = {
  clipboard: {
    boards: true,
    keep: "One day, up to a year with Pro",
    launcher: true,
    open: "AGPL-3.0",
    phone: false,
    price: "Free, Pro $14.99 a year or $34.99 once",
    search: true,
    switcher: true,
    sync: "Pro, through your iCloud",
  },
  switcher: {
    clipboard: true,
    icons: true,
    launcher: true,
    minimized: true,
    open: "AGPL-3.0",
    price: "Free, Pro $14.99 a year or $34.99 once",
    search: true,
    shortcuts: "Two",
    spaces: true,
    tabs: false,
    thumbs: true,
    titles: true,
  },
};

const matrix: [string, string] = [
  "AltTab’s own comparison of Mac window switchers",
  "https://alt-tab.app/mac-window-switchers",
];

export const apps: App[] = [
  {
    cells: {
      clipboard: false,
      icons: "Pro",
      launcher: false,
      minimized: true,
      open: "GPL-3.0",
      price:
        "Free, Pro $9.99 once for the current major version, Lifetime $24.99",
      search: "Pro",
      shortcuts: "One, up to nine with Pro",
      spaces: true,
      tabs: false,
      thumbs: true,
      titles: "Pro",
    },
    intro:
      "AltTab does one job, and has done it for years: it shows every window and lets you switch. Dashflow’s switcher is based on Switchy, a fork of AltTab’s open-source code. AltTab’s developers are not involved in Dashflow. Dashflow adds a launcher and a clipboard history.",
    kind: "switcher",
    line: "A window switcher, with a launcher and a clipboard history.",
    name: "AltTab",
    pickThem: [
      "You only want a window switcher.",
      "You want something mature that you can download today.",
      "You need more than two switcher shortcuts.",
    ],
    pickUs: [
      "You also want a launcher and a clipboard history.",
      "You would rather set up one app than three.",
    ],
    slug: "alttab",
    sources: [["AltTab Pro pricing", "https://alt-tab.app/pricing"], matrix],
    tint: "#b7a2ff",
    view: "grid",
  },
  {
    cells: {
      clipboard: "Three months, longer with Pro",
      icons: false,
      launcher: true,
      minimized: "Not documented",
      open: false,
      price: "Free, Pro $10 a month or $96 a year",
      search: true,
      shortcuts: "One",
      spaces: "Not documented",
      tabs: "With extensions",
      thumbs: false,
      titles: true,
    },
    intro:
      "Raycast is a launcher with a large extension store, AI and window tiling. Its Switch Windows command is a list you filter by typing. Dashflow has no extensions and no AI. It puts the switcher on its own shortcut, with a picture of every window.",
    kind: "switcher",
    line: "Stop reading your windows. Look at them.",
    name: "Raycast",
    pickThem: [
      "You rely on extensions, AI, snippets or window tiling.",
      "You are happy picking windows from a text list.",
    ],
    pickUs: [
      "You want to see your windows, and switch by holding a key and letting go.",
      "You want open source.",
      "You want to bring your Raycast settings, shortcuts, favorites and clipboard history with you. Dashflow imports them from a Raycast export.",
    ],
    slug: "raycast",
    sources: [
      ["Raycast pricing", "https://www.raycast.com/pricing"],
      [
        "Raycast manual: Switch Windows",
        "https://manual.raycast.com/navigation",
      ],
      [
        "Raycast manual: Clipboard History",
        "https://manual.raycast.com/clipboard-history",
      ],
      [
        "Raycast Store: Google Chrome extension",
        "https://www.raycast.com/Codely/google-chrome",
      ],
      matrix,
    ],
    tint: "#ff9187",
    view: "list",
  },
  {
    cells: {
      clipboard: false,
      icons: false,
      launcher: false,
      minimized: true,
      open: false,
      price: "$9.99, free trial",
      search: true,
      shortcuts: "Several",
      spaces: true,
      tabs: false,
      thumbs: "Selected window only",
      titles: true,
    },
    intro:
      "Contexts is built around typing. You enter one or two letters, and it learns which window you mean. Dashflow can search windows too, but starts from thumbnails, so you can recognise a window without knowing its title.",
    kind: "switcher",
    line: "Remember the window, not its name.",
    name: "Contexts",
    pickThem: [
      "You think in names, not pictures.",
      "You want a search that remembers your choice for each query.",
    ],
    pickUs: [
      "You recognise windows by how they look.",
      "You want open source, plus a launcher and a clipboard history.",
    ],
    slug: "contexts",
    sources: [
      ["Contexts website", "https://contexts.co/"],
      ["AltTab’s comparison with Contexts", "https://alt-tab.app/vs/contexts"],
      matrix,
    ],
    tint: "#ffc04d",
    view: "list",
  },
  {
    cells: {
      clipboard: false,
      icons: true,
      launcher: false,
      minimized: true,
      open: false,
      price: "$14, free trial",
      search: true,
      shortcuts: "As many as you like",
      spaces: true,
      tabs: true,
      thumbs: "Small previews, larger for the selected window",
      titles: true,
    },
    intro:
      "Witch switches apps, windows and tabs, and you can define as many switchers as you like. It goes deeper than Dashflow in that one area. Dashflow has two switcher shortcuts and covers launching and pasting as well.",
    kind: "switcher",
    line: "Every window, behind just two shortcuts.",
    name: "Witch",
    pickThem: [
      "You want to switch to a single tab.",
      "You want a separate switcher for each habit.",
      "You use an older macOS. Witch runs on 10.13 and later.",
    ],
    pickUs: [
      "You want large thumbnails with little setup.",
      "You want open source, plus a launcher and a clipboard history.",
    ],
    slug: "witch",
    sources: [
      ["Witch website", "https://manytricks.com/witch/"],
      ["AltTab’s comparison with Witch", "https://alt-tab.app/vs/witch"],
      matrix,
    ],
    tint: "#6fdc9a",
    view: "rows",
  },
  {
    cells: {
      clipboard: "Spotlight, up to 7 days",
      icons: "With Command-Tab",
      launcher: "Spotlight",
      minimized: false,
      open: false,
      price: "Included with macOS",
      search: false,
      shortcuts: "Some can be changed",
      spaces: "One Space at a time",
      tabs: false,
      thumbs: "In Mission Control",
      titles: false,
    },
    intro:
      "macOS splits switching into parts. Command-Tab switches apps, Command-` switches windows of one app, Control-Down shows all windows of that app, and Mission Control spreads the windows of a Space out. Dashflow puts every window behind one shortcut.",
    kind: "switcher",
    line: "No more hunting for the window you just had.",
    name: "Mission Control",
    pickThem: [
      "You mostly keep one window per app.",
      "You like picking windows with the trackpad.",
      "You don’t want to install anything.",
    ],
    pickUs: [
      "You keep several windows open per app.",
      "You minimize windows and want them back from the keyboard.",
      "You want to search windows by name.",
    ],
    slug: "mission-control",
    sources: [
      [
        "Apple: Mac keyboard shortcuts",
        "https://support.apple.com/en-us/102650",
      ],
      [
        "Apple: Spotlight settings",
        "https://support.apple.com/guide/mac-help/spotlight-settings-on-mac-mchl54d95e8a/mac",
      ],
      matrix,
    ],
    tint: "#ff9f5f",
    view: "spread",
  },
  {
    cells: {
      clipboard: false,
      icons: false,
      launcher: false,
      minimized: "Not documented",
      open: false,
      price: "$4.99 a month, $34.99 a year or $89.99 once",
      search: true,
      shortcuts: "Your own hotkeys",
      spaces: true,
      tabs: true,
      thumbs: false,
      titles: true,
    },
    intro:
      "TabTab lists windows and the tabs inside them, from browsers to code editors, and searches both. Dashflow stops at the window: it won’t find a tab by its address, but it shows you what each window looks like.",
    kind: "switcher",
    line: "You know it when you see it.",
    name: "TabTab",
    pickThem: [
      "You lose tabs more often than windows.",
      "You don’t want to grant screen recording. TabTab works without it.",
    ],
    pickUs: [
      "You want thumbnails.",
      "You want open source, plus a launcher and a clipboard history.",
    ],
    slug: "tabtab",
    sources: [
      ["TabTab website", "https://tabtabapp.net/"],
      ["TabTab pricing", "https://tabtabapp.net/pricing"],
      matrix,
    ],
    tint: "#ff9cc6",
    view: "tabs",
  },
  {
    cells: {
      clipboard: false,
      icons: "Not documented",
      launcher: false,
      minimized: false,
      open: false,
      price: "Free",
      search: "Not documented",
      shortcuts: "Not documented",
      spaces: "Not documented",
      tabs: false,
      thumbs: true,
      titles: "Not documented",
    },
    intro:
      "HyperSwitch is a small, free thumbnail switcher that is still offered as a beta. According to AltTab’s comparison, its last release came out in early 2024. Dashflow covers the same idea, with search, minimized windows and other views.",
    kind: "switcher",
    line: "The same quick glance, with room to grow.",
    name: "HyperSwitch",
    pickThem: [
      "You want something small and free, and it runs well on your Mac.",
      "You use an older macOS than Dashflow supports.",
    ],
    pickUs: [
      "You need minimized windows in the switcher.",
      "You want search and other views as well.",
    ],
    slug: "hyperswitch",
    sources: [
      ["HyperSwitch website", "https://bahoom.com/hyperswitch"],
      [
        "AltTab’s comparison with HyperSwitch",
        "https://alt-tab.app/vs/hyperswitch",
      ],
    ],
    tint: "#62d6de",
    view: "grid",
  },
  {
    cells: {
      boards: true,
      keep: "No limit",
      launcher: false,
      open: false,
      phone: true,
      price: "$3.99 a month, $29.99 a year or $89.99 once",
      search: true,
      switcher: false,
      sync: true,
    },
    intro:
      "Paste is a polished clipboard manager for Mac, iPhone and iPad, with shared boards for teams. Dashflow keeps your clips on your Macs and adds a launcher and a window switcher.",
    kind: "clipboard",
    line: "Great clips deserve a whole toolbox.",
    name: "Paste",
    pickThem: [
      "You want your clips on an iPhone or iPad.",
      "You share boards with a team.",
      "You want to keep everything, forever.",
    ],
    pickUs: [
      "You only work on Macs.",
      "You want open source.",
      "You also want a launcher and a window switcher.",
    ],
    slug: "paste",
    sources: [
      ["Paste website", "https://pasteapp.io/"],
      ["Paste pricing", "https://pasteapp.io/pricing"],
    ],
    tint: "#f0a0ff",
    view: "shelf",
  },
  {
    cells: {
      boards: "Pins, no boards",
      keep: "By number, 200 clips by default",
      launcher: false,
      open: "MIT",
      phone: false,
      price: "Free, $9.99 in the App Store",
      search: true,
      switcher: false,
      sync: false,
    },
    intro:
      "Maccy is a small, fast list of what you copied, and it is deliberately nothing more. Dashflow shows clips as cards, sorts them onto boards and can sync them between your Macs.",
    kind: "clipboard",
    line: "Your clips as cards, sorted onto boards.",
    name: "Maccy",
    pickThem: [
      "You want the lightest tool that does the job.",
      "You use macOS 14 or 15.",
      "You want something you can install today.",
    ],
    pickUs: [
      "You prefer large cards to a compact list.",
      "You reuse clips and want them on boards.",
      "You also want a launcher and a window switcher.",
    ],
    slug: "maccy",
    sources: [
      ["Maccy website", "https://maccy.app/"],
      ["Maccy on GitHub", "https://github.com/p0deje/Maccy"],
      [
        "Maccy in the App Store",
        "https://apps.apple.com/us/app/maccy/id1527619437",
      ],
    ],
    tint: "#c9e64f",
    view: "menu",
  },
];
