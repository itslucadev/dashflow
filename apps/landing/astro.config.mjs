import { glob, readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

import sitemap from "@astrojs/sitemap";
import { defineConfig, fontProviders } from "astro/config";

import { site } from "./src/site";

/** Notes such as "the lawyer has to check it" stay in the sources and never reach a visitor. */
const withoutComments = {
  hooks: {
    "astro:build:done": async ({ dir }) => {
      for await (const file of glob(`${fileURLToPath(dir)}**/*.html`)) {
        const page = await readFile(file, "utf-8");
        await writeFile(file, page.replaceAll(/<!--[\s\S]*?-->/gu, ""));
      }
    },
  },
  name: "without-comments",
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
  integrations: site.url ? [sitemap(), withoutComments] : [withoutComments],
  site: site.url ?? undefined,
  // vs/raycast.html instead of vs/raycast/index.html: a host then serves /vs/raycast without sending people on to /vs/raycast/.
  build: { format: "file" },
  // One spelling per address, the same in links, canonical links and the sitemap.
  trailingSlash: "never",
});
