import { glob } from "astro/loaders";
import { z } from "astro/zod";
import { defineCollection } from "astro:content";

import { rows } from "./data/compare-rows";

/** What a page compares. An app has the cells of its own kind and of those in `also`. */
const kind = z.enum(["launcher", "switcher", "clipboard"]);

/** One JSON file per app Dashflow is compared with. Every claim needs a source: see docs/COMPARISONS.md before you change one. */
const compare = defineCollection({
  loader: glob({ base: "./src/content/compare", pattern: "*.json" }),
  schema: ({ image }) => {
    const shot = z.object({
      alt: z.string(),
      caption: z.string(),
      /** contain: a cut-out panel that stands on the page's colour. cover: a picture with its own background. */
      fit: z.enum(["contain", "cover"]).default("cover"),
      /** The maker's page it comes from. Missing: we took it ourselves. */
      source: z.url().optional(),
      src: image(),
    });

    const clip = z.enum([
      "launcher",
      "switcher",
      "clipboard",
      "files",
      "pinboards",
    ]);

    return z
      .strictObject({
        also: z.array(kind).default([]),
        /** true = yes, false = no, text = yes with a limit, or a plain fact. */
        cells: z.record(z.string(), z.union([z.boolean(), z.string()])),
        /** Dashflow's recording on the first screen, if it isn't the one of the kind. */
        clip: clip.optional(),
        description: z.string().max(155),
        duels: z.array(
          z.object({
            clip: clip.optional(),
            shot: shot.optional(),
            them: z.string(),
            title: z.string(),
            us: z.string(),
          })
        ),
        faq: z.array(z.object({ a: z.string(), q: z.string() })),
        icon: image().optional(),
        intro: z.string(),
        /** Parts of macOS have no icon here, because Apple doesn't allow it: their shortcut stands in. */
        keys: z.array(z.string()).optional(),
        kind,
        line: z.string(),
        maker: z.string(),
        name: z.string(),
        order: z.number(),
        pickThem: z.array(z.string()),
        pickUs: z.array(z.string()),
        shot: shot.optional(),
        sources: z.array(z.object({ label: z.string(), url: z.url() })),
        summary: z.string(),
        /** Page colour. Dark text sits on it. */
        tint: z.string(),
        title: z.string().max(60),
      })
      .superRefine((app, check) => {
        // A missing or misspelled cell would be an empty field in the table.
        const wanted = new Set<string>(
          [app.kind, ...app.also].flatMap((k) => rows[k].map(([key]) => key))
        );

        const wrong = [
          ...wanted.symmetricDifference(new Set(Object.keys(app.cells))),
        ];

        if (wrong.length > 0) {
          check.addIssue({
            code: "custom",
            message: `Missing or unknown cells: ${wrong.join(", ")}`,
            path: ["cells"],
          });
        }
      });
  },
});

export const collections = { compare };
