// Shared Vitest rule: up to 10 expect() per test, so workflow-style tests stay readable.
// Synced from itslucadev/home; edit it there.
// Usage: list it after Ultracite's vitest preset, which caps tests at 5:
//   extends: [standards, vitest, vitestStandards]
import { defineConfig } from "oxlint";

export default defineConfig({
  rules: {
    "vitest/max-expects": ["error", { max: 10 }],
  },
});
