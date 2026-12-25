import sitemap from "@astrojs/sitemap";
import { defineConfig, fontProviders } from "astro/config";

import { site } from "./src/site";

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
  integrations: site.url ? [sitemap()] : [],
  site: site.url ?? undefined,
  // vs/raycast.html instead of vs/raycast/index.html: a host then serves /vs/raycast without sending people on to /vs/raycast/.
  build: { format: "file" },
  // One spelling per address, the same in links, canonical links and the sitemap.
  trailingSlash: "never",
});
