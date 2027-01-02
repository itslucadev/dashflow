/** What changed, taken from the repository's history and written for people who use the app. Newest day first. */
export type Kind = "new" | "better" | "fixed";

export type Area =
  | "Launcher"
  | "Switcher"
  | "Clipboard"
  | "Sync"
  | "Settings"
  | "Trackpad"
  | "App";

export interface Day {
  date: string;
  title: string;
  clip?: {
    name: "launcher" | "switcher" | "clipboard";
    label: string;
    at: number;
    zoom: number;
    focus: string;
  };
  changes: [Kind, Area, string][];
}

export const kinds: Record<Kind, string> = {
  better: "Better",
  fixed: "Fixed",
  new: "New",
};

/** The order they are shown in. */
export const kindOrder: Kind[] = ["new", "better", "fixed"];

export const days: Day[] = [
  {
    changes: [
      [
        "new",
        "Clipboard",
        "Press Command with the left or right arrow to walk through your pinboards. The arrows alone still move between clips.",
      ],
      [
        "fixed",
        "Sync",
        "Pinboards and clips stay on your Mac when iCloud does not know them. They are uploaded again instead of being removed.",
      ],
    ],
    date: "2027-01-02",
    title: "1.0.1: Your pinboards stay put",
  },
  {
    changes: [
      [
        "new",
        "Trackpad",
        "Slide one finger along the right edge of the trackpad for volume, along the left edge for brightness.",
      ],
      [
        "new",
        "Trackpad",
        "Four buttons along the top of the trackpad, with Pro. Double-tap one to copy, paste, take a screenshot or whatever you choose.",
      ],
      [
        "new",
        "Switcher",
        "Press S while you hold the shortcut to search your windows.",
      ],
      [
        "better",
        "Settings",
        "Record a shortcut right in its button, without a pop-up.",
      ],
      [
        "better",
        "Clipboard",
        "The starter boards are called Links, Notes, Replies and Code. Boards you already have keep their names.",
      ],
      [
        "fixed",
        "Switcher",
        "Sheets and other windows attached to a window no longer appear as windows of their own.",
      ],
    ],
    date: "2026-12-26",
    title: "Your trackpad joins in",
  },
  {
    changes: [
      [
        "fixed",
        "Clipboard",
        "Double-clicking a card pastes into the app you came from, instead of now and then into nothing.",
      ],
    ],
    date: "2026-12-19",
    title: "Double-click pastes, every time",
  },
  {
    changes: [
      [
        "fixed",
        "Launcher",
        "The shortcut opens the launcher from every app. It no longer closes itself right after opening.",
      ],
      [
        "fixed",
        "App",
        "Keys you type while a panel is still opening go to the app you typed them in, and nowhere else.",
      ],
      [
        "better",
        "Launcher",
        "In light mode, a dark window behind the launcher no longer darkens it.",
      ],
    ],
    clip: {
      at: 0.8,
      focus: "50% 32%",
      label: "The launcher opens, finds Calculator and then an emoji.",
      name: "launcher",
      zoom: 1.45,
    },
    date: "2026-12-17",
    title: "Opens from anywhere",
  },
  {
    changes: [
      [
        "fixed",
        "Launcher",
        "Start typing the moment you press the shortcut. No letter gets lost, in the launcher or the clipboard.",
      ],
      ["better", "Clipboard", "Searching a long history is faster."],
    ],
    date: "2026-12-16",
    title: "Type before it’s there",
  },
  {
    changes: [
      [
        "fixed",
        "App",
        "Panels take the keyboard even while another app has a password field open.",
      ],
      ["new", "App", "Click outside a panel to close it."],
      [
        "better",
        "Clipboard",
        "Press Escape once to clear the search, twice to close the shelf.",
      ],
      [
        "fixed",
        "Clipboard",
        "Fast typing in the search stays in the right order.",
      ],
    ],
    date: "2026-12-15",
    title: "Focus where you need it",
  },
  {
    changes: [
      [
        "better",
        "Launcher",
        "The slim bar unfolds into the result list instead of snapping.",
      ],
      ["new", "Launcher", "Opening Dashflow itself now opens the launcher."],
    ],
    date: "2026-12-02",
    title: "One bar that grows",
  },
  {
    changes: [
      ["new", "Clipboard", "Choose apps whose copies are never recorded."],
      [
        "new",
        "Clipboard",
        "Switches for confidential copies, temporary copies, link previews and screen sharing.",
      ],
      ["new", "Clipboard", "Delete a clip from its menu."],
      ["better", "Clipboard", "The shelf leaves faster and fades out gently."],
      ["better", "Clipboard", "Cards have clean edges in light and dark mode."],
    ],
    clip: {
      at: 0.8,
      focus: "50% 100%",
      label:
        "The clipboard shelf with cards for text, a link, code and an image.",
      name: "clipboard",
      zoom: 1.12,
    },
    date: "2026-12-01",
    title: "Your clipboard, your rules",
  },
  {
    changes: [
      [
        "new",
        "Clipboard",
        "Every clip is a card in the color of the app it came from, with full previews for images and links.",
      ],
      ["new", "Clipboard", "JPEG, HEIC, GIF and WebP images are kept."],
      [
        "better",
        "Sync",
        "New clips from your other Mac appear when you open the shelf.",
      ],
      ["fixed", "Sync", "A clip you delete stays deleted, on every Mac."],
      [
        "fixed",
        "Sync",
        "A copy that also arrives through Universal Clipboard no longer shows up twice.",
      ],
    ],
    date: "2026-11-30",
    title: "Cards worth looking at",
  },
  {
    changes: [
      [
        "better",
        "App",
        "The app icon fills its shape on macOS 26, and the menu bar icon is easier to see.",
      ],
      ["fixed", "Settings", "Pop-up menus look the way they should again."],
    ],
    date: "2026-11-27",
    title: "A proper icon",
  },
  {
    changes: [
      [
        "new",
        "Launcher",
        "Guides show up while you drag it, and it snaps back to its usual place.",
      ],
      [
        "new",
        "Launcher",
        "Add your own shortcut buttons beside the search field.",
      ],
    ],
    date: "2026-11-26",
    title: "Put the launcher where you like",
  },
  {
    changes: [
      ["new", "Switcher", "Windows of every app, from every Space."],
      [
        "new",
        "Switcher",
        "Rest on a title or an icon to see that window in full size.",
      ],
      [
        "better",
        "Switcher",
        "New glass panel, sharper icons and a clearer selection.",
      ],
      [
        "better",
        "Settings",
        "Every feature has its own on and off switch at the top of its page.",
      ],
    ],
    clip: {
      at: 0.8,
      focus: "50% 50%",
      label: "The window switcher steps through four windows.",
      name: "switcher",
      zoom: 1.1,
    },
    date: "2026-11-25",
    title: "Every window in view",
  },
  {
    changes: [
      [
        "new",
        "Launcher",
        "Find apps, files, emoji, notes and system settings.",
      ],
      ["new", "Switcher", "Switch between open windows."],
      ["new", "Clipboard", "A searchable history with boards."],
      [
        "new",
        "Sync",
        "Clips travel between your Macs through your own iCloud.",
      ],
      ["new", "App", "Show the keys you press while you present."],
      [
        "new",
        "Settings",
        "Back up everything to one file, or bring your settings from Raycast.",
      ],
    ],
    date: "2026-11-22",
    title: "The first native Dashflow",
  },
];
