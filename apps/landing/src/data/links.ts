import { site } from "../site";
import { apps } from "./compare";
import { features } from "./features";

export type Link = [label: string, href: string];

export const guides: Link[] = [
  ["How to alt-tab on a Mac", "/how-to-alt-tab-on-mac"],
  ["Cmd-Tab not switching windows", "/cmd-tab-doesnt-switch-windows"],
  ["Mac window switchers", "/mac-window-switchers"],
  ["Clipboard history on a Mac", "/clipboard-history-on-mac"],
];

export const compare: Link[] = [
  ["All comparisons", "/vs"],
  ...apps.map((a): Link => [`Dashflow vs ${a.name}`, `/vs/${a.slug}`]),
];

export const featurePages = features.map((f): Link => [
  f.name,
  `/features/${f.slug}`,
]);

/** The header, next to its Features menu. */
export const main: Link[] = [
  ["Compare", "/vs"],
  ["Pricing", "/pricing"],
  ["Teams", "/teams"],
  ["Changelog", "/changelog"],
  ["FAQ", "/#faq"],
];

export const product: Link[] = [
  ["Pricing", "/pricing"],
  ["Teams", "/teams"],
  ["Changelog", "/changelog"],
  ["FAQ", "/#faq"],
  ["My account", "/account"],
  ["GitHub", site.github],
];

export const legal: Link[] = [
  ["Privacy", "/privacy"],
  ["Terms", "/terms"],
  ["Imprint", "/imprint"],
  ["Cancel a subscription", "/cancel"],
  ["Withdraw from a purchase", "/withdraw"],
  // The words German law asks for (BGB 312k, 356a).
  ["Verträge hier kündigen", "/cancel"],
  ["Vertrag widerrufen", "/withdraw"],
];

/** The path of a page, however the server spells it. */
export const pathOf = (url: URL) =>
  url.pathname.replace(/(?:\.html|\/)$/u, "") || "/";
