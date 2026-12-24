// Shared Oxlint base: Ultracite core + anti-slop. Synced from itslucadev/home; edit it there.
// Usage (oxlint.config.ts or the `lint` block of a Vite+ vite.config.ts):
//   import standards, { ignorePatterns } from "./tooling/code-standards/oxlint.ts";
//   export default defineConfig({ env: standards.env, extends: [standards, react, next],
//     ignorePatterns, jsPlugins: standards.jsPlugins });
// Oxlint does not inherit `ignorePatterns`, `jsPlugins`, `settings` or `options` from `extends`, so pass them on the root config
// (including `options: { typeAware: true }` when the project uses type-aware rules).
// If tsc type-checks the config files, set `allowImportingTsExtensions: true` and `noEmit: true` in that tsconfig.
import { defineConfig } from "oxlint";
import antiSlop from "ultracite/oxlint/anti-slop";
import core from "ultracite/oxlint/core";

export const ignorePatterns = [
  ...(core.ignorePatterns ?? []),
  "**/.agents/**",
  "**/.claude/**",
  "**/.codex/**",
  "**/.cursor/**",
];

export default defineConfig({
  env: core.env,
  extends: [core, antiSlop],
  ignorePatterns,
  jsPlugins: [...(antiSlop.jsPlugins ?? [])],
  rules: {
    // Lucas's own rules and Ultracite overrides go here.
  },
});
