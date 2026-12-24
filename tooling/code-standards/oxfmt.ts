// Shared Oxfmt config: Ultracite formatting. Synced from itslucadev/home; edit it there.
// Usage (oxfmt.config.ts or the `fmt` block of a Vite+ vite.config.ts):
//   import standards from "./tooling/code-standards/oxfmt.ts";
//   export default defineConfig({ ...standards, ignorePatterns: [...standards.ignorePatterns, "dist/**"] });
import { defineConfig } from "oxfmt";
import ultracite from "ultracite/oxfmt";

export default defineConfig({
  ...ultracite,
  // One sentence per Markdown line is the convention across projects; Ultracite's "never" would join paragraphs.
  proseWrap: "preserve",
  ignorePatterns: [
    ...(ultracite.ignorePatterns ?? []),
    "**/.agents/**",
    "**/.claude/**",
    "**/.codex/**",
    "**/.cursor/**",
    // The synced copy must stay byte-identical to the Home Repo source.
    "**/tooling/code-standards/**",
  ],
});
