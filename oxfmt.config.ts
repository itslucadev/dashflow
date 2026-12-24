import { defineConfig } from "oxfmt";

import standards from "./tooling/code-standards/oxfmt.ts";

export default defineConfig({
  ...standards,
  ignorePatterns: [...standards.ignorePatterns, "references/**"],
});
