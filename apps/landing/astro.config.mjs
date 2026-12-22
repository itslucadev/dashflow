import { defineConfig, fontProviders } from "astro/config";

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
});
