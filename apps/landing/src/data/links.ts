import { site } from "../site";
import { apps } from "./compare";

export const guides: [string, string][] = [
  ["How to alt-tab on a Mac", "/how-to-alt-tab-on-mac"],
  ["Cmd-Tab not switching windows", "/cmd-tab-doesnt-switch-windows"],
  ["Mac window switchers", "/mac-window-switchers"],
  ["Clipboard history on a Mac", "/clipboard-history-on-mac"],
];

export const compare = apps.map((a): [string, string] => [
  `Dashflow vs ${a.name}`,
  `/vs/${a.slug}`,
]);

export const product: [string, string][] = [
  ["Features", "/#features"],
  ["Get it", "/#get"],
  ["Changelog", "/changelog"],
  ["GitHub", site.github],
];

export const help: [string, string][] = [
  ["FAQ", "/#faq"],
  ["My account", "/account"],
  ["Privacy", "/privacy"],
  ["Terms", "/terms"],
];
