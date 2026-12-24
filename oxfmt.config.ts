import { defineConfig } from "oxfmt";
import ultracite from "ultracite/oxfmt";

export default defineConfig({
  ...ultracite,
  // Skills are vendored; skills-lock.json records their hashes.
  ignorePatterns: [...(ultracite.ignorePatterns ?? []), ".agents/**"],
});
