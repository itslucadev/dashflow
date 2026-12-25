import type { CollectionEntry } from "astro:content";
import { getCollection } from "astro:content";

import { site } from "../site";
import type { Row } from "./compare-rows";

export type App = CollectionEntry<"compare">["data"] & { slug: string };

export type Kind = App["kind"];

export type Cell = boolean | string;

const entries = await getCollection("compare");

export const apps: App[] = entries
  .map(({ data, id }) => ({ ...data, slug: id }))
  .toSorted((a, b) => a.order - b.order);

/** Every app that can be compared as a `kind`. */
export const appsFor = (kind: Kind) =>
  apps.filter((a) => a.kind === kind || a.also.includes(kind));

export const checked = "25 December 2026";

export const kinds: Record<
  Kind,
  { feature: [string, string]; guide: [string, string] | null; name: string }
> = {
  clipboard: {
    feature: ["Dashflow’s clipboard history", "/features/clipboard"],
    guide: ["Clipboard history on a Mac", "/clipboard-history-on-mac"],
    name: "Clipboard managers",
  },
  launcher: {
    feature: ["Dashflow’s launcher", "/features/launcher"],
    guide: null,
    name: "Launchers",
  },
  switcher: {
    feature: ["Dashflow’s window switcher", "/features/window-switcher"],
    guide: ["Mac window switchers", "/mac-window-switchers"],
    name: "Window switchers",
  },
};

const same = {
  latest: "Not released yet",
  open: "AGPL-3.0",
  price: `Free, Pro ${site.price.yearly} a year or ${site.price.lifetime} once`,
  system: "macOS 26 and later, Apple silicon",
};

const history = "24 hours. With Pro up to a year, newest 2,000 clips";

export const dashflow = {
  clipboard: {
    ...same,
    boards: "Four, your own with Pro",
    keep: history,
    launcher: true,
    phone: false,
    search: true,
    switcher: true,
    sync: "Pro, through your iCloud",
  },
  launcher: {
    ...same,
    ai: false,
    apps: true,
    calculator: false,
    clipboard: history,
    emoji: true,
    extensions: false,
    files: "By name or folder path, in folders you choose",
    moves: "Part of a Raycast export",
    notes: true,
    snippets: false,
    switcher: "Titles, app icons or thumbnails",
    sync: "Pro, clipboard and appearance",
    tiling: false,
  },
  switcher: {
    ...same,
    clipboard: history,
    icons: true,
    launcher: true,
    minimized: true,
    search: "When opened from the menu",
    shortcuts: "Two",
    spaces: true,
    tabs: false,
    thumbs: true,
    titles: true,
  },
} satisfies { [K in Kind]: Record<Row<K>, Cell> };
