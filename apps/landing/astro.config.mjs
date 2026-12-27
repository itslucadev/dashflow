import { glob, readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

import sitemap from "@astrojs/sitemap";
import { defineConfig, fontProviders } from "astro/config";

import { site } from "./src/site";

const { contact, seller, url } = site;

if (url && !(seller.city && seller.street)) {
  throw new Error(
    "src/site.ts: search engines may only list the site once SELLER_STREET and SELLER_CITY are set"
  );
}

const escape = (text) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;");

/** The gaps in privacy.md and terms.md. A gap without a value stays visible. */
const gaps = Object.entries({
  "[CONTACT EMAIL]": `<a href="mailto:${contact}">${escape(contact)}</a>`,
  "[EMAIL PROVIDER]": escape(seller.mailProvider),
  "[POSTAL ADDRESS]":
    seller.street &&
    seller.city &&
    `${escape(seller.street)}<br> ${escape(seller.city)}<br> Germany`,
  "[SELLER NAME]": escape(seller.name),
}).filter(([, value]) => value);

/** Fills the gaps. Notes such as "the lawyer has to check it" stay in the sources and never reach a visitor. */
const finishPages = {
  hooks: {
    "astro:build:done": async ({ dir }) => {
      for await (const file of glob(`${fileURLToPath(dir)}**/*.html`)) {
        let page = await readFile(file, "utf-8");

        for (const [gap, value] of gaps) {
          page = page.replaceAll(gap, () => value);
        }

        await writeFile(file, page.replaceAll(/<!--[\s\S]*?-->/gu, ""));
      }
    },
  },
  name: "finish-pages",
};

export default defineConfig({
  fonts: [
    {
      cssVariable: "--font-display",
      name: "Funnel Display",
      provider: fontProviders.fontsource(),
      styles: ["normal"],
      subsets: ["latin"],
      weights: [500, 600],
    },
    {
      cssVariable: "--font-body",
      name: "Funnel Sans",
      provider: fontProviders.fontsource(),
      styles: ["normal"],
      subsets: ["latin"],
      weights: [400, 500, 600],
    },
  ],
  integrations: url ? [sitemap(), finishPages] : [finishPages],
  site: url ?? undefined,
  // vs/raycast.html instead of vs/raycast/index.html: a host then serves /vs/raycast without sending people on to /vs/raycast/.
  build: { format: "file" },
  // One spelling per address, the same in links, canonical links and the sitemap.
  trailingSlash: "never",
});
