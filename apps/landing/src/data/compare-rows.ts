/** The rows of the tables. Apart from compare.ts, because the check of the JSON files needs them too. */
const last = [
  ["system", "Runs on"],
  ["latest", "Latest version"],
] as const;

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
    ...last,
  ],
  launcher: [
    ["price", "Price"],
    ["open", "Open source"],
    ["apps", "Find and open apps"],
    ["files", "File search"],
    ["calculator", "Calculator"],
    ["clipboard", "Clipboard history"],
    ["snippets", "Snippets"],
    ["emoji", "Emoji search"],
    ["switcher", "Window switcher"],
    ["tiling", "Move and resize windows"],
    ["ai", "AI"],
    ["extensions", "Extensions"],
    ["notes", "Notes"],
    ["sync", "Sync between Macs"],
    ["moves", "Import from other launchers"],
    ...last,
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
    ...last,
  ],
} as const;

export type Row<K extends keyof typeof rows> = (typeof rows)[K][number][0];
