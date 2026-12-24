// PROTOTYPE for /lab. Delete with src/pages/lab.astro and src/components/lab/.
export interface Key {
  symbol: string;
  name: string;
}

const command = { name: "command", symbol: "⌘" };

/** `opens`: the second of the recording in which the panel appears, so the keys go down just before it. */
export const scenes = [
  {
    alt: "The Dashflow launcher opens, finds Calculator, then opens emoji search and looks for wave.",
    icon: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM15.3 15.3 20 20",
    id: "launcher",
    keys: [command, { name: "space", symbol: "" }],
    label: "Find it",
    opens: 0.8,
    says: "Command Space",
    seconds: 12.367,
  },
  {
    alt: "The Dashflow window switcher steps through thumbnails of four open windows.",
    icon: "M4 6.5A1.5 1.5 0 0 1 5.5 5h8A1.5 1.5 0 0 1 15 6.5v5a1.5 1.5 0 0 1-1.5 1.5h-8A1.5 1.5 0 0 1 4 11.5ZM18 10h.5a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 8 17.5V16",
    id: "switcher",
    keys: [
      { name: "option", symbol: "⌥" },
      { name: "tab", symbol: "⇥" },
    ],
    label: "Switch to it",
    opens: 1,
    says: "Option Tab",
    seconds: 5.583,
  },
  {
    alt: "The Dashflow clipboard shelf shows copied text, a link, code and an image, then a search narrows it to one note.",
    icon: "M9 5H7.5A1.5 1.5 0 0 0 6 6.5v12A1.5 1.5 0 0 0 7.5 20h9a1.5 1.5 0 0 0 1.5-1.5v-12A1.5 1.5 0 0 0 16.5 5H15M9 4h6v3H9ZM9.5 11.5h5M9.5 15h3.5",
    id: "clipboard",
    keys: [{ name: "shift", symbol: "⇧" }, command, { name: "", symbol: "V" }],
    label: "Paste it",
    opens: 0.8,
    says: "Shift Command V",
    seconds: 8.783,
  },
] satisfies {
  alt: string;
  icon: string;
  id: string;
  keys: Key[];
  label: string;
  opens: number;
  says: string;
  seconds: number;
}[];
